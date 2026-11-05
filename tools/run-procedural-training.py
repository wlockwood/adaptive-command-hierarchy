"""Fresh sampled native PPO batches, full-state transfer and an absolute cutoff.

New: --out NEW --stop-at 2026-10-24T07:00:00-07:00
Continue an interrupted controller: --resume EXISTING
All executable/scripts/data are frozen. No production policy is promoted.
"""
from __future__ import annotations
import argparse
import ctypes
from ctypes import wintypes
import datetime
import hashlib
import importlib.util
import json
import math
from pathlib import Path
import shutil
import subprocess
import sys
import time

ROOT=Path(__file__).resolve().parents[1]
_telemetry_spec=importlib.util.spec_from_file_location('procedural_telemetry',Path(__file__).with_name('procedural_telemetry.py'))
telemetry=importlib.util.module_from_spec(_telemetry_spec);_telemetry_spec.loader.exec_module(telemetry)


def read(path):return json.loads(Path(path).read_text(encoding='utf-8-sig'))
def sha_file(path):
    with Path(path).open('rb') as stream:
        digest=hashlib.sha256()
        for data in iter(lambda:stream.read(1024*1024),b''):digest.update(data)
        return digest.hexdigest()


def persist(path,value):
    path=Path(path);temporary=path.with_suffix(path.suffix+'.tmp')
    data=json.dumps(value,indent=2,allow_nan=False)+'\n'
    for attempt in range(20):
        try:
            temporary.write_text(data,encoding='utf-8');temporary.replace(path);return
        except PermissionError:
            if attempt==19:raise
            time.sleep(.05)


def utc():return datetime.datetime.now(datetime.timezone.utc).isoformat()
def parse_deadline(value):
    try:
        parsed=datetime.datetime.fromisoformat(value.replace('Z','+00:00'))
        if parsed.tzinfo is None:raise ValueError('cutoff needs an explicit UTC offset')
        return parsed.timestamp()
    except (ValueError,TypeError,AttributeError) as error:
        raise ValueError('stop-at must be an ISO timestamp with explicit UTC offset') from error


def verify_files(bindings):
    for path,expected in bindings.items():
        if not Path(path).is_file() or sha_file(path)!=expected:raise ValueError(f'frozen input changed: {path}')


def batch_seed(seed,index):
    return int.from_bytes(hashlib.sha256(f'ach-procedural-training-v1:{seed}:{index}'.encode()).digest()[:8],'little')


def validate_sampling(settings):
    if settings.get('energy_per_metal',60)!=60:raise ValueError('resource_value_v1/v3 use the declared fixed energy-per-metal 60')
    if not 8<=settings.get('cases',24)<=128:raise ValueError('training batches require 8..128 cases')
    if not 1<=settings.get('min_units',1)<=settings.get('max_units',256)<=512:raise ValueError('invalid training size bounds')


def remaining_updates(checkpoint,target):
    value=checkpoint.get('completed_iterations')
    if type(value)!=int or not 0<=value<=target:raise ValueError('checkpoint has unexpected completed iteration count')
    return target-value


class OutputLock:
    def __init__(self,root):
        self.file=(Path(root)/'controller.lock').open('a+b')
        try:
            if self.file.seek(0,2)==0:self.file.write(b'\0');self.file.flush()
            self.file.seek(0)
            if sys.platform=='win32':
                import msvcrt
                msvcrt.locking(self.file.fileno(),msvcrt.LK_NBLCK,1)
            else:
                import fcntl
                fcntl.flock(self.file.fileno(),fcntl.LOCK_EX|fcntl.LOCK_NB)
        except OSError as error:
            self.file.close();raise ValueError('another controller already owns this output') from error
    def close(self):self.file.close()


class OwnedJob:
    """Closing the controller's Windows handle kills its owned trainer tree."""
    def __init__(self,process):
        class Basic(ctypes.Structure):
            _fields_=[('process_time',ctypes.c_int64),('job_time',ctypes.c_int64),('flags',wintypes.DWORD),('minimum_working_set',ctypes.c_size_t),('maximum_working_set',ctypes.c_size_t),('active_process_limit',wintypes.DWORD),('affinity',ctypes.c_size_t),('priority',wintypes.DWORD),('scheduling',wintypes.DWORD)]
        class IO(ctypes.Structure):
            _fields_=[(name,ctypes.c_uint64) for name in ['read_operations','write_operations','other_operations','read_bytes','write_bytes','other_bytes']]
        class Extended(ctypes.Structure):
            _fields_=[('basic',Basic),('io',IO),('process_memory',ctypes.c_size_t),('job_memory',ctypes.c_size_t),('peak_process_memory',ctypes.c_size_t),('peak_job_memory',ctypes.c_size_t)]
        self.kernel=ctypes.WinDLL('kernel32',use_last_error=True)
        self.kernel.CreateJobObjectW.argtypes=[ctypes.c_void_p,wintypes.LPCWSTR];self.kernel.CreateJobObjectW.restype=wintypes.HANDLE
        self.kernel.SetInformationJobObject.argtypes=[wintypes.HANDLE,ctypes.c_int,ctypes.c_void_p,wintypes.DWORD];self.kernel.SetInformationJobObject.restype=wintypes.BOOL
        self.kernel.AssignProcessToJobObject.argtypes=[wintypes.HANDLE,wintypes.HANDLE];self.kernel.AssignProcessToJobObject.restype=wintypes.BOOL
        self.kernel.CloseHandle.argtypes=[wintypes.HANDLE];self.kernel.CloseHandle.restype=wintypes.BOOL
        self.handle=self.kernel.CreateJobObjectW(None,None)
        if not self.handle:raise ctypes.WinError(ctypes.get_last_error())
        limits=Extended();limits.basic.flags=0x2000
        if not self.kernel.SetInformationJobObject(self.handle,9,ctypes.byref(limits),ctypes.sizeof(limits)) or not self.kernel.AssignProcessToJobObject(self.handle,int(process._handle)):
            error=ctypes.WinError(ctypes.get_last_error());self.close();raise error
    def close(self):
        if self.handle:self.kernel.CloseHandle(self.handle);self.handle=None


