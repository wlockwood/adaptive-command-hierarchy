"""Audit compact route evidence WITH native execution receipts (ACH-1220); proposes, never authorizes.

`terrain_route_readiness.audit` has always refused the receipt gate: compact `final_issued` proves core authorization
only. The Rust capture `ach_minibar::route_execution` (opt-in `run_policy_episode_with_route_execution`) now joins each
route selection to the native command sequence, the engine's answer and consecutive own poses. This adapter reads that
trace from each result row's `route_execution` and decides, per call, whether the receipts are real:

* the trace must be present for every non-`off` arm, use the pinned schema, carry no unknown keys and not be truncated;
* every compact selection must have exactly one execution row whose identity (selection, unit, owner, epoch, mission
  id and revision, navigator proposal, action, pin status) equals the selection and whose authorization equals
  `final_issued`;
* an order counts as natively accepted only on the engine's own accepted answer; rejected, pending, superseded and
  canceled orders are counted as not executed and never hidden;
* motion counts only consecutive-tick own poses after acceptance. A zero-displacement order is reported as such. A sample
  is not proof the complete route executed, and no cause (peer hold, block) is inferred.

It calls the unchanged readiness audit first and removes ONLY its unconditional "transport unavailable" blocker, and
only when every gate above holds. Every other readiness blocker (frozen build identity, outcomes, twins, ...) still
applies, so `eligible_for_headroom` can become true only when nothing else blocks. No subprocess, no native call, no
optimizer.
"""
from __future__ import annotations

import argparse
import json
import math
from pathlib import Path

import terrain_route_readiness as readiness

EXECUTION_SCHEMA = 'ach-route-execution-capture-v1'
TRANSPORT_BLOCKER = ('native execution ACK/application/observed movement transport unavailable; '
                     'final_issued is authorization only')
ROW_KEYS = {
    'side', 'selection_id', 'unit', 'selection_tick', 'mission_key', 'mission_id', 'mission_revision', 'owner',
    'epoch', 'refresh_index', 'applied_action', 'pin_status', 'navigator_proposal_id', 'proposed_waypoint',
    'authorization', 'native', 'fate', 'motion', 'duplicate_acks', 'conflicting_acks', 'late_acks',
}
TRACE_KEYS = {'schema', 'rows', 'row_limit', 'dropped_rows', 'selections_seen', 'unmatched_native_results'}
MOTION_KEYS = {
    'issue_pose', 'consecutive_pairs', 'zero_steps', 'gaps', 'path_length', 'max_step', 'first', 'last',
    'net_displacement', 'head', 'tail', 'omitted_samples',
}
POSE_KEYS = {'tick', 'x', 'z'}
AUTH_STATES = {'not_issued', 'issued'}
NATIVE_STATES = {'not_applicable', 'pending', 'accepted', 'rejected'}
FATE_STATES = {'active', 'superseded_by_selection', 'superseded_by_proposal', 'canceled', 'token_changed',
               'mission_revised', 'mission_changed', 'capture_limit', 'unit_missing'}
# Minimum straight-line path observed after acceptance to call an accepted order "observed moving".
MIN_OBSERVED_PATH = 1.0


def _finite(value):
    return isinstance(value, (int, float)) and not isinstance(value, bool) and math.isfinite(value)


def _count(value):
    return isinstance(value, int) and not isinstance(value, bool) and value >= 0


def _pose_problem(pose, optional=True):
    if pose is None:
        return None if optional else 'missing pose'
    if not isinstance(pose, dict) or set(pose) != POSE_KEYS:
        return 'malformed pose'
    if not _count(pose['tick']) or not _finite(pose['x']) or not _finite(pose['z']):
        return 'non-finite or malformed pose'
    return None


