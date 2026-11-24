"""Prepare, check and run fresh crash-recovering fixed PPO campaigns."""
from __future__ import annotations

import argparse
import ast
import contextlib
import datetime as dt
import io
import math
import os
from pathlib import Path
import shutil
import sys
import time
import types

import overnight_fixed_training as fixed
import ach_data_paths as storage
import resilient_training_pause as pause_control

HERE = Path(__file__).resolve().parent
FORMAT = 'ach-resilient-fixed-ppo-v1'
SCRIPTS = ('resilient_training.py', 'resilient_training_state.py',
           'resilient_training_process.py', 'resilient_training_scheduler.py',
           'resilient_training_guardian.py', 'resilient_training_pause.py', 'overnight_fixed_training.py',
           'frozen_build_receipt.py', 'hybrid_registry.py',
           'run-procedural-training.py', 'procedural_telemetry.py', 'supervise-training.py',
           'prepare-procedural-battles.py', 'movement_terrain.py',
           'prepare_contested_defend_panels.py', 'platoon_panel_recipe.py')


def script_closure(names):
    """Freeze local Python imports too, including newly added shared helpers."""
    pending, found = list(names), set()
    while pending:
        name = pending.pop()
        if name in found:
            continue
        path = HERE/name
        path.resolve(strict=True)
        found.add(name)
        for node in ast.walk(ast.parse(path.read_text(encoding='utf-8-sig'))):
            modules = [part.name for part in node.names] if isinstance(node, ast.Import) else (
                [node.module] if isinstance(node, ast.ImportFrom) and node.module else [])
            for module in modules:
                dependency = module.split('.')[0]+'.py'
                if (HERE/dependency).is_file() and dependency not in found:
                    pending.append(dependency)
    return sorted(found)


def script_files():
    return script_closure(SCRIPTS)+['fixtures/bar-ground-movement-v1.json']


def budgets(*, train, development, final, iterations, chunk, lanes, recoveries, final_retries):
    startup = 2*train+development
    first = startup+train+development
    continuation = (iterations-1+chunk-1)//chunk
    training_attempts = lanes*(1+continuation+recoveries)
    training_episodes = lanes*(startup+iterations*(train+development)
                              +recoveries*max(first, chunk*(train+development)))
    final_attempts = lanes*2*final*(1+final_retries)
    return dict(training_attempts=training_attempts, training_episodes=training_episodes,
                attempts=training_attempts+final_attempts, episodes=training_episodes+final_attempts)


def settings(args, now=None):
    now = time.time() if now is None else now
    for name, low, high in (('slots', 1, 16), ('reserves', 0, 30), ('workers', 1, 256),
            ('iterations', 1, 10000), ('chunk', 1, 32), ('recoveries', 0, 100),
            ('scheduler_recoveries', 0, 32), ('final_retries', 0, 3),
            ('train_cases', 1, 2048), ('development_cases', 1, 2048), ('final_cases', 1, 2048),
            ('seed', 0, 2**64-1-32*8192)):
        value = getattr(args, name)
        if type(value) is not int or not low <= value <= high:
            raise ValueError('invalid '+name)
    for name, low, high in (('hours', 0, 168), ('final_minutes', 0, 1440),
            ('stall_seconds', 0, 3600), ('attempt_seconds', 0, 86400),
            ('lease_seconds', 15, 300)):
        value = getattr(args, name)
        if type(value) not in (int, float) or not math.isfinite(value) or not low < value <= high:
            raise ValueError('invalid '+name)
    if args.slots+args.reserves > 32 or args.workers < args.slots:
        raise ValueError('invalid lane/worker allocation')
    if args.final_minutes*60 >= args.hours*3600:
        raise ValueError('evaluation reserve must leave training time')
    if args.attempt_seconds < args.stall_seconds:
        raise ValueError('attempt bound must contain stall allowance')
    if args.output_gib is not None and (not math.isfinite(args.output_gib) or not 0 < args.output_gib <= 1024):
        raise ValueError('invalid output capacity')
    panel_recipe = getattr(args, 'panel_recipe', 'procedural')
    if panel_recipe not in fixed.PANEL_RECIPES:
        raise ValueError('invalid panel_recipe')
    values = {name: getattr(args, name) for name in (
        'slots', 'reserves', 'workers', 'iterations', 'chunk', 'recoveries',
        'scheduler_recoveries', 'final_retries', 'train_cases', 'development_cases',
        'final_cases', 'seed', 'hours', 'final_minutes', 'stall_seconds',
        'attempt_seconds', 'lease_seconds', 'verification', 'calibration_run')}
    values.update(final_deadline=now+args.hours*3600,
                  train_deadline=now+args.hours*3600-args.final_minutes*60,
                  consecutive_recoveries=2, workers_per_lane=args.workers//args.slots,
                  panel_recipe=panel_recipe)
    values.update({name+'_cutoff': dt.datetime.fromtimestamp(values[name+'_deadline'], dt.timezone.utc).isoformat()
                   for name in ('train', 'final')})
    if args.verification and args.calibration_run:
        raise ValueError('choose verification or calibration purpose')
    if args.calibration_run and not (args.hours <= 2 and args.iterations <= 3
            and args.slots == 1 and args.reserves == 0 and args.final_cases <= 8):
        raise ValueError('calibration requires one lane, <=3 updates and <=2 hours')
    if args.verification and not (args.hours <= .5 and args.iterations <= 8
            and args.slots+args.reserves <= 4 and args.train_cases <= 16
            and args.development_cases <= 8 and args.final_cases <= 8):
        raise ValueError('verification exemption requires a small, <=30-minute campaign')
    return values


