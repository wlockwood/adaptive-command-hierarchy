"""Tests for the route-execution audit adapter. Pure; no subprocess, no native call.

The golden row is the exact JSON `ach_minibar::route_execution` serializes (the Rust test pins the same file's
bytes), so these tests exercise the real wire form, not a hand-built imitation.
"""
import copy
import json
import unittest
from pathlib import Path

import terrain_route_execution_audit as audit
import terrain_route_readiness as readiness

GOLDEN = json.loads((Path(__file__).parent / 'fixtures' / 'route-execution-row-golden.json').read_text())
BUILD = 'a' * 64


def contract(arms=('pinned_shortest',), build=BUILD):
    calls = [dict(call_id=f'c/{arm}', case='c', arm=arm, file=f'cases/c-{arm}.json', twin_of=None)
             for arm in arms]
    return dict(calls=calls, outputs={c['file']: 'f' * 64 for c in calls}, build_sha256=build,
                maximum_native_calls=len(calls))


def selection(identity=None):
    base = dict(schema='ach-route-selection-capture-v1', selection_id=GOLDEN['selection_id'], unit=GOLDEN['unit'],
                tick=GOLDEN['selection_tick'], mission_key=GOLDEN['mission_key'], mission_id=GOLDEN['mission_id'],
                mission_revision=GOLDEN['mission_revision'], owner=GOLDEN['owner'], epoch=GOLDEN['epoch'],
                refresh_index=GOLDEN['refresh_index'], inputs=[0.0] * 31, mask=[True, True],
                polyline_hashes=[1, 2], candidates_distinct=True, rule_choice=0,
                applied_action=GOLDEN['applied_action'], pin_status=GOLDEN['pin_status'],
                proposal_id=GOLDEN['navigator_proposal_id'], proposed_waypoint=GOLDEN['proposed_waypoint'])
    base.update(identity or {})
    return base


def final_issued():
    a = GOLDEN['authorization']
    return dict(id=a['proposal_id'], owner=a['owner'], epoch=a['epoch'],
                mission=dict(id=GOLDEN['mission_id'], revision=GOLDEN['mission_revision']), valid_until=500,
                command=dict(kind='combat_intent', unit=GOLDEN['unit'],
                             destination=copy.deepcopy(a['destination']), target=None, pursuit=False))


def compact(**kw):
    return dict(side=0, selection=selection(kw.pop('identity', None)),
                final_issued=kw.pop('final', final_issued()))


def trace(rows, **kw):
    value = dict(schema=audit.EXECUTION_SCHEMA, rows=rows, row_limit=256, dropped_rows=0,
                 selections_seen=len(rows), unmatched_native_results=0)
    value.update(kw)
    return value


def result_row(call_id='c/pinned_shortest', execution=None, selections=None, **kw):
    execution = [copy.deepcopy(GOLDEN)] if execution is None else execution
    selections = [compact()] if selections is None else selections
    row = dict(call_id=call_id, status='exited', config_sha256='f' * 64, build_sha256=BUILD, score=1.0,
               route_selections=selections, route_execution=trace(execution, selections_seen=len(selections)),
               final_state_hash=1, success=True, ticks=100)
    row.update(kw)
    return row


def run(rows, **kw):
    return audit.audit_execution(contract(**kw), rows)


