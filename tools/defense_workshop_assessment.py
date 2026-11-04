"""Pure, conservative outpost observations; no opponent utility is inferred.

Native simulation time is 30 ticks/second. Frame absence establishes a bounded
death observation only after the entity appeared in the complete initial roster.
"""
from __future__ import annotations

import copy
import hashlib
import json
import math


GOALS = ('deny_25', 'deny_50', 'destroy_extractors', 'foothold')
METHOD_ID = 'outpost-v1-goal-confirmation-losses'
LOSS_BASIS = 'sampled losses by first goal confirmation; upper bound used'
CONTEXT_KEYS = ('case_id', 'mission', 'protected_nodes', 'region', 'map_sha256',
                'catalog_sha256', 'executable_sha256', 'seed', 'threat',
                'max_ticks', 'approaches', 'occupation_seconds')
LIMITATIONS = [
    'Opponent willingness to pay is unknown; profiles are explicit assumptions, not beliefs or deterrence probabilities.',
    'Frontiers contain qualified observed attacks, not exact thresholds or optimal attacker behavior.',
    'Destruction times are sampled bounds; productive_seconds is not a death timestamp.',
    'Foothold is a sampled clearing-and-hold proxy, not continuous occupancy, rebuilding, counterattack survival or ownership transfer.',
    'Mobilized resource-seconds approximate sampled living force exposure; surviving commitment is not expenditure.',
    'Frontiers and profiles use sampled losses by goal confirmation; exact native final-horizon losses remain separate.',
    'The committed attack controller does not model objective-triggered withdrawal; later losses are not charged to earlier goal confirmation.',
    'No aggregate winner is inferred across differing sampled force coverage.'
]


def _finite(value):
    try:
        return type(value) in (int, float) and math.isfinite(value) and value >= 0
    except OverflowError:
        return False


def _coordinate(value):
    try:
        return type(value) in (int, float) and math.isfinite(value)
    except OverflowError:
        return False


def _canonical(value):
    return json.dumps(value, sort_keys=True, separators=(',', ':'), allow_nan=False)


def _cost(value, *, work=False):
    keys = ('metal', 'energy', 'build_work') if work else ('metal', 'energy')
    if not isinstance(value, dict) or any(not _finite(value.get(k)) for k in keys):
        return None
    result = {k: float(value[k]) for k in keys}
    result['resource_value'] = result['metal'] + result['energy'] / 60
    return result


def _definition_cost(name, catalog):
    unit = catalog.get('unit_catalog', catalog).get(name, {})
    return _cost(unit.get('cost') or dict(metal=unit.get('metal_cost'),
        energy=unit.get('energy_cost'), build_work=unit.get('build_time')), work=True)


def _commitment(request, catalog):
    total = dict(metal=0., energy=0., build_work=0., resource_value=0.)
    for actor in request.get('attackers', []):
        cost = _definition_cost(actor.get('definition'), catalog)
        if cost is None:
            return None
        for key in total:
            total[key] += cost[key]
    return total


def _signature(request):
    # Exclude file locations, per-job case labels, percentage and defense layout.
    fields = ('attackers', 'seed', 'max_ticks', 'sample_stride', 'movement_class',
              'protected_nodes', 'extractor_definition', 'extractor_radius',
              'attack_goal', 'mission', 'energy_income', 'enhanced_attacker', 'campaign_attacker')
    value = {k: request[k] for k in fields if k in request}
    return hashlib.sha256(_canonical(value).encode('utf-8')).hexdigest()


def _raw(result):
    if not isinstance(result, dict):
        return {}, False
    if 'status' in result:
        raw = result.get('result')
        return raw if isinstance(raw, dict) else {}, result.get('status') == 'ok'
    return result, True


def _frames(result, request):
    """Only complete native-shaped frames enter timing/occupation analysis."""
    frames = result.get('frames')
    if not isinstance(frames, list) or not frames:
        return [], False
    previous = -1
    for frame in frames:
        if (not isinstance(frame, dict) or type(frame.get('tick')) is not int
                or frame['tick'] <= previous or frame['tick'] > result.get('ticks', -1)
                or not isinstance(frame.get('units'), list)):
            return [], False
        previous = frame['tick']
        ids = set()
        for unit in frame['units']:
            if (not isinstance(unit, dict) or unit.get('entity') is None or unit['entity'] in ids
                    or type(unit.get('side')) is not int or unit['side'] not in (0, 1, 255)
                    or not isinstance(unit.get('definition'), str)
                    or not _finite(unit.get('health')) or not isinstance(unit.get('position'), list)
                    or len(unit['position']) != 2
                    or any(not _coordinate(v) for v in unit['position'])):
                return [], False
            ids.add(unit['entity'])
    if frames[0]['tick'] != 0:
        return [], False
    return frames, True


