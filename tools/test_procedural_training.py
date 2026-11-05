"""Operational contracts for fresh-batch overnight training."""
import contextlib
import io
import datetime
import importlib.util
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import Mock,patch

SPEC=importlib.util.spec_from_file_location('nightly',Path(__file__).with_name('run-procedural-training.py'))
nightly=importlib.util.module_from_spec(SPEC);SPEC.loader.exec_module(nightly)


class Clock:
    def __init__(self):self.value=0
    def __call__(self):return self.value
    def sleep(self,seconds):self.value+=seconds


class Child:
    def __init__(self,*args,**kwargs):self.pid=123;self.code=None;self.terminated=False
    def poll(self):return self.code
    def terminate(self):self.terminated=True;self.code=37
    def kill(self):self.code=38
    def wait(self,timeout=None):return self.code


class ProceduralTraining(unittest.TestCase):
    def test_preparation_freezes_slope_dependencies_and_detects_profile_changes(self):
        from test_prepare_procedural_battles import fixtures
        with tempfile.TemporaryDirectory() as tmp:
            base=Path(tmp);catalog,pools,_,_=fixtures(base)
            trainer=base/'trainer.exe';trainer.write_bytes(b'preparation-only fake executable')
            policy=base/'source.json';nightly.persist(policy,{})
            def upgrade(command,**kwargs):
                nightly.persist(Path(command[-1]),{'feature_schema':'ach-platoon-features-v3','hidden':8})
                return Mock(returncode=0,stdout='',stderr='')
            with patch.object(nightly.subprocess,'run',side_effect=upgrade):
                root=nightly.prepare(base/'campaign',trainer=trainer,catalog=catalog,pools=pools,
                    initial_policy=policy,sampling={},stop_at='2099-01-01T07:00:00-08:00',workers=1,seed=7,iterations=1)
            plan=nightly.read(root/'plan.json');nightly.verify_files(plan['frozen_sha256'])
            self.assertNotIn('episode_schedule',plan);self.assertNotIn('initial_phase_fusion',plan)
            self.assertNotIn('diagnostics',plan)
            self.assertNotIn('training_capabilities_receipt',plan)
            scripts=root/'frozen/scripts';profile=scripts/'fixtures/bar-ground-movement-v1.json'
            self.assertIn(str(profile.resolve()),plan['frozen_sha256'])
            self.assertIn(str((scripts/'movement_terrain.py').resolve()),plan['frozen_sha256'])
            spec=importlib.util.spec_from_file_location('frozen_slope_generator',scripts/'prepare-procedural-battles.py')
            generator=importlib.util.module_from_spec(spec);spec.loader.exec_module(generator)
            self.assertEqual(Path(generator.movement.__file__).parent,scripts)
            manifest=generator.build(base/'bundle',Path(plan['catalog']),Path(plan['pools']),seed=7,cases=4)
            self.assertEqual(manifest['generator_version'],'ach-procedural-ground-v3-slope')
            self.assertEqual(manifest['source_sha256']['movement_profiles'],nightly.sha_file(profile))
            profile.write_bytes(profile.read_bytes()+b' ')
            with self.assertRaisesRegex(ValueError,'changed|hash|mismatch'):
                nightly.verify_files(plan['frozen_sha256'])

    def prepare_controls(self,base,capabilities,**controls):
        from test_prepare_procedural_battles import fixtures
        catalog,pools,_,_=fixtures(base)
        trainer=base/'trainer.exe';trainer.write_bytes(b'preparation-only fake executable')
        policy=base/'source.json';nightly.persist(policy,{})
        def execute(command,**kwargs):
            if command[-1]=='--training-capabilities':return capabilities
            nightly.persist(Path(command[-1]),{'feature_schema':'ach-platoon-features-v3','hidden':8})
            return Mock(returncode=0,stdout='',stderr='')
        with patch.object(nightly.subprocess,'run',side_effect=execute):
            return nightly.prepare(base/'campaign',trainer=trainer,catalog=catalog,pools=pools,
                initial_policy=policy,sampling={},stop_at='2099-01-01T07:00:00-08:00',workers=2,seed=7,iterations=1,**controls)

    def test_optin_controls_are_capability_checked_frozen_and_passed_to_batch(self):
        controls={'episode_schedule':'longest_estimated_work_first_v1','initial_phase_fusion':'dev_train_first_rollout_v1'}
        payload={'schema_version':1,'episode_schedule':['input_order',controls['episode_schedule']],
            'initial_phase_fusion':['separate',controls['initial_phase_fusion']],'activity_schema_version':2}
        with tempfile.TemporaryDirectory() as tmp:
            root=self.prepare_controls(Path(tmp),Mock(returncode=0,stdout=json.dumps(payload),stderr=''),**controls)
            plan=nightly.read(root/'plan.json')
            for key,value in controls.items():self.assertEqual(plan[key],value)
            self.assertEqual(plan['training_capabilities_receipt']['capabilities'],payload)
            c=nightly.Campaign(root)
            try:
                def build(folder,*args,**kwargs):
                    folder.mkdir();nightly.persist(folder/'manifest.json',{})
                    return {'cases':[],'outputs':{}}
                c.generator=Mock();c.generator.build.side_effect=build;c.status=Mock()
                c.prepare_batch();config=nightly.read(c.state['pending']['config'])
                for key,value in controls.items():self.assertEqual(config[key],value)
                self.assertTrue(config['parallel_evaluation']);self.assertEqual(config['algorithm'],'ppo')
                nightly.verify_files(plan['frozen_sha256'])
                plan['episode_schedule']='input_order';nightly.persist(root/'plan.json',plan)
            finally:c.lock.close()
            with self.assertRaisesRegex(ValueError,'plan changed'):nightly.Campaign(root)

    def test_single_optin_preserves_omitted_default_control(self):
        payload={'schema_version':1,'episode_schedule':['input_order','longest_estimated_work_first_v1'],
            'initial_phase_fusion':['separate','dev_train_first_rollout_v1'],'activity_schema_version':2}
        for key,value,omitted in [('episode_schedule','longest_estimated_work_first_v1','initial_phase_fusion'),
            ('initial_phase_fusion','dev_train_first_rollout_v1','episode_schedule')]:
            with self.subTest(key=key),tempfile.TemporaryDirectory() as tmp:
                root=self.prepare_controls(Path(tmp),Mock(returncode=0,stdout=json.dumps(payload),stderr=''),**{key:value})
                plan=nightly.read(root/'plan.json')
                self.assertEqual(plan[key],value);self.assertNotIn(omitted,plan)

    def test_diagnostics_optin_is_frozen_and_passed_to_batches_without_capability_probe(self):
        with tempfile.TemporaryDirectory() as tmp:
            root=self.prepare_controls(Path(tmp),Mock(returncode=2,stdout='',stderr='unsupported'),diagnostics=True)
            plan=nightly.read(root/'plan.json')
            self.assertIs(plan['diagnostics'],True)
            self.assertNotIn('training_capabilities_receipt',plan)
            c=nightly.Campaign(root)
            try:
                c.status=Mock()
                for index in range(2):
                    c.state['next_batch']=index
                    c.prepare_batch()
                    config=nightly.read(c.state['pending']['config'])
                    self.assertIs(config['diagnostics'],True)
                    self.assertEqual(config['algorithm'],'ppo')
                    nightly.verify_files(c.state['pending']['bindings'])
                nightly.verify_files(plan['frozen_sha256'])
                plan['diagnostics']=False;nightly.persist(root/'plan.json',plan)
            finally:c.lock.close()
            with self.assertRaisesRegex(ValueError,'plan changed'):nightly.Campaign(root)

    def test_diagnostics_default_and_explicit_false_preserve_legacy_plan_and_batch_config(self):
        for controls in [{},{'diagnostics':False}]:
            with self.subTest(controls=controls),tempfile.TemporaryDirectory() as tmp:
                root=self.prepare_controls(Path(tmp),Mock(returncode=2,stdout='',stderr='unsupported'),**controls)
                plan=nightly.read(root/'plan.json')
                self.assertNotIn('diagnostics',plan)
                self.assertNotIn('training_capabilities_receipt',plan)
                c=nightly.Campaign(root)
                try:
                    c.status=Mock();c.prepare_batch()
                    config=nightly.read(c.state['pending']['config'])
                    self.assertIs(config['diagnostics'],False)
                finally:c.lock.close()

    def test_diagnostics_requires_actual_bool_before_creating_output(self):
        for value in [None,0,1,'false','true',[],{}]:
            with self.subTest(value=value),tempfile.TemporaryDirectory() as tmp:
                with self.assertRaisesRegex(ValueError,'diagnostics.*bool'):
                    self.prepare_controls(Path(tmp),Mock(),diagnostics=value)
                self.assertFalse((Path(tmp)/'campaign').exists())

    def test_campaign_rejects_nonboolean_diagnostics_in_otherwise_matching_plan(self):
        for value in [None,0,1,'false','true',[],{}]:
            with self.subTest(value=value),tempfile.TemporaryDirectory() as tmp:
                root=self.prepare_controls(Path(tmp),Mock())
                plan=nightly.read(root/'plan.json');plan['diagnostics']=value;nightly.persist(root/'plan.json',plan)
                state=nightly.read(root/'state.json');state['plan_sha256']=nightly.sha_file(root/'plan.json');nightly.persist(root/'state.json',state)
                with self.assertRaisesRegex(ValueError,'diagnostics.*bool'):
                    c=nightly.Campaign(root);c.lock.close()

    def test_new_campaign_cli_diagnostics_flag_is_frozen_in_plan(self):
        from test_prepare_procedural_battles import fixtures
        for flags,enabled in [([],False),(['--diagnostics'],True)]:
            with self.subTest(flags=flags),tempfile.TemporaryDirectory() as tmp:
                base=Path(tmp);catalog,pools,_,_=fixtures(base)
                trainer=base/'trainer.exe';trainer.write_bytes(b'preparation-only fake executable')
                policy=base/'source.json';nightly.persist(policy,{})
                sampling=base/'sampling.json';nightly.persist(sampling,{})
                root=base/'campaign'
                args=['controller','--out',str(root),'--stop-at','2099-01-01T07:00:00-08:00','--prepare-only',
                    '--trainer',str(trainer),'--catalog',str(catalog),'--pools',str(pools),
                    '--initial-policy',str(policy),'--sampling-config',str(sampling)]+flags
                def upgrade(command,**kwargs):
                    nightly.persist(Path(command[-1]),{'feature_schema':'ach-platoon-features-v3','hidden':8})
                    return Mock(returncode=0,stdout='',stderr='')
                with patch.object(nightly.sys,'argv',args),patch.object(nightly.sys,'platform','win32'),\
                    patch.object(nightly.subprocess,'run',side_effect=upgrade),contextlib.redirect_stdout(io.StringIO()):
                    self.assertEqual(nightly.main(),0)
                plan=nightly.read(root/'plan.json')
                if enabled:self.assertIs(plan['diagnostics'],True)
                else:self.assertNotIn('diagnostics',plan)

    def test_unsupported_controls_fail_before_creating_output(self):
        for result in [Mock(returncode=2,stdout='',stderr='unknown option'),
            Mock(returncode=0,stdout='invalid json',stderr=''),
            Mock(returncode=0,stdout='[]',stderr=''),
            Mock(returncode=0,stdout=json.dumps({'schema_version':1,'episode_schedule':['input_order'],'initial_phase_fusion':['separate'],'activity_schema_version':2}),stderr='')]:
            with self.subTest(result=result),tempfile.TemporaryDirectory() as tmp:
                with self.assertRaisesRegex(ValueError,'capabilit|support'):
                    self.prepare_controls(Path(tmp),result,episode_schedule='longest_estimated_work_first_v1')
                self.assertFalse((Path(tmp)/'campaign').exists())

    def test_resume_rejects_explicit_performance_controls_even_defaults(self):
        for options in [('--episode-schedule','input_order'),('--initial-phase-fusion','separate'),('--diagnostics',)]:
            with self.subTest(options=options),patch.object(nightly.sys,'argv',['controller','--resume','missing',*options]),patch.object(nightly,'Campaign') as campaign:
                with contextlib.redirect_stderr(io.StringIO()) as stderr:
                    with self.assertRaises(SystemExit) as error:nightly.main()
                self.assertEqual(error.exception.code,2);campaign.assert_not_called()
                self.assertIn('original frozen performance controls',stderr.getvalue())

    def campaign(self,tmp,receipt=None,iterations=0):
        root=Path(tmp);run=root/'learning';run.mkdir();job=root/'job';job.mkdir()
        actor={'feature_schema':'ach-platoon-features-v3'}
        checkpoint={'completed_iterations':iterations,'completed_episodes':8,'native_ticks':900,'actor':actor,'critic':actor,'best_actor':actor,'actor_optimizer':{'step':1},'critic_optimizer':{'step':1},'best_iteration':1,'best_development_score':2.0}
        nightly.persist(run/'checkpoint.json',checkpoint)
        if receipt:nightly.persist(job/'final-process.json',receipt)
        c=nightly.Campaign.__new__(nightly.Campaign);c.root=root
        c.plan={'deadline_epoch':0}
        c.state={'pending':{'index':0,'seed':7,'run':str(run),'folder':str(root),'job':str(job),'target_iterations':1,'bindings':{},'attempt':0},'completed':[],'recoveries':[],'stop_reason':None}
        c.save=Mock();c.status=Mock()
        return c

    def test_keyboard_interrupt_is_recorded_as_intentional_and_owned_child_stopped(self):
        with tempfile.TemporaryDirectory() as tmp:
            exe=Path(tmp)/'trainer';exe.write_bytes(b'fake');child=Child()
            def interrupt(*args):raise KeyboardInterrupt()
            with self.assertRaises(KeyboardInterrupt):
                nightly.run_owned([str(exe)],Path(tmp)/'job',100,clock=lambda:0,popen=lambda *a,**k:child,attach=lambda p:None,on_poll=interrupt)
            receipt=nightly.read(Path(tmp)/'job/final-process.json')
            self.assertEqual(receipt['status'],'controller_interrupted')
            self.assertTrue(receipt['controller_interrupted']);self.assertEqual(receipt['actual_exit_code'],37)
            self.assertTrue(child.terminated)

    def test_interrupted_receipt_resumes_partial_checkpoint_and_commits_complete_checkpoint(self):
        receipt={'status':'controller_interrupted','controller_interrupted':True,'actual_exit_code':37,'deadline_reached':False}
        for iterations in [0,1]:
            with self.subTest(iterations=iterations),tempfile.TemporaryDirectory() as tmp:
                c=self.campaign(tmp,receipt,iterations);c.recover()
                if iterations:
                    self.assertIsNone(c.state['pending'])
                    self.assertEqual(c.state['completed'][0]['actual_exit_code'],37)
                    self.assertTrue(c.state['completed'][0]['controller_interrupted'])
                else:self.assertIsNone(c.state['pending']['job'])

    def test_genuine_failure_stays_failed_even_with_a_complete_checkpoint(self):
        with tempfile.TemporaryDirectory() as tmp:
            c=self.campaign(tmp,{'status':'controller_error','controller_interrupted':False,'actual_exit_code':37},1)
            with self.assertRaisesRegex(ValueError,'prior owned child failed'):c.recover()
            self.assertFalse(c.state['completed'])

    def test_reused_pid_does_not_block_or_touch_unrelated_process(self):
        for recorded,current,blocked in [(10,11,False),(10,10,True),(None,11,True),(10,None,True)]:
            with self.subTest(recorded=recorded,current=current),tempfile.TemporaryDirectory() as tmp:
                c=self.campaign(tmp)
                nightly.persist(Path(tmp)/'job/start-process.json',{'pid':123,'creation_filetime':recorded})
                with patch.object(nightly.sys,'platform','win32'),patch.object(nightly,'recorded_process_state',return_value=(True,current)) as probe:
                    if blocked:
                        with self.assertRaisesRegex(ValueError,'identity'):c.recover()
                    else:c.recover();self.assertIsNone(c.state['pending']['job'])
                    probe.assert_called_once_with(123)

    def test_deadline_recovery_commits_target_checkpoint_with_nonzero_exit_provenance(self):
        with tempfile.TemporaryDirectory() as tmp:
            c=self.campaign(tmp,{'status':'exited','actual_exit_code':37,'deadline_reached':True},1)
            c.recover()
            self.assertEqual(c.state['stop_reason'],'deadline')
            self.assertIsNone(c.state['pending'])
            self.assertEqual(c.state['completed'][0]['actual_exit_code'],37)
            self.assertTrue(c.state['completed'][0]['deadline_reached'])

    def test_live_cutoff_commits_completed_checkpoint_then_stops(self):
        with tempfile.TemporaryDirectory() as tmp:
            c=self.campaign(tmp);c.lock=Mock();c.verify=Mock()
            c.plan.update(deadline_epoch=100,minimum_free_bytes=0,maximum_artifact_bytes=10**9,trainer='fake')
            c.state['pending'].update(job=None,config='config',source_run=None)
            def finish_at_cutoff(*args,**kwargs):
                path=Path(c.state['pending']['run'])/'checkpoint.json'
                checkpoint=nightly.read(path);checkpoint['completed_iterations']=1;nightly.persist(path,checkpoint)
                return {'status':'exited','actual_exit_code':37,'deadline_reached':True}
            with patch.object(nightly.time,'time',return_value=1),patch.object(nightly,'run_owned',side_effect=finish_at_cutoff) as child:
                self.assertEqual(c.run(),0)
            child.assert_called_once();c.lock.close.assert_called_once()
            self.assertIsNone(c.state['pending']);self.assertEqual(c.state['stop_reason'],'deadline')
            self.assertEqual(c.state['completed'][0]['actual_exit_code'],37)
            self.assertTrue(c.state['completed'][0]['deadline_reached'])

    @unittest.skipUnless(nightly.sys.platform=='win32','Win32 identity contract')
    def test_win32_creation_identity_matches_current_process_probe(self):
        kernel=nightly.ctypes.WinDLL('kernel32',use_last_error=True)
        kernel.GetCurrentProcess.restype=nightly.wintypes.HANDLE
        creation=nightly.creation_identity(kernel.GetCurrentProcess())
        self.assertGreater(creation,0)
        alive,observed=nightly.recorded_process_state(__import__('os').getpid())
        self.assertTrue(alive);self.assertEqual(observed,creation)

    def test_campaign_initialization_failure_releases_lock_immediately(self):
        with tempfile.TemporaryDirectory() as tmp:
            with self.assertRaises(FileNotFoundError):nightly.Campaign(tmp)
            lock=nightly.OutputLock(tmp);lock.close()

    def test_cutoff_before_popen_never_launches_child(self):
        with tempfile.TemporaryDirectory() as tmp:
            exe=Path(tmp)/'trainer';exe.write_bytes(b'fake');spawn=Mock()
            receipt=nightly.run_owned([str(exe)],Path(tmp)/'job',10,clock=lambda:10,popen=spawn)
            spawn.assert_not_called();self.assertEqual(receipt['status'],'not_started')
            self.assertIsNone(receipt['actual_exit_code']);self.assertTrue(receipt['deadline_reached'])

    def test_abandoned_preparation_folder_is_preserved_and_retry_uses_new_folder(self):
        with tempfile.TemporaryDirectory() as tmp:
            c=nightly.Campaign.__new__(nightly.Campaign);c.root=Path(tmp)
            c.plan={'sampling':{},'seed':1,'catalog':'catalog','pools':'pools'};c.state={'next_batch':0}
            orphan=Path(tmp)/'batches/batch-000000';orphan.mkdir(parents=True);(orphan/'evidence').write_text('keep')
            c.generator=Mock();c.generator.build.side_effect=ValueError('intentional stop after folder selection')
            with self.assertRaisesRegex(ValueError,'intentional stop'):c.prepare_batch()
            self.assertTrue((Path(tmp)/'batches/batch-000000-prepare-001').is_dir())
            self.assertEqual((orphan/'evidence').read_text(),'keep')

    def test_original_entrypoint_hands_resume_to_verified_frozen_controller(self):
        with tempfile.TemporaryDirectory() as tmp:
            root=Path(tmp);frozen=root/'frozen.py';frozen.write_text('frozen')
            nightly.persist(root/'plan.json',{'frozen_sha256':{str(frozen):nightly.sha_file(frozen)},'scripts':{'run-procedural-training.py':str(frozen)}})
            with patch.object(nightly.sys,'platform','win32'),patch.object(nightly.sys,'argv',['controller','--resume',str(root)]),patch.object(nightly.subprocess,'call',return_value=9) as call,patch.object(nightly,'Campaign') as campaign:
                self.assertEqual(nightly.main(),9)
                self.assertEqual(call.call_args.args[0],[nightly.sys.executable,str(frozen),'--resume',str(root.resolve())])
                campaign.assert_not_called()

    def test_cutoff_requires_explicit_offset_and_is_absolute(self):
        instant=nightly.parse_deadline('2026-10-24T07:00:00-07:00')
        self.assertEqual(datetime.datetime.fromtimestamp(instant,datetime.timezone.utc).isoformat(),'2026-10-24T14:00:00+00:00')
        for bad in ['2026-10-24T07:00:00','tomorrow','2026-99-99T07:00:00Z']:
            with self.assertRaises(ValueError):nightly.parse_deadline(bad)

    def test_deadline_stops_only_owned_child_and_records_actual_exit(self):
        clock=Clock();children=[]
        def factory(*args,**kwargs):
            child=Child();children.append(child);return child
        with tempfile.TemporaryDirectory() as tmp:
            exe=Path(tmp)/'trainer';exe.write_bytes(b'qualified fake')
            result=nightly.run_owned([str(exe)],Path(tmp)/'job',3,
                clock=clock,sleep=clock.sleep,popen=factory,attach=lambda p:None)
            self.assertEqual(len(children),1)
            self.assertTrue(children[0].terminated)
            self.assertEqual(result['actual_exit_code'],37)
            self.assertTrue(result['deadline_reached'])
            self.assertEqual(clock.value,3)
            self.assertEqual(json.loads((Path(tmp)/'job/final-process.json').read_text())['actual_exit_code'],37)

    def test_completed_child_is_never_mistaken_for_deadline_termination(self):
        with tempfile.TemporaryDirectory() as tmp:
            exe=Path(tmp)/'trainer';exe.write_bytes(b'fake')
            child=Child();child.code=0
            result=nightly.run_owned([str(exe)],Path(tmp)/'job',99,
                clock=lambda:0,sleep=lambda seconds:None,popen=lambda *a,**k:child,attach=lambda p:None)
            self.assertFalse(child.terminated)
            self.assertFalse(result['deadline_reached'])
            self.assertEqual(result['actual_exit_code'],0)

    def test_duplicate_controller_lock_is_rejected_and_released(self):
        with tempfile.TemporaryDirectory() as tmp:
            first=nightly.OutputLock(Path(tmp))
            with self.assertRaises(ValueError):nightly.OutputLock(Path(tmp))
            first.close()
            second=nightly.OutputLock(Path(tmp));second.close()

    def test_frozen_input_change_fails_closed(self):
        with tempfile.TemporaryDirectory() as tmp:
            path=Path(tmp)/'policy';path.write_bytes(b'old')
            bindings={str(path):nightly.sha_file(path)}
            nightly.verify_files(bindings)
            path.write_bytes(b'changed')
            with self.assertRaisesRegex(ValueError,'changed'):nightly.verify_files(bindings)

    def test_partition_and_batch_seeds_are_deterministic_and_distinct(self):
        seeds=[nightly.batch_seed(71,index) for index in range(100)]
        self.assertEqual(len(set(seeds)),100)
        self.assertEqual(seeds,[nightly.batch_seed(71,index) for index in range(100)])
        self.assertNotEqual(nightly.batch_seed(71,0),nightly.batch_seed(72,0))

    def test_remaining_updates_never_replay_committed_iteration(self):
        self.assertEqual(nightly.remaining_updates({'completed_iterations':1},1),0)
        self.assertEqual(nightly.remaining_updates({'completed_iterations':0},1),1)
        with self.assertRaises(ValueError):nightly.remaining_updates({'completed_iterations':2},1)

    def test_non_default_valuation_is_rejected_for_fixed_reward_contract(self):
        with self.assertRaisesRegex(ValueError,'60'):nightly.validate_sampling({'energy_per_metal':40,'cases':24,'min_units':1,'max_units':256})
        nightly.validate_sampling({'energy_per_metal':60,'cases':24,'min_units':1,'max_units':256})


if __name__=='__main__':unittest.main()