def capacity_problems(recipe, measurement, *, iterations, lanes, slots, duration,
                      cap, final_cases, final_seconds, final_retries=1,
                      attempt_seconds=1800, stall_seconds=300, chunk=1):
    if not measurement or any(measurement.get(key) != value for key, value in recipe.items()):
        return ['matching measured calibration is required']
    if (measurement.get('panel_recipe') or 'procedural') != (recipe.get('panel_recipe') or 'procedural'):
        return ['matching measured calibration is required']
    names = ('seconds_per_update', 'bytes_per_update', 'startup_seconds', 'final_case_seconds',
             'max_no_progress_seconds')
    if any(type(measurement.get(k)) not in (int, float) or not math.isfinite(measurement[k])
           or measurement[k] <= 0 for k in names):
        return ['calibration has invalid measurements']
    if any(k in measurement and (type(measurement[k]) not in (int, float)
           or not math.isfinite(measurement[k]) or measurement[k] <= 0)
           for k in ('max_update_seconds', 'fixed_bytes_per_lane')):
        return ['calibration has invalid optional measurements']
    problems = []
    slow_update = measurement.get('max_update_seconds', measurement['seconds_per_update'])
    if max(measurement['startup_seconds']+slow_update,
           chunk*slow_update) > attempt_seconds*.8:
        problems.append('measured healthy startup/update chunk does not fit attempt allowance')
    if measurement['max_no_progress_seconds'] > stall_seconds*.8:
        problems.append('measured healthy no-progress gaps do not fit stall allowance')
    if measurement['final_case_seconds'] > min(stall_seconds, attempt_seconds)*.8:
        problems.append('measured final job does not fit its no-telemetry runtime allowance')
    work = lanes*(measurement['startup_seconds']+iterations*measurement['seconds_per_update'])/slots
    if work < duration*1.25:
        problems.append('finite work supply projects to finish before the training window; increase iterations/reserves')
    output = lanes*(measurement.get('fixed_bytes_per_lane', 0)
                    +iterations*max(128*1024, measurement['bytes_per_update']*2))
    if output > cap*.8:
        problems.append('projected artifacts exceed reserved output capacity; reduce diagnostics/work or reserve more storage')
    # Conservatively reserve serialized final jobs, including one failed attempt per job.
    final_needed = lanes*2*final_cases*measurement['final_case_seconds']*(1+final_retries)/recipe['workers']
    if final_needed > final_seconds*.8:
        problems.append('final-evaluation window is too short for measured cases and retry reserve')
    return problems


def recipe_for(lane):
    dimensions = lane['panel_dimensions']
    recipe = dict(trainer_sha256=fixed.sha(lane['trainer']), train=dimensions['train'],
                  development=dimensions['development'], workers=lane['workers'])
    panel_recipe = lane.get('panel_recipe', 'procedural')
    if panel_recipe != 'procedural':
        recipe['panel_recipe'] = panel_recipe
    return recipe