def _alive(frame, entity):
    return any(u['entity'] == entity and u['health'] > 0 for u in frame['units'])


def _death_bounds(frames, entity, survived):
    if not frames or not _alive(frames[0], entity) or survived:
        return None
    previous = 0.
    for frame in frames[1:]:
        if not _alive(frame, entity):
            # A native active entity cannot respawn under the same ID.
            if any(_alive(later, entity) for later in frames if later['tick'] > frame['tick']):
                return None
            return dict(lower=previous, upper=frame['tick'] / 30.)
        previous = frame['tick'] / 30.
    return None


def _goal(status='unknown', bounds=None, reason=None):
    return dict(status=status, observed_success=status == 'success',
        time_seconds=bounds['upper'] if bounds else None, time_bounds=bounds, reason=reason)


def _attacker_costs(frames, request, catalog):
    """Bind full generational IDs to the actual initial attacker definitions."""
    if not frames:
        return None
    initial = [u for u in frames[0]['units'] if u['side'] == 1 and u['health'] > 0]
    requested = request.get('attackers', [])
    if (not initial or len(initial) != len(requested)
            or sorted(u['definition'] for u in initial) != sorted(u.get('definition', '') for u in requested)):
        return None
    costs = {u['entity']: _definition_cost(u['definition'], catalog) for u in initial}
    if not all(costs.values()):
        return None
    for entity in costs:
        absent = False
        for frame in frames:
            alive = _alive(frame, entity)
            if absent and alive:
                return None
            absent = absent or not alive
    return costs


def _goal_losses(goal, frames, attacker_costs):
    """Bound attrition at an objective between its two sampled time endpoints."""
    goal.update(loss_resource_value=None, loss_bounds=None, loss_basis=LOSS_BASIS)
    if goal['status'] != 'success' or attacker_costs is None or not goal['time_bounds']:
        return
    losses = {}
    for endpoint in ('lower', 'upper'):
        tick = goal['time_bounds'][endpoint] * 30.
        frame = next((f for f in frames if abs(f['tick'] - tick) < 1e-6), None)
        if frame is None:
            return
        losses[endpoint] = sum(cost['resource_value'] for entity, cost in attacker_costs.items()
                               if not _alive(frame, entity))
    if losses['lower'] > losses['upper']:
        return
    goal.update(loss_resource_value=losses['upper'], loss_bounds=losses)


def _threshold_time(extractors, fraction, initial):
    if initial <= 0:
        return None
    dead = [e for e in extractors if e['survived'] is False]
    if any(e['death_time_bounds'] is None for e in dead):
        return None
    def crossing(endpoint):
        amount = 0.
        for ex in sorted(dead, key=lambda e: e['death_time_bounds'][endpoint]):
            amount += ex['expected_metal_per_second']
            if amount + 1e-9 >= initial * fraction:
                return ex['death_time_bounds'][endpoint]
        return None
    lower, upper = crossing('lower'), crossing('upper')
    return dict(lower=lower, upper=upper) if lower is not None and upper is not None else None


