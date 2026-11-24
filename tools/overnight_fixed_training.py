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
import math
import os
from pathlib import Path
import shutil
import struct
import subprocess
import sys
import threading
import time

HERE = Path(__file__).resolve().parent
if str(HERE) not in sys.path:
    sys.path.insert(0, str(HERE))

import frozen_build_receipt
from hybrid_registry import _replace_with_retry
from overnight_training_control import OwnedSuspension, TrainingControl, request_control
MAX_WORKERS = 256
MAX_ITERATIONS = 10000
PANEL_DEFAULTS = dict(train=128, development=32, final=32)
PANEL_RECIPES = ('procedural', 'contested_balanced')
MAX_PANEL_CASES = 2048
MAX_PREPARATION_WINDOW_SECONDS = 7 * 24 * 60 * 60


def preparation_settings(args, now=None):
    now = time.time() if now is None else now
    cutoffs = []
    for key in ('train_cutoff', 'final_cutoff'):
        value = getattr(args, key, None)
        if not isinstance(value, str): raise ValueError('explicit offset-bearing ' + key + ' required')
        parsed = datetime.datetime.fromisoformat(value)
        if parsed.tzinfo is None or parsed.utcoffset() is None: raise ValueError(key + ' requires timezone offset')
        cutoffs.append(parsed.timestamp())
    if not now < cutoffs[0] < cutoffs[1] <= now + MAX_PREPARATION_WINDOW_SECONDS:
        raise ValueError('cutoffs must be ordered, future and within seven days')
    for key, maximum in (('workers', MAX_WORKERS), ('iterations', MAX_ITERATIONS)):
        value = getattr(args, key, None)
        if type(value) is not int or not 1 <= value <= maximum: raise ValueError('invalid ' + key)
    if type(args.seed) is not int or not 0 <= args.seed <= 2**64-1-4096:
        raise ValueError('seed must leave space for independent panel seeds')
    if type(args.parallel_initial_reference) is not bool: raise ValueError('parallel reference flag must be boolean')
    panel_recipe = getattr(args, 'panel_recipe', 'procedural')
    if panel_recipe not in PANEL_RECIPES: raise ValueError('invalid panel_recipe: ' + repr(panel_recipe))
    settings = {key: getattr(args, key) for key in ('train_cutoff', 'final_cutoff', 'workers', 'iterations', 'seed', 'parallel_initial_reference')}
    settings['panel_recipe'] = panel_recipe
    for label, default in PANEL_DEFAULTS.items():
        key=label+'_cases';value=getattr(args,key,default)
        if type(value) is not int or not 1<=value<=MAX_PANEL_CASES:raise ValueError('invalid '+key)
        settings[key]=value
    return settings


class KeepAwake:
    """Thread-scoped Windows idle-sleep request; never changes a power plan or display."""
    def __init__(self, api=None):
        if api is None and sys.platform == 'win32':
            import ctypes
            api = ctypes.WinDLL('kernel32', use_last_error=True).SetThreadExecutionState
            api.argtypes = [ctypes.c_uint]; api.restype = ctypes.c_uint
        self.api = api
        self.requested = self.released = False

    def __enter__(self):
        if self.api is not None:
            if not self.api(0x80000001): raise OSError('cannot request training idle-sleep prevention')
            self.requested = True
        return self

    def __exit__(self, kind, value, trace):
        if self.requested:
            if not self.api(0x80000000): raise OSError('cannot release training idle-sleep prevention')
            self.released = True
        return False


def read(path): return json.loads(Path(path).read_text(encoding='utf-8-sig'))
def raw(value): return (json.dumps(value, sort_keys=True, indent=2, allow_nan=False) + '\n').encode()
def sha(path): return hashlib.sha256(Path(path).read_bytes()).hexdigest()
def stamp(): return datetime.datetime.now(datetime.timezone.utc).isoformat()
def epoch(value): return datetime.datetime.fromisoformat(value).timestamp()
def parameter_bytes(actor):return b''.join(struct.pack('<f',x) for x in actor['parameters'])
def make_awake_clock():
    """Seconds of AWAKE time: unlike time.monotonic() (GetTickCount64 on Windows/Python 3.10), it excludes system sleep.

    ACH-1268: a 710.8 s and a 2675.1 s S3 sleep were counted as no-progress time by time.monotonic(). Fail closed: on
    Windows refuse to run rather than silently fall back to a clock that counts suspension.
    """
    if sys.platform != 'win32': return time.monotonic  # CLOCK_MONOTONIC does not advance while suspended on Linux
    import ctypes
    function = ctypes.WinDLL('kernel32', use_last_error=True).QueryUnbiasedInterruptTime
    function.argtypes = [ctypes.POINTER(ctypes.c_ulonglong)]; function.restype = ctypes.c_int
    def awake():
        value = ctypes.c_ulonglong(0)  # per call: final evaluations poll from several threads
        if not function(ctypes.byref(value)): raise OSError('QueryUnbiasedInterruptTime failed; refusing sleep-inclusive stall clock')
        return value.value / 1e7  # 100 ns units
    awake()
    return awake


PAUSE_REPORT_SECONDS = 30.0


