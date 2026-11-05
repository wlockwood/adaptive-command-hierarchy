"""Frozen, bounded comparison of batch PPO and independently scheduled matches.

Prepare: --out NEW --stop-at ISO --trainer EXE --initial-policy ACTOR
Run/resume: --resume EXISTING (always uses the frozen controller and deadline).
"""
from __future__ import annotations
import argparse
import datetime
import hashlib
import importlib.util
import json
import math
import os
from pathlib import Path
import shutil
import subprocess
import sys
import time

HERE=Path(__file__).resolve().parent
REPO=HERE.parent
if str(HERE) not in sys.path:sys.path.insert(0,str(HERE))
from hybrid_scheduler import (SlotBudget,PipelineQueue,CohortQueue,queue_from_state,LEGACY_SAMPLING,COHORT_SAMPLING,
                              FAILURE_POLICIES,HALT_POLICY,RETIRE_POLICY)
from hybrid_registry import CandidateRegistry
from training_retention import LiveRetention
from training_storage import StorageAccounting
from training_case_cache import archive_retired_bundles


def validate_retention(config):
    if config is None:return
    if config.get('schema')!=1 or config.get('enabled') is not True:
        raise ValueError('retention requires schema1 and enabled=true')
    for key in ('soft_bytes','hard_bytes','history_limit_bytes','minimum_free_bytes'):
        if type(config.get(key)) is not int or config[key]<=0:raise ValueError('invalid retention '+key)
    if config['soft_bytes']>config['hard_bytes']:raise ValueError('soft storage budget exceeds hard budget')
    if not Path(config['history_root']).is_absolute():raise ValueError('history root must be absolute')


def module(name,path):
    spec=importlib.util.spec_from_file_location(name,path)
    value=importlib.util.module_from_spec(spec);spec.loader.exec_module(value);return value


nightly=module('hybrid_procedural',HERE/'run-procedural-training.py')
read=nightly.read
sha=nightly.sha_file


def persist(path,value):
    Path(path).parent.mkdir(parents=True,exist_ok=True)
    nightly.persist(path,value)


LEGACY_DISCLOSURE=('legacy_first_completed_v1 updates from the first completed experiences of each model version and discards later '
                   'completions, which over-represents short games (demonstrated in ACH-1170). Not yet replaced by default.')
COHORT_DISCLOSURE=('preselected_cohort_v1 freezes each update cohort before launch and waits for exactly that membership; the serial '
                   'dependency can leave pipeline slots without rollout work (evaluations still run). Not yet qualified by root.')


def sampling_contract(mode,failure_policy,max_attempts):
    if mode not in (LEGACY_SAMPLING,COHORT_SAMPLING):raise ValueError('unknown pipeline sampling mode')
    if mode==LEGACY_SAMPLING:
        if (failure_policy,max_attempts)!=(HALT_POLICY,2):raise ValueError('cohort options require preselected_cohort_v1 sampling')
        return dict(schema_version=1,mode=mode,disclosure=LEGACY_DISCLOSURE)
    if failure_policy not in FAILURE_POLICIES:raise ValueError('unknown cohort failure policy')
    if type(max_attempts) is not int or not 1<=max_attempts<=8:raise ValueError('cohort attempts must be 1..8')
    return dict(schema_version=1,mode=mode,failure_policy=failure_policy,max_attempts=max_attempts,qualified=False,disclosure=COHORT_DISCLOSURE)


def validate_budgets(batch,pipeline):
    if type(batch)!=int or batch<1 or type(pipeline)!=int or (pipeline!=0 and pipeline<2) or batch+pipeline>32:
        raise ValueError('batch slots must be positive; pipeline slots zero or >=2; total <=32')


