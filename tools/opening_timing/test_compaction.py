"""Compaction / pinning safety. Raw bytes leave only after validated acceptance, inside the campaign."""
import os
import tempfile
import unittest
from pathlib import Path
from unittest import mock

import sys as _sys
from pathlib import Path as _Path
_sys.path.insert(0, str(_Path(__file__).resolve().parent))  # run from any cwd

from test_support import make, run, read_json, journal_rows
from opening_timing import compaction, fakes
from opening_timing.engine import COMPLETE
from opening_timing.process import FunctionRunner
from opening_timing.util import Refused, tree_bytes

QUALIFICATION_EVIDENCE = ('scenario.json', 'qualification.json', 'qualification.ledger.jsonl', 'registration.json',
                          'precharge.json', 'accepted.json', 'raw-audit.json', 'binding.json', 'retention.json')


def case_dir(env, slot_id):
    return env.root / 'cases' / slot_id


class CompactionAfterValidation(unittest.TestCase):
    def test_unknown_coverage_after_first_64_items_still_holds_raw_evidence(self):
        contract = {'retention': {'compact': True, 'compact_phases': ['train_sampled'],
                    'diagnostic_slots': [], 'pinned_case_ids': [], 'hold_keys': ['coverage']}}
        slot = {'phase': 'train_sampled', 'slot': 1, 'id': 'call-0001'}
        audit = {'structural_valid': True, 'outcome_gates': {},
                 'coverage': [{'status': 'complete'}] * 64 + [{'status': 'unknown'}]}
        eligible, reasons = compaction.eligibility(contract, slot, audit, True)
        self.assertFalse(eligible)
        self.assertTrue(any('unknown' in reason for reason in reasons))

    def test_compacted_cases_keep_qualification_evidence_and_declare_no_replay(self):
        env = make(self, rounds=2, pairs=2, finals=2)
        raw_before = []
        original = compaction.compact_case

        def spy(root, directory):
            raw_before.append((Path(directory).name, tree_bytes(Path(directory) / 'result')))
            return original(root, directory)

        with mock.patch('opening_timing.engine.compaction.compact_case', spy):
            result, campaign = run(env)
        self.assertEqual(result['status'], COMPLETE)
        diagnostic = env.contract['retention']['diagnostic_slots'][0]
        diag_id = 'call-%04d' % diagnostic
        stats = result['accounting']['compaction']
        self.assertEqual((stats['compacted'], stats['raw_retained'], stats['raw_holds']), (11, 1, 0))
        self.assertEqual(stats['bytes_discarded'], sum(b for _, b in raw_before))
        for slot in env.contract['schedule']:
            d = case_dir(env, slot['id'])
            for name in QUALIFICATION_EVIDENCE:
                self.assertTrue((d / name).is_file(), (slot['id'], name))
            self.assertTrue((d / 'attempts' / 'native' / 'owned.json').exists() or (d / 'attempts' / 'native.result.json').exists())
            retention = read_json(d / 'retention.json')
            if slot['id'] == diag_id:
                self.assertTrue((d / 'result' / 'result.json').is_file(), 'selected diagnostic capture was discarded')
                self.assertEqual(retention['decision'], 'raw_retained')
                self.assertIn('selected_diagnostic_capture', retention['reasons'])
                self.assertFalse((d / 'compaction.json').exists())
            else:
                self.assertFalse((d / 'result').exists())
                record = read_json(d / 'compaction.json')
                self.assertIs(record['raw_replayable'], False)
                self.assertIn('no longer be replayed or re-audited', record['statement'])
                self.assertEqual(retention['decision'], 'compacted')
                self.assertLessEqual(tree_bytes(d), env.contract['limits']['compact_case_bytes'])
                # Receipts and hashes of the discarded bytes are retained.
                accepted = read_json(d / 'accepted.json')
                self.assertEqual(len(accepted['raw_receipts']['result_sha256']), 64)
                self.assertTrue(any(f['path'] == 'result.json' and f['sha256'] == accepted['raw_receipts']['result_sha256']
                                    for f in record['files']))

    def test_compaction_never_precedes_durable_acceptance(self):
        env = make(self, rounds=1, pairs=2, finals=1)
        seen = []
        original = compaction.compact_case

        def spy(root, directory):
            slot = Path(directory).name
            rows = journal_rows(env.root)
            seen.append(any(r['event'] == 'slot_accepted' and r['fields']['slot'] == slot for r in rows))
            self.assertTrue((Path(directory) / 'accepted.json').is_file())
            return original(root, directory)

        with mock.patch('opening_timing.engine.compaction.compact_case', spy):
            result, _ = run(env)
        self.assertEqual(result['status'], COMPLETE)
        self.assertTrue(seen and all(seen))

    def test_pinned_case_and_disabled_compaction_keep_raw_bytes(self):
        env = make(self, rounds=1, pairs=2, finals=1, mutate=lambda s, w: s['retention'].__setitem__('pinned_case_ids', ['call-0002']))
        result, _ = run(env)
        d = case_dir(env, 'call-0002')
        self.assertTrue((d / 'result' / 'result.json').is_file())
        self.assertIn('explicitly_pinned_case', read_json(d / 'retention.json')['reasons'])
        self.assertEqual(result['accounting']['compaction']['raw_retained'], 2)
        env = make(self, rounds=1, pairs=2, finals=1, mutate=lambda s, w: s['retention'].__setitem__('compact', False))
        result, _ = run(env)
        self.assertEqual(result['accounting']['compaction']['compacted'], 0)
        self.assertTrue(all((case_dir(env, s['id']) / 'result').is_dir() for s in env.contract['schedule']))

    def test_unknown_or_failed_coverage_is_held_raw_and_never_relabeled(self):
        for mode, key in (('hold_unknown', 'forecast_capture'), ('soft_gate_false', 'outcome_gates')):
            with self.subTest(mode):
                env = make(self, rounds=1, pairs=2, finals=1, faults={'audit': {'call-0001': mode}})
                result, _ = run(env)
                self.assertEqual(result['status'], COMPLETE)
                d = case_dir(env, 'call-0001')
                self.assertTrue((d / 'result' / 'result.json').is_file())
                retention = read_json(d / 'retention.json')
                self.assertEqual(retention['decision'], 'raw_hold')
                self.assertTrue(retention['raw_replayable'])
                self.assertFalse(retention['forecast_or_coverage_status_relabeled'])
                audit = read_json(d / 'raw-audit.json')
                if mode == 'hold_unknown':
                    self.assertEqual(audit['forecast_capture']['status'], 'unknown')  # verbatim, not rewritten
                else:
                    self.assertFalse(audit['outcome_gates']['mandatory_bootstrap_completed'])
                self.assertEqual(result['accounting']['compaction']['raw_holds'], 1)

    def test_raw_hold_allowance_exhaustion_stops_instead_of_relabeling(self):
        env = make(self, rounds=1, pairs=2, finals=1, mutate=lambda s, w: s['retention'].__setitem__('hold_keys', ['not_in_audit']))
        result, _ = run(env)
        self.assertIn('raw_hold_budget_exhausted', result['stop'])
        # allowance 2: the third hold breaks it; a sibling already in flight may also have finished (workers=2)
        self.assertIn(result['accounting']['compaction']['raw_holds'], (3, 4))
        self.assertEqual(result['accounting']['compaction']['compacted'], 0)
        self.assertFalse(any((case_dir(env, s['id']) / 'compaction.json').exists() for s in env.contract['schedule']))

    def test_unproved_terminal_writer_tree_keeps_raw_bytes(self):
        class NonTerminal(FunctionRunner):
            def run(self, argv, folder, **kw):
                result = super().run(argv, folder, **kw)
                if '--scenario' in argv:
                    result['tree_terminal'] = False
                return result

        env = make(self, rounds=1, pairs=2, finals=1, mutate=lambda s, w: s['limits'].__setitem__('max_raw_hold_cases', 6))
        result, _ = run(env, runner=NonTerminal(fakes.inline_handler))
        self.assertEqual(result['accounting']['compaction']['compacted'], 0)
        self.assertIn('owned_writer_tree_not_proved_terminal', read_json(case_dir(env, 'call-0001') / 'retention.json')['reasons'])

    def test_interrupted_deletion_leaves_an_intent_and_stops_the_campaign(self):
        env = make(self, rounds=1, pairs=2, finals=1, workers=1)
        real_remove = os.remove
        calls = [0]

        def flaky(path, *a, **k):
            calls[0] += 1
            if calls[0] == 2:
                raise OSError('simulated crash during deletion')
            return real_remove(path, *a, **k)

        with mock.patch('opening_timing.compaction.os.remove', flaky):
            result, _ = run(env)
        self.assertTrue(result['status'].startswith('FIRST_FAILURE'), result['status'])
        d = case_dir(env, 'call-0001')
        self.assertTrue((d / 'compaction-intent.json').is_file())
        self.assertFalse((d / 'compaction.json').exists())
        self.assertTrue((d / 'accepted.json').is_file())  # validated evidence is kept
        self.assertEqual(result['accounting']['accepted'], 1)
        self.assertTrue(all(journal_rows(env.root)[-1]['state']['slots'][s['id']] == 'retired' for s in env.contract['schedule'][1:]))


