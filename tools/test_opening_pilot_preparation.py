"""ACH-1167: binding opening pilot invocations to the prepared initial plan.

Controlled fake child programs only: no World, native episode, training or Cargo. The fake ``ach-opening``
understands ``--preview SCENARIO`` (prints a schema-1 preview derived from the scenario bytes) and writes the
same object as ``effective_plan`` in the manifest it produces, like the real frozen executable.
"""
import json
import os
from pathlib import Path
import sys
import tempfile
import time
import unittest
from unittest import mock

import opening_pilot_executor as ex
import test_opening_pilot_executor as base

PLAIN_NATIVE = base.FAKE_NATIVE  # the executor suite's native fake: no --preview, no effective_plan
PRELUDE = base.FAKE_COMMON + '''
def make_preview(scenario, salt):
    ctl = load_control()
    cfg = json.load(open(scenario, encoding="utf-8"))
    inputs = {"config_sha256": sha(scenario), "map_sha256": sha(cfg["map_path"]),
              "catalog_sha256": sha(cfg["catalog_path"]),
              "wind_contract_sha256": sha(cfg["adaptive_energy"]["wind_contract_path"])}
    if ctl.get("preview_map") == "wrong":
        inputs["map_sha256"] = "0" * 64
    body = {"schema_version": ctl.get("preview_schema", 1), "inputs": inputs, "plan_sha256": "",
            "wind": {"map_min": 0.0, "map_max": 0.0, "contract_applied": True, "host_build_allowed": True,
                     "host_expected_output": 0.0, "world_output": 0.0},
            "sides": [{"side": 0, "required_initial_jobs": 3, "salt": salt},
                      {"side": 1, "required_initial_jobs": 3, "salt": salt}]}
    body["plan_sha256"] = hashlib.sha256(json.dumps(body, sort_keys=True).encode()).hexdigest()
    if ctl.get("preview_extra"):
        body["surprise"] = 1
    return body
if len(sys.argv) == 3 and sys.argv[1] == "--preview":
    ctl = load_control()
    scenario = sys.argv[2]
    inv_dir = os.path.dirname(scenario)
    with open(ctl["launch_log"], "a", encoding="utf-8") as log:
        log.write(json.dumps({"preview": True, "inv": os.path.basename(inv_dir), "pid": os.getpid(),
                              "registration_exists": os.path.exists(os.path.join(inv_dir, "registration.json")),
                              "ledger_has_id": ('"id":"%s"' % os.path.basename(inv_dir)) in open(ctl["calls_jsonl"]).read(),
                              "cargo_env": sorted(k for k in os.environ if k.upper().startswith(("CARGO", "RUSTUP")))}) + "\\n")
    mode = ctl.get("preview", "ok")
    if mode == "nonzero":
        sys.exit(4)
    if mode == "timeout":
        time.sleep(120)
    if mode == "overrun":
        sys.stdout.write("x" * 400000)
        sys.stdout.flush()
        time.sleep(120)
    if mode == "malformed":
        print("{not json")
        sys.exit(0)
    print(json.dumps(make_preview(scenario, ctl.get("preview_salt", "a")), indent=2))
    sys.exit(0)
'''
RUN_PATCH = '''manifest.update(ctl["native_identities"])
if ctl.get("manifest_plan", "ok") != "absent":
    manifest["effective_plan"] = make_preview(scenario, ctl.get("run_salt", ctl.get("preview_salt", "a")))
if ctl.get("run_mutate_map"):
    mp = cfg["map_path"]
    os.chmod(mp, 0o666)
    open(mp, "ab").write(b" ")
'''
BOUND_NATIVE = PRELUDE + base.FAKE_NATIVE.replace('manifest.update(ctl["native_identities"])\n', RUN_PATCH, 1)
assert RUN_PATCH in BOUND_NATIVE