def _motion_problem(motion):
    if not isinstance(motion, dict) or set(motion) != MOTION_KEYS:
        return 'malformed motion'
    for key in ('consecutive_pairs', 'zero_steps', 'gaps', 'omitted_samples'):
        if not _count(motion[key]):
            return 'malformed motion counter: ' + key
    for key in ('path_length', 'max_step'):
        if not _finite(motion[key]) or motion[key] < 0:
            return 'malformed motion distance: ' + key
    if motion['net_displacement'] is not None and (not _finite(motion['net_displacement']) or motion['net_displacement'] < 0):
        return 'malformed net displacement'
    for key in ('issue_pose', 'first', 'last'):
        problem = _pose_problem(motion[key])
        if problem:
            return problem
    for key in ('head', 'tail'):
        if not isinstance(motion[key], list) or len(motion[key]) > 8:
            return 'malformed motion samples'
        for pose in motion[key]:
            problem = _pose_problem(pose, optional=False)
            if problem:
                return problem
    if motion['zero_steps'] > motion['consecutive_pairs']:
        return 'more zero steps than pairs'
    samples = motion['head'] + motion['tail']
    omitted = motion['omitted_samples']
    if (motion['tail'] and len(motion['head']) != 8) or (omitted and
            (len(motion['head']) != 8 or len(motion['tail']) != 8)):
        return 'inconsistent bounded pose samples'
    if not samples:
        if any(motion[k] for k in ('consecutive_pairs', 'zero_steps', 'gaps', 'path_length', 'max_step', 'omitted_samples')) or any(
                motion[k] is not None for k in ('first', 'last', 'net_displacement')):
            return 'motion totals without poses'
        return None
    if motion['first'] != samples[0] or motion['last'] != samples[-1]:
        return 'motion endpoints differ from retained poses'
    if motion['consecutive_pairs'] + motion['gaps'] + 1 != len(samples) + omitted:
        return 'motion counters differ from sample count'
    if any(b['tick'] <= a['tick'] for a, b in zip(samples, samples[1:])):
        return 'motion samples are not monotone'
    net = math.hypot(samples[-1]['x'] - samples[0]['x'], samples[-1]['z'] - samples[0]['z'])
    close = lambda a, b: a is not None and math.isclose(a, b, rel_tol=2e-5, abs_tol=1e-4)
    if not close(motion['net_displacement'], net):
        return 'net displacement differs from endpoint poses'
    if not omitted:
        steps = [math.hypot(b['x'] - a['x'], b['z'] - a['z'])
                 for a, b in zip(samples, samples[1:]) if b['tick'] == a['tick'] + 1]
        if (len(steps) != motion['consecutive_pairs'] or not close(motion['path_length'], sum(steps))
                or not close(motion['max_step'], max(steps, default=0.))
                or sum(step < 1e-3 for step in steps) != motion['zero_steps']):
            return 'motion totals differ from consecutive poses'
    return None


def _state_ok(value, allowed):
    return isinstance(value, dict) and value.get('state') in allowed


def _point_ok(value):
    return value is None or (isinstance(value, dict) and set(value) == {'x', 'z'}
                             and all(_finite(v) for v in value.values()))


def _variant_problem(value, variants):
    if not isinstance(value, dict) or value.get('state') not in variants:
        return 'unknown variant'
    fields = variants[value['state']]
    if set(value) != {'state'} | set(fields):
        return 'variant fields differ from schema'
    if any(not check(value[key]) for key, check in fields.items()):
        return 'malformed variant value'
    return None


def _row_problem(row):
    if not isinstance(row, dict) or set(row) != ROW_KEYS:
        return 'malformed execution row'
    optional_count = lambda v: v is None or _count(v)
    variants = {
        'authorization': {'not_issued': {}, 'issued': dict(proposal_id=_count, tick=_count, owner=_count,
            epoch=_count, destination=_point_ok, native_sequence=optional_count)},
        'native': {'not_applicable': {}, 'pending': {}, 'accepted': dict(tick=_count),
            'rejected': dict(tick=_count, reason=lambda v: v is None or isinstance(v, str))},
        'fate': {'active': {}, 'superseded_by_selection': dict(selection_id=_count, tick=_count),
            'superseded_by_proposal': dict(proposal_id=_count, tick=_count),
            'canceled': dict(proposal_id=_count, tick=_count),
            'token_changed': dict(owner=_count, epoch=_count, tick=_count),
            'mission_revised': dict(revision=_count, tick=_count),
            'mission_changed': dict(mission_id=optional_count, revision=optional_count, tick=_count),
            'capture_limit': dict(tick=_count),
            'unit_missing': dict(tick=_count)},
    }
    for key, states in variants.items():
        problem = _variant_problem(row[key], states)
        if problem:
            return key + ': ' + problem
    for key in ('side', 'selection_id', 'unit', 'selection_tick', 'mission_key', 'owner', 'epoch'):
        if not _count(row[key]):
            return 'malformed identity: ' + key
    if any(not optional_count(row[key]) for key in ('mission_id', 'mission_revision', 'navigator_proposal_id')):
        return 'malformed optional identity'
    if row['applied_action'] is not None and (type(row['applied_action']) is not int or row['applied_action'] not in (0, 1)):
        return 'malformed applied action'
    if row['pin_status'] not in ('applied', 'fallback_this_refresh', 'ended', 'unpinned') or not _point_ok(row['proposed_waypoint']):
        return 'malformed selection facts'
    for key in ('duplicate_acks', 'conflicting_acks', 'late_acks', 'refresh_index'):
        if not _count(row[key]):
            return 'malformed counter: ' + key
    problem = _motion_problem(row['motion'])
    if problem:
        return problem
    auth, native, motion = row['authorization'], row['native'], row['motion']
    if auth['state'] == 'not_issued' and native['state'] != 'not_applicable':
        return 'authorization disagrees with native receipt'
    if auth['state'] == 'not_issued' and motion['first'] is not None:
        return 'authorization disagrees with observed motion'
    if auth['state'] == 'issued' and auth['tick'] != row['selection_tick']:
        return 'identity mismatch: authorization tick differs from selection'
    if native['state'] in ('accepted', 'rejected') and (auth['state'] != 'issued' or native['tick'] < auth['tick']):
        return 'native receipt predates issue'
    if motion['first'] is not None and (native['state'] != 'accepted' or motion['first']['tick'] < native['tick']):
        return 'motion predates acceptance or lacks accepted receipt'
    return None


