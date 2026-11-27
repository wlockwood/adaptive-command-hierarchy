"""Real 7z roundtrips and fail-before-delete regressions; no project history changed."""
import json
from pathlib import Path
import sys
import tempfile
import unittest
from unittest import mock
from board_archives import BoardArchives,sha,seven_zip,publish,remove_verified


class PublicationTests(unittest.TestCase):
    def test_transient_reader_lock_retries_the_same_completed_catalog(self):
        import board_archives as archives
        with tempfile.TemporaryDirectory() as folder:
            path=Path(folder)/'catalog.json';path.write_bytes(b'previous catalog')
            replace=archives.os.replace;payloads=[]
            def locked_once(source,destination):
                payloads.append(Path(source).read_bytes())
                if len(payloads)==1:
                    error=PermissionError('reader lock');error.winerror=32
                    raise error
                return replace(source,destination)
            with mock.patch.object(archives.os,'replace',side_effect=locked_once):
                publish(path,dict(complete=True))
            self.assertEqual(json.loads(path.read_bytes()),dict(complete=True))
            self.assertEqual(len(payloads),2)
            self.assertEqual(payloads[0],payloads[1])
            self.assertEqual(list(Path(folder).iterdir()),[path])

    def test_unrelated_publication_failure_preserves_catalog_and_allows_retry(self):
        import board_archives as archives
        with tempfile.TemporaryDirectory() as folder:
            path=Path(folder)/'catalog.json';path.write_bytes(b'previous catalog')
            with mock.patch.object(archives.os,'replace',side_effect=OSError('injected failure')):
                with self.assertRaisesRegex(OSError,'injected failure'):publish(path,dict(complete=True))
            self.assertEqual(path.read_bytes(),b'previous catalog')
            publish(path,dict(complete=True))
            self.assertEqual(json.loads(path.read_bytes()),dict(complete=True))

try:ZIP=seven_zip()
except ValueError:ZIP=None

class RemovalTests(unittest.TestCase):
    @unittest.skipUnless(sys.platform=='win32','Windows mandatory file-sharing locks')
    def test_writes_and_renames_are_excluded_during_same_handle_validation(self):
        import board_archives as archives
        with tempfile.TemporaryDirectory() as folder:
            path=Path(folder)/'original';path.write_bytes(b'verified bytes')
            expected=sha(path);new=path.with_name('renamed');digest=archives.hashlib.sha256();checked=[]
            class Probe:
                def update(probe,block):
                    with self.assertRaises(OSError):path.write_bytes(b'concurrent edit')
                    with self.assertRaises(OSError):path.rename(new)
                    digest.update(block);checked.append(True)
                def hexdigest(probe):return digest.hexdigest()
            with mock.patch.object(archives.hashlib,'sha256',return_value=Probe()):
                remove_verified(path,len(b'verified bytes'),expected)
            self.assertTrue(checked)
            self.assertFalse(path.exists());self.assertFalse(new.exists())