class CompactionContainment(unittest.TestCase):
    def prepared(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        root = Path(tmp.name) / 'campaign'
        case = root / 'cases' / 'call-0001'
        (case / 'result' / 'inputs').mkdir(parents=True)
        (case / 'result' / 'result.json').write_text('raw')
        (case / 'result' / 'inputs' / 'x.json').write_text('raw2')
        (case / 'scenario.json').write_text('{}')
        return root, case, tmp

    def test_compaction_removes_only_the_raw_result_inside_the_campaign(self):
        root, case, tmp = self.prepared()
        freed = compaction.compact_case(root, case)
        self.assertEqual(freed, 7)
        self.assertFalse((case / 'result').exists())
        self.assertTrue((case / 'scenario.json').is_file() and (case / 'compaction.json').is_file())

    def test_paths_outside_the_campaign_or_at_the_cases_root_are_refused(self):
        root, case, tmp = self.prepared()
        other = Path(tmp.name) / 'elsewhere'
        (other / 'result').mkdir(parents=True)
        (other / 'result' / 'keep.json').write_text('keep')
        with self.assertRaisesRegex(Refused, 'inside this campaign'):
            compaction.compact_case(root, other)
        with self.assertRaisesRegex(Refused, 'inside this campaign'):
            compaction.compact_case(root, root / 'cases')
        with self.assertRaisesRegex(Refused, 'inside this campaign'):
            compaction.compact_case(root, case / '..' / '..' / '..' / 'elsewhere')
        self.assertTrue((other / 'result' / 'keep.json').is_file())
        self.assertTrue((case / 'result' / 'result.json').is_file())

    def test_links_inside_the_raw_tree_are_refused_without_deleting_anything(self):
        root, case, tmp = self.prepared()
        target = Path(tmp.name) / 'outside.txt'
        target.write_text('outside')
        try:
            os.symlink(target, case / 'result' / 'link.json')
        except (OSError, NotImplementedError):
            self.skipTest('symlink creation not permitted on this host')
        with self.assertRaises(Refused):
            compaction.compact_case(root, case)
        self.assertTrue(target.is_file())
        self.assertTrue((case / 'result' / 'result.json').is_file())

    def test_eligibility_rules(self):
        contract = dict(retention=dict(compact=True, compact_phases=['train_teacher'], hold_keys=['forecast_capture'],
                                       diagnostic_slots=[7], pinned_case_ids=['call-0009']))
        slot = dict(slot=1, id='call-0001', phase='train_teacher')
        good = dict(structural_valid=True, outcome_gates=dict(a=True), forecast_capture=dict(status='known'))
        self.assertEqual(compaction.eligibility(contract, slot, good, True), (True, []))
        for label, change, reason in (
                ('phase', dict(slot=dict(slot, phase='final_greedy')), 'phase_not_compactable'),
                ('diagnostic', dict(slot=dict(slot, slot=7)), 'selected_diagnostic_capture'),
                ('pinned', dict(slot=dict(slot, id='call-0009')), 'explicitly_pinned_case'),
                ('tree', dict(tree=False), 'owned_writer_tree_not_proved_terminal'),
                ('invalid', dict(audit=dict(good, structural_valid=False)), 'audit_not_structurally_valid'),
                ('gate', dict(audit=dict(good, outcome_gates=dict(a=False))), 'outcome_gate_false:a'),
                ('failed coverage', dict(audit=dict(good, forecast_capture=dict(status='FAIL'))), 'hold_key:forecast_capture/status=FAIL'),
                ('unknown nested', dict(audit=dict(good, forecast_capture=dict(rows=[dict(verdict='Unknown')]))),
                 'hold_key:forecast_capture/rows[0]/verdict=Unknown'),
                ('missing key', dict(audit=dict(structural_valid=True)), 'hold_key_absent_unknown:forecast_capture'),
                ('explicit hold', dict(audit=dict(good, retention_holds=['x'])), 'audit_retention_hold:x')):
            with self.subTest(label):
                ok, reasons = compaction.eligibility(contract, change.get('slot', slot), change.get('audit', good), change.get('tree', True))
                self.assertFalse(ok)
                self.assertIn(reason, reasons)


if __name__ == '__main__':
    unittest.main()