class BoundBase(unittest.TestCase):
    bound = True
    binding = {"capability": ex.PREVIEW_CAPABILITY, "preview_schema_version": 1, "preview_timeout_seconds": 30,
               "preview_output_bytes": 1 << 20}

    def build(self, **env_options):
        patcher = mock.patch.object(base, "FAKE_NATIVE", BOUND_NATIVE)
        patcher.start()
        self.addCleanup(patcher.stop)
        env = base.Env(self.tmp.name, **env_options)
        self.addCleanup(env.close)
        if self.bound:
            env.spec["plan_binding"] = dict(self.binding)
            env.write_spec()
        return env

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.env = self.build()

    def refuse(self, code, call, *args, **kwargs):
        with self.assertRaises(ex.ExecutorError) as caught:
            call(*args, **kwargs)
        self.assertEqual(caught.exception.code, code, str(caught.exception))

    def prepared(self, executor=None):
        executor = executor or self.env.executor()
        self.assertIsNotNone(executor.ensure_reference("lay1#A", 0, 11))
        return executor

    def records(self, key):
        return [r for r in self.env.launches() if key in r]

    def episode(self, executor, name):
        return executor._state()["episodes"][name]

    def assert_call_and_slot_spent(self, executor, name, outcome, reason):
        self.assertEqual(outcome["reason"], reason)
        self.assertEqual(executor.ledger.snapshot()["active_calls"], [])  # accounted, nothing orphaned
        self.assertEqual(self.episode(executor, name)["state"], "failed")
        self.assertTrue(self.episode(executor, name)["slot_failed"])
        budget = executor.current()["budget"]
        self.assertEqual((budget["reserved"], budget["failed"], budget["completed"]), (1, 1, 0))
        self.refuse("duplicate_episode", executor.run_learning_episode, self.env.job(name))


class StaticCapabilityTests(BoundBase):
    def test_check_only_is_process_free_and_write_free_and_reports_the_bound_limitations(self):
        before = sorted(str(p.relative_to(self.env.plan_dir)) for p in self.env.plan_dir.rglob("*"))
        report = self.env.check()
        self.assertEqual((report["launched_processes"], report["files_written"]), (0, 0))
        self.assertEqual(report["plan_binding"], self.env.spec["plan_binding"])
        text = " ".join(report["limitations"])
        self.assertIn("INITIAL", text)
        self.assertNotIn("ACH-1163", text)
        self.assertEqual(sorted(str(p.relative_to(self.env.plan_dir)) for p in self.env.plan_dir.rglob("*")), before)
        self.assertEqual(self.env.launches(), [])

    def test_check_only_executor_never_previews_or_launches(self):
        executor = self.env.executor(mode="check_only")
        self.refuse("check_only", executor.ensure_reference, "lay1#A", 0, 11)
        self.refuse("check_only", executor.run_learning_episode, self.env.job("e1"))
        self.assertEqual(self.env.launches(), [])

    def test_unbound_specs_keep_exact_legacy_limitations_and_report(self):
        with tempfile.TemporaryDirectory() as tmp, mock.patch.object(base, "FAKE_NATIVE", PLAIN_NATIVE):
            env = base.Env(tmp)
            try:
                report = env.check()
                self.assertIn("ACH-1163", " ".join(report["limitations"]))
                self.assertIsNone(report["plan_binding"])
                self.assertEqual(report["limitations"], list(ex.LIMITATIONS))
            finally:
                env.close()

    def test_executable_without_the_preview_capability_is_refused_statically(self):
        with tempfile.TemporaryDirectory() as tmp, mock.patch.object(base, "FAKE_NATIVE", PLAIN_NATIVE):
            env = base.Env(tmp)  # the plain fake native has neither marker
            try:
                env.spec["plan_binding"] = dict(self.binding)
                env.write_spec()
                self.refuse("unsupported_capability", env.check)
                self.assertEqual(env.launches(), [])
            finally:
                env.close()

    def test_unknown_capability_or_schema_version_is_refused(self):
        for change in ({"capability": "ach-opening-preview-v2"}, {"preview_schema_version": 2},
                       {"preview_schema_version": True}, {"preview_schema_version": "1"}):
            with self.subTest(change):
                self.env.spec["plan_binding"] = dict(self.binding, **change)
                self.env.write_spec()
                self.refuse("unsupported_capability", self.env.check)
        self.env.spec["plan_binding"] = dict(self.binding, surprise=1)
        self.env.write_spec()
        self.refuse("bad_spec", self.env.check)


