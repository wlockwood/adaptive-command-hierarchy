"""Preselected-cohort pipeline sampling (ACH-1171) with fake tasks, clocks and executables only."""
import copy
import importlib.util
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import Mock, patch
from hybrid_scheduler import (CohortQueue, PipelineQueue, SlotBudget, queue_from_state, COHORT_SAMPLING, HALT_POLICY,
                              RETIRE_POLICY)

SPEC=importlib.util.spec_from_file_location('hybrid',Path(__file__).with_name('run-hybrid-training.py'))
h=importlib.util.module_from_spec(SPEC);SPEC.loader.exec_module(h)


def members(n,salt=0):
    return [dict(scenario=f'case-{salt}-{i}.json',scenario_sha256=f'sha{i}',seed=100+i+salt,sampler_seed=900+i+salt) for i in range(n)]


def queue(n=4,**options):
    return CohortQueue('snap0','hash0',n,actor_sha256='actor0',**options)


def launch_all(q,start=0,now=0.0):
    ids=[]
    while True:
        member=q.next_launchable()
        if member is None:return ids
        job=f'job-{start+len(ids)}';q.launch_member(member['member_id'],job,now);ids.append(job)


class CohortQueueTests(unittest.TestCase):
    def test_reverse_completion_order_keeps_membership_and_update_order(self):
        q=queue();q.open_cohort(members(4),now=0);declared=[m['identity_sha256'] for m in q.state['cohort']['members']]
        jobs=launch_all(q)
        for tick,job in enumerate(reversed(jobs)):
            self.assertFalse(q.can_update())
            self.assertTrue(q.complete(job,'hash0',f'exp-{job}.json',10+tick,now=100+tick))
        self.assertTrue(q.can_update())
        self.assertEqual(q.begin_update(),[f'exp-job-{i}.json' for i in range(4)])
        self.assertEqual([m['identity_sha256'] for m in q.state['cohort']['members']],declared)

    def test_slow_member_is_waited_for_never_replaced_or_dropped(self):
        q=queue();q.open_cohort(members(4),now=0);jobs=launch_all(q)
        for job in jobs[:3]:q.complete(job,'hash0',job+'.json',5,now=1)
        self.assertEqual(len(q.state['ready']),3)
        # Arbitrarily late: still not updatable, nothing new launchable, no fast replacement exists.
        self.assertFalse(q.can_update());self.assertIsNone(q.next_launchable())
        with self.assertRaises(ValueError):q.begin_update()
        with self.assertRaises(ValueError):q.open_cohort(members(4,salt=50),now=10**9)
        with self.assertRaises(ValueError):q.complete('replacement','hash0','r.json',1)
        with self.assertRaises(ValueError):q.launch_member('c000000-m003','another',10**9)
        q.complete(jobs[3],'hash0',jobs[3]+'.json',5,now=10**9)
        self.assertTrue(q.can_update())

    def test_member_retries_keep_identity_then_cohort_permanently_fails(self):
        q=queue(2);q.open_cohort(members(2),now=0);identity=q.state['cohort']['members'][1]['identity_sha256']
        a,b=launch_all(q);q.complete(a,'hash0','a.json',1,now=1)
        q.fail(b,'timeout',now=2)
        retry=q.next_launchable();self.assertEqual(retry['identity_sha256'],identity)
        q.launch_member(retry['member_id'],'b2',3);q.fail('b2','timeout',now=4)
        cohort=q.state['cohort']
        self.assertEqual(cohort['status'],'failed');self.assertEqual(cohort['failure']['member_id'],retry['member_id'])
        self.assertFalse(q.can_update());self.assertIsNone(q.next_launchable());self.assertTrue(q.halted())
        self.assertEqual(q.state['cohort_totals']['failed'],1)

    def test_failed_cohort_cancels_unlaunched_members_and_late_finishers_are_unused(self):
        q=queue(3,max_attempts=1);q.open_cohort(members(3),now=0)
        first=q.next_launchable();q.launch_member(first['member_id'],'j0',0)
        second=q.next_launchable();q.launch_member(second['member_id'],'j1',0)
        q.fail('j0','crash',now=1)
        self.assertEqual(q.state['cohort']['progress']['c000000-m002']['status'],'cancelled')
        self.assertFalse(q.drained())
        self.assertFalse(q.complete('j1','hash0','late.json',9,now=2))
        self.assertTrue(q.drained());self.assertEqual(q.state['ready'][0]['path'] if q.state['ready'] else None,None)
        self.assertTrue(q.state['cohort']['progress']['c000000-m001']['unused'])
        self.assertFalse(q.can_update())

    def test_halt_policy_never_closes_and_retire_policy_discards_whole_cohort_visibly(self):
        halt=queue(2,max_attempts=1,failure_policy=HALT_POLICY);halt.open_cohort(members(2),now=0)
        a,b=launch_all(halt);halt.complete(a,'hash0','a.json',1,now=1);halt.fail(b,'x',now=2)
        self.assertIsNone(halt.close_failed(3));self.assertIsNotNone(halt.state['cohort'])
        retire=queue(2,max_attempts=1,failure_policy=RETIRE_POLICY);retire.open_cohort(members(2),now=0)
        a,b=launch_all(retire);retire.complete(a,'hash0','a.json',1,now=1);retire.fail(b,'x',now=2)
        paths=retire.close_failed(3)
        self.assertEqual(paths,['a.json']);self.assertIsNone(retire.state['cohort'])
        self.assertEqual(retire.state['cohort_index'],1);self.assertEqual(retire.state['discarded_experiences'],1)
        self.assertEqual(retire.state['cohort_totals']['retired'],1)
        summary=retire.state['cohort_history'][-1]
        self.assertEqual(summary['disposition'],'retired_failed');self.assertEqual(summary['failure']['member_id'],'c000000-m001')
        self.assertEqual(retire.state['version'],0)  # no partial update, no model change
        retire.open_cohort(members(2,salt=7),now=5)  # a NEW declared cohort, not a swap of old members
        self.assertEqual(retire.state['cohort']['index'],1)

    def test_retire_waits_for_running_children_before_closing(self):
        q=queue(2,max_attempts=1,failure_policy=RETIRE_POLICY);q.open_cohort(members(2),now=0);a,b=launch_all(q)
        q.fail(a,'x',now=1);self.assertIsNone(q.close_failed(2))
        q.complete(b,'hash0','b.json',1,now=3);self.assertEqual(q.close_failed(4),['b.json'])

    def test_stale_result_is_refused_and_charges_the_attempt_without_substitution(self):
        q=queue(2,max_attempts=2);q.open_cohort(members(2),now=0);a,b=launch_all(q)
        self.assertFalse(q.complete(a,'other-snapshot','a.json',1,now=1))
        self.assertEqual(q.state['ready'],[]);self.assertEqual(q.state['cohort_totals']['stale_refusals'],1)
        retry=q.next_launchable();self.assertEqual(retry['member_id'],'c000000-m000')

    def test_duplicate_and_superseded_results_are_refused(self):
        q=queue(2);q.open_cohort(members(2),now=0);a,b=launch_all(q)
        q.complete(a,'hash0','a.json',1,now=1)
        with self.assertRaisesRegex(ValueError,'duplicate'):q.complete(a,'hash0','a.json',1,now=2)
        q.fail(b,'x',now=2);q.launch_member('c000000-m001','b2',3)
        with self.assertRaisesRegex(ValueError,'duplicate|superseded'):q.complete(b,'hash0','late-b.json',1,now=4)

    def test_exact_resume_from_partially_completed_cohort(self):
        q=queue(4);q.open_cohort(members(4),now=0);jobs=launch_all(q)
        q.complete(jobs[2],'hash0','e2.json',3,now=1);q.complete(jobs[0],'hash0','e0.json',3,now=2)
        restored=queue_from_state(json.loads(json.dumps(q.snapshot())))
        self.assertIsInstance(restored,CohortQueue);self.assertEqual(restored.snapshot(),q.snapshot())
        self.assertEqual([x['path'] for x in restored.state['ready']],['e0.json','e2.json'])
        restored.complete(jobs[3],'hash0','e3.json',3,now=3);restored.complete(jobs[1],'hash0','e1.json',3,now=4)
        self.assertEqual(restored.begin_update(),['e0.json','e1.json','e2.json','e3.json'])
        mid=queue_from_state(restored.snapshot());self.assertFalse(mid.can_update())
        mid.commit_update('snap1','hash1',1,actor_sha256='actor1')
        with self.assertRaises(ValueError):mid.commit_update('snap1','hash1',1,actor_sha256='actor1')

    def test_tampered_declared_membership_is_refused_on_resume(self):
        q=queue(2);q.open_cohort(members(2),now=0)
        for mutate in (lambda s:s['cohort']['members'][0].update(seed=-1),
                       lambda s:s['cohort']['members'][1].update(scenario='easier.json'),
                       lambda s:s['cohort']['parent'].update(actor_sha256='other'),
                       lambda s:s['cohort']['members'].pop()):
            state=copy.deepcopy(q.snapshot());mutate(state)
            with self.subTest(),self.assertRaises(ValueError):queue_from_state(state)

    def test_interrupted_attempt_is_released_without_being_charged(self):
        q=queue(2,max_attempts=1);q.open_cohort(members(2),now=0);a,b=launch_all(q)
        q.release(a,now=1)
        self.assertEqual(q.state['cohort']['progress']['c000000-m000']['attempts'],0)
        self.assertEqual(q.state['cohort']['status'],'collecting')
        again=q.next_launchable();self.assertEqual(again['member_id'],'c000000-m000')
        self.assertEqual(q.release_unowned({b},now=2),[])
        q.launch_member(again['member_id'],'a2',2);self.assertEqual(q.release_unowned({b},now=3),['a2'])

    def test_update_commit_advances_parent_hashes_for_the_next_cohort(self):
        q=queue(2);q.open_cohort(members(2),now=0)
        for job in launch_all(q):q.complete(job,'hash0',job+'.json',1,now=1)
        first_parent=copy.deepcopy(q.state['cohort']['parent']);q.begin_update()
        q.commit_update('snap1','hash1',1,actor_sha256='actor1')
        self.assertEqual(q.state['cohort_history'][-1]['disposition'],'consumed')
        q.open_cohort(members(2),now=2);parent=q.state['cohort']['parent']
        self.assertEqual((parent['version'],parent['snapshot_sha256'],parent['actor_sha256']),(1,'hash1','actor1'))
        self.assertNotEqual(parent,first_parent)
        self.assertFalse(q.complete.__self__ is None)
        job=launch_all(q,start=10)[0]
        self.assertFalse(q.complete(job,'hash0','old.json',1,now=3))  # previous-version result is off-policy now

    def test_report_names_pending_running_and_waiting_cause(self):
        q=queue(3);q.open_cohort(members(3),now=0)
        member=q.next_launchable();q.launch_member(member['member_id'],'j0',10)
        report=q.report(now=25)
        self.assertEqual(report['waiting_on'],'members');self.assertEqual(report['cohort']['running'][0]['running_seconds'],15)
        self.assertEqual(report['cohort']['pending_ids'],['c000000-m001','c000000-m002'])
        json.dumps(report,allow_nan=False)

    def test_legacy_states_dispatch_to_the_unchanged_legacy_queue(self):
        legacy=PipelineQueue('s','h',2);state=legacy.snapshot()
        self.assertNotIn('sampling',state)
        restored=queue_from_state(state);self.assertIs(type(restored),PipelineQueue);self.assertEqual(restored.snapshot(),state)
        with self.assertRaises(ValueError):queue_from_state(dict(state,sampling='unknown'))
        with self.assertRaises(ValueError):CohortQueue.from_state(state)

    def test_invalid_options_are_refused(self):
        for options in (dict(failure_policy='swap'),dict(max_attempts=0),dict(max_attempts=True),dict(max_attempts=9)):
            with self.subTest(options),self.assertRaises(ValueError):queue(**options)
        q=queue(2)
        with self.assertRaises(ValueError):q.open_cohort(members(3))
        with self.assertRaises(ValueError):q.open_cohort(members(2)[:1]+members(2)[:1])
        with self.assertRaises(ValueError):q.open_cohort([dict(m,seed='1') for m in members(2)])