def prepare(args):
    controls = settings(args)
    root = args.out.resolve()
    if root.exists():
        raise ValueError('prepare requires a NEW output directory')
    for name in ('trainer', 'catalog', 'pools', 'actor'):
        getattr(args, name).resolve(strict=True)
    # Fail before creating output if build/input identities cannot be frozen.
    scripts_to_freeze = script_files()
    source_pins = {str(HERE/name): fixed.sha(HERE/name) for name in scripts_to_freeze}
    for name in scripts_to_freeze:
        (HERE/name).resolve(strict=True)
    root.mkdir(parents=True)
    lanes = []
    iso = lambda epoch: dt.datetime.fromtimestamp(epoch, dt.timezone.utc).isoformat()
    for index in range(controls['slots']+controls['reserves']):
        folder = root/'lanes'/f'lane-{index:02d}'
        values = dict(out=folder, trainer=args.trainer, catalog=args.catalog, pools=args.pools,
            actor=args.actor, workers=controls['workers_per_lane'], iterations=args.iterations,
            seed=args.seed+index*8192, train_cutoff=iso(controls['train_deadline']),
            final_cutoff=iso(controls['final_deadline']), parallel_initial_reference=True,
            train_cases=args.train_cases, development_cases=args.development_cases,
            final_cases=args.final_cases, panel_recipe=controls['panel_recipe'])
        with contextlib.redirect_stdout(io.StringIO()):
            fixed.prepare(types.SimpleNamespace(**values))
        lane = fixed.read(folder/'manifest.json')
        # Per-episode diagnostic arrays grow without bound in multi-day histories.
        # Keep the always-published advantage counts and update summaries instead.
        config = fixed.read(lane['config'])
        config['diagnostics'] = False
        fixed.persist(lane['config'], config)
        lane['pins'][str(Path(lane['config']).resolve())] = fixed.sha(lane['config'])
        fixed.persist(folder/'manifest.json', lane)
        lanes.append(dict(root=str(folder), manifest_sha256=fixed.sha(folder/'manifest.json')))
    scripts = root/'frozen/scripts'
    scripts.mkdir(parents=True)
    for name in scripts_to_freeze:
        (scripts/name).parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(HERE/name, scripts/name)
    fixed.verify(source_pins)
    limits = budgets(train=args.train_cases, development=args.development_cases, final=args.final_cases,
        iterations=args.iterations, chunk=args.chunk, lanes=len(lanes), recoveries=args.recoveries,
        final_retries=args.final_retries)
    if (args.verification or args.calibration_run) and limits['episodes'] > 16384:
        raise ValueError('verification budget exceeds 16384 episodes')
    measurement = fixed.read(args.calibration) if args.calibration else None
    cap = int(args.output_gib*2**30) if args.output_gib is not None else (
        (len(lanes)*128+32)*2**20 if args.verification else
        2**30 if args.calibration_run else len(lanes)*4*2**30+2*2**30)
    manifest = dict(format=FORMAT, created_utc=fixed.stamp(), controls=controls, lanes=lanes,
        limits=limits, cap_bytes=cap, min_free_bytes=10*2**30,
        measurement=measurement, pins={str(p.resolve()):fixed.sha(p) for p in scripts.rglob('*') if p.is_file()},
        selection='development only; reserves never selected by final outcomes', promotion=False)
    fixed.persist(root/'resilient-manifest.json', manifest)
    contract = dict(format=FORMAT+'-contract', manifest_sha256=fixed.sha(root/'resilient-manifest.json'),
                    limits=limits, final_deadline=controls['final_deadline'])
    fixed.persist(root/'contract.json', contract)
    print_report(root, check(root))