class StableBindingTests(BoundBase):
    def test_preview_follows_reservation_precedes_registration_and_is_bound_into_it(self):
        executor = self.env.executor()
        executor.ensure_reference("lay1#A", 0, 11)
        outcome = executor.run_learning_episode(self.env.job("e1", "lay1#A", 11, 0, 777))
        self.assertEqual(outcome["status"], "success")
        launches = self.env.launches()
        self.assertEqual([("preview" in r) for r in launches], [True, False, True, False])  # reference, then learning
        for preview, native in ((launches[0], launches[1]), (launches[2], launches[3])):
            self.assertTrue(preview["ledger_has_id"])  # call reserved first
            self.assertFalse(preview["registration_exists"])  # preview is not the physical call
            self.assertTrue(native["registration_exists"])  # registration exists before the physical child
            self.assertEqual(preview["inv"], native["inv"])
            self.assertEqual(preview["cargo_env"], [])
        inv = self.env.plan_dir / "invocations" / "learn-e1"
        registration = json.loads((inv / "registration.json").read_text())
        binding = registration["plan_binding"]
        self.assertEqual(binding["capability"], ex.PREVIEW_CAPABILITY)
        raw = (inv / "preview.json").read_bytes()
        self.assertEqual(binding["preview"]["sha256"], base.sha(raw))
        self.assertEqual(binding["preview"]["bytes"], len(raw))
        preview = json.loads(raw)
        self.assertEqual(binding["plan_sha256"], preview["plan_sha256"])
        self.assertEqual(binding["input_sha256"], preview["inputs"])
        self.assertEqual(binding["required_initial_jobs"], [3, 3])
        self.assertIn("initial program only", binding["scope"])
        self.assertEqual(preview["inputs"]["map_sha256"], registration["frozen_inputs"]["map"]["sha256"])
        manifest = json.loads((inv / "out" / "manifest.json").read_text())
        self.assertEqual(manifest["effective_plan"], preview)
        self.assertFalse(os.access(inv / "preview.json", os.W_OK))
        event = [e for e in executor.events() if e["kind"] == "registered" and e["invocation_id"] == "learn-e1"][0]
        self.assertEqual((event["plan_sha256"], event["preview_sha256"]), (preview["plan_sha256"], base.sha(raw)))
        self.assertTrue(any("INITIAL" in text for text in registration["limitations"]))
        self.assertNotIn("ACH-1163", " ".join(registration["limitations"]))

    def test_preview_bytes_count_toward_the_call_bytes(self):
        executor = self.prepared()
        outcome = executor.run_learning_episode(self.env.job("e1", "lay1#A", 11))
        inv = self.env.plan_dir / "invocations" / "learn-e1"
        self.assertGreaterEqual(outcome["bytes_written"], (inv / "preview.json").stat().st_size)
        self.assertLessEqual(outcome["bytes_written"], outcome["max_output_bytes"])

    def test_bound_chain_updates_a_checkpoint(self):
        executor = self.env.executor()
        ids = self.env.pair(executor)
        receipt = executor.update_batch(ids)
        self.assertEqual(receipt["new_checkpoint"]["update_index"], 1)

    def test_restart_resumes_bound_execution_with_the_same_frozen_spec(self):
        executor = self.env.executor()
        self.prepared(executor)
        self.assertEqual(executor.run_learning_episode(self.env.job("e1", "lay1#A", 11))["status"], "success")
        executor.close()
        resumed = self.env.executor()
        self.assertTrue(resumed.bound)
        self.assertEqual(resumed.run_learning_episode(self.env.job("e2", "lay1#A", 11))["status"], "success")
        self.assertIn("plan_binding", json.loads((self.env.plan_dir / "invocations/learn-e2/registration.json").read_text()))
        self.assertTrue(any("INITIAL" in text for text in resumed.status()["limitations"]))
        # Resuming with a spec that adds or removes the binding is a different contract.
        resumed.close()
        self.env.spec.pop("plan_binding")
        self.env.write_spec()
        self.refuse("changed_contract", self.env.executor)


