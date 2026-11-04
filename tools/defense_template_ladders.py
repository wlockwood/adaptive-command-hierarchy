"""Finite attack-capacity studies. Each trial starts a fresh native world."""
from __future__ import annotations

import copy
import hashlib
import json
import math
from pathlib import Path

from defense_templates import (ROOT, NativeRunner, installed_cost, request_for, score_result,
                               select_candidates, sha256, validate_catalog, write_json)

ARCHETYPES = {
    'raiders': ['armpw'],
    'assault': ['armstump'],
    'artillery': ['armart'],
    'mixed': ['armpw', 'armrock'],
}


def _integer(value, low, high):
    return isinstance(value, int) and not isinstance(value, bool) and low <= value <= high


def _finite(value, low=0):
    return isinstance(value, (int, float)) and not isinstance(value, bool) and math.isfinite(value) and value >= low


def build_force(case, packet, count, *, row_spacing=96):
    """Repeat an ordered packet in nested spawn slots, adding rows behind the case.

    Original slots and facing are retained. Rows translate away from the public
    goal; native placement/terrain validation is authoritative, with no fallback.
    """
    if (not packet or not all(isinstance(n, str) and n for n in packet)
            or not _integer(count, 1, 128) or len(packet) * count > 128
            or not _finite(row_spacing, 32)):
        raise ValueError('require a nonempty packet, 1..128 attackers and finite row spacing >=32')
    slots = case.get('attackers', [])
    if not slots:
        raise ValueError('case must supply its initial spawn row')
    points = [p['position'] for p in slots]
    goal = case['attack_goal']
    if any(len(p) != 2 or not all(_finite(v, -1e9) for v in p) for p in points + [goal]):
        raise ValueError('finite two-dimensional spawn positions and goal required')
    center = [sum(p[i] for p in points) / len(points) for i in range(2)]
    delta = [goal[i] - center[i] for i in range(2)]
    length = math.hypot(*delta)
    if length < 1:
        raise ValueError('spawn row must be away from attack goal')
    force = []
    for index, name in enumerate(packet * count):
        row, slot = divmod(index, len(slots))
        placement = copy.deepcopy(slots[slot])
        placement['definition'] = name
        placement['position'] = [round(points[slot][i] - row * row_spacing * (delta[i] / length), 6)
                                 for i in range(2)]
        if not all(_finite(v, -1e300) for v in placement['position']):
            raise ValueError('derived spawn position is not finite or bounded')
        force.append(placement)
    return force


def attack_cost(force, catalog, energy_to_metal):
    if not _finite(energy_to_metal):
        raise ValueError('energy conversion must be finite and nonnegative')
    for placement in force:
        unit = catalog['unit_catalog'].get(placement['definition'])
        if unit is None or not all(_finite(unit.get(k)) for k in ('metal_cost', 'energy_cost', 'build_time')):
            raise ValueError('attack units require finite nonnegative source costs')
    cost = installed_cost(force, catalog)
    if cost['metal'] <= 0:
        raise ValueError('attack packets must have positive metal cost')
    cost['metal_equivalent'] = cost['metal'] + energy_to_metal * cost['energy']
    if not all(_finite(v) for v in cost.values()):
        raise ValueError('derived attack cost is not finite')
    return cost


def mission_passed(result, case):
    """Mission survival is separate from economic fitness and defense survival."""
    if case['mission'] == 'deny_region':
        entries = result.get('breakthroughs')
        if not _integer(entries, 0, 128):
            raise ValueError('native result lacks a valid region entry count')
        return entries == 0
    if case['mission'] != 'protect_extractors':
        raise ValueError('unknown mission')
    extractors = result.get('extractors', [])
    expected = case['protected_nodes']
    if (not expected or not isinstance(extractors, list) or len(extractors) != len(expected)
            or any(not isinstance(e, dict) for e in extractors)
            or {e.get('node_index') for e in extractors} != set(expected)
            or any(not isinstance(e.get('survived'), bool) for e in extractors)):
        raise ValueError('native result must report every protected extractor exactly once')
    return all(e['survived'] for e in extractors)


def classify_trial(record, control, case):
    def qualified(entry):
        result = entry.get('result')
        return entry.get('status') == 'ok' and isinstance(result, dict) and result.get('fitness_qualified') is True
    if not qualified(record):
        return 'unknown'
    try:
        passed = mission_passed(record['result'], case)
        if not passed:
            return 'broken'
        if not qualified(control):
            return 'unknown'
        challenged = not mission_passed(control['result'], case)
    except (ValueError, KeyError, TypeError):
        return 'unknown'
    return 'resisted' if challenged else 'unchallenged'


