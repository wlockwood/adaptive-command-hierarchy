"""Capture every preregistered training case under five matched Strategy arms."""
from concurrent.futures import ThreadPoolExecutor, as_completed
import argparse
import os
from pathlib import Path
import time

from tools import ach_hierarchical_grounding as grounding
from tools import ach_multiwave_census as census
from tools import ach_multiregime_fit as fit
from tools.ach_hierarchical_campaign import run_command
from tools.ach_multiregime_all_pairs import ARM_NAMES


def validate_schema1_parity(parity, binary_hash):
    if (parity['binary_sha256'] != binary_hash or parity['schema1_exposed_parity_calls'] != 2
            or parity['sealed_qualification_calls'] != 0 or len(parity['legacy']) != 2
            or not all(row['exact'] for row in parity['legacy'])):
        raise ValueError('v2 binary has not passed schema 1 native parity')


def verify_v2_build(root, binary):
    build = root / 'v2-build-b'; receipt = census.read(build / 'build-receipt.json')
    if (Path(receipt['binary']).resolve() != binary or census.sha256(binary) != receipt['binary_sha256']
            or census.sha256(build / 'source-hashes.json') != receipt['source_hashes_sha256']):
        raise ValueError('v2 build receipt does not match the binary and source manifest')
    source_root = Path(receipt['source']).parent
    expected = census.read(build / 'source-hashes.json')
    actual = {str(path.relative_to(source_root)): census.sha256(path)
              for path in sorted(source_root.rglob('*')) if path.is_file()}
    if actual != expected:
        raise ValueError('v2 frozen build source changed')
    parity = census.read(build / 'schema1-parity/receipt.json')
    validate_schema1_parity(parity, receipt['binary_sha256'])
    for row in parity['legacy']:
        reference = Path(row['reference']); result = Path(row['result'])
        ledger = result.parent.parent / 'contract.ledger.jsonl'
        if (census.sha256(reference) != row['reference_sha256'] or census.sha256(result) != row['result_sha256']
                or census.sha256(result.parent / 'scenario.json') != row['scenario']
                or census.sha256(ledger) != row['ledger_sha256'] or reference.read_bytes() != result.read_bytes()):
            raise ValueError('schema 1 parity evidence changed')
    return receipt


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--schema', choices=('v1', 'v2'), default='v1')
    parser.add_argument('--binary', type=Path)
    args = parser.parse_args()
    root = Path('E:/ach/runs/hierarchical-multiregime-unfiltered-training-20261204')
    manifest = root / 'inputs/training.json'
    author_receipt = census.read(root / 'receipt.json')
    cases, pins = census.load_corpus(manifest)
    if (len(cases) != 16 or pins[manifest] != author_receipt['manifest_sha256']
            or any(case['meta']['split'] != 'training' for case in cases.values())):
        raise ValueError('training manifest differs from authoring receipt')
    prior = Path('E:/ach/runs/hierarchical-multiwave-stage1b-20261130')
    if args.schema == 'v2' and args.binary is None:
        raise ValueError('v2 capture requires the pinned v2 native binary')
    binary = (args.binary or Path(census.read(prior / 'selected-build.json')['binary'])).resolve(strict=True)
    build_pins = {}
    if args.schema == 'v2':
        verify_v2_build(root, binary)
        for path in (root / 'v2-build-b/build-receipt.json', root / 'v2-build-b/source-hashes.json',
                     root / 'v2-build-b/schema1-parity/receipt.json'):
            build_pins[path] = census.sha256(path)
        pins.update(build_pins)
    pins[binary] = census.sha256(binary)
    if args.schema == 'v1' and pins[binary] != author_receipt['preview_binary_sha256']:
        raise ValueError('binary differs from preview receipt')
    identity = fit.export(fit.initialize(0, 0, args.schema))
    fixed = grounding.strategy_posture_preferences(identity)
    actors = {'baseline': (None, None), **{name: (fixed[name], None) for name in ARM_NAMES[1:]},
              'identity': (identity, None)}
    out = root / ('native-v2' if args.schema == 'v2' else 'native'); out.mkdir(exist_ok=False)
    reservation = {'schema': 'ach-strategy-unfiltered-reservation-v1', 'manifest_sha256': pins[manifest],
                   'cases': sorted(cases), 'arms': list(actors), 'binary': str(binary),
                   'binary_sha256': pins[binary], 'feature_schema': args.schema,
                   'build_evidence': {str(path): digest for path, digest in build_pins.items()}, 'sealed_calls': 0}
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
            before_execution=lambda: census.verify_pins({binary: pins[binary], **build_pins,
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
               'build_evidence': reservation['build_evidence'],
               'native_ledgers': {str(path): census.sha256(path) for path in ledgers}}
    census.persist(out / 'receipt.json', receipt)
    print('Finished:', len(completed), 'cases;', receipt['registered'], 'registered games;', len(failed), 'failures', flush=True)


if __name__ == '__main__':
    main()
