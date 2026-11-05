import importlib.util
from pathlib import Path
import tempfile
import unittest
from unittest.mock import Mock, patch

SPEC=importlib.util.spec_from_file_location('hybrid_launcher',Path(__file__).with_name('launch-hybrid-training.py'))
launch=importlib.util.module_from_spec(SPEC);SPEC.loader.exec_module(launch)


class HybridLauncher(unittest.TestCase):
    def test_source_checkpoint_hash_survives_prelaunch_compaction(self):
        import json,hashlib
        with tempfile.TemporaryDirectory() as tmp:
            root=Path(tmp);ready=root/'ready';ready.mkdir()
            checkpoint=root/'old-checkpoint.json';checkpoint.write_bytes(b'old checkpoint')
            expected=hashlib.sha256(checkpoint.read_bytes()).hexdigest()
            profile=dict(input_sha256={},trainer='trainer',catalog='catalog',pools='pools',sampling_config='sampling',
                workers=4,seed=7,update_episodes=4,panel_cases=4,job_seconds=30,evaluation_interval_seconds=3,
                retention=dict(schema=1,enabled=True,history_root=str(root/'history'),history_limit_bytes=1000000))
            (ready/'profile.json').write_text(json.dumps(profile))
            selected=dict(source_campaign=str(root/'old'),source_checkpoint=str(checkpoint),actor={'actor':'weights'},actor_sha256='hash')
            def compact(*args,**kwargs):
                checkpoint.unlink()
                return dict(status='within_budget',retained_bytes=0)
            with patch.object(launch.sys,'argv',['launch','--prepared-dir',str(ready),'--hours','1','--pin']), \
                 patch.object(launch.training_sources,'select_source',return_value=selected), \
                 patch.object(launch.subprocess,'run',return_value=Mock(returncode=0,stdout='0')), \
                 patch('training_history.compact_managed_sessions',side_effect=compact), \
                 patch.object(launch,'run_owned_controller',return_value=0),patch.object(launch,'REPO',root):
                self.assertEqual(launch.main(),0)
            receipt=next((ready/'launches').glob('*/launch.json'))
            self.assertEqual(json.loads(receipt.read_text())['source_checkpoint_sha256'],expected)
            pin=json.loads((root/'history/pins.json').read_text())
            self.assertTrue(any(v['pinned']for v in pin['runs'].values()))

    def test_history_maintenance_reports_progress_before_native_workers_start(self):
        import contextlib
        import json
        import io
        with tempfile.TemporaryDirectory() as tmp:
            root=Path(tmp);ready=root/'ready';ready.mkdir()
            profile=dict(input_sha256={},trainer='trainer',catalog='catalog',pools='pools',sampling_config='sampling',
                workers=4,seed=7,update_episodes=4,panel_cases=4,job_seconds=30,evaluation_interval_seconds=3,
                retention=dict(schema=1,enabled=True,history_root=str(root/'history'),history_limit_bytes=1000000))
            (ready/'profile.json').write_text(json.dumps(profile))
            selected=dict(source_campaign=None,source_checkpoint=None,actor={'actor':'weights'},actor_sha256='hash')
            order=[]
            def compact(*args,**kwargs):
                order.append('maintenance')
                kwargs['progress'](dict(phase='account_run',run='r1'))
                return dict(status='within_budget',retained_bytes=0)
            def controller(command):
                order.append('controller');return 0
            out=io.StringIO()
            with patch.object(launch.sys,'argv',['launch','--prepared-dir',str(ready),'--hours','1']), \
                 patch.object(launch.training_sources,'select_source',return_value=selected), \
                 patch.object(launch.subprocess,'run',return_value=Mock(returncode=0,stdout='0')), \
                 patch('training_history.compact_managed_sessions',side_effect=compact), \
                 patch.object(launch,'run_owned_controller',side_effect=controller),patch.object(launch,'REPO',root), \
                 contextlib.redirect_stdout(out):
                self.assertEqual(launch.main(),0)
            self.assertEqual(order,['maintenance','controller'])
            self.assertRegex(out.getvalue(),r'history maintenance \+\d+s: account_run run=r1')

    def refused_launch(self,maintenance):
        import json
        with tempfile.TemporaryDirectory() as tmp:
            root=Path(tmp);ready=root/'ready';ready.mkdir()
            profile=dict(input_sha256={},trainer='trainer',catalog='catalog',pools='pools',sampling_config='sampling',
                workers=4,seed=7,update_episodes=4,panel_cases=4,job_seconds=30,evaluation_interval_seconds=3,
                retention=dict(schema=1,enabled=True,history_root=str(root/'history'),history_limit_bytes=1000000))
            (ready/'profile.json').write_text(json.dumps(profile))
            selected=dict(source_campaign=None,source_checkpoint=None,actor={'actor':'weights'},actor_sha256='hash')
            controller=Mock(return_value=0)
            with patch.object(launch.sys,'argv',['launch','--prepared-dir',str(ready),'--hours','1']),                  patch.object(launch.training_sources,'select_source',return_value=selected),                  patch.object(launch.subprocess,'run',return_value=Mock(returncode=0,stdout='0')),                  patch('training_history.compact_managed_sessions',return_value=maintenance),                  patch.object(launch,'run_owned_controller',controller),patch.object(launch,'REPO',root):
                with self.assertRaisesRegex(ValueError,'history budget blocked'):
                    launch.main()
            controller.assert_not_called()
            return list((ready/'launches').glob('*/launch.json'))

    def test_next_launch_maintenance_over_budget_refuses_without_starting_a_controller(self):
        receipts=self.refused_launch(dict(status='no_safe_reclaim',retained_bytes=2000000,accounting_errors=[],
            pending_archives=[],reason='remaining bytes are selected models, original evidence, pins or recent detailed sessions'))
        self.assertEqual(receipts,[],'a refused launch must not leave a launch receipt claiming a run')

    def test_next_launch_history_accounting_error_refuses_without_starting_a_controller(self):
        receipts=self.refused_launch(dict(status='no_safe_reclaim',retained_bytes=10,
            accounting_errors=[dict(run='r',reason='ambiguous Windows path component')],pending_archives=[],
            reason='remaining bytes are selected models, original evidence, pins or recent detailed sessions'))
        self.assertEqual(receipts,[])

    def test_next_launch_pending_archive_refuses_without_starting_a_controller(self):
        self.refused_launch(dict(status='no_safe_reclaim',retained_bytes=10,accounting_errors=[],
            pending_archives=[dict(run='r',archive='a',reason='locked')],
            reason='archive deletion remains pending; release sharing locks/check pins, then retry maintenance or apply its retry_plan'))

    def test_managed_launch_passes_frozen_retention_contract_and_role(self):
        profile=dict(trainer='trainer',catalog='catalog',pools='pools',sampling_config='sampling',seed=7,
            workers=4,update_episodes=4,panel_cases=4,job_seconds=60,evaluation_interval_seconds=10,
            retention={'schema':1,'enabled':True},retention_config='retention.json',role='qualification')
        command=launch.launch_arguments(profile,Path('out'),'actor','cutoff','hybrid')
        self.assertEqual(command[command.index('--retention-config')+1],'retention.json')
        self.assertEqual(command[command.index('--role')+1],'qualification')

    def test_hybrid_and_batch_modes_have_same_total_worker_budget(self):
        profile=dict(trainer='trainer',catalog='catalog',pools='pools',sampling_config='sampling',seed=7,
                     workers=32,update_episodes=32,panel_cases=16,job_seconds=1800,evaluation_interval_seconds=60)
        for mode,expected in [('hybrid',(16,16)),('batch',(32,0))]:
            command=launch.launch_arguments(profile,Path('new-output'),'actor','cutoff',mode)
            actual=tuple(int(command[command.index(flag)+1]) for flag in ('--batch-workers','--pipeline-workers'))
            self.assertEqual(actual,expected)
        with self.assertRaises(ValueError):launch.launch_arguments(profile,Path('out'),'actor','cutoff','other')

    def test_binding_check_is_read_only_and_detects_changes(self):
        with tempfile.TemporaryDirectory() as tmp:
            p=Path(tmp)/'tool';p.write_text('qualified');profile={'input_sha256':{str(p):launch.sha(p)}}
            launch.check_bindings(profile);self.assertEqual(p.read_text(),'qualified')
            p.write_text('changed')
            with self.assertRaisesRegex(ValueError,'changed'):launch.check_bindings(profile)

    def test_attachment_failure_terminates_and_waits_known_controller(self):
        process=Mock();process.poll.return_value=None
        with patch.object(launch.subprocess,'Popen',return_value=process), patch.object(launch.owned,'OwnedJob',side_effect=OSError('attach failed')):
            with self.assertRaisesRegex(OSError,'attach failed'):
                launch.run_owned_controller(['controller'])
        process.terminate.assert_called_once();process.wait.assert_called_once_with(timeout=10)

    def test_already_exited_controller_does_not_attach_or_terminate(self):
        process=Mock();process.poll.return_value=0;process.wait.return_value=0
        with patch.object(launch.subprocess,'Popen',return_value=process), patch.object(launch.owned,'OwnedJob') as attach:
            self.assertEqual(launch.run_owned_controller(['controller']),0)
        attach.assert_not_called();process.terminate.assert_not_called()

    def test_owned_controller_job_is_closed_on_success(self):
        process=Mock();process.poll.return_value=None;process.wait.return_value=0
        job=Mock()
        with patch.object(launch.subprocess,'Popen',return_value=process), patch.object(launch.owned,'OwnedJob',return_value=job):
            self.assertEqual(launch.run_owned_controller(['controller']),0)
        job.close.assert_called_once()

    def test_attachment_failure_after_child_exit_still_reaps_child(self):
        process=Mock();process.poll.side_effect=[None,0]
        with patch.object(launch.subprocess,'Popen',return_value=process), patch.object(launch.owned,'OwnedJob',side_effect=OSError('attach failed')):
            with self.assertRaises(OSError):launch.run_owned_controller(['controller'])
        process.terminate.assert_not_called();process.wait.assert_called_once_with(timeout=10)

    def test_attachment_failure_kills_child_if_termination_times_out(self):
        process=Mock();process.poll.return_value=None
        process.wait.side_effect=[launch.subprocess.TimeoutExpired('controller',10),-9]
        with patch.object(launch.subprocess,'Popen',return_value=process), patch.object(launch.owned,'OwnedJob',side_effect=OSError('attach failed')):
            with self.assertRaises(OSError):launch.run_owned_controller(['controller'])
        process.kill.assert_called_once();self.assertEqual(process.wait.call_count,2)


if __name__=='__main__':unittest.main()