def persist(path, value):
    path = Path(path); temp = path.with_name(path.name + '.tmp')
    # A status reader can briefly deny Windows deletion/replacement. Publish
    # the same completed payload with the bounded registry retry policy.
    with temp.open('wb') as stream:
        stream.write(raw(value)); stream.flush(); os.fsync(stream.fileno())
    _replace_with_retry(temp, path)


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


def final_comparison(results, count):
    """Read paired final outcomes only after collection; never select a model."""
    indexed={row.get('key'):row for row in results}
    expected={f'final-{label}-{i:02d}' for label in ('initial','winner') for i in range(count)}
    if len(indexed)!=len(results) or set(indexed)!=expected:raise ValueError('incomplete/duplicate final pairs')
    for row in results:
        score=row.get('score')
        if type(score) not in (int,float) or not math.isfinite(score) or type(row.get('success')) is not bool:
            raise ValueError('invalid final pair result')
    pairs=[]
    for i in range(count):
        before=indexed[f'final-initial-{i:02d}'];after=indexed[f'final-winner-{i:02d}']
        pairs.append(dict(index=i,initial=before['score'],winner=after['score'],delta=after['score']-before['score'],
                          initial_success=before['success'],winner_success=after['success']))
    mean=lambda name:sum(p[name] for p in pairs)/count
    return dict(pairs=pairs,initial_mean=mean('initial'),winner_mean=mean('winner'),paired_mean_delta=mean('delta'),
        gains=sum(p['delta']>0 for p in pairs),losses=sum(p['delta']<0 for p in pairs),ties=sum(p['delta']==0 for p in pairs),
        success_to_failure=sum(p['initial_success'] and not p['winner_success'] for p in pairs),
        failure_to_success=sum(not p['initial_success'] and p['winner_success'] for p in pairs),
        promotion=False,interpretation='Held-out evaluation only; a development-selected actor may regress. No automatic promotion.')


