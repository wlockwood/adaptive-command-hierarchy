"""ACH-1100: tests for the multiple-platoon fixture generator.

Everything here is static: no scenario is executed and no outcome is read. The
real-source tests need the source-backed mixed-faction catalog; they skip, never
invent unit statistics, when it is unavailable."""
import copy
import importlib.util
import json
import math
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SOURCE_CATALOG = ROOT / "runs/ach-1059/export-qualified/catalog.json"
POOLS = ROOT / "tools/fixtures/faction-pools-v1.json"
SPEC = importlib.util.spec_from_file_location("prepare_multiple_platoons", ROOT / "tools/prepare-multiple-platoons.py")
gen = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(gen)

TEAM_KEYS = {"schema_version", "platoons", "reserve", "reserve_region", "allocation", "operations_interval", "budget"}
PLATOON_KEYS = {"id", "settings", "members", "target_name", "priority", "objective_region", "assembly_region", "desired_combat_value"}
HAVE_SOURCE = SOURCE_CATALOG.exists() and POOLS.exists()


def read(path):
    return json.loads(Path(path).read_text(encoding="utf-8"))


def square_layer(cols, rows, blocked=()):
    return {"cols": cols, "rows": rows, "cell_size_x": 128, "cell_size_z": 128,
            "passable": [(c, r) not in set(blocked) for r in range(rows) for c in range(cols)]}


class PureGeometryTests(unittest.TestCase):
    def test_packing_capacity_counts_lattice_bodies_that_fit_with_separation(self):
        region = {"center": {"x": 0.0, "z": 0.0}, "radius": 200.0}
        self.assertEqual(gen.packing_capacity(region, body_radius=10.0, separation=1000.0), 1)
        small = gen.packing_capacity(region, body_radius=10.0, separation=100.0)
        large = gen.packing_capacity(region, body_radius=10.0, separation=50.0)
        self.assertGreater(large, small)
        self.assertEqual(gen.packing_capacity(region, body_radius=250.0, separation=50.0), 0)

    def test_route_exists_uses_eight_connected_passable_cells_without_corner_cutting(self):
        open_layer = square_layer(6, 6)
        self.assertTrue(gen.route_exists(open_layer, {"x": 768.0, "z": 768.0}, (64.0, 64.0), (700.0, 700.0)))
        wall = [(3, r) for r in range(6)]
        self.assertFalse(gen.route_exists(square_layer(6, 6, wall), {"x": 768.0, "z": 768.0}, (64.0, 64.0), (700.0, 700.0)))
        gap = [(3, r) for r in range(6) if r != 2]
        self.assertTrue(gen.route_exists(square_layer(6, 6, gap), {"x": 768.0, "z": 768.0}, (64.0, 64.0), (700.0, 700.0)))
        # A diagonal pinch between two blocked cells is not a route.
        self.assertFalse(gen.route_exists(square_layer(4, 4, [(1, 0), (0, 1)]), {"x": 512.0, "z": 512.0}, (64.0, 64.0), (192.0, 192.0)))

    def test_route_endpoints_outside_the_map_or_on_blocked_cells_fail(self):
        layer = square_layer(4, 4, [(0, 0)])
        self.assertFalse(gen.route_exists(layer, {"x": 512.0, "z": 512.0}, (64.0, 64.0), (400.0, 400.0)))
        self.assertFalse(gen.route_exists(layer, {"x": 512.0, "z": 512.0}, (-5.0, 64.0), (400.0, 400.0)))

    def test_partition_assigns_every_unit_once_and_follows_requested_value_shares(self):
        units = {n: {"metal_cost": c, "energy_cost": 0.0} for n, c in
                 {"a": 100.0, "b": 100.0, "c": 50.0, "d": 50.0, "e": 25.0, "f": 25.0}.items()}
        roster = ["a", "b", "c", "d", "e", "f", "a", "c"]
        groups = gen.partition(units, roster, [("raid", 0.4), ("defend", 0.35), ("reserve", 0.25)], energy_per_metal=60.0)
        flat = [i for members in groups.values() for i in members]
        self.assertEqual(sorted(flat), list(range(len(roster))))
        total = sum(units[n]["metal_cost"] for n in roster)
        for name, share in (("raid", 0.4), ("defend", 0.35), ("reserve", 0.25)):
            value = sum(units[roster[i]]["metal_cost"] for i in groups[name])
            self.assertLess(abs(value / total - share), 0.12, name)
        self.assertEqual(groups, gen.partition(units, roster, [("raid", 0.4), ("defend", 0.35), ("reserve", 0.25)], energy_per_metal=60.0))

    def test_partition_never_leaves_a_group_empty_when_units_allow(self):
        units = {"a": {"metal_cost": 100.0, "energy_cost": 0.0}}
        groups = gen.partition(units, ["a", "a", "a"], [("raid", 0.9), ("defend", 0.05), ("reserve", 0.05)], energy_per_metal=60.0)
        self.assertTrue(all(groups[name] for name in ("raid", "defend", "reserve")))


