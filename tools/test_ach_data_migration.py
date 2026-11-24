import json
import hashlib
import os
from pathlib import Path
import sqlite3
import tempfile
import unittest
from unittest import mock

import ach_data_migration as migration


class MigrationTests(unittest.TestCase):
    def fixture(self, base):
        repo, store = base/'repo', base/'store'
        source, destination = repo/'examples', store/'inputs/examples'
        source.mkdir(parents=True)
        destination.parent.mkdir(parents=True)
        (source/'case.json').write_text('{"data":123}')
        (source/'nested').mkdir()
        (source/'nested/other.dat').write_bytes(b'payload'*100)
        return repo, store, source, destination

    def test_paths_cannot_escape_declared_roots(self):
        with tempfile.TemporaryDirectory() as folder:
            base = Path(folder)
            repo, store, source, destination = self.fixture(base)
            migration.validate_mapping(source, destination, repo, store)
            for wrong in (base/'elsewhere', repo/'..'/'escape'):
                with self.assertRaises(ValueError):
                    migration.validate_mapping(wrong, destination, repo, store)
            with self.assertRaises(ValueError):
                migration.validate_mapping(source, repo/'outside', repo, store)
            with self.assertRaises(ValueError):
                migration.validate_mapping(repo/'.GIT/objects', destination, repo, store)

    def test_source_junction_ancestor_cannot_escape_repo(self):
        with tempfile.TemporaryDirectory() as folder:
            base = Path(folder)
            repo, store, _, _ = self.fixture(base)
            external = base/'external/data'
            external.mkdir(parents=True)
            migration.directory_link(repo/'alias', external.parent)
            with self.assertRaises(ValueError):
                migration.validate_mapping(repo/'alias/data', store/'data', repo, store)

    @unittest.skipUnless(os.name == 'nt', 'Windows physical handle identity')
    def test_verification_refuses_redirected_destination_ancestor(self):
        with tempfile.TemporaryDirectory() as folder:
            base=Path(folder)
            repo,store,source,destination=self.fixture(base)
            engine=migration.Transfer(repo,store,'unit')
            engine.add('data',source,destination)
            engine.inventory('data');engine.copy('data')
            # Simulate directories checked in an earlier verification batch,
            # then replaced before their child file is opened.
            db=engine.database('data')
            db.execute("update items set verified=1 where kind!='file'")
            db.commit();db.close()
            external=base/'external';external.mkdir()
            (destination/'nested/other.dat').replace(external/'other.dat')
            (destination/'nested').rmdir()
            migration.directory_link(destination/'nested',external)
            with self.assertRaisesRegex(ValueError,'physical path'):engine.verify('data')
            self.assertEqual((source/'nested/other.dat').read_bytes(),b'payload'*100)

    @unittest.skipUnless(os.name == 'nt', 'Windows physical handle identity')
    def test_retirement_refuses_redirected_backup_after_link_publication(self):
        with tempfile.TemporaryDirectory() as folder:
            base=Path(folder)
            repo,store,source,destination=self.fixture(base)
            external=base/'external';external.mkdir()
            (external/'other.dat').write_bytes(b'payload'*100)
            engine=migration.Transfer(repo,store,'unit')
            engine.add('data',source,destination)
            retire=engine.retire
            def redirected(key):
                backup=Path(engine.records[key]['backup'])
                (backup/'nested').rename(backup/'preserved-nested')
                migration.directory_link(backup/'nested',external)
                retire(key)
            with mock.patch.object(engine,'retire',redirected), self.assertRaisesRegex(ValueError,'physical path'):
                engine.run('data')
            self.assertEqual((external/'other.dat').read_bytes(),b'payload'*100)
            self.assertEqual((Path(engine.records['data']['backup'])/'preserved-nested/other.dat').read_bytes(),b'payload'*100)

    @unittest.skipUnless(os.name == 'nt', 'Windows stream reader')
    def test_native_digest_handles_full_and_short_blocks(self):
        from ach_data_ntfs import LockedEntry
        with tempfile.TemporaryDirectory() as folder:
            payload=b'1234567'*800000
            path=Path(folder)/'large.dat';path.write_bytes(payload)
            with LockedEntry(path) as locked:
                self.assertEqual(locked.fingerprint()[0],hashlib.sha256(payload).hexdigest())

    @unittest.skipUnless(os.name == 'nt', 'Windows destination sharing')
    def test_destination_read_ahead_remains_locked_during_source_delete(self):
        with tempfile.TemporaryDirectory() as folder:
            repo,store,source,destination=self.fixture(Path(folder))
            engine=migration.Transfer(repo,store,'unit')
            engine.add('data',source,destination)
            backup=Path(engine.records['data']['backup'])
            delete=migration.LockedEntry.delete
            checked=[]
            def guarded(entry):
                if entry.path==backup/'case.json':
                    with self.assertRaises(OSError):(destination/'case.json').write_bytes(b'corrupt')
                    checked.append(True)
                return delete(entry)
            with mock.patch.object(migration.LockedEntry,'delete',guarded):engine.run('data')
            self.assertEqual(checked,[True])
            self.assertEqual((destination/'case.json').read_bytes(),b'{"data":123}')

    def test_hard_linked_sources_retire_sequentially_and_preserve_external_link(self):
        with tempfile.TemporaryDirectory() as folder:
            base=Path(folder)
            repo,store,source,destination=self.fixture(base)
            external=base/'external.json'
            os.link(source/'case.json',external)
            for number in range(64):os.link(source/'case.json',source/('copy-'+str(number)+'.json'))
            engine=migration.Transfer(repo,store,'unit')
            engine.add('data',source,destination)
            engine.run('data')
            self.assertEqual(external.read_bytes(),b'{"data":123}')
            self.assertEqual(len(list(destination.glob('copy-*.json'))),64)
            self.assertFalse(Path(engine.records['data']['backup']).exists())

    def test_replaced_backup_ancestor_never_deletes_external_file(self):
        with tempfile.TemporaryDirectory() as folder:
            base = Path(folder)
            repo, store, source, destination = self.fixture(base)
            engine = migration.Transfer(repo, store, 'unit')
            engine.add('data', source, destination)
            engine.inventory('data'); engine.copy('data'); engine.verify('data')
            backup = Path(engine.records['data']['backup'])
            source.rename(backup)
            (backup/'nested/other.dat').unlink()
            (backup/'nested').rmdir()
            external = base/'external'
            external.mkdir()
            (external/'other.dat').write_bytes(b'payload'*100)
            migration.directory_link(backup/'nested', external)
            with self.assertRaises(ValueError):
                engine.cutover('data')
            self.assertEqual((external/'other.dat').read_bytes(), b'payload'*100)

    @unittest.skipUnless(os.name == 'nt', 'NTFS alternate streams')
    def test_file_mapping_preserves_named_streams(self):
        with tempfile.TemporaryDirectory() as folder:
            base = Path(folder)
            repo, store, source, _ = self.fixture(base)
            Path(str(source/'case.json')+':extra').write_bytes(b'named data')
            destination = store/'inputs/case.json'
            engine = migration.Transfer(repo, store, 'unit')
            engine.add('data', source/'case.json', destination)
            engine.run('data')
            self.assertEqual(Path(str(destination)+':extra').read_bytes(), b'named data')

    @unittest.skipUnless(os.name == 'nt', 'NTFS stream sharing')
    def test_verified_named_stream_stays_locked_until_retirement_finishes(self):
        from ach_data_ntfs import LockedEntry
        with tempfile.TemporaryDirectory() as folder:
            path=Path(folder)/'data'
            path.write_bytes(b'main')
            stream=Path(str(path)+':extra')
            stream.write_bytes(b'original')
            with LockedEntry(path) as locked:
                locked.fingerprint()
                with self.assertRaises(OSError):stream.write_bytes(b'changed')
            self.assertEqual(stream.read_bytes(),b'original')

    @unittest.skipUnless(os.name == 'nt', 'NTFS directory streams')
    def test_directory_named_streams_survive_cutover(self):
        with tempfile.TemporaryDirectory() as folder:
            repo,store,source,destination=self.fixture(Path(folder))
            Path(str(source/'nested')+':extra').write_bytes(b'directory data')
            engine=migration.Transfer(repo,store,'unit')
            engine.add('data',source,destination)
            engine.run('data')
            self.assertEqual(Path(str(destination/'nested')+':extra').read_bytes(),b'directory data')

    @unittest.skipUnless(os.name == 'nt', 'NTFS alternate streams')
    def test_corrupted_named_stream_prevents_verification(self):
        with tempfile.TemporaryDirectory() as folder:
            base = Path(folder)
            repo, store, source, destination = self.fixture(base)
            Path(str(source/'case.json')+':extra').write_bytes(b'named data')
            engine = migration.Transfer(repo, store, 'unit')
            engine.add('data', source, destination)
            engine.inventory('data'); engine.copy('data')
            before = (destination/'case.json').stat()
            Path(str(destination/'case.json')+':extra').write_bytes(b'corrupt')
            os.utime(destination/'case.json', ns=(before.st_atime_ns,before.st_mtime_ns))
            with self.assertRaises(ValueError):
                engine.verify('data')
            self.assertFalse(migration.is_reparse(source))

    def test_relative_links_are_refused_before_copy(self):
        with tempfile.TemporaryDirectory() as folder:
            base = Path(folder)
            repo, store, source, destination = self.fixture(base)
            (source/'nested/relative').symlink_to('../case.json')
            engine = migration.Transfer(repo, store, 'unit')
            engine.add('data', source, destination)
            with self.assertRaises(ValueError):
                engine.inventory('data')

    def test_copy_verify_cutover_preserves_bytes_and_removes_verified_backup(self):
        with tempfile.TemporaryDirectory() as folder:
            base = Path(folder)
            repo, store, source, destination = self.fixture(base)
            engine = migration.Transfer(repo, store, 'unit')
            engine.add('examples', source, destination)
            engine.run('examples')
            self.assertTrue(source.is_dir())
            self.assertEqual(source.resolve(), destination.resolve())
            self.assertEqual((source/'case.json').read_bytes(), b'{"data":123}')
            self.assertEqual(engine.records['examples']['phase'], 'complete')
            self.assertFalse(Path(engine.records['examples']['backup']).exists())
            engine.run('examples')  # idempotent recovery, no second source deletion

    def test_single_letter_directory_is_retired_before_root(self):
        with tempfile.TemporaryDirectory() as folder:
            repo,store,source,destination=self.fixture(Path(folder))
            (source/'v').mkdir()
            engine=migration.Transfer(repo,store,'unit')
            engine.add('data',source,destination)
            engine.run('data')
            self.assertFalse(Path(engine.records['data']['backup']).exists())

    def test_idle_workflow_lockfile_allows_guarded_directory_cutover(self):
        with tempfile.TemporaryDirectory() as folder:
            repo,store,source,destination=self.fixture(Path(folder))
            (source/'controller.lock').write_bytes(b'\0')
            engine=migration.Transfer(repo,store,'unit')
            engine.add('data',source,destination)
            engine.run('data')
            self.assertEqual(engine.records['data']['phase'],'complete')

    def test_writer_in_rename_gap_preserves_changed_backup(self):
        with tempfile.TemporaryDirectory() as folder:
            repo,store,source,destination=self.fixture(Path(folder))
            (source/'controller.lock').write_bytes(b'\0')
            engine=migration.Transfer(repo,store,'unit')
            engine.add('data',source,destination)
            engine.inventory('data');engine.copy('data');engine.verify('data')
            rename=Path.rename
            def changed(path,target):
                if path==source:(source/'case.json').write_bytes(b'new writer data')
                return rename(path,target)
            with mock.patch.object(Path,'rename',changed), self.assertRaises(ValueError):
                engine.cutover('data')
            self.assertEqual((Path(engine.records['data']['backup'])/'case.json').read_bytes(),b'new writer data')
            self.assertFalse(os.path.lexists(source))

    def test_verification_detects_corrupt_destination_without_source_removal(self):
        with tempfile.TemporaryDirectory() as folder:
            base = Path(folder)
            repo, store, source, destination = self.fixture(base)
            engine = migration.Transfer(repo, store, 'unit')
            engine.add('examples', source, destination)
            engine.inventory('examples')
            engine.copy('examples')
            (destination/'case.json').write_text('corrupt')
            with self.assertRaises(ValueError):
                engine.verify('examples')
            self.assertFalse(migration.is_reparse(source))
            self.assertEqual((source/'case.json').read_bytes(), b'{"data":123}')

    def test_changed_source_refuses_cutover_and_keeps_both_copies(self):
        with tempfile.TemporaryDirectory() as folder:
            base = Path(folder)
            repo, store, source, destination = self.fixture(base)
            engine = migration.Transfer(repo, store, 'unit')
            engine.add('examples', source, destination)
            engine.inventory('examples')
            engine.copy('examples')
            engine.verify('examples')
            (source/'new.json').write_text('new data')
            with self.assertRaises(ValueError):
                engine.cutover('examples')
            self.assertTrue((source/'new.json').exists())
            self.assertFalse(migration.is_reparse(source))

    def test_existing_reparse_target_is_not_traversed_or_deleted(self):
        with tempfile.TemporaryDirectory() as folder:
            base = Path(folder)
            repo, store, source, destination = self.fixture(base)
            external = base/'other-project'
            external.mkdir()
            (external/'protected.txt').write_text('do not move')
            migration.directory_link(source/'external', external)
            engine = migration.Transfer(repo, store, 'unit')
            engine.add('examples', source, destination)
            engine.run('examples')
            self.assertEqual((external/'protected.txt').read_text(), 'do not move')
            self.assertEqual((destination/'external').resolve(), external.resolve())
            db = sqlite3.connect(engine.records['examples']['database'])
            self.assertEqual(db.execute("select count(*) from items where path like 'external/%'").fetchone()[0], 0)
            db.close()

    def test_recovers_rename_before_link_and_never_overwrites_a_new_source(self):
        with tempfile.TemporaryDirectory() as folder:
            base = Path(folder)
            repo, store, source, destination = self.fixture(base)
            engine = migration.Transfer(repo, store, 'unit')
            engine.add('examples', source, destination)
            engine.inventory('examples'); engine.copy('examples'); engine.verify('examples')
            backup = Path(engine.records['examples']['backup'])
            source.rename(backup)
            recovered = migration.Transfer(repo, store, 'unit')
            recovered.run('examples')
            self.assertEqual(source.resolve(), destination.resolve())
            self.assertFalse(backup.exists())

    def test_file_relocation_preserves_old_read_path(self):
        with tempfile.TemporaryDirectory() as folder:
            base = Path(folder)
            repo, store, source, _ = self.fixture(base)
            destination = store/'inputs/single.json'
            engine = migration.Transfer(repo, store, 'unit')
            engine.add('single', source/'case.json', destination)
            engine.run('single')
            self.assertTrue((source/'case.json').is_symlink())
            self.assertEqual((source/'case.json').read_bytes(), destination.read_bytes())


if __name__ == '__main__':
    unittest.main()
