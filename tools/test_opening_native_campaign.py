"""Multi-update campaigns use controlled FAKE children; no World or real optimizer runs."""
import copy
import importlib
import importlib.util
import json
import os
from pathlib import Path
import tempfile
import unittest
from unittest import mock

import opening_pilot_executor as ex
import test_opening_pilot_executor as base
import test_opening_pilot_preparation as prep


def write(path, value):
    Path(path).write_text(json.dumps(value, indent=2), encoding="utf-8")


class CampaignTests(unittest.TestCase):
    def setUp(self):
        self.assertIsNotNone(importlib.util.find_spec("opening_native_campaign"), "multi-update campaign driver is missing")
        self.c = importlib.import_module("opening_native_campaign")
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        native = prep.BOUND_NATIVE
        if self._testMethodName == "test_failed_mate_spends_unpaired_slot_and_never_retries":
            native = native.replace('mode = ctl.get("native", "ok")',
                                    'mode = ctl.get("native", "ok")\nif os.path.basename(os.path.dirname(out)) == "learn-c000-e01": mode = "nonzero"')
        if self._testMethodName == "test_failed_final_evaluation_is_spent_and_never_retried":
            native = native.replace('mode = ctl.get("native", "ok")',
                                    'mode = ctl.get("native", "ok")\nif os.path.basename(os.path.dirname(out)) == "eval-final-v002-o00": mode = "nonzero"')
        for name, value in (("FAKE_NATIVE", native), ("FAKE_LEARN", base.FAKE_LEARN.replace(
                '"report": None', '"report": {"approx_kl": ctl.get("kl", 0.0)}'))):
            patcher = mock.patch.object(base, name, value)
            patcher.start(); self.addCleanup(patcher.stop)
        self.env = base.Env(self.tmp.name, max_learning=4, max_reference_attempts=1)
        self.addCleanup(self.env.close)
        self.env.spec["plan_binding"] = {"capability": ex.PREVIEW_CAPABILITY, "preview_schema_version": 1,
                                        "preview_timeout_seconds": 5, "preview_output_bytes": 100000}
        self.env.write_spec()
        self.work = Path(self.tmp.name) / "campaign"
        self.work.mkdir()
        self.spec = {"format": "opening-native-campaign-spec", "schema_version": 1,
                     "executor_spec": {"path": str(self.env.spec_path), "sha256": ex.sha256_file(self.env.spec_path)},
                     "cohorts": [{"orientations": ["lay1#A", "lay1#B"], "simulator_seed": 11, "focal_side": 0,
                                   "action_seeds": {"lay1#A": 101 + i * 100, "lay1#B": 102 + i * 100}} for i in range(2)],
                     "monitoring": {"orientations": ["lay2#A", "lay2#B"], "simulator_seed": 33, "focal_side": 0},
                     "held_out": {"orientations": ["lay3#A", "lay3#B"], "simulator_seed": 44, "focal_side": 0},
                     "safety": {"max_approx_kl": 0.05},
                     "limits": {"max_wall_seconds": 3600, "episode_timeout_seconds": 5,
                                "max_bytes": 50000000, "min_free_bytes": 1000},
                     "candidate_rule": "final_checkpoint"}
        self.path = self.work / "spec.json"; write(self.path, self.spec)
        self.pre = {"free_bytes": lambda: self.env.free[0], "verify_manifest": lambda p: []}

    def start(self):
        prepared = self.work / "prepared"
        self.c.prepare(self.path, prepared, preflight_options=self.pre)
        plan = self.work / "run"
        self.c.create_plan(prepared, plan)
        self.env.control({}, calls_jsonl=str(plan / "calls.jsonl"), checkpoints=str(plan / "checkpoints"))
        return prepared, plan

    def options(self):
        return dict(**self.pre, launcher={n: [base.sys.executable] for n in ("native", "evidence", "learn")},
                    environ=self.env.environ, registry_dir=self.work / "registry")

    def go(self, prepared, plan, name="summary"):
        return self.c.execute(prepared, plan, self.work / f"{name}.json", executor_options=self.options())

    def native(self):
        return [x for x in self.env.launches() if "preview" not in x]

    def test_exact_caps_include_cached_references_all_monitors_and_final_pair(self):
        report = self.c.check(self.path, preflight_options=self.pre)
        self.assertTrue(report["ready"], report)
        self.assertEqual(report["caps"], {"native_calls": 14, "learning_episodes": 4, "updates": 2,
                                          "teacher_references": 2, "monitoring": 6, "held_out": 2})
        self.assertEqual(self.native(), [])

    def test_two_real_fake_updates_final_pair_and_exact_resume(self):
        prepared, plan = self.start(); result = self.go(prepared, plan)
        self.assertTrue(result["complete"], result)
        self.assertEqual((result["ledger"]["calls"], result["updates"]), (14, 2))
        self.assertEqual(len(self.native()), 14)
        self.assertEqual(sum(x["cmd"] == "update" for x in self.env.learn_calls()), 2)
        self.assertTrue((plan / "campaign-candidate.json").is_file())
        before = ((plan / "calls.jsonl").read_bytes(), len(self.native()), len(self.env.learn_calls()))
        self.assertTrue(self.go(prepared, plan, "resume")["complete"])
        self.assertEqual(before, ((plan / "calls.jsonl").read_bytes(), len(self.native()), len(self.env.learn_calls())))

    def test_unpaired_duplicate_and_overlapping_splits_refuse_without_writes(self):
        for mutation in (lambda s: s["cohorts"][0].update(orientations=["lay1#A"]),
                         lambda s: s["cohorts"][1].update(action_seeds=s["cohorts"][0]["action_seeds"]),
                         lambda s: s["monitoring"].update(orientations=["lay3#A", "lay3#B"])):
            changed = copy.deepcopy(self.spec); mutation(changed); write(self.path, changed)
            self.assertFalse(self.c.check(self.path, preflight_options=self.pre)["ready"])
        self.assertEqual(self.native(), [])

    def test_missing_qualification_is_not_ready_and_prepare_writes_nothing(self):
        qualification = Path(self.env.spec["artifacts"]["layout_qualification"]["path"])
        value = json.loads(qualification.read_text()); value["checks"]["AR-04"] = "pending"; write(qualification, value)
        self.env.spec["artifacts"]["layout_qualification"]["sha256"] = ex.sha256_file(qualification)
        self.env.write_spec(); self.spec["executor_spec"]["sha256"] = ex.sha256_file(self.env.spec_path); write(self.path, self.spec)
        report = self.c.check(self.path, preflight_options=self.pre)
        self.assertFalse(report["ready"])
        self.assertIn("unqualified_layout", str(report))
        with self.assertRaises(self.c.CampaignError): self.c.prepare(self.path, self.work / "bad", preflight_options=self.pre)
        self.assertFalse((self.work / "bad").exists())

    def test_tampered_prepared_schedule_refuses_before_ledger_or_launch(self):
        prepared, plan = self.start(); path = prepared / "campaign-spec.json"
        os.chmod(path, 0o666)
        value = json.loads(path.read_text()); value["cohorts"] = []; write(path, value)
        before = (plan / "calls.jsonl").read_bytes()
        with self.assertRaises(self.c.CampaignError): self.go(prepared, plan)
        self.assertEqual(before, (plan / "calls.jsonl").read_bytes()); self.assertEqual(self.native(), [])

    def test_failed_mate_spends_unpaired_slot_and_never_retries(self):
        prepared, plan = self.start(); result = self.go(prepared, plan)
        self.assertFalse(result["complete"])
        self.assertEqual(result["checkpoint"]["budget"]["failed"], 2)
        before = (len(self.native()), len(self.env.learn_calls()), (plan / "calls.jsonl").read_bytes())
        self.assertFalse(self.go(prepared, plan, "resume")["complete"])
        self.assertEqual(before, (len(self.native()), len(self.env.learn_calls()), (plan / "calls.jsonl").read_bytes()))

    def test_kl_stop_is_durable_and_never_unlocks_heldout(self):
        prepared, plan = self.start()
        self.env.control({"kl": 0.2}, calls_jsonl=str(plan / "calls.jsonl"), checkpoints=str(plan / "checkpoints"))
        result = self.go(prepared, plan); self.assertFalse(result["complete"])
        self.assertIn("KL", result["stopped"]); self.assertFalse((plan / "campaign-candidate.json").exists())
        self.assertFalse(self.go(prepared, plan, "resume")["complete"])
        self.assertEqual(sum(x["cmd"] == "update" for x in self.env.learn_calls()), 1)

    def test_signed_empirical_kl_can_be_slightly_negative(self):
        prepared, plan = self.start()
        self.env.control({"kl": -0.0002}, calls_jsonl=str(plan / "calls.jsonl"), checkpoints=str(plan / "checkpoints"))
        result = self.go(prepared, plan)
        self.assertTrue(result["complete"], result)
        self.assertEqual((len(self.native()), result["updates"]), (14, 2))

    def test_published_update_crash_reconciles_without_second_optimizer(self):
        prepared, plan = self.start(); original = ex.Journal.append; crashed = [False]
        def append(journal, event):
            if event["kind"] == "episodes_consumed" and not crashed[0]:
                crashed[0] = True; raise RuntimeError("simulated process interruption")
            return original(journal, event)
        with mock.patch.object(ex.Journal, "append", append):
            with self.assertRaisesRegex(RuntimeError, "interruption"): self.go(prepared, plan)
        result = self.go(prepared, plan, "resume")
        self.assertTrue(result["complete"], result)
        self.assertEqual((len(self.native()), sum(x["cmd"] == "update" for x in self.env.learn_calls())), (14, 2))

    def crash_at(self, kind, predicate=lambda event: True):
        original = ex.Journal.append; crashed = [False]
        def append(journal, event):
            if event["kind"] == kind and predicate(event) and not crashed[0]:
                crashed[0] = True; raise RuntimeError("simulated process interruption")
            return original(journal, event)
        return mock.patch.object(ex.Journal, "append", append)

    def test_successful_evaluation_is_adopted_after_receipt_interruption(self):
        prepared, plan = self.start()
        with self.crash_at("evaluation_done"):
            with self.assertRaises(RuntimeError): self.go(prepared, plan)
        result = self.go(prepared, plan, "resume")
        self.assertTrue(result["complete"], result)
        self.assertEqual(len(self.native()), 14)

    def test_heldout_ledger_lock_is_adopted_after_journal_interruption(self):
        prepared, plan = self.start()
        with self.crash_at("held_out_locked"):
            with self.assertRaises(RuntimeError): self.go(prepared, plan)
        result = self.go(prepared, plan, "resume")
        self.assertTrue(result["complete"], result)
        self.assertEqual(len(self.native()), 14)

    def test_pending_optimizer_requires_explicit_recovery_without_terminal_stop(self):
        prepared, plan = self.start(); original = ex.PilotExecutor._adopt_optimizer_output
        def adopt(executor, op_id, op, *args):
            if op == "update": raise RuntimeError("interrupted before optimizer publication")
            return original(executor, op_id, op, *args)
        with mock.patch.object(ex.PilotExecutor, "_adopt_optimizer_output", adopt):
            with self.assertRaises(RuntimeError): self.go(prepared, plan)
        result = self.go(prepared, plan, "blocked")
        self.assertFalse(result["complete"])
        self.assertTrue(result["recovery_required"])
        self.assertFalse((plan / "campaign-stop.json").exists())
        result = self.c.execute(prepared, plan, self.work / "resumed.json", executor_options=self.options(), resolve_orphans=True)
        self.assertTrue(result["complete"], result)
        self.assertEqual((len(self.native()), sum(x["cmd"] == "update" for x in self.env.learn_calls())), (14, 2))

    def test_unknown_pid_refusal_does_not_create_irreversible_stop(self):
        prepared, plan = self.start()
        with mock.patch.object(ex.PilotExecutor, "run_evaluation", side_effect=ex.ExecutorError("orphan_pid_unknown", "check child")):
            result = self.go(prepared, plan)
        self.assertTrue(result["recovery_required"])
        self.assertFalse((plan / "campaign-stop.json").exists())
        self.assertTrue(self.go(prepared, plan, "resume")["complete"])

    def test_optimizer_tool_timeout_uses_remaining_global_wall_budget(self):
        prepared, plan = self.start()
        with self.c.executor_snapshot(self.c.prepared_snapshot(prepared, plan), plan, self.options()) as executor:
            deadline = executor.status()["ledger"]["deadline"]
            executor.clock = lambda: deadline - 0.25
            with mock.patch.object(ex, "run_owned", return_value={"status": "exited"}) as run:
                executor._tool("learn", ["describe"], plan / "out", plan / "err")
            self.assertLessEqual(run.call_args.kwargs["timeout_seconds"], 0.25)
            executor.clock = lambda: deadline
            with mock.patch.object(ex, "run_owned") as run:
                with self.assertRaises(ex.ExecutorError):
                    executor._tool("learn", ["describe"], plan / "out2", plan / "err2")
                run.assert_not_called()

    def test_final_evaluation_adopts_success_without_reopening_selection(self):
        prepared, plan = self.start()
        with self.crash_at("evaluation_done", lambda event: event["evaluation_id"].startswith("final-")):
            with self.assertRaises(RuntimeError): self.go(prepared, plan)
        candidate = (plan / "campaign-candidate.json").read_bytes()
        self.assertTrue(self.go(prepared, plan, "resume")["complete"])
        self.assertEqual(len(self.native()), 14)
        self.assertEqual(candidate, (plan / "campaign-candidate.json").read_bytes())

    def test_failed_final_evaluation_is_spent_and_never_retried(self):
        prepared, plan = self.start(); result = self.go(prepared, plan)
        self.assertFalse(result["complete"], result)
        self.assertEqual(len(self.native()), 13)
        before = (len(self.native()), len(self.env.learn_calls()))
        self.assertFalse(self.go(prepared, plan, "resume")["complete"])
        self.assertEqual(before, (len(self.native()), len(self.env.learn_calls())))

    def test_changed_final_candidate_refuses_without_new_children(self):
        prepared, plan = self.start()
        with self.crash_at("held_out_locked"):
            with self.assertRaises(RuntimeError): self.go(prepared, plan)
        path = plan / "campaign-candidate.json"; os.chmod(path, 0o666)
        value = json.loads(path.read_text()); value["actor_sha256"] = "0" * 64; write(path, value)
        before = (len(self.native()), len(self.env.learn_calls()))
        self.assertFalse(self.go(prepared, plan, "resume")["complete"])
        self.assertEqual(before, (len(self.native()), len(self.env.learn_calls())))

    def test_invalid_initial_config_or_prior_updates_refuse_during_check(self):
        path = Path(self.env.spec["artifacts"]["initial_checkpoint"]["path"])
        original = json.loads(path.read_text())
        for changed in (dict(original, config=None), dict(original, updates=1)):
            write(path, changed)
            self.env.spec["artifacts"]["initial_checkpoint"]["sha256"] = ex.sha256_file(path)
            self.env.write_spec()
            self.spec["executor_spec"]["sha256"] = ex.sha256_file(self.env.spec_path); write(self.path, self.spec)
            self.assertFalse(self.c.check(self.path, preflight_options=self.pre)["ready"])
        self.assertEqual(self.native(), [])

    def pending_optimizer_without_child_exit_receipt(self, unknown_pid=False):
        prepared, plan = self.start(); original = ex.PilotExecutor._adopt_optimizer_output
        def adopt(executor, op_id, op, *args):
            if op == "update": raise RuntimeError("interrupted optimizer")
            return original(executor, op_id, op, *args)
        with mock.patch.object(ex.PilotExecutor, "_adopt_optimizer_output", adopt):
            with self.assertRaises(RuntimeError): self.go(prepared, plan)
        with self.c.executor_snapshot(self.c.prepared_snapshot(prepared, plan), plan, self.options()) as executor:
            events = executor.events()
            op = next(e["op_id"] for e in events if e["kind"] == "optimizer_intent" and e["op"] == "update")
            removed = {"optimizer_child_done"} | ({"optimizer_launched"} if unknown_pid else set())
            kept = [e for e in events if not (e.get("op_id") == op and e["kind"] in removed)]
            journal = executor.journal; journal.path.write_bytes(b""); journal.previous, journal.count = journal.anchor, 0
            for event in kept: journal.append(event)
        return prepared, plan, op

    def test_optimizer_with_unproved_exit_cannot_adopt_while_pid_is_alive(self):
        prepared, plan, op = self.pending_optimizer_without_child_exit_receipt()
        before = (len(self.native()), len(self.env.learn_calls()))
        with mock.patch.object(ex, "pid_alive", return_value=True):
            result = self.c.execute(prepared, plan, self.work / "blocked.json", executor_options=self.options(), resolve_orphans=True)
        self.assertTrue(result["recovery_required"], result)
        self.assertEqual(result["updates"], 0)
        self.assertEqual(before, (len(self.native()), len(self.env.learn_calls())))
        result = self.c.execute(prepared, plan, self.work / "resumed.json", executor_options=self.options(), resolve_orphans=True)
        self.assertTrue(result["complete"], result)
        self.assertEqual(sum(x["cmd"] == "update" for x in self.env.learn_calls()), 2)

    def test_optimizer_lost_pid_requires_exact_explicit_acknowledgment(self):
        prepared, plan, op = self.pending_optimizer_without_child_exit_receipt(unknown_pid=True)
        result = self.c.execute(prepared, plan, self.work / "blocked.json", executor_options=self.options(), resolve_orphans=True)
        self.assertTrue(result["recovery_required"], result)
        self.assertIn("orphan_pid_unknown", result["stopped"])
        result = self.c.execute(prepared, plan, self.work / "resumed.json", executor_options=self.options(),
                                acknowledge_unknown_pid=[op])
        self.assertTrue(result["complete"], result)
        self.assertEqual(sum(x["cmd"] == "update" for x in self.env.learn_calls()), 2)


if __name__ == "__main__": unittest.main()