def check(root, digest=None):
    root = Path(root).resolve()
    manifest = fixed.read(root/'resilient-manifest.json')
    if manifest['format'] != FORMAT:
        raise ValueError('unsupported resilient campaign')
    contract = fixed.read(root/'contract.json')
    if digest is not None and fixed.sha(root/'contract.json') != digest:
        raise ValueError('contract digest changed')
    if contract != dict(format=FORMAT+'-contract', manifest_sha256=fixed.sha(root/'resilient-manifest.json'),
                        limits=manifest['limits'], final_deadline=manifest['controls']['final_deadline']):
        raise ValueError('contract or manifest changed')
    if manifest['controls']['final_deadline'] <= time.time():
        raise ValueError('absolute deadline expired')
    fixed.verify(manifest['pins'])
    lane_manifest = None
    for lane in manifest['lanes']:
        path = Path(lane['root'])/'manifest.json'
        if fixed.sha(path) != lane['manifest_sha256']:
            raise ValueError('lane manifest changed')
        lane_manifest = fixed.check(lane['root'])
    controls = manifest['controls']
    problems = [] if (controls['verification'] or controls.get('calibration_run')) else capacity_problems(
        recipe_for(lane_manifest), manifest['measurement'], iterations=controls['iterations'],
        lanes=len(manifest['lanes']), slots=controls['slots'],
        duration=(controls['hours']*3600-controls['final_minutes']*60), cap=manifest['cap_bytes'],
        final_cases=controls['final_cases'], final_seconds=controls['final_minutes']*60,
        final_retries=controls['final_retries'], attempt_seconds=controls['attempt_seconds'],
        stall_seconds=controls['stall_seconds'], chunk=controls['chunk'])
    used = fixed.tree_bytes(root)
    if used > manifest['cap_bytes']:
        problems.append('campaign exceeds its output cap')
    if shutil.disk_usage(root).free < manifest['min_free_bytes']+max(0, manifest['cap_bytes']-used):
        problems.append('insufficient free disk for campaign cap plus floor')
    status = fixed.read(root/'status.json') if (root/'status.json').is_file() else {}
    if status.get('terminal'):
        problems.append('campaign is terminal; preserve it and prepare a NEW package')
    manifest['readiness_problems'] = problems
    return manifest


def print_report(root, manifest):
    import json
    print(json.dumps(dict(root=str(root), ready=not manifest['readiness_problems'],
        problems=manifest['readiness_problems'], limits=manifest['limits'],
        controls=manifest['controls'], cap_bytes=manifest['cap_bytes'],
        contract_sha256=fixed.sha(Path(root)/'contract.json')), indent=2))


def profile_arguments(profile, hours, output):
    values = ['prepare', '--out', str(output), '--hours', str(hours), '--seed', str(time.time_ns())]
    for key, value in profile['inputs'].items():
        values += ['--'+key.replace('_', '-'), str(value)]
    for key, value in profile['options'].items():
        values += ['--'+key.replace('_', '-'), str(value)]
    return values


def profile_report(path, hours, now=None):
    profile = fixed.read(path)
    if 'entry' in profile:
        entry = Path(profile['entry'])
        expected = Path(path).resolve().parent/'frozen/scripts/resilient_training.py'
        if entry != entry.resolve() or entry.resolve() != expected or not entry.is_file():
            raise ValueError('relocated profile has a stale launcher identity; prepare a fresh '
                'profile in '+str(storage.profiles_root())+'; frozen metadata must remain unchanged')
    fixed.verify(profile['pins'])
    arguments = parser().parse_args(profile_arguments(profile, hours, 'unused-read-only-output'))
    controls = settings(arguments, now=now)
    count = controls['slots']+controls['reserves']
    cap = int(arguments.output_gib*2**30)
    recipe = dict(trainer_sha256=fixed.sha(profile['inputs']['trainer']),
        train=controls['train_cases'], development=controls['development_cases'],
        workers=controls['workers_per_lane'])
    if controls['panel_recipe'] != 'procedural':
        recipe['panel_recipe'] = controls['panel_recipe']
    problems = capacity_problems(recipe, profile['calibration'],
        iterations=controls['iterations'], lanes=count, slots=controls['slots'],
        duration=hours*3600-controls['final_minutes']*60, cap=cap,
        final_cases=controls['final_cases'], final_seconds=controls['final_minutes']*60,
        final_retries=controls['final_retries'], attempt_seconds=controls['attempt_seconds'],
        stall_seconds=controls['stall_seconds'], chunk=controls['chunk'])
    output_volume = Path(profile.get('output_parent', Path(path).parent)).resolve()
    while not output_volume.exists() and output_volume != output_volume.parent:
        output_volume = output_volume.parent
    if shutil.disk_usage(output_volume).free < cap+10*2**30:
        problems.append('insufficient free disk for campaign cap plus floor')
    return dict(ready=not problems, problems=problems, controls=controls, cap_bytes=cap,
        limits=budgets(train=controls['train_cases'], development=controls['development_cases'],
            final=controls['final_cases'], iterations=controls['iterations'], chunk=controls['chunk'],
            lanes=count, recoveries=controls['recoveries'], final_retries=controls['final_retries']))


