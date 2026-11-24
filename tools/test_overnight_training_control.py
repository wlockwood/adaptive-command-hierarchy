import json
import argparse
import datetime
from pathlib import Path
import subprocess
import sys
import tempfile
import time
import unittest

import overnight_fixed_training as runtime


class ControlTests(unittest.TestCase):
    def test_suspension_setup_failure_cleans_new_worker_before_handle_is_lost(self):
        import overnight_training_control as control_module
        from unittest import mock
        with tempfile.TemporaryDirectory() as folder:
            root=Path(folder);ledger=runtime.Ledger(root/'ledger.jsonl',1,1)
            watch=runtime.Watch(root,dict(cap_bytes=10**8,min_free_bytes=0,stall_seconds=300))
            control=control_module.TrainingControl(root,ledger,watch)
            workers=[]
            def create():
                worker=subprocess.Popen([sys.executable,'-c','import time;time.sleep(30)'])
                workers.append(worker)
                return worker
            try:
                with mock.patch.object(control_module,'OwnedSuspension',side_effect=RuntimeError('suspension setup failed')):
                    with self.assertRaisesRegex(RuntimeError,'suspension setup failed'):
                        control.start_process(create)
                self.assertEqual(len(workers),1)
                self.assertIsNotNone(workers[0].poll(),'failed registration orphaned a live worker')
                self.assertFalse(control.children)
            finally:
                for worker in workers:
                    if worker.poll() is None:worker.kill()
                    worker.wait(timeout=3)
                control.close()

    def test_explicit_pause_excludes_stall_time_without_resetting_previous_age(self):
        with tempfile.TemporaryDirectory() as folder:
            now = [0.]
            watch = runtime.Watch(Path(folder), dict(cap_bytes=10**8, min_free_bytes=0, stall_seconds=300),
                                  clock=lambda: now[0], wall=lambda: now[0])
            watch.poll()
            now[0] = 250.
            watch.set_training_paused(True)
            now[0] = 1250.
            self.assertIsNone(watch.poll())
            watch.set_training_paused(False)
            self.assertEqual(watch.explicit_paused_seconds, 1000.)
            now[0] = 1301.
            self.assertEqual(watch.poll(), 'no_native_or_commit_progress')

    def test_real_fake_worker_stops_and_resumes_without_losing_process_state(self):
        from overnight_training_control import OwnedSuspension
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder)/'counter'
            code = ('import pathlib,time; p=pathlib.Path(' + repr(str(path)) + ')\n'
                    "while True:\n p.open('a').write('x'); time.sleep(.02)\n")
            process = subprocess.Popen([sys.executable, '-c', code])
            try:
                until = time.time()+3
                while not path.exists() and time.time()<until: time.sleep(.01)
                self.assertTrue(path.exists())
                suspension = OwnedSuspension(process)
                suspension.set_paused(True)
                time.sleep(.05)
                before = path.stat().st_size
                time.sleep(.15)
                self.assertEqual(path.stat().st_size, before)
                suspension.set_paused(False)
                until = time.time()+3
                while path.stat().st_size==before and time.time()<until: time.sleep(.01)
                self.assertGreater(path.stat().st_size, before)
            finally:
                process.kill(); process.wait(timeout=3)

    def test_control_request_is_scoped_to_active_session_and_acknowledged(self):
        from overnight_training_control import TrainingControl, request_control
        with tempfile.TemporaryDirectory() as folder:
            root=Path(folder); ledger=runtime.Ledger(root/'ledger.jsonl', 1, 1)
            watch=runtime.Watch(root, dict(cap_bytes=10**8,min_free_bytes=0,stall_seconds=300))
            class Suspension:
                paused=False
                def set_paused(self, value): self.paused=value
            control=TrainingControl(root, ledger, watch)
            suspension=Suspension()
            control.poll(suspension)
            request_control(root, 'pause', wait_seconds=0)
            control.poll(suspension)
            self.assertTrue(suspension.paused)
            self.assertEqual(json.loads((root/'control-state.json').read_text())['state'], 'paused')
            request_control(root, 'resume', wait_seconds=0)
            control.poll(suspension)
            self.assertFalse(suspension.paused)
            control.close()

    def test_paused_owned_attempt_still_stops_at_absolute_deadline(self):
        from overnight_training_control import TrainingControl, request_control
        import threading
        with tempfile.TemporaryDirectory() as folder:
            root=Path(folder);ledger=runtime.Ledger(root/'ledger.jsonl',1,1)
            watch=runtime.Watch(root,dict(cap_bytes=10**8,min_free_bytes=0,stall_seconds=300))
            control=TrainingControl(root,ledger,watch)
            class Owned:
                @staticmethod
                def attach_owned_job(process): return None
                @staticmethod
                def creation_identity(handle): return 1
            result=[]
            def run():
                result.append(runtime.owned_attempt([sys.executable,'-c','import time;time.sleep(30)'],
                              'fake',1,time.time()+3,root,ledger,Owned(),watch,control=control))
            thread=threading.Thread(target=run);thread.start()
            try:
                until=time.time()+2
                while not control.children and time.time()<until:
                    time.sleep(.02)
                request_control(root,'pause',wait_seconds=4)
                thread.join(timeout=6)
                self.assertFalse(thread.is_alive())
                self.assertEqual(result[0]['status'],'deadline')
                self.assertEqual(ledger.attempts,1)
                self.assertGreater(watch.explicit_paused_seconds,0)
            finally:
                thread.join(timeout=6);control.close()
            with self.assertRaisesRegex(ValueError, 'active'):
                request_control(root, 'pause', wait_seconds=0)

    def test_stale_session_request_cannot_suspend_new_controller(self):
        from overnight_training_control import TrainingControl
        with tempfile.TemporaryDirectory() as folder:
            root=Path(folder); ledger=runtime.Ledger(root/'ledger.jsonl', 1, 1)
            watch=runtime.Watch(root, dict(cap_bytes=10**8,min_free_bytes=0,stall_seconds=300))
            class Suspension:
                paused=False
                def set_paused(self, value): self.paused=value
            control=TrainingControl(root,ledger,watch); suspension=Suspension()
            runtime.persist(root/'control-request.json', dict(session='old',request='one',action='pause'))
            control.poll(suspension)
            self.assertFalse(suspension.paused)
            control.close()

    def test_parallel_final_workers_pause_together_and_block_new_launches(self):
        from overnight_training_control import TrainingControl, request_control
        with tempfile.TemporaryDirectory() as folder:
            root=Path(folder);ledger=runtime.Ledger(root/'ledger.jsonl',3,3)
            watch=runtime.Watch(root,dict(cap_bytes=10**8,min_free_bytes=0,stall_seconds=300))
            control=TrainingControl(root,ledger,watch);children=[]
            try:
                for index in range(2):
                    path=root/str(index)
                    code=('import pathlib,time;p=pathlib.Path('+repr(str(path))+')\n'
                          "while True:\n p.open('a').write('x');time.sleep(.02)\n")
                    children.append(control.start_process(lambda:subprocess.Popen([sys.executable,'-c',code])))
                until=time.time()+3
                while not all((root/str(i)).exists() for i in range(2)) and time.time()<until:time.sleep(.01)
                request_control(root,'pause',wait_seconds=0);control.poll()
                time.sleep(.05)
                counters=[(root/str(i)).stat().st_size for i in range(2)]
                time.sleep(.15)
                self.assertEqual(counters,[(root/str(i)).stat().st_size for i in range(2)])
                def forbidden():self.fail('paused controller launched another final worker')
                self.assertIsNone(control.start_process(forbidden))
                request_control(root,'resume',wait_seconds=0);control.poll()
                until=time.time()+3
                while any((root/str(i)).stat().st_size==counters[i] for i in range(2)) and time.time()<until:time.sleep(.01)
                self.assertTrue(all((root/str(i)).stat().st_size>counters[i] for i in range(2)))
                self.assertTrue(all(control.suspension(p).paused_seconds()>.15 for p in children))
            finally:
                for process in children:
                    process.kill();process.wait(timeout=3);control.unregister(process)
                control.close()

    def test_final_worker_allowance_excludes_explicit_pause(self):
        from overnight_training_control import TrainingControl,request_control
        import threading
        with tempfile.TemporaryDirectory() as folder:
            root=Path(folder);ledger=runtime.Ledger(root/'ledger.jsonl',1,1)
            limits=dict(cap_bytes=10**8,min_free_bytes=0,stall_seconds=300)
            watch=runtime.Watch(root,limits);control=TrainingControl(root,ledger,watch)
            class Owned:
                @staticmethod
                def attach_owned_job(process):return None
                @staticmethod
                def creation_identity(handle):return 1
            result=[]
            def run():
                result.append(runtime.owned_attempt([sys.executable,'-c','import time;time.sleep(30)'],
                    'final-winner-00',1,time.time()+8,root,ledger,Owned(),runtime.ResourceWatch(root,limits),
                    allowance=1.5,clock=watch.clock,control=control))
            thread=threading.Thread(target=run);thread.start()
            try:
                until=time.time()+2
                while not control.children and time.time()<until:time.sleep(.01)
                request_control(root,'pause',wait_seconds=2)
                time.sleep(1.7)
                self.assertTrue(thread.is_alive(),'paused awake allowance incorrectly expired')
                request_control(root,'resume',wait_seconds=2)
                thread.join(timeout=4)
                self.assertFalse(thread.is_alive())
                self.assertEqual(result[0]['status'],'awake_allowance')
            finally:
                thread.join(timeout=8);control.close()

    def test_paused_final_interrupt_or_failure_kills_owned_workers_before_executor_wait(self):
        from overnight_training_control import TrainingControl,request_control
        from unittest import mock
        for failure in (KeyboardInterrupt('fake Ctrl+C'),ValueError('fake final result failure')):
            with self.subTest(failure=type(failure).__name__),tempfile.TemporaryDirectory() as folder:
                root=Path(folder);ledger=runtime.Ledger(root/'ledger.jsonl',3,3)
                limits=dict(cap_bytes=10**8,min_free_bytes=0,stall_seconds=300)
                watch=runtime.Watch(root,limits);control=TrainingControl(root,ledger,watch)
                class Owned:
                    @staticmethod
                    def attach_owned_job(process):return None
                    @staticmethod
                    def creation_identity(handle):return 1
                unrelated=subprocess.Popen([sys.executable,'-c','import time;time.sleep(30)'])
                paused=[];interrupted=[]
                def evaluate(index):
                    return runtime.owned_attempt([sys.executable,'-c','import time;time.sleep(30)'],
                        'final-'+str(index),1,time.time()+6,root,ledger,Owned(),runtime.ResourceWatch(root,limits),
                        allowance=300,clock=watch.clock,control=control)
                def interrupt(futures):
                    until=time.time()+2
                    while len(control.children)<2 and time.time()<until:time.sleep(.01)
                    self.assertEqual(len(control.children),2)
                    request_control(root,'pause',wait_seconds=2)
                    paused.extend(control.children.values())
                    self.assertTrue(all(item.paused for item in paused))
                    interrupted.append(time.monotonic())
                    if isinstance(failure,KeyboardInterrupt):raise failure
                    failed=runtime.concurrent.futures.Future()
                    failed.set_exception(failure)
                    return iter([failed])
                try:
                    with mock.patch.object(runtime.concurrent.futures,'as_completed',side_effect=interrupt):
                        with self.assertRaises(type(failure)):
                            runtime.collect_final_results([0,1,2],evaluate,2,control)
                    self.assertLess(time.monotonic()-interrupted[0],2)
                    self.assertTrue(all(item.process.poll() is not None for item in paused))
                    self.assertTrue(all(item.paused for item in paused),'cancellation resumed compute')
                    self.assertEqual(len([row for row in ledger.path.read_text().splitlines()
                        if json.loads(row)['event']=='launched']),2)
                    self.assertIsNone(unrelated.poll())
                finally:
                    for item in list(control.children.values()):
                        item.process.kill();item.process.wait(timeout=3)
                    unrelated.kill();unrelated.wait(timeout=3);control.close()