def _foothold(request, result, catalog, frames, extractors, hold_seconds, qualified):
    details = dict(label='sampled foothold proxy', hold_seconds=hold_seconds,
                   sampled_hold_seconds=0., start_seconds=None, completion_seconds=None)
    region = request.get('region')
    if region is None and isinstance(request.get('mission'), dict):
        region = request['mission']
    if (not qualified or not extractors or not frames or not isinstance(region, dict)
            or not all(isinstance(region.get(k), list) and len(region[k]) == 2 for k in ('min', 'max'))):
        return _goal(reason='qualified targets, frames and study region are required'), details
    extractor_ids = {e['entity'] for e in extractors}
    initial = frames[0]['units']
    if (len(extractor_ids) != len(extractors)
            or not all(_alive(frames[0], entity) for entity in extractor_ids)):
        return _goal(reason='initial target actor evidence incomplete'), details
    if frames[-1]['tick'] == result.get('ticks') and any(
            _alive(frames[-1], e['entity']) != e['survived'] for e in extractors):
        return _goal(reason='sampled target state contradicts final survival evidence'), details
    defenses = [u for u in initial if u['side'] == 0 and u['entity'] not in extractor_ids]
    if len(defenses) != len(request.get('defenders', [])):
        return _goal(reason='initial placed defense roster incomplete'), details
    armed_ids = []
    for defense in defenses:
        unit = catalog.get('unit_catalog', catalog).get(defense['definition'], {})
        weapons = unit.get('simulation', {}).get('weapons', unit.get('weapons'))
        if not isinstance(weapons, list):
            return _goal(reason='placed defense weapon evidence missing'), details
        if weapons:
            armed_ids.append(defense['entity'])
    attacker_ids = {u['entity'] for u in initial if u['side'] == 1}
    if len(attacker_ids) != len(request.get('attackers', [])) or not attacker_ids:
        return _goal(reason='initial attacker roster incomplete'), details
    stride = request.get('sample_stride')
    if type(stride) is not int or stride < 1:
        return _goal(reason='native sample cadence unavailable'), details
    start = previous = None
    gap_seen = False
    for frame in frames:
        gap = previous is not None and frame['tick'] - previous > stride
        if gap:
            gap_seen = True
            start = None
        previous = frame['tick']
        cleared = all(not _alive(frame, entity) for entity in extractor_ids | set(armed_ids))
        occupying = any(u['entity'] in attacker_ids and u['health'] > 0 and
            all(region['min'][a] <= u['position'][a] <= region['max'][a] for a in (0, 1))
            for u in frame['units'])
        if not cleared or not occupying:
            start = None
            continue
        if start is None:
            start = frame['tick']
        duration = (frame['tick'] - start) / 30.
        details['sampled_hold_seconds'] = max(details['sampled_hold_seconds'], duration)
        if duration >= hold_seconds:
            details.update(start_seconds=start / 30., completion_seconds=frame['tick'] / 30.)
            return _goal('success', dict(lower=frame['tick'] / 30., upper=frame['tick'] / 30.)), details
    if gap_seen or frames[-1]['tick'] != result.get('ticks'):
        return _goal(reason='missing sample evidence interrupts hold coverage'), details
    if result.get('ticks', 0) < request.get('max_ticks', 0):
        return _goal(reason='evaluation ended before requested horizon'), details
    return _goal('not_observed', reason='no full sampled hold window observed within horizon'), details


