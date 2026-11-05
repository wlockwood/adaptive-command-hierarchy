"""Pure tests for the finite opening sweep plan: no simulator, training, native call or existing run."""
import copy
import hashlib
import importlib.util
import json
import re
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).parent
ROOT = HERE.parent


def _load(name):
    spec = importlib.util.spec_from_file_location(name, HERE / f"{name}.py")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


sweep = _load("opening_sweep_plan")
cmp = _load("opening_comparison")

LAYOUTS = {"layouts": [
    {"id": "a-fwd", "split": "train", "family_id": "fam-a", "content_hash": "h-a1"},
    {"id": "a-rev", "split": "train", "family_id": "fam-a", "content_hash": "h-a2", "reversal_of": "a-fwd"},
    {"id": "b-fwd", "split": "selection", "family_id": "fam-b", "content_hash": "h-b1"},
    {"id": "b-rev", "split": "selection", "family_id": "fam-b", "content_hash": "h-b2", "reversal_of": "b-fwd"},
    {"id": "c-fwd", "split": "held_out", "family_id": "fam-c", "content_hash": "h-c1"},
    {"id": "c-rev", "split": "held_out", "family_id": "fam-c", "content_hash": "h-c2", "reversal_of": "c-fwd"},
]}
SCORING = {"normalizers": {"usable_metal": 4000.0, "usable_energy": 60000.0, "combat_dps": 9000.0, "combat_hp": 90000.0},
           "weights": {"usable_metal": 1.0, "usable_energy": 1.0, "combat_dps": 1.0, "combat_hp": 1.0}}


def make_spec(layout_name="layouts.json", layout_sha=None, **changes):
    spec = {
        "format": "opening-sweep-spec", "schema_version": 1, "id": "sweep-test",
        "declaration": {"policy_kind": "tuned_scripted_baseline", "learning_claim": False},
        "registered": {
            "horizon_tick": 9000, "catalog_identity": "fnv1a64:cat",
            "source_identities": {"manifest.executable_identity": "fnv1a64:exe"},
            "reward_contract": {"temporal_scoring": copy.deepcopy(SCORING), "selection": {
                "metric": "recorded_score.total", "aggregate": "mean_delta_over_selection_pair_sides",
                "min_improvement": 0.05, "feasibility": {"jobs.rejected": 0, "jobs.unresolved": 0, "loss.source_cost.metal": 100.0},
                "tie_break": "baseline"}}},
        "baseline": {"adaptive_economy": {}},
        "grid": {"target_metal_income": [8, 12, 16], "energy_buffer_seconds": [10, 15, 20]},
        "inputs": {"layout_manifest": layout_name, "layout_manifest_sha256": layout_sha},
        "evaluation": {"search_splits": ["selection"], "seeds": {"selection": [1, 2], "held_out": [3, 4]}, "capture_replay": False},
        "budget": {"max_arms": 12, "max_cross_product": 16, "max_episodes": 100, "max_bytes": 100_000_000, "max_wall_seconds": 20000,
                   "max_parallel": 4, "episode_timeout_seconds": 900, "estimated_bytes_per_episode": 500_000,
                   "estimated_seconds_per_episode": 30},
    }
    for path, value in changes.items():
        node = spec
        keys = path.split("__")
        for key in keys[:-1]:
            node = node[key]
        if value is DELETE:
            del node[keys[-1]]
        else:
            node[keys[-1]] = value
    return spec


DELETE = object()


class Case(unittest.TestCase):
    def setUp(self):
        self._tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self._tmp.cleanup)
        self.dir = Path(self._tmp.name)

    def write(self, spec=None, layouts=None, name="spec.json", layout_name="layouts.json", **changes):
        layouts = LAYOUTS if layouts is None else layouts
        data = (json.dumps(layouts, indent=1)).encode()
        (self.dir / layout_name).write_bytes(data)
        spec = spec or make_spec(layout_name, hashlib.sha256(data).hexdigest(), **changes)
        path = self.dir / name
        path.write_text(json.dumps(spec, indent=1), encoding="utf-8")
        return path

    def refused(self, code, path=None, out="out"):
        path = path or self.write()
        with self.assertRaises(sweep.PlanError) as caught:
            sweep.write_plan(path, self.dir / out)
        self.assertEqual(caught.exception.code, code, str(caught.exception))
        self.assertFalse((self.dir / out).exists(), "a refused plan must write nothing")


