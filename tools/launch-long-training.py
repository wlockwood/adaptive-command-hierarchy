"""Launch a fresh bounded campaign after the current trainer has stopped."""
import argparse,datetime,hashlib,json,math,subprocess,sys
from pathlib import Path
REPO=Path(__file__).resolve().parents[1]
def read(path):return json.loads(Path(path).read_text(encoding='utf-8-sig'))
def sha(path):return hashlib.sha256(Path(path).read_bytes()).hexdigest()
def deadline_after(hours,now=None):
    if not math.isfinite(hours) or hours<=0:raise ValueError('hours must be positive and finite')
    try:return (now or datetime.datetime.now(datetime.timezone.utc))+datetime.timedelta(hours=hours)
    except OverflowError as error:raise ValueError('hours exceeds the supported calendar range') from error

def select_source(profile,prepared_dir):
    """Continue the most recent committed actor, including this launcher's runs."""
    baseline=Path(profile['source_campaign'])
    if sha(baseline/'plan.json')!=profile['source_plan_sha256']:raise ValueError('source campaign plan changed')
    candidates={baseline}
    for receipt in (Path(prepared_dir)/'launches').glob('*/launch.json'):
        output=Path(read(receipt)['output'])
        if (output/'state.json').is_file():candidates.add(output)
    committed=[]
    for source in sorted(candidates):
        state=read(source/'state.json')
        if sha(source/'plan.json')!=state['plan_sha256']:raise ValueError('campaign plan changed: '+str(source))
        if state['stage']!='stopped':raise ValueError('prior campaign is still active: '+str(source))
        if state['completed']:
            last=state['completed'][-1]
            committed.append((datetime.datetime.fromisoformat(last['completed_utc']),str(source),source,state,last))
    if not committed:raise ValueError('no completed source checkpoint')
    _,_,source,state,last=max(committed,key=lambda item:item[:2])
    checkpoint=Path(last['run'])/'checkpoint.json';actor=read(checkpoint)['actor']
    actor_hash=hashlib.sha256(json.dumps(actor,sort_keys=True).encode()).hexdigest()
    if actor_hash!=last['raw_actor_sha256']:raise ValueError('committed actor hash mismatch')
    if actor['feature_schema']!='ach-platoon-features-v3':raise ValueError('incompatible source actor')
    return source,state,checkpoint,actor,actor_hash

def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--check',action='store_true',help='read-only readiness; never launch')
    parser.add_argument('--hours',type=float)
    parser.add_argument('--prepared-dir',type=Path,required=True)
    args=parser.parse_args();here=args.prepared_dir.resolve();profile=read(here/'profile.json')
    hours=profile['hours']if args.hours is None else args.hours
    deadline_after(hours)
    for filename,expected in profile['input_sha256'].items():
        if sha(filename)!=expected:raise ValueError('prepared input changed; prepare again: '+filename)
    source,state,checkpoint,actor,actor_hash=select_source(profile,here)
    # A second controller must not compete with the existing campaign.
    scan=subprocess.run(['powershell','-NoProfile','-Command',"@(Get-Process -Name ach-train -ErrorAction SilentlyContinue).Count"],capture_output=True,text=True,timeout=20)
    if scan.returncode:raise ValueError('could not verify active trainers')
    live=int(scan.stdout.strip());blocked=state['stage']!='stopped' or live>0
    report={'ready':True,'launch_blocked':blocked,'source_stage':state['stage'],'active_trainers':live,'source_campaign':str(source),'source_committed_batches':len(state['completed']),'selected_source_checkpoint':str(checkpoint),'selected_actor_sha256':actor_hash,'hours_after_launch':hours,'workers':profile['workers'],'continuation':profile['continuation'],'training_scope':profile['training_scope'],'stall_seconds':profile['stall_seconds'],'batch_seconds':profile['batch_seconds']}
    print(json.dumps(report,indent=2),flush=True)
    if args.check:return 0
    if blocked:raise ValueError('current campaign/trainer is active; wait until it stops, then run this launcher again')
    stamp=datetime.datetime.now(datetime.timezone.utc).strftime('%Y%m%dT%H%M%S%fZ')
    receipt=here/'launches'/stamp;receipt.mkdir(parents=True)
    policy=receipt/'latest-committed-policy.json';policy.write_text(json.dumps(actor)+'\n')
    out=REPO/'runs'/('long-training-'+stamp)
    cutoff=deadline_after(hours).isoformat()
    command=[sys.executable,'-B',str(REPO/'tools/run-procedural-training.py'),'--out',str(out),'--prepare-only','--stop-at',cutoff,'--trainer',profile['trainer'],'--catalog',profile['catalog'],'--pools',profile['pools'],'--initial-policy',str(policy),'--sampling-config',str(here/'sampling.json'),'--workers',str(profile['workers']),'--seed',str(profile['seed']),'--iterations-per-batch',str(profile['iterations_per_batch']),'--episode-schedule',profile['episode_schedule'],'--initial-phase-fusion',profile['initial_phase_fusion'],'--diagnostics']
    command+=['--stall-seconds',str(profile['stall_seconds']),'--batch-seconds',str(profile['batch_seconds'])]
    report.update(output=str(out),stop_at=cutoff,source_checkpoint_sha256=sha(checkpoint),prepare_command=command)
    (receipt/'launch.json').write_text(json.dumps(report,indent=2)+'\n')
    result=subprocess.run(command,cwd=REPO)
    if result.returncode:return result.returncode
    # Run only the freshly frozen controller and its frozen trainer/inputs.
    return subprocess.call([sys.executable,'-B',str(out/'frozen/scripts/run-procedural-training.py'),'--resume',str(out)],cwd=REPO)
if __name__=='__main__':
    try:raise SystemExit(main())
    except (OSError,ValueError,KeyError,TypeError,subprocess.SubprocessError)as error:
        print('long-run refused: '+str(error),file=sys.stderr);raise SystemExit(1)