def assess_trial(request, result, catalog, *, hold_seconds=10):
    """Assess a raw native report or runner record without changing caller data."""
    if not _finite(hold_seconds) or not 1 <= hold_seconds <= 60:
        raise ValueError('hold_seconds must be from 1 to 60')
    result, record_ok = _raw(result)
    reasons = []
    commitment = _commitment(request, catalog)
    lost = _cost(result.get('attacker_losses'))
    if not record_ok or result.get('fitness_qualified') is not True:
        reasons.append('native result missing, failed or unqualified')
    ticks = result.get('ticks')
    horizon = ticks / 30. if type(ticks) is int and ticks >= 0 else None
    if horizon is None:
        reasons.append('observed horizon missing')
    elif not _finite(request.get('max_ticks')) or ticks > request['max_ticks']:
        reasons.append('observed horizon exceeds or lacks requested horizon')
    for key in ('case_id', 'seed'):
        if key in result and result[key] != request.get(key):
            reasons.append(f'native result does not match request {key}')
    if commitment is None or lost is None or (commitment and lost and lost['resource_value'] > commitment['resource_value'] + 1e-6):
        reasons.append('force cost or loss evidence incomplete or inconsistent')
    qualified = not reasons
    frames, frame_ok = _frames(result, request)
    source_extractors = result.get('extractors', [])
    protected = request.get('protected_nodes', [])
    production_ok = (isinstance(source_extractors, list) and bool(protected)
        and len(source_extractors) == len(protected)
        and all(isinstance(e, dict) and e.get('node_index') in protected for e in source_extractors)
        and len({e.get('node_index') for e in source_extractors}) == len(protected))
    extractors = []
    for ex in source_extractors if isinstance(source_extractors, list) else []:
        if not isinstance(ex, dict):
            production_ok = False
            continue
        valid = (_finite(ex.get('expected_metal_per_second')) and _finite(ex.get('metal_generated'))
                 and type(ex.get('survived')) is bool and ex.get('entity') is not None)
        production_ok = production_ok and valid
        extractors.append(dict(node_index=ex.get('node_index'), entity=ex.get('entity'),
            expected_metal_per_second=ex.get('expected_metal_per_second'),
            metal_generated=ex.get('metal_generated'), survived=ex.get('survived'),
            death_time_bounds=_death_bounds(frames, ex.get('entity'), ex.get('survived')) if valid else None))
    initial = sum(e['expected_metal_per_second'] for e in extractors) if production_ok else None
    generated = sum(e['metal_generated'] for e in extractors) if production_ok else None
    lost_fraction = (sum(e['expected_metal_per_second'] for e in extractors if not e['survived']) / initial
                     if initial else None)
    denied = max(0., initial * horizon - generated) if initial is not None and horizon is not None else None
    if (generated is not None and horizon is not None
            and generated > initial * horizon + max(1e-5, initial * horizon * 1e-6)):
        production_ok = False
        denied = None
    goals, times = {}, {}
    for goal, fraction, key in (('deny_25', .25, '25'), ('deny_50', .5, '50'), ('destroy_extractors', 1., '100')):
        bounds = _threshold_time(extractors, fraction, initial) if production_ok else None
        if goal == 'destroy_extractors' and production_ok:
            # Zero-yield targets still have to be destroyed for this objective.
            all_dead = all(e['survived'] is False for e in extractors)
            deaths = [e['death_time_bounds'] for e in extractors]
            bounds = (dict(lower=max(b['lower'] for b in deaths), upper=max(b['upper'] for b in deaths))
                      if all_dead and all(deaths) else None)
            achieved = all_dead
        else:
            achieved = lost_fraction is not None and lost_fraction + 1e-9 >= fraction
        times[key] = bounds
        if not qualified or not production_ok or not initial:
            goals[goal] = _goal(reason='qualified complete production evidence required')
        elif achieved and bounds:
            goals[goal] = _goal('success', bounds)
        elif achieved:
            goals[goal] = _goal(reason='destruction observed but sampled time bounds unavailable')
        elif ticks < request.get('max_ticks', ticks):
            goals[goal] = _goal(reason='objective censored before requested horizon')
        else:
            goals[goal] = _goal('not_observed', reason='objective not observed within horizon')
    foothold_goal, foothold = _foothold(request, result, catalog, frames, extractors,
        hold_seconds, qualified and production_ok and frame_ok)
    goals['foothold'] = foothold_goal
    attacker_costs = _attacker_costs(frames, request, catalog)
    for goal in goals.values():
        _goal_losses(goal, frames, attacker_costs)
    exposure = None
    if attacker_costs is not None:
        lower = upper = 0.
        for left, right in zip(frames, frames[1:]):
            duration = (right['tick'] - left['tick']) / 30.
            a = sum(v['resource_value'] for entity, v in attacker_costs.items() if _alive(left, entity))
            b = sum(v['resource_value'] for entity, v in attacker_costs.items() if _alive(right, entity))
            lower += min(a, b) * duration
            upper += max(a, b) * duration
        exposure = dict(lower=lower, upper=upper, estimate=(lower + upper) / 2.,
                        sampled_through_seconds=frames[-1]['tick'] / 30.)
    return dict(qualified=qualified, reasons=reasons, attack_signature=_signature(request),
        horizon_seconds=horizon, force=dict(committed=commitment, lost=lost,
            surviving_resource_value=max(0., commitment['resource_value'] - lost['resource_value']) if commitment and lost else None,
            mobilized_resource_seconds=exposure),
        production=dict(qualified=qualified and production_ok, initial_metal_per_second=initial,
            final_lost_fraction=lost_fraction, metal_generated=generated, metal_denied=denied,
            extractors=extractors, destruction_times=times), goals=goals, foothold=foothold)


def assess_pair(request, result, control_result, catalog, *, hold_seconds=10):
    defended = assess_trial(request, result, catalog, hold_seconds=hold_seconds)
    bare_request = dict(request, defenders=[])
    bare = assess_trial(bare_request, control_result, catalog, hold_seconds=hold_seconds)
    paired = (defended['qualified'] and bare['qualified']
              and defended['production']['qualified'] and bare['production']['qualified']
              and defended['horizon_seconds'] == bare['horizon_seconds'])
    def source_production(metric):
        return sorted((e['node_index'], e['expected_metal_per_second']) for e in metric['production']['extractors'])
    paired = paired and source_production(defended) == source_production(bare)
    preserved = (defended['production']['metal_generated'] - bare['production']['metal_generated']) if paired else None
    return dict(defended=defended, bare=bare, incremental=dict(qualified=paired,
        metal_preserved=preserved, metal_denial_reduced=preserved,
        production_loss_fraction_reduced=(bare['production']['final_lost_fraction'] - defended['production']['final_lost_fraction'])
            if paired and bare['production']['final_lost_fraction'] is not None and defended['production']['final_lost_fraction'] is not None else None,
        reason=None if paired else 'paired qualified production evidence at matching observed horizon required'))


