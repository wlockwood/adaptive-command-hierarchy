"""Finalizer provenance and completion gates; synthetic evidence, no native calls."""
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import sys
import tempfile
import time
import unittest
from unittest.mock import patch


def encoded(value):
    return (json.dumps(value, sort_keys=True, separators=(',', ':'), allow_nan=False) + '\n').encode()


def sha(raw):
    return hashlib.sha256(raw).hexdigest()


def fnv(raw):
    value = 14695981039346656037
    for byte in raw:
        value = ((value ^ byte) * 1099511628211) & 0xffffffffffffffff
    return f'fnv1a64:{value:016x}'


def fixture(base):
    run, source = base / 'run', base / 'execution-source'
    run.mkdir(); source.mkdir()
    native = base / 'frozen.exe'; native.write_bytes(b'not an executable; evidence fixture only')
    source_code = {
        'defense_budget_campaign.py': '''import json
def line_bytes(value):
 return (json.dumps(value,sort_keys=True,separators=(',',':'),allow_nan=False)+'\\n').encode()
def _job(plan,job):
 block,offset=divmod(job,len(plan['contexts']))
 context=plan['execution_context_order'][(offset+block*37)%len(plan['contexts'])]
 return (None if block==0 else block-1),context
''',
        'defense_campaign_plan.py': '''def request_for_job(plan,design,context):
 c=plan['contexts'][context]
 return dict(case_id='deny',seed=c['seed'],max_ticks=300,defenders=[] if design is None else [design],context=context)
'''}
    for name, code in source_code.items():
        (source / name).write_text(code)
    source_hashes = {name: sha((source / name).read_bytes()) for name in source_code}
    (source / 'source.sha256.json').write_bytes(encoded(source_hashes))
    frozen = base / 'map.json'; frozen.write_bytes(b'fixed map source bytes')
    plan = dict(schema_version=1, energy_per_metal=60, planned_trials=6,
        cases=[dict(id='deny', mission='deny_region', protected_nodes=[])],
        designs=[dict(id='small', counts={'armllt': 1}, strict=True, out_of_core=False,
                      cost=dict(metal=85,energy=680,build_work=2400)),
                 dict(id='expanded', counts={'armguard': 2}, strict=False,out_of_core=True,
                      cost=dict(metal=2500,energy=25000,build_work=38600))],
        contexts=[dict(id='c0',seed=31,case_index=0),dict(id='c1',seed=47,case_index=0)],
        execution_context_order=[1,0],input_sha256={str(frozen):sha(frozen.read_bytes())},
        limitations=['Fixture observations do not establish engine parity.'])
    raw = encoded(plan); (run / 'plan.json').write_bytes(raw)
    receipt = dict(schema_version=1,plan_sha256=sha(raw),executable_sha256=sha(native.read_bytes()),
        workers=2,planned_calls=6,design_count=2,energy_per_metal=60,command=[str(native)],
        command_file_sha256={str(native):sha(native.read_bytes())},source_sha256=source_hashes)
    (run / 'receipt.json').write_bytes(encoded(receipt))
    for worker in range(2):
        directory = run / f'worker-{worker:02}'; directory.mkdir()
        (directory / 'ledger.contract.json').write_bytes(encoded(dict(schema_version=1,max_calls=3)))
        registrations, results = [], []
        for call, job in enumerate(range(worker,6,2),1):
            block, offset = divmod(job,2)
            context = plan['execution_context_order'][(offset+block*37)%2]
            design = None if block == 0 else block-1
            request = dict(case_id='deny',seed=plan['contexts'][context]['seed'],max_ticks=300,
                           defenders=[] if design is None else [design],context=context)
            payload = encoded(request)
            registration = dict(call=call,job_id=job,case_id='deny',max_ticks=300,
                input_fnv1a64=fnv(payload),input_sha256=sha(payload),recorded_before_execution=True)
            registrations.append(registration)
            (directory / f'ledger.execution-{call}.json').write_bytes(encoded(registration))
            results.append(dict(job_id=job,design_index=design,context_index=context,worker=worker,
                call=call,role='control' if design is None else 'defense',status='ok',
                input_sha256=sha(payload),recorded_before_execution=True,
                outcome='resisted' if design is not None else None,
                result=dict(case_id='deny',seed=request['seed'],ticks=300,fitness_qualified=True)))
        (directory / 'ledger.jsonl').write_bytes(b''.join(map(encoded,registrations)))
        (directory / 'results-00000.jsonl').write_bytes(b''.join(map(encoded,results)))
    summary = dict(complete=True,native_calls=6,planned_calls=6,completed_designs=2,
                   status_counts=dict(ok=6,unqualified=0,failed=0,unknown=0))
    (run / 'summary.json').write_bytes(encoded(summary))
    analyst = base / 'analyst.py'
    analyst.write_text('''import argparse,json,pathlib,hashlib
p=argparse.ArgumentParser();p.add_argument('run');p.add_argument('--output');p.add_argument('--plan');p.add_argument('--plot',action='store_true');a=p.parse_args()
r=pathlib.Path(a.run);receipt=json.loads((r/'receipt.json').read_bytes());summary=json.loads((r/'summary.json').read_bytes())
hashes={str(p.relative_to(r)):hashlib.sha256(p.read_bytes()).hexdigest() for p in r.glob('worker-*/results*.jsonl')}
result=dict(complete=True,full_campaign_complete=True,attempted_calls=6,planned_calls=6,distinct_request_count=6,
 plan_sha256=receipt['plan_sha256'],native_executable_sha256=receipt['executable_sha256'],
 receipt_sha256=hashlib.sha256((r/'receipt.json').read_bytes()).hexdigest(),result_file_sha256=hashes,
 selected_design_count=2,status_counts=summary['status_counts'])
o=pathlib.Path(a.output);o.mkdir();(o/'analysis.json').write_text(json.dumps(result))
''')
    return run, source, analyst


