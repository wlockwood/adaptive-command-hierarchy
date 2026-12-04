"""Matched fixed-posture preference loss on identity-control observations.

Scores are ordered baseline, expand, reinforce, pressure. The baseline policy
and a fixed-posture arm can name the same action at a poll; that comparison
has no identifiable action preference and is excluded at that poll.
Terminal outcomes provide an off-policy preference proxy, not individual
action values. This initial workflow deliberately requires 16 balanced cases.
"""
from copy import deepcopy
import json
from pathlib import Path
import numpy as np

try:
    from tools import ach_multiregime_fit as base
    from tools.ach_multiregime_strategy import integrity
except ModuleNotFoundError:
    import ach_multiregime_fit as base
    from ach_multiregime_strategy import integrity

ARM_NAMES = ('baseline', 'expand_economy', 'reinforce_defense', 'apply_pressure')
PARITY_FIELDS = ('score', 'temporal_score', 'successful_objectives', 'casualties', 'casualty_metal',
                 'resource_violations', 'unresolved_objective_targets', 'unserved_requests')


def validate_v2_probe(probe, manifest_hash, receipt_hash):
    if (probe.get('schema') != 'ach-strategy-v2-separability-v1'
            or probe.get('status') != 'passed'
            or probe.get('manifest_sha256') != manifest_hash or probe.get('receipt_sha256') != receipt_hash
            or not isinstance(probe.get('v1_accuracy'), (int, float))
            or not isinstance(probe.get('v2_accuracy'), (int, float))
            or not 0 <= probe['v1_accuracy'] <= 1 or not 0 <= probe['v2_accuracy'] <= 1
            or probe['v2_accuracy'] < 0.75 or probe['v2_accuracy'] < probe['v1_accuracy'] + 0.125):
        raise ValueError('v2 leave-geometry-out separability did not reach 75% with at least two more correct cases')


def validate_v2_probe_protocol(probe):
    path = Path(probe['reservation'])
    if base.sha(path) != probe['reservation_sha256']:
        raise ValueError('v2 probe reservation changed')
    reservation = base.read(path)
    windows = tuple(tuple(window) for window in probe['windows'])
    if (windows not in (((3000, 7000),), ((3000, 7000), (7000, 13000)))
            or tuple(tuple(window) for window in reservation['windows']) != windows
            or reservation['manifest_sha256'] != probe['manifest_sha256']
            or reservation['receipt_sha256'] != probe['receipt_sha256']
            or reservation['case_selection'] != 'all 16 preregistered cases; no outcome filtering'):
        raise ValueError('v2 probe protocol differs from its reservation')
    if len(windows) == 1:
        prior_path = reservation.get('prior_incomplete')
        if not prior_path or base.sha(prior_path) != reservation.get('prior_incomplete_sha256'):
            raise ValueError('v2 amended probe has no pinned incomplete predecessor')
        prior = base.read(prior_path)
        if (prior.get('status') != 'incomplete' or not prior.get('failures')
                or prior.get('v1_accuracy') is not None or prior.get('v2_accuracy') is not None
                or prior.get('manifest_sha256') != probe['manifest_sha256']
                or prior.get('receipt_sha256') != probe['receipt_sha256']):
            raise ValueError('v2 predecessor does not justify the amended window')


def validate_registration(cases, manifest_hash, reservation, receipt):
    """Fail closed if any predeclared game is missing or extra."""
    arms = (*ARM_NAMES, 'identity')
    if (len(cases) != 16 or len(set(cases)) != 16
            or reservation.get('schema') != 'ach-strategy-unfiltered-reservation-v1'
            or receipt.get('schema') != 'ach-strategy-unfiltered-native-v1'
            or reservation.get('manifest_sha256') != manifest_hash
            or receipt.get('manifest_sha256') != manifest_hash
            or sorted(reservation.get('cases', ())) != sorted(cases)
            or reservation.get('arms') != list(arms)
            or set(receipt.get('completed', {})) != set(cases)
            or receipt.get('failed') != {} or receipt.get('scheduled') != 80
            or receipt.get('registered') != 80
            or reservation.get('sealed_calls') != 0 or receipt.get('sealed_calls') != 0):
        raise ValueError('unfiltered native registration is incomplete or inconsistent')