def attach_owned_job(process):
    """An exited child needs no handle; a live child's permission failure is fatal.

    Windows may return ERROR_ACCESS_DENIED if the child exits between the
    caller's poll and AssignProcessToJobObject. Recheck the exact Popen handle;
    access denied alone never permits running an unowned live trainer.
    """
    try:
        return OwnedJob(process)
    except OSError as error:
        if getattr(error,'winerror',None)==5 and process.poll() is not None:
            return None
        raise


def load_module(name,path):
    spec=importlib.util.spec_from_file_location(name,path);module=importlib.util.module_from_spec(spec);spec.loader.exec_module(module);return module


def creation_identity(handle):
    """Win32 creation FILETIME, stable across PID reuse, from an owned handle."""
    kernel=ctypes.WinDLL('kernel32',use_last_error=True)
    kernel.GetProcessTimes.argtypes=[wintypes.HANDLE]+[ctypes.POINTER(wintypes.FILETIME)]*4
    kernel.GetProcessTimes.restype=wintypes.BOOL
    values=[wintypes.FILETIME() for _ in range(4)]
    if not kernel.GetProcessTimes(handle,*(ctypes.byref(value) for value in values)):
        raise ctypes.WinError(ctypes.get_last_error())
    return (values[0].dwHighDateTime<<32)|values[0].dwLowDateTime


def recorded_process_state(pid):
    """Observe only; never terminate or attach to a recovered PID."""
    kernel=ctypes.WinDLL('kernel32',use_last_error=True)
    kernel.OpenProcess.argtypes=[wintypes.DWORD,wintypes.BOOL,wintypes.DWORD];kernel.OpenProcess.restype=wintypes.HANDLE
    kernel.CloseHandle.argtypes=[wintypes.HANDLE]
    kernel.WaitForSingleObject.argtypes=[wintypes.HANDLE,wintypes.DWORD];kernel.WaitForSingleObject.restype=wintypes.DWORD
    handle=kernel.OpenProcess(0x1000|0x100000,False,pid)
    if not handle:
        error=ctypes.get_last_error()
        if error==87:return False,None  # no process with this PID
        raise ctypes.WinError(error)  # inaccessible is not proof of absence
    try:
        result=kernel.WaitForSingleObject(handle,0)
        if result==0:return False,None
        if result!=258:raise OSError('cannot determine prior child process state')
        return True,creation_identity(handle)
    finally:kernel.CloseHandle(handle)


class ProgressWatchdog:
    """Bound wasted batch time; heartbeat timestamps alone are not work."""
    def __init__(self,path,*,stall_seconds,batch_seconds,clock=time.monotonic):
        self.path=Path(path);self.stall_seconds=stall_seconds;self.batch_seconds=batch_seconds
        self.clock=clock;self.started=clock();self.last_progress=self.started
        self.signature=None;self.elapsed=None;self.activity=None
        self.baseline,_=telemetry.read_optional(self.path,retries=1)
        self.seen_fresh=False
    def check(self):
        now=self.clock()
        data,error=telemetry.read_optional(self.path,retries=1)
        valid=isinstance(data,dict) and error is None
        if valid:
            valid=(isinstance(data.get('phase'),str)
                and all(type(data.get(k))==int and data[k]>=0 for k in ('finished_episodes','native_ticks','total_episodes'))
                and type(data.get('elapsed_seconds')) in (int,float) and math.isfinite(data['elapsed_seconds'])
                and data['elapsed_seconds']>=0 and type(data.get('joined'))==bool)
        if valid and not self.seen_fresh:
            if data==self.baseline:valid=False
            else:self.seen_fresh=True
        if valid:
            signature=tuple(data[k] for k in ('phase','finished_episodes','native_ticks','total_episodes','joined'))
            if signature!=self.signature or (self.elapsed is not None and data['elapsed_seconds']<self.elapsed):
                self.last_progress=now
            self.signature=signature;self.elapsed=data['elapsed_seconds'];self.activity=data
        reason=None
        if now-self.started>=self.batch_seconds:reason='batch_time_limit'
        elif valid and not data['joined'] and data['total_episodes']>data['finished_episodes'] and now-self.last_progress>=self.stall_seconds:
            reason='no_episode_progress'
        if reason:return {'reason':reason,'batch_seconds':now-self.started,'seconds_without_progress':now-self.last_progress,
            'stall_limit_seconds':self.stall_seconds,'batch_limit_seconds':self.batch_seconds,'activity':self.activity}
        return None