def _identity_problems(compact, row):
    """The execution row must be the selection's own, never a lookalike (reused ids join nothing)."""
    s = compact.get('selection', {})
    issues = []
    pairs = (
        ('side', compact.get('side'), row['side']),
        ('selection_id', s.get('selection_id'), row['selection_id']),
        ('unit', s.get('unit'), row['unit']),
        ('selection_tick', s.get('tick'), row['selection_tick']),
        ('mission_key', s.get('mission_key'), row['mission_key']),
        ('mission_id', s.get('mission_id'), row['mission_id']),
        ('mission_revision', s.get('mission_revision'), row['mission_revision']),
        ('owner', s.get('owner'), row['owner']),
        ('epoch', s.get('epoch'), row['epoch']),
        ('refresh_index', s.get('refresh_index'), row['refresh_index']),
        ('applied_action', s.get('applied_action'), row['applied_action']),
        ('pin_status', s.get('pin_status'), row['pin_status']),
        ('navigator_proposal_id', s.get('proposal_id'), row['navigator_proposal_id']),
        ('proposed_waypoint', s.get('proposed_waypoint'), row['proposed_waypoint']),
    )
    for name, expected, actual in pairs:
        if expected != actual:
            issues.append('identity mismatch: ' + name)
    final = compact.get('final_issued')
    auth = row['authorization']
    if final is None:
        if auth['state'] != 'not_issued' or row['native']['state'] != 'not_applicable':
            issues.append('authorization disagrees with final_issued (none)')
    else:
        mission = final.get('mission') or {}
        if (auth['state'] != 'issued' or auth.get('proposal_id') != final.get('id')
                or auth.get('owner') != final.get('owner') or auth.get('epoch') != final.get('epoch')):
            issues.append('authorization disagrees with final_issued')
        if mission.get('id') != s.get('mission_id') or mission.get('revision') != s.get('mission_revision'):
            issues.append('final_issued mission differs from the selection')
        if row['native']['state'] == 'not_applicable':
            issues.append('issued order has no native receipt state')
        if auth.get('destination') != s.get('proposed_waypoint'):
            issues.append('authorization destination differs from the selection')
        command = final.get('command') or {}
        if (command.get('kind') != 'combat_intent' or command.get('unit') != s.get('unit')
                or command.get('destination') != auth.get('destination')):
            issues.append('final_issued command differs from execution authorization')
    return issues