def identity_projection(raw):
    """Remove the arm name and added policy telemetry, retaining native state."""
    projection = deepcopy(raw)
    projection.pop('name', None)
    for side in projection['sides']:
        for decision in side.get('macro_strategy', {}).get('decisions', []):
            decision.pop('policy', None)
    return projection


def bind_scenarios(raw_arms, scenarios, source_scenario, map_path, catalog_path):
    """Bind each native arm to the same preregistered scenario and asset paths."""
    expected = deepcopy(source_scenario)
    expected['map_path'] = str(map_path); expected['catalog_path'] = str(catalog_path)
    expected.setdefault('operations_policy_per_side', [None, None])
    base_name = expected.pop('name')
    expected['macro_strategy_per_side'][0].pop('posture_policy', None)
    models = {}
    for name in (*ARM_NAMES, 'identity'):
        scenario = deepcopy(scenarios[name]); raw = raw_arms[name]
        if scenario.pop('name') != f'{base_name} [{name}]' or raw['name'] != f'{base_name} [{name}]':
            raise ValueError('native arm name differs from registered case')
        if raw['seed'] != expected['seed']:
            raise ValueError('native arm seed differs from registered case')
        model = scenario['macro_strategy_per_side'][0].pop('posture_policy', None)
        if scenario != expected:
            raise ValueError('native arm scenario differs from registered case')
        if name == 'baseline':
            if model is not None:
                raise ValueError('baseline unexpectedly contains a posture policy')
        else:
            models[name] = model
    return models


def matched_examples(raw_arms, summaries, models):
    """Use identity polls after parity; caller must verify matched-case provenance."""
    feature_schema = models['identity']['feature_schema']
    if feature_schema not in ('ach-strategy-policy-v1', 'ach-strategy-policy-v2'):
        raise ValueError('unsupported identity schema')
    schema = 'v2' if feature_schema.endswith('-v2') else 'v1'
    identity = base.export(base.initialize(0, 0, schema))
    expected = base.strategy_posture_preferences(identity)
    if models['identity'] != identity or any(models[name] != expected[name] for name in ARM_NAMES[1:]):
        raise ValueError('unexpected identity or fixed-posture checkpoint')
    for name in (*ARM_NAMES, 'identity'):
        if not integrity(raw_arms[name], summaries[name], require_policy=name != 'baseline',
                         policy=models.get(name)):
            raise ValueError('invalid native arm: ' + name)
    baseline, control = summaries['baseline'], summaries['identity']
    if any(baseline[field] != control[field] for field in PARITY_FIELDS) or control['strategy_overrides'] != 0:
        raise ValueError('identity summary does not reproduce baseline')
    side = lambda raw: next(item for item in raw['sides'] if item['side'] == 0)
    trace = lambda raw: side(raw)['capability_supply']['observed_delivery']['source_trace']
    if (trace(raw_arms['baseline']) != trace(raw_arms['identity']) or
            identity_projection(raw_arms['baseline']) != identity_projection(raw_arms['identity'])):
        raise ValueError('identity native state differs from baseline')
    scores = [summaries[name]['score'] for name in ARM_NAMES]
    examples = []
    for decision in side(raw_arms['identity'])['macro_strategy']['decisions']:
        poll = decision.get('policy')
        if not poll or sum(poll['mask']) < 2:
            continue
        baseline_action = poll['baseline']
        if (poll['action'] != baseline_action or poll['inputs'][21:25] !=
                [int(i == baseline_action) for i in range(4)]):
            raise ValueError('identity poll does not follow the scripted action')
        examples.append((poll['inputs_v2'] if schema == 'v2' else poll['inputs'], poll['mask'], scores))
    if not examples:
        raise ValueError('identity control has no free polls')
    return examples


