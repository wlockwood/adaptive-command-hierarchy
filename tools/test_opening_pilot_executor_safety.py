"""Process-boundary regressions found during the October 30 executor review."""
import ctypes
from pathlib import Path
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import Mock, patch

import opening_pilot_executor as ex


class ProcessSafety(unittest.TestCase):
    def test_stderr_open_failure_closes_stdout_before_propagating(self):
        with tempfile.TemporaryDirectory() as tmp:
            stdout_path = Path(tmp) / 'stdout'
            stderr_path = Path(tmp) / 'stderr'
            stderr_path.write_text('existing evidence', encoding='utf-8')
            opened = []

            def tracked_open(*args, **kwargs):
                handle = open(*args, **kwargs)
                opened.append(handle)
                return handle

            with patch.object(ex, 'open', side_effect=tracked_open, create=True), \
                 patch.object(ex.subprocess, 'Popen') as launch:
                with self.assertRaises(FileExistsError):
                    ex.run_owned(['fake-child'], cwd=Path(tmp), env={},
                        stdout_path=stdout_path, stderr_path=stderr_path,
                        timeout_seconds=5, byte_limit=100, measure=lambda: 0,
                        min_free_bytes=0, free_bytes=lambda: 1000)
            self.assertEqual(len(opened), 1)
            self.assertTrue(opened[0].closed)
            self.assertEqual(stderr_path.read_text(encoding='utf-8'), 'existing evidence')
            launch.assert_not_called()

    def test_unknown_windows_process_status_is_not_treated_as_dead(self):
        kernel=SimpleNamespace(OpenProcess=Mock(return_value=0),GetExitCodeProcess=Mock(),CloseHandle=Mock())
        with patch.object(ex.os,'name','nt'), patch.object(ctypes,'windll',SimpleNamespace(kernel32=kernel),create=True), \
             patch.object(ctypes,'WinDLL',return_value=kernel,create=True), patch.object(ctypes,'get_last_error',return_value=5,create=True):
            with self.assertRaisesRegex(ex.ExecutorError,'process_status_unknown'):
                ex.pid_alive(12345)

    def test_unavailable_exit_code_is_also_unknown_and_closes_the_handle(self):
        kernel=SimpleNamespace(OpenProcess=Mock(return_value=99),GetExitCodeProcess=Mock(return_value=0),CloseHandle=Mock())
        with patch.object(ex.os,'name','nt'), patch.object(ctypes,'windll',SimpleNamespace(kernel32=kernel),create=True), \
             patch.object(ctypes,'WinDLL',return_value=kernel,create=True), patch.object(ctypes,'get_last_error',return_value=5,create=True):
            with self.assertRaisesRegex(ex.ExecutorError,'process_status_unknown'):
                ex.pid_alive(12345)
        kernel.CloseHandle.assert_called_once_with(99)

    def test_confirmed_missing_windows_pid_is_not_an_orphan(self):
        kernel=SimpleNamespace(OpenProcess=Mock(return_value=0),GetExitCodeProcess=Mock(),CloseHandle=Mock())
        with patch.object(ex.os,'name','nt'), patch.object(ctypes,'windll',SimpleNamespace(kernel32=kernel),create=True), \
             patch.object(ctypes,'WinDLL',return_value=kernel,create=True), patch.object(ctypes,'get_last_error',return_value=87,create=True):
            self.assertFalse(ex.pid_alive(12345))

    def test_failed_launch_receipt_kills_the_exact_child_before_propagating(self):
        with tempfile.TemporaryDirectory() as tmp:
            proc=Mock();proc.pid=12345;proc.poll.return_value=None
            def failed_receipt(_pid):raise OSError('journal unavailable')
            with patch.object(ex.subprocess,'Popen',return_value=proc),patch.object(ex,'kill_tree') as kill:
                with self.assertRaisesRegex(OSError,'journal unavailable'):
                    ex.run_owned(['fake-child'],cwd=Path(tmp),env={},stdout_path=Path(tmp)/'stdout',
                        timeout_seconds=5,byte_limit=100,measure=lambda:0,min_free_bytes=0,
                        free_bytes=lambda:1000,on_launch=failed_receipt)
            kill.assert_called_once_with(proc)

    def test_failed_byte_measurement_cannot_leave_an_unmonitored_child(self):
        with tempfile.TemporaryDirectory() as tmp:
            proc=Mock();proc.pid=12345;proc.poll.return_value=None
            def failed_measure():raise OSError('measurement unavailable')
            with patch.object(ex.subprocess,'Popen',return_value=proc),patch.object(ex,'kill_tree') as kill:
                with self.assertRaisesRegex(OSError,'measurement unavailable'):
                    ex.run_owned(['fake-child'],cwd=Path(tmp),env={},stdout_path=Path(tmp)/'stdout',
                        timeout_seconds=5,byte_limit=100,measure=failed_measure,min_free_bytes=0,
                        free_bytes=lambda:1000)
            kill.assert_called_once_with(proc)


if __name__=='__main__':unittest.main()