class MismatchTests(BoundBase):
    def test_plan_changed_between_preview_and_execution_refuses_conversion_and_spends_the_slot(self):
        executor = self.prepared()
        self.env.control({}, preview_salt="a", run_salt="b")
        outcome = executor.run_learning_episode(self.env.job("e1", "lay1#A", 11))
        self.assertEqual(outcome["status"], "failed")
        self.assertIn("different plan_sha256", outcome["detail"])
        self.assertFalse((self.env.plan_dir / "invocations/learn-e1/evidence.json").exists())  # never converted
        self.assertEqual(len(self.records("registration_exists")), 4)  # preview+native for reference and for e1
        self.assert_call_and_slot_spent(executor, "e1", outcome, "plan_binding_mismatch")
        with self.assertRaises(ex.ExecutorError):
            executor.update_batch(["e1"])  # a refused result can never supply learning data

    def test_manifest_without_effective_plan_is_refused(self):
        executor = self.prepared()
        self.env.control({}, manifest_plan="absent")
        outcome = executor.run_learning_episode(self.env.job("e1", "lay1#A", 11))
        self.assertIn("no effective_plan", outcome["detail"])
        self.assert_call_and_slot_spent(executor, "e1", outcome, "plan_binding_mismatch")

    def test_input_hash_mismatch_is_refused_even_when_the_plan_matches(self):
        executor = self.prepared()
        self.env.control({}, run_mutate_map=True)
        outcome = executor.run_learning_episode(self.env.job("e1", "lay1#A", 11))
        self.assertIn("frozen map input", outcome["detail"])
        self.assert_call_and_slot_spent(executor, "e1", outcome, "plan_binding_mismatch")

    def test_tampered_retained_preview_is_refused(self):
        executor = self.prepared()
        real = executor._verify_plan_binding

        def tamper(registration, out):
            path = Path(registration["plan_binding"]["preview"]["path"])
            os.chmod(path, 0o666)
            path.write_bytes(path.read_bytes() + b" ")
            return real(registration, out)
        with mock.patch.object(executor, "_verify_plan_binding", tamper):
            outcome = executor.run_learning_episode(self.env.job("e1", "lay1#A", 11))
        self.assertIn("retained preview bytes changed", outcome["detail"])
        self.assert_call_and_slot_spent(executor, "e1", outcome, "plan_binding_mismatch")

    def test_a_mismatch_in_a_reference_call_counts_as_a_spent_attempt(self):
        executor = self.env.executor()
        self.env.control({}, preview_salt="a", run_salt="b")
        self.assertIsNone(executor.ensure_reference("lay1#A", 0, 11))
        self.assertEqual(executor.ledger.snapshot()["calls"], 1)
        self.env.control({})
        self.assertIsNotNone(executor.ensure_reference("lay1#A", 0, 11))  # a retry is a NEW counted call
        self.assertEqual(executor.ledger.snapshot()["calls"], 2)