def verify_native_snapshots(result_path, scenario_hash, qualification_hash, map_hash, catalog_hash):
    native = Path(result_path).parent
    expected = ((native / 'scenario.json', scenario_hash),
                (native / 'inputs/qualification-manifest.json', qualification_hash),
                (native / 'inputs/map.json', map_hash), (native / 'inputs/catalog.json', catalog_hash))
    if any(base.sha(path) != digest for path, digest in expected):
        raise ValueError('consumed native input hash mismatch')


def verify_summary(recorded, computed):
    # JSON receipts convert tuples (such as objective identities) to arrays.
    if recorded != json.loads(json.dumps(computed, allow_nan=False)):
        raise ValueError('recorded native summary differs from recomputed summary')


def load_cases(manifest_path, receipt_path, audit_dir=None):
    """Load all preregistered games, checking input and execution-time pins."""
    manifest_path = Path(manifest_path); receipt_path = Path(receipt_path)
    manifest = base.read(manifest_path); receipt = base.read(receipt_path)
    cases = [dict(case, geometry=case['map_geometry_sha256']) for case in manifest['cases']]
    base.grouped_folds(cases)
    digest = base.sha(manifest_path)
    reservation_path = Path(receipt['reservation'])
    if base.sha(reservation_path) != receipt['reservation_sha256']:
        raise ValueError('reservation hash mismatch')
    reservation = base.read(reservation_path)
    validate_registration([case['case_id'] for case in cases], digest, reservation, receipt)
    if (receipt['binary_sha256'] != reservation['binary_sha256']
            or base.sha(reservation['binary']) != reservation['binary_sha256']):
        raise ValueError('native binary hash mismatch')
    if audit_dir is None:
        raise ValueError('a fresh audit output directory is required')
    audit_dir = Path(audit_dir)
    pins = {str(manifest_path): digest, str(receipt_path): base.sha(receipt_path),
            str(reservation_path): base.sha(reservation_path), reservation['binary']: reservation['binary_sha256']}
    build_evidence = reservation.get('build_evidence', {})
    if (receipt.get('build_evidence', {}) != build_evidence
            or (reservation.get('feature_schema') == 'v2' and len(build_evidence) != 3)):
        raise ValueError('native build evidence differs from preregistration')
    for filename, expected in build_evidence.items():
        if base.sha(filename) != expected:
            raise ValueError('native build evidence changed')
        pins[filename] = expected
    observed = set(); ledger_by_case = {}
    for filename, expected in receipt['native_ledgers'].items():
        path = Path(filename)
        if base.sha(path) != expected:
            raise ValueError('native ledger hash mismatch')
        pins[str(path)] = expected
        qualification = path.parent / 'qualification.json'
        qual_bytes = qualification.read_bytes(); identity = 14695981039346656037
        for byte in qual_bytes:
            identity = ((identity ^ byte) * 1099511628211) & ((1 << 64) - 1)
        for index, line in enumerate(path.read_text(encoding='utf-8-sig').splitlines(), 1):
            entry = json.loads(line)
            if (entry.get('recorded_before_execution') is not True or entry['case'] in observed
                    or entry.get('call') != index or entry.get('stage') != 'C'
                    or entry.get('max_ticks') != 18000 or entry.get('full_capture') is not False
                    or entry.get('qualification_identity') != f'fnv1a64:{identity:016x}'):
                raise ValueError('duplicate or unregistered native call')
            observed.add(entry['case'])
            case_name = entry['case'].rsplit(' [', 1)[0]
            if case_name in ledger_by_case and ledger_by_case[case_name] != expected:
                raise ValueError('one case spans multiple native ledgers')
            ledger_by_case[case_name] = expected
    expected_calls = {f"{case['case_id']} [{arm}]" for case in cases for arm in (*ARM_NAMES, 'identity')}
    if observed != expected_calls:
        raise ValueError('native ledgers do not contain every preregistered game')
    rows = []
    for case in cases:
        assets = {}
        for kind in ('scenario', 'map', 'catalog'):
            path = (manifest_path.parent / case[kind]).resolve()
            if base.sha(path) != case[kind + '_sha256']:
                raise ValueError('registered asset hash mismatch')
            assets[kind] = path; pins[str(path)] = base.sha(path)
        ref = receipt['completed'][case['case_id']]; result_path = Path(ref['result'])
        if base.sha(result_path) != ref['sha256']:
            raise ValueError('case result hash mismatch')
        pins[str(result_path)] = ref['sha256']; result = base.read(result_path)
        if (result['case_id'] != case['case_id'] or result['geometry'] != case['geometry']
                or result['seed'] != case['seed'] or result['regime'] != case['regime']
                or result['native']['opening_sha256'] != receipt['binary_sha256']
                or result['native']['native_calls'] != 5
                or result['native']['native_ledger_sha256'] != ledger_by_case[case['case_id']]):
            raise ValueError('native case provenance mismatch')
        matrix_dir = result_path.parent / 'matrix'; qualification = matrix_dir / 'qualification.json'
        if base.sha(qualification) != result['native']['qualification_sha256']:
            raise ValueError('qualification contract hash mismatch')
        contract = base.read(qualification); matrix_path = matrix_dir / 'matrix.json'
        if (contract['schema_version'] != 2 or contract['max_calls'] != 5 or contract['max_captures'] != 0
                or contract['opening_sha256'] != receipt['binary_sha256']
                or contract['matrix_sha256'] != base.sha(matrix_path)):
            raise ValueError('native matrix hash mismatch')
        matrix = base.read(matrix_path)[case['case_id']]
        if set(matrix) != set((*ARM_NAMES, 'identity')):
            raise ValueError('native matrix does not contain the complete case')
        if set(result['arms']) != set((*ARM_NAMES, 'identity')):
            raise ValueError('native result does not contain all matched arms')
        raws, scenarios = {}, {}
        for arm in (*ARM_NAMES, 'identity'):
            raw_path = Path(result['arms'][arm]['result']); scenario_path = raw_path.parent.parent / 'scenario.json'
            for path in (raw_path, scenario_path):
                expected = receipt['artifacts'].get(str(path))
                if expected is None or base.sha(path) != expected:
                    raise ValueError('native output or scenario hash mismatch')
                pins[str(path)] = expected
            raws[arm] = base.read(raw_path); scenarios[arm] = base.read(scenario_path)
            cell = matrix[arm]
            if (Path(cell['scenario']).resolve() != scenario_path.resolve()
                    or cell['sha256'] != base.sha(scenario_path)
                    or cell['inputs'] != {'map_path': case['map_sha256'], 'catalog_path': case['catalog_sha256']}):
                raise ValueError('matrix scenario or input pin mismatch')
            verify_native_snapshots(raw_path, cell['sha256'], result['native']['qualification_sha256'],
                                    case['map_sha256'], case['catalog_sha256'])
            output = audit_dir / case['case_id'] / arm; output.mkdir(parents=True)
            try:
                from tools.ach_hierarchical_grounding import summarize
            except ModuleNotFoundError:
                from ach_hierarchical_grounding import summarize
            verify_summary(result['arms'][arm], summarize(raw_path, scenarios[arm], output))
        models = bind_scenarios(raws, scenarios, base.read(assets['scenario']), assets['map'], assets['catalog'])
        rows.append((case, matched_examples(raws, result['arms'], models)))
    return rows, pins


