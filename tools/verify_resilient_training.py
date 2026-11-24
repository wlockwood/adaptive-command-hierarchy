"""Fresh bounded verification artifacts; never operates on a historical campaign."""
from __future__ import annotations

import argparse
import copy
import json
import math
from pathlib import Path
import shutil
import subprocess
import sys
import time
import contextlib
import io
import datetime as dt

import overnight_fixed_training as fixed
import ach_data_paths as storage
import frozen_build_receipt

REPO = storage.code_root()


def output_path(operation, output=None):
    """Configured defaults create fresh packages; explicit outputs stay supported."""
    if output is not None:
        return Path(output)
    if storage.configured_data_root(REPO) is None:
        raise ValueError('--out is required when ACH external storage is not configured')
    parent = (storage.builds_root(REPO) if operation == 'build' else
              storage.profiles_root(REPO) if operation == 'profile' else storage.runs_root(REPO))
    stamp = dt.datetime.now(dt.timezone.utc).strftime('%Y%m%dT%H%M%S%fZ')
    return parent/(operation+'-'+stamp)


def freeze_build(root):
    root = Path(root).resolve()
    root.mkdir(parents=True, exist_ok=False)
    source_root = root/'frozen-source'
    for source, label in ((REPO, 'ach'), (REPO.parent/'minibar', 'minibar')):
        target = source_root/label
        target.mkdir(parents=True)
        for name in ('src', 'crates', 'tests', 'viewer', 'Cargo.toml', 'Cargo.lock', 'build.rs', '.cargo'):
            item = source/name
            if item.is_dir():
                shutil.copytree(item, target/name, ignore=shutil.ignore_patterns('target', '.git', 'node_modules', '__pycache__'))
            elif item.is_file():
                shutil.copyfile(item, target/name)
    sources = [dict(path=str(path), sha256=fixed.sha(path))
               for path in source_root.rglob('*') if path.is_file()]
    fixed.persist(root/'source-inventory.json', sources)
    command = ['cargo', 'build', '--offline', '--release', '-j2', '-p', 'ach-train', '--bin', 'ach-train',
               '--manifest-path', str(source_root/'ach/Cargo.toml'), '--target-dir', str(root/'target')]
    with (root/'build.log').open('wb') as log:
        result = subprocess.run(command, cwd=source_root/'ach', stdout=log, stderr=subprocess.STDOUT)
    if result.returncode:
        raise ValueError('frozen build failed; inspect '+str(root/'build.log'))
    if any(fixed.sha(row['path']) != row['sha256'] for row in sources):
        raise ValueError('frozen source changed during build')
    binary = root/'bin/ach-train.exe'
    binary.parent.mkdir()
    shutil.copyfile(root/'target/release/ach-train.exe', binary)
    capabilities = subprocess.run([str(binary), '--training-capabilities'], capture_output=True, text=True, timeout=30)
    if capabilities.returncode:
        raise ValueError('frozen trainer capabilities failed')
    fixed.persist(root/'capabilities.json', json.loads(capabilities.stdout))
    identity = json.loads(capabilities.stdout).get('build_identity')
    if identity is None:
        # The native receipt declares the captured compile-time source fingerprints.
        identity = source_identity(source_root)
    fixed.persist(root/'build-receipt.json', dict(build_identity=identity, sources=sources,
        artifacts={'ach-train.exe': dict(path=str(binary), sha256=fixed.sha(binary))},
        scope='immutable source snapshot compiled offline; no long-run qualification implied'))
    print(binary, flush=True)


def source_identity(root):
    return frozen_build_receipt.source_identity(root)


