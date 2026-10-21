"""Windows utility smokes only; no trainer, Cargo or native episodes.

Run: python -I -m unittest discover -s tools -p test_supervise_training.py
"""
import hashlib
import importlib.util
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

TOOL = Path(__file__).with_name("supervise-training.py")
spec = importlib.util.spec_from_file_location("training_supervisor", TOOL)
supervisor = importlib.util.module_from_spec(spec)
spec.loader.exec_module(supervisor)


@unittest.skipUnless(sys.platform == "win32", "Windows process-handle and hidden-launch contract")
class SupervisorSmokeTests(unittest.TestCase):
    def job(self, folder, code):
        executable = Path(sys.executable).resolve()
        return {
            "command": [str(executable), "-c", f"import time,sys;time.sleep(.15);sys.exit({code})"],
            "cwd": str(folder),
            "expected_image": str(executable),
            "expected_image_sha256": hashlib.sha256(executable.read_bytes()).hexdigest(),
        }

    def test_exit_zero_and_seven_survive_post_exit_query_failure(self):
        with tempfile.TemporaryDirectory() as temporary:
            for code in (0, 7):
                with self.subTest(code=code):
                    folder = Path(temporary) / str(code)
                    committed = []

                    def fail_after_exit(process):
                        raw = (folder / "final-process.json").read_bytes()
                        self.assertEqual(json.loads(raw)["actual_exit_code"], code)
                        self.assertEqual(process.returncode, code)
                        committed.append(raw)
                        raise OSError(31, "forced post-exit image lookup failure")

                    original_popen = subprocess.Popen
                    with mock.patch.object(supervisor.subprocess, "Popen", wraps=original_popen) as spawn:
                        result = supervisor.run_job(self.job(temporary, code), folder, fail_after_exit)
                    self.assertEqual(spawn.call_args.kwargs["creationflags"], subprocess.CREATE_NO_WINDOW)
                    self.assertEqual(result["actual_exit_code"], code)
                    self.assertTrue(result["start_identity"]["alive_when_checked"])
                    self.assertTrue(result["start_identity"]["image_matches"])
                    self.assertEqual((folder / "final-process.json").read_bytes(), committed[0])
                    diagnostic = json.loads((folder / "post-exit-diagnostics.json").read_text())
                    self.assertIn("forced post-exit", diagnostic["error"])

    def test_bad_hash_records_unknown_without_starting_child(self):
        with tempfile.TemporaryDirectory() as temporary:
            folder = Path(temporary) / "failure"
            job = self.job(temporary, 0)
            job["expected_image_sha256"] = "0" * 64
            with mock.patch.object(supervisor.subprocess, "Popen") as spawn:
                with self.assertRaisesRegex(ValueError, "SHA mismatch"):
                    supervisor.run_job(job, folder)
            spawn.assert_not_called()
            receipt = json.loads((folder / "final-process.json").read_text())
            self.assertIsNone(receipt["actual_exit_code"])
            self.assertIsNone(receipt["pid"])

    def test_stale_child_receipt_is_preserved_without_spawning(self):
        with tempfile.TemporaryDirectory() as temporary:
            folder = Path(temporary)
            prior = b'{"prior": "preserve these exact bytes"}\n'
            (folder / "prelaunch.json").write_bytes(prior)
            with mock.patch.object(supervisor.subprocess, "Popen") as spawn:
                with self.assertRaises(FileExistsError):
                    supervisor.run_job(self.job(temporary, 0), folder)
            spawn.assert_not_called()
            self.assertEqual((folder / "prelaunch.json").read_bytes(), prior)
            self.assertFalse((folder / "final-process.json").exists())

    def test_hidden_helper_owns_child_and_preserves_nonzero_exit(self):
        with tempfile.TemporaryDirectory() as temporary:
            folder = Path(temporary) / "job"
            original_popen = subprocess.Popen
            with mock.patch.object(supervisor.subprocess, "Popen", wraps=original_popen) as spawn:
                helper = supervisor.launch_job(self.job(temporary, 7), folder)
            self.assertEqual(spawn.call_args.kwargs["creationflags"], subprocess.CREATE_NO_WINDOW)
            self.assertEqual(helper.wait(timeout=10), 0)
            receipt = json.loads((folder / "final-process.json").read_text())
            self.assertEqual(receipt["actual_exit_code"], 7)
            self.assertTrue(receipt["start_identity"]["image_matches"])
            self.assertEqual((folder / "supervisor.stderr.log").read_bytes(), b"")
            with self.assertRaises(FileExistsError):
                supervisor.launch_job(self.job(temporary, 0), folder)


if __name__ == "__main__":
    unittest.main()