class CohortControllerTests(unittest.TestCase):
    def controller(self,tmp,n=4,workers=4,**options):
        root=Path(tmp);c=h.HybridController.__new__(h.HybridController);c.root=root
        c.plan={'pipeline_workers':workers,'batch_workers':2,'job_seconds':20,'evaluation_interval_seconds':0,'seed':5,
                'trainer':'trainer','deadline_epoch':1e12,'pipeline_sampling':dict(mode=COHORT_SAMPLING)}
        c.state={'active':{},'sequence':0,'disabled':{},'failed_jobs':[],'failure_streaks':{},'pipeline_case_sequence':0,'pipeline_bundle':0,
                 'max_observed_slots':0,'completed_jobs':0}
        snapshot=root/'snap.json';snapshot.write_bytes(b'snapshot');actor=root/'actor.json';actor.write_bytes(b'actor')
        c.pipeline=CohortQueue(snapshot,h.sha(snapshot),n,actor_sha256=h.sha(actor),**options)
        c.registry=Mock();c.registry.pending.return_value=[];c.running={};c.budget=SlotBudget({'batch':2,'pipeline':workers})
        c.save=Mock();c.next_evaluation=Mock(return_value=None);c.retirement=Mock()
        counter=iter(range(10**6))
        def next_case():
            i=next(counter);path=root/f'cases/case-{i}.json';path.parent.mkdir(exist_ok=True);path.write_text(json.dumps({'name':f'case {i}'}))
            return str(path),1000+i
        c.next_case=next_case
        return c
    def run_scheduler(self,c,rounds=20):
        for _ in range(rounds):
            before=c.budget.used('pipeline');c.schedule_pipeline()
            if c.budget.used('pipeline')==before:return

    def test_cohort_is_frozen_durably_before_the_first_member_launches(self):
        with tempfile.TemporaryDirectory() as tmp,patch.object(h,'OwnedTask') as task:
            c=self.controller(tmp)
            def inspect(*args,**kwargs):
                manifest=Path(tmp)/'pipeline/cohorts/cohort-000000.json'
                self.assertTrue(manifest.exists())
                frozen=h.read(manifest);self.assertEqual(len(frozen['members']),4)
                self.assertEqual(frozen['parent']['snapshot_sha256'],c.pipeline.state['snapshot_sha256'])
                self.assertEqual(c.pipeline.state['cohort']['cohort_sha256'],frozen['cohort_sha256'])
                return Mock()
            task.side_effect=inspect
            self.run_scheduler(c)
            self.assertEqual(task.call_count,4)
            requests=[h.read(p) for p in sorted((Path(tmp)/'requests').glob('*.json'))]
            self.assertEqual([r['scenario'] for r in requests],[m['scenario'] for m in c.pipeline.state['cohort']['members']])
            self.assertEqual([r['sampler_seed'] for r in requests],[m['sampler_seed'] for m in c.pipeline.state['cohort']['members']])
            self.assertEqual(len(set(r['sampler_seed'] for r in requests)),4)

    def test_sampling_seed_does_not_depend_on_launch_order_or_other_jobs(self):
        seeds=[]
        for extra_sequence in (0,57):
            with tempfile.TemporaryDirectory() as tmp,patch.object(h,'OwnedTask'):
                c=self.controller(tmp);c.state['sequence']=extra_sequence;self.run_scheduler(c)
                seeds.append([m['sampler_seed'] for m in c.pipeline.state['cohort']['members']])
        self.assertEqual(seeds[0],seeds[1])

    def test_waiting_cohort_keeps_free_slots_busy_with_evaluations_and_names_idle_cause(self):
        with tempfile.TemporaryDirectory() as tmp,patch.object(h,'OwnedTask'):
            c=self.controller(tmp,n=2,workers=4)
            evaluations=[(dict(policy='p',scenario='s',seed=i),dict(candidate_id='c',case_id=str(i))) for i in range(10)]
            c.next_evaluation=Mock(side_effect=lambda branch:evaluations.pop(0) if evaluations else None)
            self.run_scheduler(c)
            kinds=sorted(j['kind'] for j in c.state['active'].values())
            # Two members plus evaluations beyond the usual quarter-of-branch cap; no slot is held idle for the cohort.
            self.assertEqual(kinds.count('rollout'),2);self.assertGreater(kinds.count('evaluate'),1)
            self.assertEqual(c.budget.free('pipeline'),0)
            c.next_evaluation=Mock(return_value=None)
            c.budget.release(next(j for j,m in c.state['active'].items() if m['kind']=='evaluate'));
            c.state['active'].pop(next(j for j,m in c.state['active'].items() if m['kind']=='evaluate'))
            c.account_idle(0.0);c.account_idle(10.0)
            idle=c.state['pipeline_idle']
            self.assertEqual(idle['slot_seconds']['cohort_members_running_no_eligible_evaluation'],10.0*c.budget.free('pipeline'))
            self.assertEqual(idle['busy_slot_seconds'],10.0*c.budget.used('pipeline'))

    def test_completion_order_does_not_change_update_inputs_through_the_controller(self):
        with tempfile.TemporaryDirectory() as tmp,patch.object(h,'OwnedTask'):
            c=self.controller(tmp,n=3,workers=3);self.run_scheduler(c)
            rollouts=[(job,m) for job,m in c.state['active'].items() if m['kind']=='rollout']
            for job,meta in reversed(rollouts):
                folder=Path(meta['folder']);output=folder/'output'
                h.persist(folder/'start-process.json',dict(pid=1));h.persist(output/'experience.json',{'job':job})
                h.persist(output/'result.json',dict(schema_version=1,operation='rollout',job_id=job,
                    snapshot_sha256=h.sha(meta['request']['snapshot']),native_ticks=5))
                c.succeeded(meta);c.budget.release(job);c.state['active'].pop(job)
            c.schedule_pipeline()
            update=next(m for m in c.state['active'].values() if m['kind']=='update')
            self.assertEqual(update['request']['experiences'],[str(Path(tmp)/'jobs'/job/'output/experience.json') for job,_ in rollouts])

    def test_halt_policy_disables_only_the_pipeline_and_names_the_failed_member(self):
        with tempfile.TemporaryDirectory() as tmp,patch.object(h,'OwnedTask'):
            c=self.controller(tmp,n=2,workers=2,max_attempts=1,failure_policy=HALT_POLICY);self.run_scheduler(c)
            job,meta=next(iter(c.state['active'].items()))
            c.failed(meta,dict(actual_exit_code=2,status='exited'))
            self.assertIn('pipeline',c.state['disabled']);self.assertNotIn('batch',c.state['disabled'])
            self.assertIn('c000000-m000',c.state['disabled']['pipeline']);self.assertIn(HALT_POLICY,c.state['disabled']['pipeline'])
            self.assertEqual(c.pipeline.state['version'],0);self.assertFalse(c.pipeline.can_update())

    def test_retire_policy_replaces_the_cohort_only_after_whole_cohort_is_discarded(self):
        with tempfile.TemporaryDirectory() as tmp,patch.object(h,'OwnedTask'):
            c=self.controller(tmp,n=2,workers=2,max_attempts=1,failure_policy=RETIRE_POLICY);self.run_scheduler(c)
            (a,ma),(b,mb)=c.state['active'].items()
            c.failed(ma,dict(actual_exit_code=2,status='exited'));self.assertEqual(c.pipeline.state['cohort']['status'],'failed')
            self.assertNotIn('pipeline',c.state['disabled'])
            c.budget.release(a);c.state['active'].pop(a)
            folder=Path(mb['folder']);output=folder/'output'
            h.persist(folder/'start-process.json',dict(pid=1));h.persist(output/'experience.json',{})
            h.persist(output/'result.json',dict(schema_version=1,operation='rollout',job_id=b,
                snapshot_sha256=h.sha(mb['request']['snapshot']),native_ticks=5))
            c.succeeded(mb);c.budget.release(b);c.state['active'].pop(b)
            c.cohort_disposition()
            self.assertEqual(c.pipeline.state['cohort_index'],1);self.assertIsNone(c.pipeline.state['cohort'])
            self.assertEqual(c.state['retired_cohorts'][0]['disposition'],'retired_failed')
            c.retirement.assert_called_once()
            self.run_scheduler(c)
            self.assertEqual(c.pipeline.state['cohort']['index'],1)
            self.assertTrue((Path(tmp)/'pipeline/cohorts/cohort-000001.json').exists())

    def test_deadline_interrupted_members_resume_with_the_same_identity(self):
        with tempfile.TemporaryDirectory() as tmp,patch.object(h,'OwnedTask'):
            c=self.controller(tmp,n=2,workers=2);self.run_scheduler(c)
            declared=copy.deepcopy(c.pipeline.state['cohort']['members'])
            for job,meta in c.state['active'].items():
                h.persist(Path(meta['folder'])/'final-process.json',dict(actual_exit_code=1,deadline_reached=True,controller_interrupted=False,
                    exit_observation='owned Popen.wait() return value'))
            c.budget.jobs.clear();c.recover()
            self.assertEqual(c.state['active'],{})
            progress=c.pipeline.state['cohort']['progress']
            self.assertEqual([p['status'] for p in progress.values()],['pending','pending'])
            self.assertEqual([p['attempts'] for p in progress.values()],[0,0])
            self.assertEqual(c.pipeline.state['cohort']['members'],declared)
            self.run_scheduler(c)
            self.assertEqual(sorted(m['cohort_member'] for m in c.state['active'].values()),['c000000-m000','c000000-m001'])

    def test_crash_window_member_without_an_active_job_is_released(self):
        with tempfile.TemporaryDirectory() as tmp,patch.object(h,'OwnedTask'):
            c=self.controller(tmp,n=2,workers=2);self.run_scheduler(c)
            c.state['active'].clear();c.budget.jobs.clear();c.recover()
            self.assertEqual({p['status'] for p in c.pipeline.state['cohort']['progress'].values()},{'pending'})

    def test_resume_idle_accounting_ignores_time_between_sessions(self):
        with tempfile.TemporaryDirectory() as tmp:
            c=self.controller(tmp);c.account_idle(100.0);c.account_idle(110.0)
            before=copy.deepcopy(c.state['pipeline_idle']['slot_seconds'])
            c.recover();c.account_idle(10**6)
            self.assertEqual(c.state['pipeline_idle']['slot_seconds'],before)

    def test_status_reports_cohort_waiting_pending_ids_timings_and_occupancy(self):
        with tempfile.TemporaryDirectory() as tmp,patch.object(h,'OwnedTask'):
            c=self.controller(tmp,n=3,workers=2);self.run_scheduler(c)
            c.running.clear();c.plan.update(deadline_epoch=1e12,minimum_free_bytes=0);c.last_status=-1e18
            c.batch=Mock();c.batch.state={'pending':None,'completed':[]};c.registry.ranked.return_value=[]
            c.registry.snapshot.return_value={'candidates':{}};c.plan['panel']=[]
            c.state.update(stage='running',stop_reason=None,last_evaluation={})
            with patch('builtins.print'):c.status(True)
            status=h.read(Path(tmp)/'status.json')
            cohort=status['pipeline_cohort'];self.assertEqual(cohort['waiting_on'],'members')
            self.assertEqual(cohort['cohort']['pending_ids'],['c000000-m002']);self.assertEqual(len(cohort['cohort']['running']),2)
            self.assertEqual(cohort['occupied_pipeline_slots'],2);self.assertEqual(status['pipeline_sampling']['mode'],COHORT_SAMPLING)