def summarize_ladder(waves):
    waves = copy.deepcopy(waves)
    for wave in waves:
        states = [t['outcome'] for t in wave['trials']]
        wave['outcome'] = ('broken' if 'broken' in states else
                           'resisted' if states and all(s == 'resisted' for s in states) else
                           'unchallenged' if states and all(s == 'unchallenged' for s in states) else 'unknown')
    resisted = [w for w in waves if w['outcome'] == 'resisted']
    broken = [w for w in waves if w['outcome'] == 'broken']
    key = lambda w: w['cost']['metal_equivalent']
    largest = max(resisted, key=key) if resisted else None
    cheapest = min(broken, key=key) if broken else None
    nonmonotonic = largest is not None and cheapest is not None and key(largest) > key(cheapest)
    status = ('nonmonotonic' if nonmonotonic else 'resisted_and_broken_observed' if largest and cheapest else
              'lower_bound_only' if largest else 'upper_bound_only' if cheapest else 'undetermined')
    # A single qualified failure establishes a break, but other unknown seeds
    # still make the study incomplete. Never hide them behind the aggregate.
    return dict(waves=waves, largest_resisted=largest, cheapest_breaking=cheapest,
                nonmonotonic=nonmonotonic, capacity_status=status,
                incomplete=any(t['outcome'] in ('unknown', 'unchallenged') or t.get('control_status', 'ok') != 'ok'
                               for w in waves for t in w['trials']),
                exact_breaking_point=False)


def _selected(items, ids, label):
    keys = [item['id'] for item in items]
    if len(set(keys)) != len(keys):
        raise ValueError(f'duplicate {label} identities')
    if ids is None:
        return items
    if not ids or len(set(ids)) != len(ids) or not set(ids).issubset(keys):
        raise ValueError(f'{label} IDs must be nonempty, unique and present in the manifest')
    return [item for item in items if item['id'] in ids]