def prepare(root,*,trainer,catalog,pools,initial_policy,sampling,stop_at,batch_workers=16,pipeline_workers=16,
            seed=20261026,update_episodes=32,panel_cases=16,job_seconds=1800,evaluation_interval_seconds=60,
            retention=None,role='training',pipeline_sampling=LEGACY_SAMPLING,cohort_failure_policy=HALT_POLICY,cohort_max_attempts=2,sampling_temperature=None):
    root=Path(root).resolve();validate_budgets(batch_workers,pipeline_workers)
    PipelineQueue('unused','unused',update_episodes)
    sampling_plan=sampling_contract(pipeline_sampling,cohort_failure_policy,cohort_max_attempts)
    if pipeline_sampling==COHORT_SAMPLING and not pipeline_workers:raise ValueError('cohort sampling requires pipeline workers')
    validate_retention(retention)
    if sampling_temperature is not None and (type(sampling_temperature) not in (int,float) or not math.isfinite(sampling_temperature) or sampling_temperature<=0):
        raise ValueError('sampling temperature must be positive finite')
    if role not in ('training','qualification'):raise ValueError('invalid session role')
    if root.exists():raise ValueError('experiment output must be new')
    deadline=nightly.parse_deadline(stop_at)
    if deadline<=time.time():raise ValueError('deadline is already past')
    if type(panel_cases)!=int or not 4<=panel_cases<=128:raise ValueError('panel requires 4..128 cases')
    for value in (job_seconds,evaluation_interval_seconds):
        if type(value) not in (int,float) or not math.isfinite(value) or value<=0:raise ValueError('time budgets must be positive finite seconds')
    nightly.validate_sampling(sampling)
    capabilities=subprocess.run([str(trainer),'--training-capabilities'],capture_output=True,text=True,timeout=30,
                                creationflags=getattr(subprocess,'CREATE_NO_WINDOW',0))
    if capabilities.returncode or json.loads(capabilities.stdout).get('pipeline_job_schema_version')!=1:
        raise ValueError('trainer does not support pipeline job schema 1')
    root.mkdir(parents=True)
    scripts=root/'frozen/scripts'
    for name in ('run-hybrid-training.py','hybrid_scheduler.py','hybrid_registry.py','run-procedural-training.py',
                 'procedural_telemetry.py','supervise-training.py','prepare-procedural-battles.py','movement_terrain.py',
                 'training_retention.py','training_storage.py','training_case_cache.py','training_history.py','training_sources.py'):
        nightly.frozen_copy(HERE/name,scripts/name)
    nightly.frozen_copy(HERE/'fixtures/bar-ground-movement-v1.json',scripts/'fixtures/bar-ground-movement-v1.json')
    executable=nightly.frozen_copy(trainer,root/'frozen/ach-train.exe')
    # The batch controller retains its own existing frozen/resume protocol.
    batch_options={} if sampling_temperature is None else dict(sampling_temperature=float(sampling_temperature))
    batch_root=nightly.prepare(root/'batch',trainer=executable,catalog=catalog,pools=pools,initial_policy=initial_policy,
        sampling=sampling,stop_at=stop_at,workers=batch_workers,seed=seed,iterations=1,
        episode_schedule='longest_estimated_work_first_v1',initial_phase_fusion='dev_train_first_rollout_v1',diagnostics=True,**batch_options)
    batch_plan=read(batch_root/'plan.json')
    batch_module=module('hybrid_prepare_batch',batch_plan['scripts']['run-procedural-training.py'])
    batch=batch_module.Campaign(batch_root)
    try:
        batch.prepare_batch();config=batch.state['pending']['config']
    finally:batch.lock.close()
    generator=module('hybrid_prepare_generator',scripts/'prepare-procedural-battles.py')
    panel_sampling=dict(sampling,cases=panel_cases,seed=nightly.batch_seed(seed,2**63))
    panel=generator.build(root/'panel',batch_plan['catalog'],batch_plan['pools'],**panel_sampling)
    panel_rows=[dict(id=f'case-{i:04d}',scenario=str((root/'panel'/case['file']).resolve()),seed=case['generation_seed'])
                for i,case in enumerate(panel['cases'])]
    snapshot=None
    if pipeline_workers:
        request=root/'pipeline/initialize.json';persist(request,dict(schema_version=1,operation='initialize',config=config))
        output=root/'pipeline/models/version-000000'
        output.parent.mkdir(parents=True,exist_ok=True)
        receipt=nightly.run_owned([executable,'--pipeline-job',str(request),'--out',str(output)],
                                 root/'pipeline/initialize-process',min(deadline,time.time()+60))
        if receipt['actual_exit_code']!=0:raise ValueError('pipeline initialization failed; inspect initialize-process')
        snapshot=str(output/'checkpoint.json')
        result=read(output/'result.json')
        if result['checkpoint_sha256']!=sha(snapshot) or result['model_version']!=0:raise ValueError('invalid initialized snapshot')
    plan=dict(schema_version=1,created_utc=nightly.utc(),stop_at=stop_at,deadline_epoch=deadline,trainer=executable,
        controller=str((scripts/'run-hybrid-training.py').resolve()),batch_workers=batch_workers,pipeline_workers=pipeline_workers,
        pipeline_sampling=sampling_plan,seed=seed,sampling=sampling,update_episodes=update_episodes,panel=panel_rows,job_seconds=job_seconds,
        evaluation_interval_seconds=evaluation_interval_seconds,minimum_free_bytes=10*2**30,maximum_artifact_bytes=12*2**30,
        initial_policy_sha256=sha(batch_plan['initial_policy']),training_scope='single-platoon whole-match PPO',
        capabilities=json.loads(capabilities.stdout))
    plan['role']=role
    if sampling_temperature is not None:plan['sampling_temperature']=float(sampling_temperature)
    plan['identities']=dict(trainer_sha256=sha(executable),catalog_sha256=sha(batch_plan['catalog']),
                            feature_identity='ach-platoon-features-v3',reward_identity='resource_value_v1')
    if retention:
        plan.update(retention=retention,maximum_artifact_bytes=retention['hard_bytes'],minimum_free_bytes=retention['minimum_free_bytes'])
        if retention.get('source_selection'):plan['source_selection']=retention['source_selection']
    plan['frozen_sha256']={str(p.resolve()):sha(p) for base in (root/'frozen',root/'batch/frozen',root/'panel')
                           for p in base.rglob('*') if p.is_file()}
    persist(root/'plan.json',plan)
    state=dict(schema_version=1,plan_sha256=sha(root/'plan.json'),stage='prepared',stop_reason=None,sequence=0,active={},
        pipeline=(CohortQueue(snapshot,sha(snapshot),update_episodes,actor_sha256=sha(Path(snapshot).with_name('actor.json')),
                              failure_policy=cohort_failure_policy,max_attempts=cohort_max_attempts)
                  if pipeline_sampling==COHORT_SAMPLING else PipelineQueue(snapshot,sha(snapshot),update_episodes)).snapshot() if snapshot else None,
        pipeline_case_sequence=0,pipeline_bundle=0,disabled={},failure_streaks={},failed_jobs=[],
        completed_jobs=0,last_evaluation={'batch':0,'pipeline':0},evaluation_failures={},max_observed_slots=0)
    persist(root/'state.json',state)
    registry=CandidateRegistry(root,[row['id'] for row in panel_rows])
    registry.publish('batch',0,batch_plan['initial_policy'])
    if snapshot:registry.publish('pipeline',0,Path(snapshot).with_name('actor.json'),snapshot)
    return root


class OwnedTask:
    def __init__(self,metadata,deadline):
        self.meta=metadata;self.deadline=deadline;self.started=time.monotonic();self.closed=False
        folder=Path(metadata['folder']);folder.mkdir(parents=True,exist_ok=False)
        self.stdout=(folder/'child.stdout.log').open('xb');self.stderr=(folder/'child.stderr.log').open('xb')
        self.process=None;self.job=None
        try:
            persist(folder/'prelaunch.json',dict(command=metadata['command'],deadline_epoch=deadline,
                                               executable_sha256=sha(metadata['command'][0]),started_utc=nightly.utc()))
            self.process=subprocess.Popen(metadata['command'],cwd=folder,stdin=subprocess.DEVNULL,stdout=self.stdout,
                stderr=self.stderr,creationflags=getattr(subprocess,'CREATE_NO_WINDOW',0),env=metadata['environment'])
            if self.process.poll() is None:self.job=nightly.attach_owned_job(self.process)
            identity=dict(pid=self.process.pid,started_utc=nightly.utc(),owned_job_kill_on_controller_exit=self.job is not None)
            if sys.platform=='win32':identity['creation_filetime']=nightly.creation_identity(int(self.process._handle))
            persist(folder/'start-process.json',identity)
        except BaseException:
            self.stop('controller_error');raise
    def poll(self):
        code=self.process.poll()
        if code is not None:return self.finish(dict(status='exited',actual_exit_code=self.process.wait(),deadline_reached=False))
        if time.time()>=self.deadline:return self.stop('deadline')
        if time.monotonic()-self.started>=self.meta['timeout']:return self.stop('timeout')
        return None
    def finish(self,receipt):
        receipt.update(pid=self.process.pid,finished_utc=nightly.utc(),exit_observation='owned Popen.wait() return value')
        receipt.update(cpu_seconds=self.cpu_seconds(),wall_seconds=time.monotonic()-self.started)
        persist(Path(self.meta['folder'])/'final-process.json',receipt);self.close();return receipt
    def cpu_seconds(self):
        if self.process is None or sys.platform!='win32':return None
        kernel=nightly.ctypes.WinDLL('kernel32',use_last_error=True)
        kernel.GetProcessTimes.argtypes=[nightly.wintypes.HANDLE]+[nightly.ctypes.POINTER(nightly.wintypes.FILETIME)]*4
        kernel.GetProcessTimes.restype=nightly.wintypes.BOOL
        values=[nightly.wintypes.FILETIME() for _ in range(4)]
        if not kernel.GetProcessTimes(int(self.process._handle),*(nightly.ctypes.byref(value) for value in values)):return None
        return sum((value.dwHighDateTime<<32)|value.dwLowDateTime for value in values[2:])/10_000_000
    def stop(self,reason):
        code=None
        if self.process is not None:
            if self.process.poll() is None:self.process.terminate()
            try:code=self.process.wait(timeout=10)
            except subprocess.TimeoutExpired:self.process.kill();code=self.process.wait(timeout=10)
        receipt=dict(status='controller_interrupted' if reason=='interrupted' else 'exited',controller_interrupted=reason=='interrupted',
                     actual_exit_code=code,deadline_reached=reason=='deadline',stop_reason=reason)
        if reason=='timeout':receipt.update(status='watchdog_stopped',watchdog={'reason':'batch_time_limit'})
        if self.process is None:self.close();return receipt
        return self.finish(receipt)
    def close(self):
        if not self.closed:
            self.closed=True
            if self.job is not None:self.job.close()
            self.stdout.close();self.stderr.close()