def current_indices(hidden, feature_count=25):
    rows = 4 if hidden == 0 else hidden
    return np.array([row * (feature_count + 1) + 18 + column for row in range(rows) for column in range(4)])


def initialize(hidden, seed, schema='v1'):
    model = base.initialize(hidden, seed, schema)
    model[current_indices(hidden, 25 if schema == 'v1' else 32)] = 0.0
    return model


def pairs(data):
    x, mask, scores, weight = (data[k] for k in ('x', 'mask', 'scores', 'weight'))
    n = len(x)
    if (x.shape not in ((n, 25), (n, 32)) or mask.shape != (n, 4) or scores.shape != (n, 4)
            or weight.shape != (n,) or not np.isfinite(x).all() or not np.isfinite(scores).all()
            or not np.isfinite(weight).all() or np.any(weight < 0)
            or not np.all((x[:, 21:25] == 0) | (x[:, 21:25] == 1))
            or not np.all(x[:, 21:25].sum(axis=1) == 1)):
        raise ValueError('invalid matched observations')
    actions = np.column_stack((np.argmax(x[:, 21:25], axis=1), np.tile([0, 1, 2], (n, 1))))
    if mask.dtype != np.bool_ or not np.all(mask[np.arange(n), actions[:, 0]]):
        raise ValueError('baseline action must be legal in a boolean mask')
    rows, left, right, margins = [], [], [], []
    for a in range(4):
        for b in range(a + 1, 4):
            aa, bb = actions[:, a], actions[:, b]
            eligible = (aa != bb) & mask[np.arange(n), aa] & mask[np.arange(n), bb]
            ids = np.flatnonzero(eligible)
            rows.extend(ids); left.extend(aa[ids]); right.extend(bb[ids])
            margins.extend(np.tanh((scores[ids, a] - scores[ids, b]) / 10.0))
    if not rows:
        raise ValueError('no comparable legal arms')
    return tuple(np.asarray(v) for v in (rows, left, right, margins))