def run_ladders(manifest_path, executable, output, *, archetypes=None, counts=(1, 2, 4, 8),
                case_ids=None, template_ids=None, seeds=None, max_cases=1, max_candidates=4,
                max_calls=64, energy_to_metal=1/60, region_value=100,
                denial_value_per_second=2, row_spacing=96, sample_stride=0, timeout=180):
    """Evaluate every configured force; never assume monotonicity or retry calls.

    Explicit selections may include development/held-out cases for fixed-template
    evaluation. This command does not select, tune, or promote a policy.
    """
    if not all(_integer(v, 1, 100000) for v in (max_calls, max_cases, max_candidates)):
        raise ValueError('call, case and candidate limits must be positive bounded integers')
    if (not counts or any(not _integer(n, 1, 128) for n in counts)
            or any(a >= b for a, b in zip(counts, counts[1:]))):
        raise ValueError('packet counts must be strictly increasing integers in [1,128]')
    if (not all(_finite(v) for v in (energy_to_metal, region_value, denial_value_per_second))
            or not _finite(timeout, 0.001) or not _finite(row_spacing, 32)
            or not _integer(sample_stride, 0, 18000)):
        raise ValueError('finite conversions, positive timeout, row spacing >=32 and valid sampling required')
    archetypes = list(ARCHETYPES) if archetypes is None else list(archetypes)
    if not archetypes or len(set(archetypes)) != len(archetypes) or not set(archetypes).issubset(ARCHETYPES):
        raise ValueError('attack archetypes must be nonempty, unique and known')
    if seeds is not None and (not seeds or len(set(seeds)) != len(seeds)
                              or any(not _integer(s, 0, 2**64 - 1) for s in seeds)):
        raise ValueError('seeds must be unique unsigned 64-bit integers')
    manifest_path = Path(manifest_path).resolve()
    manifest_bytes = manifest_path.read_bytes()
    manifest = json.loads(manifest_bytes)
    catalog_path = Path(manifest['catalog_path'])
    if not catalog_path.is_absolute():
        catalog_path = manifest_path.parent / catalog_path
    catalog_bytes = catalog_path.read_bytes()
    if hashlib.sha256(catalog_bytes).hexdigest() != manifest['catalog_sha256']:
        raise ValueError('catalog hash differs from prepared inputs')
    catalog = validate_catalog(json.loads(catalog_bytes))
    cases = _selected(manifest['cases'], case_ids, 'case')
    cases = cases if case_ids is not None else [c for c in cases if c['split'] == 'train'][:max_cases]
    chosen = _selected(manifest['templates'], template_ids, 'template')
    chosen = chosen if template_ids is not None else select_candidates(chosen, max_candidates, catalog)
    # The zero-defense candidate is the shared control, never a duplicate trial.
    no_defense = next((t for t in manifest['templates'] if t['id'] == 'no-defense'), None)
    chosen = [t for t in chosen if t['id'] != 'no-defense']
    if not cases or not chosen or no_defense is None or no_defense['composition'] or no_defense['wall_count']:
        raise ValueError('require cases, at least one defense and an empty no-defense control')
    case_seeds = {}
    forces = {}
    map_bytes = {}
    for ci, case in enumerate(cases):
        selected_seeds = list(case['seeds'] if seeds is None else seeds)
        if (not selected_seeds or len(set(selected_seeds)) != len(selected_seeds)
                or any(not _integer(s, 0, 2**64 - 1) for s in selected_seeds)):
            raise ValueError('each case requires unique unsigned 64-bit seeds')
        case_seeds[ci] = selected_seeds
        name = case['map']
        if Path(name).name != name or name in ('.', '..'):
            raise ValueError('map filenames must be local to the manifest maps directory')
        if name not in map_bytes:
            map_bytes[name] = (manifest_path.parent / 'maps' / name).read_bytes()
        if hashlib.sha256(map_bytes[name]).hexdigest() != manifest['map_sha256'][name]:
            raise ValueError(f'map hash changed: {name}')
        if (not _integer(case['max_ticks'], 1, 18000)
                or sample_stride and case['max_ticks'] // sample_stride > 2000):
            raise ValueError('finite native horizon and at most 2000 trajectory intervals required')
        # Validate the mission even before creating a run directory.
        if case['mission'] not in ('protect_extractors', 'deny_region'):
            raise ValueError('unknown mission')
        for ai, archetype in enumerate(archetypes):
            for wi, count in enumerate(counts):
                force = build_force(case, ARCHETYPES[archetype], count, row_spacing=row_spacing)
                cost = attack_cost(force, catalog, energy_to_metal)
                for template in chosen:
                    defenders = request_for(case, template, manifest_path.parent, catalog_path, catalog,
                                            selected_seeds[0])['defenders']
                    if len(force) + len(defenders) + len(case['protected_nodes']) > 128:
                        raise ValueError('requested force, defenses and extractors exceed native 128-entity limit')
                forces[ci, ai, wi] = (force, cost)
    planned = sum(len(ss) for ss in case_seeds.values()) * len(archetypes) * len(counts) * (1 + len(chosen))
    if planned > max_calls:
        raise ValueError(f'planned upper bound {planned} calls exceeds max_calls={max_calls}; reduce selection explicitly')
    command = list(executable) if isinstance(executable, (list, tuple)) else [str(executable)]
    executable_path = Path(command[0]).resolve()
    executable_hash = sha256(executable_path)
    runner = NativeRunner(command, output, max_calls, timeout)
    snapshot = runner.output / 'inputs'
    write_json(snapshot / 'selection.json', dict(case_ids=[c['id'] for c in cases], templates=chosen))
    (snapshot / 'manifest.json').write_bytes(manifest_bytes)
    (snapshot / 'catalog.json').write_bytes(catalog_bytes)
    (snapshot / 'maps').mkdir()
    for name in sorted({c['map'] for c in cases}):
        (snapshot / 'maps' / name).write_bytes(map_bytes[name])
    weights = dict(energy_to_metal=energy_to_metal, region_value=region_value,
                   denial_value_per_second=denial_value_per_second)
    receipt = dict(schema_version=1, mode='independent_attack_ladders',
                   reset_policy='fresh_native_world_per_trial', max_calls=max_calls,
                   planned_upper_bound=planned, counts=list(counts), archetypes={a: ARCHETYPES[a] for a in archetypes},
                   row_spacing=row_spacing, seeds={cases[i]['id']: ss for i, ss in case_seeds.items()},
                   command=[str(v) for v in command], executable=str(executable_path), executable_sha256=executable_hash,
                   manifest_sha256=hashlib.sha256(manifest_bytes).hexdigest(),
                   catalog_sha256=hashlib.sha256(catalog_bytes).hexdigest(),
                   map_sha256={n: sha256(snapshot / 'maps' / n) for n in {c['map'] for c in cases}},
                   source_sha256={str(p.relative_to(ROOT)): sha256(p) for p in
                                  [Path(__file__), ROOT / 'tools/defense_templates.py',
                                   ROOT / 'tools/evaluate-defense-ladders.py']},
                   templates=chosen, weights=weights, sample_stride=sample_stride, timeout=timeout,
                   mission_rule='all_requested_extractors_survive_or_zero_unique_region_entries',
                   qualification_rule='qualified_failure_establishes_break; qualified_pair_for_fitness; failing_control_for_resistance',
                   limit='Observed finite-horizon evidence for declared packets, seeds, terrain and attacker policy only.')
    write_json(runner.output / 'receipt.json', receipt)
    records, ladders = [], []

    def evaluate(case, template, seed, label, metadata):
        request = request_for(case, template, snapshot, snapshot / 'catalog.json', catalog, seed, sample_stride)
        record = runner.evaluate(request, label)
        if record['status'] == 'ok':
            result = record['result']
            try:
                if ((result.get('case_id'), result.get('seed'), result.get('ticks')) !=
                        (request['case_id'], seed, request['max_ticks']) or result.get('fitness_qualified') is not True):
                    raise ValueError('native output identity, horizon or qualification mismatch')
                record['mission_passed'] = mission_passed(result, case)
            except (ValueError, TypeError, KeyError) as exc:
                record.update(status='unqualified', reason=str(exc))
        record.update(metadata)
        records.append(record)
        return record

    for ci, original in enumerate(cases):
        for ai, archetype in enumerate(archetypes):
            waves = {t['id']: [] for t in chosen}
            for wi, count in enumerate(counts):
                force, cost = forces[ci, ai, wi]
                case = dict(original, id=f'{original["id"]}:{archetype}:{count}', attackers=force)
                points = {t['id']: dict(packet_count=count, unit_count=len(force), cost=cost, trials=[]) for t in chosen}
                for seed in case_seeds[ci]:
                    prefix = f'c{ci:02}-a{ai:02}-w{wi:02}-s{seed}'
                    common = dict(case_id=original['id'], split=original['split'], archetype=archetype,
                                  packet_count=count, seed=seed, attack_cost=cost)
                    control = evaluate(case, no_defense, seed, prefix + '-control',
                                       dict(common, template_id='no-defense', role='control'))
                    write_json(runner.output / f'{prefix}-control.trial.json', control)
                    for ti, template in enumerate(chosen):
                        record = evaluate(case, template, seed, f'{prefix}-t{ti:02}',
                                          dict(common, template_id=template['id'], role='defense'))
                        outcome = classify_trial(record, control, case)
                        if record['status'] == control['status'] == 'ok':
                            try:
                                fitness = score_result(record['result'], control['result'], case['mission'], weights)
                                if not all(_finite(v, -1e300) for v in fitness.values()):
                                    raise ValueError('nonfinite fitness components')
                                record['fitness'] = fitness
                            except (ValueError, TypeError, KeyError) as exc:
                                record['fitness_unavailable_reason'] = f'invalid native scorecard: {exc}'
                        else:
                            record['fitness_unavailable_reason'] = 'paired native trial/control is failed or unqualified'
                        record['outcome'] = outcome
                        write_json(runner.output / f'{prefix}-t{ti:02}.trial.json', record)
                        trial = dict(seed=seed, outcome=outcome, evaluation_label=record['label'],
                                     control_label=control['label'], status=record['status'],
                                     control_status=control['status'], mission_passed=record.get('mission_passed'),
                                     control_mission_passed=control.get('mission_passed'), fitness=record.get('fitness'))
                        points[template['id']]['trials'].append(trial)
                for template in chosen:
                    waves[template['id']].append(points[template['id']])
            for template in chosen:
                ladder = dict(case_id=original['id'], split=original['split'], mission=original['mission'],
                              archetype=archetype, packet=ARCHETYPES[archetype], template_id=template['id'],
                              defense_cost=installed_cost(request_for(original, template, snapshot,
                                  snapshot / 'catalog.json', catalog, case_seeds[ci][0])['defenders'], catalog),
                              seeds=case_seeds[ci], max_ticks=original['max_ticks'],
                              **summarize_ladder(waves[template['id']]))
                ladders.append(ladder)
    summary = dict(schema_version=1, native_calls=runner.calls, max_calls=max_calls, planned_upper_bound=planned,
                   reset_policy=receipt['reset_policy'], ladders=ladders, records=records,
                   status_counts={s: sum(r['status'] == s for r in records) for s in ('ok', 'failed', 'unqualified')},
                   conclusion=receipt['limit'], exact_breaking_point=False)
    write_json(runner.output / 'summary.json', summary)
    artifacts = {str(p.relative_to(runner.output)): sha256(p) for p in sorted(runner.output.rglob('*')) if p.is_file()}
    write_json(runner.output / 'artifacts.sha256.json', artifacts)
    print(json.dumps(dict(native_calls=runner.calls, status_counts=summary['status_counts'],
                          ladders=[{k: l[k] for k in ('case_id', 'template_id', 'archetype', 'capacity_status')}
                                   for l in ladders]), indent=2), flush=True)
    return summary