def validate_watchdog(stall_seconds,batch_seconds):
    for value in (stall_seconds,batch_seconds):
        if type(value) not in (int,float) or not math.isfinite(value) or value<0:raise ValueError('watchdog limits must be finite nonnegative seconds')
    if bool(stall_seconds)!=bool(batch_seconds):raise ValueError('stall and batch limits must both be positive or both zero')


def run_owned(command,folder,deadline,*,clock=time.time,sleep=time.sleep,popen=subprocess.Popen,attach=attach_owned_job,on_poll=None,env=None,watchdog=None):
    folder=Path(folder);folder.mkdir(parents=True,exist_ok=False)
    persist(folder/'prelaunch.json',{'command':command,'executable_sha256':sha_file(command[0]),'deadline_epoch':deadline,'started_utc':utc()})
    process=None;job=None;expired=False;poll_failures=0;poll_samples=[];watchdog_stop=None
    try:
        with (folder/'child.stdout.log').open('xb') as stdout,(folder/'child.stderr.log').open('xb') as stderr:
            if clock()>=deadline:
                receipt={'status':'not_started','pid':None,'actual_exit_code':None,'deadline_reached':True,'finished_utc':utc()}
                persist(folder/'final-process.json',receipt);return receipt
            process=popen(command,cwd=folder,stdin=subprocess.DEVNULL,stdout=stdout,stderr=stderr,env=env,creationflags=getattr(subprocess,'CREATE_NO_WINDOW',0))
            if process.poll() is None:job=attach(process)
            identity={'pid':process.pid,'expected_image':command[0],'started_utc':utc(),'owned_job_kill_on_controller_exit':job is not None}
            if sys.platform=='win32' and hasattr(process,'_handle'):
                identity['creation_filetime']=creation_identity(int(process._handle))
                supervisor=load_module('owned_identity',Path(__file__).with_name('supervise-training.py'))
                actual=supervisor.query_image(process) if process.poll() is None else None
                identity.update(actual_image=actual,image_matches=Path(actual).resolve()==Path(command[0]).resolve() if actual else None)
                if identity['image_matches'] is False:raise ValueError('owned child executable identity differs')
            persist(folder/'start-process.json',identity)
            while process.poll() is None:
                if clock()>=deadline:
                    expired=True;process.terminate();break
                if watchdog is not None:
                    watchdog_stop=watchdog.check()
                    if watchdog_stop:
                        process.terminate();break
                if on_poll:
                    try:on_poll(process,folder)
                    except Exception as error:
                        # Optional diagnostics must not terminate a healthy owned child.
                        poll_failures+=1
                        if len(poll_samples)<5:poll_samples.append(telemetry.error_context(error,'on_poll'))
                sleep(min(1,max(0,deadline-clock())))
            code=process.wait(timeout=15)
            receipt={'status':'exited','pid':process.pid,'actual_exit_code':code,'exit_observation':'owned Popen.wait() return value','deadline_reached':expired,'finished_utc':utc()}
            if watchdog_stop:receipt.update(status='watchdog_stopped',watchdog=watchdog_stop)
            if poll_failures:receipt['telemetry_errors']={'count':poll_failures,'samples':poll_samples}
            persist(folder/'final-process.json',receipt)
            return receipt
    except BaseException as error:
        code=None
        if process is not None:
            if process.poll() is None:process.terminate()
            try:code=process.wait(timeout=15)
            except subprocess.TimeoutExpired:process.kill();code=process.wait()
        interrupted=isinstance(error,KeyboardInterrupt)
        persist(folder/'final-process.json',{'status':'controller_interrupted' if interrupted else 'controller_error','controller_interrupted':interrupted,'actual_exit_code':code,'error':repr(error),'error_context':telemetry.error_context(error,'run_owned'),'deadline_reached':expired,'finished_utc':utc()})
        raise
    finally:
        if job is not None:job.close()


def frozen_copy(source,destination):
    destination.parent.mkdir(parents=True,exist_ok=True);shutil.copyfile(Path(source).resolve(strict=True),destination)
    return str(destination.resolve())


EPISODE_SCHEDULES=('input_order','longest_estimated_work_first_v1')
INITIAL_PHASE_FUSIONS=('separate','dev_train_first_rollout_v1')


