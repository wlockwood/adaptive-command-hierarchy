"""ACH-1203: offline construction contracts for the realized terrain-choice curriculum slice.

These tests prove generator invariants only. Nothing here qualifies native feasibility, pressure, headroom or a
teaching label, and no preview, native process, World, Cargo or training is used."""
import ast
import copy
import importlib.util
import json
import math
from pathlib import Path
import sys
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[1]
spec = importlib.util.spec_from_file_location("ptcc", ROOT / "tools/prepare_terrain_choice_curriculum.py")
gen = importlib.util.module_from_spec(spec)
sys.modules["ptcc"] = gen
spec.loader.exec_module(gen)


def small(tmp, name, **kw):
    counts = {s: 1 for s in gen.curriculum.SPLITS}
    return gen.build(Path(tmp) / name, cases_per_ancestry=counts, **kw)


class FullSlice(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.tmp = tempfile.TemporaryDirectory()
        cls.out = Path(cls.tmp.name) / "full"
        cls.manifest = gen.build(cls.out)
        cls.units = gen.base.read(gen.CATALOG)["unit_catalog"]

    @classmethod
    def tearDownClass(cls):
        cls.tmp.cleanup()

    def test_realized_and_deferred_families_are_named(self):
        m = self.manifest
        self.assertEqual(set(m["realized_families"]), set(gen.REALIZED))
        self.assertEqual(set(m["not_yet_realized"]), set(gen.DEFERRED))
        self.assertEqual({c["family"] for c in m["cases"]}, set(gen.REALIZED))
        self.assertEqual(len(m["cases"]), 218)

    def test_ancestry_and_seed_disjoint_splits(self):
        by_ancestry = {}
        for c in self.manifest["cases"]:
            by_ancestry.setdefault(c["ancestry"], set()).add(c["split"])
        self.assertTrue(all(len(v) == 1 for v in by_ancestry.values()), by_ancestry)
        seeds = [c["seed"] for c in self.manifest["cases"]]
        self.assertEqual(len(seeds), len(set(seeds)))
        lo, hi = gen.curriculum.SEED_RANGE
        self.assertTrue(all(lo <= s <= hi for s in seeds))
        training = {a for c in self.manifest["cases"] if c["split"] in ("optimization", "validation") for a in [c["ancestry"]]}
        assessment = {c["ancestry"] for c in self.manifest["cases"] if c["split"] == "assessment"}
        self.assertFalse(training & assessment)

    def test_controls_and_variable_force_are_present(self):
        cases = self.manifest["cases"]
        retention = [c for c in cases if c["split"] == "retention"]
        self.assertTrue(any(c["family"] == "flat_control" for c in retention))
        self.assertTrue(any(c["family"] == "large_force_gate" and c["force_units_per_side"] >= 41 for c in retention))
        forces = {c["force_units_per_side"] for c in cases}
        self.assertNotEqual(forces, {20})
        self.assertGreater(len(forces), 20)
        self.assertGreaterEqual(max(forces), 200)
        self.assertEqual({c["orientation"] for c in cases}, set(gen.curriculum.ORIENTATIONS))

    def test_every_case_is_admitted_and_never_a_label_or_claim(self):
        for c in self.manifest["cases"]:
            self.assertEqual(c["admission"]["problems"], [], c["id"])
            self.assertIn("UNKNOWN", c["admission"]["checks"]["geometry_status"])
            self.assertFalse(c["positive_teaching_label"])
            self.assertEqual((c["native_feasibility"], c["pressure"], c["headroom"]), ("unknown",) * 3)
            self.assertIn("NOT balanced", c["resource_parity"])
            self.assertTrue(c["alternatives"]["short"] and c["alternatives"]["long"])

    def test_files_parse_and_spawns_are_clear_and_standing_on_passable_ground(self):
        for c in self.manifest["cases"][::3]:
            scenario = gen.base.read(self.out / c["file"])
            terrain = gen.base.read(self.out / "inputs" / c["map_file"])
            self.assertEqual(scenario["map_path"], "../inputs/" + c["map_file"])
            gen.base.validate_layout(scenario["spawns"], self.units, scenario["map_size"])
            layers = {l["movement_class"]: l for l in terrain["passability"]}
            self.assertTrue(set(c["selected_movement_layers"]) | set(c["reference_movement_layers"]) <= set(layers))
            for s in scenario["spawns"]:
                cls = (self.units[s["definition"]].get("movement_class") or "").upper()
                if cls in layers:
                    self.assertTrue(gen.passable_at(layers[cls], (s["position"]["x"], s["position"]["z"])), (c["id"], s["name"]))
            self.assertEqual([b["mission"] for b in scenario["bots"]],
                             ["hold", "hold"] if c["threat_pattern"] == "quiet_choke_defense" else ["raid", "defend"])
            self.assertTrue(all("terrain_navigation" not in b for b in scenario["bots"]))
            self.assertTrue(all(v["sight"] == v["radar"] == 0 for v in scenario["sensors"]))

    def test_large_gate_is_narrower_than_the_formation_for_constrained_classes(self):
        gates = [c for c in self.manifest["cases"] if c["family"] == "large_force_gate"]
        self.assertTrue(gates)
        for c in gates:
            terrain = gen.base.read(self.out / "inputs" / c["map_file"])
            layers = {layer["movement_class"]: layer for layer in terrain["passability"]}
            for cls, width in c["admission"]["checks"]["measured_gate_free_width_by_class"].items():
                self.assertGreaterEqual(width, gen.STEP)
                if not all(layers[cls]["passable"]) and c["force_units_per_side"] >= 41:
                    self.assertLess(width, c["formation_width"], (c["id"], cls))
            self.assertTrue(all(c["admission"]["checks"]["alternative_clear_by_attacker_class"]["long"].values()))

    def test_hill_decoy_has_no_sensor_or_fire_value_for_the_goal(self):
        hills = [c for c in self.manifest["cases"] if c["family"] == "hill_decoy"]
        self.assertTrue(hills)
        for c in hills:
            ch = c["admission"]["checks"]
            need = c["stations"][0]["no_value_distance_required"]
            self.assertGreater(ch["decoy_to_objective"], need)
            self.assertGreater(ch["decoy_to_short_route"], need)
            self.assertGreater(c["stations"][0]["elevation"], 0)
            self.assertTrue(all(all(v.values()) for v in ch["alternative_clear_by_attacker_class"].values()), c["id"])

    def test_double_exit_has_two_separated_stations_and_both_routes_clear(self):
        for c in [c for c in self.manifest["cases"] if c["family"] == "double_exit_choke"]:
            self.assertEqual(len(c["stations"]), 2)
            self.assertGreaterEqual(c["admission"]["checks"]["exit_separation"], 4 * gen.STEP)
            self.assertGreaterEqual(len(c["walls"]), 2)  # at least the entry pass and the exit wall
            self.assertTrue(all(all(v.values()) for v in c["admission"]["checks"]["alternative_clear_by_attacker_class"].values()))

    def test_new_families_keep_geometry_and_measured_limits_visible(self):
        for c in self.manifest["cases"]:
            checks = c["admission"]["checks"]
            if c["family"] == "ridge_overwatch":
                self.assertTrue(checks["source_weapon_distance_coverage"])
                self.assertTrue(checks["source_sight_distance_coverage"])
                self.assertIn("unknown", checks["sensor_fire_gain"])
            if c["family"] == "own_structure_lane":
                self.assertEqual(checks["own_body_clear_alternatives"], {"short": False, "long": True})
                cfg = gen.base.read(self.out / c["file"])
                bodies = [s for s in cfg["spawns"] if s["name"].startswith("lane-body-")]
                self.assertEqual(len(bodies), 2)
                self.assertTrue(all(s["side"] == 0 for s in bodies))
            if c["family"] == "canyon_staged":
                self.assertEqual(c["stations"][0]["role"], "stage_before_crossing")
                self.assertIn("staging_intent_applicable", checks)
            if c["family"] == "choke_with_bypass":
                self.assertTrue(all(checks["alternative_clear_by_attacker_class"]["long"].values()))

    def test_quiet_controls_have_actual_typed_hold_occupation_contracts(self):
        quiet = [c for c in self.manifest["cases"] if c["threat_pattern"] == "quiet_choke_defense"]
        self.assertTrue(quiet)
        for c in quiet:
            cfg = gen.base.read(self.out / c["file"])
            self.assertEqual([b["mission"] for b in cfg["bots"]], ["hold", "hold"])
            self.assertEqual(cfg["mission_targets"], [None, None])
            self.assertEqual(gen.validate_role_contracts(cfg, c), [])
            for role in c["role_contracts"]:
                self.assertEqual((role["mission"], role["success_kind"]), ("hold", "occupy_until"))
                self.assertFalse(role["requires_pressure"])
                self.assertEqual(role["until_tick"], cfg["max_ticks"])
            self.assertFalse(c["admission"]["checks"]["quiet_control_has_attack_order"])
            self.assertFalse(c["admission"]["checks"]["quiet_control_has_remote_contact_sensor"])
            self.assertFalse(c["admission"]["checks"]["quiet_initial_nominal_range_overlap"])
            self.assertEqual(c["pressure"], "unknown")
            self.assertFalse(c["positive_teaching_label"])

    def test_quiet_role_admission_rejects_raid_target_or_wrong_occupation_region(self):
        c = next(c for c in self.manifest["cases"] if c["threat_pattern"] == "quiet_choke_defense")
        cfg = gen.base.read(self.out / c["file"])
        for mutation in ("raid", "target", "region", "spawn"):
            changed = copy.deepcopy(cfg)
            if mutation == "raid": changed["bots"][0]["mission"] = "raid"
            if mutation == "target": changed["mission_targets"][0] = "protected-asset"
            if mutation == "region": changed["bots"][0]["region"]["radius"] += 1
            if mutation == "spawn":
                spawn = next(s for s in changed["spawns"] if s["name"].startswith("mobile-0-"))
                spawn["position"] = {"x": -10000, "z": -10000}
            self.assertTrue(gen.validate_role_contracts(changed, c), mutation)

    def test_outputs_are_hash_bound(self):
        for name, digest in self.manifest["outputs"].items():
            self.assertEqual(gen.base.digest((self.out / name).read_bytes()), digest, name)
        self.assertEqual(self.manifest["source_sha256"]["curriculum"], gen.base.digest((ROOT / "tools/terrain_choice_curriculum.py").read_bytes()))


class Isometry(unittest.TestCase):
    def test_orientation_preserves_passability_and_is_exact_on_nodes(self):
        size = {"x": 2048, "z": 1280}
        g = gen.Grid(size)
        g.fill_rect(768, 1024, 0, 640, gen.WALL_RELIEF)
        counts = {}
        for orientation in gen.curriculum.ORIENTATIONS:
            heights = g.oriented_heights(orientation)
            osize = gen.map_size(size, orientation)
            self.assertEqual((heights["cols"] - 1) * gen.STEP, osize["x"])
            self.assertEqual((heights["rows"] - 1) * gen.STEP, osize["z"])
            layer = gen.base.movement.passability_from_height(heights, ["BOT2"])[0]
            counts[orientation] = sum(layer["passable"])
            self.assertEqual(sorted(heights["values"]), sorted(v for row in g.h for v in row))
        self.assertEqual(len(set(counts.values())), 1, counts)

    def test_point_map_matches_node_map(self):
        size = {"x": 2048, "z": 1280}
        cols = size["x"] // gen.STEP
        for orientation in gen.curriculum.ORIENTATIONS:
            for c, r in ((0, 0), (3, 2), (cols, 4)):
                point = gen.map_point((c * gen.STEP, r * gen.STEP), size, orientation)
                node = gen.map_node(c, r, cols, orientation)
                self.assertEqual(point, (node[0] * gen.STEP, node[1] * gen.STEP), orientation)

    def test_boundary_points_are_checked_against_every_touching_cell(self):
        layer = {"cols": 2, "rows": 1, "passable": [True, False]}
        self.assertTrue(gen.passable_at(layer, (64.0, 64.0)))
        self.assertFalse(gen.passable_at(layer, (128.0, 64.0)))  # on the edge of a blocked cell


class Slice(unittest.TestCase):
    def test_native_default_bot_and_spawn_build_menu_class_closure_are_emitted(self):
        case = next(c for c in gen.curriculum.build(1054) if c["family"] == "choke_with_bypass")
        units = gen.base.read(gen.CATALOG)["unit_catalog"]
        scenario, terrain, details = gen.realize(case, units, gen.base.read(gen.POOLS)["factions"])
        self.assertIsNone(units["armlab"]["movement_class"])
        layers = {layer["movement_class"]: layer for layer in terrain["passability"]}
        self.assertIn("BOT", set(layers))  # runner.enable_combat unconditionally requests this exact default
        expected = gen.base.movement.passability_from_height(terrain["heights"], ["BOT"])[0]
        self.assertEqual(layers["BOT"], expected)
        self.assertFalse(all(layers["BOT"]["passable"]))
        bad = copy.deepcopy(terrain)
        bad["passability"] = [layer for layer in bad["passability"] if layer["movement_class"] != "BOT"]
        self.assertTrue(any("default BOT" in p for p in gen.admit(scenario, bad, details, units, case)["problems"]))

    def test_spawn_menu_closure_includes_ground_children_and_truthful_default_fallback(self):
        units = {"asset": {"movement_class": None, "build_options": ["maker"]},
                 "maker": {"movement_class": "bot2", "build_options": ["tank"]},
                 "tank": {"movement_class": "tank3", "build_options": ["asset"]},
                 "unused_air": {"movement_class": "unavailable_air", "flight": {}}}
        closure = gen.runtime_class_closure(["asset"], units)
        self.assertEqual(closure["ground_classes"], ["BOT", "bot2", "tank3"])
        self.assertEqual(closure["default_ground_definitions"], ["asset"])
        self.assertEqual(closure["reachable_definitions"], ["asset", "maker", "tank"])
        units["maker"]["build_options"] = ["missing"]
        with self.assertRaisesRegex(gen.Refused, "build-menu definition"):
            gen.runtime_class_closure(["asset"], units)

    def test_export_and_admission_use_exact_catalog_classes_consumed_by_native_adapter(self):
        case = next(c for c in gen.curriculum.build(1054) if c["family"] == "choke_with_bypass")
        units = gen.base.read(gen.CATALOG)["unit_catalog"]
        pools = gen.base.read(gen.POOLS)["factions"]
        scenario, terrain, details = gen.realize(case, units, pools)
        actual = {units[s["definition"]].get("movement_class") for s in scenario["spawns"]}
        actual.discard(None)
        layers = {layer["movement_class"]: layer for layer in terrain["passability"]}
        self.assertTrue(actual <= set(layers), (actual, set(layers)))
        # Removing the exact runtime names must fail, even when uppercase slope
        # profile aliases still admit all authored routes.
        bad = copy.deepcopy(terrain)
        bad["passability"] = [layer for layer in bad["passability"] if layer["movement_class"] not in actual]
        admission = gen.admit(scenario, bad, details, units, case)
        self.assertTrue(any("runtime movement class" in p for p in admission["problems"]))

    def test_small_template_is_reproducible(self):
        with tempfile.TemporaryDirectory() as tmp:
            a, b = small(tmp, "a"), small(tmp, "b")
            self.assertEqual(a, b)
            self.assertEqual(len(a["cases"]), 25)
            self.assertEqual((Path(tmp) / "a/manifest.json").read_bytes(), (Path(tmp) / "b/manifest.json").read_bytes())

    def test_all_families_are_realized_and_unknown_is_refused(self):
        self.assertEqual(set(gen.REALIZED), set(gen.curriculum.FAMILIES))
        self.assertEqual(gen.DEFERRED, ())
        with tempfile.TemporaryDirectory() as tmp:
            with self.assertRaises(gen.Refused):
                small(tmp, "bogus", families=("not_a_family",))

    def test_existing_output_is_never_overwritten(self):
        with tempfile.TemporaryDirectory() as tmp:
            small(tmp, "x")
            with self.assertRaisesRegex(gen.Refused, "overwrite"):
                small(tmp, "x")

    def test_a_tbot3_only_roster_sees_no_wall_and_says_so(self):
        cases = gen.curriculum.build(1054)
        case = next(c for c in cases if c["family"] == "double_exit_choke" and c["class_mix"] == "tbot_all_terrain")
        units = gen.base.read(gen.CATALOG)["unit_catalog"]
        pools = gen.base.read(gen.POOLS)["factions"]
        _, _, details = gen.realize(case, units, pools)
        self.assertEqual(details["admission"]["problems"], [])
        self.assertTrue(details["admission"]["checks"]["tbot3_unconstrained_by_walls"])
        self.assertEqual(details["selected_movement_layers"], ["TBOT3"])

    def test_module_launches_nothing(self):
        tree = ast.parse((ROOT / "tools/prepare_terrain_choice_curriculum.py").read_text(encoding="utf-8"))
        imported = {a.name.split(".")[0] for n in ast.walk(tree) if isinstance(n, ast.Import) for a in n.names}
        imported |= {n.module.split(".")[0] for n in ast.walk(tree) if isinstance(n, ast.ImportFrom) and n.module}
        self.assertFalse(imported & {"subprocess", "socket", "ctypes", "multiprocessing"})


if __name__ == "__main__":
    unittest.main()
