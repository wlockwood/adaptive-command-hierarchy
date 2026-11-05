import hashlib
import importlib.util
import json
from pathlib import Path
import tempfile
import unittest

spec = importlib.util.spec_from_file_location('review_hybrid', Path(__file__).with_name('review-hybrid-training.py'))
review = importlib.util.module_from_spec(spec)
spec.loader.exec_module(review)


class ReviewTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.run = self.root / 'run'
        self.run.mkdir()
        self.panel = [dict(id='case-0', seed=42)]
        self.plan = dict(panel=self.panel, initial_policy_sha256=None, stop_at='cutoff',
                         training_scope='platoon', frozen_sha256={})
        self.state = dict(stage='stopped', stop_reason='deadline', completed_jobs=12,
            failed_jobs=[], pipeline=dict(updates=2, used_episodes=64, used_ticks=123,
                completed_matches=68, discarded_experiences=4), storage=dict(reclaimed_bytes=100))
        self.registry = dict(panel_ids=['case-0'], candidates={})
        self.batch = dict(completed=[dict(iterations=1, episodes=8, native_ticks=40)])

    def put(self, name, value):
        path = self.run / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(json.dumps(value), encoding='utf-8')

    def save(self):
        self.put('plan.json', self.plan)
        self.state['plan_sha256'] = review.digest(self.run / 'plan.json')
        for name, value in [('state.json', self.state), ('status.json', self.state),
                            ('registry.json', self.registry), ('batch/state.json', self.batch)]:
            self.put(name, value)

    def candidate(self, version, score, status='qualified'):
        cid = hashlib.sha256(json.dumps(['pipeline', version], ensure_ascii=True).encode()).hexdigest()
        path = self.run / 'candidates' / cid / 'actor.json'
        path.parent.mkdir(parents=True)
        path.write_text(json.dumps(dict(parameters=[version])))
        actor_hash = review.digest(path)
        candidate = dict(id=cid, branch='pipeline', version=version, status=status,
            actor=str(path), actor_sha256=actor_hash, mean_score=score,
            results={'case-0': dict(score=score, success=True, policy_sha256=actor_hash,
                seed=42, reward_profile='resource_value_v1', side=0, resource_valid=True, outcome_valid=True)})
        self.registry['candidates'][cid] = candidate
        if version == 0:
            self.plan['initial_policy_sha256'] = actor_hash
        return candidate

    def test_completed_and_comparison(self):
        self.candidate(0, 10)
        best = self.candidate(1, 12)
        self.save()
        result = review.build_review(self.run)
        self.assertEqual(result['stop_reason'], 'deadline')
        self.assertEqual(result['fixed_panel']['best_qualified_learned']['id'], best['id'])
        self.assertEqual(result['fixed_panel']['mean_score_delta'], 2)
        self.assertEqual(result['learning']['batch']['committed_episodes'], 8)
        self.assertEqual(result['learning']['pipeline']['discarded_experiences'], 4)
        self.assertEqual(result['storage_recorded']['reclaimed_bytes'], 100)

    def test_early_error_and_global_failure(self):
        self.state.update(stop_reason='controller_error', error=dict(type='PermissionError', winerror=5),
            failed_jobs=[dict(job=dict(id='bad', branch='batch'), receipt=dict(actual_exit_code=7))])
        self.save()
        result = review.build_review(self.run)
        self.assertEqual(result['error']['winerror'], 5)
        self.assertEqual(result['global_jobs']['failed'], 1)
        self.assertEqual(result['global_jobs']['failures'][0]['receipt']['actual_exit_code'], 7)

    def test_missing_metrics_unknown(self):
        self.state.pop('pipeline')
        self.batch = {}
        self.save()
        result = review.build_review(self.run)
        self.assertIsNone(result['learning']['pipeline']['updates'])
        self.assertIsNone(result['learning']['batch']['updates'])
        self.assertIsNone(result['fixed_panel']['mean_score_delta'])
        self.assertIn('unknown', review.markdown(result))

    def test_partial_malformed_and_status_conflict(self):
        self.save()
        (self.run / 'registry.json').write_text('{"unfinished":')
        self.put('status.json', dict(stage='running'))
        result = review.build_review(self.run)
        self.assertEqual(result['stage'], 'stopped')
        self.assertTrue(any('registry.json' in item for item in result['warnings']))
        self.assertTrue(any('disagree' in item for item in result['warnings']))
        self.assertIsNone(result['fixed_panel']['best_qualified_learned'])

    def test_malformed_candidate_and_missing_state_are_reported(self):
        self.registry['candidates'] = {'broken': dict(status=['invalid']), 'partial': None}
        self.save()
        (self.run / 'state.json').unlink()
        result = review.build_review(self.run)
        self.assertEqual(result['candidate_statuses'], {'unknown': 1})
        self.assertIsNone(result['identities']['plan_hash_matched'])
        self.assertTrue(any('state.json' in item for item in result['warnings']))

    def test_exclude_unqualified_incomplete_and_invalid_identity(self):
        self.candidate(0, 10)
        self.candidate(1, 100, status='evaluating')
        partial = self.candidate(2, 90)
        partial['results'] = {}
        invalid = self.candidate(3, 80)
        invalid['results']['case-0']['policy_sha256'] = 'wrong'
        good = self.candidate(4, 11)
        self.save()
        result = review.build_review(self.run)
        self.assertEqual(result['fixed_panel']['best_qualified_learned']['id'], good['id'])
        self.assertEqual(len(result['fixed_panel']['excluded_qualified_candidates']), 2)

    def test_hash_mismatch_prevents_comparison(self):
        self.candidate(0, 10)
        best = self.candidate(1, 12)
        self.save()
        Path(best['actor']).write_text('changed')
        self.assertIsNone(review.build_review(self.run)['fixed_panel']['best_qualified_learned'])
        self.put('plan.json', dict(self.plan, seed=999))
        result = review.build_review(self.run)
        self.assertFalse(result['identities']['plan_hash_matched'])
        self.assertIsNone(result['fixed_panel']['initializer'])

    def test_registered_input_hashes(self):
        self.put('frozen/input.json', dict(input=1))
        self.plan['frozen_sha256'] = {'frozen/input.json': review.digest(self.run / 'frozen/input.json')}
        self.save()
        self.assertEqual(review.build_review(self.run)['identities']['registered_frozen_hash_counts'], {'matched': 1})
        self.put('frozen/input.json', dict(input=2))
        self.assertEqual(review.build_review(self.run)['identities']['registered_frozen_hash_counts'], {'mismatch': 1})

    def test_read_only_and_create_only_output(self):
        self.candidate(0, 10)
        self.candidate(1, 12)
        self.save()
        before = {str(p.relative_to(self.run)): p.read_bytes() for p in self.run.rglob('*') if p.is_file()}
        out = self.root / 'report'
        review.write_review(self.run, out)
        self.assertEqual(set(p.name for p in out.iterdir()), {'review.json', 'review.md'})
        after = {str(p.relative_to(self.run)): p.read_bytes() for p in self.run.rglob('*') if p.is_file()}
        self.assertEqual(before, after)
        with self.assertRaises(FileExistsError):
            review.write_review(self.run, out)
        with self.assertRaises(ValueError):
            review.write_review(self.run, self.run / 'report')


if __name__ == '__main__':
    unittest.main()