class ValidPlan(Case):
    def test_bounded_plan_contents(self):
        plan = sweep.write_plan(self.write(), self.dir / "out")
        self.assertEqual(plan["status"], "proposal_unapproved")
        self.assertEqual(plan["native_calls_made"], 0)
        self.assertFalse(plan["outcomes_read"])
        self.assertIn("not PPO", plan["statement"])
        self.assertEqual(plan["grid"]["declared_cross_product"], 9)
        # target 12 and buffer 15 are the defaults: that grid point is the baseline and is merged, not a second arm.
        self.assertEqual(plan["grid"]["distinct_arms_including_baseline"], 9)
        self.assertEqual(plan["grid"]["merged_duplicates"][0]["overrides"], {"energy_buffer_seconds": 15.0, "target_metal_income": 12.0})
        self.assertEqual([a["arm_id"] for a in plan["arms"]][0], "baseline")
        stage = plan["stages"]["selection"]
        self.assertEqual(stage["episode_count"], 9 * 2 * 2)  # arms x selection layouts x seeds
        self.assertEqual({e["layout"] for e in stage["episodes"]}, {"b-fwd", "b-rev"})
        self.assertEqual(plan["stages"]["held_out"]["episode_count_reserved"], 2 * 2 * 2)
        self.assertEqual(plan["stages"]["held_out"]["status"], "locked_until_selection")
        self.assertEqual(plan["anticipated"]["episodes"]["total"], 36 + 8)
        self.assertEqual(plan["anticipated"]["bytes"], 44 * 500_000)
        self.assertEqual(plan["anticipated"]["wall_seconds_conservative"], 11 * 900)
        self.assertEqual(plan["frozen"]["baseline_adaptive_economy"]["interval_ticks"], 90)
        self.assertFalse(plan["frozen"]["capture_replay"])
        files = sorted(p.name for p in (self.dir / "out").iterdir())
        self.assertEqual(files, ["paired-manifest.selection.json", "sweep-plan.json"])

    def test_selection_pair_manifest_is_accepted_by_the_comparison_tool(self):
        sweep.write_plan(self.write(), self.dir / "out")
        manifest = json.loads((self.dir / "out" / "paired-manifest.selection.json").read_text())
        parsed = cmp._parse_pairs(manifest, self.dir)
        self.assertEqual(len(parsed["pairs"]), 8 * 2 * 2)
        self.assertEqual({v["split"] for v in parsed["layouts"].values()}, {"selection"})
        self.assertIn("resolved_config.adaptive_economy.target_metal_income", parsed["intentional"])
        self.assertEqual(parsed["registered"]["horizon_tick"], 9000)

    def test_training_split_is_diagnostic_only(self):
        spec = make_spec(**{"evaluation__search_splits": ["training", "selection"]})
        spec["evaluation"]["seeds"]["training"] = [7]
        plan = sweep.write_plan(self._write_spec(spec), self.dir / "out")
        uses = {(e["split"], e["use"]) for e in plan["stages"]["selection"]["episodes"]}
        self.assertEqual(uses, {("training", "diagnostic_only"), ("selection", "choice")})
        self.assertNotIn("held_out", {e["split"] for e in plan["stages"]["selection"]["episodes"]})

    def _write_spec(self, spec):
        data = json.dumps(LAYOUTS, indent=1).encode()
        (self.dir / "layouts.json").write_bytes(data)
        spec["inputs"]["layout_manifest_sha256"] = hashlib.sha256(data).hexdigest()
        path = self.dir / "spec.json"
        path.write_text(json.dumps(spec), encoding="utf-8")
        return path

    def test_refuses_overwrite(self):
        path = self.write()
        sweep.write_plan(path, self.dir / "out")
        before = (self.dir / "out" / "sweep-plan.json").read_bytes()
        with self.assertRaises(sweep.PlanError) as caught:
            sweep.write_plan(path, self.dir / "out")
        self.assertEqual(caught.exception.code, "output_exists")
        self.assertEqual((self.dir / "out" / "sweep-plan.json").read_bytes(), before)

    def test_dedupes_identical_arms(self):
        spec = make_spec(grid={"target_metal_income": [12, 12.0, 14, 14.0], "max_defenses": [3]},
                         budget__max_cross_product=16)
        plan = sweep.write_plan(self._write_spec(spec), self.dir / "out")
        self.assertEqual([a["overrides"] for a in plan["arms"]], [{}, {"max_defenses": 3, "target_metal_income": 14.0}])
        self.assertEqual(plan["grid"]["declared_cross_product"], 4)
        self.assertEqual(len({a["config_hash"] for a in plan["arms"]}), len(plan["arms"]))

    def test_economy_defaults_match_the_rust_source(self):
        source = ROOT / "crates/ach-minibar/src/opening/economy.rs"
        if not source.exists():
            self.skipTest("Rust source not present")
        text = source.read_text(encoding="utf-8")
        block = text[text.index("impl Default for AdaptiveEconomyConfig"):]
        block = block[:block.index("impl AdaptiveEconomyConfig")]
        fields = text[text.index("pub struct AdaptiveEconomyConfig"):text.index("impl Default for AdaptiveEconomyConfig")]
        declared = set(re.findall(r"pub (\w+):", fields)) - {"safety"}
        self.assertEqual(declared, set(sweep.SWEEPABLE) | set(sweep.FIXED_DEFAULTS))
        for name, spec in sweep.SWEEPABLE.items():
            found = re.search(rf"{name}: ([0-9.]+)", block).group(1)
            self.assertEqual(float(found), float(spec[1]), name)
        for name, value in sweep.FIXED_DEFAULTS.items():
            self.assertIn(f"{name}: {str(value).lower()}", block)