def summarize_call(key, row):
    """(blockers, summary) for one result row. Fails closed on anything malformed or unmatched."""
    blockers = []
    trace = row.get('route_execution')
    selections = row.get('route_selections', [])
    if trace is None:
        return ['missing route_execution trace: ' + key], None
    if not isinstance(trace, dict) or set(trace) != TRACE_KEYS or trace.get('schema') != EXECUTION_SCHEMA:
        return ['route_execution schema/shape: ' + key], None
    if not isinstance(trace['rows'], list) or not all(_count(trace[k]) for k in
                                                       ('row_limit', 'dropped_rows', 'selections_seen',
                                                        'unmatched_native_results')):
        return ['route_execution counters: ' + key], None
    if trace['row_limit'] != 256 or len(trace['rows']) > trace['row_limit']:
        blockers.append('execution row bound differs from schema: ' + key)
    if trace['dropped_rows']:
        blockers.append('execution capture truncated (dropped rows): ' + key)
    if trace['selections_seen'] != len(selections):
        blockers.append('execution trace saw a different number of selections: ' + key)
    by_identity, summary = {}, dict(selections=len(selections), issued=0, not_issued=0, accepted=0, rejected=0,
                                    pending=0, accepted_observed_moving=0, accepted_zero_motion=0,
                                    accepted_unobserved=0, superseded=0, canceled=0, other_ended=0,
                                    conflicting_acks=0, late_acks=0)
    for execution in trace['rows']:
        problem = _row_problem(execution)
        if problem:
            blockers.append(problem + ': ' + key)
            continue
        identity = (execution['side'], execution['selection_id'])
        if identity in by_identity:
            blockers.append('duplicate execution row: ' + key)
            continue
        by_identity[identity] = execution
        if execution['fate']['state'] == 'capture_limit':
            blockers.append('execution capture truncated (pending effects): ' + key)
    matched = set()
    for compact in selections:
        s = compact.get('selection', {})
        identity = (compact.get('side'), s.get('selection_id'))
        execution = by_identity.get(identity)
        if execution is None:
            blockers.append('selection without execution row: ' + key)
            continue
        matched.add(identity)
        for issue in _identity_problems(compact, execution):
            blockers.append(issue + ': ' + key)
        auth, native, fate, motion = (execution[k] for k in ('authorization', 'native', 'fate', 'motion'))
        summary['issued' if auth['state'] == 'issued' else 'not_issued'] += 1
        summary['conflicting_acks'] += execution['conflicting_acks']
        summary['late_acks'] += execution['late_acks']
        if native['state'] == 'accepted':
            summary['accepted'] += 1
            if motion['consecutive_pairs'] == 0:
                summary['accepted_unobserved'] += 1
            elif motion['path_length'] >= MIN_OBSERVED_PATH:
                summary['accepted_observed_moving'] += 1
            else:
                summary['accepted_zero_motion'] += 1
        elif native['state'] == 'rejected':
            summary['rejected'] += 1
        elif native['state'] == 'pending':
            summary['pending'] += 1
        if fate['state'] in ('superseded_by_selection', 'superseded_by_proposal'):
            summary['superseded'] += 1
        elif fate['state'] == 'canceled':
            summary['canceled'] += 1
        elif fate['state'] != 'active':
            summary['other_ended'] += 1
    for identity in by_identity.keys() - matched:
        if trace['dropped_rows'] == 0:
            blockers.append('execution row without a selection: ' + key)
    return blockers, summary


def audit_execution(contract, rows):
    """Readiness audit plus real-receipt gates. Output is a proposal and never authorization."""
    base = readiness.audit(contract, rows)
    expected = {call['call_id']: call for call in contract['calls']}
    blockers = [b for b in base['blockers'] if b != TRANSPORT_BLOCKER]
    receipts, per_call = True, {}
    for row in rows:
        key = row.get('call_id')
        call = expected.get(key)
        if call is None:
            continue
        if call['arm'] == 'off':
            if row.get('route_execution') is not None:
                blockers.append('an off arm carries an execution trace: ' + str(key))
            continue
        problems, summary = summarize_call(key, row)
        if problems:
            receipts = False
            blockers.extend(problems)
        if summary is not None:
            per_call[key] = summary
    pinned_calls = [k for k, call in expected.items() if call['arm'] != 'off']
    if not pinned_calls:
        receipts = False
        blockers.append('no non-off arm to carry execution receipts')
    for key in pinned_calls:
        if key not in per_call:
            receipts = False
    if not receipts:
        blockers.append(TRANSPORT_BLOCKER)
    result = dict(base)
    result.update(
        blockers=blockers,
        execution_receipts_complete=receipts,
        execution_summary=per_call,
        eligible_for_headroom=not blockers,
    )
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__.split('\n')[0])
    parser.add_argument('bundle', type=Path)
    parser.add_argument('--rows', type=Path, required=True)
    args = parser.parse_args()
    try:
        problems = readiness.check(args.bundle)
        if problems:
            raise ValueError('; '.join(problems))
        contract = json.loads((args.bundle / 'contract.json').read_text())
        result = audit_execution(contract, json.loads(args.rows.read_text()))
    except (ValueError, KeyError, OSError) as error:
        parser.exit(1, str(error) + '\n')
    print(json.dumps(result, indent=2, sort_keys=True))
    return 0 if result['eligible_for_headroom'] else 3


if __name__ == '__main__':
    raise SystemExit(main())