def pair_count(data):
    return len(pairs(data)[0])


def loss_gradient(model, data):
    rows, left, right, margin = data['_pairs'] if '_pairs' in data else pairs(data)
    x = data['x'].copy(); x[:, 17:21] = 0
    logits = base.logits(model, x)
    difference = (logits[rows, left] - logits[rows, right]) / 4
    target = (1 + margin) / 2
    weight = data['weight'][rows] * np.abs(margin) / 6
    loss = np.sum(weight * (np.logaddexp(0, difference) - target * difference))
    derivative = weight * (1 / (1 + np.exp(-np.clip(difference, -700, 700))) - target) / 4
    dz = np.zeros((len(x), 4))
    np.add.at(dz, (rows, left), derivative); np.add.at(dz, (rows, right), -derivative)
    a = np.column_stack((np.ones(len(x)), x))
    width = x.shape[1] + 1
    if len(model) == 4 * width:
        gradient = (dz.T @ a).ravel()
    else:
        w = model[:8*width].reshape(8, width); v = model[8*width:].reshape(4, 9)
        h = np.tanh(a @ w.T); ha = np.column_stack((np.ones(len(x)), h))
        gradient = np.concatenate(((((dz @ v[:, 1:]) * (1 - h * h)).T @ a).ravel(), (dz.T @ ha).ravel()))
    return float(loss), gradient


def loss(model, data):
    return loss_gradient(model, data)[0]


def gradient(model, initial, data, l2):
    grad = loss_gradient(model, data)[1] + l2 * (model - initial)
    feature_count = data['x'].shape[1]
    grad[current_indices(0 if len(model) == 4 * (feature_count + 1) else 8, feature_count)] = 0
    return grad


class Optimizer:
    def __init__(self, data, hidden, seed, l2, learning_rate, schema='v1'):
        self.data = data; self.l2 = l2; self.learning_rate = learning_rate
        self.model = initialize(hidden, seed, schema); self.initial = self.model.copy()
        self.m = np.zeros_like(self.model); self.v = np.zeros_like(self.model); self.steps = 0

    def step(self):
        self.steps += 1; step = self.steps
        grad = gradient(self.model, self.initial, self.data, self.l2)
        self.m = 0.9 * self.m + 0.1 * grad; self.v = 0.999 * self.v + 0.001 * grad * grad
        self.model -= self.learning_rate * (self.m / (1 - 0.9 ** step)) / (np.sqrt(self.v / (1 - 0.999 ** step)) + 1e-8)


