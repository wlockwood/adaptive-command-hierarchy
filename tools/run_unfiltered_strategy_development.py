"""Evaluate one CV-selected Strategy actor on the pinned development panel."""
import argparse
from concurrent.futures import ThreadPoolExecutor, as_completed
import json
import math
import os
from pathlib import Path
import time

from tools import ach_hierarchical_grounding as grounding
from tools import ach_multiwave_census as census
from tools import ach_multiregime_all_pairs as matched
from tools import ach_multiregime_fit as fit
from tools import ach_multiregime_strategy as panel
from tools.ach_hierarchical_campaign import run_command
from tools.run_unfiltered_strategy_training import verify_v2_build


def validate_cv_selection(report):
    candidates = report['candidates']; fields = ('l2', 'learning_rate', 'chosen_epoch', 'stopping_epoch', 'best_loss')
    if report.get('status') != 'selected' or set(candidates) != {'0', '8'}:
        raise ValueError('fit report has no complete CV selection')
    ranked = []
    expected_grid = {(l2, rate) for l2 in (0.001, 0.01, 0.05, 0.2) for rate in (0.01, 0.03)}
    for hidden, cv in candidates.items():
        grid = cv['grid']; chosen = cv['selected']
        if ({(item['l2'], item['learning_rate']) for item in grid} != expected_grid or len(grid) != 8
                or any(not math.isfinite(item['best_loss']) for item in grid)):
            raise ValueError('fit report has an incomplete CV sweep')
        best = min(grid, key=lambda item: item['best_loss'])
        if any(chosen[key] != best[key] for key in fields):
            raise ValueError('reported hyperparameters do not match CV minimum')
        ranked.append((chosen['best_loss'], int(hidden), cv))
    _, hidden, cv = min(ranked, key=lambda item: (item[0], item[1]))
    selected = cv['selected']
    if (hidden != report['selected_hidden'] or cv.get('interior_minimum') is not True
            or not 0 < selected['chosen_epoch'] < selected['stopping_epoch'] < report['max_epochs']):
        raise ValueError('selected model is not the converged CV winner')


