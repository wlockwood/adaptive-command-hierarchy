"""ACH-1187: the real-pilot driver, exercised end to end against the executor suite's FAKE children and temp files.

Behavioral tests: they count the launches the fake native executable actually received, not what the driver reports.
No Cargo, World, real native process, --preview of a real binary or optimizer is involved.
"""
import copy
import json
from pathlib import Path
import shutil
import tempfile
import unittest
from unittest import mock

import opening_native_pilot as pilot
import opening_pilot_executor as ex
import test_opening_pilot_executor as base
import test_opening_pilot_preparation as prep


def write(path, value):
    Path(path).write_text(json.dumps(value, indent=2), encoding="utf-8")


class PilotBase(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        patcher = mock.patch.object(base, "FAKE_NATIVE", prep.BOUND_NATIVE)
        patcher.start()
        self.addCleanup(patcher.stop)
        self.env = base.Env(self.tmp.name, max_learning=2)
        self.addCleanup(self.env.close)
        self.work = Path(self.tmp.name) / "pilot"
        self.work.mkdir()
        self.recipe = self.make_recipe()
        self.recipe_path = self.work / "recipe.json"
        write(self.recipe_path, self.recipe)

    def pre(self):
        """The executor preflight's injected collaborators (fake manifest verification, plenty of free space)."""
        return {"free_bytes": lambda: self.env.free[0], "verify_manifest": lambda path: []}

    def make_recipe(self):
        art = self.env.spec["artifacts"]
        return {"format": pilot.RECIPE_FORMAT, "schema_version": 1, "contract_id": "ACH-7777-real-opening-pilot",
                "objective": "one small reference/update/resume mechanism check", "authorized_by": "root",
                "artifacts": {name: dict(entry) for name, entry in art.items()},
                "reward_identity": self.env.reward_id, "source_identities": dict(self.env.native_ids),
                "arm": "rolling", "horizon_ticks": 9000, "decision_interval_ticks": 90, "teacher_seed": 0,
                "learning_layout": "lay1", "selection_layout": "lay2", "held_out_layout": "lay3",
                "simulator_seed": 11, "focal_side": 0, "action_seeds": {"A": 101, "B": 202}, "evaluation_seed": 33,
                "limits": {"max_wall_seconds": 3600, "episode_timeout_seconds": 5, "native_call_bytes": 100000,
                           "max_bytes": 50_000_000, "min_free_bytes": 1000, "tool_timeout_seconds": 30,
                           "tool_output_bytes": 1 << 20, "max_reference_attempts": 1}}

    def prepared(self, name="prepared", recipe=None):
        if recipe is not None:
            write(self.recipe_path, recipe)
        out = self.work / name
        pilot.prepare(self.recipe_path, out, allow_fake_inputs=True, preflight_options=self.pre())
        return out

    def start(self, prepared, name="plan"):
        plan_dir = self.work / name
        pilot.create_plan(prepared, plan_dir)
        # the fake children consult the plan's ledger for registration-before-launch evidence
        self.env.control({}, calls_jsonl=str(plan_dir / "calls.jsonl"), checkpoints=str(plan_dir / "checkpoints"))
        return plan_dir

    def options(self):
        return dict(free_bytes=lambda: self.env.free[0], verify_manifest=lambda path: [],
                    launcher={n: [base.sys.executable] for n in ("native", "evidence", "learn")},
                    environ=self.env.environ, registry_dir=self.work / "registry")

    def go(self, prepared, plan_dir, name="summary", **kwargs):
        return pilot.execute(prepared, plan_dir, self.work / f"{name}.json", confirm_root_authorized=True,
                             executor_options=self.options(), **kwargs)

    def native_launches(self):
        return [r for r in self.env.launches() if "preview" not in r]


class Prerequisites(PilotBase):
    def test_every_missing_real_prerequisite_is_named_and_nothing_is_written(self):
        recipe = copy.deepcopy(self.recipe)
        del recipe["artifacts"]["layout_qualification"]
        recipe["source_identities"].pop("native_world_identity")
        recipe["authorized_by"] = ""
        write(self.recipe_path, recipe)
        report = pilot.check(self.recipe_path, allow_fake_inputs=True)
        self.assertFalse(report["ready"])
        text = " ".join(report["missing"])
        self.assertIn("layout_qualification", text)
        self.assertIn("never fabricated", text)
        self.assertIn("native_world_identity", text)
        self.assertIn("authorized_by", text)
        out = self.work / "should-not-exist"
        with self.assertRaises(pilot.PilotRefused):
            pilot.prepare(self.recipe_path, out, allow_fake_inputs=True)
        self.assertFalse(out.exists())

    def test_fixture_metadata_is_refused_as_real_input_by_default(self):
        report = pilot.check(self.recipe_path)
        self.assertFalse(report["ready"])
        self.assertTrue([m for m in report["missing"] if "fixture" in m or "fake" in m], report["missing"])

    def test_exhausted_contracts_and_bad_hashes_and_target_executables_are_refused(self):
        for change, needle in (
                (lambda r: r.update(contract_id="ACH-1136"), "exhausted"),
                (lambda r: r["artifacts"]["catalog"].update(sha256="0" * 64), "differ"),
                (lambda r: r["artifacts"]["native_executable"].update(path=str(Path(self.tmp.name) / "target" / "x.py")), "")):
            recipe = copy.deepcopy(self.recipe)
            change(recipe)
            write(self.recipe_path, recipe)
            self.assertFalse(pilot.check(self.recipe_path, allow_fake_inputs=True)["ready"], needle)

    def test_the_initial_checkpoint_must_carry_exactly_two_sampled_episodes(self):
        recipe = copy.deepcopy(self.recipe)
        checkpoint = Path(recipe["artifacts"]["initial_checkpoint"]["path"])
        value = json.loads(checkpoint.read_text(encoding="utf-8"))
        value["budget"]["max_episodes"] = 3
        data = json.dumps(value).encode("utf-8")
        checkpoint.write_bytes(data)
        recipe["artifacts"]["initial_checkpoint"]["sha256"] = base.sha(data)
        write(self.recipe_path, recipe)
        report = pilot.check(self.recipe_path, allow_fake_inputs=True)
        self.assertTrue([m for m in report["missing"] if "max_episodes 2" in m], report["missing"])

    def test_the_selection_layout_is_never_the_held_out_one_and_cannot_be_swapped(self):
        recipe = copy.deepcopy(self.recipe)
        recipe["selection_layout"] = "lay3"
        write(self.recipe_path, recipe)
        report = pilot.check(self.recipe_path, allow_fake_inputs=True)
        self.assertTrue([m for m in report["missing"] if "selection_layout" in m], report["missing"])

    def test_paired_selection_needs_an_explicit_acceptance_of_the_sixth_call(self):
        recipe = copy.deepcopy(self.recipe)
        recipe["selection_orientations"] = ["A", "B"]
        write(self.recipe_path, recipe)
        self.assertFalse(pilot.check(self.recipe_path, allow_fake_inputs=True)["ready"])
        recipe["accept_paired_selection_cap"] = True
        write(self.recipe_path, recipe)
        self.assertEqual(pilot.check(self.recipe_path, allow_fake_inputs=True, preflight_options=self.pre())["native_episode_cap"], 6)


class PreparedContract(PilotBase):
    def test_caps_splits_and_steps_are_exactly_the_pilot(self):
        prepared = self.prepared()
        plan_spec = json.loads((prepared / "plan-spec.json").read_text())
        budget = plan_spec["budget"]
        self.assertEqual((budget["max_calls"], budget["max_learning_episodes"], budget["max_captures"],
                          budget["max_parallel"]), (5, 2, 0, 1))
        invocation = json.loads((prepared / "pilot-invocation.json").read_text())
        self.assertEqual([s["step"] for s in invocation["steps"]],
                         ["reference", "reference", "learning", "learning", "update", "selection_evaluation"])
        used = {s.get("orientation_id") for s in invocation["steps"]} - {None}
        self.assertTrue(used <= set(plan_spec["splits"]["learning"]) | set(plan_spec["splits"]["selection"]))
        self.assertFalse(used & set(plan_spec["splits"]["held_out"]))
        self.assertEqual(plan_spec["splits"]["held_out"], invocation["held_out_never_executed"])
        spec = json.loads((prepared / "executor-spec.json").read_text())
        self.assertEqual(spec["policy_scope"], "shared_policy_both_sides_focal_side_converted")
        self.assertEqual(spec["max_reference_attempts"], 1)
        self.assertNotIn("registry_dir", spec["authorization"])

    def test_prepared_specs_are_accepted_by_the_executor_read_only_preflight(self):
        prepared = self.prepared()
        plan_dir = self.start(prepared)
        report = ex.preflight(prepared / "executor-spec.json", plan_dir, mode="check_only",
                              free_bytes=lambda: self.env.free[0], verify_manifest=lambda path: [])
        self.assertTrue(report)

    def test_prepare_never_overwrites_an_existing_directory(self):
        self.prepared()
        with self.assertRaises(FileExistsError):
            pilot.prepare(self.recipe_path, self.work / "prepared", allow_fake_inputs=True, preflight_options=self.pre())


class EndToEnd(PilotBase):
    def test_the_whole_pilot_spends_exactly_five_native_episodes_and_one_update(self):
        prepared = self.prepared()
        plan_dir = self.start(prepared)
        outcome = self.go(prepared, plan_dir)
        self.assertTrue(outcome["complete"], outcome)
        launches = self.native_launches()
        self.assertEqual(len(launches), 5, launches)
        self.assertEqual(outcome["ledger"], dict(outcome["ledger"], calls=5, learning_episodes=2, captures=0))
        self.assertEqual([c["cmd"] for c in self.env.learn_calls()].count("update"), 1)
        self.assertEqual([c["cmd"] for c in self.env.learn_calls()].count("reserve"), 2)
        scenarios = json.dumps(launches)
        self.assertNotIn("lay3", scenarios, "the held-out layout was touched")
        self.assertFalse(outcome["promotion"])

    def test_exact_resume_after_completion_launches_nothing_and_changes_no_budget(self):
        prepared = self.prepared()
        plan_dir = self.start(prepared)
        first = self.go(prepared, plan_dir, "first")
        launches, learn = len(self.env.launches()), len(self.env.learn_calls())
        second = self.go(prepared, plan_dir, "second")
        self.assertTrue(second["resumed"])
        self.assertEqual(len(self.env.launches()), launches)
        self.assertEqual(len(self.env.learn_calls()), learn)
        self.assertEqual(second["ledger"], first["ledger"])
        results = {s["result"] for s in second["steps"]}
        self.assertIn("already_applied", results)
        self.assertIn("already_done", results)

    def test_an_interruption_between_steps_resumes_without_relaunching_finished_work(self):
        prepared = self.prepared()
        plan_dir = self.start(prepared)
        original = ex.PilotExecutor.update_batch
        calls = []

        def interrupted(executor, ids):
            calls.append(1)
            if len(calls) == 1:
                raise KeyboardInterrupt("process killed before the update")
            return original(executor, ids)
        with mock.patch.object(ex.PilotExecutor, "update_batch", interrupted):
            with self.assertRaises(KeyboardInterrupt):
                self.go(prepared, plan_dir, "interrupted")
            before = len(self.native_launches())
            self.assertEqual(before, 4)  # two references and two learning episodes
            outcome = self.go(prepared, plan_dir, "resumed")
        self.assertTrue(outcome["complete"], outcome)
        self.assertEqual(len(self.native_launches()), 5)  # only the selection evaluation was added
        self.assertEqual([c["cmd"] for c in self.env.learn_calls()].count("update"), 1)

    def test_a_failed_learning_episode_stays_charged_and_is_not_retried(self):
        prepared = self.prepared()
        plan_dir = self.start(prepared)
        original = ex.run_owned

        def flaky(argv, *args, **kwargs):
            if "--scenario" in argv and any("learn-" in str(a) for a in argv):
                self.env.control({}, calls_jsonl=str(plan_dir / "calls.jsonl"), checkpoints=str(plan_dir / "checkpoints"),
                                 native="nonzero")
            return original(argv, *args, **kwargs)
        with mock.patch.object(ex, "run_owned", flaky):
            outcome = self.go(prepared, plan_dir)
        self.assertFalse(outcome["complete"])
        self.assertIn("charged, not retried", outcome["stopped"])
        self.assertEqual(outcome["ledger"]["calls"], 3)  # two references + the failed learning call; nothing after it
        self.env.control({}, calls_jsonl=str(plan_dir / "calls.jsonl"), checkpoints=str(plan_dir / "checkpoints"))
        launched = len(self.native_launches())
        again = self.go(prepared, plan_dir, "again")
        self.assertFalse(again["complete"])
        self.assertEqual(len(self.native_launches()), launched, "a resume retried the failed call or ran later steps")
        self.assertEqual(again["ledger"]["calls"], 3)

    def test_budget_exhaustion_stops_with_the_ledger_code_and_launches_no_extra_world(self):
        prepared = self.prepared()
        plan_dir = self.start(prepared)
        # One call spent out of band (a stray earlier invocation under the same global ledger): only four remain.
        spec = json.loads((prepared / "plan-spec.json").read_text())
        ledger = pilot.plan.PilotLedger(plan_dir / "pilot-plan.json", spec, free_bytes=lambda: self.env.free[0])
        ledger.reserve_call("stray-call", "reference", "lay1#A", 5, estimated_bytes=0)
        ledger.finish_call("stray-call", "failed", 0)
        outcome = self.go(prepared, plan_dir)
        self.assertFalse(outcome["complete"])
        self.assertIn("ledger_refused", outcome["stopped"])
        self.assertEqual(len(self.native_launches()), 4)
        self.assertEqual(outcome["ledger"]["calls"], 5)  # the stray call plus the four that fit


class ExecuteGate(PilotBase):
    def test_execute_without_the_explicit_confirmation_is_refused_and_writes_nothing(self):
        prepared = self.prepared()
        plan_dir = self.start(prepared)
        with self.assertRaises(pilot.PilotRefused):
            pilot.execute(prepared, plan_dir, self.work / "never.json", executor_options=self.options())
        self.assertFalse((self.work / "never.json").exists())
        self.assertEqual(self.env.launches(), [])

    def test_the_cli_default_verbs_are_read_only_and_execute_is_gated(self):
        self.assertEqual(pilot.main(["check", "--recipe", str(self.recipe_path)]), 2)  # fixture metadata refused
        self.assertEqual(pilot.main(["execute", "--prepared", str(self.work), "--plan-dir", str(self.work / "p"),
                                     "--summary", str(self.work / "s.json")]), 2)


class RootRepairs(PilotBase):
    """The four findings of the independent review of the first delivery (all reproduced RED before the repair)."""

    def fail_next_evaluation(self, plan_dir):
        original = ex.run_owned

        def flaky(argv, *args, **kwargs):
            if "--scenario" in argv and any("eval-" in str(a) for a in argv):
                self.env.control({}, calls_jsonl=str(plan_dir / "calls.jsonl"),
                                 checkpoints=str(plan_dir / "checkpoints"), native="nonzero")
            return original(argv, *args, **kwargs)
        return mock.patch.object(ex, "run_owned", flaky)

    def restore_control(self, plan_dir):
        self.env.control({}, calls_jsonl=str(plan_dir / "calls.jsonl"), checkpoints=str(plan_dir / "checkpoints"))

    # 1 ---------------------------------------------------------------- failed evaluation stays failed on resume
    def check_failed_evaluation_resume(self, recipe_changes=None):
        recipe = copy.deepcopy(self.recipe)
        recipe.update(recipe_changes or {})
        prepared = self.prepared(recipe=recipe)
        plan_dir = self.start(prepared)
        with self.fail_next_evaluation(plan_dir):
            first = self.go(prepared, plan_dir, "first")
        self.assertFalse(first["complete"])
        self.restore_control(plan_dir)
        launched = len(self.native_launches())
        second = self.go(prepared, plan_dir, "second")
        self.assertFalse(second["complete"], "a failed selection evaluation became a success on resume")
        self.assertIn("charged, not retried", second["stopped"])
        self.assertEqual(len(self.native_launches()), launched, "a resume reran or replaced the failed evaluation")
        self.assertEqual(second["ledger"]["calls"], first["ledger"]["calls"])

    def test_a_failed_single_selection_evaluation_stays_failed_on_resume(self):
        self.check_failed_evaluation_resume()

    def test_a_failed_paired_selection_evaluation_stays_failed_on_resume(self):
        self.check_failed_evaluation_resume({"selection_orientations": ["A", "B"], "accept_paired_selection_cap": True})

    def test_a_successful_run_still_resumes_as_complete(self):
        prepared = self.prepared()
        plan_dir = self.start(prepared)
        self.go(prepared, plan_dir, "first")
        self.assertTrue(self.go(prepared, plan_dir, "second")["complete"])

    # 2 ---------------------------------------------------------------- the prepared contract is bound to the plan
    def assert_refused_untouched(self, prepared, plan_dir):
        before = (len(self.env.launches()), plan_dir.joinpath("calls.jsonl").read_bytes())
        with self.assertRaises(pilot.PilotRefused) as caught:
            self.go(prepared, plan_dir, "tampered")
        self.assertEqual((len(self.env.launches()), plan_dir.joinpath("calls.jsonl").read_bytes()), before,
                         "a tampered contract reached a process or the ledger")
        return caught.exception

    def edit_invocation(self, prepared, change):
        path = prepared / "pilot-invocation.json"
        value = json.loads(path.read_text(encoding="utf-8"))
        change(value)
        path.chmod(0o666)
        path.write_text(json.dumps(value, indent=2), encoding="utf-8")

    def test_empty_deleted_reordered_or_changed_steps_are_refused_before_any_mutation(self):
        for name, change in (
                ("empty", lambda v: v.update(steps=[])),
                ("deleted", lambda v: v["steps"].pop()),
                ("reordered", lambda v: v["steps"].reverse()),
                ("unknown kind", lambda v: v["steps"].append({"step": "sleep"})),
                ("action seed", lambda v: v["action_seeds"].update(A=999)),
                ("cap", lambda v: v["caps"].update(native_episodes=99))):
            with self.subTest(name):
                prepared = self.prepared(f"prepared-{name.replace(' ', '-')}")
                plan_dir = self.start(prepared, f"plan-{name.replace(' ', '-')}")
                self.edit_invocation(prepared, change)
                self.assert_refused_untouched(prepared, plan_dir)

    def test_a_plan_spec_that_no_longer_matches_the_created_ledger_is_refused(self):
        prepared = self.prepared()
        plan_dir = self.start(prepared)
        path = prepared / "plan-spec.json"
        value = json.loads(path.read_text(encoding="utf-8"))
        value["budget"]["max_calls"] = 99
        path.chmod(0o666)
        path.write_text(json.dumps(value), encoding="utf-8")
        self.assert_refused_untouched(prepared, plan_dir)

    def test_a_prepared_set_from_another_run_cannot_drive_this_plan(self):
        first = self.prepared("prepared-a")
        second_recipe = copy.deepcopy(self.recipe)
        second_recipe["contract_id"] = "ACH-7778-another-pilot"
        second = self.prepared("prepared-b", recipe=second_recipe)
        plan_dir = self.start(first, "plan-a")
        self.assert_refused_untouched(second, plan_dir)

    # 3 ---------------------------------------------------------------- crash across the update boundary
    def crash_before_consumption(self):
        prepared = self.prepared()
        plan_dir = self.start(prepared)
        real = ex.Journal.append

        def crash(journal, event):
            if event.get("kind") == "episodes_consumed":
                raise KeyboardInterrupt("killed after the update checkpoint was published")
            return real(journal, event)
        with mock.patch.object(ex.Journal, "append", crash):
            with self.assertRaises(KeyboardInterrupt):
                self.go(prepared, plan_dir, "interrupted")
        return prepared, plan_dir

    def test_a_crash_between_checkpoint_publication_and_consumption_resumes_to_completion(self):
        prepared, plan_dir = self.crash_before_consumption()
        self.assertEqual(len(self.native_launches()), 4)
        updates = [c["cmd"] for c in self.env.learn_calls()].count("update")
        self.assertEqual(updates, 1)
        outcome = self.go(prepared, plan_dir, "resumed")
        self.assertTrue(outcome["complete"], outcome)
        self.assertEqual(len(self.native_launches()), 5)  # only the missing selection evaluation
        self.assertEqual([c["cmd"] for c in self.env.learn_calls()].count("update"), 1, "the update was reapplied")
        self.assertIn("update_reconciled", {s["result"] for s in outcome["steps"] if s["step"] == "update"})
        with ex.PilotExecutor(plan_dir, prepared / "executor-spec.json", mode="execute", **self.options()) as executor:
            self.assertTrue(all(value == "consumed" for value in executor.status()["episodes"].values()))
            self.assertEqual(sum(e["kind"] == "episodes_consumed" for e in executor.events()), 1)

    def test_same_episode_ids_with_changed_reward_or_references_refuse_before_evaluation(self):
        prepared, plan_dir = self.crash_before_consumption()
        episodes = next((plan_dir / "updates").glob("*/episodes.json"))
        value = json.loads(episodes.read_text())
        value[0]["reward"] = 99999
        episodes.chmod(0o666)
        episodes.write_text(json.dumps(value))
        references = episodes.parent / "references.json"
        references.chmod(0o666)
        references.write_text("[]")
        before = (len(self.native_launches()), len(self.env.learn_calls()))
        outcome = self.go(prepared, plan_dir, "refused")
        self.assertFalse(outcome["complete"])
        self.assertIn("update_unverified", outcome["stopped"])
        self.assertEqual((len(self.native_launches()), len(self.env.learn_calls())), before)

    def test_the_invocation_object_executed_is_the_one_verified(self):
        prepared = self.prepared()
        plan_dir = self.start(prepared)
        path = prepared / "pilot-invocation.json"
        original = Path.read_text
        genuine = original(path)
        edited = json.loads(genuine)
        edited["steps"] = []
        reads = []
        def read_once(candidate, *args, **kwargs):
            if candidate == path:
                reads.append(1)
                if len(reads) == 1:
                    return json.dumps(edited)
            return original(candidate, *args, **kwargs)
        before = plan_dir.joinpath("calls.jsonl").read_bytes()
        with mock.patch.object(Path, "read_text", read_once):
            with self.assertRaises(pilot.PilotRefused):
                self.go(prepared, plan_dir, "refused")
        self.assertEqual(self.env.launches(), [])
        self.assertEqual(plan_dir.joinpath("calls.jsonl").read_bytes(), before)

    def test_file_replacement_after_verification_cannot_change_invocation_or_executor_spec(self):
        prepared = self.prepared()
        plan_dir = self.start(prepared)
        verify = pilot.verify_prepared
        def verified_then_replaced(*args, **kwargs):
            result = verify(*args, **kwargs)
            invocation_path = prepared / "pilot-invocation.json"
            value = json.loads(invocation_path.read_text())
            value["steps"] = []
            invocation_path.write_text(json.dumps(value))
            spec_path = prepared / "executor-spec.json"
            value = json.loads(spec_path.read_text())
            value["teacher_seed"] = 999
            spec_path.write_text(json.dumps(value))
            return result
        with mock.patch.object(pilot, "verify_prepared", verified_then_replaced):
            outcome = self.go(prepared, plan_dir)
        self.assertTrue(outcome["complete"], outcome)
        self.assertEqual(len(self.native_launches()), 5)
        saved = json.loads((plan_dir / "executor-spec.json").read_text())
        self.assertEqual(saved["teacher_seed"], self.recipe["teacher_seed"])

    def test_an_unverifiable_update_is_refused_not_inferred_from_a_checkpoint(self):
        prepared, plan_dir = self.crash_before_consumption()
        episodes = next((plan_dir / "updates").glob("*/episodes.json"))
        episodes.chmod(0o666)
        value = json.loads(episodes.read_text(encoding="utf-8"))
        value[0]["episode_id"] = "someone-else"
        episodes.write_text(json.dumps(value), encoding="utf-8")
        outcome = self.go(prepared, plan_dir, "resumed")
        self.assertFalse(outcome["complete"])
        self.assertIn("update", outcome["stopped"])
        self.assertEqual(len(self.native_launches()), 4, "evaluation ran on an unverified update")

    # 4 ---------------------------------------------------------------- readiness includes the executor's preflight
    def pending_qualification(self):
        recipe = copy.deepcopy(self.recipe)
        path = Path(recipe["artifacts"]["layout_qualification"]["path"])
        value = json.loads(path.read_text(encoding="utf-8"))
        value["checks"]["AR-04"] = "pending"
        data = json.dumps(value).encode("utf-8")
        path.write_bytes(data)
        recipe["artifacts"]["layout_qualification"]["sha256"] = base.sha(data)
        write(self.recipe_path, recipe)

    def check_options(self):
        return dict(allow_fake_inputs=True, preflight_options={"free_bytes": lambda: self.env.free[0],
                                                                "verify_manifest": lambda path: []})

    def test_a_pending_qualification_is_not_ready_and_prepare_refuses(self):
        self.pending_qualification()
        report = pilot.check(self.recipe_path, **self.check_options())
        self.assertFalse(report["ready"], report)
        self.assertTrue([m for m in report["missing"] if "unqualified_layout" in m], report["missing"])
        out = self.work / "should-not-exist"
        with self.assertRaises(pilot.PilotRefused):
            pilot.prepare(self.recipe_path, out, **self.check_options())
        self.assertFalse(out.exists())

    def test_a_qualified_recipe_is_ready_and_check_leaves_no_trace_in_the_work_directory(self):
        before = sorted(p.name for p in self.work.iterdir())
        report = pilot.check(self.recipe_path, **self.check_options())
        self.assertTrue(report["ready"], report)
        self.assertEqual(sorted(p.name for p in self.work.iterdir()), before)


if __name__ == "__main__":
    unittest.main()
