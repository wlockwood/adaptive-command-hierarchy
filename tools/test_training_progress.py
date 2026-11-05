"""Resource budgets count completed work, not a live telemetry heartbeat."""
import importlib.util
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import Mock, patch

import test_procedural_training as existing
from test_procedural_training import Clock, Child, nightly


def activity(finished=0, elapsed=1, phase='rollouts', **extra):
    return dict(phase=phase, finished_episodes=finished, completed_episodes=finished,
                total_episodes=10, native_ticks=finished*100, elapsed_seconds=elapsed,
                joined=False, active_workers=1, worker_capacity=32, **extra)


class TrainingProgress(unittest.TestCase):
    def test_live_heartbeat_does_not_reset_work_progress_timeout(self):
        with tempfile.TemporaryDirectory() as tmp:
            path=Path(tmp)/'activity.json';clock=Clock()
            guard=nightly.ProgressWatchdog(path,stall_seconds=5,batch_seconds=20,clock=clock)
            for second in range(6):
                clock.value=second;nightly.persist(path,activity(9,elapsed=second+1))
                reason=guard.check()
            self.assertEqual(reason['reason'],'no_episode_progress')
            self.assertEqual(reason['seconds_without_progress'],5)
            self.assertEqual(reason['activity']['active_workers'],1)

    def test_completed_episode_and_new_phase_reset_progress_clock(self):
        with tempfile.TemporaryDirectory() as tmp:
            path=Path(tmp)/'activity.json';clock=Clock()
            guard=nightly.ProgressWatchdog(path,stall_seconds=5,batch_seconds=30,clock=clock)
            for t,value in [(0,activity()),(4,activity(1,5)),(8,activity(0,1,'development')),
                            (12,activity(0,1,'rollouts')),(16,activity(0,.1,'rollouts'))]:
                clock.value=t;nightly.persist(path,value);self.assertIsNone(guard.check())
            clock.value=21;nightly.persist(path,activity(0,5.1,'rollouts'))
            self.assertEqual(guard.check()['reason'],'no_episode_progress')

    def test_optional_missing_corrupt_or_wrong_shape_telemetry_uses_only_hard_limit(self):
        for contents in [None,'{','[]','null','{}','{"finished_episodes":"bad"}']:
            with self.subTest(contents=contents),tempfile.TemporaryDirectory() as tmp:
                path=Path(tmp)/'activity.json';clock=Clock()
                guard=nightly.ProgressWatchdog(path,stall_seconds=5,batch_seconds=20,clock=clock)
                if contents is not None:path.write_text(contents)
                clock.value=10;self.assertIsNone(guard.check())
                clock.value=20;self.assertEqual(guard.check()['reason'],'batch_time_limit')

    def test_optional_read_failure_cannot_trigger_stall_from_last_good_snapshot(self):
        with tempfile.TemporaryDirectory() as tmp:
            path=Path(tmp)/'activity.json';clock=Clock()
            guard=nightly.ProgressWatchdog(path,stall_seconds=5,batch_seconds=20,clock=clock)
            nightly.persist(path,activity());guard.check()
            clock.value=10
            with patch.object(nightly.telemetry,'read_optional',return_value=(None,{'type':'PermissionError'})):
                self.assertIsNone(guard.check())

    def test_progress_does_not_extend_absolute_batch_budget(self):
        with tempfile.TemporaryDirectory() as tmp:
            path=Path(tmp)/'activity.json';clock=Clock()
            guard=nightly.ProgressWatchdog(path,stall_seconds=5,batch_seconds=4,clock=clock)
            for t in range(5):
                clock.value=t;nightly.persist(path,activity(t,t+1));reason=guard.check()
            self.assertEqual(reason['reason'],'batch_time_limit')

    def test_previous_child_activity_is_ignored_until_fresh_snapshot(self):
        with tempfile.TemporaryDirectory() as tmp:
            path=Path(tmp)/'activity.json';clock=Clock();nightly.persist(path,activity(9,1000))
            guard=nightly.ProgressWatchdog(path,stall_seconds=5,batch_seconds=30,clock=clock)
            self.assertIsNone(guard.check())
            clock.value=10;self.assertIsNone(guard.check())
            nightly.persist(path,activity(0,1));self.assertIsNone(guard.check())
            clock.value=15;nightly.persist(path,activity(0,6))
            self.assertEqual(guard.check()['reason'],'no_episode_progress')

    def test_optin_limits_are_frozen_and_resume_refuses_overrides(self):
        with tempfile.TemporaryDirectory() as tmp:
            root=existing.ProceduralTraining().prepare_controls(Path(tmp),Mock(),stall_seconds=300,batch_seconds=1800)
            plan=nightly.read(root/'plan.json')
            self.assertEqual(plan['watchdog'],{'stall_seconds':300,'batch_seconds':1800})
            nightly.verify_files(plan['frozen_sha256'])
        for option in ('--stall-seconds','--batch-seconds'):
            with self.subTest(option=option),patch.object(nightly.sys,'argv',['controller','--resume','missing',option,'1']):
                with __import__('contextlib').redirect_stderr(__import__('io').StringIO()),self.assertRaises(SystemExit) as error:nightly.main()
                self.assertEqual(error.exception.code,2)

    def test_owned_child_stopped_with_explicit_watchdog_receipt(self):
        with tempfile.TemporaryDirectory() as tmp:
            exe=Path(tmp)/'trainer';exe.write_bytes(b'fake');clock=Clock();child=Child()
            guard=nightly.ProgressWatchdog(Path(tmp)/'absent',stall_seconds=2,batch_seconds=3,clock=clock)
            result=nightly.run_owned([str(exe)],Path(tmp)/'job',100,clock=clock,sleep=clock.sleep,
                popen=lambda *a,**k:child,attach=lambda p:None,watchdog=guard)
            self.assertTrue(child.terminated)
            self.assertFalse(result['deadline_reached'])
            self.assertEqual(result['status'],'watchdog_stopped')
            self.assertEqual(result['watchdog']['reason'],'batch_time_limit')
            self.assertEqual(result['actual_exit_code'],37)

    def test_deadline_takes_precedence_over_watchdog(self):
        with tempfile.TemporaryDirectory() as tmp:
            exe=Path(tmp)/'trainer';exe.write_bytes(b'fake');clock=Clock();child=Child()
            guard=nightly.ProgressWatchdog(Path(tmp)/'absent',stall_seconds=2,batch_seconds=3,clock=clock)
            result=nightly.run_owned([str(exe)],Path(tmp)/'job',3,clock=clock,sleep=clock.sleep,
                popen=lambda *a,**k:child,attach=lambda p:None,watchdog=guard)
            self.assertTrue(result['deadline_reached']);self.assertEqual(result['status'],'exited')

    def test_watchdog_abandons_incomplete_batch_without_committing_it(self):
        with tempfile.TemporaryDirectory() as tmp:
            c=existing.ProceduralTraining().campaign(tmp)
            c.state['completed']=[{'index':3,'run':'previous-committed'}]
            c.state['pending']['index']=4;c.state['next_batch']=4
            receipt={'status':'watchdog_stopped','actual_exit_code':37,'watchdog':{'reason':'no_episode_progress'}}
            c.abandon_stalled_batch(receipt)
            self.assertIsNone(c.state['pending']);self.assertEqual(c.state['next_batch'],5)
            self.assertEqual(c.state['completed'],[{'index':3,'run':'previous-committed'}])
            self.assertEqual(c.state['abandoned_batches'][0]['receipt'],receipt)
            self.assertEqual(c.state['consecutive_stalls'],1)
            self.assertTrue((Path(tmp)/'learning/checkpoint.json').exists())

    def test_recovery_of_watchdog_receipt_never_replays_stuck_batch(self):
        with tempfile.TemporaryDirectory() as tmp:
            receipt={'status':'watchdog_stopped','actual_exit_code':37,'watchdog':{'reason':'batch_time_limit'}}
            c=existing.ProceduralTraining().campaign(tmp,receipt)
            c.state['next_batch']=0;c.recover()
            self.assertIsNone(c.state['pending']);self.assertEqual(c.state['next_batch'],1)
            self.assertEqual(len(c.state['abandoned_batches']),1)

    def test_three_consecutive_watchdogs_stop_instead_of_endless_failed_training(self):
        with tempfile.TemporaryDirectory() as tmp:
            c=existing.ProceduralTraining().campaign(tmp);c.lock=Mock();c.verify=Mock();c.recover=Mock()
            c.state['consecutive_stalls']=3
            c.plan.update(deadline_epoch=100,minimum_free_bytes=0,maximum_artifact_bytes=10**9)
            with patch.object(nightly.time,'time',return_value=1),patch.object(nightly,'run_owned') as owned:
                self.assertEqual(c.run(),1)
            owned.assert_not_called();self.assertEqual(c.state['stop_reason'],'repeated_stalls')

    def test_successful_commit_resets_consecutive_stalls(self):
        with tempfile.TemporaryDirectory() as tmp:
            c=existing.ProceduralTraining().campaign(tmp,iterations=1);c.state['consecutive_stalls']=2
            c.finish({'actual_exit_code':0,'status':'exited'})
            self.assertEqual(c.state['consecutive_stalls'],0)

    def test_resource_limits_are_validated_before_preparation(self):
        for stall,batch in [(-1,30),(1,0),(float('nan'),30),(1,float('inf')),(True,30)]:
            with self.subTest(stall=stall,batch=batch),tempfile.TemporaryDirectory() as tmp:
                with self.assertRaisesRegex(ValueError,'watchdog|stall|batch'):
                    existing.ProceduralTraining().prepare_controls(Path(tmp),Mock(),stall_seconds=stall,batch_seconds=batch)
                self.assertFalse((Path(tmp)/'campaign').exists())


if __name__=='__main__':unittest.main()