def resource_claim(path, root, report, cleanup):
    """Reserve declared capacity until owned process cleanup is confirmed."""
    if storage.configured_data_root() is None and not os.environ.get('ACH_CODE_ROOT'):
        raise ValueError('shared capacity registry needs a storage configuration or '
            'ACH_CODE_ROOT; launch the profile through the source checkout launcher')
    import training_resource_claims as claims
    workers = report['controls']['workers']
    policy = claims.Policy(max(os.cpu_count() or 1, workers))
    return claims.ClaimService(claims.default_registry_root(), policy).hold(claims.ClaimRequest(
        profile=str(path), campaign=root.name, workers=workers,
        outputs=(claims.OutputReservation(root, report['cap_bytes']),)),
        release_when=lambda: cleanup['confirmed'])


def launch_profile(args):
    import json
    from resilient_training_process import OwnedProcess
    from resilient_training_state import OutputLock
    path = args.profile.resolve()
    profile = fixed.read(path)
    report = profile_report(path, args.hours)
    print(json.dumps(report, indent=2), flush=True)
    if args.check_only:
        return int(not report['ready'])
    if not report['ready']:
        raise ValueError('; '.join(report['problems']))
    entry = Path(profile['entry'])
    stamp = dt.datetime.now(dt.timezone.utc).strftime('%Y%m%dT%H%M%S%fZ')
    if Path(__file__).resolve() != entry:
        # Frozen helpers must resolve the same host registry as their caller,
        # including checkouts without an external-storage configuration.
        env = dict(os.environ)
        env.setdefault('ACH_CODE_ROOT', str(storage.code_root()))
        owned = OwnedProcess([sys.executable, '-B', str(entry), 'launch', '--profile', str(path),
            '--hours', str(args.hours)], path.parent, path.parent/'launchers'/stamp,
            env=env, wrapper=entry.with_name('resilient_training_process.py'))
        try:
            while owned.poll() is None:
                time.sleep(.5)
            return owned.poll()
        finally:
            owned.stop()
    root = Path(profile['output_parent'])/('resilient-'+stamp)
    cleanup = {'confirmed': True}  # no worker has been created yet
    with OutputLock(path.parent/'launch.lock'), resource_claim(path, root, report, cleanup):
        prepare(parser().parse_args(profile_arguments(profile, args.hours, root)))
        manifest = check(root)
        if manifest['readiness_problems']:
            raise ValueError('; '.join(manifest['readiness_problems']))
        fixed.persist(path.parent/'latest-launch.json', dict(root=str(root), utc=fixed.stamp(),
            contract_sha256=fixed.sha(root/'contract.json'), hours=args.hours))
        cleanup['confirmed'] = False  # constructor failure may leave cleanup uncertain
        owned = OwnedProcess([sys.executable, '-B', str(root/'frozen/scripts/resilient_training.py'),
            'run', '--root', str(root), '--contract-sha256', fixed.sha(root/'contract.json')],
            root, root/'launcher-attempt', deadline=manifest['controls']['final_deadline'],
            wrapper=root/'frozen/scripts/resilient_training_process.py')
        try:
            while owned.poll() is None:
                time.sleep(.5)
            return owned.poll()
        finally:
            owned.stop()
            cleanup['confirmed'] = owned.cleaned is True
            if not cleanup['confirmed']:
                raise RuntimeError('owned cleanup unknown; capacity claim retained')
            status = fixed.read(root/'status.json') if (root/'status.json').exists() else {}
            if not status.get('terminal'):
                status.update(terminal=True, blocked='launcher_interrupted', active_workers=0,
                              ownership='owned tree confirmed empty', utc=fixed.stamp(), promotion=False)
                fixed.persist(root/'status.json', status)


