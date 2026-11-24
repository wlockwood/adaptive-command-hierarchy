#!/usr/bin/env python3
from __future__ import annotations

import contextlib
import copy
import io
import json
from pathlib import Path
import sys
import tempfile
import unittest

TOOLS_DIR = Path(__file__).resolve().parent
if str(TOOLS_DIR) not in sys.path:
    sys.path.insert(0, str(TOOLS_DIR))

import prepare_versioned_evaluation as planner


def _base_components() -> dict:
    return {
        "strategy": {
            "id": "strat-heur",
            "version": "v1",
            "kind": "scripted",
            "observation_schema": "obs-v2",
            "construction_contract": "con-v1",
            "required_capabilities": ["supply_economy"],
        },
        "operations": {
            "id": "ops-heur",
            "version": "v1",
            "kind": "scripted",
            "observation_schema": "obs-v2",
            "construction_contract": "con-v1",
            "required_capabilities": ["sector_orders"],
        },
        "team": {
            "id": "team-heur",
            "version": "v1",
            "kind": "scripted",
            "observation_schema": "obs-v2",
            "construction_contract": "con-v1",
        },
        "platoon": {
            "id": "platoon-base",
            "version": "v1",
            "kind": "scripted",
            "observation_schema": "obs-v2",
            "action_schema": "modes-v2",
            "construction_contract": "con-v1",
        },
        "executor": {
            "id": "exec-5mode",
            "version": "v2",
            "kind": "scripted",
            "observation_schema": "obs-v2",
            "construction_contract": "con-v1",
        },
        "adapter": {
            "id": "minibar-adapter",
            "version": "v2",
            "kind": "scripted",
            "observation_schema": "obs-v2",
            "construction_contract": "con-v1",
        },
    }


def _base_spec() -> dict:
    base_comps = _base_components()
    learned_comps = copy.deepcopy(base_comps)
    learned_comps["platoon"] = {
        "id": "platoon-ppo",
        "version": "v3",
        "kind": "learned",
        "artifact_sha256": "a" * 64,
        "observation_schema": "obs-v2",
        "action_schema": "modes-v2",
        "construction_contract": "con-v1",
    }

    surroundings = {k: v for k, v in base_comps.items() if k != "platoon"}
    return {
        "mode": "isolated_tier",
        "candidate_tier": "platoon",
        "world": {
            "scenario_version": "scen-v3",
            "map_version": "map-v2",
            "catalog_version": "cat-v4",
            "reward_version": "resource_value_v1",
            "supported_observation_schemas": ["obs-v2"],
            "supported_action_schemas": ["modes-v2"],
            "supported_construction_contracts": ["con-v1"],
            "supported_capabilities": ["supply_economy", "sector_orders"],
        },
        "frozen_surroundings": surroundings,
        "bundles": [
            {"id": "baseline-platoon", "version": "1.0.0", "components": base_comps},
            {"id": "candidate-ppo", "version": "1.0.1", "components": learned_comps},
        ],
        "splits": {
            "train": [{"id": "tr-01", "sha256": "1" * 64}],
            "development": [{"id": "dev-01", "sha256": "2" * 64}],
            "final": [{"id": "fin-01", "sha256": "3" * 64}],
        },
        "seeds": [101, 202],
        "budget": {"max_jobs": 24, "max_episodes": 24},
        "matchups": [
            {"arm_a": "candidate-ppo@1.0.1", "arm_b": "baseline-platoon@1.0.0"}
        ],
    }