class HybridController:
    def __init__(self,root):
        self.root=Path(root).resolve();self.lock=nightly.OutputLock(self.root);self.batch=None;self.running={}
        try:
            self.plan=read(self.root/'plan.json');self.state=read(self.root/'state.json')
            if sha(self.root/'plan.json')!=self.state['plan_sha256']:raise ValueError('experiment plan changed')
            nightly.verify_files(self.plan['frozen_sha256'])
            if sha(__file__)!=self.plan['frozen_sha256'][self.plan['controller']]:raise ValueError('use the frozen experiment controller')
            validate_budgets(self.plan['batch_workers'],self.plan['pipeline_workers'])
            self.pipeline=queue_from_state(self.state['pipeline']) if self.state['pipeline'] else None
            # Plans without a declaration (all pre-ACH-1171 experiments) are legacy and keep their exact semantics.
            self.sampling_mode=(self.plan.get('pipeline_sampling') or {}).get('mode',LEGACY_SAMPLING)
            if self.pipeline and self.pipeline.state.get('sampling',LEGACY_SAMPLING)!=self.sampling_mode:
                raise ValueError('pipeline queue does not match the declared sampling mode')
            if self.pipeline and sha(self.pipeline.state['snapshot'])!=self.pipeline.state['snapshot_sha256']:raise ValueError('pipeline snapshot changed')
            self.registry=CandidateRegistry(self.root,[row['id'] for row in self.plan['panel']])
            batch_plan=read(self.root/'batch/plan.json')
            self.batch_module=module('hybrid_owned_batch',batch_plan['scripts']['run-procedural-training.py'])
            self.batch=self.batch_module.Campaign(self.root/'batch')
            self.generator=module('hybrid_generator',self.root/'frozen/scripts/prepare-procedural-battles.py')
            self.budget=SlotBudget(dict(batch=self.plan['batch_workers'],pipeline=self.plan['pipeline_workers']))
            self.last_status=-math.inf
            self.configure_storage()
        except BaseException:
            if self.batch:self.batch.lock.close()
            self.lock.close();raise
    def save(self):
        if self.pipeline:self.state['pipeline']=self.pipeline.snapshot()
        persist(self.root/'state.json',self.state)
    def configure_storage(self):
        config=self.plan.get('retention')
        self.retention=None;self.storage=None;self.storage_pressure=False;self._retention_noted=set()
        if config and config.get('enabled'):
            self.retention=LiveRetention(self.root,config)
            self.storage=StorageAccounting(self.root)
            self.state.setdefault('retention_commits',{})
    def retirement(self,path,disposition,source_snapshot=None,consumer_snapshot=None,consumer_job=None):
        if not getattr(self,'retention',None):return
        path=Path(path);folder=path.parent.parent
        key=str(folder.relative_to(self.root))
        if not (folder/'final-process.json').is_file():
            # Recovery may have a valid native commit marker and OS-proven dead
            # PID but no observed exit code. Learning can recover; GC cannot
            # invent deletion authority. Keep the bytes and explain why.
            self.state.setdefault('retention_unreclaimable',{})[key]='missing authoritative terminal receipt'
            return
        self.state.setdefault('retention_commits',{})[key]=dict(disposition=disposition,source_snapshot=source_snapshot,
            consumer_snapshot=consumer_snapshot,consumer_job=consumer_job)
    def retention_after_job(self,meta=None):
        if not getattr(self,'retention',None):return
        if meta:
            self.storage.note_tree(meta['folder'])
            if meta['kind']=='batch':self.storage.note_tree(Path(meta['output']).parent)
        if self.retention.summary()['pinned']:
            self.state['storage']=dict(self.retention.summary(),retained_session_bytes=self.storage.total_bytes,
                soft_bytes=self.plan['retention']['soft_bytes'],hard_bytes=self.plan['retention']['hard_bytes'],
                free_disk_bytes=shutil.disk_usage(self.root).free,backpressure=False,
                remaining_session_bytes=max(0,self.plan['retention']['hard_bytes']-self.storage.total_bytes))
            self.save()
            return
        commits=self.state.get('retention_commits',{})
        for key,value in list(commits.items()):
            if key in self._retention_noted:continue
            folder=self.root/key
            self.retention.note_completed(dict(folder=str(folder),disposition=value['disposition'],
                payloads=[str(folder/'output/experience.json')],source_snapshot=value.get('source_snapshot')),self.state)
            self._retention_noted.add(key)
        result=self.retention.sweep(self.state,force=True)
        for key in result['resolved_commits']:
            self.storage.forget(self.root/key/'output/experience.json')
            commits.pop(key,None);self._retention_noted.discard(key)
        if result['resolved_commits']:self.save()
        self.storage.note_tree(self.root/'retention')
        for name in ('state.json','registry.json','status.json'):self.storage.note_file(self.root/name)
        live=self.pipeline.snapshot() if self.pipeline else {}
        payloads={Path(x['path'])for x in live.get('ready',[])+(live.get('updating')or[])}
        working=sum(p.stat().st_size for p in payloads if p.is_file())+result['retained_bytes']
        self.storage_pressure=working>=self.plan['retention']['soft_bytes']
        self.state['storage']=dict(result,working_bytes=working,retained_session_bytes=self.storage.total_bytes,
            soft_bytes=self.plan['retention']['soft_bytes'],hard_bytes=self.plan['retention']['hard_bytes'],
            free_disk_bytes=shutil.disk_usage(self.root).free,backpressure=self.storage_pressure,
            remaining_session_bytes=max(0,self.plan['retention']['hard_bytes']-self.storage.total_bytes),
            unreclaimable_jobs=len(self.state.get('retention_unreclaimable',{})))
        self.save()
    def archive_case_cache(self):
        if not getattr(self,'retention',None):return
        current=self.state.get('pipeline_bundle',0)
        if getattr(self,'_last_archived_bundle',None)==current:return
        self.save()
        report=archive_retired_bundles(self.root,self.state,self.plan['retention']['history_root'])
        if report['archived_bundles']:
            for name in report['archives']:
                archive=Path(name);index=read(archive.with_suffix('.index.json'))
                for member in index['files']:self.storage.forget(self.root/index['source']/member)
                self.storage.note_file(archive);self.storage.note_file(archive.with_suffix('.index.json'))
            self.storage.note_file(self.root/'pipeline/case-history/pending.json')
        self._last_archived_bundle=current
        self.state['case_cache']=report;self.save()
    def launch(self,kind,branch,request,cost=1,extra=None):
        sequence=self.state['sequence'];self.state['sequence']+=1
        job_id=f'{branch}-{kind}-{sequence:08d}';folder=self.root/'jobs'/job_id
        output=folder/'output';environment=dict(os.environ)
        metadata=dict(id=job_id,kind=kind,branch=branch,cost=cost,folder=str(folder),output=str(output),
                      timeout=self.plan['job_seconds'],environment=environment,**(extra or {}))
        if kind=='batch':
            pending=self.batch.state['pending'];run=Path(pending['run']);output=run
            command=[self.plan['trainer']]
            if (run/'checkpoint.json').exists():
                remaining=self.batch_module.remaining_updates(read(run/'checkpoint.json'),pending['target_iterations'])
                command+=['--gradient-resume',str(run),'--iterations',str(remaining)]
            else:
                command+=['--gradient-config',pending['config'],'--out',str(run),'--iterations','1']
                if pending['source_run']:command+=['--gradient-fork',pending['source_run']]
            pending.update(job=str(folder),activity_file=str(folder/'activity.json'))
            self.batch.state.update(stage='training',stop_reason=None);self.batch.save()
            environment['ACH_TRAIN_ACTIVITY_FILE']=pending['activity_file'];metadata['output']=str(run)
        else:
            request=dict(schema_version=1,operation=kind,**request)
            if kind=='rollout':request['job_id']=job_id
            request_path=self.root/'requests'/f'{job_id}.json';persist(request_path,request)
            command=[self.plan['trainer'],'--pipeline-job',str(request_path),'--out',str(output)]
            metadata['request']=request
        metadata['command']=command
        # Do not serialize inherited environment variables (which may contain secrets).
        persisted={k:v for k,v in metadata.items() if k!='environment'}
        self.budget.acquire(job_id,branch,cost)
        if kind=='rollout' and self.cohort_mode:self.pipeline.launch_member(metadata['cohort_member'],job_id,time.time())
        self.state['active'][job_id]=persisted;self.save()
        try:self.running[job_id]=OwnedTask(metadata,self.plan['deadline_epoch'])
        except BaseException:
            self.budget.release(job_id);raise
        if getattr(self,'storage',None):
            self.storage.note_tree(folder)
            if kind!='batch':self.storage.note_file(request_path)
        self.state['max_observed_slots']=max(self.state['max_observed_slots'],self.budget.used());self.save()
    def publish_batch(self):
        completed=self.batch.state['completed']
        if not completed:return
        last=completed[-1];checkpoint=Path(last['run'])/'checkpoint.json'
        path=self.root/'batch-actors'/f'update-{len(completed):06d}.json';actor=read(checkpoint)['actor']
        if not path.exists():persist(path,actor)
        elif read(path)!=actor:raise ValueError('published batch actor changed')
        published=self.registry.publish('batch',len(completed),path,checkpoint)
        if getattr(self,'storage',None):
            self.storage.note_file(path)
            if isinstance(published,dict):self.storage.note_tree(Path(published['actor']).parent)
            for name in ('state.json','status.json','latest-learner-policy.json','latest-batch-best-policy.json'):
                self.storage.note_file(self.root/'batch'/name)
        self.supersede('batch')
    def supersede(self,branch):
        superseded=self.registry.supersede_unstarted(branch,keep=1)
        if superseded:self.state.setdefault('superseded_candidates',0);self.state['superseded_candidates']+=len(superseded)
    def succeeded(self,meta):
        kind=meta['kind'];output=Path(meta['output'])
        if kind=='batch':
            if self.batch.state['pending']:
                self.batch.finish(read(Path(meta['folder'])/'final-process.json'))
            self.publish_batch()
        else:
            result=read(output/'result.json')
            if result.get('schema_version')!=1 or result.get('operation')!=kind:raise ValueError('wrong native job result')
            if kind=='rollout':
                if result['snapshot_sha256']!=sha(meta['request']['snapshot']) or result['job_id']!=meta['id']:raise ValueError('rollout identity changed')
                if self.cohort_mode:
                    member_id,_=self.pipeline._find(meta['id'])
                    self.verify_member_inputs(member_id)
                    accepted=self.pipeline.complete(meta['id'],result['snapshot_sha256'],output/'experience.json',result['native_ticks'],now=time.time())
                else:accepted=self.pipeline.complete(meta['id'],result['snapshot_sha256'],output/'experience.json',result['native_ticks'])
                if not accepted and not (self.cohort_mode and self.pipeline.is_unused(meta['id'])):
                    self.retirement(output/'experience.json','stale',result['snapshot_sha256'])
            elif kind=='update':
                snapshot=output/'checkpoint.json'
                if result['checkpoint_sha256']!=sha(snapshot) or result['actor_sha256']!=sha(output/'actor.json'):raise ValueError('updated snapshot changed')
                if result['model_version']!=self.pipeline.state['version'] or result['checkpoint_sha256']!=self.pipeline.state['snapshot_sha256']:
                    selected={x['job_id']for x in self.pipeline.state['updating']}
                    old_ready=list(self.pipeline.state['ready']);old_snapshot=self.pipeline.state['snapshot_sha256']
                    if self.cohort_mode:self.pipeline.commit_update(snapshot,result['checkpoint_sha256'],result['model_version'],actor_sha256=result['actor_sha256'])
                    else:self.pipeline.commit_update(snapshot,result['checkpoint_sha256'],result['model_version'])
                    for item in old_ready:self.retirement(item['path'],'consumed' if item['job_id']in selected else 'stale',
                        old_snapshot,result['checkpoint_sha256'],meta['id'])
                published=self.registry.publish('pipeline',result['model_version'],output/'actor.json',snapshot)
                if getattr(self,'storage',None)and isinstance(published,dict):self.storage.note_tree(Path(published['actor']).parent)
                self.supersede('pipeline')
            elif kind=='evaluate':
                if result['policy_sha256']!=sha(meta['request']['policy']):raise ValueError('evaluation actor changed')
                self.registry.record(meta['candidate_id'],meta['case_id'],result)
        self.state['failure_streaks'][meta['branch']]=0
        self.state['completed_jobs']+=1
    @property
    def cohort_mode(self):return isinstance(self.pipeline,CohortQueue)
    def cohort_disposition(self):
        """Apply the declared failed-cohort disposition; never substitute members or update from a partial cohort."""
        queue=self.pipeline
        if queue.halted():
            failure=queue.state['cohort']['failure']
            self.state['disabled'].setdefault('pipeline',f'cohort {queue.state["cohort"]["index"]} permanently failed ({failure["member_id"]}); '
                f'{HALT_POLICY}: no partial update, no replacement; inspect failed_jobs and pipeline cohort')
            return
        paths=queue.close_failed(time.time())
        if paths is not None:
            for path in paths:self.retirement(path,'stale',queue.state['snapshot_sha256'])
            self.state.setdefault('retired_cohorts',[]).append(queue.state['cohort_history'][-1]);self.save()
    def failed(self,meta,receipt):
        self.state['failed_jobs'].append(dict(job=meta,receipt=receipt,utc=nightly.utc()))
        branch=meta['branch'];kind=meta['kind']
        if kind=='evaluate':
            key=meta['candidate_id']+':'+meta['case_id']
            self.state.setdefault('evaluation_failures',{})[key]=self.state.get('evaluation_failures',{}).get(key,0)+1
            if self.state['evaluation_failures'][key]>=2:
                self.registry.fail_evaluation(meta['candidate_id'],meta['case_id'],
                    'evaluation retry limit reached: '+json.dumps(receipt,sort_keys=True,allow_nan=False))
            return
        if kind=='rollout' and self.cohort_mode:
            self.pipeline.fail(meta['id'],json.dumps(receipt,sort_keys=True,allow_nan=False,default=str),time.time())
            self.cohort_disposition()
            # Cohort member budgets own retries and the explicit whole-cohort
            # failure policy; the legacy streak must not bypass that contract.
            return
        streak=self.state['failure_streaks'].get(branch,0)+1;self.state['failure_streaks'][branch]=streak
        if kind=='batch' and receipt.get('status')=='watchdog_stopped':self.batch.abandon_stalled_batch(receipt)
        elif kind=='batch':self.state['disabled'][branch]='native batch failure; inspect failed_jobs'
        elif kind=='update':self.state['disabled'][branch]='native update failure; inspect failed_jobs'
        if streak>=3:self.state['disabled'][branch]='three consecutive native failures/timeouts'
    def account_resources(self,meta,receipt):
        if meta.get('resources_accounted'):return
        records=self.state.setdefault('native_resources',{})
        record=records.setdefault(meta['branch'],dict(cpu_seconds=0.0,wall_seconds=0.0,jobs=0,unmeasured_jobs=0))
        cpu=receipt.get('cpu_seconds');wall=receipt.get('wall_seconds')
        if type(cpu) in (int,float) and math.isfinite(cpu) and cpu>=0:record['cpu_seconds']+=cpu
        else:record['unmeasured_jobs']+=1
        if type(wall) in (int,float) and math.isfinite(wall) and wall>=0:record['wall_seconds']+=wall
        record['jobs']+=1;meta['resources_accounted']=True
    def recover(self):
        for job_id,meta in list(self.state['active'].items()):
            folder=Path(meta['folder']);identity=read(folder/'start-process.json') if (folder/'start-process.json').exists() else None
            receipt=read(folder/'final-process.json') if (folder/'final-process.json').exists() else None
            observed_exit=(isinstance(receipt,dict) and type(receipt.get('actual_exit_code')) is int
                           and receipt.get('exit_observation')=='owned Popen.wait() return value')
            if (folder/'prelaunch.json').exists() and identity is None and not observed_exit:
                # A native result marker proves output publication, not process exit.
                # Without a saved identity we cannot safely inspect or kill by PID.
                raise ValueError('ambiguous prelaunch ownership; refusing replacement work; inspect '+str(folder))
            if identity and sys.platform=='win32':
                alive,creation=nightly.recorded_process_state(identity['pid'])
                if alive and (creation is None or identity.get('creation_filetime') is None or creation==identity['creation_filetime']):
                    raise ValueError('prior owned job is still active or unknown; refusing duplicate work')
            self.account_resources(meta,receipt or {})
            if meta['kind']=='batch':
                self.batch.recover();self.publish_batch()
            elif (Path(meta['output'])/'result.json').exists():
                # Native writes this immutable commit marker only after all successful artifacts.
                self.succeeded(meta)
            elif receipt and not receipt.get('controller_interrupted') and not receipt.get('deadline_reached'):
                self.failed(meta,receipt)
            elif meta['kind']=='update':self.pipeline.state['updating']=None
            elif meta['kind']=='rollout' and self.cohort_mode:self.pipeline.release(job_id,time.time())
            self.state['active'].pop(job_id);self.save()
            self.retention_after_job(meta)
        # A crash can occur between staging experience and publishing the child launch.
        if self.pipeline and self.pipeline.state['updating'] and not any(meta['kind']=='update' for meta in self.state['active'].values()):
            self.pipeline.state['updating']=None;self.save()
        if self.cohort_mode:
            if self.pipeline.state['cohort'] is not None:
                for member in self.pipeline.state['cohort']['members']:
                    self.verify_member_inputs(member['member_id'])
            if self.pipeline.release_unowned(set(self.state['active']),time.time()):self.save()
            # Time between controller sessions is not pipeline idle time.
            if 'pipeline_idle' in self.state:self.state['pipeline_idle']['last_sample']=None
            self.cohort_disposition()
    def next_case(self):
        sequence=self.state['pipeline_case_sequence']
        # Number of train cases is derived from the actual generator manifest (not assumed below).
        folder=self.root/'pipeline/cases'/f'bundle-{self.state["pipeline_bundle"]:06d}'
        if not (folder/'manifest.json').exists():
            settings=dict(self.plan['sampling'],seed=nightly.batch_seed(self.plan['seed'],self.state['pipeline_bundle']))
            self.generator.build(folder,self.batch.plan['catalog'],self.batch.plan['pools'],**settings)
            if getattr(self,'storage',None):self.storage.note_tree(folder)
        manifest=read(folder/'manifest.json');cases=[case for case in manifest['cases'] if case['partition']=='train']
        if sequence>=len(cases):
            self.state['pipeline_case_sequence']=0;self.state['pipeline_bundle']+=1;return self.next_case()
        case=cases[sequence];self.state['pipeline_case_sequence']+=1
        return str((folder/case['file']).resolve()),case['generation_seed']
    def next_evaluation(self,branch):
        candidates=self.registry.pending(branch)
        active={(job.get('candidate_id'),job.get('case_id')) for job in self.state['active'].values() if job['kind']=='evaluate'}
        # Finish a started panel before opening another; queued unstarted candidates may be superseded.
        candidates.sort(key=lambda candidate:(candidate['status']!='evaluating',-candidate['version']))
        for candidate in candidates:
            started=candidate['status']=='evaluating'
            if not started and time.time()-self.state['last_evaluation'][branch]<self.plan['evaluation_interval_seconds']:continue
            for case in self.plan['panel']:
                key=candidate['id']+':'+case['id']
                if case['id'] in candidate['results'] or (candidate['id'],case['id']) in active or self.state['evaluation_failures'].get(key,0)>=2:continue
                self.registry.start_evaluation(candidate['id'])
                if not started:self.state['last_evaluation'][branch]=time.time()
                return dict(policy=candidate['actor'],scenario=case['scenario'],seed=case['seed'],side=0,reward_profile='resource_value_v1'),dict(candidate_id=candidate['id'],case_id=case['id'])
        return None
    def schedule_pipeline(self):
        if not self.pipeline or 'pipeline' in self.state['disabled'] or self.budget.free('pipeline')==0:return
        if self.cohort_mode:return self.schedule_cohort_pipeline()
        # One call launches at most one job; the outer loop repeats while slots remain.
        if self.pipeline.can_update():
            paths=self.pipeline.begin_update();self.save()
            self.launch('update','pipeline',dict(snapshot=self.pipeline.state['snapshot'],experiences=paths));return
        # Leave at least half of this branch available for collecting/learning.
        eval_count=sum(job['kind']=='evaluate' and job['branch']=='pipeline' for job in self.state['active'].values())
        evaluation=self.next_evaluation('pipeline') if eval_count<max(1,self.plan['pipeline_workers']//4) else None
        if evaluation and eval_count<max(1,self.plan['pipeline_workers']//4):
            request,extra=evaluation;self.launch('evaluate','pipeline',request,extra=extra);return
        if getattr(self,'storage_pressure',False) and any(j['kind']=='rollout'for j in self.state['active'].values()):return
        scenario,seed=self.next_case()
        self.launch('rollout','pipeline',dict(snapshot=self.pipeline.state['snapshot'],scenario=scenario,seed=seed,
            sampler_seed=nightly.batch_seed(self.plan.get('seed',19),self.state['sequence'])))
    def verify_member_inputs(self,member_id):
        self.pipeline.verify_cohort()
        member=next(row for row in self.pipeline.state['cohort']['members'] if row['member_id']==member_id)
        nightly.verify_files(member.get('input_sha256',{member['scenario']:member['scenario_sha256']}))
    def cohort_input_hashes(self,scenario):
        scenario=Path(scenario).resolve(strict=True)
        value=read(scenario)
        if not isinstance(value,dict):raise ValueError('cohort scenario must be a JSON object')
        files={str(scenario):sha(scenario)}
        for field in ('map_path','catalog_path'):
            if value.get(field) is not None:
                path=Path(value[field])
                if not path.is_absolute():path=scenario.parent/path
                path=path.resolve(strict=True)
                if not path.is_relative_to(self.root):raise ValueError('cohort input escapes its frozen run')
                files[str(path)]=sha(path)
        return files
    def open_cohort(self):
        """Freeze the next cohort (cases, seeds, parent hashes) durably before any member is launched."""
        queue=self.pipeline;index=queue.state['cohort_index'];members=[]
        for member in range(queue.state['target']):
            scenario,seed=self.next_case()
            members.append(dict(scenario=scenario,scenario_sha256=sha(scenario),input_sha256=self.cohort_input_hashes(scenario),seed=seed,
                                sampler_seed=nightly.batch_seed(self.plan.get('seed',19),f'cohort:{index}:{member}')))
        cohort=queue.open_cohort(members,time.time())
        manifest=self.root/'pipeline/cohorts'/f'cohort-{index:06d}.json'
        # A crash between this write and the state save replays the same deterministic draws, so an existing file must match.
        if manifest.exists():
            if read(manifest).get('cohort_sha256')!=cohort['cohort_sha256']:raise ValueError('frozen cohort manifest changed')
        else:persist(manifest,dict(schema_version=1,sampling=COHORT_SAMPLING,index=index,cohort_sha256=cohort['cohort_sha256'],
                                  parent=cohort['parent'],members=cohort['members']))
        self.save()
    def schedule_cohort_pipeline(self):
        queue=self.pipeline;workers=self.plan['pipeline_workers']
        if queue.can_update():
            for member in queue.state['cohort']['members']:self.verify_member_inputs(member['member_id'])
            paths=queue.begin_update();self.save()
            self.launch('update','pipeline',dict(snapshot=queue.state['snapshot'],experiences=paths));return
        eval_count=sum(job['kind']=='evaluate' and job['branch']=='pipeline' for job in self.state['active'].values())
        if eval_count<max(1,workers//4):
            evaluation=self.next_evaluation('pipeline')
            if evaluation:
                request,extra=evaluation;self.launch('evaluate','pipeline',request,extra=extra);return
        pressure=getattr(self,'storage_pressure',False) and any(j['kind']=='rollout' for j in self.state['active'].values())
        if not pressure and not queue.halted():
            if queue.state['cohort'] is None and queue.state['updating'] is None:self.open_cohort()
            member=queue.next_launchable()
            if member:
                self.verify_member_inputs(member['member_id'])
                self.launch('rollout','pipeline',dict(snapshot=queue.state['snapshot'],scenario=member['scenario'],seed=member['seed'],
                    sampler_seed=member['sampler_seed']),extra=dict(cohort_member=member['member_id'],cohort_index=queue.state['cohort_index']));return
        # Waiting on a cohort or the learner: spend the free slots on pipeline evaluations rather than idling them.
        evaluation=self.next_evaluation('pipeline')
        if evaluation:
            request,extra=evaluation;self.launch('evaluate','pipeline',request,extra=extra)
    def idle_reason(self):
        queue=self.pipeline
        if queue.halted():return 'cohort_failed_halted'
        if queue.state['updating'] is not None:return 'learner_running_no_eligible_evaluation'
        if queue.state['cohort'] is not None and queue.state['cohort']['status']=='collecting' and queue.next_launchable() is None:
            return 'cohort_members_running_no_eligible_evaluation'
        if getattr(self,'storage_pressure',False):return 'storage_pressure'
        return 'no_eligible_work'
    def account_idle(self,now):
        """Attribute unused pipeline slot-seconds to a named cause (cohort mode only; legacy accounting is unchanged)."""
        record=self.state.setdefault('pipeline_idle',dict(last_sample=None,slot_seconds={},busy_slot_seconds=0.0))
        last=record['last_sample'];record['last_sample']=now
        if last is None or now<=last:return
        free=self.budget.free('pipeline');used=self.budget.used('pipeline');span=now-last
        record['busy_slot_seconds']+=used*span
        if free>0:
            reason=self.idle_reason();record['slot_seconds'][reason]=record['slot_seconds'].get(reason,0.0)+free*span
    def schedule_batch(self):
        if 'batch' in self.state['disabled'] or self.budget.free('batch')==0:return
        if any(job['kind']=='batch' for job in self.state['active'].values()):return
        evaluation=self.next_evaluation('batch')
        if evaluation:
            request,extra=evaluation;self.launch('evaluate','batch',request,extra=extra);return
        if self.budget.used('batch'):return
        if not self.batch.state['pending']:
            self.batch.prepare_batch()
            if getattr(self,'storage',None):self.storage.note_tree(self.batch.state['pending']['folder'])
        self.launch('batch','batch',{},cost=self.plan['batch_workers'])
    def cohort_label(self):
        if not self.cohort_mode:return ''
        cohort=self.pipeline.report().get('cohort')
        if not cohort:return 'cohort none; '
        return f'cohort {cohort["index"]} {cohort["status"]} {cohort["complete"]}/{cohort["size"]} running {len(cohort["running"])}; '
    def status(self,force=False):
        now=time.time()
        if not force and now-self.last_status<15:return
        self.last_status=now
        ranked=self.registry.ranked();comparison={}
        for candidate in ranked:
            branch=candidate['branch']
            if branch not in comparison:
                comparison[branch]=dict(candidate_id=candidate['id'],version=candidate['version'],mean_score=candidate['mean_score'],
                    success_rate=sum(result['success'] for result in candidate['results'].values())/len(self.plan['panel']))
        current_cpu={branch:record['cpu_seconds'] for branch,record in self.state.get('native_resources',{}).items()}
        for task in self.running.values():
            cpu=task.cpu_seconds()
            if cpu is not None:current_cpu[task.meta['branch']]=current_cpu.get(task.meta['branch'],0)+cpu
        total_cpu=sum(current_cpu.values());previous=getattr(self,'cpu_status_sample',None);cpu_percent=None
        if previous and now>previous[0]:cpu_percent=100*(total_cpu-previous[1])/(now-previous[0])/sum(self.budget.limits.values())
        self.cpu_status_sample=(now,total_cpu)
        pending=self.batch.state['pending'];batch_activity=None
        if pending and pending.get('activity_file'):batch_activity,_=nightly.telemetry.read_optional(pending['activity_file'],retries=1)
        state=dict(schema_version=1,updated_utc=nightly.utc(),stage=self.state['stage'],stop_reason=self.state['stop_reason'],
            seconds_remaining=max(0,self.plan['deadline_epoch']-now),slot_capacity=self.budget.limits,
            occupied_slots={branch:self.budget.used(branch) for branch in self.budget.limits},
            max_observed_slots=self.state['max_observed_slots'],batch_updates=len(self.batch.state['completed']),
            pipeline=self.pipeline.snapshot() if self.pipeline else None,disabled=self.state['disabled'],
            failed_jobs=len(self.state['failed_jobs']),qualified_candidates=len(ranked),comparison=comparison,
            native_cpu_seconds=current_cpu,native_cpu_percent_of_slot_budget=cpu_percent,
            batch_phase_activity=batch_activity,last_completion_utc=self.state.get('last_completion_utc',{}),
            candidate_statuses={status:sum(c['status']==status for c in self.registry.snapshot()['candidates'].values())
                              for status in ('pending','evaluating','qualified','superseded','failed')},production_promoted=False)
        state['pipeline_sampling']=self.plan.get('pipeline_sampling') or dict(schema_version=1,mode=LEGACY_SAMPLING,disclosure=LEGACY_DISCLOSURE,declared=False)
        if self.cohort_mode:
            state['pipeline_cohort']=dict(self.pipeline.report(now),occupied_pipeline_slots=self.budget.used('pipeline'),
                pipeline_slot_capacity=self.budget.limits['pipeline'],idle=self.state.get('pipeline_idle'),
                active_jobs_by_kind={kind:sum(j['kind']==kind and j['branch']=='pipeline' for j in self.state['active'].values())
                                     for kind in ('rollout','evaluate','update')})
        if self.plan.get('retention'):state['storage']=self.state.get('storage',{})
        persist(self.root/'status.json',state)
        if getattr(self,'storage',None):self.storage.note_file(self.root/'status.json')
        p=state['pipeline'] or {}
        cpu_label='measuring' if cpu_percent is None else f'{cpu_percent:.0f}%'
        disk=state.get('storage',{})
        disk_label=(f'; retained {disk.get("retained_session_bytes",0)/2**30:.2f}GiB, '
                    f'reclaimed {disk.get("reclaimed_bytes",0)/2**30:.2f}GiB'+(' PINNED'if disk.get('pinned')else'')) if disk else ''
        print(f'hybrid: batch {state["batch_updates"]} updates; pipeline {p.get("updates",0)} updates, '
              f'{len(p.get("ready",[]))} queued, {p.get("discarded_experiences",0)} discarded; '
              f'{self.cohort_label()}occupied slots {state["occupied_slots"]}; native CPU {cpu_label}; qualified {state["qualified_candidates"]}; '
              f'{state["seconds_remaining"]:.0f}s remaining; {state["stage"]} {state["stop_reason"] or ""}{disk_label}',flush=True)
    def run(self):
        reason='deadline';code=0
        try:
            self.recover();self.state.update(stage='running',stop_reason=None);self.save();self.retention_after_job();last_inventory=-math.inf
            while time.time()<self.plan['deadline_epoch']:
                if shutil.disk_usage(self.root).free<self.plan['minimum_free_bytes']:reason='low_disk';code=1;break
                if time.monotonic()-last_inventory>=30:
                    last_inventory=time.monotonic()
                    if getattr(self,'storage',None):
                        for job in self.state['active'].values():
                            self.storage.note_tree(job['folder'])
                            self.storage.note_tree(job['output'])
                    self.archive_case_cache()
                    total=self.storage.total_bytes if getattr(self,'storage',None) else sum(p.stat().st_size for p in self.root.rglob('*') if p.is_file())
                    if total>self.plan['maximum_artifact_bytes']:
                        reason='artifact_limit';code=1;break
                    if self.plan.get('retention') and total+self.plan['retention'].get('history_base_bytes',0)>self.plan['retention']['history_limit_bytes']:
                        reason='history_limit';code=1;break
                for job_id,task in list(self.running.items()):
                    receipt=task.poll()
                    if receipt is None:continue
                    meta=self.state['active'][job_id]
                    self.account_resources(meta,receipt)
                    if receipt['actual_exit_code']==0:self.succeeded(meta)
                    else:self.failed(meta,receipt)
                    self.state.setdefault('last_completion_utc',{})[meta['branch']]=nightly.utc()
                    self.budget.release(job_id);self.running.pop(job_id);self.state['active'].pop(job_id);self.save()
                    self.retention_after_job(meta)
                if self.cohort_mode:self.cohort_disposition()
                for branch in ('batch','pipeline'):
                    schedule=self.schedule_batch if branch=='batch' else self.schedule_pipeline
                    for _ in range(self.budget.free(branch)):
                        before=self.budget.used(branch);schedule()
                        if self.budget.used(branch)==before:break
                if self.cohort_mode:self.account_idle(time.time())
                if len(self.state['disabled'])>=len([v for v in self.budget.limits.values() if v]):reason='all_branches_failed';code=1;break
                self.status();time.sleep(.1)
        except KeyboardInterrupt:reason='interrupted';code=130
        except (OSError,ValueError,KeyError,TypeError) as error:
            reason='controller_error';code=1;self.state['error']=nightly.telemetry.error_context(error,'HybridController.run')
        finally:
            for job_id,task in list(self.running.items()):
                receipt=task.stop('deadline' if reason=='deadline' else 'interrupted')
                self.account_resources(self.state['active'][job_id],receipt)
            self.running.clear();self.budget.jobs.clear()
            if reason=='deadline':
                # Owned processes have exited. Reconcile their immutable commit
                # markers before declaring the session closed or archivable.
                self.recover()
            self.state.update(stage='stopped',stop_reason=reason);self.save();self.status(True)
            self.batch.lock.close();self.lock.close()
        self.post_stop_maintenance(reason)
        return code

    def post_stop_maintenance(self,reason):
        """ACH-1176: managed-history compaction is deferred, never run inside the deadline-bounded exit.

        The campaign already stopped and recorded its final state. Walking every managed run took longer than the
        wrapper's cleanup grace (the ACH-1173 launcher was killed before it could write its receipt), so the
        controller records an explicit durable `deferred` receipt instead. The next managed launch runs
        `compact_managed_sessions` in its preflight (with progress output); pending archives stay retryable.
        """
        if not(self.plan.get('retention') and self.plan.get('role','training')=='training' and reason=='deadline'):return None
        receipt=dict(schema_version=1,status='deferred',stop_reason=reason,deferred_utc=nightly.utc(),
            history_root=self.plan['retention']['history_root'],
            reason='history compaction was not run inside the deadline-bounded exit; the next managed launch preflight runs it')
        persist(self.root/'history-maintenance.json',receipt)
        return receipt


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    mode=parser.add_mutually_exclusive_group(required=True);mode.add_argument('--out',type=Path);mode.add_argument('--resume',type=Path)
    parser.add_argument('--stop-at');parser.add_argument('--prepare-only',action='store_true')
    parser.add_argument('--trainer',type=Path);parser.add_argument('--catalog',type=Path);parser.add_argument('--pools',type=Path)
    parser.add_argument('--initial-policy',type=Path);parser.add_argument('--sampling-config',type=Path)
    parser.add_argument('--batch-workers',type=int);parser.add_argument('--pipeline-workers',type=int)
    parser.add_argument('--seed',type=int);parser.add_argument('--update-episodes',type=int)
    parser.add_argument('--panel-cases',type=int);parser.add_argument('--job-seconds',type=float)
    parser.add_argument('--evaluation-interval-seconds',type=float)
    parser.add_argument('--retention-config',type=Path)
    parser.add_argument('--role',choices=('training','qualification'))
    parser.add_argument('--pipeline-sampling',choices=(LEGACY_SAMPLING,COHORT_SAMPLING),
        help='default legacy_first_completed_v1 (completion-time biased); preselected_cohort_v1 is opt-in and not yet qualified')
    parser.add_argument('--cohort-failure-policy',choices=FAILURE_POLICIES);parser.add_argument('--cohort-max-attempts',type=int)
    parser.add_argument('--sampling-temperature',type=float)
    args=parser.parse_args()
    if sys.platform!='win32':parser.error('owned native jobs require Windows')
    overrides=[key for key,value in vars(args).items() if key not in ('resume','out','prepare_only') and value is not None]
    if args.resume and (overrides or args.prepare_only):parser.error('resume uses frozen inputs, controls and absolute deadline')
    try:
        if args.out:
            required=('trainer','catalog','pools','initial_policy','sampling_config','stop_at')
            if any(getattr(args,key) is None for key in required):parser.error('preparation requires trainer/catalog/pools/initial-policy/sampling-config/stop-at')
            options={key:getattr(args,key) for key in ('batch_workers','pipeline_workers','seed','update_episodes','panel_cases','job_seconds','evaluation_interval_seconds') if getattr(args,key) is not None}
            if args.retention_config:options['retention']=read(args.retention_config)
            if args.role:options['role']=args.role
            for key in ('pipeline_sampling','cohort_failure_policy','cohort_max_attempts','sampling_temperature'):
                if getattr(args,key) is not None:options[key]=getattr(args,key)
            root=prepare(args.out,trainer=args.trainer,catalog=args.catalog,pools=args.pools,initial_policy=args.initial_policy,
                         sampling=read(args.sampling_config),stop_at=args.stop_at,**options)
            if args.prepare_only:print(root,flush=True);return 0
        else:root=args.resume.resolve()
        plan=read(root/'plan.json');nightly.verify_files(plan['frozen_sha256'])
        if Path(__file__).resolve()!=Path(plan['controller']).resolve():
            return subprocess.call([sys.executable,'-B',plan['controller'],'--resume',str(root)],stdout=sys.stdout,stderr=sys.stderr,
                                   creationflags=getattr(subprocess,'CREATE_NO_WINDOW',0))
        return HybridController(root).run()
    except (OSError,ValueError,KeyError,TypeError,subprocess.SubprocessError) as error:parser.exit(1,f'hybrid-training: {error}\n')


if __name__=='__main__':raise SystemExit(main())