def native_study(args):
    from resilient_training import parser, prepare
    from resilient_training_guardian import optional
    from resilient_training_process import OwnedProcess
    from resilient_training_state import Journal
    from resilient_training_faults import terminate_verified, suspend_verified
    root = args.out.resolve()
    root.mkdir(parents=True, exist_ok=False)
    studies = (('control', 0, False),) if args.operation == 'cli-smoke' else (
        ('control', 0, False), ('recovery', 0, True), ('reserve', 1, True))
    for name, reserves, fault in studies:
        campaign = root/name
        values = ['prepare', '--out', str(campaign), '--trainer', str(args.trainer),
            '--catalog', str(args.catalog), '--pools', str(args.pools), '--actor', str(args.actor),
            '--seed', str(args.seed), '--verification', '--hours', '.5', '--final-minutes', '5',
            '--slots', '1', '--reserves', str(reserves), '--workers', '2', '--iterations', '3',
            '--train-cases', '4', '--development-cases', '2', '--final-cases', '2',
            '--recoveries', '6', '--lease-seconds', '16']
        with contextlib.redirect_stdout(io.StringIO()):
            prepare(parser().parse_args(values))
        digest = fixed.sha(campaign/'contract.json')
        entry = REPO/'tools/resilient_training.py' if args.operation == 'cli-smoke' else campaign/'frozen/scripts/resilient_training.py'
        owned = OwnedProcess([sys.executable, '-B', str(entry),
            'run', '--root', str(campaign), '--contract-sha256', digest], root, root/(name+'-owner'))
        deadline = time.time()+30*60
        killed, suspended = set(), False
        target_kills = 1 if name == 'recovery' else 3
        try:
            while owned.poll() is None:
                if time.time() >= deadline:
                    raise TimeoutError('finite verification deadline')
                authority = Journal(campaign).state if (campaign/'journal.jsonl').exists() else None
                if fault and authority:
                    pending = list(authority['pending'].values())
                    for job in pending:
                        if job['kind'] != 'train' or job['lane'] != 0 or job['from_commit'] < 1:
                            continue
                        record = optional(Path(job['folder'])/'native.json')
                        if not record:
                            continue
                        if name == 'recovery' and not suspended:
                            schedules = sorted((campaign/'scheduler-attempts').glob('*/native.json'))
                            current = fixed.read(schedules[-1])
                            try:
                                threads = suspend_verified(current)
                            except ProcessLookupError:
                                continue
                            suspended = True
                            event = dict(action='suspend_scheduler', pid=current['pid'], threads=threads,
                                         job=job['id'], utc=fixed.stamp())
                        elif len(killed) < target_kills and job['id'] not in killed:
                            try:
                                terminate_verified(record)
                            except ProcessLookupError:
                                continue
                            killed.add(job['id'])
                            event = dict(action='kill_owned_trainer', pid=record['pid'], job=job['id'], utc=fixed.stamp())
                        else:
                            continue
                        with (root/'fault-events.jsonl').open('a') as stream:
                            stream.write(json.dumps(event)+'\n')
                        print(name+': '+event['action']+' '+job['id'], flush=True)
                time.sleep(.1)
            code = owned.poll()
        finally:
            owned.stop()
        state = Journal(campaign).state
        fixed.persist(root/(name+'-receipt.json'), dict(exitcode=code, state=state,
            injected_trainer_kills=len(killed), injected_scheduler_suspend=suspended))
        if state is None:
            raise ValueError(name+' failed before initializing its journal; inspect '+str(root/(name+'-owner/stderr.log')))
        if not state['terminal']:
            raise ValueError(name+' did not reach terminal authority')
        if name == 'control' and (code != 0 or state['lanes'][0]['last_commit'] != 3):
            raise ValueError('native control failed')
        if name == 'recovery' and (code != 0 or not suspended or len(killed) != 1
                or state['lanes'][0]['last_commit'] != 3 or state['lanes'][0]['stage'] != 'completed'):
            raise ValueError('native crash/hang recovery did not establish required evidence')
        if name == 'reserve' and (len(killed) != 3 or state['lanes'][1]['last_commit'] != 3
                or state['lanes'][1]['stage'] != 'completed' or code != 2):
            raise ValueError('native reserve did not commit useful work')
        print(name+': terminal, '+str(state['attempts'])+' charged attempts', flush=True)
    if args.operation == 'cli-smoke':
        fixed.persist(root/'verification.json', dict(passed=True, canonical_cli_completed=True,
            native_episodes=state['episodes'], charged_attempts=state['attempts']))
        return
    before = fixed.read(root/'control/lanes/lane-00/learning-000/checkpoint.json')
    after = fixed.read(root/'recovery/lanes/lane-00/learning-000/checkpoint.json')
    parity = {key: before[key] == after[key] for key in ('actor', 'critic', 'actor_optimizer', 'critic_optimizer', 'rng')}
    fixed.persist(root/'verification.json', dict(passed=all(parity.values()), parity=parity,
        native_calls='fresh campaign ledgers; all failed and interrupted charges retained',
        three_day_soak_completed=False))
    if not all(parity.values()):
        raise ValueError('recovered native state diverged from uninterrupted control')


