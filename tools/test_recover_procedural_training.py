"""ACH-1101: audited recovery of a campaign stopped by a controller error.

A synthetic campaign is prepared with the real `prepare()`, then put into the
state observed in the incident (batch pending, a `controller_error` receipt, no
checkpoint for the pending batch). Nothing here touches a real campaign, runs a
trainer or restarts anything."""
import contextlib
import hashlib
import importlib.util
import io
import json
from pathlib import Path
import shutil
import tempfile
import unittest
from unittest.mock import Mock, patch

TOOLS = Path(__file__).resolve().parent


def load(name, file):
    spec = importlib.util.spec_from_file_location(name, TOOLS / file)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


nightly = load("nightly_for_recovery", "run-procedural-training.py")
recovery = load("recovery_under_test", "recover-procedural-training.py")

PID = 4242
CREATION = 134374355018645498
RECEIPT = {"status": "controller_error", "controller_interrupted": False, "actual_exit_code": 1,
           "error": "PermissionError(13, 'Permission denied')", "deadline_reached": False,
           "finished_utc": "2026-10-25T21:00:43.392253+00:00"}


def sha(path):
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


def tree_digest(root):
    return {str(p.relative_to(root)): (sha(p), p.stat().st_mtime_ns) for p in sorted(Path(root).rglob("*")) if p.is_file()}


def gone(pid):
    return False, None


def no_trainers():
    return []


class Fixture(unittest.TestCase):
    def build(self, tmp):
        from test_prepare_procedural_battles import fixtures
        base = Path(tmp)
        catalog, pools, _, _ = fixtures(base)
        trainer = base / "trainer.exe"
        trainer.write_bytes(b"preparation-only fake executable")
        policy = base / "source.json"
        nightly.persist(policy, {})

        def upgrade(command, **kwargs):
            nightly.persist(Path(command[-1]), {"feature_schema": "ach-platoon-features-v3", "hidden": 8})
            return Mock(returncode=0, stdout="", stderr="")

        with patch.object(nightly.subprocess, "run", side_effect=upgrade):
            root = nightly.prepare(base / "campaign", trainer=trainer, catalog=catalog, pools=pools, initial_policy=policy,
                                   sampling={}, stop_at="2099-01-01T07:00:00-08:00", workers=2, seed=7, iterations=1)
        batches = root / "batches"
        actor = {"feature_schema": "ach-platoon-features-v3", "weights": [1, 2, 3]}
        run0 = batches / "batch-000000" / "learning-000"
        run0.mkdir(parents=True)
        nightly.persist(run0 / "checkpoint.json", {"completed_iterations": 1, "completed_episodes": 8, "native_ticks": 900, "actor": actor,
                                                   "critic": actor, "best_actor": actor, "actor_optimizer": {"step": 11}, "critic_optimizer": {"step": 12},
                                                   "best_iteration": 1, "best_development_score": 2.0})
        record = {"index": 0, "seed": 1, "run": str(run0), "iterations": 1, "episodes": 8, "native_ticks": 900, "actor_optimizer_step": 11,
                  "critic_optimizer_step": 12, "raw_actor_sha256": hashlib.sha256(json.dumps(actor, sort_keys=True).encode()).hexdigest(),
                  "best_iteration": 1, "best_development_score": 2.0, "actual_exit_code": 0, "exit_status": "exited", "completed_utc": "2026-10-25T19:00:00+00:00",
                  "deadline_reached": False, "controller_interrupted": False}
        folder = batches / "batch-000001"
        job = folder / "job-000"
        job.mkdir(parents=True)
        for name, value in (("initial-policy.json", actor), ("training.json", {"seed": 19})):
            nightly.persist(folder / name, value)
        nightly.persist(folder / "activity.json", {"phase": "rollout", "completed_episodes": 134, "total_episodes": 224})
        nightly.persist(job / "final-process.json", RECEIPT)
        nightly.persist(job / "start-process.json", {"pid": PID, "expected_image": str(trainer), "creation_filetime": CREATION, "started_utc": "2026-10-25T20:58:21+00:00"})
        nightly.persist(job / "prelaunch.json", {"command": [str(trainer)], "executable_sha256": sha(trainer)})
        (job / "child.stdout.log").write_bytes(b"")
        (job / "child.stderr.log").write_bytes(b"")
        bindings = {str(p.resolve()): sha(p) for p in (folder / "initial-policy.json", folder / "training.json")}
        state = nightly.read(root / "state.json")
        state.update(stage="stopped", stop_reason="controller_or_input_error", next_batch=1, completed=[record], error="PermissionError(13, 'Permission denied')",
                     pending={"index": 1, "seed": 99, "folder": str(folder), "run": str(folder / "learning-000"), "attempt": 0, "config": str(folder / "training.json"),
                              "source_run": str(run0), "bindings": bindings, "target_iterations": 1, "job": str(job)})
        nightly.persist(root / "state.json", state)
        nightly.persist(root / "latest-learner-policy.json", actor)
        return root

    def report(self, root, **overrides):
        options = dict(process_state=gone, image_scan=no_trainers, now=lambda: 1.0)
        options.update(overrides)
        return recovery.preflight(root, **options)

    def failed(self, report):
        return {check["name"] for check in report["checks"] if not check["ok"]}


