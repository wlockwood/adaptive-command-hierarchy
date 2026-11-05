"""Controller boundaries and scheduling behavior with controlled native jobs."""
import importlib.util
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import Mock
from hybrid_scheduler import PipelineQueue, SlotBudget

SPEC=importlib.util.spec_from_file_location('hybrid',Path(__file__).with_name('run-hybrid-training.py'))
h=importlib.util.module_from_spec(SPEC);SPEC.loader.exec_module(h)


class HybridTraining(unittest.TestCase):
    def test_many_committed_updates_keep_no_consumed_raw_data_and_resume_counts_once(self):
        with tempfile.TemporaryDirectory() as tmp:
            root=Path(tmp)/'run';root.mkdir();c=self.controller(root)
            c.plan['retention']=dict(schema=1,enabled=True,soft_bytes=1024,hard_bytes=1024*1024,history_root=str(Path(tmp)/'history'))
            c.state['completed_jobs']=0;c.configure_storage();c.save=lambda:h.HybridController.save(c)
            c.registry=h.CandidateRegistry(root,['case0'])
            snapshot=root/'snapshot.json';snapshot.write_bytes(b'initial snapshot')
            c.pipeline=PipelineQueue(snapshot,h.sha(snapshot),2)
            reclaimed=0
            for version in range(1,21):
                for offset in range(2):
                    job=f'pipeline-rollout-{version:04d}-{offset}';folder=root/'jobs'/job;output=folder/'output'
                    h.persist(folder/'start-process.json',dict(pid=42))
                    h.persist(folder/'final-process.json',dict(pid=42,actual_exit_code=0,exit_observation='owned Popen.wait() return value'))
                    h.persist(output/'experience.json',dict(decisions=list(range(200))))
                    reclaimed+=(output/'experience.json').stat().st_size
                    h.persist(output/'result.json',dict(schema_version=1,operation='rollout',job_id=job,
                        snapshot_sha256=h.sha(snapshot),native_ticks=30))
                    meta=dict(id=job,kind='rollout',branch='pipeline',folder=str(folder),output=str(output),request={'snapshot':str(snapshot)})
                    c.succeeded(meta);c.save();c.retention_after_job(meta)
                    self.assertTrue((output/'experience.json').exists())
                c.pipeline.begin_update();c.save()
                folder=root/'jobs'/f'pipeline-update-{version}';output=folder/'output'
                h.persist(output/'checkpoint.json',{'version':version});h.persist(output/'actor.json',{'native':'actor'})
                h.persist(output/'result.json',dict(schema_version=1,operation='update',model_version=version,
                    checkpoint_sha256=h.sha(output/'checkpoint.json'),actor_sha256=h.sha(output/'actor.json')))
                c.succeeded(dict(id=folder.name,kind='update',branch='pipeline',folder=str(folder),output=str(output)))
                c.save();c.retention_after_job(dict(kind='update',folder=str(folder),output=str(output)))
                snapshot=output/'checkpoint.json'
                self.assertEqual(c.retention.summary()['pending_files'],0)
                self.assertFalse(list((root/'jobs').glob('pipeline-rollout-*/output/experience.json')))
            self.assertEqual(c.pipeline.state['updates'],20)
            self.assertEqual(c.pipeline.state['used_episodes'],40)
            self.assertEqual(c.retention.summary()['reclaimed_bytes'],reclaimed)
            candidate=next(iter(c.registry.snapshot()['candidates'].values()))
            self.assertIn(Path(candidate['actor']),c.storage.sizes)
            self.assertIn(Path(candidate['checkpoint']),c.storage.sizes)
            c.configure_storage();c.retention_after_job()
            self.assertEqual(c.pipeline.state['updates'],20)
            self.assertEqual(c.retention.summary()['reclaimed_bytes'],reclaimed)

    def test_recovered_result_without_owned_exit_receipt_is_retained_not_fatal(self):
        with tempfile.TemporaryDirectory() as tmp:
            root=Path(tmp)/'run';root.mkdir();c=self.controller(root)
            c.plan['retention']=dict(schema=1,enabled=True,soft_bytes=1024,hard_bytes=1024*1024,history_root=str(Path(tmp)/'history'))
            c.state['completed_jobs']=0;c.configure_storage();c.save=lambda:h.HybridController.save(c)
            snapshot=root/'snapshot.json';snapshot.write_bytes(b'old snapshot')
            job='pipeline-rollout-00000001';folder=root/'jobs'/job;output=folder/'output'
            h.persist(folder/'start-process.json',dict(pid=42))
            h.persist(output/'result.json',dict(schema_version=1,operation='rollout',snapshot_sha256=h.sha(snapshot),job_id=job,native_ticks=30))
            h.persist(output/'experience.json',dict(decisions=[1,2,3]))
            meta=dict(id=job,kind='rollout',branch='pipeline',folder=str(folder),output=str(output),request={'snapshot':str(snapshot)})
            c.succeeded(meta);c.save();c.retention_after_job(meta)
            self.assertTrue((output/'experience.json').exists())
            self.assertTrue(c.state['retention_unreclaimable'])

    def test_launch_accounts_new_request_bytes(self):
        from unittest.mock import patch
        with tempfile.TemporaryDirectory() as tmp:
            root=Path(tmp)/'run';root.mkdir();c=self.controller(root)
            c.plan.update(trainer='trainer',deadline_epoch=1e12,retention=dict(schema=1,enabled=True,
                soft_bytes=1024,hard_bytes=1024*1024,history_root=str(Path(tmp)/'history')))
            c.state['max_observed_slots']=0;c.configure_storage()
            with patch.object(h,'OwnedTask'):
                h.HybridController.launch(c,'evaluate','pipeline',{'policy':'actor','scenario':'case'})
            request=next((root/'requests').glob('*.json'))
            self.assertIn(request,c.storage.sizes)

    def test_durable_stale_rollout_is_reclaimed_without_changing_legacy_default(self):
        with tempfile.TemporaryDirectory() as tmp:
            root=Path(tmp)/'run';root.mkdir();c=self.controller(root)
            c.plan['retention']=dict(schema=1,enabled=True,soft_bytes=1024,hard_bytes=1024*1024,history_root=str(Path(tmp)/'history'))
            c.state['completed_jobs']=0;c.configure_storage()
            c.save=lambda:h.HybridController.save(c)
            snapshot=root/'snapshot.json';snapshot.write_bytes(b'old snapshot')
            job='pipeline-rollout-00000001';folder=root/'jobs'/job;output=folder/'output'
            h.persist(folder/'start-process.json',dict(pid=42))
            h.persist(folder/'final-process.json',dict(pid=42,actual_exit_code=0,exit_observation='owned Popen.wait() return value'))
            h.persist(output/'result.json',dict(schema_version=1,operation='rollout',snapshot_sha256=h.sha(snapshot),job_id=job,native_ticks=30))
            h.persist(output/'experience.json',dict(decisions=[1,2,3]))
            meta=dict(id=job,kind='rollout',branch='pipeline',folder=str(folder),output=str(output),request={'snapshot':str(snapshot)})
            c.succeeded(meta);c.save();c.retention_after_job(meta)
            self.assertFalse((output/'experience.json').exists())
            self.assertTrue((output/'result.json').exists())
            self.assertEqual(c.retention.summary()['pending_files'],0)
            self.assertGreater(c.retention.summary()['reclaimed_bytes'],0)
            self.assertFalse(c.state['retention_commits'])

    def test_storage_pressure_still_allows_a_ready_learner(self):
        with tempfile.TemporaryDirectory() as tmp:
            c=self.controller(tmp);c.storage_pressure=True
            c.pipeline.complete('a','hash0','a.json',1);c.pipeline.complete('b','hash0','b.json',1)
            c.schedule_pipeline()
            self.assertEqual(c.launch.call_args.args[0],'update')

    def test_storage_pressure_stops_extra_rollouts_while_existing_work_can_finish(self):
        with tempfile.TemporaryDirectory() as tmp:
            c=self.controller(tmp);c.storage_pressure=True
            c.state['active']['old']={'kind':'rollout','branch':'pipeline'}
            c.schedule_pipeline();c.launch.assert_not_called()

    def test_first_job_request_creates_its_parent_directory(self):
        with tempfile.TemporaryDirectory() as tmp:
            path=Path(tmp)/'new/request.json';h.persist(path,{'operation':'initialize'})
            self.assertEqual(h.read(path),{'operation':'initialize'})
    def controller(self,tmp):
        c=h.HybridController.__new__(h.HybridController);c.root=Path(tmp)
        c.plan={'pipeline_workers':2,'batch_workers':2,'job_seconds':20,'evaluation_interval_seconds':0}
        c.state={'active':{},'sequence':0,'disabled':{},'failed_jobs':[],'failure_streaks':{},'pipeline_case_sequence':0,'pipeline_bundle':0}
        c.pipeline=PipelineQueue('snapshot0','hash0',2);c.registry=Mock();c.registry.pending.return_value=[]
        c.running={};c.budget=SlotBudget({'batch':2,'pipeline':2});c.save=Mock()
        c.next_case=Mock(return_value=('scenario',7));c.launch=Mock();c.next_evaluation=Mock(return_value=None)
        return c
    def test_pipeline_refills_available_slots_without_waiting_for_other_match(self):
        with tempfile.TemporaryDirectory() as tmp:
            c=self.controller(tmp);c.budget.acquire('slow','pipeline')
            c.schedule_pipeline();c.launch.assert_called_once()
            self.assertEqual(c.launch.call_args.args[0],'rollout')
            self.assertEqual(c.launch.call_args.args[1],'pipeline')
    def test_ready_update_uses_free_slot_ahead_of_more_matches(self):
        with tempfile.TemporaryDirectory() as tmp:
            c=self.controller(tmp);c.budget.acquire('slow','pipeline')
            c.pipeline.complete('a','hash0','a.json',1);c.pipeline.complete('b','hash0','b.json',1)
            c.schedule_pipeline()
            self.assertEqual(c.launch.call_args.args[0],'update')
            self.assertEqual(c.launch.call_args.args[2]['experiences'],['a.json','b.json'])
    def test_pipeline_cannot_launch_when_its_slots_are_full(self):
        with tempfile.TemporaryDirectory() as tmp:
            c=self.controller(tmp);c.budget.acquire('a','pipeline');c.budget.acquire('b','pipeline')
            c.schedule_pipeline();c.launch.assert_not_called()
    def test_disabled_pipeline_does_not_launch(self):
        with tempfile.TemporaryDirectory() as tmp:
            c=self.controller(tmp);c.state['disabled']['pipeline']='failed'
            c.schedule_pipeline();c.launch.assert_not_called()
    def test_nonzero_rollout_does_not_abort_batch_branch(self):
        with tempfile.TemporaryDirectory() as tmp:
            c=self.controller(tmp)
            for n in range(3):c.failed({'kind':'rollout','branch':'pipeline','id':str(n)}, {'actual_exit_code':2,'status':'exited'})
            self.assertIn('pipeline',c.state['disabled']);self.assertNotIn('batch',c.state['disabled'])
            self.assertEqual(len(c.state['failed_jobs']),3)
    def test_invalid_budgets_fail_before_output_creation(self):
        for batch,pipeline in [(16,17),(0,0),(-1,16),(True,16),(16,1)]:
            with self.subTest(batch=batch,pipeline=pipeline):
                with self.assertRaises(ValueError):h.validate_budgets(batch,pipeline)

    def test_resume_releases_staged_update_without_a_launched_child(self):
        with tempfile.TemporaryDirectory() as tmp:
            c=self.controller(tmp)
            c.pipeline.complete('a','hash0','a.json',1);c.pipeline.complete('b','hash0','b.json',1)
            c.pipeline.begin_update();c.recover()
            self.assertTrue(c.pipeline.can_update())

    def test_evaluation_queue_is_not_started_when_evaluation_slots_are_full(self):
        with tempfile.TemporaryDirectory() as tmp:
            c=self.controller(tmp);c.state['active']['evaluation']={'kind':'evaluate','branch':'pipeline'}
            c.budget.acquire('evaluation','pipeline');c.schedule_pipeline()
            c.next_evaluation.assert_not_called()

    def test_native_cpu_receipt_accounted_once_even_across_recovery(self):
        with tempfile.TemporaryDirectory() as tmp:
            c=self.controller(tmp);meta={'branch':'pipeline','kind':'rollout'}
            receipt={'cpu_seconds':2.5,'wall_seconds':4.0}
            c.account_resources(meta,receipt);c.account_resources(meta,receipt)
            self.assertEqual(c.state['native_resources']['pipeline']['cpu_seconds'],2.5)
            self.assertEqual(c.state['native_resources']['pipeline']['wall_seconds'],4.0)

    def test_second_evaluation_failure_terminates_candidate_panel(self):
        with tempfile.TemporaryDirectory() as tmp:
            c=self.controller(tmp)
            meta=dict(kind='evaluate',branch='pipeline',candidate_id='candidate',case_id='case')
            c.failed(meta,{'actual_exit_code':2})
            c.registry.fail_evaluation.assert_not_called()
            c.failed(meta,{'actual_exit_code':2})
            c.registry.fail_evaluation.assert_called_once()
            self.assertEqual(c.registry.fail_evaluation.call_args.args[:2],('candidate','case'))

    def test_ambiguous_prelaunch_refuses_resume_even_with_result_marker(self):
        for marker in (False,True):
            with self.subTest(result_marker=marker), tempfile.TemporaryDirectory() as tmp:
                c=self.controller(tmp);folder=Path(tmp)/'job';folder.mkdir()
                h.persist(folder/'prelaunch.json',{'command':['native']})
                meta=dict(kind='evaluate',branch='pipeline',folder=str(folder),output=str(folder/'output'))
                c.state['active']['job']=meta;c.succeeded=Mock()
                if marker:h.persist(folder/'output/result.json',{'score':7})
                with self.assertRaisesRegex(ValueError,'ambiguous'):
                    c.recover()
                self.assertIn('job',c.state['active']);c.succeeded.assert_not_called()

    def test_observed_owned_exit_resolves_prelaunch_gap(self):
        with tempfile.TemporaryDirectory() as tmp:
            c=self.controller(tmp);folder=Path(tmp)/'job';folder.mkdir()
            h.persist(folder/'prelaunch.json',{'command':['native']})
            h.persist(folder/'final-process.json',dict(actual_exit_code=2,exit_observation='owned Popen.wait() return value'))
            c.state['active']['job']=dict(kind='rollout',branch='pipeline',folder=str(folder),output=str(folder/'output'))
            c.recover();self.assertEqual(c.state['active'],{})

    def test_unobserved_final_receipt_cannot_resolve_prelaunch_gap(self):
        for receipt in ({'actual_exit_code':0}, {'actual_exit_code':None,'exit_observation':'owned Popen.wait() return value'}):
            with self.subTest(receipt=receipt), tempfile.TemporaryDirectory() as tmp:
                c=self.controller(tmp);folder=Path(tmp)/'job';folder.mkdir()
                h.persist(folder/'prelaunch.json',{'command':['native']})
                h.persist(folder/'final-process.json',receipt)
                c.state['active']['job']=dict(kind='rollout',branch='pipeline',folder=str(folder),output=str(folder/'output'))
                with self.assertRaisesRegex(ValueError,'ambiguous'):c.recover()

    def test_exhausted_evaluation_is_removed_from_real_registry_queue(self):
        with tempfile.TemporaryDirectory() as tmp:
            c=self.controller(tmp);actor=Path(tmp)/'source.json';actor.write_text('{}')
            c.registry=h.CandidateRegistry(Path(tmp)/'registry',['a','b'])
            candidate=c.registry.publish('pipeline',0,actor)
            c.registry.start_evaluation(candidate['id'])
            c.registry.record(candidate['id'],'b',dict(score=1,success=True,native_ticks=1))
            meta=dict(kind='evaluate',branch='pipeline',candidate_id=candidate['id'],case_id='a')
            for _ in range(2):c.failed(meta,dict(actual_exit_code=2))
            self.assertEqual(c.registry.pending('pipeline'),[])
            self.assertEqual(c.registry.snapshot()['candidates'][candidate['id']]['results']['b']['score'],1)


if __name__=='__main__':unittest.main()