class LegacyEquivalence(unittest.TestCase):
    def test_default_mode_declares_legacy_bias_and_rejects_cohort_options(self):
        contract=h.sampling_contract(h.LEGACY_SAMPLING,HALT_POLICY,2)
        self.assertEqual(contract['mode'],'legacy_first_completed_v1');self.assertIn('short games',contract['disclosure'])
        for args in (('preselected_cohort_v1','swap',2),('preselected_cohort_v1',HALT_POLICY,0),('other',HALT_POLICY,2),
                     (h.LEGACY_SAMPLING,RETIRE_POLICY,2),(h.LEGACY_SAMPLING,HALT_POLICY,3)):
            with self.subTest(args),self.assertRaises(ValueError):h.sampling_contract(*args)
        cohort=h.sampling_contract(COHORT_SAMPLING,RETIRE_POLICY,3)
        self.assertIs(cohort['qualified'],False);self.assertEqual(cohort['failure_policy'],RETIRE_POLICY)

    def test_unqualified_cohort_requires_pipeline_workers(self):
        with tempfile.TemporaryDirectory() as tmp:
            with self.assertRaisesRegex(ValueError,'pipeline workers'):
                h.prepare(Path(tmp)/'new',trainer='t',catalog='c',pools='p',initial_policy='i',sampling={},stop_at='2999-01-01T00:00:00Z',
                          batch_workers=16,pipeline_workers=0,pipeline_sampling=COHORT_SAMPLING)
            self.assertFalse((Path(tmp)/'new').exists())

    def test_legacy_controller_scheduling_and_failures_are_untouched(self):
        with tempfile.TemporaryDirectory() as tmp:
            c=CohortControllerTests().controller(tmp);c.pipeline=PipelineQueue('snapshot0','hash0',2);c.plan.pop('pipeline_sampling')
            c.launch=Mock()
            self.assertFalse(c.cohort_mode)
            c.schedule_pipeline()
            self.assertEqual(c.launch.call_args.args[:2],('rollout','pipeline'))
            self.assertNotIn('extra',c.launch.call_args.kwargs)
            self.assertIsNone(c.pipeline.state.get('sampling'));self.assertNotIn('pipeline_idle',c.state)
            c.failed({'kind':'rollout','branch':'pipeline','id':'j'},{'actual_exit_code':2,'status':'exited'})
            self.assertEqual(c.state['failure_streaks']['pipeline'],1);self.assertNotIn('pipeline',c.state['disabled'])


