"""Prepare a new retention-enabled hybrid profile from qualified immutable data.

No trainer is launched. Source tool bindings may drift during implementation;
qualified data and the source profile's own ready manifest must remain exact.
"""
from __future__ import annotations
import argparse
import hashlib
import importlib.util
import json
import math
import os
from pathlib import Path
import shutil
import stat
import sys

HERE=Path(__file__).resolve().parent
REPO=HERE.parent
if str(HERE) not in sys.path:sys.path.insert(0,str(HERE))
from training_sources import validate_actor
from hybrid_scheduler import LEGACY_SAMPLING, COHORT_SAMPLING, HALT_POLICY


def module(name,path):
    spec=importlib.util.spec_from_file_location(name,path)
    value=importlib.util.module_from_spec(spec);spec.loader.exec_module(value);return value


legacy=module('prepare_hybrid_legacy_source',HERE/'launch-long-training.py')


def read(path):return json.loads(Path(path).read_text(encoding='utf-8-sig'))


def sha(path):
    digest=hashlib.sha256()
    with Path(path).open('rb') as stream:
        for block in iter(lambda:stream.read(1024*1024),b''):digest.update(block)
    return digest.hexdigest()


def _plain(path):
    from training_retention import _normal_path
    path=Path(os.path.abspath(_normal_path(path)))
    for item in (path,*path.parents):
        try:info=item.lstat()
        except FileNotFoundError:continue
        if stat.S_ISLNK(info.st_mode) or getattr(info,'st_file_attributes',0)&0x400:
            raise ValueError('symlink/reparse profile path refused: '+str(item))
    return path


def _write(path,value):
    data=json.dumps(value,indent=2,sort_keys=True,allow_nan=False)+'\n'
    with path.open('x',encoding='utf8') as stream:stream.write(data);stream.flush();os.fsync(stream.fileno())


TOOLS=('Start-HybridTraining.ps1','launch-hybrid-training.py','run-hybrid-training.py',
       'hybrid_scheduler.py','hybrid_registry.py','launch-long-training.py','run-procedural-training.py',
       'procedural_telemetry.py','supervise-training.py','prepare-procedural-battles.py','movement_terrain.py',
       'fixtures/bar-ground-movement-v1.json','training_retention.py','training_history.py','training_sources.py',
       'manage-training-runs.py','prepare-hybrid-training.py','training_storage.py','training_case_cache.py')


def _qualified_profile(source):
    ready=read(_plain(source/'ready-sha256.json'))
    if not isinstance(ready,dict) or not all(name in ready for name in ('profile.json','sampling.json')):
        raise ValueError('source ready manifest must bind profile and sampling')
    for name,digest in ready.items():
        path=_plain(source/name)
        if not path.is_relative_to(source) or not path.is_file() or sha(path)!=digest:
            raise ValueError('qualified ready file changed: '+str(name))
    profile=read(source/'profile.json');bindings=profile.get('input_sha256')
    if profile.get('schema_version')!=1 or not isinstance(bindings,dict):raise ValueError('unrecognized source profile')
    data_keys=('trainer','catalog','pools','sampling_config','source_profile')
    for key in data_keys:
        path=_plain(profile[key])
        if str(path) not in bindings:raise ValueError('qualified data lacks binding: '+key)
        if sha(path)!=bindings[str(path)]:raise ValueError('qualified data changed: '+str(path))
    if _plain(profile['sampling_config'])!=source/'sampling.json':raise ValueError('source sampling path does not match qualified sampling')
    for filename,digest in bindings.items():
        path=_plain(filename)
        current_tool=path.is_relative_to(HERE) and path.suffix.lower() in ('.py','.ps1')
        if not current_tool and sha(path)!=digest:raise ValueError('qualified data changed: '+str(path))
    read(profile['sampling_config'])
    return profile