def headroom(initial, checkpoint, row, *, max_dev_score_drop=None):
    counts = row.get('actor_advantage') or {}
    initial_dev = initial.get('best_development_score')
    first_dev = row.get('development_score')
    dev_delta = (first_dev - initial_dev
                 if type(initial_dev) in (int, float) and type(first_dev) in (int, float)
                 else None)
    checks = dict(eligible=counts.get('eligible', 0) > 0, nonzero_credit=counts.get('raw_nonzero', 0) > 0,
                  actor_adam_advanced=checkpoint['actor_optimizer']['step'] > initial['actor_optimizer']['step'],
                  actor_parameters_changed=parameter_bytes(checkpoint['actor']) != parameter_bytes(initial['actor']),
                  exactly_one_iteration=checkpoint['completed_iterations'] == 1)
    if max_dev_score_drop is not None:
        checks['development_non_regression'] = (
            dev_delta is not None and math.isfinite(dev_delta) and dev_delta >= -float(max_dev_score_drop)
        )
    return dict(passed=all(checks.values()), checks=checks, actor_advantage=counts,
                development_score_delta=dev_delta,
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
    settings = preparation_settings(args)
    out = args.out.resolve()
    if out.exists(): raise ValueError('prepare needs a NEW directory')
    for path in (args.trainer, args.catalog, args.pools, args.actor): path.resolve(strict=True)
    out.mkdir(parents=True); frozen = out/'frozen'; frozen.mkdir()
    scripts = frozen/'scripts'; scripts.mkdir()
    for name in ('overnight_fixed_training.py', 'overnight_training_control.py', 'frozen_build_receipt.py',
                 'hybrid_registry.py', 'run-procedural-training.py', 'procedural_telemetry.py',
                 'supervise-training.py', 'prepare-procedural-battles.py', 'movement_terrain.py',
                 'prepare_contested_defend_panels.py', 'platoon_panel_recipe.py'):
        shutil.copyfile(HERE/name, scripts/name)
    (scripts/'fixtures').mkdir()
    shutil.copyfile(HERE/'fixtures/bar-ground-movement-v1.json', scripts/'fixtures/bar-ground-movement-v1.json')
    for path, name in ((args.trainer,'ach-train.exe'), (args.catalog,'catalog.json'),
                       (args.pools,'faction-pools.json'), (args.actor,'initial-actor.json')):
        shutil.copyfile(path, frozen/name)
    build_receipt = frozen_build_receipt.locate_receipt(args.trainer)
    raw_receipt = read(build_receipt)
    build, receipt_kind = frozen_build_receipt.normalize_receipt(
        raw_receipt, build_receipt, sha(frozen/'ach-train.exe')
    )
    if receipt_kind == 'build-receipt':
        shutil.copyfile(build_receipt, frozen/'build-receipt.json')
    else:
        build['copied_from_receipt_sha256'] = sha(build_receipt)
        persist(frozen/'build-receipt.json', build)
    panels = {}
    dimensions={label:settings[label+'_cases'] for label in PANEL_DEFAULTS}
    if settings['panel_recipe'] == 'procedural':
        generator = load('overnight_generator', scripts/'prepare-procedural-battles.py')
        for index,(label,count) in enumerate(dimensions.items()):
            # Preserve the original default panel recipes. For larger panels the
            # generator's ceil(3*cases/4) train partition must contain every row.
            cases=(170 if label=='train' else 43) if count==PANEL_DEFAULTS[label] else max(4,(4*count+2)//3)
            seed=settings['seed']+1024*(index+1)
            folder = frozen/'panels'/label
            manifest = generator.build(folder, frozen/'catalog.json', frozen/'faction-pools.json', seed=seed,
                                       cases=cases,min_units=1,max_units=128,differential_terrain=True)
            rows = [r for r in manifest['cases'] if r['partition']=='train'][:count]
            panels[label] = [dict(path=str((folder/r['file']).resolve()), seed=r['generation_seed'],
                                 sha256=sha(folder/r['file']), horizon_ticks=read(folder/r['file'])['max_ticks']) for r in rows]
            if len(rows) != count: raise ValueError('generator produced insufficient cases')
    else:
        recipe_mod = load('overnight_contested_recipe', scripts/'platoon_panel_recipe.py')
        for index,(label,count) in enumerate(dimensions.items()):
            seed=settings['seed']+1024*(index+1)
            folder = frozen/'panels'/label
            manifest = recipe_mod.build_panel(folder, frozen/'catalog.json', frozen/'faction-pools.json',
                                              seed=seed, count=count, partition='train')
            panels[label] = [dict(path=str((folder/r['file']).resolve()), seed=r['generation_seed'],
                                 sha256=sha(folder/r['file']), horizon_ticks=read(folder/r['file'])['max_ticks'])
                             for r in manifest['cases']]
            if len(panels[label]) != count: raise ValueError('contested panel recipe produced insufficient cases')
    if not isolated(panels['train']+panels['development'], panels['final']): raise ValueError('final isolation failed')
    config = dict(schema_version=1, algorithm='ppo', train=[r['path'] for r in panels['train']],
                  development=[r['path'] for r in panels['development']], seeds=[panels['train'][0]['seed']],
                  development_seeds=[panels['development'][0]['seed']],
                  scenario_seed_overrides={r['path']:[r['seed']] for p in ('train','development') for r in panels[p]},
                  side=0, workers=settings['workers'], seed=settings['seed'], hidden=8, iterations=settings['iterations'], epochs=4,
                  batch_size=128, learning_rate=.0003, critic_learning_rate=.001, clip=.2, entropy=.02,
                  gamma=1., gae_lambda=1., initial_policy=str(frozen/'initial-actor.json'),
                  diagnostics=True,record_initial_state=True,reward_profile='resource_value_v3',research_only=True,
                  actor_advantage_baseline='initial_reference',actor_advantage_normalization='rms_scale',
                  actor_archive_interval=10,sampling_temperature=1.,scripted_baselines=False,
                  parallel_evaluation=True,parallel_initial_reference=settings['parallel_initial_reference'],episode_schedule='longest_estimated_work_first_v1',initial_phase_fusion='separate')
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
                    panel_dimensions=dimensions, panel_recipe=settings['panel_recipe'], accounting=accounting(*dimensions.values(),settings['iterations']),train_cutoff=settings['train_cutoff'],final_cutoff=settings['final_cutoff'],
                    preparation=settings,
                    cap_bytes=4*2**30,min_free_bytes=10*2**30,stall_seconds=300,workers=settings['workers'],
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


def continuation_accounting(dimensions, iterations):
    training=iterations*(dimensions['train']+dimensions['development'])
    final=2*dimensions['final']
    return dict(startup=0,gate=0,continuation=training,final=final,total=training+final,attempts=1+final)


def prepare_continuation(args):
    """Snapshot a stopped run into a NEW finite allowance; never alter its ledger."""
    source=args.source.resolve();out=args.out.resolve()
    if out.exists():raise ValueError('prepare-continuation needs a NEW directory')
    manifest=check(source,allow_expired=True)
    status=read(source/'status.json')
    if (not isinstance(status.get('status'),str) or status['status'] in ('running','completed','final_incomplete')
            or (source/'final').exists()):
        raise ValueError('continuation requires a stopped source with no final exposure')
    events=[json.loads(line) for line in (source/'ledger.jsonl').read_text().splitlines() if line.strip()]
    if any(str(row.get('key','')).startswith('final-') or row.get('event')=='winner_frozen' for row in events):
        raise ValueError('source final allowance already exposed')
    charges=[row for row in events if row.get('event')=='charge']
    if (sum(row['charged_episodes'] for row in charges)!=status['charged_episodes']
            or len(charges)!=status['charged_attempts']):
        raise ValueError('source ledger/status spent accounting mismatch')
    gate_path=source/'headroom-gate.json'
    gate_passed=(read(gate_path).get('passed') is True if gate_path.exists()
                 else manifest.get('continuation',{}).get('headroom_gate_passed') is True)
    if not gate_passed:raise ValueError('source has no passed headroom gate')
    # Verify only recorded trainer identities, without opening old outputs for mutation.
    if sys.platform=='win32':
        owned=load('continuation_owned',HERE/'run-procedural-training.py')
        for row in events:
            if row.get('event')=='launched':
                alive,identity=owned.recorded_process_state(row['pid'])
                if alive and (row.get('creation_filetime') is None or identity==row['creation_filetime']):
                    raise ValueError('source trainer is still active; stop it before preparing continuation')
    checkpoint=read(source/'learning/checkpoint.json')
    completed=checkpoint.get('completed_iterations')
    if type(completed) is not int or completed<1:raise ValueError('source has no committed PPO update')
    if type(args.iterations) is not int or not 1<=args.iterations<=MAX_ITERATIONS-completed:
        raise ValueError('invalid additional continuation iterations')
    train_cutoff=args.train_cutoff or manifest['train_cutoff']
    final_cutoff=args.final_cutoff or manifest['final_cutoff']
    parsed=[datetime.datetime.fromisoformat(value) for value in (train_cutoff,final_cutoff)]
    if any(value.tzinfo is None or value.utcoffset() is None for value in parsed):
        raise ValueError('continuation cutoffs require timezone offsets')
    if not time.time()<parsed[0].timestamp()<parsed[1].timestamp()<=time.time()+MAX_PREPARATION_WINDOW_SECONDS:
        raise ValueError('continuation cutoffs expired or invalid; explicitly supply future --train-cutoff and --final-cutoff')
    snapshot_paths=[source/'manifest.json',source/'ledger.jsonl',source/'status.json']
    if gate_path.exists():snapshot_paths.append(gate_path)
    snapshot_paths += [p for p in (source/'learning').rglob('*') if p.is_file() and not p.name.endswith('.tmp')]
    before={str(p):sha(p) for p in snapshot_paths}
    out.mkdir(parents=True);frozen=out/'frozen';scripts=frozen/'scripts';scripts.mkdir(parents=True)
    for name in ('overnight_fixed_training.py','overnight_training_control.py','frozen_build_receipt.py','hybrid_registry.py',
                 'run-procedural-training.py','procedural_telemetry.py','supervise-training.py',
                 'prepare-procedural-battles.py','movement_terrain.py',
                 'prepare_contested_defend_panels.py','platoon_panel_recipe.py'):
        shutil.copyfile(HERE/name,scripts/name)
    for path in snapshot_paths:
        relative=path.relative_to(source)
        destination=(frozen/'resume'/relative.relative_to('learning')) if relative.parts[0]=='learning' else frozen/'source'/relative
        destination.parent.mkdir(parents=True,exist_ok=True);shutil.copyfile(path,destination)
    if any(sha(path)!=digest for path,digest in before.items()):raise ValueError('source changed during continuation snapshot')
    dimensions=manifest.get('panel_dimensions',PANEL_DEFAULTS)
    lineage=dict(source_root=str(source),source_manifest_sha256=sha(source/'manifest.json'),
        source_ledger_sha256=sha(source/'ledger.jsonl'),source_checkpoint_sha256=sha(source/'learning/checkpoint.json'),
        source_charged_episodes=status['charged_episodes'],source_charged_attempts=status['charged_attempts'],
        completed_iterations=completed,additional_iterations=args.iterations,
        headroom_gate_passed=True,
        transfer='byte-identical full checkpoint: actor, critic, Adam moments, counters, sampler RNG and initial reference',
        accounting='new prospective allowance; all source charges remain spent and are never refunded')
    new=dict(manifest)
    new.pop('preparation',None)
    new.update(format='ach-fixed-continuation-v1',created_utc=stamp(),continuation=lineage,
        accounting=continuation_accounting(dimensions,args.iterations),train_cutoff=train_cutoff,final_cutoff=final_cutoff)
    new['pins']=dict(manifest['pins'])
    new['pins'].update({str(p.resolve()):sha(p) for p in frozen.rglob('*') if p.is_file()})
    persist(out/'manifest.json',new)
    contract=dict(format='ach-fixed-continuation-contract-v1',explicit_start_required=True,
        manifest_sha256=sha(out/'manifest.json'),max_attempts=new['accounting']['attempts'],
        max_episodes=new['accounting']['total'],train_cutoff=train_cutoff,final_cutoff=final_cutoff,
        cap_bytes=new['cap_bytes'],min_free_bytes=new['min_free_bytes'],stall_seconds=new['stall_seconds'],
        scope='New prospective continuation allowance. Source charges stay spent. Launch only by explicit START.ps1 or run invocation.')
    persist(out/'continuation-contract.json',contract)
    launcher=["$ErrorActionPreference = 'Stop'",
        "python -B (Join-Path $PSScriptRoot 'frozen/scripts/overnight_fixed_training.py') run `",
        "  --root $PSScriptRoot --contract (Join-Path $PSScriptRoot 'continuation-contract.json') `",
        "  --contract-sha256 '"+sha(out/'continuation-contract.json')+"'",
        'if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }','']
    (out/'START.ps1').write_text('\n'.join(launcher),encoding='utf-8')
    check(out)
    print(json.dumps(dict(prepared=str(out),manifest_sha256=sha(out/'manifest.json'),accounting=new['accounting'],
                         launched=False,start=str(out/'START.ps1'),explicit_start_required=True),indent=2))


def check(root, contract=None, contract_sha256=None, allow_expired=False):
    root = Path(root).resolve(); manifest = read(root/'manifest.json'); verify(manifest['pins'])
    config = read(manifest['config'])
    if not (1 <= config['iterations'] <= MAX_ITERATIONS and 1 <= config['workers'] <= MAX_WORKERS):
        raise ValueError('config bounds changed')
    dimensions=manifest.get('panel_dimensions',PANEL_DEFAULTS)
    if set(dimensions)!=set(PANEL_DEFAULTS) or any(type(n) is not int or not 1<=n<=MAX_PANEL_CASES for n in dimensions.values()):
        raise ValueError('panel dimensions invalid')
    if any(len(manifest['panels'][label])!=dimensions[label] for label in PANEL_DEFAULTS):
        raise ValueError('panel dimensions changed')
    if config['train']!=[r['path'] for r in manifest['panels']['train']] or config['development']!=[r['path'] for r in manifest['panels']['development']]:
        raise ValueError('config panel identity changed')
    if manifest['workers'] != config['workers']: raise ValueError('worker identity changed')
    expected_accounting=(continuation_accounting(dimensions,manifest['continuation']['additional_iterations'])
        if 'continuation' in manifest else accounting(*(dimensions[label] for label in PANEL_DEFAULTS),config['iterations']))
    if manifest['accounting'] != expected_accounting: raise ValueError('accounting changed')
    if not epoch(manifest['train_cutoff']) < epoch(manifest['final_cutoff']): raise ValueError('cutoff order changed')
    if 'preparation' in manifest:
        expected = {key: config[key] for key in ('workers','iterations','seed','parallel_initial_reference')}
        expected.update({key: manifest[key] for key in ('train_cutoff','final_cutoff')})
        # Original frozen manifests predate configurable panel sizes and recipes.
        if 'panel_dimensions' in manifest:expected.update({label+'_cases':dimensions[label] for label in PANEL_DEFAULTS})
        if 'panel_recipe' in manifest:
            if manifest['panel_recipe'] not in PANEL_RECIPES: raise ValueError('invalid panel recipe')
            expected['panel_recipe'] = manifest['panel_recipe']
        if manifest['preparation'] != expected: raise ValueError('preparation identity changed')
    if not isolated(manifest['panels']['train']+manifest['panels']['development'],manifest['panels']['final']):
        raise ValueError('heldout isolation failed')
    if not allow_expired and epoch(manifest['final_cutoff']) <= time.time(): raise ValueError('absolute deadline expired')
    if contract is not None:
        if sha(contract) != contract_sha256: raise ValueError('contract digest differs')
        value = read(contract)
        reviewed=value.get('format')=='ach-1225-root-contract-v1' and value.get('root_reviewed') is True
        continuation=('continuation' in manifest and value.get('format')=='ach-fixed-continuation-contract-v1'
                      and value.get('explicit_start_required') is True)
        if not (reviewed or continuation):
            raise ValueError('missing root review')
        required = dict(manifest_sha256=sha(root/'manifest.json'),max_attempts=manifest['accounting']['attempts'],max_episodes=manifest['accounting']['total'],
                        train_cutoff=manifest['train_cutoff'],final_cutoff=manifest['final_cutoff'],cap_bytes=4*2**30,min_free_bytes=10*2**30,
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
    def __init__(self, root, manifest, clock=None, wall=None):
        # `clock` measures AWAKE seconds (stall limit); `wall` is only used to audit suspension, never to decide a stall.
        self.root=root; self.manifest=manifest; self.clock=clock or make_awake_clock(); self.wall=wall or time.time
        self.last_progress=self.clock(); self.progress=None
        self.archive_iteration=0; self.actor_digest=None; self.identical=0; self.last_snapshot=None
        self.pause_mark=(self.clock(), self.wall()); self.paused_seconds=0.0; self.pauses=[]; self.detail=None
        self.next_review=self.last_progress; self.review_count=0; self.resume_review=False
        self.training_pause_mark=None; self.explicit_paused_seconds=0.0

    def account_training_pause(self):
        if self.training_pause_mark is not None:
            now=self.clock(); elapsed=max(0.,now-self.training_pause_mark)
            self.last_progress+=elapsed; self.next_review+=elapsed
            self.explicit_paused_seconds+=elapsed; self.training_pause_mark=now

    def set_training_paused(self, paused):
        self.account_training_pause()
        self.training_pause_mark=self.clock() if paused else None

    def note_pause(self):
        awake, wall = self.clock(), self.wall()
        slept = max(0.0, (wall - self.pause_mark[1]) - (awake - self.pause_mark[0])); self.pause_mark = (awake, wall)
        if slept >= PAUSE_REPORT_SECONDS:
            self.paused_seconds += slept; self.pauses.append(dict(utc=stamp(), seconds=round(slept, 3)))
            self.resume_review=True

    def poll(self):
        self.account_training_pause(); self.note_pause(); activity={}; checkpoint=None
        try: activity=read(self.root/'activity.json')
        except (OSError,ValueError): pass
        try: checkpoint=read(self.root/'learning/checkpoint.json')
        except (OSError,ValueError): pass
        progress=(activity.get('phase'),activity.get('finished_episodes'),activity.get('native_ticks'),
                  checkpoint.get('completed_iterations') if checkpoint else None)
        if progress != self.progress: self.progress=progress;self.last_progress=self.clock()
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
        if self.resume_review or self.clock() >= self.next_review:
            review=dict(utc=stamp(),reason='resume' if self.resume_review else ('initial' if not self.review_count else 'periodic'),
                        activity=activity,committed=self.last_snapshot,paused_seconds=round(self.paused_seconds,3),
                        unchanged_awake_seconds=round(self.clock()-self.last_progress,3))
            with (self.root/'health-reviews.jsonl').open('ab') as stream:
                stream.write(raw(review).replace(b'\n',b'')+b'\n');stream.flush();os.fsync(stream.fileno())
            self.review_count+=1;self.resume_review=False;self.next_review=self.clock()+1800
        persist(self.root/'progress.json',dict(utc=stamp(),activity=activity,committed=self.last_snapshot,
                                             unchanged_archive_count=self.identical,stall_clock='awake_seconds',
                                             unchanged_awake_seconds=round(self.clock()-self.last_progress,3),
                                             stall_limit_seconds=self.manifest['stall_seconds'],
                                             training_paused=self.training_pause_mark is not None,
                                             explicit_paused_seconds=round(self.explicit_paused_seconds,3),
                                             paused_seconds=round(self.paused_seconds,3),pauses=self.pauses[-10:]))
        if tree_bytes(self.root)>self.manifest['cap_bytes']: return 'output_cap'
        if shutil.disk_usage(self.root).free<self.manifest['min_free_bytes']: return 'disk_floor'
        # The stall age is AWAKE time, so a suspension inside this poll (after the persist above) cannot inflate it;
        # the re-sample only records such a mid-poll pause for audit.
        self.account_training_pause();self.note_pause(); unchanged=self.clock()-self.last_progress
        self.detail=dict(unchanged_awake_seconds=round(unchanged,3),stall_limit_seconds=self.manifest['stall_seconds'],
                         paused_seconds=round(self.paused_seconds,3),progress=list(self.progress))
        if unchanged>self.manifest['stall_seconds']: return 'no_native_or_commit_progress'
        if self.identical>=3: return 'three_identical_archived_actors'
        return None


class ResourceWatch:
    """Shared read-only limits for parallel final jobs; no shared publication tempfile."""
    def __init__(self,root,manifest):self.root=root;self.manifest=manifest
    def poll(self):
        if tree_bytes(self.root)>self.manifest['cap_bytes']:return 'output_cap'
        if shutil.disk_usage(self.root).free<self.manifest['min_free_bytes']:return 'disk_floor'
        return None


def owned_attempt(argv, key, episodes, deadline, root, ledger, owned, watch=None, env=None, allowance=None, clock=None, control=None):
    """Charge before Popen; only this freshly created Popen handle is terminated.

    `deadline` is an ABSOLUTE wall-clock epoch (suspension correctly counts toward it). `allowance` is an optional
    per-attempt budget in AWAKE seconds, so a system sleep cannot spend it; it never extends `deadline`.
    """
    clock = clock or (make_awake_clock() if allowance is not None else None)
    folder=root/'attempts'/key; folder.mkdir(parents=True,exist_ok=False)
    if time.time()>=deadline: return dict(status='not_started_deadline',key=key)
    reason=watch.poll() if watch else None
    if reason: return dict(status=reason,key=key)
    # Resource polling can block or span an explicit system suspension.
    if time.time()>=deadline: return dict(status='not_started_deadline',key=key)
    ledger.charge(key,episodes);ledger.append('launch_intent',key=key,argv=argv,deadline_epoch=deadline)
    process=None;job=None;reason=None
    try:
        with (folder/'stdout.log').open('xb') as stdout,(folder/'stderr.log').open('xb') as stderr:
            # Durable charging/publication can also span the cutoff. The
            # charge stays spent, but no process may launch after that wait.
            if time.time()>=deadline:
                result=dict(key=key,status='not_started_deadline',charged=True,started=False,finished_utc=stamp())
                persist(folder/'result.json',result);ledger.append('result',**result)
                return result
            def create():
                if time.time()>=deadline:return None
                return subprocess.Popen(argv,cwd=root,stdin=subprocess.DEVNULL,stdout=stdout,stderr=stderr,
                                        env=env,creationflags=getattr(subprocess,'CREATE_NO_WINDOW',0))
            while process is None:
                process=control.start_process(create) if control is not None else create()
                if process is not None:break
                reason=watch.poll() if watch else None
                if reason or time.time()>=deadline:
                    result=dict(key=key,status=reason or 'not_started_deadline',charged=True,started=False,finished_utc=stamp())
                    persist(folder/'result.json',result);ledger.append('result',**result)
                    return result
                time.sleep(min(.2,max(0,deadline-time.time())))
            if process.poll() is None: job=owned.attach_owned_job(process)
            identity=dict(key=key,pid=process.pid,owned_job=job is not None)
            if sys.platform=='win32' and hasattr(process,'_handle'):
                identity['creation_filetime']=owned.creation_identity(int(process._handle))
            ledger.append('launched',**identity)
            suspension=control.suspension(process) if control is not None else None
            started=clock() if allowance is not None else None
            initially_paused=suspension.paused_seconds() if suspension is not None else 0.
            while process.poll() is None:
                if time.time()>=deadline: reason='deadline';break
                if control is not None: control.poll()
                paused=suspension.paused_seconds()-initially_paused if suspension is not None else 0.
                if allowance is not None and clock()-started-paused>=allowance: reason='awake_allowance';break
                if watch:
                    reason=watch.poll()
                    if reason:break
                time.sleep(min(.5 if control is not None else 2,max(0,deadline-time.time())))
            if reason and process.poll() is None: process.terminate()
            try:code=process.wait(timeout=5)
            except subprocess.TimeoutExpired:process.kill();code=process.wait(timeout=5)
            result=dict(key=key,status=reason or ('exited' if code==0 else 'failed'),returncode=code,finished_utc=stamp())
            if suspension is not None:result['training_paused']=suspension.paused
            if reason and getattr(watch,'detail',None): result['detail']=watch.detail  # limit/age/phase that fired, durable in the ledger
            persist(folder/'result.json',result);ledger.append('result',**result)
            return result
    except BaseException as error:
        ledger.append('controller_error',key=key,error=repr(error));raise
    finally:
        if job is not None:job.close()
        if process is not None and process.poll() is None:
            process.kill();process.wait(timeout=5)
        if control is not None: control.unregister(process)


def collect_final_results(jobs, evaluate, workers, control):
    """Cancel children before executor shutdown waits on paused final work."""
    pool=concurrent.futures.ThreadPoolExecutor(max_workers=workers)
    futures=[]
    try:
        for item in jobs:futures.append(pool.submit(evaluate,item))
        return [future.result() for future in concurrent.futures.as_completed(futures)]
    except BaseException:
        # ThreadPoolExecutor.__exit__ waits before the enclosing run's finally
        # can execute. Stop registered processes first, including suspended
        # ones, and block launches from workers already leaving the queue.
        control.cancel()
        for future in futures:future.cancel()
        raise
    finally:
        pool.shutdown(wait=True,cancel_futures=True)


def _run_with_power(root,contract,digest):
    root=root.resolve();manifest=check(root,contract,digest)
    if (root/'ledger.jsonl').exists():raise ValueError('run already attempted; no automatic retry')
    owned=load('overnight_owned',root/'frozen/scripts/run-procedural-training.py')
    lock=owned.OutputLock(root);ledger=Ledger(root/'ledger.jsonl',manifest['accounting']['attempts'],manifest['accounting']['total']);watch=Watch(root,manifest)
    control=TrainingControl(root,ledger,watch)
    status='controller_error'
    try:
        env=dict(os.environ,ACH_TRAIN_ACTIVITY_FILE=str(root/'activity.json'))
        if 'continuation' in manifest:
            shutil.copytree(root/'frozen/resume',root/'learning')
            if sha(root/'learning/checkpoint.json')!=manifest['continuation']['source_checkpoint_sha256']:
                raise ValueError('continuation checkpoint changed during restore')
            additional=manifest['continuation']['additional_iterations']
            ledger.append('checkpoint_restored',**manifest['continuation'])
        else:
            command=[manifest['trainer'],'--gradient-config',manifest['config'],'--out',str(root/'learning'),'--iterations','1']
            result=owned_attempt(command,'gate',manifest['accounting']['gate'],epoch(manifest['train_cutoff']),root,ledger,owned,watch,env,control=control)
            if result['status']!='exited':status='gate_'+result['status'];return
            checkpoint=read(root/'learning/checkpoint.json')
            initial_record=read(root/'learning/initial-state.json');initial=initial_record['checkpoint']
            if not (initial_record.get('executable_sha256')==sha(manifest['trainer'])
                    and initial_record.get('config_source_sha256')==sha(manifest['config'])
                    and parameter_bytes(initial['actor'])==parameter_bytes(read(manifest['initial_policy']))
                    and initial['completed_iterations']==0 and initial['completed_episodes']==manifest['accounting']['startup']
                    and initial['actor_optimizer']['step']==0 and initial['critic_optimizer']['step']==0):
                raise ValueError('initial state lineage, fresh counters or executable/config pin mismatch')
            for name in ('actor_optimizer','critic_optimizer'):
                for key in ('first_moment','second_moment'):
                    if not all(value==0 for value in initial[name][key]):raise ValueError('nonzero fresh Adam moments')
            rows=[json.loads(line) for line in (root/'learning/training.jsonl').read_text().splitlines() if line.strip()]
            proof=headroom(initial,checkpoint,rows[-1]);persist(root/'headroom-gate.json',proof)
            if checkpoint['completed_episodes']!=manifest['accounting']['gate']:raise ValueError('gate actual episode accounting mismatch')
            if not proof['passed']:status='headroom_gate_failed';return
            additional=read(manifest['config'])['iterations']-1
        verify(manifest['pins'])
        if additional > 0:
            command=[manifest['trainer'],'--gradient-resume',str(root/'learning'),'--iterations',str(additional)]
            result=owned_attempt(command,'continuation',manifest['accounting']['continuation'],epoch(manifest['train_cutoff']),root,ledger,owned,watch,env,control=control)
            if result.get('training_paused'):
                status='training_stopped_while_paused_'+result['status'];return
            if result['status'] not in ('exited','deadline','three_identical_archived_actors'):
                status='continuation_'+result['status'];return
        checkpoint=read(root/'learning/checkpoint.json')
        if checkpoint['completed_iterations']<1:raise ValueError('no committed update')
        final_profile=checkpoint['config'].get('reward_profile')
        if final_profile not in ('resource_value_v1','resource_value_v2','resource_value_v3'):
            raise ValueError('final evaluation requires an explicit resource reward profile in the checkpoint')
        final=root/'final';final.mkdir()
        # Freeze the checkpoint's own committed development-selected actor, avoiding a writer-interruption mismatch.
        winner_name='research-winner.json' if checkpoint['config'].get('research_only') is True else 'winner.json'
        persist(final/winner_name,checkpoint['best_actor'])
        winner_sha=sha(final/winner_name);ledger.append('winner_frozen',sha256=winner_sha,best_iteration=checkpoint['best_iteration'])
        jobs=[]
        for label,policy in [('initial',manifest['initial_policy']),('winner',str(final/winner_name))]:
            for index,row in enumerate(manifest['panels']['final']):
                key=f'final-{label}-{index:02d}';path=final/(key+'.json')
                job=dict(schema_version=1,operation='evaluate',policy=policy,scenario=row['path'],seed=row['seed'],side=0,reward_profile=final_profile)
                persist(path,job);jobs.append((key,path,job))
        final_watch=ResourceWatch(root,manifest)
        def evaluate(item):
            key,path,job=item
            verify(manifest['pins'])
            if sha(final/winner_name)!=winner_sha:raise ValueError('frozen winner changed')
            out=final/(key+'-result')
            result=owned_attempt([manifest['trainer'],'--pipeline-job',str(path),'--out',str(out)],key,1,
                                 epoch(manifest['final_cutoff']),root,ledger,owned,final_watch,allowance=manifest['stall_seconds'],control=control)
            if result['status']=='exited':
                outcome=read(out/'result.json')
                if not (outcome.get('outcome_valid') is True and outcome.get('resource_valid') is True
                        and outcome.get('policy_sha256')==sha(job['policy']) and outcome.get('seed')==job['seed']
                        and outcome.get('reward_profile')==final_profile):
                    raise ValueError('invalid final evaluation result '+key)
                return dict(key=key,score=outcome['score'],success=outcome['success'])
            return result
        # Each evaluation is already single-threaded; exact finite final cases, no replacement/retry.
        results=collect_final_results(jobs,evaluate,manifest['workers'],control)
        complete=all('score' in r for r in results)
        comparison=final_comparison(results,len(manifest['panels']['final'])) if complete else None
        persist(final/'summary.json',dict(results=results,comparison=comparison,selection='development only',promotion=False))
        status='completed' if complete else 'final_incomplete'
    finally:
        control.close()
        # Only orphan publication temporaries in the NEW mutable output; frozen inputs are always kept.
        compacted=[]
        for folder in (root/'learning',root/'final',root/'attempts'):
            if folder.exists():
                for path in folder.rglob('*.tmp'):
                    if path.is_file():compacted.append(str(path.relative_to(root)));path.unlink()
        persist(root/'status.json',dict(status=status,utc=stamp(),charged_attempts=ledger.attempts,
                                       charged_episodes=ledger.episodes,compacted_orphan_temporaries=compacted,promotion=False,
                                       paused_seconds=round(watch.paused_seconds,3),pauses=watch.pauses))
        lock.close()


def run(root,contract,digest):
    # Validate before a power request or output write. The actual run rechecks pins.
    check(root,contract,digest)
    guard = KeepAwake()
    try:
        with guard:
            _run_with_power(root,contract,digest)
    finally:
        persist(root/'power-state.json',dict(requested=guard.requested,released=guard.released,
                                           scope='calling thread only; system idle sleep, display unaffected'))


def main():
    parser=argparse.ArgumentParser(description=__doc__);sub=parser.add_subparsers(dest='mode',required=True)
    p=sub.add_parser('prepare')
    for name in ('out','trainer','catalog','pools','actor'):p.add_argument('--'+name,type=Path,required=True)
    p.add_argument('--train-cutoff',required=True);p.add_argument('--final-cutoff',required=True)
    p.add_argument('--workers',type=int,default=24);p.add_argument('--iterations',type=int,default=1000)
    p.add_argument('--seed',type=int,required=True);p.add_argument('--parallel-initial-reference',action='store_true')
    p.add_argument('--panel-recipe',choices=PANEL_RECIPES,default='procedural')
    for label,default in PANEL_DEFAULTS.items():p.add_argument('--'+label+'-cases',type=int,default=default)
    for name in ('check','run'):
        p=sub.add_parser(name);p.add_argument('--root',type=Path,required=True)
        p.add_argument('--contract',type=Path);p.add_argument('--contract-sha256')
    for name in ('pause','resume'):
        p=sub.add_parser(name);p.add_argument('--root',type=Path,required=True)
    p=sub.add_parser('prepare-continuation',help='Snapshot stopped checkpoint into a NEW bounded package; launches nothing')
    for name in ('source','out'):p.add_argument('--'+name,type=Path,required=True)
    p.add_argument('--iterations',type=int,required=True,help='New allowance in additional full iterations')
    p.add_argument('--train-cutoff');p.add_argument('--final-cutoff')
    args=parser.parse_args()
    if args.mode=='prepare':prepare(args)
    elif args.mode=='prepare-continuation':prepare_continuation(args)
    elif args.mode in ('pause','resume'):
        print(json.dumps(request_control(args.root,args.mode),indent=2))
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