class TestPrepareVersionedEvaluation(unittest.TestCase):
    def test_empty_supported_action_schema_list_refuses_declared_actions(self):
        spec = _base_spec()
        spec["world"]["supported_action_schemas"] = []
        spec["bundles"][1]["components"]["platoon"]["action_schema"] = "unsupported-v999"
        with self.assertRaisesRegex(ValueError, "unsupported action_schema"):
            planner.plan_matchups(spec)

    def test_isolated_tier_deterministic_mirrored_pairing_across_independent_splits(self):
        spec = _base_spec()
        plan1 = planner.plan_matchups(spec)
        # Reorder inputs to prove deterministic planning independent of input order.
        reordered = copy.deepcopy(spec)
        reordered["seeds"] = [202, 101]
        reordered["bundles"] = list(reversed(reordered["bundles"]))
        plan2 = planner.plan_matchups(reordered)

        self.assertEqual(plan1["schema"], planner.SCHEMA)
        self.assertFalse(plan1["launched"])
        self.assertFalse(plan1["promotion"])
        self.assertEqual(plan1["mode"], "isolated_tier")
        self.assertEqual(plan1["candidate_tier"], "platoon")
        # 3 splits * 1 scenario * 2 seeds = 6 pairs * 2 mirrored sides = 12 jobs
        self.assertEqual(plan1["budget"]["planned_pairs"], 6)
        self.assertEqual(plan1["budget"]["planned_jobs"], 12)
        self.assertEqual(plan1["jobs"], plan2["jobs"])
        self.assertEqual(plan1["pairs"], plan2["pairs"])

        # Verify every pair has balanced AB and BA side assignments on same scenario + seed.
        by_pair: dict[str, list[dict]] = {}
        for job in plan1["jobs"]:
            by_pair.setdefault(job["pair_id"], []).append(job)
        self.assertEqual(len(by_pair), 6)
        for pair_jobs in by_pair.values():
            self.assertEqual(len(pair_jobs), 2)
            ab, ba = pair_jobs
            self.assertEqual(ab["scenario_id"], ba["scenario_id"])
            self.assertEqual(ab["seed"], ba["seed"])
            self.assertEqual(ab["side_0_bundle"], ba["side_1_bundle"])
            self.assertEqual(ab["side_1_bundle"], ba["side_0_bundle"])

    def test_full_system_mode_allows_distinct_multi_tier_bundles(self):
        spec = _base_spec()
        spec["mode"] = "full_system"
        spec.pop("candidate_tier")
        spec.pop("frozen_surroundings")
        # Vary strategy + ops + platoon in bundle B for genuine full-system competition.
        spec["bundles"][1]["components"]["strategy"]["version"] = "v2"
        spec["bundles"][1]["components"]["operations"]["version"] = "v2"

        plan = planner.plan_matchups(spec)
        self.assertEqual(plan["mode"], "full_system")
        self.assertEqual(plan["candidate_tier"], "full_system")
        self.assertEqual(plan["frozen_surroundings"], {})
        self.assertEqual(plan["budget"]["planned_jobs"], 12)

    def test_refuses_compatibility_contract_and_isolated_surroundings_mismatches(self):
        # Unsupported observation schema
        bad_obs = _base_spec()
        bad_obs["bundles"][1]["components"]["platoon"]["observation_schema"] = "obs-v99-unsupported"
        with self.assertRaisesRegex(ValueError, "unsupported observation_schema"):
            planner.plan_matchups(bad_obs)

        # Unsupported construction contract
        bad_con = _base_spec()
        bad_con["bundles"][0]["components"]["adapter"]["construction_contract"] = "con-v99"
        with self.assertRaisesRegex(ValueError, "unsupported construction_contract"):
            planner.plan_matchups(bad_con)

        # Missing capability
        bad_cap = _base_spec()
        bad_cap["bundles"][1]["components"]["operations"]["required_capabilities"] = ["nuke_silo"]
        with self.assertRaisesRegex(ValueError, "unsupported capabilities"):
            planner.plan_matchups(bad_cap)

        # Changed frozen surrounding component under isolated_tier
        bad_surr = _base_spec()
        bad_surr["bundles"][1]["components"]["executor"]["version"] = "v3"
        with self.assertRaisesRegex(ValueError, "differs from frozen surroundings"):
            planner.plan_matchups(bad_surr)

    def test_refuses_split_leakage_and_active_campaign_heldout_matchmaking(self):
        overlap_id = _base_spec()
        overlap_id["splits"]["final"].append({"id": "tr-01", "sha256": "9" * 64})
        with self.assertRaisesRegex(ValueError, "split leakage"):
            planner.plan_matchups(overlap_id)

        overlap_sha = _base_spec()
        overlap_sha["splits"]["development"].append({"id": "dev-02", "sha256": "3" * 64})
        with self.assertRaisesRegex(ValueError, "split leakage"):
            planner.plan_matchups(overlap_sha)

        heldout_mm = _base_spec()
        heldout_mm["matchmaking"] = {"uses_heldout_outcomes": True}
        with self.assertRaisesRegex(ValueError, "held-out outcomes"):
            planner.plan_matchups(heldout_mm)

        active_camp = _base_spec()
        active_camp["matchmaking"] = {
            "active_campaigns": [{"id": "camp-active", "terminal": False, "heldout_exposed": True}]
        }
        with self.assertRaisesRegex(ValueError, "cannot expose held-out outcomes"):
            planner.plan_matchups(active_camp)

    def test_refuses_duplicate_jobs_and_budget_exceeded(self):
        dup = _base_spec()
        dup["matchups"].append(copy.deepcopy(dup["matchups"][0]))
        with self.assertRaisesRegex(ValueError, "duplicate job detected"):
            planner.plan_matchups(dup)

        over = _base_spec()
        over["budget"] = {"max_jobs": 4, "max_episodes": 4}
        with self.assertRaisesRegex(ValueError, "exceed max_jobs"):
            planner.plan_matchups(over)

    def test_write_plan_package_cli_creates_new_unlaunched_package_and_refuses_overwrite(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            spec_path = root / "spec.json"
            spec_path.write_text(json.dumps(_base_spec()), encoding="utf-8")
            out_dir = root / "planned_eval"

            with contextlib.redirect_stdout(io.StringIO()):
                rc = planner.main([str(spec_path), "--out", str(out_dir)])
            self.assertEqual(rc, 0)
            self.assertTrue((out_dir / "manifest.json").is_file())
            self.assertTrue((out_dir / "contract.json").is_file())
            self.assertTrue((out_dir / "PLAN.md").is_file())

            contract = json.loads((out_dir / "contract.json").read_text(encoding="utf-8"))
            self.assertFalse(contract["launched"])
            self.assertTrue(contract["explicit_start_required"])

            with self.assertRaisesRegex(ValueError, "already exists"):
                planner.write_plan_package(_base_spec(), out_dir)


if __name__ == "__main__":
    unittest.main()