def parser():
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest='mode', required=True)
    launch = sub.add_parser('launch', help='check or launch a pinned recipe with fresh deadlines')
    launch.add_argument('--profile', type=Path, required=True)
    launch.add_argument('--hours', type=float, default=10)
    launch.add_argument('--check-only', action='store_true')
    prep = sub.add_parser('prepare')
    configured = storage.configured_data_root(HERE.parent)
    output = storage.runs_root(HERE.parent)/('resilient-'+dt.datetime.now(dt.timezone.utc).strftime('%Y%m%dT%H%M%S%fZ')) if configured else None
    prep.add_argument('--out', type=Path, required=output is None, default=output)
    for name in ('trainer', 'catalog', 'pools', 'actor'):
        prep.add_argument('--'+name, type=Path, required=True)
    prep.add_argument('--seed', type=int, required=True)
    prep.add_argument('--calibration', type=Path)
    prep.add_argument('--output-gib', type=float, help='new campaign output cap; measured storage checks still apply')
    prep.add_argument('--verification', action='store_true')
    prep.add_argument('--calibration-run', action='store_true')
    prep.add_argument('--panel-recipe', choices=fixed.PANEL_RECIPES, default='procedural')
    for name, default in (('slots', 2), ('reserves', 4), ('workers', min(os.cpu_count() or 2, 32)),
            ('iterations', 10000), ('chunk', 1), ('recoveries', 16), ('scheduler-recoveries', 8),
            ('final-retries', 1), ('train-cases', 128), ('development-cases', 32), ('final-cases', 32)):
        prep.add_argument('--'+name, type=int, default=default)
    for name, default in (('hours', 10), ('final-minutes', 60), ('stall-seconds', 300),
                          ('attempt-seconds', 1800), ('lease-seconds', 60)):
        prep.add_argument('--'+name, type=float, default=default)
    for name in ('check', 'run', '_scheduler'):
        command = sub.add_parser(name)
        command.add_argument('--root', type=Path, required=True)
        command.add_argument('--contract-sha256', required=name != 'check')
    pause_control.add_parsers(sub)
    return parser


def main():
    args = parser().parse_args()
    if args.mode == 'launch':
        return launch_profile(args)
    if args.mode == 'prepare':
        prepare(args)
        return 0
    if args.mode in pause_control.CLI_MODES:
        return pause_control.command(args)
    root = args.root.resolve()
    manifest = check(root, args.contract_sha256)
    if args.mode == 'check':
        print_report(root, manifest)
        return int(bool(manifest['readiness_problems']))
    if manifest['readiness_problems']:
        raise ValueError('; '.join(manifest['readiness_problems']))
    if args.mode == 'run':
        frozen = root/'frozen/scripts/resilient_training.py'
        if Path(__file__).resolve() != frozen:
            from resilient_training_process import OwnedProcess
            from resilient_training_state import OutputLock
            with OutputLock(root/'launcher.lock'):
                owned = OwnedProcess([sys.executable, '-B', str(frozen), 'run', '--root', str(root),
                    '--contract-sha256', args.contract_sha256], root, root/'launcher-attempt',
                    deadline=manifest['controls']['final_deadline'],
                    wrapper=root/'frozen/scripts/resilient_training_process.py')
                try:
                    while owned.poll() is None:
                        time.sleep(.5)
                    return owned.poll()
                finally:
                    owned.stop()
                    status_path = root/'status.json'
                    status = fixed.read(status_path) if status_path.exists() else {}
                    if not status.get('terminal'):
                        status.update(terminal=True, blocked='launcher_interrupted', active_workers=0,
                                      ownership='owned tree confirmed empty', utc=fixed.stamp(), promotion=False)
                        fixed.persist(status_path, status)
        from resilient_training_guardian import guard
        return guard(root, manifest, args.contract_sha256)
    from resilient_training_scheduler import Scheduler
    return Scheduler(root, manifest).run()


if __name__ == '__main__':
    try:
        raise SystemExit(main())
    except (ValueError, OSError, KeyError, RuntimeError) as error:
        print('resilient training refused: '+str(error), file=sys.stderr)
        raise SystemExit(1)