def fit(data, hidden, seed, epochs, l2, learning_rate, schema='v1'):
    optimizer = Optimizer(data, hidden, seed, l2, learning_rate, schema)
    for _ in range(epochs):
        optimizer.step()
    return optimizer.model


def dataset(rows):
    if not rows or any(not examples for _, examples in rows):
        raise ValueError('each matched case needs identity-control free polls')
    x, mask, scores, weights = [], [], [], []
    for _, examples in rows:
        case_x, case_mask, case_scores = [], [], []
        for xx, mm, ss in examples:
            if len(mm) != 4 or any(not isinstance(value, (bool, np.bool_)) for value in mm):
                raise ValueError('action masks must contain four booleans')
            x.append(xx); mask.append(mm); scores.append(ss); weights.append(1 / (len(rows) * len(examples)))
            case_x.append(xx); case_mask.append(mm); case_scores.append(ss)
        pairs({'x': np.asarray(case_x, dtype=float), 'mask': np.asarray(case_mask, dtype=bool),
               'scores': np.asarray(case_scores, dtype=float), 'weight': np.ones(len(examples))})
    data = {'x': np.asarray(x, dtype=float), 'mask': np.asarray(mask, dtype=bool),
            'scores': np.asarray(scores, dtype=float), 'weight': np.asarray(weights)}
    data['_pairs'] = pairs(data)
    for array in (*data['_pairs'], data['x'], data['mask'], data['scores'], data['weight']):
        array.flags.writeable = False
    return data


def cross_validate(rows, hidden, seed, max_epochs, patience, interval=10,
                   l2_values=(0.001, 0.01, 0.05, 0.2), learning_rates=(0.01, 0.03), schema='v1'):
    folds = base.grouped_folds([case for case, _ in rows])
    splits = [(dataset([row for row in rows if row[0]['geometry'] not in fold]),
               dataset([row for row in rows if row[0]['geometry'] in fold])) for fold in folds]
    grid = []
    for l2 in l2_values:
        for rate in learning_rates:
            optimizers = [Optimizer(train, hidden, seed, l2, rate, schema) for train, _ in splits]
            best = float('inf'); chosen = 0; stale = 0; curve = []
            for epoch in range(max_epochs + 1):
                if epoch % interval == 0:
                    values = [loss(opt.model, valid) for opt, (_, valid) in zip(optimizers, splits)]
                    mean = float(np.mean(values)); curve.append({'epoch': epoch, 'fold_losses': values, 'mean_loss': mean})
                    if mean < best - 1e-9:
                        best = mean; chosen = epoch; stale = 0
                    else:
                        stale += interval
                    if stale >= patience:
                        break
                if epoch < max_epochs:
                    for opt in optimizers:
                        opt.step()
            grid.append({'l2': l2, 'learning_rate': rate, 'chosen_epoch': chosen,
                         'stopping_epoch': curve[-1]['epoch'], 'best_loss': best, 'curve': curve})
            print(f'CV hidden={hidden} l2={l2:g} lr={rate:g}: best epoch {chosen}, '
                  f'stopped {curve[-1]["epoch"]}, loss {best:.6f}', flush=True)
    selected = min(grid, key=lambda row: row['best_loss'])
    return {'fold_geometries': [sorted(fold) for fold in folds], 'grid': grid,
            'selected': {key: selected[key] for key in ('l2', 'learning_rate', 'chosen_epoch', 'stopping_epoch', 'best_loss')},
            'interior_minimum': 0 < selected['chosen_epoch'] < selected['stopping_epoch'] < max_epochs}


