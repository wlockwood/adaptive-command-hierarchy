#!/usr/bin/env python3
from __future__ import annotations

import json
from pathlib import Path
import sys
import tempfile
import unittest

TOOLS_DIR = Path(__file__).resolve().parent
if str(TOOLS_DIR) not in sys.path:
    sys.path.insert(0, str(TOOLS_DIR))

import probe_raid_plan_masks as prpm
from overnight_fixed_training import persist, sha


class ProbeRaidPlanMasksTests(unittest.TestCase):
    def test_stage_masked_scenario_sets_mask_and_resolves_relative_asset_paths(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            inputs = root / "inputs"
            train_dir = root / "train"
            inputs.mkdir()
            train_dir.mkdir()
            (inputs / "catalog.json").write_text("{}", encoding="utf-8")
            (inputs / "map.json").write_text("{}", encoding="utf-8")
            src = train_dir / "0000.json"
            src.write_text(
                json.dumps(
                    {
                        "catalog_path": "../inputs/catalog.json",
                        "map_path": "../inputs/map.json",
                        "bots": [{"mission": "raid"}, {"mission": "defend"}],
                    }
                ),
                encoding="utf-8",
            )

            staged = prpm.stage_masked_scenario(src, root / "staged", "assault_only")
            data = json.loads(staged.read_text(encoding="utf-8"))
            self.assertEqual(data["bots"][0]["raid_plan_mask"], "assault_only")
            self.assertNotIn("raid_plan_mask", data["bots"][1])
            self.assertEqual(Path(data["catalog_path"]), (inputs / "catalog.json").resolve())
            self.assertEqual(Path(data["map_path"]), (inputs / "map.json").resolve())

            staged_default = prpm.stage_masked_scenario(src, root / "staged", "default")
            default_data = json.loads(staged_default.read_text(encoding="utf-8"))
            self.assertNotIn("raid_plan_mask", default_data["bots"][0])

    def test_classify_mask_probe_distinguishes_selector_recovery_from_executor_inert(self):
        inert_arm = {"success": False, "losses": 0, "target_damage": 0.0, "score": 11.9, "actor_reason": "evidence_unavailable"}
        win_arm = {"success": True, "losses": 1, "target_damage": 1.0, "score": 1030.0, "actor_reason": "objective_met"}
        fail_active = {"success": False, "losses": 4, "target_damage": 0.5, "score": 12.0, "actor_reason": "lost_force"}

        self.assertEqual(
            prpm.classify_mask_probe({"all": {"initial": inert_arm, "winner": inert_arm}, "assault_only": {"initial": inert_arm, "winner": inert_arm}}),
            "executor_or_scenario_inert_across_all_masks",
        )
        self.assertEqual(
            prpm.classify_mask_probe({"all": {"initial": inert_arm, "winner": inert_arm}, "assault_only": {"initial": win_arm, "winner": inert_arm}}),
            "selector_inert_activated_by_assault_only",
        )
        self.assertEqual(
            prpm.classify_mask_probe({"all": {"initial": win_arm, "winner": fail_active}, "assault_only": {"initial": win_arm, "winner": win_arm}}),
            "selector_regression_recovered_by_assault_only",
        )

    def test_discover_raid_probe_cases_finds_inert_and_flipped_raids(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            lane = root / "lanes" / "lane-00"
            final = lane / "final"
            scen_dir = lane / "frozen" / "panels" / "final" / "train"
            panel_manifest_dir = lane / "frozen" / "panels" / "final"
            scen_dir.mkdir(parents=True)
            final.mkdir(parents=True)

            init_pol = lane / "frozen" / "initial-actor.json"
            win_pol = final / "winner.json"
            persist(init_pol, {"parameters": [0.1]})
            persist(win_pol, {"parameters": [0.2]})

            panel_rows = []
            case_meta = []
            for idx, (mission, init_res, win_res) in enumerate(
                [
                    ("raid", (False, 0, 0.0), (False, 0, 0.0)),      # inert raid -> include
                    ("raid", (True, 1, 1.0), (False, 3, 0.4)),       # flipped raid -> include
                    ("defend", (True, 0, 0.0), (True, 0, 0.0)),      # defend -> skip
                ]
            ):
                sp = scen_dir / f"{idx:04d}.json"
                persist(sp, {"case": idx, "bots": [{"mission": mission}, {"mission": "defend"}]})
                sc_sha = sha(sp)
                seed = 100 + idx
                panel_rows.append({"path": str(sp), "sha256": sc_sha, "seed": seed, "horizon_ticks": 3600})
                case_meta.append({"generation_seed": seed, "terrain": "choke", "initial_squad_counts": [1, 2], "mobile_counts": [1, 3]})
                for arm_idx, (arm_name, pol, (ok, losses, td)) in enumerate([("initial", init_pol, init_res), ("winner", win_pol, win_res)]):
                    aid = f"a{idx * 2 + arm_idx + 1:09d}"
                    persist(final / f"{aid}-request.json", {"policy": str(pol), "scenario": str(sp), "seed": seed, "side": 0})
                    rdir = final / f"{aid}-result"
                    rdir.mkdir()
                    persist(
                        rdir / "result.json",
                        {
                            "score": 1020.0 if ok else 11.0,
                            "success": ok,
                            "requested_mission": mission,
                            "native_ticks": 1000,
                            "bundle_inputs": [{"role": "pipeline_scenario", "sha256": sc_sha}],
                            "outcome": {"mission": mission, "losses": losses, "raid_target_damage_fraction": td, "actor_reason": "objective_met" if ok else "evidence_unavailable"},
                        },
                    )

            persist(lane / "manifest.json", {"panels": {"final": panel_rows}})
            persist(panel_manifest_dir / "manifest.json", {"cases": case_meta})

            found = prpm.discover_raid_probe_cases(root)
            self.assertEqual([c["case_index"] for c in found], [0, 1])
            self.assertEqual(found[0]["category"], "both_inert")
            self.assertEqual(found[1]["category"], "success_to_failure")
            self.assertEqual(found[0]["terrain"], "choke")

    def test_stage_masked_scenario_remediate_choke_and_rally_fixes_rally_navigation_and_shelf(self):
        import movement_terrain

        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            inputs = root / "inputs"
            train_dir = root / "train"
            inputs.mkdir()
            train_dir.mkdir()
            (inputs / "catalog.json").write_text("{}", encoding="utf-8")

            # 17 cols x 9 rows (width=2048, depth=1024, step=128): mid=1024.
            # Central wall at x=1024 (abs(x-mid)<=192) -> height 300; off-wall shelf at x=640 (abs(x-mid)=384>192) -> height 300.
            cols, rows, step = 17, 9, 128
            vals = []
            for z_idx in range(rows):
                for x_idx in range(cols):
                    x = x_idx * step
                    if abs(x - 1024) <= 128 and z_idx < 4:
                        vals.append(300)
                    elif abs(x - 640) <= 128 and 3 <= z_idx <= 5:
                        vals.append(300)
                    else:
                        vals.append(0)
            heights = {"cols": cols, "rows": rows, "origin_x": 0, "origin_z": 0, "step_x": step, "step_z": step, "values": vals}
            map_doc = {
                "source_version": 1,
                "map_name": "ACH procedural choke",
                "width": 2048,
                "depth": 1024,
                "heights": heights,
                "passability": movement_terrain.passability_from_height(heights, {"BOT", "TANK3"}),
                "water_level": 0,
                "static_blockers": [],
                "metal_nodes": [],
                "continuous_metal": None,
                "geothermal_nodes": [],
                "wind_min": 0,
                "wind_max": 0,
                "tidal": 0,
                "content_hash": "authored-sha256:placeholder",
            }
            (inputs / "map.json").write_text(json.dumps(map_doc), encoding="utf-8")

            src = train_dir / "0000.json"
            src.write_text(
                json.dumps(
                    {
                        "catalog_path": "../inputs/catalog.json",
                        "map_path": "../inputs/map.json",
                        "spawns": [
                            {"side": 0, "name": "mobile-0-0", "position": {"x": 240.0, "z": 512.0}},
                            {"side": 0, "name": "mobile-0-1", "position": {"x": 272.0, "z": 512.0}},
                            {"side": 1, "name": "protected-asset", "position": {"x": 1800.0, "z": 512.0}},
                        ],
                        "bots": [
                            {"mission": "raid", "platoon_policy": "coordinated", "rally": {"x": 1800, "z": 512}},
                            {"mission": "defend", "platoon_policy": "legacy", "rally": {"x": 1800, "z": 512}},
                        ],
                    }
                ),
                encoding="utf-8",
            )

            staged = prpm.stage_masked_scenario(
                src, root / "staged", "assault_only", remediate_choke_and_rally=True
            )
            scen = json.loads(staged.read_text(encoding="utf-8"))
            self.assertEqual(scen["bots"][0]["terrain_navigation"], "shortest")
            self.assertNotIn("terrain_navigation", scen["bots"][1])
            self.assertEqual(scen["bots"][0]["rally"], {"x": 256, "z": 512})
            self.assertEqual(scen["bots"][1]["rally"], {"x": 1800, "z": 512})

            rem_map = json.loads(Path(scen["map_path"]).read_text(encoding="utf-8"))
            rem_vals = rem_map["heights"]["values"]
            # Off-wall shelf at x=640 (x_idx=5, z_idx=4) is capped to 160; central wall at x=1024 (x_idx=8, z_idx=1) remains 300.
            self.assertEqual(rem_vals[4 * cols + 5], 160)
            self.assertEqual(rem_vals[1 * cols + 8], 300)
            layers = {l["movement_class"]: l["passable"] for l in rem_map["passability"]}
            self.assertTrue(any(b and not t for b, t in zip(layers["BOT"], layers["TANK3"])))


if __name__ == "__main__":
    unittest.main()
