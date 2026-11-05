"""ACH-1225 fixed-bundle PPO: prepare/check launch nothing; run requires a pinned root contract.

Only the NEW output is managed. Historical campaigns, history and pins are never opened for mutation.
"""
from __future__ import annotations
import argparse
import concurrent.futures
import datetime
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import shutil
import struct
import subprocess
import sys
import threading
import time

HERE = Path(__file__).resolve().parent
TRAIN_CUTOFF = '2026-11-03T12:45:00+00:00'
FINAL_CUTOFF = '2026-11-03T13:00:00+00:00'


def read(path): return json.loads(Path(path).read_text(encoding='utf-8-sig'))
def raw(value): return (json.dumps(value, sort_keys=True, indent=2, allow_nan=False) + '\n').encode()
def sha(path): return hashlib.sha256(Path(path).read_bytes()).hexdigest()
def stamp(): return datetime.datetime.now(datetime.timezone.utc).isoformat()
def epoch(value): return datetime.datetime.fromisoformat(value).timestamp()
def parameter_bytes(actor):return b''.join(struct.pack('<f',x) for x in actor['parameters'])
def persist(path, value):
    path = Path(path); temp = path.with_name(path.name + '.tmp')
    temp.write_bytes(raw(value)); temp.replace(path)


def load(name, path):
    spec = importlib.util.spec_from_file_location(name, path)
    module = importlib.util.module_from_spec(spec); spec.loader.exec_module(module)
    return module


def verify(pins):
    for path, expected in pins.items():
        if not Path(path).is_file() or sha(path) != expected: raise ValueError('changed frozen input: ' + path)


def accounting(train, dev, final, iterations):
    startup = 2 * train + dev
    return dict(startup=startup, gate=startup + train + dev, continuation=(iterations-1)*(train+dev),
                final=2*final, total=startup+iterations*(train+dev)+2*final, attempts=2+2*final)


def isolated(exposed, final):
    return not ({r['seed'] for r in exposed} & {r['seed'] for r in final}
                or {r['sha256'] for r in exposed} & {r['sha256'] for r in final})


def headroom(initial, checkpoint, row):
    counts = row.get('actor_advantage') or {}
    checks = dict(eligible=counts.get('eligible', 0) > 0, nonzero_credit=counts.get('raw_nonzero', 0) > 0,
                  actor_adam_advanced=checkpoint['actor_optimizer']['step'] > initial['actor_optimizer']['step'],
                  actor_parameters_changed=parameter_bytes(checkpoint['actor']) != parameter_bytes(initial['actor']),
                  exactly_one_iteration=checkpoint['completed_iterations'] == 1)
    return dict(passed=all(checks.values()), checks=checks, actor_advantage=counts,
                interpretation='mechanism headroom only; no tactical improvement or promotion established')


class Ledger:
    def __init__(self, path, attempts, episodes):
        self.path = Path(path); self.max_attempts = attempts; self.max_episodes = episodes
        self.attempts = self.episodes = 0; self.lock = threading.Lock(); self.previous = '0'*64
        if self.path.exists(): raise ValueError('existing ledger: automatic resume/retry forbidden')

    def append(self, event, **fields):
        with self.lock:
            value = dict(event=event, utc=stamp(), previous_sha256=self.previous, **fields)
            data = (json.dumps(value,sort_keys=True,allow_nan=False)+'\n').encode()
            with self.path.open('ab') as stream: stream.write(data); stream.flush(); os.fsync(stream.fileno())
            self.previous = hashlib.sha256(data).hexdigest()

    def charge(self, key, episodes):
        with self.lock:
            if self.attempts+1 > self.max_attempts or self.episodes+episodes > self.max_episodes:
                raise ValueError('prospective attempt/episode limit')
            self.attempts += 1; self.episodes += episodes
        self.append('charge', key=key, charged_episodes=episodes, total_charged_episodes=self.episodes,
                    attempts=self.attempts, refund_allowed=False)


