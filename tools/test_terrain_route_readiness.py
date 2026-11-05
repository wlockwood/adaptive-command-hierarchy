"""Pure prospective terrain arm-contract checks; never invokes native code."""
import copy
import json
from pathlib import Path
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import terrain_route_readiness as r

ROOT = Path(__file__).resolve().parents[1]
MANIFEST = ROOT / 'examples/bar-terrain-choice-quiet-role-template-v2/manifest.json'
CASE = '64644b8a39769dcd'


class ReadinessTests(unittest.TestCase):
    def prepare(self, path):
        return r.prepare(ROOT, MANIFEST, [CASE], path, 'ach-1092-test-prospective')

    def test_bundle_is_prospective_finite_and_default_off(self):
        with tempfile.TemporaryDirectory() as tmp:
            out = Path(tmp) / 'new'
            contract = self.prepare(out)
            self.assertEqual(contract['status'], 'PROPOSED_NOT_AUTHORIZED')
            self.assertEqual(contract['maximum_native_calls'], 6)
            self.assertEqual(r.check(out), [])
            configs = {x['arm']: json.loads((out/x['file']).read_text()) for x in contract['calls']}
            self.assertNotIn('terrain_route_pin', configs['off']['bots'][0])
            for arm, pin in [('pinned_shortest', 'shortest'), ('pinned_safer', 'safer')]:
                self.assertEqual(configs[arm]['bots'][0]['terrain_navigation'], 'safer')
                self.assertEqual(configs[arm]['bots'][0]['terrain_route_pin'], pin)
                self.assertEqual(configs[arm]['max_ticks'], 22800)
            self.assertFalse(r.audit(contract, [])['eligible_for_headroom'])

    def test_existing_output_duplicate_cases_and_assessment_refused(self):
        with tempfile.TemporaryDirectory() as tmp:
            out = Path(tmp)/'new'
            self.prepare(out)
            with self.assertRaises(ValueError): self.prepare(out)
            with self.assertRaises(ValueError):
                r.prepare(ROOT, MANIFEST, [CASE, CASE], Path(tmp)/'dup', 'new')
            with self.assertRaises(ValueError):
                r.prepare(ROOT, MANIFEST, ['0de96afbea7fa2f3'], Path(tmp)/'heldout', 'new')

    def test_tampered_configs_and_traversal_refused(self):
        with tempfile.TemporaryDirectory() as tmp:
            out = Path(tmp)/'new'
            c = self.prepare(out)
            (out/c['calls'][0]['file']).write_text('{}')
            self.assertTrue(r.check(out))
            c['outputs']['../escape'] = '0'*64
            (out/'contract.json').write_text(json.dumps(c))
            self.assertTrue(any('outside' in x for x in r.check(out)))

    def test_rehashed_mismatched_pin_schedule_and_source_drift_are_visible(self):
        with tempfile.TemporaryDirectory() as tmp:
            out = Path(tmp)/'new'
            c = self.prepare(out)
            call = next(x for x in c['calls'] if x['arm'] == 'pinned_shortest')
            path = out/call['file']
            variant = json.loads(path.read_text())
            variant['bots'][0]['terrain_navigation'] = 'shortest'
            path.write_bytes(r.raw(variant))
            c['outputs'][call['file']] = r.digest(path.read_bytes())
            (out/'contract.json').write_bytes(r.raw(c))
            self.assertTrue(any('schedule' in x for x in r.check(out)))
            c['source_sha256']['tools/terrain_route_readiness.py'] = '0'*64
            (out/'contract.json').write_bytes(r.raw(c))
            self.assertTrue(any('source drift' in x for x in r.check(out, ROOT)))

    def rows(self, contract):
        return [dict(call_id=c['call_id'], status='exited',
                     config_sha256=contract['outputs'][c['file']], build_sha256='a'*64,
                     score=0.5, success=True, final_state_hash=123, ticks=100,
                     route_selections=[], native_execution_receipts=[])
                for c in contract['calls']]

    def test_missing_duplicate_mixed_build_timeout_remain_ineligible(self):
        with tempfile.TemporaryDirectory() as tmp:
            c = self.prepare(Path(tmp)/'new')
            rows = self.rows(c)
            self.assertFalse(r.audit(c, rows)['eligible_for_headroom'])
            self.assertTrue(any('execution' in x for x in r.audit(c, rows)['blockers']))
            dup = rows + [copy.deepcopy(rows[0])]
            self.assertTrue(any('duplicate' in x for x in r.audit(c, dup)['blockers']))
            rows[0]['build_sha256'] = 'b'*64
            self.assertTrue(any('build' in x for x in r.audit(c, rows)['blockers']))
            rows[0]['status'] = 'timeout'
            self.assertTrue(any('incomplete' in x for x in r.audit(c, rows)['blockers']))

    def test_issued_only_does_not_prove_movement_or_candidate_distinction(self):
        with tempfile.TemporaryDirectory() as tmp:
            c = self.prepare(Path(tmp)/'new')
            rows = self.rows(c)
            for row in rows:
                row['route_selections'] = [{'selection': {'schema': 'ach-route-selection-capture-v1',
                    'unit': 1, 'selection_id': 1, 'tick': 0, 'inputs': [0.0]*31,
                    'mask': [True, True], 'polyline_hashes': [7, 7],
                    'candidates_distinct': True, 'applied_action': 0,
                    'pin_status': 'applied'}, 'side': 0, 'final_issued': {'id': 4}}]
            result = r.audit(c, rows)
            self.assertFalse(result['eligible_for_headroom'])
            self.assertTrue(any('geometry' in x for x in result['blockers']))


if __name__ == '__main__':
    unittest.main()