def training_capabilities(trainer,controls):
    command=[str(Path(trainer).resolve(strict=True)),'--training-capabilities']
    trainer_sha256=sha_file(trainer)
    try:
        result=subprocess.run(command,capture_output=True,text=True,creationflags=getattr(subprocess,'CREATE_NO_WINDOW',0),timeout=30)
    except (OSError,subprocess.TimeoutExpired) as error:
        raise ValueError('trainer capability probe failed; opt-in controls require a supported trainer') from error
    if result.returncode:raise ValueError('trainer does not support --training-capabilities; opt-in controls unavailable')
    try:capabilities=json.loads(result.stdout)
    except (ValueError,TypeError) as error:raise ValueError('trainer capability response is not valid JSON') from error
    if not isinstance(capabilities,dict) or capabilities.get('schema_version')!=1 or capabilities.get('activity_schema_version')!=2:
        raise ValueError('trainer capability response has unsupported schema versions')
    for name,value in controls.items():
        supported=capabilities.get(name)
        if not isinstance(supported,list) or value not in supported:raise ValueError(f'trainer capability does not support {name}={value}')
    if sha_file(trainer)!=trainer_sha256:raise ValueError('trainer changed during capability probe')
    return {'command':command,'actual_exit_code':result.returncode,'stdout':result.stdout,'stderr':result.stderr,'trainer_sha256':trainer_sha256,'capabilities':capabilities}


def prepare(root,*,trainer,catalog,pools,initial_policy,sampling,stop_at,workers,seed,iterations,episode_schedule='input_order',initial_phase_fusion='separate',diagnostics=False,stall_seconds=0,batch_seconds=0,sampling_temperature=None):
    root=Path(root).resolve()
    if root.exists():raise ValueError('output must be a new directory')
    if type(diagnostics)!=bool:raise ValueError('diagnostics must be a bool')
    if sampling_temperature is not None and (type(sampling_temperature) not in (int,float) or not math.isfinite(sampling_temperature) or sampling_temperature<=0):
        raise ValueError('sampling temperature must be positive finite')
    validate_watchdog(stall_seconds,batch_seconds)
    deadline=parse_deadline(stop_at)
    if deadline<=time.time():raise ValueError('stop-at is already in the past')
    validate_sampling(sampling)
    if type(workers)!=int or not 1<=workers<=32 or type(iterations)!=int or not 1<=iterations<=8:raise ValueError('invalid worker/iteration limits')
    for p in (trainer,catalog,pools,initial_policy):Path(p).resolve(strict=True)
    if episode_schedule not in EPISODE_SCHEDULES:raise ValueError('unsupported episode_schedule')
    if initial_phase_fusion not in INITIAL_PHASE_FUSIONS:raise ValueError('unsupported initial_phase_fusion')
    controls={name:value for name,value,default in [('episode_schedule',episode_schedule,'input_order'),('initial_phase_fusion',initial_phase_fusion,'separate')] if value!=default}
    capabilities=training_capabilities(trainer,controls) if controls else None
    root.mkdir(parents=True)
    files={}
    for name in ['run-procedural-training.py','procedural_telemetry.py','prepare-procedural-battles.py','supervise-training.py','movement_terrain.py']:
        files[name]=frozen_copy(Path(__file__).with_name(name),root/'frozen/scripts'/name)
    frozen_copy(Path(__file__).with_name('fixtures')/'bar-ground-movement-v1.json',root/'frozen/scripts/fixtures/bar-ground-movement-v1.json')
    plan={'schema_version':1,'created_utc':utc(),'stop_at':stop_at,'deadline_epoch':deadline,'workers':workers,'seed':seed,'iterations_per_batch':iterations,'sampling':sampling,'minimum_free_bytes':10*2**30,'maximum_artifact_bytes':12*2**30,
        'trainer':frozen_copy(trainer,root/'frozen/ach-train.exe'),'catalog':frozen_copy(catalog,root/'frozen/catalog.json'),'pools':frozen_copy(pools,root/'frozen/faction-pools.json'),'initial_source_policy':frozen_copy(initial_policy,root/'frozen/source-policy.json'),'scripts':files}
    plan.update(controls)
    if sampling_temperature is not None:plan['sampling_temperature']=float(sampling_temperature)
    if stall_seconds:plan['watchdog']={'stall_seconds':stall_seconds,'batch_seconds':batch_seconds}
    if diagnostics:plan['diagnostics']=True
    if capabilities:
        if sha_file(plan['trainer'])!=capabilities['trainer_sha256']:raise ValueError('frozen trainer differs from capability-probed trainer')
        plan['training_capabilities_receipt']=capabilities
    upgrade=[plan['trainer'],'--upgrade-platoon-policy',plan['initial_source_policy'],'--feature-schema','v3','--out',str(root/'frozen/initial-policy.json')]
    result=subprocess.run(upgrade,capture_output=True,text=True,creationflags=getattr(subprocess,'CREATE_NO_WINDOW',0),timeout=60)
    persist(root/'upgrade-receipt.json',{'command':upgrade,'actual_exit_code':result.returncode,'stdout':result.stdout,'stderr':result.stderr})
    if result.returncode:raise ValueError('v3 policy upgrade failed; see upgrade-receipt.json')
    plan['initial_policy']=str(root/'frozen/initial-policy.json')
    initial=read(plan['initial_policy'])
    if initial['feature_schema']!='ach-platoon-features-v3':raise ValueError('initial policy was not upgraded to v3')
    plan['hidden']=initial['hidden']
    plan['frozen_sha256']={str(p.resolve()):sha_file(p) for p in (root/'frozen').rglob('*') if p.is_file()}
    persist(root/'plan.json',plan)
    state={'schema_version':1,'plan_sha256':sha_file(root/'plan.json'),'created_utc':utc(),'stage':'ready','stop_reason':None,'next_batch':0,'completed':[],'pending':None,'recoveries':[]}
    persist(root/'state.json',state)
    return root