class ContinuationTests(unittest.TestCase):
    def source(self, root):
        source=root/'source';frozen=source/'frozen';learning=source/'learning'
        frozen.mkdir(parents=True);learning.mkdir()
        dimensions=dict(train=1,development=1,final=1)
        panels={}
        for index,label in enumerate(dimensions):
            path=frozen/(label+'.json');runtime.persist(path,dict(case=label))
            panels[label]=[dict(path=str(path),seed=index,sha256=runtime.sha(path))]
        config=dict(workers=1,iterations=10,train=[panels['train'][0]['path']],
                    development=[panels['development'][0]['path']])
        runtime.persist(frozen/'config.json',config)
        (frozen/'trainer.exe').write_bytes(b'fake')
        (frozen/'initial.json').write_bytes(b'{}')
        manifest=dict(format='ach-1225-fixed-overnight-v1',config=str(frozen/'config.json'),
            trainer=str(frozen/'trainer.exe'),initial_policy=str(frozen/'initial.json'),
            workers=1,panel_dimensions=dimensions,panels=panels,
            accounting=runtime.accounting(1,1,1,10),train_cutoff=datetime.datetime.fromtimestamp(time.time()+3600,datetime.timezone.utc).isoformat(),
            final_cutoff=datetime.datetime.fromtimestamp(time.time()+7200,datetime.timezone.utc).isoformat(),cap_bytes=4*2**30,min_free_bytes=10*2**30,stall_seconds=300,
            pins={str(p):runtime.sha(p) for p in frozen.iterdir()})
        runtime.persist(source/'manifest.json',manifest)
        checkpoint=dict(completed_iterations=3,completed_episodes=9,config=config,
                        actor_optimizer=dict(step=7),critic_optimizer=dict(step=7),rng=dict(state=123),actor={})
        runtime.persist(learning/'checkpoint.json',checkpoint)
        (learning/'training.jsonl').write_text(''.join(json.dumps(dict(iteration=i))+'\n' for i in (1,2,3)))
        runtime.persist(source/'status.json',dict(status='controller_error',charged_attempts=2,charged_episodes=23))
        runtime.persist(source/'headroom-gate.json',dict(passed=True))
        ledger=runtime.Ledger(source/'ledger.jsonl',2,23)
        ledger.charge('gate',3);ledger.charge('continuation',20)
        return source

    def test_new_continuation_keeps_checkpoint_bytes_and_separate_allowance(self):
        with tempfile.TemporaryDirectory() as folder:
            root=Path(folder);source=self.source(root);out=root/'new'
            before={str(p):p.read_bytes() for p in source.rglob('*') if p.is_file()}
            args=argparse.Namespace(source=source,out=out,iterations=2,train_cutoff=None,final_cutoff=None)
            runtime.prepare_continuation(args)
            manifest=runtime.check(out)
            self.assertEqual(manifest['accounting']['total'],6)
            self.assertEqual(manifest['accounting']['attempts'],3)
            self.assertEqual(manifest['continuation']['source_charged_episodes'],23)
            self.assertEqual((out/'frozen/resume/checkpoint.json').read_bytes(),(source/'learning/checkpoint.json').read_bytes())
            self.assertEqual(before,{str(p):p.read_bytes() for p in source.rglob('*') if p.is_file()})
            self.assertFalse((out/'ledger.jsonl').exists())
            contract=out/'continuation-contract.json'
            self.assertEqual(runtime.check(out,contract,runtime.sha(contract)),manifest)
            self.assertTrue((out/'START.ps1').is_file())

    def test_continuation_rejects_final_exposure_and_existing_output(self):
        with tempfile.TemporaryDirectory() as folder:
            root=Path(folder);source=self.source(root);out=root/'new'
            args=argparse.Namespace(source=source,out=out,iterations=2,train_cutoff=None,final_cutoff=None)
            (source/'final').mkdir()
            with self.assertRaisesRegex(ValueError,'final'):
                runtime.prepare_continuation(args)
            self.assertFalse(out.exists())

    def test_expired_continuation_requires_explicit_replacement_cutoffs(self):
        from unittest import mock
        with tempfile.TemporaryDirectory() as folder:
            root=Path(folder);source=self.source(root);out=root/'new'
            args=argparse.Namespace(source=source,out=out,iterations=2,train_cutoff=None,final_cutoff=None)
            with mock.patch.object(runtime.time,'time',return_value=time.time()+3*3600):
                with self.assertRaisesRegex(ValueError,'explicitly supply'):
                    runtime.prepare_continuation(args)
            self.assertFalse(out.exists())
            args.train_cutoff=datetime.datetime.fromtimestamp(time.time()+4*3600,datetime.timezone.utc).isoformat()
            args.final_cutoff=datetime.datetime.fromtimestamp(time.time()+5*3600,datetime.timezone.utc).isoformat()
            with mock.patch.object(runtime.time,'time',return_value=time.time()+3*3600):
                runtime.prepare_continuation(args)
            self.assertEqual(runtime.read(out/'manifest.json')['train_cutoff'],args.train_cutoff)

    def test_existing_continuation_output_and_missing_headroom_are_refused(self):
        with tempfile.TemporaryDirectory() as folder:
            root=Path(folder);source=self.source(root);out=root/'new'
            args=argparse.Namespace(source=source,out=out,iterations=2,train_cutoff=None,final_cutoff=None)
            runtime.persist(source/'headroom-gate.json',dict(passed=False))
            with self.assertRaisesRegex(ValueError,'headroom'):runtime.prepare_continuation(args)
            out.mkdir()
            with self.assertRaisesRegex(ValueError,'NEW'):runtime.prepare_continuation(args)

    def test_continuation_launch_restores_full_checkpoint_and_precharges_only_new_allowance(self):
        from unittest import mock
        with tempfile.TemporaryDirectory() as folder:
            root=Path(folder);source=self.source(root);out=root/'new'
            args=argparse.Namespace(source=source,out=out,iterations=2,train_cutoff=None,final_cutoff=None)
            runtime.prepare_continuation(args)
            manifest=runtime.read(out/'manifest.json')
            contract=out/'root-contract.json'
            runtime.persist(contract,dict(format='ach-1225-root-contract-v1',root_reviewed=True,
                manifest_sha256=runtime.sha(out/'manifest.json'),max_attempts=3,max_episodes=6,
                train_cutoff=manifest['train_cutoff'],final_cutoff=manifest['final_cutoff'],
                cap_bytes=4*2**30,min_free_bytes=10*2**30,stall_seconds=300))
            def fake(argv,key,episodes,deadline,root,ledger,owned,watch,env,**kwargs):
                self.assertEqual(argv[1],'--gradient-resume')
                self.assertEqual(argv[-1],'2')
                self.assertEqual(episodes,4)
                self.assertEqual((root/'learning/checkpoint.json').read_bytes(),(source/'learning/checkpoint.json').read_bytes())
                ledger.charge(key,episodes)
                return dict(status='failed')
            with mock.patch.object(runtime,'owned_attempt',side_effect=fake):
                runtime._run_with_power(out,contract,runtime.sha(contract))
            status=runtime.read(out/'status.json')
            self.assertEqual(status['status'],'continuation_failed')
            self.assertEqual(status['charged_episodes'],4)
            self.assertFalse((out/'final').exists())


if __name__ == '__main__': unittest.main()