class Refusals(Case):
    def test_excess_grid(self):
        too_many_axes = {k: [1] for k in ("interval_ticks", "max_expansions", "max_defenses", "max_power_topups", "target_metal_income")}
        self.refused("grid_too_large", self.write(grid=too_many_axes))
        self.refused("grid_too_large", self.write(grid={"target_metal_income": [1, 2, 3, 4, 5, 6, 7]}))
        # 4 x 4 = 16 fits the spec cap of 16 but not a tighter one.
        grid = {"target_metal_income": [8, 9, 10, 11], "energy_buffer_seconds": [5, 6, 7, 8]}
        self.refused("grid_too_large", self.write(grid=grid, budget__max_cross_product=15))
        self.refused("too_many_arms", self.write(grid=grid, budget__max_arms=10))

    def test_cross_product_cap_cannot_exceed_hard_ceiling(self):
        self.refused("invalid_value", self.write(budget__max_cross_product=1000))

    def test_budget_refusals_happen_before_writing(self):
        self.refused("budget_exceeded", self.write(budget__max_episodes=43))
        self.refused("budget_exceeded", self.write(budget__max_bytes=21_000_000))
        self.refused("budget_exceeded", self.write(budget__max_wall_seconds=9899))
        self.write(budget__max_episodes=44, budget__max_bytes=22_000_000, budget__max_wall_seconds=9900)
        sweep.write_plan(self.dir / "spec.json", self.dir / "tight")  # exactly at every cap is accepted

    def test_hard_ceilings_and_capture(self):
        self.refused("invalid_value", self.write(budget__max_parallel=5))
        self.refused("invalid_value", self.write(budget__episode_timeout_seconds=901))
        self.refused("invalid_value", self.write(budget__max_episodes=401))
        self.refused("capture_forbidden", self.write(evaluation__capture_replay=True))

    def test_split_and_reversal_leakage(self):
        def with_layouts(mutate):
            layouts = copy.deepcopy(LAYOUTS)
            mutate(layouts["layouts"])
            return self.write(layouts=layouts)

        self.refused("split_leakage", with_layouts(lambda l: l[4].update(family_id="fam-b")))  # family spans selection and held_out
        self.refused("split_leakage", with_layouts(lambda l: l[4].update(content_hash="h-b1")))  # identical content, new split
        self.refused("split_leakage", with_layouts(lambda l: l[5].update(split="selection")))  # reversal twin in another split
        self.refused("reversal_invalid", with_layouts(lambda l: l[5].update(family_id="fam-z")))
        self.refused("reversal_invalid", with_layouts(lambda l: l[5].update(reversal_of="c-rev")))
        self.refused("reversal_invalid", with_layouts(lambda l: l[5].update(reversal_of="nope")))
        self.refused("reversal_twin_missing", with_layouts(lambda l: l.pop()))
        self.refused("malformed_layouts", with_layouts(lambda l: l.append(dict(l[0]))))

    def test_held_out_cannot_be_searched_and_splits_must_exist(self):
        self.refused("held_out_in_search", self.write(evaluation__search_splits=["selection", "held_out"]))
        no_selection = {"layouts": [l for l in LAYOUTS["layouts"] if l["split"] != "selection"]}
        self.refused("split_empty", self.write(layouts=no_selection))
        no_held = {"layouts": [l for l in LAYOUTS["layouts"] if l["split"] != "held_out"]}
        self.refused("split_empty", self.write(layouts=no_held))

    def test_missing_reward_contract_and_unknown_fields(self):
        self.refused("reward_contract_missing", self.write(registered__reward_contract=DELETE))
        spec = make_spec()
        del spec["registered"]["reward_contract"]["temporal_scoring"]["weights"]["combat_hp"]
        self.refused("missing_field", self._spec_path(spec))
        spec = make_spec()
        spec["registered"]["reward_contract"]["selection"]["feasibility"].pop("jobs.rejected")
        self.refused("reward_contract_missing", self._spec_path(spec))
        spec = make_spec()
        spec["registered"]["reward_contract"]["selection"]["metric"] = "builder.productive_seconds"
        self.refused("invalid_value", self._spec_path(spec))
        spec = make_spec()
        spec["registered"]["reward_contract"]["selection"]["feasibility"]["made.up"] = 1
        self.refused("unknown_field", self._spec_path(spec))
        spec = make_spec()
        spec["registered"]["reward_contract"]["temporal_scoring"]["normalizers"]["usable_metal"] = 0
        self.refused("invalid_value", self._spec_path(spec))
        self.refused("unknown_field", self._spec_path({**make_spec(), "post_hoc_reward": 1}))
        self.refused("unknown_field", self.write(grid={"target_metal_income": [1], "bogus_scalar": [1]}))
        self.refused("not_sweepable", self.write(grid={"risk_priced_continuation": [True]}))
        self.refused("not_sweepable", self.write(grid={"safety": [1]}))
        self.refused("unknown_field", self.write(baseline__adaptive_economy={"mystery": 1}))
        self.refused("unknown_field", self.write(registered__reward_contract__selection__surprise=1))
        self.refused("declaration_required", self.write(declaration__learning_claim=True))
        self.refused("declaration_required", self.write(declaration__policy_kind="ppo"))

    def _spec_path(self, spec):
        data = json.dumps(LAYOUTS, indent=1).encode()
        (self.dir / "layouts.json").write_bytes(data)
        spec["inputs"] = {"layout_manifest": "layouts.json", "layout_manifest_sha256": hashlib.sha256(data).hexdigest()}
        path = self.dir / "spec.json"
        path.write_text(json.dumps(spec), encoding="utf-8")
        return path

    def test_invalid_scalar_values(self):
        self.refused("invalid_value", self.write(grid={"target_metal_income": [0]}))
        self.refused("invalid_value", self.write(grid={"interval_ticks": [301]}))
        self.refused("invalid_value", self.write(grid={"interval_ticks": [90.5]}))
        self.refused("invalid_value", self.write(grid={"energy_buffer_seconds": [-1]}))
        self.refused("invalid_value", self.write(grid={"max_one_way_seconds": [True]}))
        self.refused("invalid_value", self.write(grid={"max_defenses": [9]}))
        self.refused("invalid_value", self.write(grid={"target_metal_income": ["12"]}))