class Campaign:
    def __init__(self,root):
        self.root=Path(root).resolve();self.lock=OutputLock(self.root)
        try:
            self.plan=read(self.root/'plan.json');self.state=read(self.root/'state.json')
            self.last_status=-math.inf;self.last_console=-math.inf
            if sha_file(self.root/'plan.json')!=self.state['plan_sha256']:raise ValueError('campaign plan changed')
            if type(self.plan.get('diagnostics',False))!=bool:raise ValueError('diagnostics must be a bool')
            if 'watchdog' in self.plan:validate_watchdog(**self.plan['watchdog'])
            self.verify()
            frozen_controller=self.plan['scripts']['run-procedural-training.py']
            if sha_file(__file__)!=self.plan['frozen_sha256'][frozen_controller]:raise ValueError('controller differs from frozen campaign script')
            self.generator=load_module('frozen_generator',self.plan['scripts']['prepare-procedural-battles.py'])
        except BaseException:
            self.lock.close();raise
    def verify(self):verify_files(self.plan['frozen_sha256'])
    def save(self):persist(self.root/'state.json',self.state)
    def telemetry_views(self):
        if not hasattr(self,'telemetry'):
            self.telemetry=telemetry.TelemetryLog();self.activity_view=telemetry.ActivityView();self.checkpoint_view=telemetry.ActivityView()
        return self.telemetry
    def status(self,force=False):
        now=time.time()
        if not force and now-self.last_status<5:return
        self.last_status=now
        log=self.telemetry_views()
        pending=self.state['pending'];checkpoint=None;activity=None
        if pending:
            # Optional counters only: authoritative checkpoint reads happen in finish()/run() and stay strict.
            data,error=telemetry.read_optional(Path(pending['run'])/'checkpoint.json')
            if error:log.record('checkpoint_read',error)
            checkpoint=self.checkpoint_view.update(data,error,utc())
            data,error=telemetry.read_optional(pending.get('activity_file',Path(pending['folder'])/'activity.json'))
            if error:log.record('activity_read',error)
            activity=self.activity_view.update(data,error,utc())
        episodes=sum(r['episodes'] for r in self.state['completed'])+(checkpoint or {}).get('completed_episodes',0)
        ticks=sum(r['native_ticks'] for r in self.state['completed'])+(checkpoint or {}).get('native_ticks',0)
        updates=sum(r['iterations'] for r in self.state['completed'])+(checkpoint or {}).get('completed_iterations',0)
        status={'schema_version':1,'updated_utc':utc(),'stage':self.state['stage'],'stop_reason':self.state['stop_reason'],'stop_at':self.plan['stop_at'],'seconds_remaining':max(0,self.plan['deadline_epoch']-now),'completed_batches':len(self.state['completed']),'completed_updates':updates,'committed_episodes':episodes,'committed_native_ticks':ticks,'active_batch':pending['index'] if pending else None,'phase_activity':activity,'workers':self.plan['workers'],'last_completed':self.state['completed'][-1] if self.state['completed'] else None,'production_promoted':False,'qualification':'Fresh train/development batches are optimization data; per-batch best is not a globally qualified champion.'}
        status['abandoned_batches']=len(self.state.get('abandoned_batches',[]))
        guard=getattr(self,'watchdog',None)
        if guard:status['seconds_without_episode_progress']=max(0,guard.clock()-guard.last_progress)
        if log.counts:status['telemetry']=log.summary()
        failure=telemetry.safe_persist(persist,self.root/'status.json',status)
        if failure:log.record('status_write',failure)
        if force or now-self.last_console>=15:
            self.last_console=now
            stale=' (stale)' if activity and activity.get('stale') else ''
            phase=f'; phase {activity.get("phase")} {activity.get("completed_episodes",0)}/{activity.get("total_episodes",0)} episodes{stale}' if activity else ''
            if activity:phase+=f'; active workers {activity.get("active_workers","?")}/{activity.get("worker_capacity",self.plan["workers"])}'
            if guard:phase+=f'; {status["seconds_without_episode_progress"]:.0f}s without episode progress'
            print(f'{self.state["stage"]}: batch {status["active_batch"]}, {updates} committed updates, {episodes} episodes, {ticks} ticks; {status["seconds_remaining"]/3600:.2f}h to cutoff{phase}',flush=True)
    def stop(self,reason,code=0):
        self.state.update(stage='stopped',stop_reason=reason);self.save();self.status(True);return code
    def prepare_batch(self):
        self.activity_view=telemetry.ActivityView();self.checkpoint_view=telemetry.ActivityView();self.watchdog=None
        index=self.state['next_batch'];folder=self.root/'batches'/f'batch-{index:06d}'
        attempt=0
        while folder.exists():
            attempt+=1;folder=self.root/'batches'/f'batch-{index:06d}-prepare-{attempt:03d}'
        folder.mkdir(parents=True,exist_ok=False)
        sampling=dict(self.plan['sampling']);sampling['seed']=batch_seed(self.plan['seed'],index)
        manifest=self.generator.build(folder/'encounters',self.plan['catalog'],self.plan['pools'],**sampling)
        source=Path(self.state['completed'][-1]['run']) if self.state['completed'] else None
        actor=read(source/'checkpoint.json')['actor'] if source else read(self.plan['initial_policy'])
        persist(folder/'initial-policy.json',actor)
        config={'schema_version':1,'algorithm':'ppo','train':[],'development':[],'seeds':[7],'development_seeds':[11],'scenario_seed_overrides':{},'side':0,'workers':self.plan['workers'],'seed':19,'hidden':self.plan['hidden'],'iterations':self.plan['iterations_per_batch'],'epochs':4,'batch_size':128,'learning_rate':.0003,'critic_learning_rate':.001,'clip':.2,'entropy':.02,'gamma':1.0,'gae_lambda':1.0,'initial_policy':str(folder/'initial-policy.json'),'reward_profile':'resource_value_v1','sampling_temperature':4.0,'scripted_baselines':False,'parallel_evaluation':True,'actor_archive_interval':0,'diagnostics':bool(self.plan.get('diagnostics',False))}
        if 'sampling_temperature' in self.plan:config['sampling_temperature']=self.plan['sampling_temperature']
        for name in ('episode_schedule','initial_phase_fusion'):
            if name in self.plan:config[name]=self.plan[name]
        for case in manifest['cases']:
            path=str((folder/'encounters'/case['file']).resolve())
            config[case['partition']].append(path);config['scenario_seed_overrides'][path]=[case['generation_seed']]
        persist(folder/'training.json',config)
        bindings={str((folder/'encounters'/p).resolve()):h for p,h in manifest['outputs'].items()}
        for path in [folder/'initial-policy.json',folder/'training.json',folder/'encounters/manifest.json']:bindings[str(path.resolve())]=sha_file(path)
        pending={'index':index,'seed':sampling['seed'],'folder':str(folder),'run':str(folder/'learning-000'),'attempt':0,'config':str(folder/'training.json'),'source_run':str(source) if source else None,'bindings':bindings,'target_iterations':self.plan['iterations_per_batch'],'job':None}
        self.state.update(pending=pending,stage='prepared');self.save();self.status(True)
    def finish(self,receipt):
        pending=self.state['pending'];checkpoint=read(Path(pending['run'])/'checkpoint.json')
        if remaining_updates(checkpoint,pending['target_iterations'])!=0:raise ValueError('child exited without committed target update')
        verify_files(pending['bindings'])
        actor=checkpoint['actor'];critic=checkpoint['critic']
        if actor['feature_schema']!='ach-platoon-features-v3' or critic['feature_schema']!=actor['feature_schema']:raise ValueError('checkpoint has wrong feature schema')
        record={'index':pending['index'],'seed':pending['seed'],'run':pending['run'],'iterations':checkpoint['completed_iterations'],'episodes':checkpoint['completed_episodes'],'native_ticks':checkpoint['native_ticks'],'actor_optimizer_step':checkpoint['actor_optimizer']['step'],'critic_optimizer_step':checkpoint['critic_optimizer']['step'],'raw_actor_sha256':hashlib.sha256(json.dumps(actor,sort_keys=True).encode()).hexdigest(),'best_iteration':checkpoint['best_iteration'],'best_development_score':checkpoint['best_development_score'],'actual_exit_code':receipt.get('actual_exit_code'),'exit_status':receipt.get('status'),'completed_utc':utc()}
        record.update(deadline_reached=receipt.get('deadline_reached',False),controller_interrupted=receipt.get('controller_interrupted',False))
        if receipt.get('watchdog'):record['watchdog']=receipt['watchdog']
        self.state['completed'].append(record);self.state.update(next_batch=pending['index']+1,pending=None,stage='ready',consecutive_stalls=0);self.save();self.status(True)
        persist(self.root/'latest-learner-policy.json',actor)
        persist(self.root/'latest-batch-best-policy.json',checkpoint['best_actor'])
    def abandon_stalled_batch(self,receipt):
        pending=self.state['pending']
        # Preserve a fully committed target update even when termination raced its exit.
        path=Path(pending['run'])/'checkpoint.json'
        if path.exists() and remaining_updates(read(path),pending['target_iterations'])==0:
            self.finish(receipt);return
        record={'index':pending['index'],'folder':pending['folder'],'run':pending['run'],'job':pending['job'],
            'receipt':receipt,'abandoned_utc':utc(),'qualification':'Incomplete batch excluded; continuation uses the last committed checkpoint.'}
        self.state.setdefault('abandoned_batches',[]).append(record)
        self.state.update(next_batch=pending['index']+1,pending=None,stage='ready',consecutive_stalls=self.state.get('consecutive_stalls',0)+1)
        self.save()
        print(f'WATCHDOG: abandoned batch {pending["index"]}: {receipt["watchdog"]["reason"]}; continuing from last committed model',flush=True)
    def recover(self):
        pending=self.state['pending']
        if not pending or not pending['job']:return
        folder=Path(pending['job']);receipt_path=folder/'final-process.json'
        if receipt_path.exists():
            receipt=read(receipt_path)
            if receipt.get('actual_exit_code')==0 and receipt.get('status')=='exited':self.finish(receipt);return
            if receipt.get('deadline_reached'):
                checkpoint_path=Path(pending['run'])/'checkpoint.json'
                if checkpoint_path.exists() and remaining_updates(read(checkpoint_path),pending['target_iterations'])==0:self.finish(receipt)
                self.state['stop_reason']='deadline';self.save();return
            if receipt.get('status')=='watchdog_stopped':self.abandon_stalled_batch(receipt);return
            # A recorded failure is not silently retried.
            if not (receipt.get('controller_interrupted') is True and receipt.get('status')=='controller_interrupted'):
                raise ValueError(f'prior owned child failed; inspect {receipt_path}')
        # On Windows the controller-owned job closes on parent death. Confirm
        # its recorded PID is gone before scheduling; never attach to/reuse it.
        started=read(folder/'start-process.json') if (folder/'start-process.json').exists() else None
        if started and sys.platform=='win32':
            alive,identity=recorded_process_state(started['pid'])
            if alive and (started.get('creation_filetime') is None or identity is None or identity==started['creation_filetime']):
                raise ValueError('prior recorded child identity is still active or unknown; refusing duplicate work')
        run=Path(pending['run']);checkpoint=read(run/'checkpoint.json') if (run/'checkpoint.json').exists() else None
        recovery_receipt=receipt if receipt_path.exists() else {'actual_exit_code':None,'status':'controller interrupted; child exit unobserved'}
        self.state['recoveries'].append(dict(recovery_receipt,batch=pending['index'],job=pending['job'],observed_utc=utc()))
        if checkpoint and remaining_updates(checkpoint,pending['target_iterations'])==0:
            self.finish(recovery_receipt);return
        if not checkpoint:
            pending['attempt']+=1;pending['run']=str(Path(pending['folder'])/f'learning-{pending["attempt"]:03d}')
        pending['job']=None;self.save()
    def run(self):
        try:
            self.recover()
            if self.state.get('stop_reason')=='deadline':return self.stop('deadline')
            while True:
                self.verify()
                if time.time()>=self.plan['deadline_epoch']:return self.stop('deadline')
                if self.state.get('consecutive_stalls',0)>=3:return self.stop('repeated_stalls',1)
                if shutil.disk_usage(self.root).free<self.plan['minimum_free_bytes']:return self.stop('low_disk',1)
                if sum(p.stat().st_size for p in self.root.rglob('*') if p.is_file())>self.plan['maximum_artifact_bytes']:return self.stop('artifact_limit',1)
                if not self.state['pending']:self.prepare_batch()
                if time.time()>=self.plan['deadline_epoch']:return self.stop('deadline')
                pending=self.state['pending'];verify_files(pending['bindings'])
                run=Path(pending['run']);checkpoint=read(run/'checkpoint.json') if (run/'checkpoint.json').exists() else None
                remaining=remaining_updates(checkpoint,pending['target_iterations']) if checkpoint else pending['target_iterations']
                if remaining==0:self.finish({'actual_exit_code':None,'status':'committed checkpoint recovered'});continue
                command=[self.plan['trainer']]
                if checkpoint:command+=['--gradient-resume',str(run),'--iterations',str(remaining)]
                else:
                    command+=['--gradient-config',pending['config'],'--out',str(run),'--iterations',str(remaining)]
                    if pending['source_run']:command+=['--gradient-fork',pending['source_run']]
                attempt=0
                while (Path(pending['folder'])/f'job-{attempt:03d}').exists():attempt+=1
                job=Path(pending['folder'])/f'job-{attempt:03d}';pending['job']=str(job)
                pending['activity_file']=str(job/'activity.json')
                self.activity_view=telemetry.ActivityView();self.checkpoint_view=telemetry.ActivityView();self.watchdog=None
                self.state.update(stage='training',stop_reason=None);self.save();self.status(True)
                environment=dict(__import__('os').environ);environment['ACH_TRAIN_ACTIVITY_FILE']=pending['activity_file']
                self.watchdog=ProgressWatchdog(environment['ACH_TRAIN_ACTIVITY_FILE'],**self.plan['watchdog']) if self.plan.get('watchdog') else None
                receipt=run_owned(command,job,self.plan['deadline_epoch'],on_poll=lambda p,f:self.status(),env=environment,watchdog=self.watchdog)
                if receipt['deadline_reached']:
                    path=run/'checkpoint.json'
                    if path.exists() and remaining_updates(read(path),pending['target_iterations'])==0:self.finish(receipt)
                    return self.stop('deadline')
                if receipt.get('status')=='watchdog_stopped':self.abandon_stalled_batch(receipt);continue
                if receipt['actual_exit_code']!=0:return self.stop('child_failure',receipt['actual_exit_code'])
                self.finish(receipt)
        except KeyboardInterrupt:return self.stop('interrupted',130)
        except (OSError,ValueError,KeyError,TypeError) as error:
            self.state['error']=repr(error);self.state['error_context']=telemetry.error_context(error,'Campaign.run');return self.stop('controller_or_input_error',1)
        finally:self.lock.close()


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    mode=parser.add_mutually_exclusive_group(required=True);mode.add_argument('--out',type=Path);mode.add_argument('--resume',type=Path)
    parser.add_argument('--stop-at');parser.add_argument('--prepare-only',action='store_true')
    parser.add_argument('--trainer',type=Path,default=ROOT/'runs/ach-809/target/release/ach-train.exe')
    parser.add_argument('--catalog',type=Path,default=ROOT/'runs/ach-1059/export-qualified/catalog.json')
    parser.add_argument('--pools',type=Path,default=ROOT/'tools/fixtures/faction-pools-v1.json')
    parser.add_argument('--initial-policy',type=Path,default=ROOT/'models/platoon/competence-bootstrap-v2-2026-10-23.json')
    parser.add_argument('--sampling-config',type=Path,default=ROOT/'examples/bar-procedural-training/overnight.json')
    parser.add_argument('--workers',type=int,default=min(__import__('os').cpu_count() or 1,8));parser.add_argument('--seed',type=int,default=1063);parser.add_argument('--iterations-per-batch',type=int,default=1)
    parser.add_argument('--episode-schedule',choices=EPISODE_SCHEDULES)
    parser.add_argument('--initial-phase-fusion',choices=INITIAL_PHASE_FUSIONS)
    parser.add_argument('--diagnostics',action='store_true',default=None,help='include native training diagnostics in a new campaign')
    parser.add_argument('--stall-seconds',type=float,help='abandon a batch after this long without a completed episode; requires --batch-seconds')
    parser.add_argument('--batch-seconds',type=float,help='hard per-child budget, including absent telemetry; zero disables both watchdog limits')
    args=parser.parse_args()
    if args.resume and (args.episode_schedule is not None or args.initial_phase_fusion is not None or args.diagnostics is not None):parser.error('resume uses the original frozen performance controls; overrides are not allowed')
    if args.resume and (args.stop_at or args.prepare_only):parser.error('resume uses the original frozen deadline; it cannot be extended')
    if args.resume and (args.stall_seconds is not None or args.batch_seconds is not None):parser.error('resume uses the original frozen watchdog limits')
    if args.out and not args.stop_at:parser.error('--out requires --stop-at with explicit UTC offset')
    if sys.platform!='win32':parser.error('owned background trainer jobs require Windows')
    try:
        if args.out:
            root=prepare(args.out,trainer=args.trainer,catalog=args.catalog,pools=args.pools,initial_policy=args.initial_policy,sampling=read(args.sampling_config),stop_at=args.stop_at,workers=args.workers,seed=args.seed,iterations=args.iterations_per_batch,episode_schedule=args.episode_schedule or 'input_order',initial_phase_fusion=args.initial_phase_fusion or 'separate',diagnostics=bool(args.diagnostics),stall_seconds=args.stall_seconds if args.stall_seconds is not None else 0,batch_seconds=args.batch_seconds if args.batch_seconds is not None else 0)
            if args.prepare_only:print(root,flush=True);return 0
        else:root=args.resume
        plan=read(Path(root)/'plan.json');verify_files(plan['frozen_sha256'])
        frozen_controller=Path(plan['scripts']['run-procedural-training.py']).resolve(strict=True)
        if Path(__file__).resolve()!=frozen_controller:
            return subprocess.call([sys.executable,str(frozen_controller),'--resume',str(Path(root).resolve())],env=dict(__import__('os').environ),creationflags=getattr(subprocess,'CREATE_NO_WINDOW',0))
        return Campaign(root).run()
    except (OSError,ValueError,KeyError,TypeError) as error:parser.exit(1,f'procedural-training: {error}\n')


if __name__=='__main__':raise SystemExit(main())