def main():
    import argparse
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--manifest', required=True); parser.add_argument('--receipt', required=True)
    parser.add_argument('--out', required=True); parser.add_argument('--seed', type=int, default=20261204)
    parser.add_argument('--schema', choices=('v1', 'v2'), default='v1')
    parser.add_argument('--v2-probe')
    parser.add_argument('--epochs', type=int, default=1200); parser.add_argument('--patience', type=int, default=150)
    args = parser.parse_args()
    out = Path(args.out).resolve(); root = Path('E:/ach/runs').resolve()
    if root not in out.parents or out.exists():
        raise ValueError('output must be a new directory under E:/ach/runs')
    if not 20 <= args.epochs <= 3000 or not 10 <= args.patience < args.epochs:
        raise ValueError('invalid bounded cross-validation settings')
    if args.schema == 'v2':
        if not args.v2_probe:
            raise ValueError('v2 training requires the registered separability probe')
        probe = base.read(args.v2_probe)
        validate_v2_probe(probe, base.sha(args.manifest), base.sha(args.receipt))
        validate_v2_probe_protocol(probe)
    out.mkdir(parents=True)
    rows, hashes = load_cases(args.manifest, args.receipt, audit_dir=out / 'audit')
    expected_features = 25 if args.schema == 'v1' else 32
    if any(len(example[0]) != expected_features for _, examples in rows for example in examples):
        raise ValueError('native identity observations do not match the requested schema')
    report = {'schema': 'ach-strategy-matched-all-pairs-fit-v1', 'input_sha256': hashes,
              'feature_schema': 'ach-strategy-policy-' + args.schema,
              'training_manifest': str(Path(args.manifest).resolve()),
              'training_receipt': str(Path(args.receipt).resolve()),
              'trainer_sha256': base.sha(__file__),
              'policy_primitives_sha256': base.sha(base.__file__),
              'seed': args.seed, 'max_epochs': args.epochs, 'patience': args.patience,
              'case_examples': {case['case_id']: len(examples) for case, examples in rows},
              'method': 'matched baseline-identity-state all-pairs logistic loss; off-policy outcome proxy',
              'provenance_note': 'Native result and scenario hashes are recorded after capture; input and call registrations precede execution.',
              'candidates': {}}
    if args.schema == 'v2':
        report['v2_probe'] = str(Path(args.v2_probe).resolve())
        report['input_sha256'][report['v2_probe']] = base.sha(args.v2_probe)
    for hidden in (0, 8):
        cv = cross_validate(rows, hidden, args.seed, args.epochs, args.patience, schema=args.schema)
        report['candidates'][str(hidden)] = cv
        (out / 'fit-report.json').write_text(json.dumps(report, indent=2) + '\n', encoding='utf-8')
    ranked = sorted((cv['selected']['best_loss'], int(hidden), cv)
                    for hidden, cv in report['candidates'].items())
    if not ranked[0][2]['interior_minimum']:
        report['status'] = 'no_interior_cv_minimum'
    else:
        data = dataset(rows)
        for _, hidden, cv in ranked:
            if not cv['interior_minimum']:
                continue
            selected = cv['selected']
            model = fit(data, hidden, args.seed, selected['chosen_epoch'], selected['l2'], selected['learning_rate'], schema=args.schema)
            path = out / f'actor-hidden-{hidden}.json'
            path.write_text(json.dumps(base.export(model), indent=2) + '\n', encoding='utf-8')
            cv.update(path=str(path), sha256=base.sha(path))
        _, hidden, cv = ranked[0]
        report.update(status='selected', selected_hidden=hidden, selected_model=cv['path'], selected_sha256=cv['sha256'])
    (out / 'fit-report.json').write_text(json.dumps(report, indent=2) + '\n', encoding='utf-8')
    print(json.dumps({'status': report['status'], 'selected_hidden': report.get('selected_hidden')}, indent=2))


if __name__ == '__main__':
    main()
