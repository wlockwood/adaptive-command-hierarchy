"""Run the first preregistered v3 scout after independent inventory verification."""
from concurrent.futures import ThreadPoolExecutor, as_completed
import argparse
import hashlib
import os
from pathlib import Path
import time

from tools import ach_hierarchical_grounding as grounding
from tools import ach_multiwave_census as census
from tools import ach_multiregime_all_pairs as matched
from tools import ach_multiregime_strategy as panel
from tools import strategy_v3_fit_primitives as v3
from tools import strategy_v3_observability as observability
from tools import strategy_v3_preregistration as prereg
from tools import strategy_v3_scout_gate as scout
from tools import verify_strategy_v3_scout_inventory as inventory
from tools.ach_hierarchical_campaign import run_command


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--dry-run', action='store_true', help='verify inputs without reserving or launching games')
    args = parser.parse_args()
    root = Path('E:/ach/runs/hierarchical-strategy-v3-20261206')
    out = root / 'v3-scout-1-native'
    if out.exists():
        raise ValueError('the first scout is already reserved; no retries or replacement cases')
    proof = inventory.verify(root)
    build = root / 'capture-build'; build_receipt = census.read(build / 'build-receipt.json')
    binary = Path(build_receipt['binary']).resolve(strict=True)
    if (census.sha256(binary) != build_receipt['binary_sha256'] or build_receipt['sealed_calls'] != 0
            or census.sha256(build / 'source-hashes.json') != build_receipt['source_hashes_sha256']):
        raise ValueError('capture binary or frozen source manifest changed')
    source = build / 'build-source'
    source_hashes = {str(path.relative_to(source)): census.sha256(path)
                     for path in sorted(source.rglob('*')) if path.is_file()}
    if source_hashes != census.read(build / 'source-hashes.json'):
        raise ValueError('frozen capture sources changed')
    parity = census.read(build / 'schema1-parity/receipt.json')
    if not parity['passed'] or len(parity['matches']) != 2 or not all(row['exact'] for row in parity['matches']):
        raise ValueError('schema 1 native control did not pass')
    for row in parity['matches']:
        result = Path(row['result'])
        reference = (Path('E:/ach/runs/hierarchical-multiwave-20261129/identity-parity') /
                     ('legacy-' + row['case']) / 'reference/native/result.json')
        if census.sha256(result) != row['result_sha256'] or result.read_bytes() != reference.read_bytes():
            raise ValueError('schema 1 control result changed')
    for name, expected in (('v3-identity-exposed-controls/receipt.json', 2),
                           ('legacy-identity-exposed-controls/receipt.json', 4)):
        control = census.read(root / name)
        if (not control['passed'] or control['binary_sha256'] != build_receipt['binary_sha256']
                or control['sealed_calls'] != 0 or len(control['comparisons']) != expected
                or not all(row['exact'] for row in control['comparisons'])):
            raise ValueError('native identity controls did not pass')
        for row in control['comparisons']:
            case = row['case']
            baseline_path = root / 'v3-identity-exposed-controls/matrix' / case / 'baseline/native/result.json'
            schema = row.get('schema')
            result_path = ((root / 'legacy-identity-exposed-controls/matrix' / case / schema / 'native/result.json')
                           if schema else (root / 'v3-identity-exposed-controls/matrix' / case / 'identity/native/result.json'))
            baseline_hash = row.get('baseline_sha256', row.get('baseline_result_sha256'))
            result_hash = row.get('result_sha256', row.get('identity_result_sha256'))
            if census.sha256(baseline_path) != baseline_hash or census.sha256(result_path) != result_hash:
                raise ValueError('native identity control result changed')
            baseline, result = census.read(baseline_path), census.read(result_path)
            side = next(item for item in result['sides'] if item['side'] == 0)
            policies = [decision['policy'] for decision in side['macro_strategy']['decisions'] if decision.get('policy')]
            if (matched.identity_projection(baseline) != matched.identity_projection(result) or not policies
                    or any(p['action'] != p['baseline'] or p.get('applies_doctrine', False) for p in policies)):
                raise ValueError('native identity control no longer reproduces its baseline')
    preview = root / 'v3-scout-1-preview'; manifest = preview / 'inputs/scout.json'
    preview_receipt = census.read(preview / 'preview-receipt.json')
    if (preview_receipt['manifest_sha256'] != census.sha256(manifest)
            or preview_receipt['binary_sha256'] != build_receipt['binary_sha256']
            or preview_receipt['layout_preflight_sha256'] != proof['preflight_sha256']
            or preview_receipt['cases'] != 8 or len(preview_receipt['previews']) != 56
            or preview_receipt['native_games'] != 0 or preview_receipt['sealed_calls'] != 0):
        raise ValueError('scout preview differs from its pinned evidence')
    cases, pins = census.load_corpus(manifest)
    registered = {row['case_id']: row for row in census.read(root / 'scout-layout-preflight-v1.json')['cases']
                  if row['iteration'] == 1}
    if set(cases) != set(registered) or len(cases) != 8:
        raise ValueError('scout manifest differs from the first registered recipe')
    for name, case in cases.items():
        row = registered[name]; meta = case['meta']; world = census.read(case['assets']['map'])
        if (meta['seed'] != row['seed'] or meta['regime'] != row['regime'] or meta['family'] != row['family']
                or meta['map_geometry_sha256'] != row['map_geometry_sha256']
                or prereg.geometry_identity(world) != row['structural_geometry_sha256']):
            raise ValueError('scout input differs from preregistered layout: ' + name)
    identity = v3.export(v3.initialize(0, 0))
    actors = {'baseline': (None, None), 'identity': (identity, None),
              **{name: (model, None) for name, model in v3.fixed_preferences(identity).items()}}
    if list(actors) != list(scout.ARMS):
        raise ValueError('scout arm order differs from the registered gate')
    scenario_hashes = {name: {arm: hashlib.sha256(grounding.raw(
        grounding.strategy_arm(case['scenario'], arm, models))).hexdigest()
        for arm, models in actors.items()} for name, case in cases.items()}
    for name, case in cases.items():
        for arm, models in actors.items():
            preview_path = preview / 'previews' / name / (arm + '.json')
            entry = preview_receipt['previews'][f'{name}/{arm}']
            if (census.sha256(preview_path) != entry['scenario_sha256']
                    or census.read(preview_path) != grounding.strategy_arm(case['scenario'], arm, models)):
                raise ValueError('registered scout scenario differs from native preview')
    pins[binary] = build_receipt['binary_sha256']
    pins[Path('models/hierarchical/active.grounding-panels.json').resolve()] = proof['registry_sha256']
    pins[root / 'scout-layout-preflight-v1.json'] = proof['preflight_sha256']
    for name, digest in proof['evidence_pins'].items():
        pins[root / name] = digest
    pins[Path(inventory.__file__).resolve()] = census.sha256(Path(inventory.__file__))
    for module in (grounding, v3, scout, observability, matched, panel):
        pins[Path(module.__file__).resolve()] = census.sha256(Path(module.__file__))
    pins[Path(__file__).resolve()] = census.sha256(Path(__file__))
    for name, digest in census.read(root / 'protected-before.json')['files'].items():
        pins[Path(name)] = digest
    if args.dry_run:
        census.verify_pins(pins)
        print('Scout inputs and inventory verified; zero games reserved or launched.', flush=True)
        return
    out.mkdir(exist_ok=False)
    reservation = {'schema': 'ach-strategy-v3-scout-reservation-v1', 'manifest_sha256': pins[manifest],
                   'cases': sorted(cases), 'arms': list(actors), 'calls': 56, 'retries': 0,
                   'binary': str(binary), 'binary_sha256': pins[binary], 'sealed_calls': 0,
                   'inventory': proof, 'inventory_verifier_sha256': census.sha256(Path(inventory.__file__)),
                   'preview_receipt_sha256': census.sha256(preview / 'preview-receipt.json'),
                   'scenario_sha256': scenario_hashes,
                   'input_pins': {str(path): digest for path, digest in pins.items()}}
    census.persist(out / 'reservation.json', reservation)
    deadline = time.time() + 14400
    def execute(name):
        case = cases[name]; folder = out / name; folder.mkdir(); temp = folder / 'tmp'; temp.mkdir()
        env = dict(os.environ, ACH_DATA_ROOT='E:/ach', TEMP=str(temp), TMP=str(temp),
                   TMPDIR=str(temp), TEMPDIR=str(temp))
        def launch(argv, logs):
            run_command(argv, logs, deadline, env=env)
        def before_execution():
            census.verify_pins(pins)
            matrix = census.read(folder / 'matrix/matrix.json')[name]
            if (set(matrix) != set(scout.ARMS)
                    or any(matrix[arm]['sha256'] != scenario_hashes[name][arm] for arm in scout.ARMS)):
                raise ValueError('native matrix differs from preregistered scenarios')
        inputs = {'map_path': pins[case['assets']['map']], 'catalog_path': pins[case['assets']['catalog']]}
        results, native = grounding.execute_matrix(
            binary, folder / 'matrix', {name: (case['scenario'], inputs)}, actors, launch,
            ['Eight-case v3 scout: all seven preregistered arms, no retries or sealed calls'],
            before_execution=before_execution, scenario_for_arm=grounding.strategy_arm)
        result = {'case_id': name, 'regime': case['meta']['regime'], 'geometry': case['geometry'],
                  'seed': case['meta']['seed'], 'arms': results[name], 'native': native}
        path = folder / 'result.json'; census.persist(path, result)
        return {'result': str(path), 'sha256': census.sha256(path)}
    completed, failed = {}, {}
    with ThreadPoolExecutor(max_workers=3) as pool:
        futures = {pool.submit(execute, name): name for name in sorted(cases)}
        for future in as_completed(futures):
            name = futures[future]
            try:
                completed[name] = future.result(); print(name, 'completed', flush=True)
            except Exception as error:
                failed[name] = str(error); print(name, 'FAILED:', error, flush=True)
            census.persist(out / 'progress.json', {'completed': completed, 'failed': failed})
    ledgers = sorted(out.glob('*/matrix/qualification*.ledger.jsonl')); artifacts = {}
    for ref in completed.values():
        case = census.read(Path(ref['result']))
        for summary in case['arms'].values():
            path = Path(summary['result'])
            for artifact in (path, path.parent.parent / 'scenario.json'):
                artifacts[str(artifact)] = census.sha256(artifact)
    try:
        census.verify_pins(pins)
    except Exception as error:
        failed['_input_pins'] = str(error)
    protected = census.read(root / 'protected-before.json')['files']
    try:
        census.verify_pins({Path(name): digest for name, digest in protected.items()})
        protected_ok = len(protected) == 93
    except Exception as error:
        protected_ok = False; failed['_protected_pins'] = str(error)
    if not protected_ok and '_protected_pins' not in failed:
        failed['_protected_pins'] = 'protected list does not contain 93 files'
    receipt = {'schema': 'ach-strategy-v3-scout-native-v1', 'manifest_sha256': pins[manifest],
               'reservation_sha256': census.sha256(out / 'reservation.json'), 'completed': completed,
               'failed': failed, 'scheduled': 56, 'registered': sum(len(p.read_bytes().splitlines()) for p in ledgers),
               'sealed_calls': 0, 'binary_sha256': pins[binary], 'artifacts': artifacts,
               'native_ledgers': {str(path): census.sha256(path) for path in ledgers},
               'protected_files_match': protected_ok}
    census.persist(out / 'receipt.json', receipt)
    if failed or len(completed) != 8 or receipt['registered'] != 56:
        census.persist(out / 'gate.json', {'status': 'incomplete', 'receipt_sha256': census.sha256(out / 'receipt.json'),
                                          'reason': 'native matrix incomplete; no retries or training'})
        raise ValueError('scout matrix incomplete; no training authorized')
    rows, observations = [], []
    for name in sorted(cases):
        case = cases[name]; result = census.read(Path(completed[name]['result']))
        raw = {arm: census.read(Path(result['arms'][arm]['result'])) for arm in scout.ARMS}
        reduced = {arm: panel.native_arm(raw[arm], result['arms'][arm], require_policy=arm != 'baseline',
                                         policy=actors[arm][0], require_verified=True) for arm in scout.ARMS}
        parity = (matched.identity_projection(raw['baseline']) == matched.identity_projection(raw['identity'])
                  and result['arms']['identity']['strategy_overrides'] == 0
                  and all(result['arms']['baseline'][key] == result['arms']['identity'][key]
                          for key in matched.PARITY_FIELDS))
        rows.append({'case_id': name, 'regime': case['meta']['regime'], 'family': case['meta']['family'],
                     'identity_parity': parity, 'arms': reduced})
        side = next(item for item in raw['identity']['sides'] if item['side'] == 0)
        observations.append({'case_id': name, 'regime': case['meta']['regime'], 'geometry': case['geometry'],
                             'polls': [row['policy'] for row in side['macro_strategy']['decisions'] if row.get('policy')]})
    oracle = scout.oracle_gate(rows); observed = observability.evaluate(observations)
    gate = {'schema': 'ach-strategy-v3-scout-gate-v1', 'manifest': str(manifest),
            'manifest_sha256': pins[manifest], 'receipt': str(out / 'receipt.json'),
            'receipt_sha256': census.sha256(out / 'receipt.json'), 'oracle': oracle, 'observability': observed,
            'protected_files_match': protected_ok,
            'status': 'passed' if oracle['passed'] and observed['passed'] and protected_ok else 'no_go'}
    if gate['status'] == 'passed':
        try:
            matched.audit_v3_scout_gate(gate, out / 'independent-audit')
        except Exception as error:
            gate['status'] = 'no_go'; gate['independent_audit_error'] = str(error)
    census.persist(out / 'gate.json', gate)
    print('Scout gate:', gate['status'], '; sealed calls: 0', flush=True)


if __name__ == '__main__':
    main()
