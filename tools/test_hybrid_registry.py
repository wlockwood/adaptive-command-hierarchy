"""Filesystem contract tests for the common held-out candidate registry."""
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

from hybrid_registry import CandidateRegistry
import hybrid_registry


class AtomicWriteSharingTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.path = Path(self.tmp.name) / "registry.json"
        self.path.write_bytes(b"old valid registry")
        self.now = 0.0

    def sleep(self, seconds):
        self.now += seconds

    def windows_error(self, code):
        error = PermissionError("Windows denied replacement")
        error.winerror = code
        return error

    def test_transient_windows_errors_publish_the_same_complete_file(self):
        replace = os.replace
        for code in (5, 32, 33):
            with self.subTest(winerror=code):
                sources = []
                def blocked_once(source, destination):
                    sources.append(source)
                    self.assertEqual(Path(source).read_bytes(), b"new complete registry")
                    if len(sources) == 1:
                        raise self.windows_error(code)
                    replace(source, destination)
                with patch("hybrid_registry.os.replace", side_effect=blocked_once), \
                        patch("time.sleep", self.sleep), \
                        self.assertLogs("hybrid_registry", level="WARNING") as logs:
                    hybrid_registry._atomic_write(self.path, b"new complete registry")
                self.assertEqual(self.path.read_bytes(), b"new complete registry")
                self.assertEqual(len(sources), 2)
                self.assertEqual(sources[0], sources[1])
                self.assertIn(str(self.path), " ".join(logs.output))
                self.assertIn("recover", " ".join(logs.output).lower())

    def test_persistent_lock_is_bounded_and_keeps_disk_and_memory_unchanged(self):
        self.path.unlink()
        registry = CandidateRegistry(self.path.parent, ["a"])
        actor = self.path.parent / "actor.json"
        actor.write_bytes(b'{"actor": 1}')
        candidate = registry.publish("pipeline", 0, actor)
        before = registry.snapshot()
        disk = self.path.read_bytes()
        error = self.windows_error(5)
        with patch("hybrid_registry.os.replace", side_effect=error), \
                patch("time.monotonic", lambda: self.now), \
                patch("time.sleep", self.sleep), \
                self.assertLogs("hybrid_registry", level="WARNING") as logs:
            with self.assertRaises(PermissionError) as caught:
                registry.record(candidate["id"], "a", {"score": 1, "success": True, "native_ticks": 12})
        self.assertIs(caught.exception, error)
        self.assertGreaterEqual(self.now, 10)
        self.assertLessEqual(self.now, 10.01)
        self.assertEqual(registry.snapshot(), before)
        self.assertEqual(self.path.read_bytes(), disk)
        self.assertEqual(list(self.path.parent.glob(".registry.json.*")), [])
        self.assertIn("10.000", " ".join(logs.output))

    def test_other_errors_fail_immediately_without_retry(self):
        for error in (self.windows_error(112), PermissionError("POSIX permission denied"), OSError("I/O failure")):
            with self.subTest(error=error):
                with patch("hybrid_registry.os.replace", side_effect=error), patch("time.sleep") as sleep:
                    with self.assertRaises(OSError) as caught:
                        hybrid_registry._atomic_write(self.path, b"new")
                self.assertIs(caught.exception, error)
                sleep.assert_not_called()
                self.assertEqual(self.path.read_bytes(), b"old valid registry")

    @unittest.skipUnless(sys.platform == "win32", "Windows file sharing")
    def test_actual_other_process_reader_releases_lock_and_write_recovers(self):
        process = subprocess.Popen([sys.executable, "-B", "-c",
            "import sys; f=open(sys.argv[1],'rb'); print('locked',flush=True); sys.stdin.readline(); f.close()",
            str(self.path)], stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
        def release_reader(seconds):
            self.assertEqual(self.path.read_bytes(), b"old valid registry")
            process.stdin.write("release\n")
            process.stdin.flush()
            self.assertEqual(process.wait(timeout=5), 0)
        try:
            self.assertEqual(process.stdout.readline().strip(), "locked")
            with patch("time.sleep", release_reader), self.assertLogs("hybrid_registry", level="WARNING"):
                hybrid_registry._atomic_write(self.path, b"new complete registry")
            self.assertEqual(self.path.read_bytes(), b"new complete registry")
            self.assertEqual(process.wait(timeout=5), 0)
        finally:
            if process.poll() is None:
                process.kill()
            process.communicate(timeout=5)


class RegistryTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name)
        self.actor = self.root / "source.json"
        self.actor.write_bytes(b'{"actor": 1}')
        self.registry = CandidateRegistry(self.root / "experiment", ["a", "b"])

    def publish(self, branch="pipeline", version=0):
        return self.registry.publish(branch, version, self.actor)

    def result(self, score=1):
        return {"score": score, "success": True, "native_ticks": 12}

    def test_publish_copies_bytes_and_reload_binds_panel(self):
        checkpoint = self.root / "checkpoint.json"
        checkpoint.write_bytes(b'{"optimizer": 1}')
        candidate = self.registry.publish("pipeline", 0, self.actor, checkpoint)
        self.assertEqual(Path(candidate["actor"]).read_bytes(), self.actor.read_bytes())
        self.assertEqual(candidate["actor_sha256"], hashlib.sha256(self.actor.read_bytes()).hexdigest())
        self.assertEqual(candidate["checkpoint_sha256"], hashlib.sha256(checkpoint.read_bytes()).hexdigest())
        self.assertEqual(CandidateRegistry(self.root / "experiment", ["a", "b"]).snapshot(), self.registry.snapshot())
        with self.assertRaises(ValueError):
            CandidateRegistry(self.root / "experiment", ["b", "a"])

    def test_idempotent_publication_and_conflicting_actor(self):
        candidate = self.publish()
        self.assertEqual(self.publish(), candidate)
        self.actor.write_bytes(b'{"actor": 2}')
        with self.assertRaises(ValueError):
            self.publish()
        self.assertEqual(len(self.registry.pending()), 1)
        candidate["branch"] = "mutated"
        self.assertEqual(self.registry.pending()[0]["branch"], "pipeline")

    def test_partial_panel_is_never_ranked_and_duplicate_is_idempotent(self):
        candidate = self.publish()
        self.registry.record(candidate["id"], "a", self.result(4))
        self.assertEqual(self.registry.ranked(), [])
        self.assertEqual(self.registry.pending()[0]["status"], "evaluating")
        self.registry.record(candidate["id"], "a", self.result(4))
        with self.assertRaises(ValueError):
            self.registry.record(candidate["id"], "a", self.result(5))
        self.registry.record(candidate["id"], "b", self.result(2))
        self.assertEqual(self.registry.ranked()[0]["mean_score"], 3)
        self.assertEqual(self.registry.pending(), [])

    def test_ranking_score_descending_ties_stable(self):
        first = self.publish("batch", 0)
        second = self.publish("pipeline", 0)
        third = self.publish("pipeline", 1)
        for candidate, score in [(first, 3), (second, 3), (third, 8)]:
            for case in ["a", "b"]:
                self.registry.record(candidate["id"], case, self.result(score))
        self.assertEqual([c["id"] for c in self.registry.ranked()], [third["id"], first["id"], second["id"]])

    def test_supersession_preserves_partial_and_other_branch(self):
        partial = self.publish(version=0)
        self.registry.record(partial["id"], "a", self.result())
        older = self.publish(version=1)
        newest = self.publish(version=2)
        batch = self.publish("batch", 0)
        self.registry.supersede_unstarted("pipeline", keep=1)
        self.assertEqual({c["id"] for c in self.registry.pending()}, {partial["id"], newest["id"], batch["id"]})
        self.assertEqual(self.registry.snapshot()["candidates"][older["id"]]["status"], "superseded")
        with self.assertRaises(ValueError):
            self.registry.record(older["id"], "a", self.result())

    def test_bad_result_does_not_modify_memory_or_disk(self):
        candidate = self.publish()
        before = self.registry.snapshot()
        persisted = (self.root / "experiment/registry.json").read_bytes()
        bad = [self.result(float("nan")), self.result(float("inf")), {"score": 2, "success": 1, "native_ticks": 1}, {"score": 2, "success": True, "native_ticks": -1}, {"score": True, "success": True, "native_ticks": 1}]
        for result in bad:
            with self.assertRaises(ValueError):
                self.registry.record(candidate["id"], "a", result)
        with self.assertRaises(ValueError):
            self.registry.record(candidate["id"], "unknown", self.result())
        self.assertEqual(self.registry.snapshot(), before)
        self.assertEqual((self.root / "experiment/registry.json").read_bytes(), persisted)

    def test_modified_actor_rejected_for_record_rank_and_resume(self):
        candidate = self.publish()
        Path(candidate["actor"]).write_bytes(b"changed")
        for operation in [lambda: self.registry.record(candidate["id"], "a", self.result()), self.registry.ranked, lambda: CandidateRegistry(self.root / "experiment", ["a", "b"])]:
            with self.assertRaises(ValueError):
                operation()

    def test_atomic_replace_failure_keeps_old_state_and_retry_works(self):
        candidate = self.publish()
        before = self.registry.snapshot()
        with patch("hybrid_registry.os.replace", side_effect=OSError("interrupted")):
            with self.assertRaises(OSError):
                self.registry.record(candidate["id"], "a", self.result())
        self.assertEqual(self.registry.snapshot(), before)
        self.assertEqual(CandidateRegistry(self.root / "experiment", ["a", "b"]).snapshot(), before)
        self.registry.record(candidate["id"], "a", self.result())

    def test_corrupt_resume_rejected_without_rewriting(self):
        candidate = self.publish()
        path = self.root / "experiment/registry.json"
        state = self.registry.snapshot()
        state["candidates"][candidate["id"]]["results"] = {"unknown": self.result()}
        path.write_text(json.dumps(state), encoding="utf-8")
        before = path.read_bytes()
        with self.assertRaises(ValueError):
            CandidateRegistry(self.root / "experiment", ["a", "b"])
        self.assertEqual(path.read_bytes(), before)

    def test_invalid_panel_and_candidate_identity(self):
        for panel in [[], ["a", "a"], [""], [1], "a"]:
            with self.assertRaises(ValueError):
                CandidateRegistry(self.root / "bad", panel)
        for branch, version in [("", 0), ("batch", -1), ("batch", True)]:
            with self.assertRaises(ValueError):
                self.publish(branch, version)

    def test_failed_publication_reconciles_identical_orphan_files(self):
        original = __import__("hybrid_registry").os.replace
        def fail_registry(source, destination):
            if Path(destination).name == "registry.json":
                raise OSError("interrupted before registry commit")
            original(source, destination)
        with patch("hybrid_registry.os.replace", side_effect=fail_registry):
            with self.assertRaises(OSError):
                self.publish()
        self.assertEqual(self.registry.pending(), [])
        resumed = CandidateRegistry(self.root / "experiment", ["a", "b"])
        candidate = resumed.publish("pipeline", 0, self.actor)
        self.assertEqual(len(resumed.pending()), 1)
        self.assertEqual(Path(candidate["actor"]).read_bytes(), self.actor.read_bytes())

    def test_resume_rejects_status_score_and_hash_corruption(self):
        candidate = self.publish()
        baseline = self.registry.snapshot()
        path = self.root / "experiment/registry.json"
        mutations = [("status", "qualified"), ("mean_score", 99), ("actor_sha256", "0" * 64), ("checkpoint_sha256", "0" * 64)]
        for field, value in mutations:
            with self.subTest(field=field):
                state = json.loads(json.dumps(baseline))
                state["candidates"][candidate["id"]][field] = value
                path.write_text(json.dumps(state), encoding="utf-8")
                with self.assertRaises(ValueError):
                    CandidateRegistry(self.root / "experiment", ["a", "b"])

    def test_result_extras_must_be_finite_json(self):
        candidate = self.publish()
        bad = self.result()
        bad["evidence"] = [float("nan")]
        with self.assertRaises(ValueError):
            self.registry.record(candidate["id"], "a", bad)

    def test_large_finite_scores_have_finite_mean(self):
        candidate = self.publish()
        for case in ["a", "b"]:
            self.registry.record(candidate["id"], case, self.result(1.7e308))
        self.assertEqual(self.registry.ranked()[0]["mean_score"], 1.7e308)

    def test_started_zero_result_candidate_survives_supersession_and_restart(self):
        active = self.publish(version=0)
        self.registry.start_evaluation(active["id"])
        self.registry.start_evaluation(active["id"])
        resumed = CandidateRegistry(self.root / "experiment", ["a", "b"])
        self.assertEqual(resumed.pending()[0]["status"], "evaluating")
        resumed.publish("pipeline", 1, self.actor)
        resumed.supersede_unstarted("pipeline", keep=0)
        self.assertEqual([c["id"] for c in resumed.pending()], [active["id"]])
        for case in ["a", "b"]:
            resumed.record(active["id"], case, self.result())
        self.assertEqual(resumed.start_evaluation(active["id"])["status"], "qualified")
        superseded = [c for c in resumed.snapshot()["candidates"].values() if c["status"] == "superseded"][0]
        with self.assertRaises(ValueError):
            resumed.start_evaluation(superseded["id"])

    def test_start_evaluation_failure_preserves_pending_state(self):
        candidate = self.publish()
        with patch("hybrid_registry.os.replace", side_effect=OSError("interrupted")):
            with self.assertRaises(OSError):
                self.registry.start_evaluation(candidate["id"])
        self.assertEqual(self.registry.pending()[0]["status"], "pending")
        with self.assertRaises(ValueError):
            self.registry.start_evaluation("unknown")

    def test_failed_evaluation_is_terminal_and_late_results_are_audited(self):
        candidate = self.publish()
        self.registry.start_evaluation(candidate["id"])
        self.registry.fail_evaluation(candidate["id"], "a", "two native failures")
        self.registry.fail_evaluation(candidate["id"], "a", "two native failures")
        self.registry.record(candidate["id"], "b", self.result(9))
        self.registry.record(candidate["id"], "a", self.result(10))
        resumed = CandidateRegistry(self.root / "experiment", ["a", "b"])
        failed = resumed.snapshot()["candidates"][candidate["id"]]
        self.assertEqual(failed["status"], "failed")
        self.assertEqual(failed["failures"], {"a": "two native failures"})
        self.assertEqual(len(failed["results"]), 2)
        self.assertNotIn("mean_score", failed)
        self.assertEqual(resumed.pending(), [])
        self.assertEqual(resumed.ranked(), [])
        with self.assertRaises(ValueError):
            resumed.start_evaluation(candidate["id"])
        with self.assertRaises(ValueError):
            resumed.fail_evaluation(candidate["id"], "unknown", "bad")

    def test_failure_commit_is_atomic_and_reload_requires_failure_evidence(self):
        candidate = self.publish()
        with patch("hybrid_registry.os.replace", side_effect=OSError("interrupted")):
            with self.assertRaises(OSError):
                self.registry.fail_evaluation(candidate["id"], "a", "native failure")
        self.assertEqual(self.registry.pending()[0]["status"], "pending")
        state = self.registry.snapshot()
        state["candidates"][candidate["id"]]["status"] = "failed"
        (self.root / "experiment/registry.json").write_text(json.dumps(state), encoding="utf-8")
        with self.assertRaises(ValueError):
            CandidateRegistry(self.root / "experiment", ["a", "b"])


if __name__ == "__main__":
    unittest.main()
