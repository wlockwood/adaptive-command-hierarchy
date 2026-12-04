"""Capture every preregistered training case under five matched Strategy arms."""
from concurrent.futures import ThreadPoolExecutor, as_completed
import os
from pathlib import Path
import time

from tools import ach_hierarchical_grounding as grounding
from tools import ach_multiwave_census as census
from tools import ach_multiregime_fit as fit
from tools.ach_hierarchical_campaign import run_command
from tools.ach_multiregime_all_pairs import ARM_NAMES


def main():
    root = Path('E:/ach/runs/hierarchical-multiregime-unfiltered-training-20261204')
    manifest = root / 'inputs/training.json'
    author_receipt = census.read(root / 'receipt.json')
    cases, pins = census.load_corpus(manifest)
    if (len(cases) != 16 or pins[manifest] != author_receipt['manifest_sha256']
            or any(case['meta']['split'] != 'training' for case in cases.values())):
        raise ValueError('training manifest differs from authoring receipt')
    prior = Path('E:/ach/runs/hierarchical-multiwave-stage1b-20261130')
    binary = Path(census.read(prior / 'selected-build.json')['binary']).resolve(strict=True)
    pins[binary] = census.sha256(binary)
    if pins[binary] != author_receipt['preview_binary_sha256']:
        raise ValueError('binary differs from preview receipt')
    identity = fit.export(fit.initialize(0, 0))
    fixed = grounding.strategy_posture_preferences(identity)
    actors = {'baseline': (None, None), **{name: (fixed[name], None) for name in ARM_NAMES[1:]},
              'identity': (identity, None)}
    out = root / 'native'; out.mkdir(exist_ok=False)
    reservation = {'schema': 'ach-strategy-unfiltered-reservation-v1', 'manifest_sha256': pins[manifest],
                   'cases': sorted(cases), 'arms': list(actors), 'binary': str(binary),
                   'binary_sha256': pins[binary], 'sealed_calls': 0}
    census.persist(out / 'reservation.json', reservation)
    deadline = time.time() + 14400

    def execute(name):
        case = cases[name]; folder = out / name; folder.mkdir(); temp = folder / 'tmp'; temp.mkdir()
        env = dict(os.environ, ACH_DATA_ROOT='E:/ach', TMP=str(temp), TEMP=str(temp), TMPDIR=str(temp), TEMPDIR=str(temp))
        def launch(argv, logs):
            run_command(argv, logs, deadline, cwd=Path('D:/code/BAR/adaptive-command-hierarchy'), env=env)
        expected = {'map_path': pins[case['assets']['map']], 'catalog_path': pins[case['assets']['catalog']]}
        results, native = grounding.execute_matrix(
            binary, folder / 'matrix', {name: (case['scenario'], expected)}, actors, launch,
            ['Preregistered unfiltered training: baseline, three fixed postures and identity'],
            scenario_for_arm=grounding.strategy_arm,
            before_execution=lambda: census.verify_pins({binary: pins[binary],
                                                        **{path: pins[path] for path in case['assets'].values()}}))
        result = {'case_id': name, 'regime': case['meta']['regime'], 'geometry': case['geometry'],
                  'seed': case['meta']['seed'], 'arms': results[name], 'native': native}
        path = folder / 'result.json'; census.persist(path, result)
        return {'result': str(path), 'sha256': census.sha256(path)}

    completed = {}; failed = {}
    with ThreadPoolExecutor(max_workers=3) as pool:
        futures = {pool.submit(execute, name): name for name in sorted(cases)}
        for future in as_completed(futures):
            name = futures[future]
            try:
                completed[name] = future.result(); print(name, 'completed', flush=True)
            except Exception as error:
                failed[name] = str(error); print(name, 'FAILED', error, flush=True)
            census.persist(out / 'progress.json', {'completed': completed, 'failed': failed})
    ledgers = sorted(out.glob('*/matrix/qualification*.ledger.jsonl'))
    artifacts = {}
    for entry in completed.values():
        case = census.read(Path(entry['result']))
        for arm in case['arms'].values():
            path = Path(arm['result'])
            for artifact in (path, path.parent.parent / 'scenario.json'):
                artifacts[str(artifact)] = census.sha256(artifact)
    census.verify_pins(pins)
    receipt = {'schema': 'ach-strategy-unfiltered-native-v1', 'manifest_sha256': pins[manifest],
               'reservation': str(out / 'reservation.json'),
               'reservation_sha256': census.sha256(out / 'reservation.json'),
               'completed': completed, 'failed': failed, 'scheduled': 80,
               'registered': sum(len(path.read_bytes().splitlines()) for path in ledgers),
               'sealed_calls': 0, 'binary_sha256': pins[binary], 'artifacts': artifacts,
               'native_ledgers': {str(path): census.sha256(path) for path in ledgers}}
    census.persist(out / 'receipt.json', receipt)
    print('Finished:', len(completed), 'cases;', receipt['registered'], 'registered games;', len(failed), 'failures', flush=True)


if __name__ == '__main__':
    main()
