"""Launch a qualified hybrid profile; --check never prepares or starts training."""
import argparse
import datetime
import importlib.util
import json
from pathlib import Path
import subprocess
import sys
import time
import training_sources

REPO=Path(__file__).resolve().parents[1]


def module(name,path):
    spec=importlib.util.spec_from_file_location(name,path)
    value=importlib.util.module_from_spec(spec);spec.loader.exec_module(value);return value


legacy=module('hybrid_launch_source',REPO/'tools/launch-long-training.py')
owned=module('hybrid_launch_owned',REPO/'tools/run-procedural-training.py')
sha=legacy.sha
read=legacy.read


def launch_cutoff(hours,stop_at,*,now=None):
    if stop_at is None:return legacy.deadline_after(hours).isoformat()
    epoch=owned.parse_deadline(stop_at)
    if epoch<=(time.time() if now is None else now):raise ValueError('absolute cutoff is already past')
    return datetime.datetime.fromtimestamp(epoch,datetime.timezone.utc).isoformat()


def check_bindings(profile):
    for path,expected in profile['input_sha256'].items():
        if sha(path)!=expected:raise ValueError('prepared input changed; prepare again: '+path)


def launch_arguments(profile,out,policy,cutoff,mode):
    if mode not in ('hybrid','batch'):raise ValueError('mode must be hybrid or batch')
    workers=profile['workers']
    if type(workers)!=int or workers<4 or workers>32 or workers%2:raise ValueError('hybrid worker count must be even and 4..32')
    batch,pipeline=(workers//2,workers//2) if mode=='hybrid' else (workers,0)
    sampling=profile.get('pipeline_sampling')
    if sampling and sampling['mode']=='preselected_cohort_v1' and not pipeline:
        raise ValueError('cohort sampling requires hybrid mode and pipeline workers')
    command=[sys.executable,'-B',str(REPO/'tools/run-hybrid-training.py'),'--out',str(out),'--stop-at',cutoff,
             '--trainer',profile['trainer'],'--catalog',profile['catalog'],'--pools',profile['pools'],
             '--initial-policy',str(policy),'--sampling-config',profile['sampling_config'],
             '--batch-workers',str(batch),'--pipeline-workers',str(pipeline),'--seed',str(profile['seed'])]
    for key in ('update_episodes','panel_cases','job_seconds','evaluation_interval_seconds'):
        command+=['--'+key.replace('_','-'),str(profile[key])]
    if sampling:
        command+=['--pipeline-sampling',sampling['mode']]
        for key in ('failure_policy','max_attempts'):
            if key in sampling:command+=['--cohort-'+key.replace('_','-'),str(sampling[key])]
    if 'sampling_temperature' in profile:
        command+=['--sampling-temperature',str(profile['sampling_temperature'])]
    if profile.get('retention'):
        command+=['--retention-config',str(profile.get('retention_config',Path(out)/'retention.json')),'--role',profile.get('role','training')]
    return command


def run_owned_controller(command):
    """Attach and await a known child with cleanup covering attachment failure."""
    process=None;job=None;waited=False
    try:
        process=subprocess.Popen(command,cwd=REPO)
        if process.poll() is None:job=owned.attach_owned_job(process)
        try:
            code=process.wait();waited=True;return code
        except KeyboardInterrupt:
            try:process.wait(timeout=10);waited=True
            except subprocess.TimeoutExpired:pass
            return 130
    finally:
        try:
            if job is not None:job.close()
        finally:
            if process is not None and not waited:
                if process.poll() is None:
                    try:process.terminate()
                    except ProcessLookupError:pass
                try:process.wait(timeout=10)
                except subprocess.TimeoutExpired:
                    process.kill();process.wait(timeout=10)


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--prepared-dir',type=Path,required=True)
    parser.add_argument('--hours',type=float,default=24)
    parser.add_argument('--stop-at',help='absolute ISO cutoff; setup never extends it')
    parser.add_argument('--mode',choices=('hybrid','batch'),default='hybrid')
    parser.add_argument('--check',action='store_true')
    parser.add_argument('--source-model',type=Path)
    parser.add_argument('--baseline',action='store_true')
    parser.add_argument('--pin',action='store_true',help='keep this new run in full, including raw experience')
    args=parser.parse_args();here=args.prepared_dir.resolve();profile=read(here/'profile.json')
    requested_cutoff=launch_cutoff(args.hours,args.stop_at);check_bindings(profile)
    launch_arguments(profile,REPO/'runs/readiness-preview-only','readiness-actor',requested_cutoff,args.mode)
    selected=None
    if profile.get('retention'):
        selected=training_sources.select_source(profile,here,source_model=args.source_model,baseline=args.baseline)
        source=selected['source_campaign'];checkpoint=selected['source_checkpoint']
        actor=selected['actor'];actor_hash=selected['actor_sha256']
    else:
        if args.source_model or args.baseline or args.pin:raise ValueError('prepare a managed profile for source selection and pins')
        source_profile=Path(profile['source_profile'])
        source,state,checkpoint,actor,actor_hash=legacy.select_source(read(source_profile),source_profile.parent)
    # Maintenance may archive this original path. Capture its provenance while
    # the verified source is still present; staged actor weights are already in memory.
    checkpoint_digest=sha(checkpoint) if checkpoint else None
    scan=subprocess.run(['powershell','-NoProfile','-Command',"@(Get-Process -Name ach-train -ErrorAction SilentlyContinue).Count"],
                        capture_output=True,text=True,timeout=20)
    if scan.returncode:raise ValueError('cannot verify active trainers')
    active=int(scan.stdout.strip());blocked=active>0
    for receipt in (here/'launches').glob('*/launch.json'):
        output=Path(read(receipt)['output'])
        if (output/'state.json').exists() and read(output/'state.json')['stage']!='stopped':blocked=True
    batch,pipeline=(profile['workers']//2,profile['workers']//2) if args.mode=='hybrid' else (profile['workers'],0)
    report=dict(ready=not blocked,launch_blocked=blocked,active_trainers=active,mode=args.mode,batch_workers=batch,
        pipeline_workers=pipeline,hours_after_launch=args.hours if args.stop_at is None else max(0,(owned.parse_deadline(requested_cutoff)-time.time())/3600),source_checkpoint=str(checkpoint) if checkpoint else None,source_actor_sha256=actor_hash,
        qualification='Whole-match pipeline; exact-version PPO. Streaming games not implemented. No production promotion.')
    report['pipeline_sampling']=profile.get('pipeline_sampling',{'mode':'legacy_first_completed_v1'})
    report['sampling_temperature']=profile.get('sampling_temperature',4.0)
    if args.stop_at is not None:report['absolute_cutoff']=requested_cutoff
    if selected:
        report['source_selection']={k:v for k,v in selected.items()if k!='actor'}
        report['retention']=profile['retention']
        report['full_run_pin']=args.pin
    print(json.dumps(report,indent=2),flush=True)
    if args.check:return 0
    if blocked:raise ValueError('a trainer or prior experiment controller is active; stop it before launching')
    stamp=datetime.datetime.now(datetime.timezone.utc).strftime('%Y%m%dT%H%M%S%fZ')
    folder=here/'launches'/stamp;folder.mkdir(parents=True)
    policy=folder/'source-actor.json';owned.persist(policy,actor)
    out=REPO/'runs'/('hybrid-training-'+stamp)
    cutoff=launch_cutoff(args.hours,args.stop_at)
    launch_profile=dict(profile)
    if profile.get('retention'):
        from training_history import compact_managed_sessions
        retention=dict(profile['retention'])
        if selected:retention['source_selection']={k:v for k,v in selected.items()if k!='actor'}
        started=time.monotonic()
        def maintenance_progress(event):
            detail=' '.join(f'{k}={v}' for k,v in event.items() if k!='phase')
            print(f'history maintenance +{time.monotonic()-started:.0f}s: {event["phase"]} {detail}'.rstrip(),flush=True)
        maintenance=compact_managed_sessions(REPO/'runs',retention['history_root'],history_limit_bytes=retention['history_limit_bytes'],progress=maintenance_progress)
        if maintenance['status']!='within_budget':raise ValueError('history budget blocked: '+maintenance['reason'])
        retention['history_base_bytes']=maintenance['retained_bytes']
        retained_path=folder/'retention.json';owned.persist(retained_path,retention)
        launch_profile['retention_config']=str(retained_path)
        report['history_maintenance']=maintenance
        if args.pin:
            from training_history import set_pin
            set_pin(out,retention['history_root'],True)
    command=launch_arguments(launch_profile,out,policy,cutoff,args.mode)
    report.update(output=str(out),stop_at=cutoff,command=command,source_checkpoint_sha256=checkpoint_digest,
                  role=profile.get('role','training'))
    owned.persist(folder/'launch.json',report)
    # Inherit console progress and own the complete controller/native process tree.
    return run_owned_controller(command)


if __name__=='__main__':
    try:raise SystemExit(main())
    except (OSError,ValueError,KeyError,TypeError,subprocess.SubprocessError) as error:
        print('hybrid launch refused: '+str(error),file=sys.stderr);raise SystemExit(1)
