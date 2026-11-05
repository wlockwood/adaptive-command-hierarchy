"""Supervisor recovery checks use fake commands, never the simulator."""
import importlib.util
import json
from pathlib import Path
import sys
import tempfile
import unittest

sys.path.insert(0,str(Path(__file__).parent))


class SupervisorTests(unittest.TestCase):
    def setUp(self):
        self.assertIsNotNone(importlib.util.find_spec('defense_budget_supervisor'))
        import defense_budget_supervisor
        self.m=defense_budget_supervisor

    def test_only_progress_lock_failure_restarts_and_logs_are_preserved(self):
        with tempfile.TemporaryDirectory() as folder:
            base=Path(folder);fake=base/'fake.py'
            fake.write_text('''import sys
from pathlib import Path
flag=Path('attempted')
if not flag.exists():
 flag.write_text('yes')
 print("PermissionError: [WinError 5] Access is denied: progress.json.tmp -> progress.json",file=sys.stderr)
 sys.exit(1)
print('resumed without replaying old work')
''')
            result=self.m.run_supervised([sys.executable,str(fake)],base/'supervisor',base,retry_delay=0)
            self.assertEqual(result['state'],'runner_completed')
            self.assertEqual(result['attempts'],2)
            self.assertIn('PermissionError',(base/'supervisor/attempt-01.stderr.txt').read_text())
            self.assertIn('resumed',(base/'supervisor/attempt-02.stdout.txt').read_text())

    def test_other_errors_and_exhausted_restarts_stop(self):
        with tempfile.TemporaryDirectory() as folder:
            base=Path(folder);fake=base/'fake.py'
            for label,message,expected in [('other','ValueError: identity changed',1),
                    ('sharing','PermissionError: [WinError 32] progress.json sharing violation',3)]:
                fake.write_text(f'import sys\nprint({message!r},file=sys.stderr)\nsys.exit(1)\n')
                result=self.m.run_supervised([sys.executable,str(fake)],base/label,base,max_restarts=2,retry_delay=0)
                self.assertEqual(result['state'],'needs_attention')
                self.assertEqual(result['attempts'],expected)


if __name__=='__main__':unittest.main()