def prepare(args):
    out = args.out.resolve()
    if out.exists(): raise ValueError('prepare needs a NEW directory')
    for path in (args.trainer, args.catalog, args.pools, args.actor): path.resolve(strict=True)
    out.mkdir(parents=True); frozen = out/'frozen'; frozen.mkdir()
    scripts = frozen/'scripts'; scripts.mkdir()
    for name in ('overnight_fixed_training.py', 'run-procedural-training.py', 'procedural_telemetry.py',
                 'supervise-training.py', 'prepare-procedural-battles.py', 'movement_terrain.py'):
        shutil.copyfile(HERE/name, scripts/name)
    (scripts/'fixtures').mkdir()
    shutil.copyfile(HERE/'fixtures/bar-ground-movement-v1.json', scripts/'fixtures/bar-ground-movement-v1.json')
    for path, name in ((args.trainer,'ach-train.exe'), (args.catalog,'catalog.json'),
                       (args.pools,'faction-pools.json'), (args.actor,'initial-actor.json')):
        shutil.copyfile(path, frozen/name)
    build_receipt=args.trainer.resolve().parent.parent/'build-receipt.json'
    build=read(build_receipt)
    if build['artifacts']['ach-train.exe']['sha256']!=sha(frozen/'ach-train.exe'):
        raise ValueError('trainer differs from root build receipt')
    shutil.copyfile(build_receipt,frozen/'build-receipt.json')
    generator = load('overnight_generator', scripts/'prepare-procedural-battles.py')
    panels = {}
    for label, cases, count, seed in [('train',170,128,20261102122501), ('development',43,32,20261102122502),
                                     ('final',43,32,20261102122503)]:
        folder = frozen/'panels'/label
        manifest = generator.build(folder, frozen/'catalog.json', frozen/'faction-pools.json', seed=seed,
                                   cases=cases,min_units=1,max_units=128,differential_terrain=True)
        rows = [r for r in manifest['cases'] if r['partition']=='train'][:count]
        panels[label] = [dict(path=str((folder/r['file']).resolve()), seed=r['generation_seed'],
                             sha256=sha(folder/r['file']), horizon_ticks=read(folder/r['file'])['max_ticks']) for r in rows]
        if len(rows) != count: raise ValueError('generator produced insufficient cases')
    if not isolated(panels['train']+panels['development'], panels['final']): raise ValueError('final isolation failed')
    config = dict(schema_version=1, algorithm='ppo', train=[r['path'] for r in panels['train']],
                  development=[r['path'] for r in panels['development']], seeds=[panels['train'][0]['seed']],
                  development_seeds=[panels['development'][0]['seed']],
                  scenario_seed_overrides={r['path']:[r['seed']] for p in ('train','development') for r in panels[p]},
                  side=0, workers=24, seed=20261102122511, hidden=8, iterations=1000, epochs=4,
                  batch_size=128, learning_rate=.0003, critic_learning_rate=.001, clip=.2, entropy=.02,
                  gamma=1., gae_lambda=1., initial_policy=str(frozen/'initial-actor.json'),
                  diagnostics=True,record_initial_state=True,reward_profile='resource_value_v1',
                  actor_advantage_baseline='initial_reference',actor_advantage_normalization='rms_scale',
                  actor_archive_interval=10,sampling_temperature=1.,scripted_baselines=False,
                  parallel_evaluation=True,episode_schedule='longest_estimated_work_first_v1',initial_phase_fusion='separate')
    persist(frozen/'training-config.json', config)
    pins = {str(p.resolve()):sha(p) for p in frozen.rglob('*') if p.is_file() and '__pycache__' not in p.parts}
    for source in build['sources']:
        path=Path(source['path']).resolve()
        if 'frozen-source' not in path.parts:raise ValueError('build source is not a frozen copy')
        if sha(path)!=source['sha256']:raise ValueError('frozen build source differs')
        pins[str(path)]=source['sha256']
    manifest = dict(format='ach-1225-fixed-overnight-v1', created_utc=stamp(), pins=pins,
                    trainer=str(frozen/'ach-train.exe'), config=str(frozen/'training-config.json'),
                    initial_policy=str(frozen/'initial-actor.json'), panels=panels,
                    accounting=accounting(128,32,32,1000),train_cutoff=TRAIN_CUTOFF,final_cutoff=FINAL_CUTOFF,
                    cap_bytes=4*2**30,min_free_bytes=10*2**30,stall_seconds=300,workers=24,
                    qualification_only=['ACH-1044 rescue transactions','ACH-1048 refuge intake','ACH-1054 terrain refusals',
                    'ACH-1092 route selector','ACH-1103 operations','ACH-1164 guard occupation','ACH-1168 construction pressure',
                    'ACH-1218 through ACH-1224 typed native evidence'],
                    trainable_target='ach-platoon-features-v3: direct/screen/pincer/regroup, resource_value_v1',
                    retention=dict(keep='all frozen inputs, initial snapshot, checkpoint, best policy, archive actors and metadata, histories, receipts, final results',
                                   compact='Only orphan *.tmp files under this NEW campaign after all owned children exit; no history sweeping',
                                   pins='No historical campaigns or pins opened for mutation; every published artifact retained',
                                   raw_experience='gradient path does not emit per-episode experience files'),
                    selection='development only; final never read for optimization, model selection or retries',
                    build_identity=build['build_identity'],build_receipt_sha256=sha(frozen/'build-receipt.json'),
                    generation='Prospectively first N train-partition rows from three independent new seeds; all unused rows preserved; no outcome filtering')
    persist(out/'manifest.json',manifest)
    print(json.dumps(dict(prepared=str(out), manifest_sha256=sha(out/'manifest.json'), accounting=manifest['accounting']),indent=2))