class ExecutionAuditTests(unittest.TestCase):
    def test_receipt_variants_require_exact_fields_and_typed_values(self):
        for mutate in (lambda r: r.update(native={'state': 'accepted'}),
                       lambda r: r['native'].update(extra=True),
                       lambda r: r['native'].update(tick=True),
                       lambda r: r['authorization'].pop('native_sequence'),
                       lambda r: r['authorization'].update(tick='90'),
                       lambda r: r['fate'].update(extra=1),
                       lambda r: r.update(selection_id=True)):
            with self.subTest(mutate=mutate):
                execution = copy.deepcopy(GOLDEN)
                mutate(execution)
                result = run([result_row(execution=[execution])])
                self.assertFalse(result['execution_receipts_complete'], result['blockers'])

    def test_receipts_cannot_join_a_different_destination_or_claim_motion_before_acceptance(self):
        for mutate in (lambda r: r['proposed_waypoint'].update(x=999.0),
                       lambda r: r['authorization']['destination'].update(z=999.0),
                       lambda r: r['authorization'].update(tick=89),
                       lambda r: r['native'].update(tick=92)):
            execution = copy.deepcopy(GOLDEN)
            mutate(execution)
            result = run([result_row(execution=[execution])])
            self.assertFalse(result['execution_receipts_complete'], result['blockers'])

    def test_motion_totals_must_match_the_retained_consecutive_poses(self):
        for mutate in (lambda m: m.update(path_length=999.),
                       lambda m: m.update(consecutive_pairs=99),
                       lambda m: m.update(max_step=999.),
                       lambda m: m['head'][1].update(tick=90),
                       lambda m: m.update(net_displacement=999.),
                       lambda m: m.update(omitted_samples=4)):
            execution = copy.deepcopy(GOLDEN)
            mutate(execution['motion'])
            result = run([result_row(execution=[execution])])
            self.assertFalse(result['execution_receipts_complete'], result['blockers'])

    def test_final_authorized_command_must_be_the_same_unit_and_destination(self):
        for change in (dict(unit=99), dict(destination={'x': 999., 'z': 200.}), dict(kind='cancel_orders')):
            current = compact()
            current['final_issued']['command'].update(change)
            result = run([result_row(selections=[current])])
            self.assertFalse(result['execution_receipts_complete'], result['blockers'])

    def test_golden_rows_with_real_receipts_clear_the_transport_blocker_and_everything_else_still_applies(self):
        result = run([result_row()])
        self.assertTrue(result['execution_receipts_complete'], result['blockers'])
        self.assertNotIn(audit.TRANSPORT_BLOCKER, result['blockers'])
        summary = result['execution_summary']['c/pinned_shortest']
        self.assertEqual((summary['issued'], summary['accepted'], summary['accepted_observed_moving']), (1, 1, 1))
        self.assertEqual(result['blockers'], [])
        self.assertTrue(result['eligible_for_headroom'])
        # Every other readiness blocker keeps working: an unfrozen executable still blocks headroom.
        unfrozen = run([result_row()], build=None)
        self.assertTrue(unfrozen['execution_receipts_complete'])
        self.assertIn('prospective executable not frozen/authorized', unfrozen['blockers'])
        self.assertFalse(unfrozen['eligible_for_headroom'])
        # The unchanged readiness audit still always refuses on the same rows.
        base = readiness.audit(contract(), [result_row()])
        self.assertIn(audit.TRANSPORT_BLOCKER, base['blockers'])

    def test_missing_truncated_or_wrongly_shaped_traces_keep_the_receipt_gate_closed(self):
        row = result_row()
        del row['route_execution']
        missing = run([row])
        self.assertIn(audit.TRANSPORT_BLOCKER, missing['blockers'])
        self.assertTrue(any('missing route_execution trace' in b for b in missing['blockers']))
        truncated = result_row()
        truncated['route_execution']['dropped_rows'] = 2
        result = run([truncated])
        self.assertTrue(any('truncated' in b for b in result['blockers']))
        self.assertFalse(result['eligible_for_headroom'])
        for mutate in (lambda t: t.update(schema='other'), lambda t: t.update(extra=1),
                       lambda t: t.pop('row_limit'), lambda t: t.update(rows='x')):
            bad = result_row()
            mutate(bad['route_execution'])
            result = run([bad])
            self.assertFalse(result['execution_receipts_complete'])
            self.assertIn(audit.TRANSPORT_BLOCKER, result['blockers'])

    def test_every_selection_needs_its_own_execution_row_and_identity_must_match_exactly(self):
        # A selection with no execution row.
        result = run([result_row(execution=[])])
        self.assertTrue(any('selection without execution row' in b for b in result['blockers']))
        # A lookalike row for a different unit/owner/epoch/mission revision/proposal never joins.
        for key, value in (('unit', 99), ('owner', 12), ('epoch', 4), ('mission_revision', 3),
                           ('navigator_proposal_id', 10), ('pin_status', 'fallback_this_refresh'),
                           ('applied_action', 0), ('selection_tick', 91)):
            wrong = copy.deepcopy(GOLDEN)
            wrong[key] = value
            result = run([result_row(execution=[wrong])])
            self.assertTrue(any('identity mismatch' in b for b in result['blockers']), key)
            self.assertFalse(result['execution_receipts_complete'], key)
        # An execution row with no selection, and a duplicated row.
        stray = run([result_row(selections=[])])
        self.assertTrue(any('without a selection' in b for b in stray['blockers']))
        duplicate = run([result_row(execution=[copy.deepcopy(GOLDEN), copy.deepcopy(GOLDEN)])])
        self.assertTrue(any('duplicate execution row' in b for b in duplicate['blockers']))

    def test_authorization_must_equal_final_issued_in_both_directions(self):
        # Issued in the trace but the compact row says the core never released it.
        result = run([result_row(selections=[compact(final=None)])])
        self.assertTrue(any('authorization disagrees' in b for b in result['blockers']))
        # final_issued present but the trace says not issued.
        not_issued = copy.deepcopy(GOLDEN)
        not_issued['authorization'] = {'state': 'not_issued'}
        not_issued['native'] = {'state': 'not_applicable'}
        result = run([result_row(execution=[not_issued])])
        self.assertTrue(any('authorization disagrees' in b for b in result['blockers']))
        # A reused proposal id under a different owner or epoch joins nothing, nor does a different proposal id.
        for key, value in (('owner', 99), ('epoch', 9), ('proposal_id', 98)):
            wrong = copy.deepcopy(GOLDEN)
            wrong['authorization'][key] = value
            result = run([result_row(execution=[wrong])])
            self.assertTrue(any('authorization disagrees' in b for b in result['blockers']), key)
        # final_issued under a different mission revision than the selection is not this selection's order.
        other_mission = compact()
        other_mission['final_issued']['mission']['revision'] = 99
        result = run([result_row(selections=[other_mission])])
        self.assertTrue(any('final_issued mission differs' in b for b in result['blockers']))
        # Both agree there was no issue: fine, and nothing to acknowledge.
        quiet = copy.deepcopy(GOLDEN)
        quiet['authorization'] = {'state': 'not_issued'}
        quiet['native'] = {'state': 'not_applicable'}
        quiet['motion'] = dict(quiet['motion'], first=None, last=None, consecutive_pairs=0, zero_steps=0,
                               path_length=0.0, max_step=0.0, net_displacement=None, head=[], tail=[])
        ok = run([result_row(execution=[quiet], selections=[compact(final=None)])])
        self.assertTrue(ok['execution_receipts_complete'], ok['blockers'])
        self.assertEqual(ok['execution_summary']['c/pinned_shortest']['not_issued'], 1)

    def test_rejected_pending_canceled_superseded_and_unmoving_orders_are_counted_not_executed(self):
        cases = {}
        rejected = copy.deepcopy(GOLDEN)
        rejected['native'] = {'state': 'rejected', 'tick': 91, 'reason': 'engine_rejected'}
        rejected['motion'] = dict(rejected['motion'], consecutive_pairs=0, zero_steps=0, path_length=0.0,
                                  max_step=0.0, first=None, last=None, net_displacement=None, head=[], tail=[])
        cases['rejected'] = rejected
        pending = copy.deepcopy(rejected)
        pending['native'] = {'state': 'pending'}
        cases['pending'] = pending
        canceled = copy.deepcopy(GOLDEN)
        canceled['fate'] = {'state': 'canceled', 'proposal_id': 10, 'tick': 100}
        cases['canceled'] = canceled
        superseded = copy.deepcopy(GOLDEN)
        superseded['fate'] = {'state': 'superseded_by_selection', 'selection_id': 78, 'tick': 120}
        cases['superseded'] = superseded
        still = copy.deepcopy(GOLDEN)
        still['motion'] = dict(still['motion'], consecutive_pairs=2, zero_steps=2, path_length=0.0, max_step=0.0,
                               net_displacement=0.0)
        for pose in still['motion']['head'] + [still['motion']['last']]:
            pose.update(x=105., z=100.)
        cases['zero'] = still
        for name, execution in cases.items():
            result = run([result_row(execution=[execution])])
            self.assertTrue(result['execution_receipts_complete'], (name, result['blockers']))
            summary = result['execution_summary']['c/pinned_shortest']
            if name in ('rejected', 'pending', 'zero'):
                self.assertEqual(summary['accepted_observed_moving'], 0, name)
            else:
                # An order that moved after acceptance and was later canceled or superseded keeps that history.
                self.assertEqual(summary['accepted_observed_moving'], 1, name)
        summary = run([result_row(execution=[cases['rejected']])])['execution_summary']['c/pinned_shortest']
        self.assertEqual((summary['rejected'], summary['accepted']), (1, 0))
        summary = run([result_row(execution=[cases['pending']])])['execution_summary']['c/pinned_shortest']
        self.assertEqual(summary['pending'], 1)
        summary = run([result_row(execution=[cases['canceled']])])['execution_summary']['c/pinned_shortest']
        self.assertEqual(summary['canceled'], 1)
        summary = run([result_row(execution=[cases['superseded']])])['execution_summary']['c/pinned_shortest']
        self.assertEqual(summary['superseded'], 1)
        summary = run([result_row(execution=[cases['zero']])])['execution_summary']['c/pinned_shortest']
        self.assertEqual((summary['accepted'], summary['accepted_zero_motion']), (1, 1))

    def test_accepted_without_consecutive_poses_is_unobserved_not_moving(self):
        gap = copy.deepcopy(GOLDEN)
        gap['motion'] = dict(gap['motion'], consecutive_pairs=0, zero_steps=0, path_length=0.0, max_step=0.0,
                             gaps=2)
        gap['motion']['head'][1]['tick'] = 95
        gap['motion']['head'][2]['tick'] = 100
        gap['motion']['last']['tick'] = 100
        summary = run([result_row(execution=[gap])])['execution_summary']['c/pinned_shortest']
        self.assertEqual((summary['accepted_unobserved'], summary['accepted_observed_moving']), (1, 0))

    def test_malformed_values_are_refused_not_coerced(self):
        for mutate in (lambda r: r['motion'].update(path_length=float('nan')),
                       lambda r: r['motion'].update(consecutive_pairs=-1),
                       lambda r: r['motion'].update(consecutive_pairs=True),
                       lambda r: r['motion'].update(zero_steps=99),
                       lambda r: r['motion'].update(first={'tick': 1, 'x': 1.0}),
                       lambda r: r['motion'].update(head='x'),
                       lambda r: r['motion']['first'].update(x=float('nan')),
                       lambda r: r['motion']['issue_pose'].update(z=float('inf')),
                       lambda r: r['native'].update(state='applied'),
                       lambda r: r['fate'].update(state='blocked_by_peer'),
                       lambda r: r['authorization'].update(state='maybe'),
                       lambda r: r.update(blocked_by='peer'),
                       lambda r: r.pop('motion')):
            bad = copy.deepcopy(GOLDEN)
            mutate(bad)
            result = run([result_row(execution=[bad])])
            self.assertFalse(result['execution_receipts_complete'])
            self.assertIn(audit.TRANSPORT_BLOCKER, result['blockers'])

    def test_off_arm_carries_no_trace_and_selection_counts_must_agree(self):
        off = result_row(call_id='c/off', execution=[], selections=[])
        off['route_execution'] = None
        result = run([off, result_row()], arms=('off', 'pinned_shortest'))
        self.assertTrue(result['execution_receipts_complete'], result['blockers'])
        leaked = result_row(call_id='c/off', execution=[], selections=[])
        result = run([leaked, result_row()], arms=('off', 'pinned_shortest'))
        self.assertTrue(any('off arm carries' in b for b in result['blockers']))
        bad = result_row()
        bad['route_execution']['selections_seen'] = 5
        self.assertTrue(any('different number of selections' in b for b in run([bad])['blockers']))
        only_off = run([off], arms=('off',))
        self.assertTrue(any('no non-off arm' in b for b in only_off['blockers']))
        self.assertFalse(only_off['eligible_for_headroom'])

    def test_missing_calls_are_still_reported_and_block(self):
        result = run([], arms=('pinned_shortest',))
        self.assertIn('c/pinned_shortest', result['missing_calls'])
        self.assertFalse(result['execution_receipts_complete'])
        self.assertFalse(result['eligible_for_headroom'])


if __name__ == '__main__':
    unittest.main()
