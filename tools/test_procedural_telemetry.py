"""ACH-1101: optional telemetry must never terminate healthy training.

Covers the helper module and its use by the procedural training controller:
bounded retry of sharing races, explicit stale markers, error context, and the
split between optional diagnostics and authoritative checkpoint/input checks."""
import importlib.util
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import Mock, patch

TOOLS = Path(__file__).resolve().parent


def load(name, file):
    spec = importlib.util.spec_from_file_location(name, TOOLS / file)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


telemetry = load("procedural_telemetry_under_test", "procedural_telemetry.py")
nightly = load("nightly_under_test", "run-procedural-training.py")


class Clock:
    def __init__(self):
        self.value = 0.0

    def __call__(self):
        return self.value

    def sleep(self, seconds):
        self.value += seconds


class Child:
    def __init__(self, polls_until_exit=3, code=0):
        self.pid = 321
        self.polls = 0
        self.until = polls_until_exit
        self.code = code
        self.terminated = False

    def poll(self):
        self.polls += 1
        return self.code if self.polls > self.until else None

    def terminate(self):
        self.terminated = True
        self.code = 37

    def kill(self):
        self.code = 38

    def wait(self, timeout=None):
        return self.code


class ReadOptional(unittest.TestCase):
    def test_reads_valid_json_and_treats_missing_as_absent_without_error(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "activity.json"
            self.assertEqual(telemetry.read_optional(path), (None, None))
            path.write_text(json.dumps({"phase": "rollout"}), encoding="utf-8")
            self.assertEqual(telemetry.read_optional(path), ({"phase": "rollout"}, None))

    def test_transient_permission_races_are_retried_then_succeed(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "activity.json"
            path.write_text("{}", encoding="utf-8")
            failures = [PermissionError(13, "Permission denied")] * 3
            real = Path.read_text

            def flaky(self, *args, **kwargs):
                if failures:
                    raise failures.pop()
                return real(self, *args, **kwargs)

            clock = Clock()
            with patch.object(Path, "read_text", flaky):
                data, error = telemetry.read_optional(path, sleep=clock.sleep)
            self.assertEqual((data, error), ({}, None))
            self.assertAlmostEqual(clock.value, 3 * telemetry.DELAY)

    def test_partial_json_during_replacement_is_retried(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "activity.json"
            contents = ['{"phase": "ro', '{"phase": "rollout"}']
            real = Path.read_text

            def partial(self, *args, **kwargs):
                return contents.pop(0) if contents else real(self, *args, **kwargs)

            with patch.object(Path, "read_text", partial):
                data, error = telemetry.read_optional(path, sleep=lambda s: None)
            self.assertEqual((data, error), ({"phase": "rollout"}, None))

    def test_exhausted_retries_return_a_marker_with_filename_attempts_and_traceback(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "activity.json"
            path.write_text("{}", encoding="utf-8")
            clock = Clock()

            def denied(self, *args, **kwargs):
                raise PermissionError(13, "Permission denied", str(self))

            with patch.object(Path, "read_text", denied):
                data, error = telemetry.read_optional(path, retries=5, sleep=clock.sleep)
            self.assertIsNone(data)
            self.assertEqual(error["type"], "PermissionError")
            self.assertEqual(error["attempts"], 5)
            self.assertEqual(error["errno"], 13)
            self.assertEqual(error["filename"], str(path))
            self.assertEqual(error["path"], str(path))
            self.assertIn("PermissionError", error["traceback"])
            self.assertAlmostEqual(clock.value, 4 * telemetry.DELAY)

    def test_nontransient_os_errors_are_not_retried(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "activity.json"
            path.write_text("{}", encoding="utf-8")
            sleeps = []

            def full_disk(self, *args, **kwargs):
                raise OSError(28, "No space left on device", str(self))

            with patch.object(Path, "read_text", full_disk):
                data, error = telemetry.read_optional(path, sleep=sleeps.append)
            self.assertIsNone(data)
            self.assertEqual(error["attempts"], 1)
            self.assertEqual(error["errno"], 28)
            self.assertEqual(sleeps, [])


class Views(unittest.TestCase):
    def test_a_failure_after_a_good_read_keeps_the_last_data_marked_stale(self):
        view = telemetry.ActivityView()
        self.assertEqual(view.update({"phase": "rollout"}, None, "t1"), {"phase": "rollout"})
        stale = view.update(None, {"type": "PermissionError"}, "t2")
        self.assertTrue(stale["stale"])
        self.assertEqual(stale["last_good_utc"], "t1")
        self.assertEqual(stale["read_error"]["type"], "PermissionError")
        self.assertEqual(stale["phase"], "rollout")
        self.assertEqual(view.update({"phase": "learning"}, None, "t3"), {"phase": "learning"})

    def test_a_failure_before_any_good_read_invents_nothing(self):
        view = telemetry.ActivityView()
        self.assertIsNone(view.update(None, {"type": "PermissionError"}, "t1"))

    def test_an_absent_file_clears_nothing_and_is_not_an_error(self):
        view = telemetry.ActivityView()
        view.update({"phase": "rollout"}, None, "t1")
        self.assertEqual(view.update(None, None, "t2"), {"phase": "rollout", "stale": True, "last_good_utc": "t1", "read_error": None})

    def test_log_is_bounded_and_counts_by_kind(self):
        log = telemetry.TelemetryLog(limit=3)
        for index in range(10):
            log.record("activity_read", {"type": "PermissionError", "traceback": "x" * 5000, "n": index})
        log.record("status_write", {"type": "PermissionError"})
        summary = log.summary()
        self.assertEqual(summary["counts"], {"activity_read": 10, "status_write": 1})
        self.assertEqual(len(summary["samples"]), 3)
        self.assertLessEqual(len(json.dumps(summary)), 6000)

    def test_safe_persist_swallows_only_os_errors_and_returns_context(self):
        calls = []

        def ok(path, value):
            calls.append(path)

        def denied(path, value):
            raise PermissionError(13, "Permission denied", str(path))

        def broken(path, value):
            raise TypeError("not serializable")

        self.assertIsNone(telemetry.safe_persist(ok, "a", {}))
        context = telemetry.safe_persist(denied, "b", {})
        self.assertEqual(context["type"], "PermissionError")
        self.assertEqual(context["filename"], "b")
        with self.assertRaises(TypeError):
            telemetry.safe_persist(broken, "c", {})


class ControllerUsesOptionalTelemetry(unittest.TestCase):
    def campaign(self, tmp):
        root = Path(tmp)
        (root / "batch").mkdir()
        run = root / "batch" / "learning-000"
        run.mkdir()
        campaign = nightly.Campaign.__new__(nightly.Campaign)
        campaign.root = root
        campaign.plan = {"deadline_epoch": 10**12, "stop_at": "later", "workers": 4}
        campaign.state = {"stage": "training", "stop_reason": None, "completed": [], "pending": {"index": 0, "run": str(run), "folder": str(root / "batch")}}
        campaign.last_status = float("-inf")
        campaign.last_console = float("-inf")
        return campaign

    def test_unreadable_activity_does_not_raise_and_is_reported(self):
        with tempfile.TemporaryDirectory() as tmp:
            campaign = self.campaign(tmp)
            activity = Path(tmp) / "batch" / "activity.json"
            activity.write_text(json.dumps({"phase": "rollout", "completed_episodes": 5, "total_episodes": 9}), encoding="utf-8")
            with patch.object(nightly.time, "sleep"):
                campaign.status(True)
            self.assertEqual(nightly.read(Path(tmp) / "status.json")["phase_activity"]["phase"], "rollout")
            real = Path.read_text

            def denied(self, *args, **kwargs):
                if self.name == "activity.json":
                    raise PermissionError(13, "Permission denied", str(self))
                return real(self, *args, **kwargs)

            with patch.object(Path, "read_text", denied), patch.object(nightly.time, "sleep"):
                campaign.status(True)
            status = nightly.read(Path(tmp) / "status.json")
            self.assertTrue(status["phase_activity"]["stale"])
            self.assertEqual(status["phase_activity"]["phase"], "rollout")
            self.assertEqual(status["telemetry"]["counts"]["activity_read"], 1)
            self.assertEqual(status["telemetry"]["samples"][0]["context"]["filename"], str(activity))

    def test_status_file_persistence_failure_is_recorded_not_raised(self):
        with tempfile.TemporaryDirectory() as tmp:
            campaign = self.campaign(tmp)

            real_persist = nightly.persist

            def failing(path, value):
                if Path(path).name == "status.json":
                    raise PermissionError(13, "Permission denied", str(path))
                return real_persist(path, value)

            with patch.object(nightly, "persist", failing):
                campaign.status(True)
                campaign.status(True)
            self.assertEqual(campaign.telemetry.summary()["counts"]["status_write"], 2)
            self.assertFalse((Path(tmp) / "status.json").exists())

    def test_authoritative_state_persistence_is_still_strict(self):
        with tempfile.TemporaryDirectory() as tmp:
            campaign = self.campaign(tmp)
            with patch.object(nightly, "persist", side_effect=PermissionError(13, "Permission denied")):
                with self.assertRaises(PermissionError):
                    campaign.save()

    def test_poll_callback_failures_do_not_kill_a_healthy_owned_child(self):
        with tempfile.TemporaryDirectory() as tmp:
            exe = Path(tmp) / "trainer"
            exe.write_bytes(b"fake")
            child = Child(polls_until_exit=4, code=0)
            clock = Clock()

            def failing(process, folder):
                raise PermissionError(13, "Permission denied", str(folder / "activity.json"))

            receipt = nightly.run_owned([str(exe)], Path(tmp) / "job", 1000, clock=clock, sleep=clock.sleep, popen=lambda *a, **k: child, attach=lambda p: None, on_poll=failing)
            self.assertFalse(child.terminated)
            self.assertEqual((receipt["status"], receipt["actual_exit_code"]), ("exited", 0))
            self.assertEqual(receipt["telemetry_errors"]["count"], 3)
            self.assertEqual(receipt["telemetry_errors"]["samples"][0]["type"], "PermissionError")
            self.assertEqual(nightly.read(Path(tmp) / "job/final-process.json"), receipt)

    def test_a_genuine_child_failure_is_still_a_failure(self):
        with tempfile.TemporaryDirectory() as tmp:
            exe = Path(tmp) / "trainer"
            exe.write_bytes(b"fake")
            child = Child(polls_until_exit=2, code=3)
            clock = Clock()
            receipt = nightly.run_owned([str(exe)], Path(tmp) / "job", 1000, clock=clock, sleep=clock.sleep, popen=lambda *a, **k: child, attach=lambda p: None, on_poll=lambda p, f: None)
            self.assertEqual(receipt["actual_exit_code"], 3)
            self.assertNotIn("telemetry_errors", receipt)

    def test_keyboard_interrupt_from_the_callback_still_stops_the_child(self):
        with tempfile.TemporaryDirectory() as tmp:
            exe = Path(tmp) / "trainer"
            exe.write_bytes(b"fake")
            child = Child(polls_until_exit=10)

            def interrupt(process, folder):
                raise KeyboardInterrupt()

            with self.assertRaises(KeyboardInterrupt):
                nightly.run_owned([str(exe)], Path(tmp) / "job", 1000, clock=lambda: 0, sleep=lambda s: None, popen=lambda *a, **k: child, attach=lambda p: None, on_poll=interrupt)
            self.assertTrue(child.terminated)
            self.assertEqual(nightly.read(Path(tmp) / "job/final-process.json")["status"], "controller_interrupted")

    def test_authoritative_runner_failures_still_terminate_with_error_context(self):
        with tempfile.TemporaryDirectory() as tmp:
            exe = Path(tmp) / "trainer"
            exe.write_bytes(b"fake")
            child = Child(polls_until_exit=10)

            def broken_attach(process):
                raise PermissionError(13, "Permission denied", "job-object")

            with self.assertRaises(PermissionError):
                nightly.run_owned([str(exe)], Path(tmp) / "job", 1000, clock=lambda: 0, sleep=lambda s: None, popen=lambda *a, **k: child, attach=broken_attach)
            receipt = nightly.read(Path(tmp) / "job/final-process.json")
            self.assertEqual(receipt["status"], "controller_error")
            self.assertFalse(receipt["controller_interrupted"])
            self.assertTrue(child.terminated)
            self.assertEqual(receipt["error"], repr(PermissionError(13, "Permission denied", "job-object")))
            self.assertEqual(receipt["error_context"]["filename"], "job-object")
            self.assertIn("broken_attach", receipt["error_context"]["traceback"])

    def test_campaign_run_records_error_context_for_authoritative_failures(self):
        with tempfile.TemporaryDirectory() as tmp:
            campaign = self.campaign(tmp)
            campaign.lock = Mock()
            campaign.verify = Mock(side_effect=ValueError("frozen input changed: x"))
            campaign.recover = Mock()
            campaign.state["pending"] = None
            self.assertEqual(campaign.run(), 1)
            self.assertEqual(campaign.state["stop_reason"], "controller_or_input_error")
            self.assertEqual(campaign.state["error"], repr(ValueError("frozen input changed: x")))
            self.assertEqual(campaign.state["error_context"]["type"], "ValueError")
            self.assertIn("verify", campaign.state["error_context"]["traceback"])

    def test_new_campaigns_freeze_the_telemetry_helper(self):
        self.assertTrue((TOOLS / "procedural_telemetry.py").exists())
        source = (TOOLS / "run-procedural-training.py").read_text(encoding="utf-8")
        self.assertIn("'procedural_telemetry.py'", source)


if __name__ == "__main__":
    unittest.main()