def prepare_profile(source_prepared,out,*,workers=None,soft_bytes=4*2**30,hard_bytes=12*2**30,
                    history_limit_bytes=20*2**30,minimum_free_bytes=10*2**30,history_root=None,
                    pipeline_sampling=None,sampling_temperature=None,seed=None,panel_cases=None):
    source=_plain(source_prepared);out=_plain(out)
    if out.exists():raise ValueError('new prepared output must be absent')
    if out.is_relative_to(source) or source.is_relative_to(out):raise ValueError('new and source profiles must have separate roots')
    for key,value in dict(soft_bytes=soft_bytes,hard_bytes=hard_bytes,history_limit_bytes=history_limit_bytes,minimum_free_bytes=minimum_free_bytes).items():
        if type(value)!=int or value<=0:raise ValueError(key+' must be positive integer bytes')
    if not 0<soft_bytes<=hard_bytes:raise ValueError('working thresholds require 0 < soft <= hard')
    if pipeline_sampling is not None and pipeline_sampling not in (LEGACY_SAMPLING,COHORT_SAMPLING):
        raise ValueError('unknown pipeline sampling mode')
    if sampling_temperature is not None and (type(sampling_temperature) not in (int,float) or not math.isfinite(sampling_temperature) or sampling_temperature<=0):
        raise ValueError('sampling temperature must be positive finite')
    if seed is not None and (type(seed)!=int or not 0<=seed<2**64):raise ValueError('invalid seed')
    if panel_cases is not None and (type(panel_cases)!=int or not 4<=panel_cases<=128):raise ValueError('invalid panel cases')
    profile=_qualified_profile(source)
    if pipeline_sampling is None and 'pipeline_sampling' in profile:
        inherited_sampling=dict(profile['pipeline_sampling'])
    else:inherited_sampling=None
    if sampling_temperature is None:sampling_temperature=profile.get('sampling_temperature')
    worker_count=profile['workers'] if workers is None else workers
    if type(worker_count)!=int or worker_count<4 or worker_count>32 or worker_count%2:
        raise ValueError('workers must be even and 4..32')
    for key in ('seed','update_episodes','panel_cases','job_seconds','evaluation_interval_seconds'):
        value=profile[key]
        if type(value) not in (int,float) or not math.isfinite(value) or (key!='seed' and value<=0):raise ValueError('invalid source option: '+key)
    legacy_profile=_plain(profile['source_profile'])
    _,_,checkpoint,actor,_=legacy.select_source(read(legacy_profile),legacy_profile.parent)
    validate_actor(actor)
    current_bindings={str(_plain(HERE/name)):sha(_plain(HERE/name)) for name in TOOLS}
    history=_plain(history_root if history_root is not None else out.parent/'training-history')
    if history.is_relative_to(out) or out.is_relative_to(history):raise ValueError('history and prepared profile roots must be separate')
    retention=dict(schema=1,enabled=True,soft_bytes=soft_bytes,hard_bytes=hard_bytes,history_limit_bytes=history_limit_bytes,
                   minimum_free_bytes=minimum_free_bytes,history_root=str(history))
    result={key:profile[key] for key in ('schema_version','source_profile','seed','update_episodes','panel_cases','job_seconds','evaluation_interval_seconds')}
    result.update(workers=worker_count,history_root=str(history),retention=retention,
                  actor_contract={key:actor[key] for key in ('feature_schema','input_names','action_names')},
                  lineage_prepared_dirs=list(dict.fromkeys([str(source),*(str(_plain(p)) for p in profile.get('lineage_prepared_dirs',[]))])),
                  role=profile.get('role','training'),baseline_source_checkpoint=str(checkpoint))
    if pipeline_sampling is not None:
        result['pipeline_sampling']=dict(schema_version=1,mode=pipeline_sampling)
        if pipeline_sampling==COHORT_SAMPLING:
            result['pipeline_sampling'].update(failure_policy=HALT_POLICY,max_attempts=2)
    elif inherited_sampling is not None:result['pipeline_sampling']=inherited_sampling
    if sampling_temperature is not None:result['sampling_temperature']=float(sampling_temperature)
    if seed is not None:result['seed']=seed
    if panel_cases is not None:result['panel_cases']=panel_cases
    # All checks above are read-only. Publish ready-sha256.json last, so a failed
    # preparation never presents a partial copy as a qualified launch profile.
    out.mkdir(parents=True,exist_ok=False);(out/'frozen').mkdir()
    for key,name in (('trainer','ach-train.exe'),('catalog','catalog.json'),('pools','faction-pools.json')):
        destination=_plain(out/'frozen'/name);shutil.copyfile(_plain(profile[key]),destination)
        if sha(destination)!=profile['input_sha256'][str(_plain(profile[key]))]:raise ValueError('qualified data changed during copy: '+key)
        result[key]=str(destination);current_bindings[str(destination)]=sha(destination)
    sampling=out/'sampling.json';shutil.copyfile(profile['sampling_config'],sampling)
    if sha(sampling)!=profile['input_sha256'][str(_plain(profile['sampling_config']))]:raise ValueError('qualified sampling changed during copy')
    baseline=out/'frozen/baseline-actor.json';_write(baseline,actor)
    result.update(sampling_config=str(sampling),baseline_actor=str(baseline),retention_config=str(out/'retention.json'))
    _write(out/'retention.json',retention)
    for path in (sampling,baseline,out/'retention.json',legacy_profile):current_bindings[str(path)]=sha(path)
    result['input_sha256']=current_bindings
    _write(out/'profile.json',result)
    _write(out/'ready-sha256.json',{name:sha(out/name) for name in ('profile.json','sampling.json','retention.json')})
    return result


def _gib(value):
    number=float(value)
    if not math.isfinite(number) or number<0:raise argparse.ArgumentTypeError('GiB must be nonnegative and finite')
    return int(number*2**30)


def main(argv=None):
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--from-prepared',type=Path,required=True);parser.add_argument('--out',type=Path,required=True)
    parser.add_argument('--workers',type=int);parser.add_argument('--history-root',type=Path)
    parser.add_argument('--pipeline-sampling',choices=(LEGACY_SAMPLING,COHORT_SAMPLING))
    parser.add_argument('--sampling-temperature',type=float)
    parser.add_argument('--seed',type=int);parser.add_argument('--panel-cases',type=int)
    for name,default in (('soft',4),('hard',12),('history-limit',20),('minimum-free',10)):
        parser.add_argument('--'+name+'-gib',type=_gib,default=default*2**30)
    args=parser.parse_args(argv)
    try:
        result=prepare_profile(args.from_prepared,args.out,workers=args.workers,soft_bytes=args.soft_gib,hard_bytes=args.hard_gib,
                               history_limit_bytes=args.history_limit_gib,minimum_free_bytes=args.minimum_free_gib,history_root=args.history_root,
                               pipeline_sampling=args.pipeline_sampling,sampling_temperature=args.sampling_temperature,
                               seed=args.seed,panel_cases=args.panel_cases)
        print(json.dumps(result,indent=2));return 0
    except (ValueError,OSError,KeyError,TypeError) as exc:
        print('Hybrid preparation refused: '+str(exc),file=sys.stderr);return 2


if __name__=='__main__':raise SystemExit(main())
