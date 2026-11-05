import hashlib
import json
from pathlib import Path
import tempfile
import unittest

try:
    import training_history as h
except ImportError:
    h = None


def write(path, value):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(value), encoding='utf8')


class HistoryTests(unittest.TestCase):
    def fixture(self, base, name='run'):
        root=Path(base)/'runs'/name;root.mkdir(parents=True)
        write(root/'frozen/controller.py', {'original':True})
        plan={'schema_version':1,'controller':str(root/'frozen/controller.py'),'frozen_sha256':{},
              'panel':[{'id':'a'}], 'batch_workers':1,'pipeline_workers':2,'deadline_epoch':0,
              'created_utc':name,'retention':{'schema':1,'enabled':True},'identities':{'trainer_sha256':'trainer'}}
        plan['frozen_sha256'][str(root/'frozen/controller.py')]=hashlib.sha256((root/'frozen/controller.py').read_bytes()).hexdigest()
        write(root/'plan.json',plan)
        write(root/'state.json',{'stage':'stopped','stop_reason':'deadline','active':{},'plan_sha256':hashlib.sha256((root/'plan.json').read_bytes()).hexdigest()})
        candidates={}
        for version,score in enumerate([0,5,4,3,2,1]):
            actor=root/'candidates'/str(version)/'actor.json';write(actor,{'schema_version':1,'feature_schema':'ach-platoon-features-v3','input_names':['x'],
                'action_names':['direct','screen','pincer','regroup'],'hidden':1,'parameters':[version]*10})
            candidates[str(version)]={'id':str(version),'branch':'pipeline','version':version,'actor':str(actor),
                'actor_sha256':hashlib.sha256(actor.read_bytes()).hexdigest(),'status':'qualified','mean_score':score,
                'results':{'a':{'score':score,'success':True,'native_ticks':1}}}
        write(root/'registry.json',{'schema':1,'panel_ids':['a'],'candidates':candidates})
        write(root/'jobs/x/output/experience.json',{'large':'disposable'})
        write(root/'saved-replays/replay.json',{'experience':'preserve'})
        return root,Path(base)/'history'

    def test_selected_export_evidence_and_nonresumable_tombstone(self):
        self.assertIsNotNone(h, 'training_history helper is required')
        with tempfile.TemporaryDirectory() as tmp:
            root,history=self.fixture(tmp);original=(root/'registry.json').read_bytes()
            preview=h.preview_run(root,history);result=h.apply_preview(preview,history)
            self.assertFalse(result['resumable'])
            archive=Path(result['archive'])
            self.assertEqual((archive/'evidence/registry.json').read_bytes(),original)
            self.assertTrue((archive/'evidence/saved-replays/replay.json').exists())
            self.assertFalse((root/'plan.json').exists())
            self.assertTrue((root/'archive.json').exists())
            self.assertEqual({c['version'] for c in h.archive_candidates(history)},{0,1,2,3,5})
            self.assertEqual(h.apply_preview(preview,history)['archive'],str(archive))

    def test_changed_preview_and_pin_refuse_without_deleting(self):
        self.assertIsNotNone(h)
        with tempfile.TemporaryDirectory() as tmp:
            root,history=self.fixture(tmp);preview=h.preview_run(root,history)
            write(root/'jobs/x/output/experience.json',{'changed':True})
            with self.assertRaises(ValueError):h.apply_preview(preview,history)
            preview=h.preview_run(root,history);h.set_pin(root,history)
            with self.assertRaises(ValueError):h.apply_preview(preview,history)
            self.assertTrue((root/'plan.json').exists())
            h.set_pin(root,history,False)
            h.apply_preview(h.preview_run(root,history),history)

    def test_evidence_text_is_not_mistaken_for_a_windows_file_reference(self):
        with tempfile.TemporaryDirectory() as tmp:
            root,history=self.fixture(tmp)
            write(root/'saved-replays/replay.json',{'label':'s0: raid','warning':'CON','url':'https://example.invalid/a'})
            self.assertIn('saved-replays/replay.json',h.preview_run(root,history)['preserve'])

    def test_active_foreign_and_reparse_excluded(self):
        self.assertIsNotNone(h)
        with tempfile.TemporaryDirectory() as tmp:
            root,history=self.fixture(tmp);state=json.loads((root/'state.json').read_text());state['active']={'job':{'pid':1}};write(root/'state.json',state)
            with self.assertRaises(ValueError):h.preview_run(root,history)
            foreign=Path(tmp)/'other';foreign.mkdir()
            with self.assertRaises(ValueError):h.preview_run(foreign,history)
            state['active']={};write(root/'state.json',state)
            try:(root/'linked').symlink_to(foreign,target_is_directory=True)
            except OSError:return
            with self.assertRaises(ValueError):h.preview_run(root,history)

    def test_archive_reader_rejects_corruption_and_omits_retired(self):
        self.assertIsNotNone(h)
        with tempfile.TemporaryDirectory() as tmp:
            root,history=self.fixture(tmp);h.apply_preview(h.preview_run(root,history),history)
            rows=h.archive_candidates(history);Path(rows[0]['actor']).write_text('{}')
            self.assertEqual(len(h.archive_candidates(history)),len(rows)-1)

    def test_automatic_only_managed_ended_older_sessions_and_budget_report(self):
        self.assertIsNotNone(h)
        with tempfile.TemporaryDirectory() as tmp:
            roots=[self.fixture(tmp,str(i))[0] for i in range(5)];history=Path(tmp)/'history'
            plan=json.loads((roots[0]/'plan.json').read_text());plan.pop('retention');write(roots[0]/'plan.json',plan)
            h.set_pin(roots[1],history)
            result=h.compact_managed_sessions(Path(tmp)/'runs',history,keep_recent=1,history_limit_bytes=1)
            self.assertTrue((roots[0]/'plan.json').exists());self.assertTrue((roots[1]/'plan.json').exists())
            self.assertTrue((roots[4]/'plan.json').exists());self.assertTrue((roots[2]/'archive.json').exists())
            self.assertGreater(result['protected_excess_bytes'],0)

    def test_interrupted_unlink_resumes_from_verified_receipt(self):
        from unittest.mock import patch
        self.assertIsNotNone(h)
        with tempfile.TemporaryDirectory() as tmp:
            root,history=self.fixture(tmp);preview=h.preview_run(root,history)
            unlink=Path.unlink
            def fail(path,*args,**kwargs):
                if path==root/'state.json':raise PermissionError('fixture sharing failure')
                return unlink(path,*args,**kwargs)
            with patch.object(Path,'unlink',fail):
                with self.assertRaises(PermissionError):h.apply_preview(preview,history)
            self.assertFalse((root/'plan.json').exists())
            result=h.apply_preview(preview,history)
            self.assertFalse(json.loads((Path(result['archive'])/'index.json').read_text())['delete_pending'])

    def test_held_lock_and_unknown_process_refuse(self):
        self.assertIsNotNone(h)
        with tempfile.TemporaryDirectory() as tmp:
            root,history=self.fixture(tmp)
            with h._locks(root):
                with self.assertRaises(ValueError):h.preview_run(root,history)
            import os
            write(root/'jobs/x/start-process.json',{'pid':os.getpid()})
            with self.assertRaises(ValueError):h.preview_run(root,history)

    def test_checkpoint_dependency_preserved_before_disposal(self):
        self.assertIsNotNone(h)
        with tempfile.TemporaryDirectory() as tmp:
            root,history=self.fixture(tmp)
            registry=json.loads((root/'registry.json').read_text());candidate=registry['candidates']['5']
            checkpoint=root/'candidates/5/checkpoint.json'
            write(checkpoint,{'input':str(root/'jobs/x/output/experience.json')})
            candidate.update(checkpoint=str(checkpoint),checkpoint_sha256=hashlib.sha256(checkpoint.read_bytes()).hexdigest())
            write(root/'registry.json',registry)
            preview=h.preview_run(root,history)
            self.assertIn('jobs/x/output/experience.json',preview['preserve'])
            result=h.apply_preview(preview,history)
            self.assertTrue((Path(result['archive'])/'evidence/jobs/x/output/experience.json').exists())

    def test_archive_records_have_input_identities_and_role(self):
        self.assertIsNotNone(h)
        with tempfile.TemporaryDirectory() as tmp:
            root,history=self.fixture(tmp);h.apply_preview(h.preview_run(root,history),history)
            record=h.archive_candidates(history)[0]
            self.assertEqual(record['trainer_sha256'],'trainer')
            self.assertEqual(record['role'],'training');self.assertEqual(record['result_count'],1)

    def test_cli_default_inventory_and_exact_preview_file(self):
        import subprocess
        import sys
        cli=Path(__file__).with_name('manage-training-runs.py')
        self.assertTrue(cli.exists(),'history management CLI is required')
        with tempfile.TemporaryDirectory() as tmp:
            root,history=self.fixture(tmp);plan=Path(tmp)/'preview.json'
            result=subprocess.run([sys.executable,'-B',str(cli),'--runs-root',str(root.parent)],capture_output=True,text=True)
            self.assertEqual(result.returncode,0,result.stderr)
            self.assertEqual(json.loads(result.stdout)[0]['status'],'stopped')
            result=subprocess.run([sys.executable,'-B',str(cli),'preview','--run',str(root),'--history-root',str(history),'--out',str(plan)],capture_output=True,text=True)
            self.assertEqual(result.returncode,0,result.stderr);self.assertTrue(plan.exists())
            result=subprocess.run([sys.executable,'-B',str(cli),'apply','--plan',str(plan),'--history-root',str(history)],capture_output=True,text=True)
            self.assertEqual(result.returncode,0,result.stderr)

    def test_modified_frozen_archive_invalidates_source_candidates(self):
        self.assertIsNotNone(h)
        with tempfile.TemporaryDirectory() as tmp:
            root,history=self.fixture(tmp);result=h.apply_preview(h.preview_run(root,history),history)
            (Path(result['archive'])/'evidence/frozen/controller.py').write_text('changed')
            self.assertEqual(h.archive_candidates(history),[])

    def test_research_role_never_automatically_compacts(self):
        self.assertIsNotNone(h)
        with tempfile.TemporaryDirectory() as tmp:
            root,history=self.fixture(tmp);plan=json.loads((root/'plan.json').read_text());plan['role']='qualification'
            write(root/'plan.json',plan);state=json.loads((root/'state.json').read_text());state['plan_sha256']=hashlib.sha256((root/'plan.json').read_bytes()).hexdigest();write(root/'state.json',state)
            result=h.compact_managed_sessions(root.parent,history,keep_recent=0)
            self.assertEqual(result['compacted'],[]);self.assertTrue((root/'plan.json').exists())

    def test_panel_identity_matches_content_based_source_reader(self):
        import training_sources
        self.assertIsNotNone(h)
        with tempfile.TemporaryDirectory() as tmp:
            root,history=self.fixture(tmp)
            write(root/'panel/map.json',{'map':1});write(root/'panel/catalog.json',{'catalog':1})
            write(root/'panel/scenario.json',{'map_path':'map.json','catalog_path':'catalog.json'})
            plan=json.loads((root/'plan.json').read_text());plan['panel']=[{'id':'a','seed':1,'scenario':str(root/'panel/scenario.json')}]
            self.assertEqual(h._panel_identity(root,plan),training_sources.panel_identity(plan))

    def test_disposal_receipt_hashes_deleted_payload(self):
        self.assertIsNotNone(h)
        with tempfile.TemporaryDirectory() as tmp:
            root,history=self.fixture(tmp);payload=root/'jobs/x/output/experience.json'
            digest=hashlib.sha256(payload.read_bytes()).hexdigest()
            result=h.apply_preview(h.preview_run(root,history),history)
            index=json.loads((Path(result['archive'])/'index.json').read_text())
            self.assertEqual(next(r['sha256'] for r in index['disposed'] if r['path']=='jobs/x/output/experience.json'),digest)

    def test_archive_roots_cannot_overlap(self):
        self.assertIsNotNone(h)
        with tempfile.TemporaryDirectory() as tmp:
            root,history=self.fixture(tmp)
            for location in (root,root/'history',root.parent):
                with self.assertRaises(ValueError):h.preview_run(root,location)

    def test_expired_interrupted_explicit_but_never_automatic(self):
        self.assertIsNotNone(h)
        with tempfile.TemporaryDirectory() as tmp:
            root,history=self.fixture(tmp);state=json.loads((root/'state.json').read_text());state['stop_reason']='artifact_limit';write(root/'state.json',state)
            self.assertTrue(h.preview_run(root,history)['delete'])
            self.assertEqual(h.compact_managed_sessions(root.parent,history,keep_recent=0)['compacted'],[])

    def test_invalid_actor_refuses_before_retiring_source(self):
        self.assertIsNotNone(h)
        with tempfile.TemporaryDirectory() as tmp:
            root,history=self.fixture(tmp);actor=root/'candidates/5/actor.json';write(actor,{})
            registry=json.loads((root/'registry.json').read_text());registry['candidates']['5']['actor_sha256']=hashlib.sha256(actor.read_bytes()).hexdigest();write(root/'registry.json',registry)
            with self.assertRaises(ValueError):h.apply_preview(h.preview_run(root,history),history)
            self.assertTrue((root/'plan.json').exists())

    def test_stale_active_metadata_with_terminal_receipts_explicit_only(self):
        self.assertIsNotNone(h)
        with tempfile.TemporaryDirectory() as tmp:
            root,history=self.fixture(tmp);folder=root/'jobs/x'
            state=json.loads((root/'state.json').read_text());state['active']={'x':{'folder':str(folder)}};write(root/'state.json',state)
            write(folder/'final-process.json',{'actual_exit_code':0})
            self.assertTrue(h.preview_run(root,history)['delete'])
            self.assertEqual(h.compact_managed_sessions(root.parent,history,keep_recent=0)['compacted'],[])

    def test_auto_filters_unmanaged_before_any_receipt_or_file_walk(self):
        from unittest.mock import patch
        self.assertIsNotNone(h)
        with tempfile.TemporaryDirectory() as tmp:
            root,history=self.fixture(tmp);plan=json.loads((root/'plan.json').read_text());plan.pop('retention');write(root/'plan.json',plan)
            with patch.object(h,'_stopped',side_effect=AssertionError('unmanaged receipt scan')),patch.object(h,'_files',side_effect=AssertionError('unmanaged file walk')):
                result=h.compact_managed_sessions(root.parent,history)
            self.assertEqual(result['compacted'],[])

    def test_auto_recent_accounting_does_not_read_native_receipts(self):
        from unittest.mock import patch
        self.assertIsNotNone(h)
        with tempfile.TemporaryDirectory() as tmp:
            root,history=self.fixture(tmp)
            with patch.object(h,'_stopped',side_effect=AssertionError('recent receipt scan')):
                result=h.compact_managed_sessions(root.parent,history)
            self.assertGreater(result['retained_bytes'],0)

    def test_archive_recency_and_corruption_diagnostics(self):
        self.assertIsNotNone(h)
        with tempfile.TemporaryDirectory() as tmp:
            root,history=self.fixture(tmp);plan=json.loads((root/'plan.json').read_text());plan['created_utc']='2026-01-01';plan['stop_at']='2027-01-01';write(root/'plan.json',plan)
            state=json.loads((root/'state.json').read_text());state['plan_sha256']=hashlib.sha256((root/'plan.json').read_bytes()).hexdigest();write(root/'state.json',state)
            result=h.apply_preview(h.preview_run(root,history),history)
            self.assertEqual(h.archive_candidates(history)[0]['completed_utc'],'2026-01-01')
            (Path(result['archive'])/'index.json').write_text('{}')
            errors=[];self.assertEqual(h.archive_candidates(history,errors=errors),[]);self.assertTrue(errors)

    @unittest.skipUnless(__import__('os').name=='nt','Win32 extended-path alias')
    def test_extended_win32_checkpoint_input_dependency_is_preserved(self):
        self.assertIsNotNone(h)
        with tempfile.TemporaryDirectory() as tmp:
            root,history=self.fixture(tmp);payload=root/'jobs/x/output/experience.json'
            registry=json.loads((root/'registry.json').read_text());candidate=registry['candidates']['5']
            checkpoint=root/'candidates/5/checkpoint.json'
            extended='\\\\?\\'+str(payload)
            write(checkpoint,{'state':{'config':{'train':extended,'bundle_inputs':[extended]}}})
            candidate.update(checkpoint='\\\\?\\'+str(checkpoint),checkpoint_sha256=hashlib.sha256(checkpoint.read_bytes()).hexdigest());write(root/'registry.json',registry)
            preview=h.preview_run(root,history)
            self.assertIn('jobs/x/output/experience.json',preview['preserve'])
            result=h.apply_preview(preview,history)
            self.assertTrue((Path(result['archive'])/'evidence/jobs/x/output/experience.json').exists())

    def test_cargo_target_directories_are_protected(self):
        self.assertIsNotNone(h)
        with tempfile.TemporaryDirectory() as tmp:
            root,history=self.fixture(tmp);write(root/'target/experience.json',{'cache':'protected'})
            with self.assertRaises(ValueError):h.preview_run(root,history)
            self.assertTrue((root/'target/experience.json').exists())
        with tempfile.TemporaryDirectory() as tmp:
            root,history=self.fixture(Path(tmp)/'target')
            with self.assertRaises(ValueError):h.preview_run(root,history)

    def test_tracked_sources_cannot_be_archived_as_training_output(self):
        import subprocess
        self.assertIsNotNone(h)
        with tempfile.TemporaryDirectory() as tmp:
            root,history=self.fixture(tmp)
            subprocess.run(['git','init','--quiet',tmp],check=True,capture_output=True)
            subprocess.run(['git','-C',tmp,'add','--',str(root/'frozen/controller.py')],check=True,capture_output=True)
            with self.assertRaises(ValueError):h.preview_run(root,history)
            self.assertTrue((root/'frozen/controller.py').exists())

    def test_controller_must_be_bound_inside_training_frozen_tree(self):
        self.assertIsNotNone(h)
        with tempfile.TemporaryDirectory() as tmp:
            root,history=self.fixture(tmp);write(root/'source.py',{'not':'training output'})
            plan=json.loads((root/'plan.json').read_text());plan['controller']=str(root/'source.py');write(root/'plan.json',plan)
            state=json.loads((root/'state.json').read_text());state['plan_sha256']=hashlib.sha256((root/'plan.json').read_bytes()).hexdigest();write(root/'state.json',state)
            with self.assertRaises(ValueError):h.preview_run(root,history)

    def test_atomic_metadata_publish_retries_transient_sharing_failure(self):
        from unittest.mock import patch
        self.assertIsNotNone(h)
        with tempfile.TemporaryDirectory() as tmp:
            destination=Path(tmp)/'index.json';destination.write_bytes(b'old committed bytes')
            replace=h.os.replace;attempts=[]
            def transient(source,target):
                if Path(target)==destination:
                    attempts.append(1)
                    self.assertEqual(destination.read_bytes(),b'old committed bytes')
                    if len(attempts)==1:
                        error=PermissionError('fixture transient sharing failure');error.winerror=5;raise error
                return replace(source,target)
            with self.assertLogs('hybrid_registry',level='WARNING'),patch.object(h.os,'replace',side_effect=transient):h._write(destination,{'committed':'new'})
            self.assertEqual(len(attempts),2);self.assertEqual(json.loads(destination.read_text()),{'committed':'new'})

    def test_archive_export_retries_transient_sharing_failure(self):
        from unittest.mock import patch
        self.assertIsNotNone(h)
        with tempfile.TemporaryDirectory() as tmp:
            root,history=self.fixture(tmp);preview=h.preview_run(root,history)
            archive=h._archive_dir(root,history);destination=archive/'evidence/candidates/5/actor.json'
            destination.parent.mkdir(parents=True);destination.write_bytes(b'old exported bytes')
            replace=h.os.replace;attempts=[]
            def transient(source,target):
                if Path(target)==destination:
                    attempts.append(1)
                    self.assertEqual(destination.read_bytes(),b'old exported bytes')
                    if len(attempts)==1:
                        error=PermissionError('fixture transient sharing failure');error.winerror=32;raise error
                return replace(source,target)
            with self.assertLogs('hybrid_registry',level='WARNING'),patch.object(h.os,'replace',side_effect=transient):result=h.apply_preview(preview,history)
            self.assertEqual(len(attempts),2);self.assertTrue(Path(result['archive']).exists())
            self.assertTrue(any(row['version']==5 for row in h.archive_candidates(history)))

    def test_automatic_resumes_managed_pending_archive_after_plan_unlink(self):
        from unittest.mock import patch
        self.assertIsNotNone(h)
        with tempfile.TemporaryDirectory() as tmp:
            root,history=self.fixture(tmp);unlink=Path.unlink
            def fail(path,*args,**kwargs):
                if path==root/'state.json':raise PermissionError('fixture pending sharing failure')
                return unlink(path,*args,**kwargs)
            with patch.object(Path,'unlink',fail):
                first=h.compact_managed_sessions(root.parent,history,keep_recent=0)
            self.assertFalse((root/'plan.json').exists())
            self.assertEqual(first['status'],'no_safe_reclaim')
            self.assertTrue(first['pending_archives'])
            second=h.compact_managed_sessions(root.parent,history,keep_recent=0)
            self.assertEqual(len(second['compacted']),1)
            index=json.loads((Path(second['compacted'][0]['archive'])/'index.json').read_text())
            self.assertFalse(index['delete_pending']);self.assertEqual(second['pending_archives'],[])

    def test_archive_reader_does_not_trust_modified_index_candidate_evidence(self):
        self.assertIsNotNone(h)
        for field,value in (('mean_score',999),('branch','forged'),('version',999),('status','qualified'),('results',{})):
            with self.subTest(field=field),tempfile.TemporaryDirectory() as tmp:
                root,history=self.fixture(tmp);result=h.apply_preview(h.preview_run(root,history),history)
                indexpath=Path(result['archive'])/'index.json';index=json.loads(indexpath.read_text())
                original=index['candidates'][0]
                if field=='status':value='failed'
                original[field]=value;write(indexpath,index)
                errors=[];rows=h.archive_candidates(history,errors=errors)
                self.assertFalse(any(row['id']==original['id'] for row in rows));self.assertTrue(errors)

    def test_concurrent_pin_updates_preserve_both_runs(self):
        from concurrent.futures import ThreadPoolExecutor
        import threading
        from unittest.mock import patch
        self.assertIsNotNone(h)
        with tempfile.TemporaryDirectory() as tmp:
            history=Path(tmp)/'history';first_read=threading.Event();second_read=threading.Event();release=threading.Event()
            original=h._pins;calls=[];guard=threading.Lock()
            def paused_read(path):
                value=original(path)
                with guard:calls.append(1);number=len(calls)
                if number==1:first_read.set();release.wait(3)
                else:second_read.set()
                return value
            with patch.object(h,'_pins',side_effect=paused_read),ThreadPoolExecutor(max_workers=2) as pool:
                first=pool.submit(h.set_pin,Path(tmp)/'one',history)
                self.assertTrue(first_read.wait(2))
                second=pool.submit(h.set_pin,Path(tmp)/'two',history)
                second_read.wait(.15);release.set()
                first.result(timeout=3);second.result(timeout=3)
            pins=json.loads((history/'pins.json').read_text())
            self.assertEqual(set(pins['runs']),{str(Path(tmp)/'one'),str(Path(tmp)/'two')})

    def test_pending_archive_respects_later_pin_then_resumes_after_unpin(self):
        from unittest.mock import patch
        self.assertIsNotNone(h)
        with tempfile.TemporaryDirectory() as tmp:
            root,history=self.fixture(tmp);unlink=Path.unlink
            def fail(path,*args,**kwargs):
                if path==root/'state.json':raise PermissionError('fixture interruption')
                return unlink(path,*args,**kwargs)
            with patch.object(Path,'unlink',fail):h.compact_managed_sessions(root.parent,history,keep_recent=0)
            h.set_pin(root,history)
            result=h.compact_managed_sessions(root.parent,history,keep_recent=0)
            self.assertEqual(result['status'],'no_safe_reclaim');self.assertTrue((root/'state.json').exists())
            h.set_pin(root,history,False)
            self.assertEqual(len(h.compact_managed_sessions(root.parent,history,keep_recent=0)['compacted']),1)

    def test_reader_rejects_index_identity_and_panel_tampering(self):
        self.assertIsNotNone(h)
        for field,value in (('role','qualification'),('trainer_sha256','forged'),('panel_identity','forged'),('panel_rows',[])):
            with self.subTest(field=field),tempfile.TemporaryDirectory() as tmp:
                root,history=self.fixture(tmp);result=h.apply_preview(h.preview_run(root,history),history)
                indexpath=Path(result['archive'])/'index.json';index=json.loads(indexpath.read_text());row=index['candidates'][0];row[field]=value;write(indexpath,index)
                errors=[];rows=h.archive_candidates(history,errors=errors)
                self.assertFalse(any(candidate['id']==row['id'] for candidate in rows));self.assertTrue(errors)

    def test_automatic_pending_replay_refuses_changed_durable_preview(self):
        from unittest.mock import patch
        self.assertIsNotNone(h)
        with tempfile.TemporaryDirectory() as tmp:
            root,history=self.fixture(tmp);unlink=Path.unlink
            def fail(path,*args,**kwargs):
                if path==root/'state.json':raise PermissionError('fixture interruption')
                return unlink(path,*args,**kwargs)
            with patch.object(Path,'unlink',fail):h.compact_managed_sessions(root.parent,history,keep_recent=0)
            planpath=h._archive_dir(root,history)/'preview.json';preview=json.loads(planpath.read_text());preview['delete'].append('foreign');write(planpath,preview)
            result=h.compact_managed_sessions(root.parent,history,keep_recent=0)
            self.assertEqual(result['status'],'no_safe_reclaim');self.assertEqual(result['compacted'],[])
            self.assertTrue((root/'state.json').exists())

    @unittest.skipUnless(__import__('os').name=='nt','Windows path case aliases')
    def test_pin_case_alias_blocks_preview_and_unpins_original_key(self):
        self.assertIsNotNone(h)
        with tempfile.TemporaryDirectory() as tmp:
            root,history=self.fixture(tmp);alias=Path(str(root).swapcase())
            h.set_pin(alias,history)
            with self.assertRaises(ValueError):h.preview_run(root,history)
            h.set_pin(root,history)
            pins=json.loads((history/'pins.json').read_text())
            self.assertEqual(len(pins['runs']),1)
            h.set_pin(alias,history,False)
            self.assertEqual(json.loads((history/'pins.json').read_text())['runs'],{})
            self.assertTrue(h.preview_run(root,history)['delete'])

    @unittest.skipUnless(__import__('os').name=='nt','Windows path case aliases')
    def test_pin_case_alias_blocks_exact_apply_and_pending_replay(self):
        from unittest.mock import patch
        self.assertIsNotNone(h)
        with tempfile.TemporaryDirectory() as tmp:
            root,history=self.fixture(tmp);preview=h.preview_run(root,history);alias=Path(str(root).swapcase())
            h.set_pin(alias,history)
            with self.assertRaises(ValueError):h.apply_preview(preview,history)
            h.set_pin(root,history,False)
            unlink=Path.unlink
            def fail(path,*args,**kwargs):
                if path==root/'state.json':raise PermissionError('fixture interruption')
                return unlink(path,*args,**kwargs)
            with patch.object(Path,'unlink',fail):h.compact_managed_sessions(root.parent,history,keep_recent=0)
            h.set_pin(alias,history)
            result=h.compact_managed_sessions(root.parent,history,keep_recent=0)
            self.assertEqual(result['status'],'no_safe_reclaim');self.assertTrue((root/'state.json').exists())
            h.set_pin(root,history,False)
            self.assertEqual(len(h.compact_managed_sessions(root.parent,history,keep_recent=0)['compacted']),1)

if __name__=='__main__':unittest.main()
