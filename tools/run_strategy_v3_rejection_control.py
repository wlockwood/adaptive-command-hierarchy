"""Recheck the exposed Scout 2 placement case under schema 2 raider doctrine.

One preregistered diagnostic game, not a fresh scout or qualification case.
"""
import os
from pathlib import Path
import time

from tools import ach_hierarchical_grounding as grounding
from tools import ach_multiwave_census as census
from tools import strategy_v3_fit_primitives as v3
from tools.ach_hierarchical_campaign import run_command


def main():
    root = Path('E:/ach/runs/hierarchical-strategy-v3-20261206')
    build = root / 'capture-build'
    receipt = census.read(build / 'build-receipt.json')
    binary = Path(receipt['binary']).resolve(strict=True)
    if (census.sha256(binary) != receipt['binary_sha256'] or receipt['sealed_calls'] != 0
            or census.sha256(build / 'source-hashes.json') != receipt['source_hashes_sha256']):
        raise ValueError('capture binary or source manifest changed')
    source = build / 'build-source'
    actual = {str(path.relative_to(source)): census.sha256(path)
              for path in sorted(source.rglob('*')) if path.is_file()}
    if actual != census.read(build / 'source-hashes.json'):
        raise ValueError('capture build source changed')
    manifest = Path('E:/ach/runs/hierarchical-strategy-multiregime-20261204/scout-iteration-2/inputs/scout.json')
    cases, pins = census.load_corpus(manifest)
    name = 'scout2-fortified_front-02'; case = cases[name]
    actor = v3.fixed_preferences(v3.export(v3.initialize(0, 0)))['raider_pressure']
    out = root / 'v3-old-placement-control'; out.mkdir(exist_ok=False)
    temp = out / 'tmp'; temp.mkdir()
    env = dict(os.environ, ACH_DATA_ROOT='E:/ach', TEMP=str(temp), TMP=str(temp),
               TMPDIR=str(temp), TEMPDIR=str(temp))
    reservation = {'case': name, 'arm': 'raider_pressure', 'calls': 1, 'retries': 0,
                   'binary_sha256': receipt['binary_sha256'], 'manifest_sha256': pins[manifest],
                   'sealed_calls': 0, 'purpose': 'Reproduce an exposed placement rejection under schema 2.'}
    census.persist(out / 'reservation.json', reservation)
    deadline = time.time() + 1800
    def launch(argv, logs):
        run_command(argv, logs, deadline, env=env)
    expected = {'map_path': pins[case['assets']['map']], 'catalog_path': pins[case['assets']['catalog']]}
    results, native = grounding.execute_matrix(
        binary, out / 'matrix', {name: (case['scenario'], expected)},
        {'raider_pressure': (actor, None)}, launch,
        ['One exposed schema 2 placement diagnostic; no sealed calls'],
        before_execution=lambda: census.verify_pins({binary: receipt['binary_sha256'], **pins}),
        scenario_for_arm=grounding.strategy_arm)
    summary = results[name]['raider_pressure']; path = Path(summary['result'])
    raw = census.read(path)
    rejected = [{'side': side['side'], 'job': job} for side in raw['sides']
                for job in side['jobs'] if job['state'] == 'rejected']
    target_site = [job for side in raw['sides'] if side['side'] == 0 for job in side['jobs']
                   if job.get('definition') == 'armmex'
                   and job.get('requested_position') == {'x': 1408.0, 'z': 1440.0}]
    census.verify_pins({binary: receipt['binary_sha256'], **pins})
    census.persist(out / 'receipt.json', {'reservation_sha256': census.sha256(out / 'reservation.json'),
        'result': str(path), 'result_sha256': census.sha256(path), 'native': native,
        'rejected_actions': raw['rejected_actions'], 'rejected_jobs': rejected,
        'prior_failure_site_jobs': target_site,
        'sealed_calls': 0, 'scout_games': 0,
        'limitation': 'One exposed control cannot establish the fresh scout gate or prove a collision cause.'})
    print('Diagnostic completed;', raw['rejected_actions'], 'rejected actions.', flush=True)


if __name__ == '__main__':
    main()