class FrozenInputs(Case):
    def test_changed_layout_manifest_hash_is_refused(self):
        path = self.write()
        layouts = copy.deepcopy(LAYOUTS)
        layouts["layouts"][2]["content_hash"] = "h-changed"
        (self.dir / "layouts.json").write_text(json.dumps(layouts))
        self.refused("input_hash_mismatch", path)

    def test_verify_detects_changed_spec_and_tampered_plan(self):
        path = self.write()
        plan = sweep.write_plan(path, self.dir / "out")
        self.assertEqual(sweep.verify_plan(self.dir / "out" / "sweep-plan.json", path)["plan_id"], plan["plan_id"])
        tampered = copy.deepcopy(plan)
        tampered["frozen"]["horizon_tick"] = 4500
        (self.dir / "tampered.json").write_text(json.dumps(tampered))
        with self.assertRaises(sweep.PlanError) as caught:
            sweep.verify_plan(self.dir / "tampered.json", path)
        self.assertEqual(caught.exception.code, "plan_stale")
        changed = json.loads(path.read_text())
        changed["registered"]["reward_contract"]["selection"]["min_improvement"] = 0.0  # post-hoc selection tweak
        path.write_text(json.dumps(changed))
        with self.assertRaises(sweep.PlanError) as caught:
            sweep.verify_plan(self.dir / "out" / "sweep-plan.json", path)
        self.assertEqual(caught.exception.code, "plan_stale")

    def test_frozen_identities_follow_the_inputs(self):
        a = sweep.build_plan(self.write())
        spec = make_spec()
        spec["registered"]["reward_contract"]["temporal_scoring"]["weights"]["combat_dps"] = 2.0
        b = sweep.build_plan(self._spec_path_from(spec))
        self.assertNotEqual(a["frozen"]["scoring_hash"], b["frozen"]["scoring_hash"])
        self.assertEqual(a["frozen"]["baseline_config_hash"], b["frozen"]["baseline_config_hash"])
        self.assertNotEqual(a["plan_id"], b["plan_id"])

    def _spec_path_from(self, spec):
        data = json.dumps(LAYOUTS, indent=1).encode()
        (self.dir / "layouts.json").write_bytes(data)
        spec["inputs"] = {"layout_manifest": "layouts.json", "layout_manifest_sha256": hashlib.sha256(data).hexdigest()}
        path = self.dir / "spec2.json"
        path.write_text(json.dumps(spec))
        return path