@unittest.skipUnless(HAVE_SOURCE, "source-backed catalog or faction pools unavailable")
class BundleTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.tmp = tempfile.TemporaryDirectory()
        cls.out = Path(cls.tmp.name) / "bundle"
        cls.manifest = gen.build(cls.out, SOURCE_CATALOG, POOLS)
        cls.catalog = read(cls.out / "inputs/catalog.json")["unit_catalog"]
        cls.scenarios = {}
        for record in cls.manifest["scenarios"]:
            cls.scenarios[record["id"]] = read(cls.out / record["file"])

    @classmethod
    def tearDownClass(cls):
        cls.tmp.cleanup()

    def test_counts_and_identifiers_match_the_declared_plan(self):
        ids = [r["id"] for r in self.manifest["scenarios"]]
        self.assertEqual(len(ids), len(set(ids)))
        team = [r for r in self.manifest["scenarios"] if r["kind"] == "team_comparison"]
        negative = [r for r in self.manifest["scenarios"] if r["kind"] == "negative"]
        self.assertEqual((len(team), len(negative)), (16, 4))
        self.assertEqual({r["layout"] for r in team}, {"flat", "choke"})
        for layout in ("flat", "choke"):
            cells = {(r["mix"], r["seed_index"], r["arm"]) for r in team if r["layout"] == layout}
            self.assertEqual(len(cells), 8)
            self.assertEqual({c[0] for c in cells}, {"m1", "m2"})
            self.assertEqual({c[1] for c in cells}, {1, 2})
            self.assertEqual({c[2] for c in cells}, {"fixed", "adaptive"})
        self.assertEqual({r["id"] for r in negative}, {"N1-blocked-route", "N2-late-eta", "N3-empty-reserve", "N4-early-raid"})

    def test_preregistered_native_budget_is_exactly_32_calls_with_no_outcomes(self):
        plan = self.manifest["preregistration"]
        self.assertEqual(plan["ceiling"], 32)
        self.assertEqual(len(plan["legacy_parity"]), 8)
        self.assertEqual(len(plan["team_comparisons"]), 16)
        self.assertEqual(len(plan["negative_cases"]), 4)
        self.assertEqual(len(plan["captures"]), 4)
        self.assertEqual(sum(len(plan[k]) for k in ("legacy_parity", "team_comparisons", "negative_cases", "captures")), 32)
        known = {r["id"] for r in self.manifest["scenarios"]}
        for key in ("team_comparisons", "negative_cases"):
            self.assertTrue(set(plan[key]) <= known)
        self.assertTrue(set(plan["captures"]) <= set(plan["team_comparisons"]) | set(plan["negative_cases"]))
        self.assertEqual(len(plan["team_comparisons"]), len(set(plan["team_comparisons"])))
        blob = json.dumps(self.manifest).lower()
        for word in ("success_rate", "won", "outcome_score", "winner"):
            self.assertNotIn(word, blob)

    def test_legacy_parity_controls_are_old_and_new_binary_pairs_over_four_scenarios(self):
        parity = self.manifest["preregistration"]["legacy_parity"]
        scenarios = sorted({p["scenario"] for p in parity})
        self.assertEqual(len(scenarios), 4)
        self.assertEqual({p["binary"] for p in parity}, {"frozen_v7", "new"})
        for scenario in scenarios:
            self.assertEqual(sorted(p["binary"] for p in parity if p["scenario"] == scenario), ["frozen_v7", "new"])
        kinds = {p["control"] for p in parity}
        self.assertEqual(kinds, {"raid", "defend", "withdraw", "scout_final"})
        for entry in self.manifest["legacy_controls"]:
            path = ROOT / entry["path"] if not entry["path"].startswith("examples/bar-multiple-platoons") else self.out / Path(entry["path"]).relative_to("examples/bar-multiple-platoons")
            self.assertTrue(path.exists(), entry["path"])
            import hashlib
            self.assertEqual(hashlib.sha256(path.read_bytes()).hexdigest(), entry["sha256"])

    def test_schema_keys_match_the_team_scenario_contract(self):
        for sid, scenario in self.scenarios.items():
            self.assertEqual(scenario["schema_version"], 1)
            self.assertNotIn("mission_targets", scenario, sid)
            self.assertNotIn("scout_assignments", scenario, sid)
            self.assertEqual(len(scenario["teams"]), 2, sid)
            for team in scenario["teams"]:
                self.assertEqual(set(team), TEAM_KEYS, sid)
                self.assertEqual(team["schema_version"], 1)
                self.assertEqual(team["budget"], {"metal": 0.0, "energy": 0.0})
                self.assertGreater(team["operations_interval"], 0)
                for platoon in team["platoons"]:
                    self.assertEqual(set(platoon), PLATOON_KEYS, sid)

    def test_each_pair_differs_only_in_side_zero_allocation_and_name(self):
        by_cell = {}
        for r in self.manifest["scenarios"]:
            if r["kind"] == "team_comparison":
                by_cell.setdefault((r["layout"], r["mix"], r["seed_index"]), {})[r["arm"]] = r["id"]
        self.assertEqual(len(by_cell), 8)
        for cell, arms in by_cell.items():
            fixed, adaptive = copy.deepcopy(self.scenarios[arms["fixed"]]), copy.deepcopy(self.scenarios[arms["adaptive"]])
            self.assertEqual(fixed["teams"][0]["allocation"], "fixed")
            self.assertEqual(adaptive["teams"][0]["allocation"], "reserve_by_shortfall")
            for scenario in (fixed, adaptive):
                scenario.pop("name")
                scenario["teams"][0].pop("allocation")
            self.assertEqual(fixed, adaptive, cell)
            self.assertEqual(self.scenarios[arms["fixed"]]["teams"][1]["allocation"], "fixed")
            self.assertEqual(self.scenarios[arms["adaptive"]]["teams"][1]["allocation"], "fixed")

    def test_every_initial_combat_unit_is_assigned_exactly_once_and_noncombat_never(self):
        for sid, scenario in self.scenarios.items():
            for side in (0, 1):
                team = scenario["teams"][side]
                assigned = [m for p in team["platoons"] for m in p["members"]] + team["reserve"]
                self.assertEqual(len(assigned), len(set(assigned)), sid)
                combat = {s["name"] for s in scenario["spawns"] if s["side"] == side and s["name"].startswith("mobile-")}
                self.assertEqual(set(assigned), combat, sid)
                for platoon in team["platoons"]:
                    self.assertTrue(platoon["members"], sid)

    def test_objectives_are_one_hostile_raid_and_one_owned_stationary_defend_per_side(self):
        for sid, scenario in self.scenarios.items():
            spawns = {s["name"]: s for s in scenario["spawns"]}
            for side in (0, 1):
                platoons = scenario["teams"][side]["platoons"]
                self.assertEqual(sorted(p["settings"]["mission"] for p in platoons), ["defend", "raid"], sid)
                for p in platoons:
                    target = spawns[p["target_name"]]
                    if p["settings"]["mission"] == "raid":
                        self.assertEqual(target["side"], 1 - side, sid)
                    else:
                        self.assertEqual(target["side"], side, sid)
                        self.assertFalse(self.catalog[target["definition"]]["is_mobile"], sid)
                    reg = p["objective_region"]
                    self.assertLessEqual(math.dist((reg["center"]["x"], reg["center"]["z"]), (target["position"]["x"], target["position"]["z"])), reg["radius"], sid)
                    self.assertIsNone(p["settings"].get("target"))

    def test_settings_obey_team_restrictions_and_regions_nest(self):
        for sid, scenario in self.scenarios.items():
            size = scenario["map_size"]
            corners = [(0, 0), (size["x"], 0), (0, size["z"]), (size["x"], size["z"])]
            for side in (0, 1):
                for p in scenario["teams"][side]["platoons"]:
                    s = p["settings"]
                    self.assertFalse(s["request_reinforcement"], sid)
                    self.assertEqual(s.get("budget"), {"metal": 0.0, "energy": 0.0})
                    self.assertEqual(s.get("terrain_navigation"), "shortest")
                    self.assertNotIn("policy_sampling", s)
                    self.assertEqual(s["platoon_policy"], "coordinated", sid)
                    self.assertEqual(s["destruction_evidence"], "witnessed", sid)
                    self.assertGreater(s["expires"], s["deadline"])
                    broad = s["region"]
                    for x, z in corners:
                        self.assertLessEqual(math.dist((x, z), (broad["center"]["x"], broad["center"]["z"])), broad["radius"], sid)
                    for key in ("objective_region", "assembly_region"):
                        r = p[key]
                        gap = math.dist((r["center"]["x"], r["center"]["z"]), (broad["center"]["x"], broad["center"]["z"]))
                        self.assertLessEqual(gap + r["radius"], broad["radius"] + 0.01, (sid, key))
                    self.assertGreater(p["desired_combat_value"], 0)

    def test_deadlines_and_horizon_are_consistent_per_objective(self):
        for sid, scenario in self.scenarios.items():
            deadlines = [p["settings"]["deadline"] for side in (0, 1) for p in scenario["teams"][side]["platoons"]]
            self.assertEqual(scenario["max_ticks"], max(deadlines) + 30, sid)

    def test_initial_target_disclosure_comes_from_physical_radar_coverage(self):
        for sid, scenario in self.scenarios.items():
            spawns = {s["name"]: s for s in scenario["spawns"]}
            for side in (0, 1):
                radar = spawns[f"radar-{side}"]
                enemy_home = spawns[f"home-{1 - side}"]
                reach = self.catalog[radar["definition"]]["radar_radius"]
                distance = math.dist((radar["position"]["x"], radar["position"]["z"]), (enemy_home["position"]["x"], enemy_home["position"]["z"]))
                self.assertLess(distance, 0.95 * reach, (sid, side))
            self.assertEqual(scenario["sensors"], [{"sight": 0, "radar": 0, "error": 8}] * 2)

    def test_bodies_are_clear_inside_the_map_and_on_passable_cells(self):
        for sid, scenario in self.scenarios.items():
            map_data = read(self.out / "inputs" / Path(scenario["map_path"]).name)
            size = scenario["map_size"]
            self.assertEqual((map_data["width"], map_data["depth"]), (size["x"], size["z"]))
            layers = {layer["movement_class"]: layer for layer in map_data["passability"]}
            spawns = scenario["spawns"]
            for i, a in enumerate(spawns):
                ra = self.catalog[a["definition"]]["simulation"]["radius"]
                self.assertTrue(ra + 16 <= a["position"]["x"] <= size["x"] - ra - 16 and ra + 16 <= a["position"]["z"] <= size["z"] - ra - 16, (sid, a["name"]))
                for b in spawns[i + 1:]:
                    rb = self.catalog[b["definition"]]["simulation"]["radius"]
                    self.assertGreaterEqual(math.dist((a["position"]["x"], a["position"]["z"]), (b["position"]["x"], b["position"]["z"])), ra + rb + 24, (sid, a["name"], b["name"]))
                cls = self.catalog[a["definition"]].get("movement_class")
                if cls and self.catalog[a["definition"]]["is_mobile"]:
                    layer = layers[cls]
                    col, row = int(a["position"]["x"] // 128), int(a["position"]["z"] // 128)
                    self.assertTrue(layer["passable"][row * layer["cols"] + col], (sid, a["name"]))

    def test_every_platoon_has_a_static_route_to_its_objective_and_staging_capacity(self):
        for sid, scenario in self.scenarios.items():
            if sid == "N1-blocked-route":
                continue
            map_data = read(self.out / "inputs" / Path(scenario["map_path"]).name)
            layers = {layer["movement_class"]: layer for layer in map_data["passability"]}
            size = scenario["map_size"]
            spawns = {s["name"]: s for s in scenario["spawns"]}
            for side in (0, 1):
                for p in scenario["teams"][side]["platoons"] + [{"members": scenario["teams"][side]["reserve"], "assembly_region": scenario["teams"][side]["reserve_region"], "objective_region": scenario["teams"][side]["reserve_region"]}]:
                    for name in p["members"]:
                        unit = spawns[name]
                        cls = self.catalog[unit["definition"]]["movement_class"]
                        goal = p["assembly_region"]["center"]
                        self.assertTrue(gen.route_exists(layers[cls], size, (unit["position"]["x"], unit["position"]["z"]), (goal["x"], goal["z"])), (sid, name, cls))
                    if p["members"]:
                        radius = max(self.catalog[spawns[n]["definition"]]["simulation"]["radius"] for n in p["members"])
                        self.assertGreaterEqual(gen.packing_capacity(p["assembly_region"], radius, 2 * radius + 24), len(p["members"]), (sid, side))

    def test_source_value_is_balanced_within_the_declared_layout_ratio_range(self):
        for record in self.manifest["scenarios"]:
            low, high = record["declared_value_ratio_range"]
            ratio = record["enemy_own_value_ratio"]
            self.assertTrue(low <= ratio <= high, (record["id"], ratio, low, high))

    def test_reserve_is_armed_in_every_positive_comparison(self):
        for record in self.manifest["scenarios"]:
            if record["kind"] != "team_comparison":
                continue
            scenario = self.scenarios[record["id"]]
            reserve = scenario["teams"][0]["reserve"]
            self.assertGreaterEqual(len(reserve), 2, record["id"])
            spawns = {s["name"]: s for s in scenario["spawns"]}
            for name in reserve:
                weapons = self.catalog[spawns[name]["definition"]]["simulation"]["weapons"]
                self.assertTrue(any(w.get("damage", 0) > 0 for w in weapons), (record["id"], name))

    def test_weapon_energy_is_funded_for_the_whole_horizon_on_both_sides(self):
        for sid, scenario in self.scenarios.items():
            allowance = gen.procedural.weapon_energy_allowance(
                [{"definition": s["definition"], "side": s["side"]} for s in scenario["spawns"] if s["name"].startswith("mobile-")],
                self.catalog, scenario["max_ticks"])
            for side in (0, 1):
                self.assertGreaterEqual(scenario["base_storage"]["energy"], allowance[side], (sid, side))
                self.assertEqual(scenario["starting_resources"]["metal"], 0)

    def test_negative_cases_carry_exact_static_expected_conditions(self):
        records = {r["id"]: r for r in self.manifest["scenarios"] if r["kind"] == "negative"}
        for sid, record in records.items():
            self.assertTrue(record["expected_conditions"], sid)
            self.assertNotIn("guaranteed", json.dumps(record).lower())
        n1 = self.scenarios["N1-blocked-route"]
        map_data = read(self.out / "inputs" / Path(n1["map_path"]).name)
        layers = {layer["movement_class"]: layer for layer in map_data["passability"]}
        spawns = {s["name"]: s for s in n1["spawns"]}
        defend = next(p for p in n1["teams"][0]["platoons"] if p["settings"]["mission"] == "defend")
        for name in n1["teams"][0]["reserve"]:
            unit = spawns[name]
            cls = self.catalog[unit["definition"]]["movement_class"]
            goal = defend["assembly_region"]["center"]
            self.assertFalse(gen.route_exists(layers[cls], n1["map_size"], (unit["position"]["x"], unit["position"]["z"]), (goal["x"], goal["z"])), name)
        n2 = self.scenarios["N2-late-eta"]
        self.assertTrue(records["N2-late-eta"]["static_checks"]["minimum_reserve_eta_ticks_exceeds_remaining"])
        defend2 = next(p for p in n2["teams"][0]["platoons"] if p["settings"]["mission"] == "defend")
        self.assertGreater(records["N2-late-eta"]["static_checks"]["minimum_reserve_eta_ticks"], defend2["settings"]["deadline"] - records["N2-late-eta"]["static_checks"]["earliest_plausible_threat_tick"])
        self.assertEqual(self.scenarios["N3-empty-reserve"]["teams"][0]["reserve"], [])
        n4 = self.scenarios["N4-early-raid"]
        raid = next(p for p in n4["teams"][0]["platoons"] if p["settings"]["mission"] == "raid")
        defend4 = next(p for p in n4["teams"][0]["platoons"] if p["settings"]["mission"] == "defend")
        self.assertGreaterEqual(defend4["settings"]["deadline"] - raid["settings"]["deadline"], 1200)
        self.assertEqual(n4["teams"][0]["allocation"], "reserve_by_shortfall")

    def test_bundle_is_relocatable_and_resolves_every_reference(self):
        for record in self.manifest["scenarios"]:
            path = self.out / record["file"]
            scenario = read(path)
            for key in ("catalog_path", "map_path"):
                self.assertFalse(Path(scenario[key]).is_absolute(), key)
                self.assertTrue((path.parent / scenario[key]).resolve().is_file(), (record["id"], key))
        for name, digest in self.manifest["outputs"].items():
            import hashlib
            self.assertEqual(hashlib.sha256((self.out / name).read_bytes()).hexdigest(), digest, name)

    def test_generation_is_deterministic_and_refuses_overwrite_or_missing_sources(self):
        with tempfile.TemporaryDirectory() as tmp:
            again = Path(tmp) / "again"
            gen.build(again, SOURCE_CATALOG, POOLS)
            for name in self.manifest["outputs"]:
                self.assertEqual((again / name).read_bytes(), (self.out / name).read_bytes(), name)
            with self.assertRaises(ValueError):
                gen.build(again, SOURCE_CATALOG, POOLS)
            with self.assertRaises((ValueError, OSError)):
                gen.build(Path(tmp) / "missing", Path(tmp) / "none.json", POOLS)

    def test_missing_pool_unit_fails_instead_of_inventing_statistics(self):
        with tempfile.TemporaryDirectory() as tmp:
            damaged = read(SOURCE_CATALOG)
            del damaged["unit_catalog"]["armpw"]
            path = Path(tmp) / "catalog.json"
            path.write_text(json.dumps(damaged), encoding="utf-8")
            with self.assertRaises(ValueError):
                gen.build(Path(tmp) / "out", path, POOLS)

    def test_scenarios_carry_no_outcome_or_label_fields(self):
        for sid, scenario in self.scenarios.items():
            blob = json.dumps(scenario).lower()
            for word in ("expected_winner", "outcome", "positive_teaching"):
                self.assertNotIn(word, blob, sid)


if __name__ == "__main__":
    unittest.main()