def measure(campaign, output):
    """Read completed finite calibration; report conservative work/storage/timing."""
    from resilient_training import recipe_for
    from resilient_training_state import Journal
    campaign = Path(campaign).resolve()
    if Path(output).exists():
        raise ValueError('measurement output must be NEW')
    state = Journal(campaign).state
    if not state or not state['terminal'] or state['blocked']:
        raise ValueError('calibration must have terminal validated state')
    lane = state['lanes'][0]
    if lane['stage'] != 'completed' or lane['last_commit'] < 3:
        raise ValueError('calibration requires three committed updates and complete final pairs')
    manifest = fixed.read(campaign/'lanes/lane-00/manifest.json')
    rows = [json.loads(row) for row in (Path(lane['run'])/'training.jsonl').read_text().splitlines()]
    receipts = [fixed.read(path) for path in (campaign/'attempts').glob('*/receipt.json')]
    times = [row['observations']['awake_seconds'] for row in receipts
             if row['kind'] == 'train' and row.get('action') == 'committed'
             and row.get('committed_updates', 0) > 1 and row.get('observations')]
    observations = [row['observations'] for row in receipts if row.get('observations')]
    train = [row['observations']['awake_seconds'] for row in receipts if row['kind'] == 'train' and row.get('observations')]
    final = [row['observations']['awake_seconds'] for row in receipts if row['kind'] == 'final' and row.get('observations')]
    learning = Path(lane['run'])
    growing = (learning/'training.jsonl').stat().st_size + fixed.tree_bytes(learning/'actor-archive')
    for receipt in receipts:
        if receipt['kind'] == 'train':
            growing += fixed.tree_bytes(campaign/'attempts'/receipt['id'])
    # Work-supply estimates deliberately assume training can become twice as
    # fast after other workloads stop. Runtime checks use slow observed values.
    measurement = recipe_for(manifest) | dict(
        seconds_per_update=min(times)*.5,
        max_update_seconds=max(times)*1.5,
        bytes_per_update=max(128*1024, growing/len(rows)),
        fixed_bytes_per_lane=max(64*2**20, fixed.tree_bytes(campaign/'lanes/lane-00')),
        startup_seconds=max(train), final_case_seconds=max(final)*1.5,
        max_no_progress_seconds=max(row['max_no_progress_seconds'] for row in observations)*1.5,
        campaign=str(campaign), contract_sha256=fixed.sha(campaign/'contract.json'),
        measured_utc=fixed.stamp(), assumptions='work supply assumes 2x faster; watchdog/evaluation observations have 1.5x margin')
    fixed.persist(output, measurement)
    print(json.dumps(measurement, indent=2))