class ArchiveTests(unittest.TestCase):
    def setUp(self):
        self.temp=tempfile.TemporaryDirectory();self.addCleanup(self.temp.cleanup)
        self.root=Path(self.temp.name);self.folder=self.root/'agent-board/completed';self.folder.mkdir(parents=True)
        self.entries=[]
        for name,data,month in [('ACH-001-task.md',b'\xef\xbb\xbf# Original\r\nunchanged bytes\r\n','2026-10'),
                                ('ACH-002-fix.patch',b'--- a\n+++ b\n+patched\n','2026-11')]:
            path=self.folder/name;path.write_bytes(data)
            self.entries.append(dict(path='agent-board/completed/'+name,name=name,month=month,size=len(data),sha256=sha(path),task_id=name[:7],date_basis='test supplied month'))
        self.plan=self.root/'plan.json';self.save_plan()
    def save_plan(self):self.plan.write_text(json.dumps(dict(schema='ach-agent-board-monthly-archive-plan-v1',entries=self.entries)))
    def manager(self):return BoardArchives(self.root,ZIP or sys.executable)

    def test_explicit_board_does_not_publish_into_another_code_roots_archive(self):
        foreign=self.root/'foreign-data'
        (self.root/'.ach-storage.json').write_text(json.dumps(dict(
            schema=1,code_root=str(self.root/'different-code-root'),data_root=str(foreign))))
        manager=self.manager()
        self.assertEqual(manager.archive_folder,self.folder.resolve())
        self.assertFalse(foreign.exists())

    @unittest.skipUnless(ZIP and sys.platform=='win32','7-Zip and Windows compaction required')
    def test_external_payload_and_catalog_roundtrip_keeps_inventory_in_source(self):
        data=self.root/'external-data';data.mkdir()
        (self.root/'.ach-storage.json').write_text(json.dumps(dict(schema=1,code_root=str(self.root),data_root=str(data))))
        manager=self.manager();manager.pack(self.plan)
        payloads=data/'history/agent-board'
        self.assertEqual(len(list(payloads.glob('*.7z'))),2)
        self.assertEqual(list(self.folder.glob('*.7z')),[])
        self.assertTrue((payloads/'archive-catalog.json').is_file())
        self.assertFalse((self.folder/'archive-catalog.json').exists())
        self.assertIn((payloads/'agent-board-2026-10.7z').as_uri(),(self.folder/'2026-10.md').read_text(encoding='utf-8'))
        manager.compact()
        self.assertEqual(manager.restore(name='ACH-001-task.md')['restored_files'],1)
        self.assertEqual(sha(self.folder/'ACH-001-task.md'),self.entries[0]['sha256'])

    @unittest.skipUnless(ZIP,'7-Zip required for archive containment check')
    def test_external_archive_file_symlink_is_refused(self):
        data=self.root/'external-data';data.mkdir()
        (self.root/'.ach-storage.json').write_text(json.dumps(dict(schema=1,code_root=str(self.root),data_root=str(data))))
        manager=self.manager();manager.pack(self.plan)
        archive=data/'history/agent-board/agent-board-2026-10.7z'
        outside=self.root/'outside.7z';archive.rename(outside);archive.symlink_to(outside)
        with self.assertRaisesRegex(ValueError,'regular non-reparse|escaped'):manager.verify()

    def test_path_escape_and_live_task_are_refused_before_archiving(self):
        self.entries[0]['name']='../outside.md';self.save_plan()
        with self.assertRaises(ValueError):self.manager().pack(self.plan)
        self.entries[0]['name']='ACH-001-task.md';self.entries[0]['path']='agent-board/ACH-001-task.md';self.save_plan()
        with self.assertRaises(ValueError):self.manager().pack(self.plan)
        self.assertTrue((self.folder/'ACH-001-task.md').exists())

    def test_concurrent_operation_is_refused(self):
        with self.manager().transaction():
            with self.assertRaises(FileExistsError):
                with self.manager().transaction():self.fail('second lock acquired')
        self.assertFalse((self.folder/'.archive.lock').exists())

    @unittest.skipUnless(ZIP and sys.platform=='win32','7-Zip and Windows compaction required')
    def test_verified_compaction_roundtrip_and_incremental_month(self):
        manager=self.manager();self.assertEqual(manager.pack(self.plan)['verified_files'],2)
        self.assertEqual(manager.compact()['removed_files'],2)
        self.assertFalse((self.folder/'ACH-001-task.md').exists())
        self.assertEqual(manager.restore(name='ACH-001-task.md')['restored_files'],1)
        self.assertEqual(sha(self.folder/'ACH-001-task.md'),self.entries[0]['sha256'])
        # A later monthly sweep must retain already cold-stored members.
        path=self.folder/'ACH-003-new.md';path.write_bytes(b'later completion')
        self.entries=[dict(path='agent-board/completed/'+path.name,name=path.name,month='2026-11',size=path.stat().st_size,sha256=sha(path),task_id='ACH-003',date_basis='later test')]
        self.save_plan();self.assertEqual(manager.pack(self.plan)['verified_files'],3)
        self.assertEqual(manager.restore(month='2026-11')['restored_files'],1)
        self.assertEqual((self.folder/'ACH-002-fix.patch').read_bytes(),b'--- a\n+++ b\n+patched\n')
        self.assertEqual(manager.compact()['removed_superseded_archives'],1)
        self.assertEqual(len(list(self.folder.glob('*.7z'))),2)
        self.assertEqual(manager.verify()['verified_files'],3)

    @unittest.skipUnless(ZIP and sys.platform=='win32','7-Zip and Windows compaction required')
    def test_corrupt_archive_and_changed_source_never_delete_originals(self):
        manager=self.manager();manager.pack(self.plan)
        changed=self.folder/'ACH-002-fix.patch';changed.write_bytes(b'user edit')
        with self.assertRaisesRegex(ValueError,'changed source'):manager.compact()
        self.assertTrue((self.folder/'ACH-001-task.md').exists())
        (self.folder/'agent-board-2026-10.7z').write_bytes(b'corrupted')
        with self.assertRaisesRegex(ValueError,'digest mismatch'):manager.compact()
        self.assertTrue((self.folder/'ACH-001-task.md').exists())
        self.assertEqual(changed.read_bytes(),b'user edit')

    @unittest.skipUnless(ZIP and sys.platform=='win32','7-Zip and Windows compaction required')
    def test_restore_does_not_overwrite_modified_file(self):
        manager=self.manager();manager.pack(self.plan);manager.compact()
        destination=self.folder/'ACH-001-task.md';destination.write_bytes(b'user work')
        with self.assertRaisesRegex(ValueError,'changed source'):manager.restore(name=destination.name)
        self.assertEqual(destination.read_bytes(),b'user work')

    @unittest.skipUnless(ZIP and sys.platform=='win32','7-Zip and Windows compaction required')
    def test_compact_preserves_edit_after_its_last_path_validation(self):
        manager=self.manager();manager.pack(self.plan)
        payload=manager.payload;calls={};changed=self.folder/self.entries[0]['name']
        def edit_after_validation(row):
            path=payload(row);calls[path]=calls.get(path,0)+1
            if path==changed and calls[path]==2:path.write_bytes(b'concurrent user edit')
            return path
        with mock.patch.object(manager,'payload',side_effect=edit_after_validation):
            with self.assertRaisesRegex(ValueError,'changed source'):manager.compact()
        self.assertEqual(changed.read_bytes(),b'concurrent user edit')
        self.assertTrue((self.folder/self.entries[1]['name']).exists())
        self.assertEqual(manager.verify()['verified_files'],2)

    @unittest.skipUnless(ZIP and sys.platform=='win32','Windows writer-exclusion regression')
    def test_compact_refuses_an_existing_writer_before_removing_its_file(self):
        manager=self.manager();manager.pack(self.plan)
        path=self.folder/self.entries[0]['name']
        with path.open('r+b'):
            with self.assertRaises(OSError):manager.compact()
        self.assertTrue(path.exists())
        self.assertTrue((self.folder/self.entries[1]['name']).exists())

    @unittest.skipUnless(ZIP and sys.platform=='win32','Windows archive-exclusion regression')
    def test_compact_protects_current_archives_until_loose_sources_are_removed(self):
        manager=self.manager();manager.pack(self.plan)
        archive=self.folder/'agent-board-2026-10.7z';payload=manager.payload;blocked=[]
        def try_corrupt_archive(row):
            if not blocked:
                try:archive.write_bytes(b'concurrent corruption')
                except OSError:blocked.append(True)
                else:blocked.append(False)
            return payload(row)
        with mock.patch.object(manager,'payload',side_effect=try_corrupt_archive):manager.compact()
        self.assertEqual(blocked,[True],'current archive was writable during source deletion')
        self.assertEqual(manager.verify()['verified_files'],2)

    @unittest.skipUnless(ZIP,'7-Zip required for publication regression')
    def test_unknown_monthly_archive_is_never_overwritten(self):
        existing=self.folder/'agent-board-2026-10.7z';existing.write_bytes(b'user original archive')
        with self.assertRaisesRegex(ValueError,'destination already exists'):self.manager().pack(self.plan)
        self.assertEqual(existing.read_bytes(),b'user original archive')
        self.assertTrue((self.folder/'ACH-001-task.md').exists())

    @unittest.skipUnless(ZIP and sys.platform=='win32','7-Zip and Windows compaction required')
    def test_later_month_failure_preserves_old_catalog_and_all_old_archives(self):
        manager=self.manager();manager.pack(self.plan);manager.compact()
        catalog=self.folder/'archive-catalog.json';before=catalog.read_bytes()
        entries=[]
        for number,month in ((3,'2026-10'),(4,'2026-11')):
            p=self.folder/f'ACH-{number:03d}-new.md';p.write_bytes(b'new payload')
            entries.append(dict(path='agent-board/completed/'+p.name,name=p.name,month=month,size=p.stat().st_size,sha256=sha(p),task_id=p.name[:7],date_basis='new'))
        self.entries=entries;self.save_plan();command=manager.command;builds=[]
        def fail_second(args,cwd=None):
            if args[0]=='a':
                builds.append(True)
                if len(builds)==2:raise ValueError('injected second-month failure')
            return command(args,cwd)
        with mock.patch.object(manager,'command',side_effect=fail_second),self.assertRaisesRegex(ValueError,'second-month failure'):
            manager.pack(self.plan)
        self.assertEqual(catalog.read_bytes(),before)
        self.assertEqual(manager.verify()['verified_files'],2)
        self.assertEqual(manager.restore(name='ACH-001-task.md')['restored_files'],1)

    def test_non_windows_compaction_keeps_all_originals(self):
        import board_archives as archives
        archive=self.folder/'original.7z';archive.write_bytes(b'preserved archive')
        publish(self.folder/'archive-catalog.json',dict(schema='ach-board-monthly-catalog-v1',
            archives={'2026-10':dict(archive=archive.name)}))
        with mock.patch.object(archives.sys,'platform','linux'):
            with self.assertRaisesRegex(ValueError,'safe compaction requires Windows'):self.manager().compact()
        self.assertEqual(archive.read_bytes(),b'preserved archive')
        self.assertTrue(all((self.folder/row['name']).exists() for row in self.entries))

if __name__=='__main__':unittest.main()
