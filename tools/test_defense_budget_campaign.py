"""Offline campaign orchestration contracts; fake native process only."""
import importlib.util
import json
from pathlib import Path
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).parent))


class CampaignRunnerTests(unittest.TestCase):
    def setUp(self):
        self.assertIsNotNone(importlib.util.find_spec('defense_budget_campaign'), 'campaign runner missing')
        import defense_budget_campaign
        self.m = defense_budget_campaign

    def test_progress_metadata_retries_only_bounded_windows_sharing_errors(self):
        from unittest.mock import patch
        with tempfile.TemporaryDirectory() as folder:
            destination=Path(folder)/'progress.json'
            original=self.m.os.replace
            attempts=[]
            def sharing_then_success(source,target):
                attempts.append(1)
                if len(attempts)<3:
                    error=PermissionError('temporary destination sharing violation');error.winerror=5
                    raise error
                return original(source,target)
            with patch.object(self.m.os,'replace',side_effect=sharing_then_success),patch.object(self.m.time,'sleep'):
                self.m.replace_json(destination,dict(completed=17))
            self.assertEqual(len(attempts),3)
            self.assertEqual(json.loads(destination.read_text()),dict(completed=17))
            with patch.object(self.m.os,'replace',side_effect=PermissionError('permanent non-Windows denial')) as denied:
                with self.assertRaises(PermissionError):self.m.replace_json(destination,{})
                self.assertEqual(denied.call_count,1)
            error=PermissionError('still locked');error.winerror=32
            with patch.object(self.m.os,'replace',side_effect=error) as locked,patch.object(self.m.time,'sleep'):
                with self.assertRaises(PermissionError):self.m.replace_json(destination,{})
                self.assertLessEqual(locked.call_count,10)

    def fixture(self, base):
        plan = dict(schema_version=1, energy_per_metal=60, input_sha256={},
                    cases=[dict(id='deny', mission='deny_region', protected_nodes=[])],
                    designs=[dict(id='one', cost=dict(metal=85,energy=680,build_work=2400)),
                             dict(id='two', cost=dict(metal=170,energy=1360,build_work=4800))],
                    contexts=[dict(id=f'c{i}',case_index=0,archetype='raiders',level=i,seed=31,
                                   attack_cost=dict(resource_value=207*(i+1))) for i in range(3)],
                    expected_trials_per_design=3, planned_trials=9)
        path = base/'plan.json'
        path.write_text(json.dumps(plan))
        fake = base/'native.py'
        fake.write_text('''import json,sys
from pathlib import Path
a=sys.argv; ledger=Path(a[a.index('--ledger')+1])
existing=ledger.read_text().splitlines() if ledger.exists() else []
contract=json.loads(ledger.with_suffix('.contract.json').read_text())
print(json.dumps(dict(ok=True,ready=True,consumed=len(existing),max_calls=contract['max_calls'])),flush=True)
for line in sys.stdin:
 r=json.loads(line); claim=json.loads(ledger.read_text().splitlines()[-1]);n=claim['call']
 ledger.with_suffix('.execution-'+str(n)+'.json').write_text(json.dumps(claim))
 broken=not r['defenders'] or len(r['attackers'])>2
 result=dict(case_id=r['case_id'],seed=r['seed'],ticks=r['max_ticks'],fitness_qualified=True,
             breakthroughs=int(broken),denial_seconds=0 if broken else 10,extractors=[],
             extractor_losses=dict(metal=0),attacker_losses=dict(metal=0),energy_consumed=0,
             defense_cost=dict(metal=85*len(r['defenders']),energy=60*len(r['defenders']),build_work=1))
 print(json.dumps(dict(ok=True,call=n,case_id=r['case_id'],result=result)),flush=True)
''')
        return path, [sys.executable,str(fake)]

    @staticmethod
    def request(plan, design, context):
        return dict(schema_version=1,case_id=f'case-{context}',seed=31,max_ticks=300,
                    mission=dict(kind='deny_region',min=[10,10],max=[20,20]),protected_nodes=[],
                    defenders=[] if design is None else [dict(definition='armllt')]*(design+1),
                    attackers=[dict(definition='armpw')]*(context+1))

    def test_finite_parallel_calls_share_controls_and_resume_never_repeats(self):
        with tempfile.TemporaryDirectory() as directory:
            base=Path(directory);plan,command=self.fixture(base)
            summary=self.m.run_campaign(plan,command,base/'run',workers=2,request_builder=self.request)
            self.assertEqual(summary['native_calls'],9)
            self.assertEqual(summary['completed_designs'],2)
            self.assertEqual(summary['energy_to_metal'],1/60)
            for design in summary['designs']:
                self.assertEqual(design['attempted_trials'],3)
                self.assertEqual(design['outcome_counts']['resisted'],2)
                self.assertEqual(design['outcome_counts']['broken'],1)
            ledgers=[p.read_bytes() for p in sorted((base/'run').glob('worker-*/ledger.jsonl'))]
            again=self.m.run_campaign(plan,command,base/'run',workers=2,resume=True,request_builder=self.request)
            self.assertEqual(again['native_calls'],9)
            self.assertEqual(ledgers,[p.read_bytes() for p in sorted((base/'run').glob('worker-*/ledger.jsonl'))])
            self.assertTrue((base/'run/progress.json').is_file())
            self.assertTrue((base/'run/summary.json').is_file())
            records=[json.loads(line) for p in (base/'run').glob('worker-*/results*.jsonl') for line in p.read_text().splitlines()]
            self.assertEqual(sum(r['role']=='control' for r in records),3)
            self.assertEqual(len({r['job_id'] for r in records}),9)
            self.assertTrue(all(r['recorded_before_execution'] for r in records))

    def test_invalid_budgets_workers_ratio_and_changed_plan_launch_nothing(self):
        with tempfile.TemporaryDirectory() as directory:
            base=Path(directory);plan,command=self.fixture(base)
            for kwargs in [dict(workers=0),dict(max_calls=8),dict(workers=True)]:
                with self.subTest(kwargs=kwargs),self.assertRaises(ValueError):
                    self.m.run_campaign(plan,command,base/'never',request_builder=self.request,**kwargs)
                self.assertFalse((base/'never').exists())
            data=json.loads(plan.read_text());data['energy_per_metal']=50;plan.write_text(json.dumps(data))
            with self.assertRaises(ValueError):
                self.m.run_campaign(plan,command,base/'never',request_builder=self.request)
            self.assertFalse((base/'never').exists())

    def test_context_permutation_balances_work_without_losing_paired_trials(self):
        with tempfile.TemporaryDirectory() as directory:
            base=Path(directory);path,command=self.fixture(base)
            plan=json.loads(path.read_text());plan['execution_context_order']=[2,0,1]
            self.assertEqual(self.m._job(plan,0),(None,2))
            for block in range(3):
                self.assertEqual({self.m._job(plan,block*3+i)[1] for i in range(3)},{0,1,2})
            path.write_text(json.dumps(plan))
            summary=self.m.run_campaign(path,command,base/'run',workers=2,request_builder=self.request)
            for design in summary['designs']:
                self.assertEqual({p['context_index'] for p in design['points']},{0,1,2})
                self.assertEqual(design['outcome_counts']['resisted'],2)
                self.assertEqual(design['outcome_counts']['broken'],1)

    def test_consumed_orphan_slots_are_unknown_not_retried(self):
        with tempfile.TemporaryDirectory() as directory:
            base=Path(directory);plan,command=self.fixture(base)
            self.m.run_campaign(plan,command,base/'run',workers=1,request_builder=self.request)
            log=next((base/'run').glob('worker-*/results*.jsonl'))
            lines=log.read_text().splitlines()
            log.write_text('\n'.join(lines[:-1])+'\n')
            summary=self.m.run_campaign(plan,command,base/'run',workers=1,resume=True,request_builder=self.request)
            self.assertEqual(summary['native_calls'],9)
            self.assertEqual(summary['orphaned_attempts'],1)
            records=[json.loads(line) for p in (base/'run').glob('worker-*/results*.jsonl') for line in p.read_text().splitlines()]
            self.assertEqual(len({r['job_id'] for r in records}),9)
            self.assertEqual(sum(r.get('reason')=='consumed registration has no durable result; no retry' for r in records),1)

    def test_exclusive_campaign_lock_and_cancellation_prevent_extra_work(self):
        from unittest.mock import patch
        self.assertTrue(hasattr(self.m, 'CampaignLock'))
        with tempfile.TemporaryDirectory() as directory:
            base=Path(directory)
            with self.m.CampaignLock(base):
                with self.assertRaises(ValueError):
                    with self.m.CampaignLock(base):
                        self.fail('second owner acquired live campaign')
            with self.m.CampaignLock(base):
                pass
            plan,command=self.fixture(base)
            with patch.object(self.m,'replace_json',side_effect=KeyboardInterrupt):
                with self.assertRaises(KeyboardInterrupt):
                    self.m.run_campaign(plan,command,base/'run',workers=2,request_builder=self.request)
            consumed=sum(len(p.read_text().splitlines()) for p in (base/'run').glob('worker-*/ledger.jsonl'))
            self.assertLess(consumed,9)

    def test_full_send_and_response_deadline_kills_only_its_owned_worker(self):
        import threading
        import time
        with tempfile.TemporaryDirectory() as directory:
            base=Path(directory)
            fake=base/'blocked.py'
            fake.write_text('import json,time\nprint(json.dumps(dict(ok=True,ready=True,consumed=0)),flush=True)\ntime.sleep(30)\n')
            native=self.m.StreamNative([sys.executable,str(fake)],base/'ledger.jsonl',.5)
            native.start()
            errors=[]
            def execute():
                try:
                    native.execute(b'x'*(8*1024*1024))
                except Exception as exc:
                    errors.append(exc)
            thread=threading.Thread(target=execute,daemon=True)
            started=time.monotonic();thread.start();thread.join(2)
            hung=thread.is_alive()
            if hung:
                native.process.kill()
                thread.join(3)
            native.close()
            self.assertFalse(hung,'timeout must include a blocked request pipe write')
            self.assertLess(time.monotonic()-started,2)
            self.assertTrue(errors)

    def test_resume_rejects_changed_command_timeout_and_scoring_source(self):
        from unittest.mock import patch
        with tempfile.TemporaryDirectory() as directory:
            base=Path(directory);plan,command=self.fixture(base)
            self.m.run_campaign(plan,command,base/'run',workers=1,request_builder=self.request)
            for changes in [dict(timeout=181),dict(executable=command+['--changed'])]:
                options=dict(executable=command,timeout=180);options.update(changes)
                with self.subTest(changes=changes),self.assertRaisesRegex(ValueError,'resume identity'):
                    self.m.run_campaign(plan,options.pop('executable'),base/'run',workers=1,resume=True,
                                        request_builder=self.request,**options)
            original=self.m.sha256
            with patch.object(self.m,'sha256',side_effect=lambda p:'0'*64 if Path(p).name=='defense_template_ladders.py' else original(p)):
                with self.assertRaisesRegex(ValueError,'resume identity'):
                    self.m.run_campaign(plan,command,base/'run',workers=1,resume=True,request_builder=self.request)

    def test_resume_binds_each_result_to_exact_registration(self):
        with tempfile.TemporaryDirectory() as directory:
            base=Path(directory);plan,command=self.fixture(base)
            self.m.run_campaign(plan,command,base/'run',workers=1,request_builder=self.request)
            log=next((base/'run').glob('worker-*/results*.jsonl'))
            original=log.read_bytes()
            for field,value in [('call',99),('worker',1),('context_index',2),('design_index',1),
                                ('role','defense'),('input_sha256','0'*64),('job_id',999)]:
                rows=[json.loads(line) for line in original.splitlines()]
                rows[0][field]=value
                log.write_bytes(b''.join(self.m.line_bytes(row) for row in rows))
                with self.subTest(field=field),self.assertRaisesRegex(ValueError,'registration|allocation|binding'):
                    self.m.run_campaign(plan,command,base/'run',workers=1,resume=True,request_builder=self.request)
                log.write_bytes(original)

    def test_full_plan_rejects_native_ledger_overflow_before_creating_run(self):
        from unittest.mock import patch
        with tempfile.TemporaryDirectory() as directory:
            base=Path(directory);plan,command=self.fixture(base)
            data=json.loads(plan.read_text())
            data['designs']=[data['designs'][0]]*459
            data['contexts']=[data['contexts'][0]]*256
            plan.write_text(json.dumps(data))
            with patch.object(self.m,'StreamNative',side_effect=AssertionError('must reject before worker creation')):
                with self.assertRaisesRegex(ValueError,'100000|100,000'):
                    self.m.run_campaign(plan,command,base/'never',workers=1,request_builder=self.request)
            self.assertFalse((base/'never').exists())

    def test_timed_out_slot_is_failed_and_restart_never_retries_it(self):
        with tempfile.TemporaryDirectory() as directory:
            base=Path(directory);plan,command=self.fixture(base)
            fake=Path(command[1]);text=fake.read_text()
            text=text.replace('import json,sys','import json,sys,time')
            text=text.replace(' broken=not r['," if n==1: time.sleep(30)\n broken=not r[")
            fake.write_text(text)
            summary=self.m.run_campaign(plan,command,base/'run',workers=1,timeout=.5,request_builder=self.request)
            self.assertEqual(summary['native_calls'],9)
            records=[json.loads(line) for p in (base/'run').glob('worker-*/results*.jsonl') for line in p.read_text().splitlines()]
            self.assertEqual(records[0]['status'],'failed')
            self.assertEqual(sorted(r['call'] for r in records),list(range(1,10)))
            self.assertEqual(len(list((base/'run/worker-00').glob('ledger.execution-*.json'))),9)
            self.assertEqual(summary['designs'][0]['outcome_counts']['unknown'],1)
            self.assertEqual(summary['designs'][0]['qualified_fitness_trials'],2)

    def test_advisory_campaign_lock_is_released_when_owner_process_dies(self):
        import subprocess
        with tempfile.TemporaryDirectory() as directory:
            script=('import sys,time\nfrom pathlib import Path\n'
                    'sys.path.insert(0,sys.argv[2])\nfrom defense_budget_campaign import CampaignLock\n'
                    'with CampaignLock(Path(sys.argv[1])):\n print("locked",flush=True)\n time.sleep(30)\n')
            child=subprocess.Popen([sys.executable,'-B','-c',script,directory,str(Path(__file__).parent)],stdout=subprocess.PIPE)
            try:
                self.assertEqual(child.stdout.readline().strip(),b'locked')
                with self.assertRaisesRegex(ValueError,'live owner'):
                    with self.m.CampaignLock(directory):
                        self.fail('live owner lock was ignored')
                child.kill();child.wait(timeout=3)
                with self.m.CampaignLock(directory):
                    pass
            finally:
                if child.poll() is None:
                    child.kill();child.wait(timeout=3)
                child.stdout.close()

    def test_main_failure_kills_active_owned_child_and_stops_registration(self):
        import subprocess
        import time
        from unittest.mock import patch
        with tempfile.TemporaryDirectory() as directory:
            base=Path(directory);plan,command=self.fixture(base)
            fake=Path(command[1]);text=fake.read_text().replace('import json,sys','import json,sys,time')
            text=text.replace(' broken=not r['," if n==1: time.sleep(30)\n broken=not r[")
            fake.write_text(text)
            outsider=subprocess.Popen([sys.executable,'-B','-c','import time;time.sleep(30)'])
            original_start=self.m.StreamNative.start
            captured=[]
            def start(native):
                ready=original_start(native)
                captured.append(native.process)
                return ready
            original_replace=self.m.replace_json
            def progress(path,value):
                ledger=base/'run/worker-00/ledger.jsonl'
                if ledger.exists() and ledger.stat().st_size:
                    raise RuntimeError('progress write deliberately failed')
                return original_replace(path,value)
            begin=time.monotonic()
            try:
                with patch.object(self.m.StreamNative,'start',start),patch.object(self.m,'replace_json',progress):
                    with self.assertRaisesRegex(RuntimeError,'progress write'):
                        self.m.run_campaign(plan,command,base/'run',workers=1,timeout=10,request_builder=self.request)
                self.assertLess(time.monotonic()-begin,3)
                self.assertEqual(len((base/'run/worker-00/ledger.jsonl').read_text().splitlines()),1)
                self.assertTrue(captured)
                self.assertTrue(all(child.poll() is not None for child in captured))
                self.assertIsNone(outsider.poll(),'cleanup must leave unrelated processes alone')
                with self.m.CampaignLock(base/'run'):
                    pass
            finally:
                outsider.kill();outsider.wait(timeout=3)

    def test_resume_rejects_out_of_range_matching_ledger_and_result(self):
        from unittest.mock import patch
        with tempfile.TemporaryDirectory() as directory:
            base=Path(directory);plan,command=self.fixture(base)
            self.m.run_campaign(plan,command,base/'run',workers=1,request_builder=self.request)
            ledger=base/'run/worker-00/ledger.jsonl'
            rows=[json.loads(line) for line in ledger.read_text().splitlines()]
            rows[0]['job_id']=9
            ledger.write_bytes(b''.join(self.m.line_bytes(row) for row in rows))
            log=next((base/'run').glob('worker-*/results*.jsonl'))
            records=[json.loads(line) for line in log.read_text().splitlines()]
            records[0].update(job_id=9,design_index=2,context_index=0,role='defense')
            log.write_bytes(b''.join(self.m.line_bytes(record) for record in records))
            with patch.object(self.m,'StreamNative',side_effect=AssertionError('no worker for invalid resume')):
                with self.assertRaisesRegex(ValueError,'allocation'):
                    self.m.run_campaign(plan,command,base/'run',workers=1,resume=True,request_builder=self.request)

    def test_slow_bootstrap_has_a_separate_deadline_from_short_trials(self):
        with tempfile.TemporaryDirectory() as directory:
            base=Path(directory);fake=base/'slow-ready.py'
            fake.write_text('import json,sys,time\ntime.sleep(.4)\n'
                'print(json.dumps(dict(ok=True,ready=True,consumed=0)),flush=True)\n'
                'for line in sys.stdin: pass\n')
            native=self.m.StreamNative([sys.executable,str(fake)],base/'ledger.jsonl',.05)
            try:
                self.assertTrue(native.start()['ready'])
                self.assertEqual(native.timeout,.05,'bootstrap allowance must not loosen trial timeout')
            finally:
                native.close()

    def test_cleanup_failure_still_closes_stderr_and_reaps_owned_child(self):
        with tempfile.TemporaryDirectory() as directory:
            base=Path(directory);fake=base/'ready.py'
            fake.write_text('import json,sys\nprint(json.dumps(dict(ok=True,ready=True,consumed=0)),flush=True)\n'
                            'for line in sys.stdin: pass\n')
            native=self.m.StreamNative([sys.executable,str(fake)],base/'ledger.jsonl',10)
            native.start()
            process,stderr,stdout=native.process,native.stderr,native.process.stdout
            reader=native.reader
            class InterruptedClose:
                def close(self):
                    stdout.close()
                    raise OSError('interrupted stdout cleanup')
            process.stdout=InterruptedClose()
            try:
                try:
                    native.close()
                except OSError:
                    pass
                self.assertTrue(stderr.closed,'one pipe cleanup error must not leak the inherited stderr file')
                self.assertIsNone(native.process)
                self.assertIsNotNone(process.poll())
                self.assertTrue(stdout.closed)
                self.assertTrue(process.stdin.closed)
                self.assertFalse(reader.is_alive())
            finally:
                process.stdout=stdout
                native.close()

    def test_cancellation_during_process_creation_cleans_failed_start_completely(self):
        import threading
        from unittest.mock import patch
        with tempfile.TemporaryDirectory() as directory:
            base=Path(directory);fake=base/'ready.py'
            fake.write_text('import json,sys\nprint(json.dumps(dict(ok=True,ready=True,consumed=0)),flush=True)\n'
                            'for line in sys.stdin: pass\n')
            cancel=threading.Event()
            native=self.m.StreamNative([sys.executable,str(fake)],base/'ledger.jsonl',10,cancellation=cancel)
            original=self.m.subprocess.Popen;owned=[]
            def create(*args,**kwargs):
                process=original(*args,**kwargs)
                owned.append((process,native.stderr))
                cancel.set()
                return process
            try:
                with patch.object(self.m.subprocess,'Popen',create):
                    with self.assertRaisesRegex(ValueError,'cancelled'):
                        native.start()
                self.assertTrue(owned[0][1].closed,'failed start must release its stderr handle')
                self.assertIsNotNone(owned[0][0].poll())
                self.assertIsNone(native.process)
            finally:
                native.close()

    def test_reader_start_failure_releases_every_owned_pipe_and_preserves_error(self):
        from unittest.mock import patch
        with tempfile.TemporaryDirectory() as directory:
            base=Path(directory);fake=base/'ready.py'
            fake.write_text('import sys\nfor line in sys.stdin: pass\n')
            native=self.m.StreamNative([sys.executable,str(fake)],base/'ledger.jsonl',10)
            original=self.m.subprocess.Popen;owned=[]
            def create(*args,**kwargs):
                process=original(*args,**kwargs)
                owned.append((process,native.stderr))
                return process
            try:
                with patch.object(self.m.subprocess,'Popen',create),patch.object(self.m.threading.Thread,'start',side_effect=RuntimeError('reader start deliberately failed')):
                    with self.assertRaisesRegex(RuntimeError,'reader start deliberately failed'):
                        native.start()
                process,stderr=owned[0]
                self.assertIsNotNone(process.poll())
                self.assertTrue(process.stdin.closed)
                self.assertTrue(process.stdout.closed)
                self.assertTrue(stderr.closed)
            finally:
                native.close()
                for process,_ in owned:
                    process.stdin.close();process.stdout.close()


if __name__=='__main__':
    unittest.main()