class FinalizerTests(unittest.TestCase):
    def setUp(self):
        path = Path(__file__).with_name('finalize-defense-budget-campaign.py')
        self.assertTrue(path.is_file(), 'offline completion finalizer is missing')
        spec = importlib.util.spec_from_file_location('budget_finalizer_under_test', path)
        self.m = importlib.util.module_from_spec(spec); spec.loader.exec_module(self.m)

    def test_complete_audit_reconstructs_permuted_jobs_and_claims(self):
        with tempfile.TemporaryDirectory() as td:
            run, source, _ = fixture(Path(td))
            result = self.m.audit_campaign(run, execution_source=source)
            self.assertTrue(result['verified'])
            self.assertEqual(result['registered_attempts'], 6)
            self.assertEqual(result['distinct_request_count'], 6)
            self.assertEqual(result['claims_checked'], 6)
            self.assertEqual(result['trials_per_design'], [2,2])
            self.assertEqual(result['cohorts'], dict(strict=1,expanded=1))

    def test_agreeing_forged_hashes_still_fail_config_reconstruction(self):
        with tempfile.TemporaryDirectory() as td:
            run, source, _ = fixture(Path(td))
            directory = run / 'worker-00'
            registrations = [json.loads(l) for l in (directory/'ledger.jsonl').read_text().splitlines()]
            results = [json.loads(l) for l in (directory/'results-00000.jsonl').read_text().splitlines()]
            registrations[0]['input_sha256'] = '0'*64
            results[0]['input_sha256'] = '0'*64
            (directory/'ledger.jsonl').write_bytes(b''.join(map(encoded,registrations)))
            (directory/'ledger.execution-1.json').write_bytes(encoded(registrations[0]))
            (directory/'results-00000.jsonl').write_bytes(b''.join(map(encoded,results)))
            with self.assertRaisesRegex(ValueError, 'reconstructed'):
                self.m.audit_campaign(run, execution_source=source)

    def test_duplicate_job_and_wrong_atomic_claim_are_rejected(self):
        for change in ('duplicate','claim'):
            with self.subTest(change=change), tempfile.TemporaryDirectory() as td:
                run, source, _ = fixture(Path(td)); directory=run/'worker-00'
                if change == 'duplicate':
                    path=directory/'results-00000.jsonl'
                    path.write_bytes(path.read_bytes()+path.read_bytes().splitlines(keepends=True)[0])
                else:
                    path=directory/'ledger.execution-1.json'
                    claim=json.loads(path.read_bytes());claim['input_fnv1a64']='wrong';path.write_bytes(encoded(claim))
                with self.assertRaises(ValueError):
                    self.m.audit_campaign(run, execution_source=source)

    def test_known_abandoned_slot_can_lack_claim_but_remains_unknown(self):
        with tempfile.TemporaryDirectory() as td:
            run, source, _ = fixture(Path(td));directory=run/'worker-00'
            path=directory/'results-00000.jsonl';rows=[json.loads(l) for l in path.read_text().splitlines()]
            rows[0].update(status='unknown',outcome='unknown',orphaned=True,
                reason='consumed registration has no durable result; no retry')
            rows[0].pop('result');path.write_bytes(b''.join(map(encoded,rows)))
            (directory/'ledger.execution-1.json').unlink()
            summary=json.loads((run/'summary.json').read_bytes())
            summary['status_counts'].update(ok=5,unknown=1);(run/'summary.json').write_bytes(encoded(summary))
            result=self.m.audit_campaign(run,execution_source=source)
            self.assertEqual(result['known_abandoned_without_claim'],1)
            self.assertEqual(result['status_counts']['unknown'],1)

    def test_source_executable_and_frozen_input_mutations_are_rejected(self):
        for label in ('source','exe','map'):
            with self.subTest(label=label),tempfile.TemporaryDirectory() as td:
                base=Path(td);run,source,_=fixture(base)
                path={'source':source/'defense_campaign_plan.py','exe':base/'frozen.exe','map':base/'map.json'}[label]
                path.write_bytes(path.read_bytes()+b'changed')
                with self.assertRaises(ValueError):
                    self.m.audit_campaign(run,execution_source=source)

    def test_frozen_imports_never_write_bytecode_into_execution_source(self):
        with tempfile.TemporaryDirectory() as td:
            run,source,_=fixture(Path(td))
            before={str(p.relative_to(source)) for p in source.rglob('*')}
            original=sys.dont_write_bytecode
            try:
                sys.dont_write_bytecode=False
                self.m.audit_campaign(run,execution_source=source)
            finally:
                sys.dont_write_bytecode=original
            self.assertEqual(before,{str(p.relative_to(source)) for p in source.rglob('*')})

    def test_worker_allocation_jump_is_not_accepted_as_a_finite_ledger(self):
        with tempfile.TemporaryDirectory() as td:
            run,source,_=fixture(Path(td));path=run/'worker-00/ledger.jsonl'
            rows=[json.loads(l) for l in path.read_text().splitlines()]
            rows[1]['job_id']=3;path.write_bytes(b''.join(map(encoded,rows)))
            with self.assertRaisesRegex(ValueError,'allocation'):
                self.m.audit_campaign(run,execution_source=source)

    def test_once_pending_writes_bookmark_report_without_analysis(self):
        with tempfile.TemporaryDirectory() as td:
            base=Path(td);run,source,analyst=fixture(base)
            (run/'summary.json').unlink()
            result=self.m.finalize(run,base/'finalized',execution_source=source,
                                   analysis_script=analyst,once=True)
            self.assertFalse(result['complete'])
            self.assertIn('not complete',(base/'finalized/completion-report.md').read_text())
            self.assertFalse((base/'finalized/analysis').exists())

    def test_complete_pipeline_audits_before_running_offline_analysis(self):
        with tempfile.TemporaryDirectory() as td:
            base=Path(td);run,source,analyst=fixture(base)
            before={str(p.relative_to(run)):sha(p.read_bytes()) for p in run.rglob('*') if p.is_file()}
            result=self.m.finalize(run,base/'finalized',execution_source=source,
                                   analysis_script=analyst,once=True)
            self.assertTrue(result['complete'])
            self.assertTrue(json.loads((base/'finalized/verification.json').read_bytes())['verified'])
            self.assertTrue((base/'finalized/analysis/analysis.json').is_file())
            self.assertIn('6 registered attempts',(base/'finalized/completion-report.md').read_text())
            self.assertEqual(before,{str(p.relative_to(run)):sha(p.read_bytes()) for p in run.rglob('*') if p.is_file()})

    def test_audit_failure_never_publishes_complete_or_runs_analyst(self):
        with tempfile.TemporaryDirectory() as td:
            base=Path(td);run,source,analyst=fixture(base)
            (run/'worker-00/ledger.execution-1.json').unlink()
            result=self.m.finalize(run,base/'finalized',execution_source=source,
                                   analysis_script=analyst,once=True)
            self.assertFalse(result['complete'])
            self.assertEqual(result['state'],'needs_attention')
            self.assertFalse((base/'finalized/analysis').exists())

    def test_bounded_timeout_stays_incomplete(self):
        with tempfile.TemporaryDirectory() as td:
            base=Path(td);run,source,analyst=fixture(base)
            (run/'summary.json').unlink()
            result=self.m.finalize(run,base/'finalized',execution_source=source,
                analysis_script=analyst,timeout_seconds=.01,poll_seconds=.001)
            self.assertFalse(result['complete'])
            self.assertEqual(result['state'],'needs_attention')
            self.assertIn('timed out',result['reason'])
            self.assertFalse((base/'finalized/analysis').exists())

    def test_analyst_completion_claim_with_wrong_counts_is_rejected(self):
        with tempfile.TemporaryDirectory() as td:
            base=Path(td);run,source,analyst=fixture(base)
            analyst.write_text(analyst.read_text().replace('attempted_calls=6','attempted_calls=5'))
            result=self.m.finalize(run,base/'finalized',execution_source=source,
                                   analysis_script=analyst,once=True)
            self.assertFalse(result['complete'])
            self.assertIn('analysis',result['reason'])

    @unittest.skipUnless(os.name == 'nt', 'requires actual Windows file sharing semantics')
    def test_windows_old_target_reader_blocks_replacement_but_new_snapshot_does_not(self):
        with tempfile.TemporaryDirectory() as td:
            path=Path(td)/'progress.json';temporary=Path(td)/'progress.json.tmp'
            path.write_bytes(b'old');temporary.write_bytes(b'new')
            with path.open('rb'):
                with self.assertRaises(OSError) as blocked:
                    os.replace(temporary,path)
                self.assertIn(blocked.exception.winerror,(5,32,33))
            snapshot,metadata=self.m._progress_snapshot(path,stale_after_seconds=60,completed=3)
            os.replace(temporary,path)
            self.assertEqual(snapshot['completed'],3)
            self.assertFalse(snapshot['runner_progress_contents_read'])
            self.assertEqual(path.read_bytes(),b'new')

    def test_progress_snapshot_never_opens_runner_progress_contents(self):
        with tempfile.TemporaryDirectory() as td:
            path=Path(td)/'progress.json';path.write_bytes(b'not JSON; metadata only')
            with patch.object(Path,'open',side_effect=AssertionError('progress must not be opened')):
                snapshot,metadata=self.m._progress_snapshot(path,stale_after_seconds=60,completed=7)
            self.assertEqual(snapshot['completed'],7)
            self.assertIsNone(snapshot['active_workers'])
            self.assertFalse(metadata['stale'])

    def test_result_counter_reads_only_appended_bytes_and_new_segments(self):
        with tempfile.TemporaryDirectory() as td:
            root=Path(td);worker=root/'worker-00';worker.mkdir()
            path=worker/'results-00000.jsonl';path.write_bytes(b'one\ntwo\n')
            counter=self.m._ResultTailCounter()
            self.assertEqual(counter.observe(root),2)
            with patch.object(Path,'open',side_effect=AssertionError('unchanged logs must not be reread')):
                self.assertEqual(counter.observe(root),2)
            with path.open('ab') as stream:
                stream.write(b'unterminated')
            self.assertEqual(counter.observe(root),2)
            with path.open('ab') as stream:
                stream.write(b'\n')
            (worker/'results-00001.jsonl').write_bytes(b'new segment\n')
            self.assertEqual(counter.observe(root),4)

    def test_atomic_metadata_retries_only_known_windows_sharing_errors(self):
        for code in (5,32,33):
            with self.subTest(code=code),tempfile.TemporaryDirectory() as td:
                path=Path(td)/'status.json';error=OSError('temporary Windows sharing conflict');error.winerror=code
                real_replace=os.replace
                failures=[error]
                def replace_after_conflict(source,target):
                    if failures:
                        raise failures.pop()
                    return real_replace(source,target)
                with patch.object(self.m.os,'replace',side_effect=replace_after_conflict) as replace,patch.object(self.m.time,'sleep') as sleep:
                    self.m._atomic(path,b'new')
                self.assertEqual(replace.call_count,2)
                self.assertEqual(sleep.call_count,1)
                self.assertEqual(path.read_bytes(),b'new')

    def test_atomic_metadata_retry_is_bounded_and_other_permissions_fail_immediately(self):
        errors=[(33,6),(2,1),(None,1)]
        for code,attempts in errors:
            with self.subTest(code=code),tempfile.TemporaryDirectory() as td:
                path=Path(td)/'status.json'
                error=PermissionError(13,'permission denied') if code is None else OSError('Windows error')
                if code is not None:
                    error.winerror=code
                with patch.object(self.m.os,'replace',side_effect=error) as replace,patch.object(self.m.time,'sleep') as sleep:
                    with self.assertRaises(OSError):
                        self.m._atomic(path,b'new')
                self.assertEqual(replace.call_count,attempts)
                self.assertEqual(sleep.call_count,attempts-1)

    def test_old_progress_is_labeled_stale_and_worker_liveness_is_not_inferred(self):
        with tempfile.TemporaryDirectory() as td:
            base=Path(td);run,source,analyst=fixture(base)
            (run/'summary.json').unlink()
            progress=run/'progress.json'
            progress.write_bytes(encoded(dict(active_workers=24,completed=3,planned=6)))
            old=time.time()-3600;os.utime(progress,(old,old))
            result=self.m.finalize(run,base/'finalized',execution_source=source,
                                   analysis_script=analyst,once=True)
            self.assertTrue(result['progress_metadata']['stale'])
            self.assertGreaterEqual(result['progress_metadata']['snapshot_age_seconds'],3599)
            self.assertFalse(result['progress_metadata']['active_workers_live_verified'])
            self.assertEqual(result['runner_liveness'],'unverified')
            self.assertGreater(result['watcher_pid'],0)
            report=(base/'finalized/completion-report.md').read_text()
            self.assertIn('snapshot',report)
            self.assertIn('not verified',report)


if __name__ == '__main__':
    unittest.main()
