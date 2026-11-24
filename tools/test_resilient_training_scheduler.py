from pathlib import Path
import tempfile
import unittest

import overnight_fixed_training as fixed
from resilient_training_scheduler import Scheduler, WorkWatch, recovery_action, validate_final, final_reward_profile
from resilient_training_test_helpers import FakeOwned, fixture, reset


class RecoveryTests(unittest.TestCase):
    def test_final_reward_contract_is_bound_and_does_not_mix_old_results(self):
        checkpoint = {'config': {'reward_profile': 'resource_value_v3'}}
        self.assertEqual(final_reward_profile(checkpoint, {}), 'resource_value_v3')
        self.assertEqual(final_reward_profile(checkpoint, {'one': {}}, 'resource_value_v3'), 'resource_value_v3')
        with self.assertRaises(ValueError):
            final_reward_profile(checkpoint, {'one': {}})
        with self.assertRaises(ValueError):
            final_reward_profile(checkpoint, {}, 'resource_value_v2')
        self.assertEqual(final_reward_profile({'config': {'reward_profile': 'resource_value_v1'}}, {'old': {}}), 'resource_value_v1')

    def test_committed_target_is_adopted_even_when_process_failed(self):
        lane = dict(recoveries=0, failures=0, last_commit=2)
        self.assertEqual(recovery_action(lane, committed=3, target=3, max_recoveries=16,
                                        consecutive=2), 'committed')
        self.assertEqual(lane['recoveries'], 0)

    def test_repeated_failure_retires_but_commit_resets_consecutive_count(self):
        lane = dict(recoveries=0, failures=0, last_commit=2)
        self.assertEqual(recovery_action(lane, 2, 3, 16, 2), 'retry')
        self.assertEqual(recovery_action(lane, 2, 3, 16, 2), 'retry')
        self.assertEqual(recovery_action(lane, 2, 3, 16, 2), 'retire')
        lane = dict(recoveries=4, failures=2, last_commit=1)
        self.assertEqual(recovery_action(lane, 2, 3, 16, 2), 'retry')
        self.assertEqual(lane['failures'], 1)
        lane['recoveries'] = 16
        self.assertEqual(recovery_action(lane, 2, 3, 16, 2), 'retire')

    def test_heartbeat_phase_churn_and_bad_reads_are_not_work(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            now = [0.]
            watch = WorkWatch(root/'activity.json', root/'checkpoint.json', lambda: now[0], 300, 1800)
            for phase in ('rollouts', 'optimizer_update', 'development_evaluation'):
                fixed.persist(root/'activity.json', dict(phase=phase, finished_episodes=0, native_ticks=0))
                now[0] += 100
                self.assertIsNone(watch.poll())
            (root/'activity.json').write_bytes(b'incomplete')
            now[0] = 301
            self.assertEqual(watch.poll(), 'no_native_or_commit_progress')

    def test_real_episode_progress_and_commit_advance_age_but_cannot_beat_runtime_bound(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            now = [0.]
            watch = WorkWatch(root/'activity.json', root/'checkpoint.json', lambda: now[0], 300, 600)
            for n in (1, 2):
                now[0] = n*250
                fixed.persist(root/'activity.json', dict(phase='rollouts', finished_episodes=n, native_ticks=n*10))
                self.assertIsNone(watch.poll())
            now[0] = 601
            self.assertEqual(watch.poll(), 'attempt_awake_limit')

    def test_multi_update_chunk_counts_real_work_after_phase_counters_reset(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            now = [0.]
            watch = WorkWatch(root/'activity.json', root/'checkpoint.json', lambda: now[0], 300, 1800)
            fixed.persist(root/'activity.json', dict(phase='rollouts', finished_episodes=10, native_ticks=100))
            watch.poll()
            now[0] = 250
            fixed.persist(root/'checkpoint.json', dict(completed_iterations=1))
            watch.poll()
            for t, count in ((350, 1), (450, 2), (551, 3)):
                now[0] = t
                fixed.persist(root/'activity.json', dict(phase='rollouts', finished_episodes=count, native_ticks=count*10))
                self.assertIsNone(watch.poll())

    def test_final_result_binds_policy_case_seed_side_and_resource_validity(self):
        expected = dict(policy_sha256='actor', scenario_sha256='case', seed=7, side=0)
        outcome = dict(policy_sha256='actor', seed=7, side=0, operation='evaluate',
            outcome_valid=True, resource_valid=True, score=10., success=False,
            bundle_inputs=[dict(role='pipeline_scenario', sha256='case')])
        self.assertEqual(validate_final(outcome, expected)['score'], 10.)
        for changes in ({'seed': 8}, {'side': 1}, {'policy_sha256': 'other'},
                        {'score': float('nan')}, {'outcome_valid': False},
                        {'bundle_inputs': [dict(role='pipeline_scenario', sha256='other')]}):
            with self.subTest(changes=changes), self.assertRaises(ValueError):
                validate_final(outcome | changes, expected)


class SchedulerTests(unittest.TestCase):
    def setUp(self):
        reset()

    def drive(self, scheduler, clock, limit=30):
        for _ in range(limit):
            if scheduler.tick():
                return
            clock[0] += 1
        self.fail('scheduler did not terminate')

    def test_commits_independent_reserve_and_complete_paired_finals(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            clock = [1.]
            scheduler = Scheduler(root, fixture(root), clock=lambda: clock[0], wall=lambda: clock[0], factory=FakeOwned)
            try:
                self.drive(scheduler, clock)
                self.assertEqual([lane['stage'] for lane in scheduler.state['lanes']], ['completed', 'completed'])
                self.assertEqual([lane['last_commit'] for lane in scheduler.state['lanes']], [3, 3])
                self.assertEqual(scheduler.state['attempts'], 10)
                self.assertFalse(scheduler.state['blocked'])
            finally:
                scheduler.lock.close()

    def test_scheduler_crash_after_native_commit_adopts_without_repeating(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            manifest = fixture(root, lanes=1)
            clock = [1.]
            scheduler = Scheduler(root, manifest, clock=lambda: clock[0], wall=lambda: clock[0], factory=FakeOwned)
            scheduler.tick()  # native published, scheduler has not collected its exit
            self.assertEqual(scheduler.state['attempts'], 1)
            scheduler.lock.close()
            recovered = Scheduler(root, manifest, clock=lambda: clock[0], wall=lambda: clock[0], factory=FakeOwned)
            try:
                self.assertEqual(recovered.state['lanes'][0]['last_commit'], 1)
                self.assertEqual(recovered.state['attempts'], 1)
                self.drive(recovered, clock)
                self.assertEqual(recovered.state['attempts'], 5)
            finally:
                recovered.lock.close()

    def test_repeated_hang_moves_capacity_to_reserve_and_preserves_charges(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            manifest = fixture(root)
            clock = [1.]
            FakeOwned.modes = {'lane-00': 'hang'}
            scheduler = Scheduler(root, manifest, clock=lambda: clock[0], wall=lambda: clock[0], factory=FakeOwned)
            try:
                for _ in range(20):
                    if scheduler.tick():
                        break
                    clock[0] += 302
                self.assertTrue(scheduler.state['terminal'])
                self.assertEqual(scheduler.state['lanes'][0]['stage'], 'failed')
                self.assertEqual(scheduler.state['lanes'][1]['stage'], 'completed')
                self.assertEqual(scheduler.state['lanes'][1]['last_commit'], 3)
                self.assertEqual(scheduler.state['attempts'], 8)
                self.assertTrue(all(job.cleaned for job in FakeOwned.starts))
            finally:
                scheduler.lock.close()

    def test_72_hour_wall_cutoff_stops_training_then_evaluates_checkpoint(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            manifest = fixture(root, lanes=1)
            clock = [1.]
            scheduler = Scheduler(root, manifest, clock=lambda: clock[0], wall=lambda: clock[0], factory=FakeOwned)
            try:
                scheduler.tick()
                scheduler.tick()  # gate is committed, next update is pending
                clock[0] = 259201.
                self.drive(scheduler, clock)
                self.assertEqual(scheduler.state['lanes'][0]['stage'], 'completed')
                self.assertEqual(scheduler.state['lanes'][0]['training_reason'], 'training_deadline')
                self.assertLessEqual(scheduler.state['training_attempts'], 2)
            finally:
                scheduler.lock.close()

    def test_failed_continuation_still_has_held_out_evaluation(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            manifest = fixture(root, lanes=1)
            clock = [1.]
            FakeOwned.modes = {'--gradient-resume': 'fail'}
            scheduler = Scheduler(root, manifest, clock=lambda: clock[0], wall=lambda: clock[0], factory=FakeOwned)
            try:
                self.drive(scheduler, clock)
                lane = scheduler.state['lanes'][0]
                self.assertEqual(lane['last_commit'], 1)
                self.assertEqual(lane['stage'], 'completed')
                self.assertEqual(lane['training_reason'], 'process_failed')
                self.assertEqual(len(lane['final_results']), 2)
            finally:
                scheduler.lock.close()

    def test_final_results_survive_scheduler_crash_without_repeating_valid_pair(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            manifest = fixture(root, lanes=1, iterations=1)
            clock = [1.]
            scheduler = Scheduler(root, manifest, clock=lambda: clock[0], wall=lambda: clock[0], factory=FakeOwned)
            scheduler.tick()
            scheduler.tick()  # publishes both final native results
            before = scheduler.state['attempts']
            scheduler.lock.close()
            recovered = Scheduler(root, manifest, clock=lambda: clock[0], wall=lambda: clock[0], factory=FakeOwned)
            try:
                self.drive(recovered, clock)
                self.assertEqual(recovered.state['attempts'], before)
                self.assertEqual(len(recovered.state['lanes'][0]['final_results']), 2)
            finally:
                recovered.lock.close()

    def test_unknown_cleanup_never_allows_replacement(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            manifest = fixture(root)
            clock = [1.]
            scheduler = Scheduler(root, manifest, clock=lambda: clock[0], wall=lambda: clock[0], factory=FakeOwned)
            try:
                scheduler.tick()
                def unknown():
                    raise RuntimeError('cleanup unknown')
                FakeOwned.starts[0].stop = unknown
                with self.assertRaisesRegex(RuntimeError, 'cleanup unknown'):
                    scheduler.tick()
                self.assertEqual(scheduler.state['attempts'], 1)
                self.assertEqual(len(FakeOwned.starts), 1)
                self.assertEqual(len(scheduler.state['pending']), 1)
            finally:
                scheduler.lock.close()

    def test_recovering_lane_backoff_does_not_activate_and_starve_reserve(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            manifest = fixture(root, lanes=2, iterations=3)
            clock = [1.]
            FakeOwned.modes = {'lane-00': 'fail'}
            scheduler = Scheduler(root, manifest, clock=lambda: clock[0], wall=lambda: clock[0], factory=FakeOwned)
            try:
                scheduler.tick()  # launches lane 0 (attempt 1, exits 1 with no checkpoint)
                scheduler.tick()  # collects failure -> lane 0 enters recovering, retry_at = clock + 2 = 3.0
                self.assertEqual(scheduler.state['lanes'][0]['stage'], 'recovering')
                self.assertEqual(scheduler.state['lanes'][1]['stage'], 'reserve')
                FakeOwned.modes = {}
                clock[0] = 2.0
                scheduler.tick()  # during backoff (2.0 < 3.0), reserve lane 1 must NOT activate
                self.assertEqual(scheduler.state['lanes'][1]['stage'], 'reserve')
                self.assertEqual(scheduler.state['lanes'][1]['startups'], 0)
                clock[0] = 3.0
                scheduler.tick()  # lane 0 retries and resumes; lane 1 must still stay reserve
                self.assertEqual(scheduler.state['lanes'][0]['stage'], 'training')
                self.assertEqual(scheduler.state['lanes'][1]['stage'], 'reserve')
                self.assertEqual(scheduler.state['lanes'][1]['startups'], 0)
                self.drive(scheduler, clock)
                self.assertEqual(scheduler.state['lanes'][0]['stage'], 'completed')
                self.assertEqual(scheduler.state['lanes'][0]['last_commit'], 3)
                self.assertEqual(scheduler.state['lanes'][1]['stage'], 'completed')
                self.assertEqual(scheduler.state['lanes'][1]['last_commit'], 3)
            finally:
                scheduler.lock.close()

    def test_gate_retires_lane_when_first_update_exceeds_max_dev_score_drop(self):
        import json as _json

        class DevDropFakeOwned(FakeOwned):
            def __init__(self, argv, cwd, folder, **kwargs):
                super().__init__(argv, cwd, folder, **kwargs)
                if '--gradient-config' in argv and self.code == 0:
                    run = Path(argv[argv.index('--out')+1])
                    lines = (run/'training.jsonl').read_text().splitlines()
                    row = _json.loads(lines[-1])
                    # initial-state.json sets best_development_score = 100.0; drop -50.0 exceeds 31.25.
                    row['development_score'] = 50.0
                    (run/'training.jsonl').write_text(_json.dumps(row)+'\n')

        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            manifest = fixture(root, lanes=1, iterations=3)
            manifest['controls']['max_dev_score_drop'] = 31.25
            clock = [1.]
            scheduler = Scheduler(root, manifest, clock=lambda: clock[0], wall=lambda: clock[0], factory=DevDropFakeOwned)
            try:
                self.drive(scheduler, clock)
                lane = scheduler.state['lanes'][0]
                self.assertEqual(lane['stage'], 'failed')
                self.assertFalse(lane['gate'])
                self.assertEqual(lane['training_reason'], 'headroom_gate_failed')
                gate_doc = fixed.read(root/'lanes'/'lane-00'/'headroom-gate.json')
                self.assertFalse(gate_doc['passed'])
                self.assertFalse(gate_doc['checks']['development_non_regression'])
                self.assertAlmostEqual(gate_doc['development_score_delta'], -50.0)
            finally:
                scheduler.lock.close()


if __name__ == '__main__':
    unittest.main()