class DeferredMaintenance(unittest.TestCase):
    """ACH-1176: the controller exit must not walk managed history inside the deadline window."""
    def controller(self,tmp,retention=True,role='training'):
        root=Path(tmp);c=h.HybridController.__new__(h.HybridController);c.root=root
        c.plan={'role':role}
        if retention:c.plan['retention']=dict(schema=1,enabled=True,history_root=str(root/'history'),history_limit_bytes=1)
        return c

    def test_deadline_stop_records_a_durable_deferred_receipt_without_scanning_history(self):
        with tempfile.TemporaryDirectory() as tmp,patch('training_history.compact_managed_sessions',side_effect=AssertionError('scanned history')):
            c=self.controller(tmp)
            receipt=c.post_stop_maintenance('deadline')
            self.assertEqual(receipt['status'],'deferred')
            self.assertEqual(json.loads((Path(tmp)/'history-maintenance.json').read_text()),receipt)
            self.assertEqual(receipt['stop_reason'],'deadline')

    def test_other_stops_roles_and_unmanaged_runs_write_nothing(self):
        for reason,options in (('interrupted',{}),('controller_error',{}),('deadline',{'retention':False}),('deadline',{'role':'qualification'})):
            with tempfile.TemporaryDirectory() as tmp:
                c=self.controller(tmp,**options)
                self.assertIsNone(c.post_stop_maintenance(reason),(reason,options))
                self.assertFalse((Path(tmp)/'history-maintenance.json').exists())


