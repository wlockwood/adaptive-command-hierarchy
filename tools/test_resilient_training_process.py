import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time
import unittest

from resilient_training_process import OwnedProcess, loop_lease_expired


class ProcessTests(unittest.TestCase):
    def test_expired_owned_launch_never_runs_native_command(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            marker = root/'native-ran'
            with self.assertRaises(TimeoutError):
                OwnedProcess([sys.executable, '-c', "from pathlib import Path; Path('native-ran').write_text('bad')"],
                             root, root/'attempt', deadline=time.time()-1)
            self.assertFalse(marker.exists())

    def test_publishing_fresh_heartbeat_cannot_hide_expired_loop_lease(self):
        row = {'loop_awake': 12, 'utc': 'fresh', 'pid': 123}
        self.assertTrue(loop_lease_expired(row, 73, 60))
        self.assertFalse(loop_lease_expired(row, 72, 60))
        self.assertTrue(loop_lease_expired({}, 73, 60))

    @unittest.skipUnless(sys.platform == 'win32', 'Windows Job Object proof')
    def test_real_owned_descendant_is_gone_before_stop_returns(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            script = root/'spawn.py'
            script.write_text("import subprocess,sys,time\nfrom pathlib import Path\np=subprocess.Popen([sys.executable,'-c','import time;time.sleep(300)'])\nPath('descendant.txt').write_text(str(p.pid))\ntime.sleep(300)\n")
            owned = OwnedProcess([sys.executable, str(script)], root, root/'job')
            try:
                for _ in range(100):
                    if (root/'descendant.txt').exists():
                        break
                    time.sleep(.02)
                self.assertTrue((root/'descendant.txt').exists())
                owned.stop()
                self.assertIsNotNone(owned.process.poll())
                self.assertTrue(owned.cleaned)
            finally:
                owned.stop()


if __name__ == '__main__':
    unittest.main()