class Preflight(Fixture):
    def test_a_healthy_incident_state_passes_every_check_and_yields_an_acknowledgment(self):
        with tempfile.TemporaryDirectory() as tmp:
            report = self.report(self.build(tmp))
            self.assertTrue(report["ok"], report["checks"])
            self.assertEqual({c["name"] for c in report["checks"]}, {"plan_binding", "frozen_files", "frozen_controller", "state_shape", "lineage",
                                                                    "pending_bindings", "failed_attempt", "attempt_isolation", "child_gone", "trainer_images", "deadline", "limits"})
            self.assertRegex(report["acknowledgment"], r"^[0-9a-f]{24}$")
            evidence = report["evidence"]
            self.assertEqual(evidence["pending_batch"], 1)
            self.assertEqual(evidence["pid"], PID)
            self.assertEqual(evidence["last_completed"]["index"], 0)

    def test_preflight_is_read_only(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = self.build(tmp)
            before = tree_digest(root)
            self.report(root)
            self.assertEqual(tree_digest(root), before)

    def test_acknowledgment_is_stable_and_changes_with_any_bound_evidence(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = self.build(tmp)
            first = self.report(root)["acknowledgment"]
            self.assertEqual(first, self.report(root)["acknowledgment"])
            receipt = Path(nightly.read(root / "state.json")["pending"]["job"]) / "final-process.json"
            original = receipt.read_bytes()
            receipt.write_bytes(original + b" ")
            self.assertNotEqual(first, self.report(root)["acknowledgment"])

    def test_a_live_matching_or_unknown_child_is_refused_but_a_reused_pid_is_not(self):
        cases = [((True, CREATION), True), ((True, None), True), ((True, CREATION + 5), False)]
        for observed, refused in cases:
            with self.subTest(observed=observed), tempfile.TemporaryDirectory() as tmp:
                report = self.report(self.build(tmp), process_state=lambda pid, observed=observed: observed)
                self.assertEqual("child_gone" in self.failed(report), refused)
                self.assertEqual(report["ok"], not refused)

    def test_an_inaccessible_process_query_is_not_proof_of_absence(self):
        def inaccessible(pid):
            raise OSError(5, "Access is denied")

        with tempfile.TemporaryDirectory() as tmp:
            report = self.report(self.build(tmp), process_state=inaccessible)
            self.assertIn("child_gone", self.failed(report))

    def test_any_running_process_of_the_frozen_trainer_image_is_refused(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = self.build(tmp)
            image = nightly.read(root / "plan.json")["trainer"]
            report = self.report(root, image_scan=lambda: [(777, image.upper())])
            self.assertIn("trainer_images", self.failed(report))
            report = self.report(root, image_scan=lambda: [(778, "C:/other/ach-train.exe")])
            self.assertNotIn("trainer_images", self.failed(report))

            def broken():
                raise OSError("enumeration failed")

            self.assertIn("trainer_images", self.failed(self.report(root, image_scan=broken)))

    def test_changed_frozen_plan_or_binding_inputs_are_refused(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = self.build(tmp)
            plan = nightly.read(root / "plan.json")
            Path(plan["catalog"]).write_bytes(Path(plan["catalog"]).read_bytes() + b" ")
            self.assertIn("frozen_files", self.failed(self.report(root)))
        with tempfile.TemporaryDirectory() as tmp:
            root = self.build(tmp)
            plan = nightly.read(root / "plan.json")
            plan["workers"] = 3
            nightly.persist(root / "plan.json", plan)
            self.assertIn("plan_binding", self.failed(self.report(root)))
        with tempfile.TemporaryDirectory() as tmp:
            root = self.build(tmp)
            pending = nightly.read(root / "state.json")["pending"]
            Path(pending["config"]).write_bytes(b"changed")
            self.assertIn("pending_bindings", self.failed(self.report(root)))
        with tempfile.TemporaryDirectory() as tmp:
            root = self.build(tmp)
            controller = Path(nightly.read(root / "plan.json")["scripts"]["run-procedural-training.py"])
            controller.write_bytes(controller.read_bytes() + b"\n")
            self.assertTrue({"frozen_files", "frozen_controller"} & self.failed(self.report(root)))

    def test_deadline_must_still_be_in_the_future_and_match_the_approved_cutoff(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = self.build(tmp)
            deadline = nightly.read(root / "plan.json")["deadline_epoch"]
            self.assertIn("deadline", self.failed(self.report(root, now=lambda: deadline + 1)))
            self.assertIn("deadline", self.failed(self.report(root, expect_stop_at="2099-01-01T08:00:00-08:00")))
            self.assertNotIn("deadline", self.failed(self.report(root, expect_stop_at="2099-01-01T07:00:00-08:00")))

    def test_only_the_controller_error_incident_shape_is_accepted(self):
        mutations = {
            "interrupted receipt": lambda root, s, r: nightly.persist(Path(s["pending"]["job"]) / "final-process.json", dict(RECEIPT, status="controller_interrupted", controller_interrupted=True)),
            "child failure receipt": lambda root, s, r: nightly.persist(Path(s["pending"]["job"]) / "final-process.json", {"status": "exited", "actual_exit_code": 7, "deadline_reached": False}),
            "missing receipt": lambda root, s, r: (Path(s["pending"]["job"]) / "final-process.json").unlink(),
            "running stage": lambda root, s, r: (s.update(stage="training"), nightly.persist(root / "state.json", s)),
            "other stop reason": lambda root, s, r: (s.update(stop_reason="child_failure"), nightly.persist(root / "state.json", s)),
            "no pending": lambda root, s, r: (s.update(pending=None), nightly.persist(root / "state.json", s)),
        }
        for label, mutate in mutations.items():
            with self.subTest(label), tempfile.TemporaryDirectory() as tmp:
                root = self.build(tmp)
                mutate(root, nightly.read(root / "state.json"), None)
                report = self.report(root)
                self.assertFalse(report["ok"], label)
                self.assertIsNone(report["acknowledgment"])

    def test_an_existing_checkpoint_or_later_attempt_is_ambiguous_lineage(self):
        for label, make in {
            "checkpoint in the failed run": lambda p: (Path(p["run"]).mkdir(parents=True), nightly.persist(Path(p["run"]) / "checkpoint.json", {"completed_iterations": 0})),
            "next learning dir": lambda p: (Path(p["folder"]) / "learning-001").mkdir(),
            "next job dir": lambda p: (Path(p["folder"]) / "job-001").mkdir(),
            "prior evidence dir": lambda p: (Path(p["folder"]) / "attempt-000-evidence").mkdir(),
        }.items():
            with self.subTest(label), tempfile.TemporaryDirectory() as tmp:
                root = self.build(tmp)
                make(nightly.read(root / "state.json")["pending"])
                self.assertIn("attempt_isolation", self.failed(self.report(root)), label)

    def test_lineage_breaks_are_refused(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = self.build(tmp)
            state = nightly.read(root / "state.json")
            state["completed"][0]["raw_actor_sha256"] = "0" * 64
            nightly.persist(root / "state.json", state)
            self.assertIn("lineage", self.failed(self.report(root)))
        with tempfile.TemporaryDirectory() as tmp:
            root = self.build(tmp)
            state = nightly.read(root / "state.json")
            state["pending"]["source_run"] = str(Path(state["pending"]["source_run"]).parent / "elsewhere")
            nightly.persist(root / "state.json", state)
            self.assertIn("lineage", self.failed(self.report(root)))
        with tempfile.TemporaryDirectory() as tmp:
            root = self.build(tmp)
            state = nightly.read(root / "state.json")
            state["completed"][0]["index"] = 5
            nightly.persist(root / "state.json", state)
            self.assertIn("lineage", self.failed(self.report(root)))
        with tempfile.TemporaryDirectory() as tmp:
            root = self.build(tmp)
            state = nightly.read(root / "state.json")
            checkpoint = Path(state["completed"][0]["run"]) / "checkpoint.json"
            data = nightly.read(checkpoint)
            data["actor_optimizer"]["step"] = 999
            nightly.persist(checkpoint, data)
            self.assertIn("lineage", self.failed(self.report(root)))


class Execution(Fixture):
    def execute(self, root, acknowledgment=None, **overrides):
        options = dict(process_state=gone, image_scan=no_trainers, now=lambda: 1.0, runner=lambda campaign: 0)
        options.update(overrides)
        token = acknowledgment if acknowledgment is not None else self.report(root)["acknowledgment"]
        return recovery.execute_recovery(root, token, **options)

    def test_a_wrong_or_stale_acknowledgment_refuses_without_any_change(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = self.build(tmp)
            before = tree_digest(root)
            for token in ("0" * 24, "", "not-a-token"):
                with self.assertRaises(recovery.RecoveryRefused):
                    self.execute(root, token)
            self.assertEqual(tree_digest(root), before)

    def test_a_failing_preflight_refuses_even_with_a_correct_looking_token(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = self.build(tmp)
            token = self.report(root)["acknowledgment"]
            before = tree_digest(root)
            with self.assertRaises(recovery.RecoveryRefused) as raised:
                self.execute(root, token, process_state=lambda pid: (True, CREATION))
            self.assertIn("child_gone", {c["name"] for c in raised.exception.report["checks"] if not c["ok"]})
            self.assertEqual(tree_digest(root), before)

    def test_recovery_preserves_the_original_attempt_and_prepares_a_new_one(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = self.build(tmp)
            state_before = nightly.read(root / "state.json")
            pending = state_before["pending"]
            job = Path(pending["job"])
            receipt_bytes = (job / "final-process.json").read_bytes()
            plan_bytes = (root / "plan.json").read_bytes()
            frozen_before = {p: sha(p) for p in nightly.read(root / "plan.json")["frozen_sha256"]}
            seen = {}

            def runner(campaign):
                seen["state"] = json.loads(json.dumps(campaign.state))
                seen["locked"] = True
                with self.assertRaises(ValueError):
                    nightly.OutputLock(root)
                return 0

            self.assertEqual(self.execute(root, runner=runner), 0)
            state = nightly.read(root / "state.json")
            new = state["pending"]
            self.assertEqual(state["stage"], "ready")
            self.assertIsNone(state["stop_reason"])
            self.assertEqual((new["attempt"], new["run"], new["job"]), (1, str(Path(pending["folder"]) / "learning-001"), None))
            for key in ("index", "seed", "folder", "config", "source_run", "bindings", "target_iterations"):
                self.assertEqual(new[key], pending[key], key)
            self.assertEqual(state["completed"], state_before["completed"])
            self.assertEqual(state["next_batch"], state_before["next_batch"])
            self.assertEqual(len(state["recoveries"]), 1)
            record = state["recoveries"][0]
            self.assertEqual(record["kind"], "audited_controller_error_recovery")
            self.assertEqual(record["batch"], 1)
            self.assertEqual(record["job"], str(job))
            self.assertEqual(record["receipt"], RECEIPT)
            self.assertEqual(record["receipt_sha256"], hashlib.sha256(receipt_bytes).hexdigest())
            self.assertEqual(record["prior_error"], "PermissionError(13, 'Permission denied')")
            self.assertEqual(record["recovery_driver_sha256"], sha(TOOLS / "recover-procedural-training.py"))
            self.assertEqual(record["telemetry_sha256"], sha(TOOLS / "procedural_telemetry.py"))
            self.assertEqual(record["frozen_controller_sha256"], sha(nightly.read(root / "plan.json")["scripts"]["run-procedural-training.py"]))
            self.assertTrue(record["behavior_changes"])
            self.assertEqual(record["process_check"], {"pid": PID, "creation_filetime": CREATION, "alive": False, "observed_identity": None})
            self.assertEqual((job / "final-process.json").read_bytes(), receipt_bytes)
            self.assertEqual((root / "plan.json").read_bytes(), plan_bytes)
            self.assertEqual({p: sha(p) for p in frozen_before}, frozen_before)
            evidence = Path(record["evidence_copy"])
            self.assertEqual(evidence.name, "attempt-000-evidence")
            manifest = nightly.read(evidence / "manifest.json")
            for name in ("final-process.json", "start-process.json", "prelaunch.json", "activity.json", "state-before-recovery.json"):
                self.assertEqual(sha(evidence / name), manifest["files"][name], name)
            self.assertEqual((evidence / "final-process.json").read_bytes(), receipt_bytes)
            self.assertEqual(nightly.read(evidence / "state-before-recovery.json"), state_before)
            self.assertTrue(seen["locked"])
            self.assertEqual(seen["state"]["pending"]["run"], new["run"])

    def test_the_same_incident_cannot_be_recovered_twice(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = self.build(tmp)
            token = self.report(root)["acknowledgment"]
            self.execute(root, token)
            with self.assertRaises(recovery.RecoveryRefused):
                self.execute(root, token)

    def test_a_held_controller_lock_blocks_recovery(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = self.build(tmp)
            token = self.report(root)["acknowledgment"]
            held = nightly.OutputLock(root)
            try:
                before = nightly.read(root / "state.json")
                with self.assertRaises((ValueError, recovery.RecoveryRefused)):
                    self.execute(root, token)
                self.assertEqual(nightly.read(root / "state.json"), before)
            finally:
                held.close()

    def test_evidence_directory_collision_refuses_before_mutating_state(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = self.build(tmp)
            token = self.report(root)["acknowledgment"]
            evidence = Path(nightly.read(root / "state.json")["pending"]["folder"]) / "attempt-000-evidence"
            evidence.mkdir()
            before = nightly.read(root / "state.json")
            with self.assertRaises(recovery.RecoveryRefused):
                self.execute(root, token)
            self.assertEqual(nightly.read(root / "state.json"), before)


class RecoveredCampaign(Fixture):
    def test_legacy_callback_guard_survives_a_failed_telemetry_log(self):
        # The incident's frozen controller propagates callbacks. Preparing a new
        # fixture freezes the repaired controller, whose own guard hides this bug.
        from types import SimpleNamespace

        for failure_site in ("open", "write"):
            with self.subTest(failure_site=failure_site):
                observed = []

                def legacy_run_owned(command, folder, deadline, **kwargs):
                    kwargs["on_poll"](object(), folder)
                    observed.append("healthy child continued")
                    return {"status": "exited", "actual_exit_code": 0}

                frozen = SimpleNamespace(run_owned=legacy_run_owned)
                recovery.install_run_owned_guard(frozen)
                log_error = PermissionError(13, "Permission denied", "telemetry-errors.jsonl")
                stream = Mock()
                stream.__enter__ = Mock(return_value=stream)
                stream.__exit__ = Mock(return_value=False)
                stream.write.side_effect = log_error
                options = {"side_effect": log_error} if failure_site == "open" else {"return_value": stream}
                with patch.object(Path, "open", **options):
                    receipt = frozen.run_owned(["not-launched"], Path("unused-job"), 1,
                                               on_poll=Mock(side_effect=PermissionError(13, "optional activity unavailable")))
                self.assertEqual(observed, ["healthy child continued"])
                self.assertEqual(receipt, {"status": "exited", "actual_exit_code": 0})
                counts = frozen.run_owned.telemetry_errors.summary()["counts"]
                self.assertEqual(counts, {"on_poll": 1, "telemetry_log_write": 1})

    def test_legacy_callback_guard_survives_failing_diagnostic_helpers(self):
        from types import SimpleNamespace

        for helper in ("context", "record"):
            with self.subTest(helper=helper):
                def legacy_run_owned(command, folder, deadline, **kwargs):
                    kwargs["on_poll"](object(), folder)
                    return "healthy child continued"

                frozen = SimpleNamespace(run_owned=legacy_run_owned)
                recovery.install_run_owned_guard(frozen)
                target, attribute = ((recovery.telemetry, "error_context") if helper == "context"
                                     else (frozen.run_owned.telemetry_errors, "record"))
                with patch.object(target, attribute, side_effect=RuntimeError("diagnostic unavailable")):
                    result = frozen.run_owned(["not-launched"], Path("unused-job"), 1,
                                              on_poll=Mock(side_effect=PermissionError(13, "optional activity unavailable")))
                self.assertEqual(result, "healthy child continued")

    def make(self, root):
        frozen = recovery.load_frozen(root)
        campaign = recovery.recovered_campaign(frozen)(root)
        return frozen, campaign

    def test_recovered_status_tolerates_unreadable_activity_and_status_writes(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = self.build(tmp)
            frozen, campaign = self.make(root)
            try:
                folder = Path(campaign.state["pending"]["folder"])
                import os
                os.utime(folder / "activity.json", None)  # as if written by the running attempt
                real_read = Path.read_text

                def denied(self, *args, **kwargs):
                    if self.name == "activity.json":
                        raise PermissionError(13, "Permission denied", str(self))
                    return real_read(self, *args, **kwargs)

                with patch.object(Path, "read_text", denied), patch.object(recovery.telemetry.time, "sleep"):
                    campaign.status(True)
                status = nightly.read(root / "status.json")
                self.assertTrue(status["phase_activity"]["stale"] if status["phase_activity"] else True)
                self.assertEqual(status["telemetry"]["counts"]["activity_read"], 1)
                real_persist = frozen.persist

                def failing(path, value):
                    if Path(path).name == "status.json":
                        raise PermissionError(13, "Permission denied", str(path))
                    return real_persist(path, value)

                with patch.object(frozen, "persist", failing):
                    campaign.status(True)
                self.assertGreaterEqual(campaign.telemetry.summary()["counts"]["status_write"], 1)
                with patch.object(frozen, "persist", side_effect=PermissionError(13, "Permission denied")):
                    with self.assertRaises(PermissionError):
                        campaign.save()
                self.assertTrue(folder.exists())
            finally:
                campaign.lock.close()

    def test_run_owned_wrapper_keeps_a_healthy_child_alive_and_logs_callback_failures(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = self.build(tmp)
            frozen, campaign = self.make(root)
            try:
                recovery.install_run_owned_guard(frozen)
                exe = Path(tmp) / "trainer"
                exe.write_bytes(b"fake")

                class Child:
                    pid = 5
                    polls = 0
                    terminated = False

                    def poll(self):
                        self.polls += 1
                        return 0 if self.polls > 3 else None

                    def terminate(self):
                        self.terminated = True

                    def wait(self, timeout=None):
                        return 0

                child = Child()

                def failing(process, folder):
                    raise PermissionError(13, "Permission denied", str(folder))

                job = Path(tmp) / "job"
                receipt = frozen.run_owned([str(exe)], job, 10**9, clock=lambda: 0, sleep=lambda s: None, popen=lambda *a, **k: child, attach=lambda p: None, on_poll=failing)
                self.assertEqual((receipt["status"], receipt["actual_exit_code"]), ("exited", 0))
                self.assertFalse(child.terminated)
                lines = [json.loads(line) for line in (job / "telemetry-errors.jsonl").read_text().splitlines()]
                self.assertEqual(len(lines), 2)
                self.assertEqual(lines[0]["context"]["type"], "PermissionError")
            finally:
                campaign.lock.close()

    def test_run_owned_wrapper_records_context_for_genuine_failures_and_still_raises(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = self.build(tmp)
            frozen, campaign = self.make(root)
            try:
                recovery.install_run_owned_guard(frozen)
                exe = Path(tmp) / "trainer"
                exe.write_bytes(b"fake")

                class Child:
                    pid = 5

                    def poll(self):
                        return None

                    def terminate(self):
                        pass

                    def wait(self, timeout=None):
                        return 1

                def broken(process):
                    raise PermissionError(13, "Permission denied", "job-object")

                job = Path(tmp) / "job"
                with self.assertRaises(PermissionError):
                    frozen.run_owned([str(exe)], job, 10**9, clock=lambda: 0, sleep=lambda s: None, popen=lambda *a, **k: Child(), attach=broken)
                context = json.loads((job / "error-context.json").read_text())
                self.assertEqual(context["filename"], "job-object")
                self.assertIn("broken", context["traceback"])
                self.assertEqual(json.loads((job / "final-process.json").read_text())["status"], "controller_error")
            finally:
                campaign.lock.close()

    def test_activity_from_before_the_current_attempt_is_not_reported_as_live(self):
        import os
        with tempfile.TemporaryDirectory() as tmp:
            root = self.build(tmp)
            frozen, campaign = self.make(root)
            try:
                pending = campaign.state["pending"]
                folder = Path(pending["folder"])
                job = folder / "job-001"
                job.mkdir()
                nightly.persist(job / "prelaunch.json", {"command": []})
                old = folder / "activity.json"
                os.utime(old, (1000, 1000))
                os.utime(job / "prelaunch.json", (2000, 2000))
                pending["job"] = str(job)
                campaign.status(True)
                self.assertIsNone(nightly.read(root / "status.json")["phase_activity"])
                os.utime(old, (3000, 3000))
                campaign.status(True)
                self.assertEqual(nightly.read(root / "status.json")["phase_activity"]["phase"], "rollout")
                shutil.rmtree(job)
                campaign.status(True)  # attempt not launched yet: the old activity is not this attempt's
                self.assertIsNone(nightly.read(root / "status.json")["phase_activity"])
            finally:
                campaign.lock.close()

    def test_loading_the_frozen_controller_writes_no_bytecode_into_the_campaign(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = self.build(tmp)
            before = {str(p) for p in root.rglob("*")}
            recovery.load_frozen(root)
            frozen, campaign = self.make(root)
            campaign.lock.close()
            # The controller lock file exists in any real campaign; nothing else may appear.
            self.assertEqual({str(p) for p in root.rglob("*") if p.name != "controller.lock"} - before, set())
            self.assertFalse(list(root.rglob("*.pyc")))

    def test_the_driver_loads_the_unmodified_frozen_controller(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = self.build(tmp)
            plan = nightly.read(root / "plan.json")
            frozen = recovery.load_frozen(root)
            self.assertEqual(Path(frozen.__file__).resolve(), Path(plan["scripts"]["run-procedural-training.py"]).resolve())
            self.assertEqual(sha(frozen.__file__), plan["frozen_sha256"][plan["scripts"]["run-procedural-training.py"]])


class Command(Fixture):
    def run_main(self, root, *args):
        out, err = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err), \
                patch.object(recovery, "recorded_process_state", gone), patch.object(recovery, "process_images", no_trainers), \
                patch.object(recovery.sys, "platform", "win32"):
            try:
                code = recovery.main(["--root", str(root), *args])
            except SystemExit as exit_:
                code = exit_.code
        return code, out.getvalue(), err.getvalue()

    def test_preflight_command_prints_the_report_and_exit_status_reflects_it(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = self.build(tmp)
            code, out, _ = self.run_main(root, "--preflight")
            self.assertEqual(code, 0)
            report = json.loads(out)
            self.assertTrue(report["ok"])
            state = nightly.read(root / "state.json")
            state["stop_reason"] = "child_failure"
            nightly.persist(root / "state.json", state)
            code, out, _ = self.run_main(root, "--preflight")
            self.assertEqual(code, 2)
            self.assertFalse(json.loads(out)["ok"])

    def test_recover_requires_an_acknowledgment_and_never_defaults_to_executing(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = self.build(tmp)
            before = tree_digest(root)
            code, _, err = self.run_main(root, "--recover")
            self.assertEqual(code, 2)
            self.assertIn("acknowledge", err)
            code, _, err = self.run_main(root)
            self.assertEqual(code, 2)
            self.assertEqual(tree_digest(root), before)


if __name__ == "__main__":
    unittest.main()