def check(root, contract=None, contract_sha256=None):
    root = Path(root).resolve(); manifest = read(root/'manifest.json'); verify(manifest['pins'])
    if manifest['accounting'] != accounting(128,32,32,1000): raise ValueError('accounting changed')
    if not isolated(manifest['panels']['train']+manifest['panels']['development'],manifest['panels']['final']):
        raise ValueError('heldout isolation failed')
    if epoch(manifest['final_cutoff']) <= time.time(): raise ValueError('absolute deadline expired')
    if contract is not None:
        if sha(contract) != contract_sha256: raise ValueError('contract digest differs')
        value = read(contract)
        if value.get('format') != 'ach-1225-root-contract-v1' or value.get('root_reviewed') is not True:
            raise ValueError('missing root review')
        required = dict(manifest_sha256=sha(root/'manifest.json'),max_attempts=66,max_episodes=160352,
                        train_cutoff=TRAIN_CUTOFF,final_cutoff=FINAL_CUTOFF,cap_bytes=4*2**30,min_free_bytes=10*2**30,
                        stall_seconds=300)
        for key, expected in required.items():
            if value.get(key) != expected: raise ValueError('contract mismatch: '+key)
    return manifest


def tree_bytes(root):
    total = 0
    for path in root.rglob('*'):
        try:
            if path.is_file(): total += path.stat().st_size
        except FileNotFoundError: pass
    return total


class Watch:
    def __init__(self, root, manifest):
        self.root=root; self.manifest=manifest; self.last_progress=time.monotonic(); self.progress=None
        self.archive_iteration=0; self.actor_digest=None; self.identical=0; self.last_snapshot=None

    def poll(self):
        activity={}; checkpoint=None
        try: activity=read(self.root/'activity.json')
        except (OSError,ValueError): pass
        try: checkpoint=read(self.root/'learning/checkpoint.json')
        except (OSError,ValueError): pass
        progress=(activity.get('phase'),activity.get('finished_episodes'),activity.get('native_ticks'),
                  checkpoint.get('completed_iterations') if checkpoint else None)
        if progress != self.progress: self.progress=progress;self.last_progress=time.monotonic()
        if checkpoint:
            iteration=checkpoint['completed_iterations']
            for archive in sorted((self.root/'learning/actor-archive').glob('iteration-*.json')):
                if archive.name.endswith('.metadata.json'):continue
                archived=int(archive.stem.removeprefix('iteration-'))
                if archived<=self.archive_iteration or archived>iteration or archived%10:continue
                if not archive.with_suffix('.metadata.json').is_file():continue
                digest=hashlib.sha256(parameter_bytes(read(archive))).hexdigest()
                self.identical=self.identical+1 if digest==self.actor_digest else 1
                self.actor_digest=digest;self.archive_iteration=archived
            self.last_snapshot={k:checkpoint.get(k) for k in ('completed_iterations','completed_episodes','native_ticks','best_iteration','best_development_score')}
        persist(self.root/'progress.json',dict(utc=stamp(),activity=activity,committed=self.last_snapshot,
                                             unchanged_archive_count=self.identical))
        if tree_bytes(self.root)>self.manifest['cap_bytes']: return 'output_cap'
        if shutil.disk_usage(self.root).free<self.manifest['min_free_bytes']: return 'disk_floor'
        if time.monotonic()-self.last_progress>self.manifest['stall_seconds']: return 'no_native_or_commit_progress'
        if self.identical>=3: return 'three_identical_archived_actors'
        return None