def make_profile(args):
    iterations=getattr(args,'profile_iterations',1550)
    output_gib=getattr(args,'profile_output_gib',5.5)
    if type(iterations) is not int or not 1<=iterations<=10000:
        raise ValueError('profile iterations must be 1..10000')
    if type(output_gib) not in (int,float) or not math.isfinite(output_gib) or not 0<output_gib<=1024:
        raise ValueError('profile output capacity must be finite, greater than 0 and at most 1024 GiB')
    from resilient_training import script_files
    root = args.out.resolve()
    root.mkdir(parents=True, exist_ok=False)
    scripts = root/'frozen/scripts'
    scripts.mkdir(parents=True)
    names = script_files()
    before = {str(REPO/'tools'/name): fixed.sha(REPO/'tools'/name) for name in names}
    for name in names:
        (scripts/name).parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(REPO/'tools'/name, scripts/name)
    fixed.verify(before)
    input_root = root/'inputs'
    build_root = input_root/'build'
    (build_root/'bin').mkdir(parents=True)
    trainer = build_root/'bin/ach-train.exe'
    shutil.copyfile(args.trainer, trainer)
    inputs = {'trainer': str(trainer)}
    for name in ('catalog', 'pools', 'actor', 'calibration'):
        destination = input_root/(name+'.json')
        shutil.copyfile(getattr(args, name), destination)
        inputs[name] = str(destination)
    pins = {str(path): fixed.sha(path) for path in scripts.rglob('*') if path.is_file()}
    pins.update({path: fixed.sha(path) for path in inputs.values()})
    original_receipt = frozen_build_receipt.locate_receipt(args.trainer)
    normalized_build, _ = frozen_build_receipt.normalize_receipt(
        fixed.read(original_receipt), original_receipt, fixed.sha(trainer)
    )
    build = copy.deepcopy(normalized_build)
    for row in build['sources']:
        source = Path(row['path'])
        marker = source.parts.index('frozen-source')
        destination = root/'frozen-source'/Path(*source.parts[marker+1:])
        destination.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(source, destination)
        if fixed.sha(destination) != row['sha256']:
            raise ValueError('build source changed while preparing profile')
        row['path'] = str(destination)
    build['artifacts']['ach-train.exe']['path'] = str(trainer)
    build['copied_from_build_receipt_sha256'] = fixed.sha(original_receipt)
    receipt_path = build_root/'build-receipt.json'
    fixed.persist(receipt_path, build)
    pins[str(receipt_path)] = fixed.sha(receipt_path)
    for row in fixed.read(receipt_path)['sources']:
        pins[row['path']] = row['sha256']
    measurement = fixed.read(inputs['calibration'])
    profile = dict(inputs=inputs, pins=pins, entry=str(scripts/'resilient_training.py'),
        output_parent=str(storage.runs_root(REPO)), calibration=measurement,
        recipe={key: measurement[key] for key in ('trainer_sha256', 'train', 'development', 'workers')},
        options=dict(workers=32, slots=2, reserves=4, iterations=iterations, output_gib=output_gib))
    fixed.persist(root/'profile.json', profile)
    print(root/'profile.json')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('operation', choices=('build', 'native-study', 'cli-smoke', 'measure', 'profile'))
    parser.add_argument('--out', type=Path)
    for name in ('trainer', 'catalog', 'pools', 'actor'):
        parser.add_argument('--'+name, type=Path)
    parser.add_argument('--seed', type=int, default=202611120701)
    parser.add_argument('--campaign', type=Path)
    parser.add_argument('--calibration', type=Path)
    parser.add_argument('--profile-iterations',type=int,default=1550)
    parser.add_argument('--profile-output-gib',type=float,default=5.5)
    args = parser.parse_args()
    try:
        args.out = output_path(args.operation, args.out)
    except ValueError as error:
        parser.error(str(error))
    if args.operation == 'build':
        freeze_build(args.out)
    elif args.operation in ('native-study', 'cli-smoke'):
        native_study(args)
    elif args.operation == 'measure':
        measure(args.campaign, args.out)
    else:
        make_profile(args)


if __name__ == '__main__':
    main()
