from pathlib import Path
import tempfile
import unittest
from training_storage import StorageAccounting


class StorageTests(unittest.TestCase):
    def test_incremental_updates_reclamation_and_restart_reconcile(self):
        with tempfile.TemporaryDirectory() as tmp:
            root=Path(tmp);meta=root/'state.json';meta.write_bytes(b'ab')
            a=StorageAccounting(root);self.assertEqual(a.total_bytes,2)
            for i in range(100):
                folder=root/'jobs'/str(i);folder.mkdir(parents=True)
                payload=folder/'experience.json';payload.write_bytes(b'x'*1000)
                a.note_tree(folder);self.assertEqual(a.total_bytes,1002)
                a.note_tree(folder);self.assertEqual(a.total_bytes,1002)
                payload.unlink();a.forget(payload);self.assertEqual(a.total_bytes,2)
            meta.write_bytes(b'abc');a.note_file(meta)
            self.assertEqual(a.total_bytes,3);self.assertEqual(StorageAccounting(root).total_bytes,3)

    def test_external_or_linked_accounting_is_refused(self):
        with tempfile.TemporaryDirectory() as tmp:
            root=Path(tmp)/'run';root.mkdir();a=StorageAccounting(root)
            with self.assertRaises(ValueError):a.note_file(Path(tmp)/'outside')

    def test_atomic_temporary_files_do_not_leave_phantom_bytes(self):
        with tempfile.TemporaryDirectory() as tmp:
            root=Path(tmp);folder=root/'output';folder.mkdir()
            temporary=folder/'state.tmp';temporary.write_bytes(b'abc')
            a=StorageAccounting(root);a.note_tree(folder);temporary.replace(folder/'state.json')
            a.note_tree(folder)
            self.assertEqual(a.total_bytes,3)

    def test_native_atomic_rename_between_metadata_checks_is_not_a_controller_error(self):
        from unittest.mock import patch
        with tempfile.TemporaryDirectory() as tmp:
            root=Path(tmp);path=root/'checkpoint.tmp';path.write_bytes(b'abc');a=StorageAccounting(root)
            original=Path.stat
            def racing_stat(p,*args,**kwargs):
                if p==path and kwargs.get('follow_symlinks',True):raise FileNotFoundError(str(path))
                return original(p,*args,**kwargs)
            with patch.object(Path,'stat',racing_stat):a.note_file(path)
            self.assertEqual(a.total_bytes,0)

    def test_path_guard_tolerates_a_disappearing_temporary_before_lstat(self):
        from unittest.mock import patch
        import training_retention as retention
        with tempfile.TemporaryDirectory() as tmp:
            root=Path(tmp);path=root/'checkpoint.tmp';path.write_bytes(b'abc')
            original=retention._is_reparse
            def racing_check(p):
                if p==path:raise FileNotFoundError(str(path))
                return original(p)
            with patch.object(retention,'_is_reparse',racing_check):
                self.assertEqual(retention.safe_path(root,path,must_exist=False),path)


if __name__=='__main__':unittest.main()