class ResourceWatch:
    """Shared read-only limits for parallel final jobs; no shared publication tempfile."""
    def __init__(self,root,manifest):self.root=root;self.manifest=manifest
    def poll(self):
        if tree_bytes(self.root)>self.manifest['cap_bytes']:return 'output_cap'
        if shutil.disk_usage(self.root).free<self.manifest['min_free_bytes']:return 'disk_floor'
        return None


def owned_attempt(argv, key, episodes, deadline, root, ledger, owned, watch=None, env=None):
    """Charge before Popen; only this freshly created Popen handle is terminated."""
    folder=root/'attempts'/key; folder.mkdir(parents=True,exist_ok=False)
    if time.time()>=deadline: return dict(status='not_started_deadline',key=key)
    reason=watch.poll() if watch else None
    if reason: return dict(status=reason,key=key)
    ledger.charge(key,episodes);ledger.append('launch_intent',key=key,argv=argv,deadline_epoch=deadline)
    process=None;job=None;reason=None
    try:
        with (folder/'stdout.log').open('xb') as stdout,(folder/'stderr.log').open('xb') as stderr:
            process=subprocess.Popen(argv,cwd=root,stdin=subprocess.DEVNULL,stdout=stdout,stderr=stderr,
                                     env=env,creationflags=getattr(subprocess,'CREATE_NO_WINDOW',0))
            if process.poll() is None: job=owned.attach_owned_job(process)
            identity=dict(key=key,pid=process.pid,owned_job=job is not None)
            if sys.platform=='win32' and hasattr(process,'_handle'):
                identity['creation_filetime']=owned.creation_identity(int(process._handle))
            ledger.append('launched',**identity)
            while process.poll() is None:
                if time.time()>=deadline: reason='deadline';break
                if watch:
                    reason=watch.poll()
                    if reason:break
                time.sleep(min(2,max(0,deadline-time.time())))
            if reason and process.poll() is None: process.terminate()
            try:code=process.wait(timeout=5)
            except subprocess.TimeoutExpired:process.kill();code=process.wait(timeout=5)
            result=dict(key=key,status=reason or ('exited' if code==0 else 'failed'),returncode=code,finished_utc=stamp())
            persist(folder/'result.json',result);ledger.append('result',**result)
            return result
    except BaseException as error:
        ledger.append('controller_error',key=key,error=repr(error));raise
    finally:
        if job is not None:job.close()
        if process is not None and process.poll() is None:
            process.kill();process.wait(timeout=5)