def _point(row, metric, goal):
    objective = metric.get('goals', {}).get(goal, {})
    force = metric.get('force', {})
    commitment = (force.get('committed') or {}).get('resource_value')
    loss = objective.get('loss_resource_value')
    time = objective.get('time_seconds')
    if (metric.get('qualified') is not True or objective.get('status') != 'success'
            or not all(_finite(v) for v in (commitment, loss, time))):
        return None
    return dict(trial_id=row.get('id', str(row.get('index'))), wave_index=row.get('index'),
        approach_id=row.get('approach_id', 'registered'), percent=row.get('percent'),
        attack_signature=metric.get('attack_signature'), committed_resource_value=commitment,
        loss_resource_value=loss, loss_bounds=objective.get('loss_bounds'), loss_basis=objective.get('loss_basis'),
        final_loss_resource_value=(force.get('lost') or {}).get('resource_value'),
        time_seconds=time, time_bounds=objective.get('time_bounds'))


def _frontier(points):
    keys = ('committed_resource_value', 'loss_resource_value', 'time_seconds')
    def dominates(left, right):
        return all(left[k] <= right[k] for k in keys) and any(left[k] < right[k] for k in keys)
    return [point for point in points if not any(dominates(other, point) for other in points)]


def build_assessment(trials, *, defense_cost, context):
    """Build frontiers independently for defended and bare qualified successes."""
    trials = copy.deepcopy(trials)
    coverage = dict(total=len(trials), defended_qualified=0, bare_qualified=0,
                    both_native_qualified=0, paired_qualified=0, unknown=0, skipped=0)
    goals = {goal: dict(defended=[], bare=[]) for goal in GOALS}
    all_points = {goal: dict(defended=[], bare=[]) for goal in GOALS}
    unknowns = {goal: dict(defended=0, bare=0) for goal in GOALS}
    for row in trials:
        pair = row.get('assessment') or {}
        metrics = {side: pair.get(side) or {} for side in ('defended', 'bare')}
        dq, bq = (metrics[s].get('qualified') is True for s in ('defended', 'bare'))
        coverage['defended_qualified'] += dq
        coverage['bare_qualified'] += bq
        coverage['both_native_qualified'] += dq and bq
        coverage['paired_qualified'] += dq and bq and (pair.get('incremental') or {}).get('qualified') is True
        coverage['unknown'] += not dq or not bq
        coverage['skipped'] += not any(metrics.values())
        for goal in GOALS:
            for side, metric in metrics.items():
                point = _point(row, metric, goal)
                if point:
                    all_points[goal][side].append(point)
                elif metric.get('goals', {}).get(goal, {}).get('status', 'unknown') != 'not_observed' or metric.get('qualified') is not True:
                    unknowns[goal][side] += 1
    for goal in GOALS:
        for side in ('defended', 'bare'):
            goals[goal][side] = _frontier(all_points[goal][side])
    coverage['goals'] = {goal: {side: dict(total=len(trials), successes=len(all_points[goal][side]),
        unknown=unknowns[goal][side], not_observed=len(trials)-len(all_points[goal][side])-unknowns[goal][side])
        for side in ('defended', 'bare')} for goal in GOALS}
    profiles = []
    for profile_id, label, goal, priority, tolerance in (
        ('cheap_harassment', 'Cheap harassment', 'deny_25', ('loss_resource_value','committed_resource_value','time_seconds'), .25),
        ('determined_denial', 'Determined denial', 'destroy_extractors', ('committed_resource_value','loss_resource_value','time_seconds'), 1.),
        ('resource_acquisition', 'Resource acquisition (sampled foothold proxy)', 'foothold', ('committed_resource_value','loss_resource_value','time_seconds'), 1.)):
        profile = dict(id=profile_id, label=label, goal=goal,
            assumptions=dict(priority=list(priority), max_loss_fraction=tolerance,
                             loss_basis=LOSS_BASIS,
                             interpretation='explicit attacker preference scenario; opponent willingness unknown'))
        for side in ('defended', 'bare'):
            points = all_points[goal][side]
            acceptable = [p for p in points if p['loss_resource_value'] <= tolerance * p['committed_resource_value'] + 1e-9]
            selected = min(acceptable, key=lambda p: tuple(p[k] for k in priority)) if acceptable else None
            profile[side] = dict(status='observed acceptable attack' if selected else 'no observed acceptable attack', selected=selected,
                coverage=dict(total=len(trials), successes=len(points), unknown=unknowns[goal][side], acceptable=len(acceptable)))
        profiles.append(profile)
    return dict(schema_version=1, format='ach.outpost_assessment', method_id=METHOD_ID, context=copy.deepcopy(context),
                defense_cost=copy.deepcopy(defense_cost), coverage=coverage, goals=goals,
                profiles=profiles, trials=trials, limitations=list(LIMITATIONS))


