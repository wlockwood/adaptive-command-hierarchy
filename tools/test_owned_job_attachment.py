"""A finished owned child is not a Windows permission override for a live child."""
import importlib.util
from pathlib import Path
import subprocess
import sys
import unittest
from unittest.mock import Mock, patch

spec=importlib.util.spec_from_file_location('owned_attachment',Path(__file__).with_name('run-procedural-training.py'))
owned=importlib.util.module_from_spec(spec);spec.loader.exec_module(owned)

class Attachment(unittest.TestCase):
    def denied(self,code=5):
        error=OSError('attachment refused');error.winerror=code;return error
    def test_success_returns_the_real_ownership_handle(self):
        p=Mock();job=Mock()
        with patch.object(owned,'OwnedJob',return_value=job):
            self.assertIs(owned.attach_owned_job(p),job)
    def test_access_denied_after_observed_exit_is_not_a_controller_failure(self):
        for code in [0,1,-9]:
            p=Mock();p.poll.return_value=code
            with patch.object(owned,'OwnedJob',side_effect=self.denied()):
                self.assertIsNone(owned.attach_owned_job(p))
            p.poll.assert_called_once()
    def test_live_child_denial_is_still_fatal(self):
        p=Mock();p.poll.return_value=None;error=self.denied()
        with patch.object(owned,'OwnedJob',side_effect=error):
            with self.assertRaises(OSError) as result:owned.attach_owned_job(p)
        self.assertIs(result.exception,error)
    def test_other_attachment_errors_are_not_hidden_by_exit(self):
        p=Mock();p.poll.return_value=0
        with patch.object(owned,'OwnedJob',side_effect=self.denied(32)):
            with self.assertRaises(OSError):owned.attach_owned_job(p)
        p.poll.assert_not_called()
    @unittest.skipUnless(sys.platform=='win32','Win32 owned handle reproduction')
    def test_real_exited_child_reproduces_and_recovers_exact_winerror5(self):
        p=subprocess.Popen([sys.executable,'-c','pass']);self.assertEqual(p.wait(),0)
        with self.assertRaises(OSError) as error:owned.OwnedJob(p)
        self.assertEqual(error.exception.winerror,5)
        self.assertIsNone(owned.attach_owned_job(p))

if __name__=='__main__':unittest.main()
