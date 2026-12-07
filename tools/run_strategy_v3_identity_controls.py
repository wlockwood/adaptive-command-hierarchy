"""Compare v3 identity with baseline on two already exposed schema-2 controls.

These four diagnostic calls are not a fresh scout, development, or qualification
panel, and cannot establish the v3 scout gate or authorize training.
"""
import os
from pathlib import Path
import time

from tools import ach_hierarchical_grounding as grounding
from tools import ach_multiwave_census as census
from tools import ach_multiregime_all_pairs as matched
from tools import strategy_v3_fit_primitives as v3
from tools.ach_hierarchical_campaign import run_command


def main():
    root = Path('E:/ach/runs/hierarchical-strategy-v3-20261206')
    build = root / 'capture-build'
    receipt = census.read(build / 'build-receipt.json')
    binary = Path(receipt['binary']).resolve(strict=True)
    if (census.sha256(binary) != receipt['binary_sha256']
            or census.sha256(build / 'source-hashes.json') != receipt['source_hashes_sha256']
            or receipt['sealed_calls'] != 0):
        raise ValueError('capture binary is not bound to its build receipt')
    source = build / 'build-source'
    expected_source = census.read(build / 'source-hashes.json')
    actual_source = {str(path.relative_to(source)): census.sha256(path)
                     for path in sorted(source.rglob('*')) if path.is_file()}
    if actual_source != expected_source:
        raise ValueError('capture build sources changed')
    manifest = Path('E:/ach/runs/hierarchical-strategy-multiregime-20261204/scout-iteration-1/inputs/scout.json')
    all_cases, pins = census.load_corpus(manifest)
    names = ('scout1-greedy_eco-01', 'scout1-energy_crunch-01')
    cases = {name: all_cases[name] for name in names}
    out = root / 'v3-identity-exposed-controls'
    out.mkdir(exist_ok=False)
    temp = out / 'tmp'; temp.mkdir()
    env = dict(os.environ, ACH_DATA_ROOT='E:/ach', TEMP=str(temp), TMP=str(temp),
               TMPDIR=str(temp), TEMPDIR=str(temp))
    actors = {'baseline': (None, None), 'identity': (v3.export(v3.initialize(0, 0)), None)}
    inputs = {name: (case['scenario'], {'map_path': pins[case['assets']['map']],
                                       'catalog_path': pins[case['assets']['catalog']]})
              for name, case in cases.items()}
    census.persist(out / 'reservation.json', {'cases': list(names), 'arms': list(actors), 'calls': 4,
        'binary_sha256': receipt['binary_sha256'], 'manifest_sha256': pins[manifest], 'sealed_calls': 0,
        'purpose': 'Previously exposed controls for v3 identity parity; not a scout gate.'})
    deadline = time.time() + 3600
    def launch(argv, logs):
        run_command(argv, logs, deadline, env=env)
    results, native = grounding.execute_matrix(binary, out / 'matrix', inputs, actors, launch,
        ['Previously exposed v3 identity parity controls; no sealed calls'],
        before_execution=lambda: census.verify_pins({binary: receipt['binary_sha256'], **pins}),
        scenario_for_arm=grounding.strategy_arm)
    comparisons = []
    for name in names:
        arms = results[name]
        raw = {arm: census.read(Path(summary['result'])) for arm, summary in arms.items()}
        exact = (matched.identity_projection(raw['baseline']) == matched.identity_projection(raw['identity'])
                 and arms['identity']['strategy_overrides'] == 0
                 and all(arms['baseline'][key] == arms['identity'][key] for key in matched.PARITY_FIELDS))
        comparisons.append({'case': name, 'exact': exact,
                            'baseline_result_sha256': census.sha256(Path(arms['baseline']['result'])),
                            'identity_result_sha256': census.sha256(Path(arms['identity']['result']))})
    census.verify_pins({binary: receipt['binary_sha256'], **pins})
    passed = len(comparisons) == 2 and all(row['exact'] for row in comparisons)
    census.persist(out / 'receipt.json', {'passed': passed, 'comparisons': comparisons,
        'native': native, 'binary_sha256': receipt['binary_sha256'], 'sealed_calls': 0,
        'reservation_sha256': census.sha256(out / 'reservation.json')})
    if not passed:
        raise ValueError('v3 identity differs from its scripted native control')
    print('Both exposed v3 identity controls matched their scripted baseline.', flush=True)


if __name__ == '__main__':
    main()
