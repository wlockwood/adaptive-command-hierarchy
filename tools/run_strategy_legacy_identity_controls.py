"""Check v1 and v2 identities on the same previously exposed controls."""
import os
from pathlib import Path
import time

from tools import ach_hierarchical_grounding as grounding
from tools import ach_multiwave_census as census
from tools import ach_multiregime_all_pairs as matched
from tools import ach_multiregime_fit as fit
from tools.ach_hierarchical_campaign import run_command


def main():
    root = Path('E:/ach/runs/hierarchical-strategy-v3-20261206')
    build = census.read(root / 'capture-build/build-receipt.json')
    binary = Path(build['binary']).resolve(strict=True)
    if census.sha256(binary) != build['binary_sha256'] or build['sealed_calls'] != 0:
        raise ValueError('capture binary changed')
    prior = root / 'v3-identity-exposed-controls'
    prior_receipt = census.read(prior / 'receipt.json')
    if prior_receipt['passed'] is not True or prior_receipt['binary_sha256'] != build['binary_sha256']:
        raise ValueError('v3 baseline controls must pass first')
    manifest = Path('E:/ach/runs/hierarchical-strategy-multiregime-20261204/scout-iteration-1/inputs/scout.json')
    all_cases, pins = census.load_corpus(manifest)
    names = ('scout1-greedy_eco-01', 'scout1-energy_crunch-01')
    cases = {name: all_cases[name] for name in names}
    baseline_paths = {name: prior / 'matrix' / name / 'baseline/native/result.json' for name in names}
    expected = {row['case']: row['baseline_result_sha256'] for row in prior_receipt['comparisons']}
    census.verify_pins({binary: build['binary_sha256'], **pins,
                        **{path: expected[name] for name, path in baseline_paths.items()}})
    out = root / 'legacy-identity-exposed-controls'; out.mkdir(exist_ok=False)
    temp = out / 'tmp'; temp.mkdir()
    env = dict(os.environ, ACH_DATA_ROOT='E:/ach', TEMP=str(temp), TMP=str(temp),
               TMPDIR=str(temp), TEMPDIR=str(temp))
    actors = {schema: (fit.export(fit.initialize(0, 0, schema)), None) for schema in ('v1', 'v2')}
    inputs = {name: (case['scenario'], {'map_path': pins[case['assets']['map']],
                                       'catalog_path': pins[case['assets']['catalog']]})
              for name, case in cases.items()}
    census.persist(out / 'reservation.json', {'cases': list(names), 'arms': list(actors), 'calls': 4,
        'binary_sha256': build['binary_sha256'], 'manifest_sha256': pins[manifest], 'sealed_calls': 0,
        'purpose': 'Previously exposed v1/v2 identity parity controls; not a scout gate.'})
    deadline = time.time() + 3600
    def launch(argv, logs):
        run_command(argv, logs, deadline, env=env)
    results, native = grounding.execute_matrix(binary, out / 'matrix', inputs, actors, launch,
        ['Previously exposed v1 and v2 identity parity controls; no sealed calls'],
        before_execution=lambda: census.verify_pins({binary: build['binary_sha256'], **pins}),
        scenario_for_arm=grounding.strategy_arm)
    comparisons = []
    for name in names:
        baseline = census.read(baseline_paths[name])
        for schema in actors:
            summary = results[name][schema]
            raw = census.read(Path(summary['result']))
            exact = (matched.identity_projection(raw) == matched.identity_projection(baseline)
                     and summary['strategy_overrides'] == 0)
            comparisons.append({'case': name, 'schema': schema, 'exact': exact,
                                'result_sha256': census.sha256(Path(summary['result'])),
                                'baseline_sha256': expected[name]})
    passed = len(comparisons) == 4 and all(row['exact'] for row in comparisons)
    census.persist(out / 'receipt.json', {'passed': passed, 'comparisons': comparisons, 'native': native,
        'binary_sha256': build['binary_sha256'], 'sealed_calls': 0,
        'reservation_sha256': census.sha256(out / 'reservation.json')})
    if not passed:
        raise ValueError('a legacy identity differs from the scripted native control')
    print('Both exposed controls match for v1 and v2 identities.', flush=True)


if __name__ == '__main__':
    main()