class DeadlineShutdownOrdering(unittest.TestCase):
    """ACH-1176 root closure check: drive the real HybridController.run() with fakes and observe the order."""
    def run_controller(self,tmp,managed=True,stop_raises=False):
        root=Path(tmp);c=h.HybridController.__new__(h.HybridController);c.root=root
        events=[]
        c.plan={'deadline_epoch':0,'minimum_free_bytes':0,'maximum_artifact_bytes':10**12,'role':'training'}
        if managed:c.plan['retention']=dict(schema=1,enabled=True,history_root=str(root/'history'),history_limit_bytes=1)
        c.state={'active':{'job-1':{'branch':'pipeline'}},'stage':'running','stop_reason':None}
        class Task:
            def stop(self,reason):
                events.append(('stop',reason))
                if stop_raises:raise OSError('child still alive')
                return {'actual_exit_code':1}
        c.running={'job-1':Task()};c.budget=Mock();c.budget.jobs={}
        c.account_resources=lambda meta,receipt:events.append(('account',))
        c.recover=lambda:events.append(('recover',c.state['stage']))
        def save():events.append(('save',c.state['stage'],c.state['stop_reason']))
        c.save=save;c.retention_after_job=lambda *a:None
        c.status=lambda final=False:events.append(('status',final))
        c.batch=Mock();c.lock=Mock()
        c.batch.lock.close=lambda:events.append(('batch_lock_close',))
        c.lock.close=lambda:events.append(('lock_close',))
        real=h.HybridController.post_stop_maintenance
        def maintenance(reason):
            events.append(('maintenance',reason,(root/'history-maintenance.json').exists()))
            return real(c,reason)
        c.post_stop_maintenance=maintenance
        with patch('training_history.compact_managed_sessions',side_effect=AssertionError('history scanned at exit')):
            code=c.run()
        return c,events,code

    def test_children_stop_and_recover_and_the_stopped_state_is_saved_before_the_deferred_receipt(self):
        with tempfile.TemporaryDirectory() as tmp:
            c,events,code=self.run_controller(tmp)
            names=[e[0] for e in events]
            self.assertEqual(code,0)
            self.assertEqual(events[names.index('stop')],('stop','deadline'))
            last=lambda n:len(names)-1-names[::-1].index(n)  # the recover after the stop, not the startup one
            order=[names.index('stop'),names.index('account'),last('recover'),names.index('status'),names.index('lock_close'),names.index('maintenance')]
            self.assertEqual(order,sorted(order),events)
            self.assertIn(('recover','running'),events)
            self.assertIn(('save','stopped','deadline'),events)
            self.assertLess(events.index(('save','stopped','deadline')),names.index('maintenance'))
            self.assertIn(('status',True),events)
            self.assertEqual(c.running,{})
            maintenance=next(e for e in events if e[0]=='maintenance')
            self.assertFalse(maintenance[2],'the receipt must not exist before the stopped state is final')
            receipt=json.loads((Path(tmp)/'history-maintenance.json').read_text())
            self.assertEqual((receipt['status'],receipt['stop_reason']),('deferred','deadline'))

    def test_an_unmanaged_deadline_stop_still_finishes_in_order_and_writes_no_receipt(self):
        with tempfile.TemporaryDirectory() as tmp:
            c,events,code=self.run_controller(tmp,managed=False)
            self.assertEqual(code,0)
            self.assertIn(('save','stopped','deadline'),events)
            self.assertFalse((Path(tmp)/'history-maintenance.json').exists())


if __name__=='__main__':unittest.main()