class PreviewFailureTests(BoundBase):
    def assert_no_native_world(self):
        native = [r for r in self.env.launches() if "behavior" in r and r["inv"].startswith("learn-")]
        self.assertEqual(native, [])

    def run_failing(self, **control):
        executor = self.prepared()
        self.env.control({}, **control)
        return executor, executor.run_learning_episode(self.env.job("e1", "lay1#A", 11))

    def check_failed(self, executor, outcome, reason):
        self.assertEqual(outcome["reason"], reason)
        self.assertFalse(outcome["native_world_launched"])
        self.assertEqual(executor.ledger.snapshot()["active_calls"], [])
        self.assertEqual(self.episode(executor, "e1")["state"], "failed")
        self.assertTrue(self.episode(executor, "e1")["slot_failed"])
        budget = executor.current()["budget"]
        self.assertEqual((budget["reserved"], budget["failed"]), (1, 1))
        self.assert_no_native_world()
        self.assertFalse((self.env.plan_dir / "invocations/learn-e1/registration.json").exists())
        self.refuse("duplicate_episode", executor.run_learning_episode, self.env.job("e1"))
        # The reserved call stays spent: reference + learning, no refund.
        self.assertEqual(executor.ledger.snapshot()["calls"], 2)

    def test_malformed_preview(self):
        executor, outcome = self.run_failing(preview="malformed")
        self.assertEqual(outcome["status"], "failed")
        self.check_failed(executor, outcome, "preview_malformed")

    def test_preview_nonzero_exit(self):
        executor, outcome = self.run_failing(preview="nonzero")
        self.check_failed(executor, outcome, "preview_nonzero_exit")

    def test_unsupported_preview_schema_is_refused(self):
        executor, outcome = self.run_failing(preview_schema=2)
        self.check_failed(executor, outcome, "preview_unsupported_schema")

    def test_preview_input_hash_mismatch_is_refused_before_launch(self):
        executor, outcome = self.run_failing(preview_map="wrong")
        self.check_failed(executor, outcome, "preview_mismatch")
        self.assertIn("previewed map", outcome["detail"])

    def test_unexpected_preview_shape_is_refused(self):
        executor, outcome = self.run_failing(preview_extra=True)
        self.check_failed(executor, outcome, "preview_mismatch")

    def test_preview_timeout_is_bounded_by_the_exact_reservation_deadline(self):
        self.env.close()
        with tempfile.TemporaryDirectory() as tmp:
            env = self.build_in(tmp, timeout=1)
            executor = env.executor()
            executor.ensure_reference("lay1#A", 0, 11)
            env.control({}, preview="timeout")
            started = time.monotonic()
            outcome = executor.run_learning_episode(env.job("e1", "lay1#A", 11))
            self.assertLess(time.monotonic() - started, 20)  # preview_timeout_seconds is 30; the call deadline is 1
            self.assertEqual((outcome["status"], outcome["reason"]), ("timeout", "preview_wall_timeout"))
            self.assertFalse(ex.pid_alive(env.launches()[-1]["pid"]))
            self.assertTrue(executor._state()["episodes"]["e1"]["slot_failed"])
            self.assertEqual([r for r in env.launches() if "behavior" in r and r["inv"] == "learn-e1"], [])
            env.close()

    def build_in(self, tmp, **options):
        patcher = mock.patch.object(base, "FAKE_NATIVE", BOUND_NATIVE)
        patcher.start()
        self.addCleanup(patcher.stop)
        env = base.Env(tmp, **options)
        env.spec["plan_binding"] = dict(self.binding)
        env.write_spec()
        self.addCleanup(env.close)
        return env

    def test_preview_output_overrun_is_killed_and_measured(self):
        self.env.spec["plan_binding"] = dict(self.binding, preview_output_bytes=2000)
        self.env.write_spec()
        executor, outcome = self.run_failing(preview="overrun")
        self.check_failed(executor, outcome, "preview_output_overrun")
        self.assertGreater(outcome["bytes_written"], 2000)
        self.assertFalse(ex.pid_alive(self.env.launches()[-1]["pid"]))

    def test_reference_preview_failures_exhaust_the_attempt_cap(self):
        executor = self.env.executor()
        self.env.control({}, preview="nonzero")
        for _ in range(self.env.max_reference_attempts):
            self.assertIsNone(executor.ensure_reference("lay1#A", 0, 11))
        self.refuse("reference_attempts_exhausted", executor.ensure_reference, "lay1#A", 0, 11)
        self.assertEqual(executor.ledger.snapshot()["calls"], self.env.max_reference_attempts)

    def test_crash_during_preview_is_resolved_as_an_orphan_without_refund(self):
        executor = self.env.executor()
        ledger = executor.ledger
        inv = self.env.plan_dir / "invocations" / "ref-crashed-a1"
        inv.mkdir(parents=True)
        (inv / "preview.json").write_bytes(b"x" * 321)
        ledger.reserve_call("ref-crashed-a1", "reference", "lay1#A", 11, estimated_bytes=1000)
        executor.journal.append({"kind": "preview_launched", "invocation_id": "ref-crashed-a1", "pid": os.getpid()})
        self.refuse("orphaned_reservation", executor.ensure_reference, "lay1#A", 0, 12)  # new work is blocked
        self.refuse("orphan_process_alive", executor.resolve_orphans)  # the recorded preview pid is alive
        executor.journal.append({"kind": "preview_launched", "invocation_id": "ref-crashed-a1", "pid": 2 ** 22 + 12345})
        self.assertEqual(executor.resolve_orphans(), ["ref-crashed-a1"])
        outcome = [e for e in executor.events() if e["kind"] == "outcome" and e["invocation_id"] == "ref-crashed-a1"][0]
        self.assertEqual((outcome["reason"], outcome["bytes_written"]), ("orphaned_before_registration", 321))
        self.assertEqual(ledger.snapshot()["active_calls"], [])
        self.assertEqual(ledger.snapshot()["calls"], 1)  # spent, not refunded


class LegacyUnboundTests(BoundBase):
    bound = False

    def test_unbound_spec_runs_exactly_as_before_without_any_preview(self):
        executor = self.env.executor()
        self.prepared(executor)
        outcome = executor.run_learning_episode(self.env.job("e1", "lay1#A", 11))
        self.assertEqual(outcome["status"], "success")
        self.assertEqual(self.records("preview"), [])
        registration = json.loads((self.env.plan_dir / "invocations/learn-e1/registration.json").read_text())
        self.assertNotIn("plan_binding", registration)
        self.assertEqual(registration["limitations"], list(ex.LIMITATIONS))
        self.assertFalse((self.env.plan_dir / "invocations/learn-e1/preview.json").exists())
        event = [e for e in executor.events() if e["kind"] == "registered" and e["invocation_id"] == "learn-e1"][0]
        self.assertNotIn("plan_sha256", event)

    def test_unbound_run_ignores_effective_plan_mismatches(self):
        executor = self.prepared()
        self.env.control({}, manifest_plan="absent")
        self.assertEqual(executor.run_learning_episode(self.env.job("e1", "lay1#A", 11))["status"], "success")


if __name__ == "__main__":
    unittest.main()