def validate_selected_checkpoint(report, model_path, report_dir, model):
    selected_cv = report['candidates'][str(report['selected_hidden'])]
    if (model_path.parent != report_dir or selected_cv.get('path') != str(model_path)
            or selected_cv.get('sha256') != report['selected_sha256']
            or census.sha256(model_path) != report['selected_sha256']
            or not panel.valid_policy(model) or model['hidden'] != report['selected_hidden']):
        raise ValueError('checkpoint differs from the selected CV model')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--fit-report', required=True)
    parser.add_argument('--schema', choices=('v1', 'v2'), default='v1')
    args = parser.parse_args()
    root = Path('E:/ach/runs/hierarchical-multiregime-unfiltered-training-20261204')
    report_path = Path(args.fit_report).resolve(strict=True); report = census.read(report_path)
    if (report.get('schema') != 'ach-strategy-matched-all-pairs-fit-v1' or report.get('status') != 'selected'
            or report.get('feature_schema') != 'ach-strategy-policy-' + args.schema):
        raise ValueError('fit did not select a converged candidate')
    validate_cv_selection(report)
    if (report['trainer_sha256'] != census.sha256(Path(matched.__file__))
            or report['policy_primitives_sha256'] != census.sha256(Path(fit.__file__))):
        raise ValueError('fitter source differs from the CV report')
    for filename, expected in report['input_sha256'].items():
        if census.sha256(Path(filename)) != expected:
            raise ValueError('training input changed since fitting: ' + filename)
    model_path = Path(report['selected_model']).resolve(strict=True)
    model = census.read(model_path)
    validate_selected_checkpoint(report, model_path, report_path.parent, model)
    if model['feature_schema'] != 'ach-strategy-policy-' + args.schema:
        raise ValueError('selected checkpoint feature schema differs from requested development')
    dev = Path('E:/ach/runs/hierarchical-multiregime-corrected-panels-b-20261201')
    manifest = dev / 'inputs/development.json'; cases, pins = census.load_corpus(manifest)
    if (len(cases) != 16 or pins[manifest] != census.read(dev / 'receipt.json')['manifest_sha256']
            or any(case['meta']['split'] != 'development' for case in cases.values())):
        raise ValueError('development manifest differs from its preregistration')
    training_manifest = Path(report['training_manifest']).resolve(strict=True)
    training_receipt = Path(report['training_receipt']).resolve(strict=True)
    native_folder = 'native-v2' if args.schema == 'v2' else 'native'
    if (training_manifest != (root / 'inputs/training.json').resolve()
            or training_receipt != (root / native_folder / 'receipt.json').resolve()
            or report['input_sha256'].get(str(training_manifest)) != census.sha256(training_manifest)
            or report['input_sha256'].get(str(training_receipt)) != census.sha256(training_receipt)):
        raise ValueError('training manifest or receipt is missing from fit pins')
    training_cases, _ = census.load_corpus(training_manifest)
    if (len(training_cases) != 16
            or {case['geometry'] for case in training_cases.values()} & {case['geometry'] for case in cases.values()}
            or {case['meta']['seed'] for case in training_cases.values()} & {case['meta']['seed'] for case in cases.values()}):
        raise ValueError('training and development cases are not disjoint')
    previous = Path('E:/ach/runs/hierarchical-multiregime-v2-20261130/development-native')
    controls = census.read(previous / 'receipt.json')
    if (controls['failed'] or controls['scheduled'] != 48 or controls['registered'] != 48
            or controls['manifest_sha256'] != pins[manifest] or set(controls['controls']) != set(cases)):
        raise ValueError('prior development controls are incomplete')
    for path, digest in controls['native_ledgers'].items():
        if census.sha256(Path(path)) != digest:
            raise ValueError('control ledger hash mismatch')
    control_binary = Path(census.read(Path('E:/ach/runs/hierarchical-multiwave-stage1b-20261130/selected-build.json'))['binary']).resolve(strict=True)
    pins[control_binary] = census.sha256(control_binary)
    binary = control_binary
    build_pins = {}
    if args.schema == 'v2':
        binary = Path(census.read(root / 'v2-build-b/build-receipt.json')['binary']).resolve(strict=True)
        verify_v2_build(root, binary)
        for path in (root / 'v2-build-b/build-receipt.json', root / 'v2-build-b/source-hashes.json',
                     root / 'v2-build-b/schema1-parity/receipt.json'):
            build_pins[path] = census.sha256(path)
        pins.update(build_pins)
    pins[binary] = census.sha256(binary); pins[model_path] = census.sha256(model_path)
    pins[report_path] = census.sha256(report_path)
    if pins[control_binary] != controls['binary_sha256'] or pins[control_binary] != census.read(dev / 'receipt.json')['preview_binary_sha256']:
        raise ValueError('development binary differs from pinned controls')
    out = root / ('development-v2-native' if args.schema == 'v2' else 'development-native'); out.mkdir(exist_ok=False)
    baseline_arms = {}; baseline_paths = {}; parity = {}
    for name, ref in sorted(controls['controls'].items()):
        case_path = Path(ref['result'])
        if census.sha256(case_path) != ref['sha256']:
            raise ValueError('control result hash mismatch')
        case = census.read(case_path); origin = cases[name]
        if (case['geometry'] != origin['geometry'] or case['seed'] != origin['meta']['seed']
                or case['regime'] != origin['meta']['regime']):
            raise ValueError('control case identity mismatch')
        matrix_dir = case_path.parent / 'matrix'; qualification = matrix_dir / 'qualification.json'
        ledger = matrix_dir / 'qualification.ledger.jsonl'; matrix_path = matrix_dir / 'matrix.json'
        if (case['native']['native_calls'] != 2 or case['native']['opening_sha256'] != pins[control_binary]
                or census.sha256(qualification) != case['native']['qualification_sha256']
                or census.sha256(ledger) != case['native']['native_ledger_sha256']
                or controls['native_ledgers'].get(str(ledger)) != census.sha256(ledger)):
            raise ValueError('control native receipt does not match its ledger')
        contract = census.read(qualification)
        if (contract['opening_sha256'] != pins[control_binary] or contract['matrix_sha256'] != census.sha256(matrix_path)
                or contract['max_calls'] != 2 or contract['max_captures'] != 0):
            raise ValueError('control qualification does not bind the matrix')
        matrix = census.read(matrix_path)[name]
        raw = {}
        for arm in ('baseline', 'identity'):
            summary = case['arms'][arm]; raw_path = Path(summary['result'])
            scenario_path = raw_path.parent.parent / 'scenario.json'; scenario = census.read(scenario_path)
            cell = matrix[arm]
            map_hash = pins[origin['assets']['map']]; catalog_hash = pins[origin['assets']['catalog']]
            if (Path(cell['scenario']).resolve() != scenario_path.resolve()
                    or cell['sha256'] != census.sha256(scenario_path)
                    or cell['inputs'] != {'map_path': map_hash, 'catalog_path': catalog_hash}):
                raise ValueError('control matrix pins differ from registered development inputs')
            matched.verify_native_snapshots(raw_path, cell['sha256'], case['native']['qualification_sha256'],
                                            map_hash, catalog_hash)
            model_for_arm = scenario['macro_strategy_per_side'][0].get('posture_policy')
            expected_model = None if arm == 'baseline' else fit.export(fit.initialize(0, 0))
            if (model_for_arm != expected_model or scenario != grounding.strategy_arm(origin['scenario'], arm, (expected_model, None))):
                raise ValueError('control scenario differs from registered development case')
            raw[arm] = census.read(raw_path)
            audit_dir = out / 'control-audit' / name / arm; audit_dir.mkdir(parents=True)
            matched.verify_summary(summary, grounding.summarize(raw_path, scenario, audit_dir))
            if not panel.integrity(raw[arm], summary, require_policy=arm == 'identity', policy=model_for_arm):
                raise ValueError('development control integrity failed: ' + name + ' ' + arm)
        parity[name] = (matched.identity_projection(raw['baseline']) == matched.identity_projection(raw['identity'])
                        and case['arms']['identity']['strategy_overrides'] == 0)
        if not parity[name]:
            raise ValueError('development identity differs from baseline: ' + name)
        baseline_arms[name] = panel.native_arm(raw['baseline'], case['arms']['baseline'], require_policy=False)
        baseline_paths[name] = case['arms']['baseline']['result']
    census.persist(out / 'identity-parity.json', {'cases': parity, 'all': len(parity) == 16 and all(parity.values())})
    reserved_arms = ['identity', 'candidate_1'] if args.schema == 'v2' else ['candidate_1']
    reservation = {'manifest_sha256': pins[manifest], 'cases': sorted(cases), 'arms': reserved_arms,
                   'calls': 16 * len(reserved_arms), 'selected_model': str(model_path), 'selected_sha256': pins[model_path],
                   'fit_report_sha256': pins[report_path], 'binary_sha256': pins[binary],
                   'build_evidence': {str(path): digest for path, digest in build_pins.items()}, 'sealed_calls': 0}
    census.persist(out / 'reservation.json', reservation)
    deadline = time.time() + 14400

    def execute(name, stage, arm, actor):
        case = cases[name]; folder = out / stage / name; folder.mkdir(parents=True)
        temp = folder / 'tmp'; temp.mkdir()
        env = dict(os.environ, ACH_DATA_ROOT='E:/ach', TMP=str(temp), TEMP=str(temp), TMPDIR=str(temp), TEMPDIR=str(temp))
        def launch(argv, logs):
            run_command(argv, logs, deadline, cwd=Path('D:/code/BAR/adaptive-command-hierarchy'), env=env)
        expected = {'map_path': pins[case['assets']['map']], 'catalog_path': pins[case['assets']['catalog']]}
        arms, native = grounding.execute_matrix(
            binary, folder / 'matrix', {name: (case['scenario'], expected)}, {arm: (actor, None)},
            launch, ['Preregistered Strategy development candidate'], scenario_for_arm=grounding.strategy_arm,
            before_execution=lambda: census.verify_pins({binary: pins[binary], model_path: pins[model_path], **build_pins,
                                                          report_path: pins[report_path],
                                                          **{path: pins[path] for path in case['assets'].values()}}))
        data = {'case_id': name, 'regime': case['meta']['regime'], 'geometry': case['geometry'],
                'seed': case['meta']['seed'], 'arms': arms[name], 'native': native}
        path = folder / 'result.json'; census.persist(path, data)
        return {'result': str(path), 'sha256': census.sha256(path)}

    def run_stage(stage, arm, actor):
        completed = {}; failed = {}
        with ThreadPoolExecutor(max_workers=3) as pool:
            jobs = {pool.submit(execute, name, stage, arm, actor): name for name in sorted(cases)}
            for future in as_completed(jobs):
                name = jobs[future]
                try:
                    completed[name] = future.result(); print(stage, name, 'completed', flush=True)
                except Exception as error:
                    failed[name] = str(error); print(stage, name, 'FAILED', error, flush=True)
                census.persist(out / (stage + '-progress.json'), {'completed': completed, 'failed': failed})
        return completed, failed

    identity_results = {}
    if args.schema == 'v2':
        identity_actor = fit.export(fit.initialize(0, 0, 'v2'))
        identity_results, identity_failures = run_stage('identity', 'identity', identity_actor)
        if identity_failures or len(identity_results) != 16:
            ledgers = sorted(out.glob('identity/*/matrix/qualification*.ledger.jsonl'))
            census.persist(out / 'receipt.json', {'status': 'identity_capture_incomplete',
                'identity': identity_results, 'failed': identity_failures, 'scheduled': 32,
                'registered': sum(len(path.read_bytes().splitlines()) for path in ledgers), 'sealed_calls': 0,
                'native_ledgers': {str(path): census.sha256(path) for path in ledgers}})
            raise ValueError('v2 development identity capture is incomplete')
        for name, ref in identity_results.items():
            case = census.read(Path(ref['result'])); summary = case['arms']['identity']
            raw = census.read(Path(summary['result'])); baseline = census.read(Path(baseline_paths[name]))
            parity[name] = (panel.integrity(raw, summary, policy=identity_actor)
                            and summary['strategy_overrides'] == 0
                            and matched.identity_projection(raw) == matched.identity_projection(baseline))
        census.persist(out / 'v2-identity-parity.json', {'cases': parity, 'all': all(parity.values())})
        if not all(parity.values()):
            ledgers = sorted(out.glob('identity/*/matrix/qualification*.ledger.jsonl'))
            census.persist(out / 'receipt.json', {'status': 'identity_parity_failed', 'identity': identity_results,
                'identity_parity': parity, 'scheduled': 32,
                'registered': sum(len(path.read_bytes().splitlines()) for path in ledgers), 'sealed_calls': 0,
                'native_ledgers': {str(path): census.sha256(path) for path in ledgers}})
            raise ValueError('v2 identity differs from the pinned baseline; candidate games were not run')
    completed, failed = run_stage('candidates', 'candidate_1', model)
    ledgers = sorted(out.glob('*/*/matrix/qualification*.ledger.jsonl'))
    registered = sum(len(path.read_bytes().splitlines()) for path in ledgers)
    census.verify_pins(pins)
    receipt = {'completed': completed, 'identity': identity_results, 'failed': failed,
               'scheduled': 16 * len(reserved_arms), 'registered': registered,
               'sealed_calls': 0, 'manifest_sha256': pins[manifest], 'binary_sha256': pins[binary],
               'build_evidence': reservation['build_evidence'],
               'native_ledgers': {str(path): census.sha256(path) for path in ledgers}}
    census.persist(out / 'receipt.json', receipt)
    if failed or len(completed) != 16 or registered != 16 * len(reserved_arms):
        raise ValueError('development capture incomplete; no candidate selection is permitted')
    rows = []
    for name, ref in sorted(completed.items()):
        case = census.read(Path(ref['result'])); summary = case['arms']['candidate_1']; raw_path = Path(summary['result'])
        raw = census.read(raw_path); scenario = census.read(raw_path.parent / 'scenario.json')
        learned = panel.native_arm(raw, summary, policy=scenario['macro_strategy_per_side'][0]['posture_policy'])
        rows.append({'case_id': name, 'geometry': case['geometry'], 'seed': case['seed'], 'regime': case['regime'],
                     'baseline': baseline_arms[name], 'learned': learned})
    result = panel.evaluate(rows, phase='development')
    census.persist(out / 'evaluation.json', {'result': result, 'rows': rows, 'identity_parity': parity,
                                               'selected_model_sha256': pins[model_path]})
    (out / 'DEV-EVALUATION.md').write_text(
        '# Unfiltered Strategy development evaluation\n\n'
        + f"**{'GO' if result['passed'] else 'NO-GO'}**. Identity parity: 16/16. Paired mean: {result['paired_mean']:+.4f}; "
        + f"bootstrap 95%: [{result['bootstrap_95_low']:+.4f}, {result['bootstrap_95_high']:+.4f}]; "
        + f"wins/ties/losses: {result['wins']}/{result['ties']}/{result['losses']}.\n\n"
        + f"Regime means: {result['regime_mean']}. Integrity: {result['integrity']}; adaptive: {result['adaptive']}; "
        + f"safety: {result['safety']}. Delivery witnesses: {result['delivery_witness']}.\n\n"
        + 'These cases are shifted variants of one map family. See evaluation.json for all case results.\n', encoding='utf-8')
    print(json.dumps(result, indent=2), flush=True)


if __name__ == '__main__':
    main()
