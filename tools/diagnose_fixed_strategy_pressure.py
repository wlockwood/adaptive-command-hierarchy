"""Run the preregistered fixed-pressure comparison on the existing dev panel."""
from concurrent.futures import ThreadPoolExecutor, as_completed
import json
import os
from pathlib import Path
import statistics
import time

from tools import ach_hierarchical_grounding as grounding
from tools import ach_multiwave_census as census
from tools import ach_multiregime_fit as fit
from tools import ach_multiregime_strategy as panel
from tools.ach_hierarchical_campaign import run_command


def main():
    root = Path('E:/ach/runs/hierarchical-strategy-multiregime-20261204')
    dev = Path('E:/ach/runs/hierarchical-multiregime-corrected-panels-b-20261201')
    prior = Path('E:/ach/runs/hierarchical-multiregime-unfiltered-training-20261204/development-native')
    manifest = dev / 'inputs/development.json'
    cases, pins = census.load_corpus(manifest)
    controls = census.read(Path('E:/ach/runs/hierarchical-multiregime-v2-20261130/development-native/receipt.json'))
    evaluation_path = prior / 'evaluation.json'
    evaluation = census.read(evaluation_path)
    reference = {row['case_id']: row for row in evaluation['rows']}
    if (len(cases) != 16 or set(reference) != set(cases) or set(controls['controls']) != set(cases)
            or pins[manifest] != census.read(dev / 'receipt.json')['manifest_sha256']
            or controls['manifest_sha256'] != pins[manifest] or controls['failed']
            or controls['registered'] != 48 or not all(evaluation['identity_parity'].values())):
        raise ValueError('existing controls or development registration are incomplete')
    for name, ref in controls['controls'].items():
        path = Path(ref['result'])
        if census.sha256(path) != ref['sha256']:
            raise ValueError('control result hash mismatch: ' + name)
        data = census.read(path)
        if data['arms']['baseline']['score'] != reference[name]['baseline']['score']:
            raise ValueError('baseline score mismatch: ' + name)
    for path, digest in controls['native_ledgers'].items():
        if census.sha256(Path(path)) != digest:
            raise ValueError('control ledger changed')
    binary = Path(census.read(Path('E:/ach/runs/hierarchical-multiwave-stage1b-20261130/selected-build.json'))['binary']).resolve(strict=True)
    pins[binary] = census.sha256(binary)
    if pins[binary] != controls['binary_sha256'] or pins[binary] != census.read(dev / 'receipt.json')['preview_binary_sha256']:
        raise ValueError('binary mismatch')
    pins[evaluation_path] = census.sha256(evaluation_path)
    identity = fit.export(fit.initialize(0, 0))
    actor = grounding.strategy_posture_preferences(identity)['apply_pressure']
    out = root / 'fixed-pressure-native'
    out.mkdir(exist_ok=False)
    census.persist(out / 'reservation.json', {'manifest_sha256': pins[manifest], 'binary_sha256': pins[binary],
                   'cases': sorted(cases), 'arms': ['apply_pressure'], 'calls': 16, 'sealed_calls': 0,
                   'actor': actor, 'existing_evaluation_sha256': pins[evaluation_path]})
    deadline = time.time() + 14400

    def execute(name):
        case = cases[name]
        folder = out / name
        folder.mkdir()
        temp = folder / 'tmp'
        temp.mkdir()
        env = dict(os.environ, ACH_DATA_ROOT='E:/ach', TMP=str(temp), TEMP=str(temp), TMPDIR=str(temp), TEMPDIR=str(temp))
        def launch(argv, logs):
            run_command(argv, logs, deadline, cwd=Path('D:/code/BAR/adaptive-command-hierarchy'), env=env)
        expected = {'map_path': pins[case['assets']['map']], 'catalog_path': pins[case['assets']['catalog']]}
        arms, native = grounding.execute_matrix(binary, folder / 'matrix', {name: (case['scenario'], expected)},
            {'apply_pressure': (actor, None)}, launch, ['Fixed pressure diagnostic on exposed development'],
            scenario_for_arm=grounding.strategy_arm,
            before_execution=lambda: census.verify_pins({binary: pins[binary], **{p: pins[p] for p in case['assets'].values()}}))
        data = {'case_id': name, 'arms': arms[name], 'native': native}
        path = folder / 'result.json'
        census.persist(path, data)
        return {'result': str(path), 'sha256': census.sha256(path)}

    completed, failed = {}, {}
    with ThreadPoolExecutor(max_workers=3) as pool:
        futures = {pool.submit(execute, name): name for name in sorted(cases)}
        for future in as_completed(futures):
            name = futures[future]
            try:
                completed[name] = future.result()
                print(name, 'completed', flush=True)
            except Exception as error:
                failed[name] = str(error)
                print(name, 'FAILED', error, flush=True)
            census.persist(out / 'progress.json', {'completed': completed, 'failed': failed})
    ledgers = sorted(out.glob('*/matrix/qualification*.ledger.jsonl'))
    registered = sum(len(path.read_bytes().splitlines()) for path in ledgers)
    census.verify_pins(pins)
    census.persist(out / 'receipt.json', {'completed': completed, 'failed': failed, 'scheduled': 16,
        'registered': registered, 'sealed_calls': 0, 'native_ledgers': {str(p): census.sha256(p) for p in ledgers}})
    if failed or len(completed) != 16 or registered != 16:
        raise ValueError('fixed-pressure comparison incomplete')
    rows = []
    for name, ref in sorted(completed.items()):
        summary = census.read(Path(ref['result']))['arms']['apply_pressure']
        raw = census.read(Path(summary['result']))
        fixed = panel.native_arm(raw, summary, policy=actor)
        rows.append({'case_id': name, 'regime': cases[name]['meta']['regime'],
                     'baseline': reference[name]['baseline'], 'fixed_apply_pressure': fixed,
                     'v1_mlp': reference[name]['learned']})
    if not all(row['fixed_apply_pressure']['integrity'] for row in rows):
        raise ValueError('fixed-pressure causal integrity failed')
    census.persist(out / 'comparison.json', {'rows': rows})
    mean = lambda arm: statistics.fmean(row[arm]['score'] for row in rows)
    base, fixed, mlp = (mean(arm) for arm in ('baseline', 'fixed_apply_pressure', 'v1_mlp'))
    text = ('# Fixed-pressure baseline check\n\n'
        '| Arm | Mean score | Mean delta vs baseline |\n|---|---:|---:|\n'
        + ''.join(f'| {arm} | {value:.4f} | {value-base:+.4f} |\n' for arm, value in
                  [('baseline', base), ('fixed_apply_pressure', fixed), ('v1_mlp', mlp)])
        + f'\nMLP minus fixed pressure: {mlp-fixed:+.4f} mean paired score. '
        + 'All 16 preregistered cases are included; fixed-arm causal integrity passed in all 16. '
        + 'The baseline and MLP scores are from the pinned prior development evaluation. '
        + 'The comparison does not isolate the individual effects of timing and recovery overrides.\n')
    (root / 'FIXED-BASELINE-CHECK.md').write_text(text, encoding='utf-8')
    print(text, flush=True)


if __name__ == '__main__':
    main()
