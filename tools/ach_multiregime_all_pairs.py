"""Matched fixed-posture preference loss on identity-control observations.

Scores are ordered baseline, expand, reinforce, pressure, and (for the new
v2 protocol) recovery. The baseline policy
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
ARM_NAMES_V2 = (*ARM_NAMES, 'recover_energy')
ARM_NAMES_V3 = ('baseline', 'eco_boom', 'fortify_defense', 'raider_pressure', 'siege_push', 'energy_stabilize')
PARITY_FIELDS = ('score', 'temporal_score', 'successful_objectives', 'casualties', 'casualty_metal',
                 'resource_violations', 'unresolved_objective_targets', 'unserved_requests')


def validate_scout_gate(gate, audit_dir=None):
    """Reject an absent or failing scout before any training work is authorized."""
    if (gate.get('schema') != 'ach-strategy-scout-gate-v1'
            or gate.get('oracle', {}).get('passed') is not True
            or gate.get('observability_passed') is not True):
        raise ValueError('the preregistered scout gates have not both passed')
    from tools import strategy_regime_scout as scout
    if scout.oracle_gate(gate['rows']) != gate['oracle']:
        raise ValueError('scout oracle differs from all registered outcomes')
    for key in ('manifest', 'receipt'):
        if base.sha(gate[key]) != gate[key + '_sha256']:
            raise ValueError('scout evidence hash mismatch')
    receipt = base.read(gate['receipt'])
    if (receipt['manifest_sha256'] != gate['manifest_sha256'] or receipt['scheduled'] != 48
            or receipt['registered'] != 48 or receipt['sealed_calls'] != 0
            or receipt['failed'] or len(receipt['completed']) != 8):
        raise ValueError('scout native registration is incomplete')
    from tools.run_unfiltered_strategy_training import verify_v2_build
    build_root = Path('E:/ach/runs/hierarchical-multiregime-unfiltered-training-20261204')
    build = base.read(build_root / 'v2-build-b/build-receipt.json')
    binary = Path(build['binary']).resolve(strict=True)
    if build['binary_sha256'] != receipt['binary_sha256']:
        raise ValueError('scout binary differs from the parity-verified v2 build')
    verify_v2_build(build_root, binary)
    for ref in receipt['completed'].values():
        if base.sha(ref['result']) != ref['sha256']:
            raise ValueError('scout case result changed')
    for name, digest in {**receipt['artifacts'], **receipt['native_ledgers']}.items():
        if base.sha(name) != digest:
            raise ValueError('scout native evidence changed')
    if audit_dir is None:
        raise ValueError('fresh scout audit output is required')
    from tools import ach_hierarchical_grounding as grounding
    from tools import ach_multiwave_census as census
    from tools import ach_multiregime_strategy as panel
    from tools import analyze_strategy_v2_observations as probe
    manifest = Path(gate['manifest'])
    cases, _ = census.load_corpus(manifest)
    if set(cases) != set(receipt['completed']) or len(cases) != 8:
        raise ValueError('scout manifest and registered results differ')
    reservation_path = Path(gate['receipt']).parent / 'reservation.json'
    if base.sha(reservation_path) != receipt['reservation_sha256']:
        raise ValueError('scout reservation changed')
    reservation = base.read(reservation_path)
    if (reservation['manifest_sha256'] != gate['manifest_sha256'] or reservation['calls'] != 48
            or reservation['sealed_calls'] != 0 or set(reservation['cases']) != set(cases)
            or reservation['arms'] != list(scout.ARMS)):
        raise ValueError('scout reservation differs from the six-arm protocol')
    identity = base.export(base.initialize(0, 0, 'v2'))
    actors = {'baseline': None, 'identity': identity, **base.strategy_posture_preferences(identity)}
    rows, v1, v2 = [], [], []
    for name in sorted(cases):
        case = cases[name]
        result_path = Path(receipt['completed'][name]['result'])
        case_result = base.read(result_path)
        if case_result['case_id'] != name or set(case_result['arms']) != set(scout.ARMS):
            raise ValueError('scout result does not contain all six arms')
        matrix_path = result_path.parent / 'matrix' / 'matrix.json'
        contract_path = matrix_path.parent / 'qualification.json'
        ledger = matrix_path.parent / 'qualification.ledger.jsonl'
        native = case_result['native']
        contract, matrix = base.read(contract_path), base.read(matrix_path)[name]
        if (base.sha(contract_path) != native['qualification_sha256']
                or base.sha(ledger) != native['native_ledger_sha256']
                or receipt['native_ledgers'].get(str(ledger)) != base.sha(ledger)
                or native['native_calls'] != 6 or native['opening_sha256'] != receipt['binary_sha256']
                or contract['max_calls'] != 6 or contract['max_captures'] != 0
                or contract['matrix_sha256'] != base.sha(matrix_path) or set(matrix) != set(scout.ARMS)):
            raise ValueError('scout matrix contract does not bind the six games')
        identity_hash = 14695981039346656037
        for byte in contract_path.read_bytes():
            identity_hash = ((identity_hash ^ byte) * 1099511628211) & ((1 << 64) - 1)
        entries = [json.loads(line) for line in ledger.read_text(encoding='utf-8-sig').splitlines()]
        if (len(entries) != 6 or {entry['case'] for entry in entries} != {f'{name} [{a}]' for a in scout.ARMS}
                or any(entry.get('call') != index or entry.get('recorded_before_execution') is not True
                       or entry.get('stage') != 'C' or entry.get('max_ticks') != 18000
                       or entry.get('full_capture') is not False
                       or entry.get('qualification_identity') != f'fnv1a64:{identity_hash:016x}'
                       for index, entry in enumerate(entries, 1))):
            raise ValueError('scout native ledger does not preregister all six games')
        raw, reduced = {}, {}
        for arm in scout.ARMS:
            summary = case_result['arms'][arm]
            raw_path = Path(summary['result'])
            scenario_path = raw_path.parent.parent / 'scenario.json'
            scenario = base.read(scenario_path)
            expected = grounding.strategy_arm(case['scenario'], arm, (actors[arm], None))
            if scenario != expected or matrix[arm]['sha256'] != base.sha(scenario_path):
                raise ValueError('scout arm scenario does not match the preregistration')
            verify_native_snapshots(raw_path, matrix[arm]['sha256'], native['qualification_sha256'],
                                    case['meta']['map_sha256'], case['meta']['catalog_sha256'])
            folder = Path(audit_dir) / name / arm
            folder.mkdir(parents=True, exist_ok=False)
            verify_summary(summary, grounding.summarize(raw_path, scenario, folder))
            raw[arm] = base.read(raw_path)
            reduced[arm] = panel.native_arm(raw[arm], summary, require_policy=arm != 'baseline', policy=actors[arm])
        parity = identity_projection(raw['baseline']) == identity_projection(raw['identity'])
        parity = parity and case_result['arms']['identity']['strategy_overrides'] == 0 and all(
            case_result['arms']['baseline'][key] == case_result['arms']['identity'][key] for key in PARITY_FIELDS)
        rows.append({'case_id': name, 'regime': case['meta']['regime'], 'family': case['meta']['family'],
                     'identity_parity': parity, 'arms': reduced})
        side = next(side for side in raw['identity']['sides'] if side['side'] == 0)
        polls = [d['policy'] for d in side['macro_strategy']['decisions'] if d.get('policy')]
        if not any(2000 <= p['tick'] < 5500 and sum(p['mask']) > 1 for p in polls):
            raise ValueError('scout case has no early free observations')
        if not scout.early_regime_evidence(case['meta']['regime'], polls, raw['identity']):
            raise ValueError('scout lacks the required regime-specific early observation')
        common = {'regime': case['meta']['regime'], 'geometry': case['geometry']}
        v1.append({**common, 'inputs': probe.active_prefix_summary(polls, 25)})
        v2.append({**common, 'inputs': probe.active_prefix_summary([dict(p, inputs=p['inputs_v2']) for p in polls], 32)})
    if scout.oracle_gate(rows) != gate['oracle']:
        raise ValueError('scout oracle is inconsistent with recomputed native evidence')
    old, new = probe.classify_by_geometry(v1), probe.classify_by_geometry(v2)
    old_early = probe.classify_by_geometry([dict(row, inputs=row['inputs'][:25]) for row in v1])
    new_early = probe.classify_by_geometry([dict(row, inputs=row['inputs'][:32]) for row in v2])
    def passes(a, b):
        return any(b[k]['accuracy'] >= .75 and (b[k]['accuracy'] >= a[k]['accuracy'] or a[k]['accuracy'] >= .75)
                   for k in ('centroid', 'logistic'))
    if not passes(old, new) or not passes(old_early, new_early):
        raise ValueError('scout observations fail the preregistered classification gates')
    return cases


def require_v3_scout_pass(oracle, observed):
    """Reject a failed scout before any training is authorized."""
    if not oracle['passed'] or not observed['passed']:
        raise ValueError('recomputed v3 scout oracle or observability gate failed')


def audit_v3_scout_evidence(gate, audit_dir):
    """Recompute all v3 scout evidence for forensic review, including a NO-GO."""
    from tools import ach_hierarchical_grounding as grounding
    from tools import ach_multiwave_census as census
    from tools import ach_multiregime_strategy as panel
    from tools import strategy_v3_fit_primitives as v3
    from tools import strategy_v3_observability as observability
    from tools import strategy_v3_scout_gate as scout

    if gate.get('schema') != 'ach-strategy-v3-scout-gate-v1' or audit_dir is None:
        raise ValueError('a fresh v3 scout audit is required')
    for key in ('manifest', 'receipt'):
        if base.sha(gate[key]) != gate[key + '_sha256']:
            raise ValueError('v3 scout evidence changed')
    receipt = base.read(gate['receipt'])
    if (receipt['manifest_sha256'] != gate['manifest_sha256'] or receipt['scheduled'] != 56
            or receipt['registered'] != 56 or receipt['sealed_calls'] != 0
            or receipt['failed'] or len(receipt['completed']) != 8):
        raise ValueError('v3 scout native registration is incomplete')
    for name, digest in {**receipt['artifacts'], **receipt['native_ledgers']}.items():
        if base.sha(name) != digest:
            raise ValueError('v3 scout native evidence changed')
    manifest = Path(gate['manifest']); cases, pins = census.load_corpus(manifest)
    if set(cases) != set(receipt['completed']) or len(cases) != 8:
        raise ValueError('v3 scout manifest and registered cases differ')
    reservation_path = Path(gate['receipt']).parent / 'reservation.json'
    if base.sha(reservation_path) != receipt['reservation_sha256']:
        raise ValueError('v3 scout reservation changed')
    reservation = base.read(reservation_path)
    if (reservation['manifest_sha256'] != gate['manifest_sha256'] or reservation['calls'] != 56
            or reservation['sealed_calls'] != 0 or len(reservation['cases']) != 8
            or set(reservation['cases']) != set(cases)
            or reservation['arms'] != list(scout.ARMS)):
        raise ValueError('v3 scout reservation does not bind all seven arms')
    identity = v3.export(v3.initialize(0, 0))
    actors = {'baseline': None, 'identity': identity, **v3.fixed_preferences(identity)}
    rows, observations = [], []
    for name in sorted(cases):
        case = cases[name]; ref = receipt['completed'][name]
        if base.sha(ref['result']) != ref['sha256']:
            raise ValueError('v3 scout result changed')
        result_path = Path(ref['result']); result = base.read(result_path)
        if result['case_id'] != name or set(result['arms']) != set(scout.ARMS):
            raise ValueError('v3 scout case does not contain all seven arms')
        matrix_path = result_path.parent / 'matrix/matrix.json'
        contract_path = matrix_path.parent / 'qualification.json'
        ledger = matrix_path.parent / 'qualification.ledger.jsonl'
        native = result['native']; contract = base.read(contract_path); matrix = base.read(matrix_path)[name]
        if (base.sha(contract_path) != native['qualification_sha256']
                or base.sha(ledger) != native['native_ledger_sha256']
                or receipt['native_ledgers'].get(str(ledger)) != base.sha(ledger)
                or native['native_calls'] != 7 or native['opening_sha256'] != receipt['binary_sha256']
                or contract['max_calls'] != 7 or contract['max_captures'] != 0
                or contract['matrix_sha256'] != base.sha(matrix_path) or set(matrix) != set(scout.ARMS)):
            raise ValueError('v3 scout matrix contract does not bind seven games')
        identity_hash = 14695981039346656037
        for byte in contract_path.read_bytes():
            identity_hash = ((identity_hash ^ byte) * 1099511628211) & ((1 << 64) - 1)
        entries = [json.loads(line) for line in ledger.read_text(encoding='utf-8-sig').splitlines()]
        if (len(entries) != 7 or {entry['case'] for entry in entries} != {f'{name} [{a}]' for a in scout.ARMS}
                or any(entry.get('call') != index or entry.get('recorded_before_execution') is not True
                       or entry.get('stage') != 'C' or entry.get('max_ticks') != 18000
                       or entry.get('full_capture') is not False
                       or entry.get('qualification_identity') != f'fnv1a64:{identity_hash:016x}'
                       for index, entry in enumerate(entries, 1))):
            raise ValueError('v3 scout ledger does not preregister seven games')
        raw, reduced = {}, {}
        for arm in scout.ARMS:
            summary = result['arms'][arm]; raw_path = Path(summary['result'])
            scenario_path = raw_path.parent.parent / 'scenario.json'; scenario = base.read(scenario_path)
            if any(receipt['artifacts'].get(str(path)) != base.sha(path) for path in (raw_path, scenario_path)):
                raise ValueError('v3 scout arm is not bound to its native receipt')
            expected = grounding.strategy_arm(case['scenario'], arm, (actors[arm], None))
            if scenario != expected or matrix[arm]['sha256'] != base.sha(scenario_path):
                raise ValueError('v3 scout arm differs from its registered scenario')
            verify_native_snapshots(raw_path, matrix[arm]['sha256'], native['qualification_sha256'],
                                    case['meta']['map_sha256'], case['meta']['catalog_sha256'])
            folder = Path(audit_dir) / name / arm; folder.mkdir(parents=True, exist_ok=False)
            verify_summary(summary, grounding.summarize(raw_path, scenario, folder))
            raw[arm] = base.read(raw_path)
            reduced[arm] = panel.native_arm(raw[arm], summary, require_policy=arm != 'baseline',
                                            policy=actors[arm], require_verified=True)
        parity = (identity_projection(raw['baseline']) == identity_projection(raw['identity'])
                  and result['arms']['identity']['strategy_overrides'] == 0
                  and all(result['arms']['baseline'][key] == result['arms']['identity'][key]
                          for key in PARITY_FIELDS))
        rows.append({'case_id': name, 'regime': case['meta']['regime'], 'family': case['meta']['family'],
                     'identity_parity': parity, 'arms': reduced})
        side = next(side for side in raw['identity']['sides'] if side['side'] == 0)
        observations.append({'case_id': name, 'regime': case['meta']['regime'], 'geometry': case['geometry'],
                             'polls': [decision['policy'] for decision in side['macro_strategy']['decisions']
                                       if decision.get('policy')]})
    census.verify_pins(pins)
    oracle = scout.oracle_gate(rows); observed = observability.evaluate(observations)
    if oracle != gate['oracle'] or observed != gate['observability']:
        raise ValueError('v3 scout gate differs from recomputed native evidence')
    return cases, oracle, observed


def audit_v3_scout_gate(gate, audit_dir):
    """Require a passing, fully recomputed scout before authorizing training."""
    cases, oracle, observed = audit_v3_scout_evidence(gate, audit_dir)
    require_v3_scout_pass(oracle, observed)
    return cases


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
    registered_arms = reservation.get('arms')
    arms = ((*ARM_NAMES_V3, 'identity') if registered_arms == list(ARM_NAMES_V3) + ['identity']
            else (*ARM_NAMES_V2, 'identity') if registered_arms == list(ARM_NAMES_V2) + ['identity']
            else (*ARM_NAMES, 'identity'))
    calls = len(cases) * len(arms)
    if (len(cases) != 16 or len(set(cases)) != 16
            or reservation.get('schema') != 'ach-strategy-unfiltered-reservation-v1'
            or receipt.get('schema') != 'ach-strategy-unfiltered-native-v1'
            or reservation.get('manifest_sha256') != manifest_hash
            or receipt.get('manifest_sha256') != manifest_hash
            or sorted(reservation.get('cases', ())) != sorted(cases)
            or reservation.get('arms') != list(arms)
            or set(receipt.get('completed', {})) != set(cases)
            or receipt.get('failed') != {} or receipt.get('scheduled') != calls
            or receipt.get('registered') != calls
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


def bind_scenarios(raw_arms, scenarios, source_scenario, map_path, catalog_path, arm_names=ARM_NAMES):
    """Bind each native arm to the same preregistered scenario and asset paths."""
    expected = deepcopy(source_scenario)
    expected['map_path'] = str(map_path); expected['catalog_path'] = str(catalog_path)
    expected.setdefault('operations_policy_per_side', [None, None])
    base_name = expected.pop('name')
    expected['macro_strategy_per_side'][0].pop('posture_policy', None)
    models = {}
    for name in (*arm_names, 'identity'):
        scenario = deepcopy(scenarios[name]); raw = raw_arms[name]
        if scenario.pop('name') != f'{base_name} [{name}]' or raw['name'] != f'{base_name} [{name}]':
            raise ValueError('native arm name differs from registered case')
        if raw['seed'] != expected['seed']:
            raise ValueError('native arm seed differs from registered case')
        model = scenario['macro_strategy_per_side'][0].pop('posture_policy', None)
        if model is not None and model.get('feature_schema') == 'ach-strategy-policy-v3':
            if scenario['macro_strategy_per_side'][0].pop('doctrine_actuation', None) is not True:
                raise ValueError('v3 actor lacks doctrine actuation')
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
    if feature_schema not in ('ach-strategy-policy-v1', 'ach-strategy-policy-v2', 'ach-strategy-policy-v3'):
        raise ValueError('unsupported identity schema')
    schema = feature_schema[-2:]
    if schema == 'v3':
        from tools import strategy_v3_fit_primitives as v3
        identity = v3.export(v3.initialize(0, 0))
        expected = v3.fixed_preferences(identity)
        arm_names = ARM_NAMES_V3
    else:
        identity = base.export(base.initialize(0, 0, schema))
        expected = base.strategy_posture_preferences(identity)
        arm_names = ARM_NAMES_V2 if 'recover_energy' in summaries else ARM_NAMES
    if models['identity'] != identity or any(models[name] != expected[name] for name in arm_names[1:]):
        raise ValueError('unexpected identity or fixed-posture checkpoint')
    for name in (*arm_names, 'identity'):
        if not integrity(raw_arms[name], summaries[name], require_policy=name != 'baseline',
                         policy=models.get(name), **({'require_verified': True} if schema == 'v3' else {})):
            raise ValueError('invalid native arm: ' + name)
    baseline, control = summaries['baseline'], summaries['identity']
    if any(baseline[field] != control[field] for field in PARITY_FIELDS) or control['strategy_overrides'] != 0:
        raise ValueError('identity summary does not reproduce baseline')
    side = lambda raw: next(item for item in raw['sides'] if item['side'] == 0)
    trace = lambda raw: side(raw)['capability_supply']['observed_delivery']['source_trace']
    if (trace(raw_arms['baseline']) != trace(raw_arms['identity']) or
            identity_projection(raw_arms['baseline']) != identity_projection(raw_arms['identity'])):
        raise ValueError('identity native state differs from baseline')
    scores = [summaries[name]['score'] for name in arm_names]
    examples = []
    for decision in side(raw_arms['identity'])['macro_strategy']['decisions']:
        poll = decision.get('policy')
        if not poll or sum(poll['mask']) < 2:
            continue
        baseline_action = poll['baseline']
        anchors = ([poll['inputs_v3'][i] for i in (21, 22, 23, 36, 24)]
                   if schema == 'v3' else poll['inputs'][21:25])
        if (poll['action'] != baseline_action or anchors !=
                [int(i == baseline_action) for i in range(5 if schema == 'v3' else 4)]
                or poll.get('applies_doctrine', False)):
            raise ValueError('identity poll does not follow the scripted action')
        examples.append((poll['inputs_v3'] if schema == 'v3' else
                         poll['inputs_v2'] if schema == 'v2' else poll['inputs'], poll['mask'], scores))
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
    arm_names = (ARM_NAMES_V3 if reservation['arms'] == list(ARM_NAMES_V3) + ['identity']
                 else ARM_NAMES_V2 if reservation['arms'] == list(ARM_NAMES_V2) + ['identity'] else ARM_NAMES)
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
    expected_calls = {f"{case['case_id']} [{arm}]" for case in cases for arm in (*arm_names, 'identity')}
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
                or result['native']['native_calls'] != len(arm_names) + 1
                or result['native']['native_ledger_sha256'] != ledger_by_case[case['case_id']]):
            raise ValueError('native case provenance mismatch')
        matrix_dir = result_path.parent / 'matrix'; qualification = matrix_dir / 'qualification.json'
        if base.sha(qualification) != result['native']['qualification_sha256']:
            raise ValueError('qualification contract hash mismatch')
        contract = base.read(qualification); matrix_path = matrix_dir / 'matrix.json'
        if (contract['schema_version'] != 2 or contract['max_calls'] != len(arm_names) + 1 or contract['max_captures'] != 0
                or contract['opening_sha256'] != receipt['binary_sha256']
                or contract['matrix_sha256'] != base.sha(matrix_path)):
            raise ValueError('native matrix hash mismatch')
        matrix = base.read(matrix_path)[case['case_id']]
        if set(matrix) != set((*arm_names, 'identity')):
            raise ValueError('native matrix does not contain the complete case')
        if set(result['arms']) != set((*arm_names, 'identity')):
            raise ValueError('native result does not contain all matched arms')
        raws, scenarios = {}, {}
        for arm in (*arm_names, 'identity'):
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
        models = bind_scenarios(raws, scenarios, base.read(assets['scenario']), assets['map'], assets['catalog'], arm_names)
        rows.append((case, matched_examples(raws, result['arms'], models)))
    return rows, pins


def fit_v3_rows(rows, seed, max_epochs, patience, interval=10,
                l2_values=(.001, .01, .05, .2), learning_rates=(.01, .03)):
    """Fit the single grouped-CV winner from already audited training rows.

    The caller must establish the scout and panel preregistration gates first;
    this numerical helper neither opens panels nor authorizes their use.
    """
    from collections import Counter
    from tools import strategy_v3_fit_primitives as v3
    from tools.strategy_v3_scout_gate import REGIMES
    if (len(rows) != 16 or len({case['case_id'] for case, _ in rows}) != 16
            or len({case['geometry'] for case, _ in rows}) != 16
            or len({case['seed'] for case, _ in rows}) != 16
            or Counter(case['regime'] for case, _ in rows) != Counter({r: 4 for r in REGIMES})
            or any(case['split'] != 'training' for case, _ in rows)):
        raise ValueError('v3 fitting requires the complete balanced training panel')
    selection = v3.select_architecture(rows, seed, max_epochs, patience, interval,
                                       l2_values, learning_rates)
    return selection, v3.fit_selected(rows, selection, seed)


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
    if (x.shape not in ((n, 25), (n, 32)) or mask.shape != (n, 4) or scores.shape not in ((n, 4), (n, 5))
            or weight.shape != (n,) or not np.isfinite(x).all() or not np.isfinite(scores).all()
            or not np.isfinite(weight).all() or np.any(weight < 0)
            or not np.all((x[:, 21:25] == 0) | (x[:, 21:25] == 1))
            or not np.all(x[:, 21:25].sum(axis=1) == 1)):
        raise ValueError('invalid matched observations')
    actions = np.column_stack((np.argmax(x[:, 21:25], axis=1), np.tile(np.arange(scores.shape[1]-1), (n, 1))))
    if mask.dtype != np.bool_ or not np.all(mask[np.arange(n), actions[:, 0]]):
        raise ValueError('baseline action must be legal in a boolean mask')
    rows, left, right, margins = [], [], [], []
    for a in range(scores.shape[1]):
        for b in range(a + 1, scores.shape[1]):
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
        hidden, remainder = divmod(len(model)-4, width+4)
        if remainder or hidden not in (8, 16, 32):
            raise ValueError('invalid hidden model dimensions')
        w = model[:hidden*width].reshape(hidden, width); v = model[hidden*width:].reshape(4, hidden+1)
        h = np.tanh(a @ w.T); ha = np.column_stack((np.ones(len(x)), h))
        gradient = np.concatenate(((((dz @ v[:, 1:]) * (1 - h * h)).T @ a).ravel(), (dz.T @ ha).ravel()))
    return float(loss), gradient


def loss(model, data):
    return loss_gradient(model, data)[0]


def gradient(model, initial, data, l2):
    grad = loss_gradient(model, data)[1] + l2 * (model - initial)
    feature_count = data['x'].shape[1]
    width = feature_count + 1
    hidden = 0 if len(model) == 4 * width else (len(model) - 4) // (width + 4)
    grad[current_indices(hidden, feature_count)] = 0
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
            raise ValueError('v2 training requires a passed registered scout gate')
        scout_gate = base.read(args.v2_probe)
    out.mkdir(parents=True)
    scout_cases = validate_scout_gate(scout_gate, out / 'scout-audit') if args.schema == 'v2' else {}
    rows, hashes = load_cases(args.manifest, args.receipt, audit_dir=out / 'audit')
    expected_features = 25 if args.schema == 'v1' else 32
    if any(len(example[0]) != expected_features for _, examples in rows for example in examples):
        raise ValueError('native identity observations do not match the requested schema')
    if args.schema == 'v2' and any(len(example[2]) != 5 for _, examples in rows for example in examples):
        raise ValueError('v2 training requires all five matched action arms, including recovery')
    if args.schema == 'v2' and ({case['geometry'] for case, _ in rows} & {c['geometry'] for c in scout_cases.values()}
            or {case['seed'] for case, _ in rows} & {c['meta']['seed'] for c in scout_cases.values()}):
        raise ValueError('training and scout geometry or seeds overlap')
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
    for hidden in ((0, 16, 32) if args.schema == 'v2' else (0, 8)):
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