def _matched_rows(report):
    grouped = {}
    for row in report.get('trials', []):
        defended = (row.get('assessment') or {}).get('defended') or {}
        signature = defended.get('attack_signature')
        if signature:
            grouped.setdefault(signature, []).append(dict(trial_id=row.get('id', str(row.get('index'))),
                wave_index=row.get('index'), actual_cost=row.get('actual_cost'),
                qualified=defended.get('qualified'), defended=defended,
                incremental=(row.get('assessment') or {}).get('incremental')))
    return grouped


def _effect(current, reference):
    a, b = current['defended'], reference['defended']
    qualified = (a.get('qualified') is True and b.get('qualified') is True
                 and a.get('horizon_seconds') == b.get('horizon_seconds'))
    def delta(path, *, production=False):
        if not qualified or production and not (a.get('production', {}).get('qualified') and b.get('production', {}).get('qualified')):
            return None
        left, right = a, b
        for key in path:
            left = left.get(key) if isinstance(left, dict) else None
            right = right.get(key) if isinstance(right, dict) else None
        return left - right if _finite(left) and _finite(right) else None
    time_deltas, loss_deltas = {}, {}
    for goal in GOALS:
        ga, gb = a.get('goals', {}).get(goal, {}), b.get('goals', {}).get(goal, {})
        time_deltas[goal] = delta(('goals', goal, 'time_seconds')) if ga.get('status') == gb.get('status') == 'success' else None
        loss_deltas[goal] = delta(('goals', goal, 'loss_resource_value')) if ga.get('status') == gb.get('status') == 'success' else None
    return dict(qualified=qualified, current_trial_id=current['trial_id'], reference_trial_id=reference['trial_id'],
        attacker_loss_delta=delta(('force', 'lost', 'resource_value')),
        attacker_loss_basis='native final-horizon losses', goal_loss_deltas=loss_deltas,
        metal_generated_delta=delta(('production', 'metal_generated'), production=True),
        production_lost_fraction_delta=delta(('production', 'final_lost_fraction'), production=True),
        goal_time_deltas=time_deltas, delta_direction='current minus reference')


def compare_assessments(current, reference):
    """Compare bound contexts and expose matched observations, never a winner."""
    if not isinstance(current, dict) or not isinstance(reference, dict):
        raise ValueError('two assessment objects are required')
    reasons = []
    for label, report in (('current', current), ('reference', reference)):
        if report.get('schema_version') != 1 or report.get('format') != 'ach.outpost_assessment':
            reasons.append(f'{label} assessment format/schema_version incompatible')
        if report.get('method_id') != METHOD_ID:
            reasons.append(f'{label} loss method missing or incompatible; reassess raw results with {METHOD_ID}')
    a, b = current.get('context') or {}, reference.get('context') or {}
    for key in CONTEXT_KEYS:
        if key not in a or key not in b or a[key] is None or b[key] is None:
            reasons.append(f'missing required comparison context: {key}')
        elif _canonical(a[key]) != _canonical(b[key]):
            reasons.append(f'comparison context differs: {key}')
    if reasons:
        return dict(compatible=False, reasons=reasons, aggregate_winner=None)
    current_rows, reference_rows = _matched_rows(current), _matched_rows(reference)
    common = sorted(set(current_rows) & set(reference_rows))
    return dict(compatible=True, reasons=[], aggregate_winner=None,
        defense_cost=dict(current=current.get('defense_cost'), reference=reference.get('defense_cost')),
        frontiers=dict(current=current.get('goals'), reference=reference.get('goals')),
        matched_attacks=[dict(attack_signature=signature, current=current_rows[signature], reference=reference_rows[signature],
            effects=[_effect(left, right) for left in current_rows[signature] for right in reference_rows[signature]]) for signature in common],
        coverage=dict(matched=len(common), current_only=len(set(current_rows) - set(reference_rows)),
                      reference_only=len(set(reference_rows) - set(current_rows))),
        limitations=list(LIMITATIONS))