def run(root,contract,digest):
    root=root.resolve();manifest=check(root,contract,digest)
    if (root/'ledger.jsonl').exists():raise ValueError('run already attempted; no automatic retry')
    owned=load('overnight_owned',root/'frozen/scripts/run-procedural-training.py')
    lock=owned.OutputLock(root);ledger=Ledger(root/'ledger.jsonl',66,160352);watch=Watch(root,manifest)
    status='controller_error'
    try:
        env=dict(os.environ,ACH_TRAIN_ACTIVITY_FILE=str(root/'activity.json'))
        command=[manifest['trainer'],'--gradient-config',manifest['config'],'--out',str(root/'learning'),'--iterations','1']
        result=owned_attempt(command,'gate',448,epoch(TRAIN_CUTOFF),root,ledger,owned,watch,env)
        if result['status']!='exited':status='gate_'+result['status'];return
        checkpoint=read(root/'learning/checkpoint.json')
        initial_record=read(root/'learning/initial-state.json');initial=initial_record['checkpoint']
        if not (initial_record.get('executable_sha256')==sha(manifest['trainer'])
                and initial_record.get('config_source_sha256')==sha(manifest['config'])
                and parameter_bytes(initial['actor'])==parameter_bytes(read(manifest['initial_policy']))
                and initial['completed_iterations']==0 and initial['completed_episodes']==288
                and initial['actor_optimizer']['step']==0 and initial['critic_optimizer']['step']==0):
            raise ValueError('initial state lineage, fresh counters or executable/config pin mismatch')
        for name in ('actor_optimizer','critic_optimizer'):
            for key in ('first_moment','second_moment'):
                if not all(value==0 for value in initial[name][key]):raise ValueError('nonzero fresh Adam moments')
        rows=[json.loads(line) for line in (root/'learning/training.jsonl').read_text().splitlines() if line.strip()]
        proof=headroom(initial,checkpoint,rows[-1]);persist(root/'headroom-gate.json',proof)
        if checkpoint['completed_episodes']!=448:raise ValueError('gate actual episode accounting mismatch')
        if not proof['passed']:status='headroom_gate_failed';return
        verify(manifest['pins'])
        command=[manifest['trainer'],'--gradient-resume',str(root/'learning'),'--iterations','999']
        result=owned_attempt(command,'continuation',159840,epoch(TRAIN_CUTOFF),root,ledger,owned,watch,env)
        if result['status'] not in ('exited','deadline','three_identical_archived_actors'):
            status='continuation_'+result['status'];return
        checkpoint=read(root/'learning/checkpoint.json')
        if checkpoint['completed_iterations']<1:raise ValueError('no committed update')
        final=root/'final';final.mkdir()
        # Freeze the checkpoint's own committed development-selected actor, avoiding a writer-interruption mismatch.
        persist(final/'winner.json',checkpoint['best_actor'])
        winner_sha=sha(final/'winner.json');ledger.append('winner_frozen',sha256=winner_sha,best_iteration=checkpoint['best_iteration'])
        jobs=[]
        for label,policy in [('initial',manifest['initial_policy']),('winner',str(final/'winner.json'))]:
            for index,row in enumerate(manifest['panels']['final']):
                key=f'final-{label}-{index:02d}';path=final/(key+'.json')
                job=dict(schema_version=1,operation='evaluate',policy=policy,scenario=row['path'],seed=row['seed'],side=0,reward_profile='resource_value_v1')
                persist(path,job);jobs.append((key,path,job))
        final_watch=ResourceWatch(root,manifest)
        def evaluate(item):
            key,path,job=item
            verify(manifest['pins'])
            if sha(final/'winner.json')!=winner_sha:raise ValueError('frozen winner changed')
            out=final/(key+'-result')
            result=owned_attempt([manifest['trainer'],'--pipeline-job',str(path),'--out',str(out)],key,1,
                                 min(epoch(FINAL_CUTOFF),time.time()+manifest['stall_seconds']),root,ledger,owned,final_watch)
            if result['status']=='exited':
                outcome=read(out/'result.json')
                if not (outcome.get('outcome_valid') is True and outcome.get('resource_valid') is True
                        and outcome.get('policy_sha256')==sha(job['policy']) and outcome.get('seed')==job['seed']):
                    raise ValueError('invalid final evaluation result '+key)
                return dict(key=key,score=outcome['score'],success=outcome['success'])
            return result
        results=[]
        # Each evaluation is already single-threaded; exact finite final cases, no replacement/retry.
        with concurrent.futures.ThreadPoolExecutor(max_workers=24) as pool:
            for future in concurrent.futures.as_completed([pool.submit(evaluate,item) for item in jobs]):
                results.append(future.result())
        persist(final/'summary.json',dict(results=results,selection='development only',promotion=False))
        status='completed' if all('score' in r for r in results) else 'final_incomplete'
    finally:
        # Only orphan publication temporaries in the NEW mutable output; frozen inputs are always kept.
        compacted=[]
        for folder in (root/'learning',root/'final',root/'attempts'):
            if folder.exists():
                for path in folder.rglob('*.tmp'):
                    if path.is_file():compacted.append(str(path.relative_to(root)));path.unlink()
        persist(root/'status.json',dict(status=status,utc=stamp(),charged_attempts=ledger.attempts,
                                       charged_episodes=ledger.episodes,compacted_orphan_temporaries=compacted,promotion=False))
        lock.close()


def main():
    parser=argparse.ArgumentParser(description=__doc__);sub=parser.add_subparsers(dest='mode',required=True)
    p=sub.add_parser('prepare')
    for name in ('out','trainer','catalog','pools','actor'):p.add_argument('--'+name,type=Path,required=True)
    for name in ('check','run'):
        p=sub.add_parser(name);p.add_argument('--root',type=Path,required=True)
        p.add_argument('--contract',type=Path);p.add_argument('--contract-sha256')
    args=parser.parse_args()
    if args.mode=='prepare':prepare(args)
    elif args.mode=='check':
        manifest=check(args.root,args.contract,args.contract_sha256)
        print(json.dumps(dict(ready_inputs=True,launch_authorized=args.contract is not None,
                              accounting=manifest['accounting'],cutoff=manifest['final_cutoff']),indent=2))
    else:
        if args.contract is None or not args.contract_sha256:raise ValueError('run requires pinned root contract')
        run(args.root,args.contract,args.contract_sha256)


if __name__=='__main__':
    try:main()
    except (ValueError,OSError,KeyError,subprocess.SubprocessError) as error:
        print('overnight refused: '+str(error),file=sys.stderr);raise SystemExit(1)
