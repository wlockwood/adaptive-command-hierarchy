"""CLI examples: prepare / check / run / fake-run, including script mode via a real interpreter."""
import contextlib
import io
import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

import sys as _sys
from pathlib import Path as _Path
_sys.path.insert(0, str(_Path(__file__).resolve().parent))  # run from any cwd

from test_support import make
from opening_timing import cli

CLI = Path(__file__).resolve().parent / 'cli.py'


def invoke(argv):
    out, err = io.StringIO(), io.StringIO()
    with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
        try:
            code = cli.main(argv)
        except SystemExit as exit_:
            code = exit_.code
    return code, out.getvalue(), err.getvalue()


class CliPaths(unittest.TestCase):
    def test_prepare_and_check_launch_nothing_and_run_needs_the_reviewed_digest(self):
        env = make(self, spec_only=True)
        spec = env.work / 'spec.json'
        spec.write_text(json.dumps(env.spec))
        out = env.work / 'campaign'
        with mock.patch.object(subprocess, 'Popen', side_effect=AssertionError('process launched')):
            code, text, _ = invoke(['prepare', '--spec', str(spec), '--out', str(out)])
            self.assertEqual(code, 0)
            sha = json.loads(text)['contract']['sha256']
            code, text, _ = invoke(['check', '--root', str(out), '--contract-sha256', sha])
            self.assertEqual(code, 0)
            self.assertEqual(json.loads(text)['launched_processes'], 0)
            code, _, err = invoke(['check', '--root', str(out), '--contract-sha256', '0' * 64])
            self.assertEqual(code, 3)
            self.assertIn('digest', err)
            code, _, err = invoke(['run', '--root', str(out), '--contract-sha256', '0' * 64])
            self.assertEqual(code, 3)
        code, _, _ = invoke(['run', '--root', str(out)])
        self.assertEqual(code, 2)  # argparse: --contract-sha256 is mandatory
        self.assertFalse((out / 'journal.jsonl').exists())

    def test_run_executes_a_prepared_fake_contract_inline_free_of_native_authority(self):
        env = make(self, rounds=1, pairs=2, finals=1)
        # `run` uses owned processes; patch in the in-process runner only to keep this test fast.
        from opening_timing import fakes
        from opening_timing.process import FunctionRunner
        with mock.patch('opening_timing.cli.OwnedRunner', create=True), \
                mock.patch('opening_timing.engine.OwnedRunner', lambda wall=None: FunctionRunner(fakes.inline_handler)):
            code, text, _ = invoke(['run', '--root', str(env.root), '--contract-sha256', env.sha])
        self.assertEqual(code, 0, text)
        self.assertEqual(json.loads(text)['status'], 'COMPLETE_TIMING_CAMPAIGN')

    def test_script_mode_help_and_inline_fake_run(self):
        with tempfile.TemporaryDirectory() as tmp:
            helped = subprocess.run([sys.executable, '-B', str(CLI), '--help'], capture_output=True, text=True, timeout=60)
            self.assertEqual(helped.returncode, 0, helped.stderr)
            self.assertIn('fake-run', helped.stdout)
            work = Path(tmp) / 'work'
            done = subprocess.run([sys.executable, '-B', str(CLI), 'fake-run', '--work', str(work), '--rounds', '1', '--pairs', '2',
                                   '--finals', '1', '--inline'], capture_output=True, text=True, timeout=180)
            self.assertEqual(done.returncode, 0, done.stderr[-2000:])
            terminal = json.loads(done.stdout)['terminal']
            self.assertEqual(terminal['status'], 'COMPLETE_TIMING_CAMPAIGN')
            self.assertEqual(terminal['evidence_class'], 'FAKE_CHILDREN_NOT_EVIDENCE')
            again = subprocess.run([sys.executable, '-B', str(CLI), 'fake-run', '--work', str(work), '--inline'],
                                   capture_output=True, text=True, timeout=60)
            self.assertNotEqual(again.returncode, 0)  # an existing work directory is refused

    def test_stopped_fake_run_exits_two_with_terminal_accounting(self):
        with tempfile.TemporaryDirectory() as tmp:
            faults = Path(tmp) / 'faults.json'
            faults.write_text(json.dumps({'native': {'call-0003': 'exit1_partial'}}))
            code, text, _ = invoke(['fake-run', '--work', str(Path(tmp) / 'w'), '--rounds', '1', '--pairs', '2', '--finals', '1',
                                    '--inline', '--faults', str(faults)])
            self.assertEqual(code, 2)
            terminal = json.loads(text)['terminal']
            self.assertTrue(terminal['status'].startswith('FIRST_FAILURE'))
            self.assertEqual(terminal['accounting']['retries'], 0)


if __name__ == '__main__':
    unittest.main()