class Determinism(Case):
    def test_repeat_generation_is_byte_identical_and_order_independent(self):
        path = self.write()
        sweep.write_plan(path, self.dir / "one")
        sweep.write_plan(path, self.dir / "two")
        reordered = make_spec(grid={"energy_buffer_seconds": [20, 10, 15], "target_metal_income": [16, 8, 12]})
        reordered["inputs"]["layout_manifest_sha256"] = json.loads(path.read_text())["inputs"]["layout_manifest_sha256"]
        other = self.dir / "spec_reordered.json"
        other.write_text(json.dumps(reordered))
        sweep.write_plan(other, self.dir / "three")
        for name in ("sweep-plan.json", "paired-manifest.selection.json"):
            first = (self.dir / "one" / name).read_bytes()
            self.assertEqual(first, (self.dir / "two" / name).read_bytes())
        self.assertEqual((self.dir / "one" / "paired-manifest.selection.json").read_bytes(),
                         (self.dir / "three" / "paired-manifest.selection.json").read_bytes(), "axis and value order must not change the pairs")
        one = json.loads((self.dir / "one" / "sweep-plan.json").read_text())
        three = json.loads((self.dir / "three" / "sweep-plan.json").read_text())
        for plan in (one, three):  # only the spec file's own bytes (listing order) differ
            plan["inputs"].pop("spec_sha256")
            plan.pop("plan_id")
        self.assertEqual(one, three)

    def test_plan_has_no_paths_or_clock(self):
        text = (lambda p: (sweep.write_plan(p, self.dir / "o"), (self.dir / "o" / "sweep-plan.json").read_text())[1])(self.write())
        self.assertNotIn(str(self.dir), text)
        self.assertNotRegex(text, r"20\d\d-\d\d-\d\dT")


class HeldOutStage(Case):
    def test_one_shot_finalist(self):
        path = self.write()
        plan = sweep.write_plan(path, self.dir / "out")
        plan_path = self.dir / "out" / "sweep-plan.json"
        finalist = plan["arms"][1]["arm_id"]
        manifest = sweep.write_held_out(plan_path, path, finalist, self.dir / "ho")
        self.assertEqual(manifest["finalist_arm"]["arm_id"], finalist)
        self.assertEqual({l["id"] for l in manifest["layouts"]}, {"c-fwd", "c-rev"})
        self.assertEqual({l["split"] for l in manifest["layouts"]}, {"held_out"})
        self.assertEqual(len(manifest["pairs"]), 2 * 2)
        self.assertEqual(len(cmp._parse_pairs(manifest, self.dir)["pairs"]), 4)
        with self.assertRaises(sweep.PlanError) as caught:
            sweep.write_held_out(plan_path, path, plan["arms"][2]["arm_id"], self.dir / "ho2")
        self.assertEqual(caught.exception.code, "held_out_already_used")
        self.assertFalse((self.dir / "ho2").exists())

    def test_unknown_or_baseline_finalist_refused(self):
        path = self.write()
        sweep.write_plan(path, self.dir / "out")
        for arm in ("baseline", "arm-ffffffffff"):
            with self.assertRaises(sweep.PlanError) as caught:
                sweep.write_held_out(self.dir / "out" / "sweep-plan.json", path, arm, self.dir / f"ho-{arm}")
            self.assertEqual(caught.exception.code, "unknown_arm")
        self.assertFalse((self.dir / "out" / "held-out-lock.json").exists())


class Cli(Case):
    def run_cli(self, *args):
        return subprocess.run([sys.executable, str(HERE / "opening_sweep_plan.py"), *map(str, args)], capture_output=True, text=True)

    def test_plan_verify_and_refusal_exit_codes(self):
        path = self.write()
        done = self.run_cli("plan", "--spec", path, "--out", self.dir / "out")
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertIn("no simulator", done.stdout)
        self.assertEqual(self.run_cli("verify", "--plan", self.dir / "out" / "sweep-plan.json", "--spec", path).returncode, 0)
        again = self.run_cli("plan", "--spec", path, "--out", self.dir / "out")
        self.assertEqual(again.returncode, 1)
        self.assertIn("output_exists", again.stderr)


if __name__ == "__main__":
    unittest.main()
