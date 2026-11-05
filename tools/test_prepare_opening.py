#!/usr/bin/env python3
"""ACH-1109 pure tests for tools/prepare-opening.py (no simulator, no Cargo, no training).

    python -I tools/test_prepare_opening.py

Synthetic-source tests run anywhere. Tests that read the real Beyond-All-Reason
checkout are skipped, not faked, when it or the MiniBAR helper scripts are absent.
"""
from __future__ import annotations

import hashlib
import importlib.util
import itertools
import json
import math
import sys
import tempfile
import textwrap
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
REPO = HERE.parent
SPEC = importlib.util.spec_from_file_location("prepare_opening", HERE / "prepare-opening.py")
po = importlib.util.module_from_spec(SPEC)
sys.modules["prepare_opening"] = po
SPEC.loader.exec_module(po)

REAL_BAR = Path(po.DEFAULT_BAR_ROOT)
REAL_SCRIPTS = Path(po.DEFAULT_SCRIPTS)
HAVE_SCRIPTS = all((REAL_SCRIPTS / n).is_file() for n in
                   ("bar_lua.py", "make_catalog.py", "prepare_from_replays.py", "unit_db.py"))
HAVE_REAL = (REAL_BAR / "units" / "armcom.lua").is_file() and HAVE_SCRIPTS
FROZEN = [REPO / "examples/bar-terrain-battles/inputs/catalog.json"]


def sha(path):
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


def write_unit(root, name, body, folder="units"):
    path = Path(root) / folder / f"{name}.lua"
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(f"return {{\n{name} = {{\n{textwrap.dedent(body)}\n}},\n}}\n", encoding="utf-8")
    return path

class BuildSlopeUnits(unittest.TestCase):
    def test_bar_degrees_are_converted_to_native_footprint_ratio(self):
        self.assertAlmostEqual(po.native_build_slope(14),math.tan(math.radians(14)))
        self.assertAlmostEqual(po.native_build_slope(10),0.17632698070846498)
        self.assertEqual(po.native_build_slope(0),0)
        for value in (True,-1,90,float('nan'),float('inf')):
            with self.assertRaises(ValueError):po.native_build_slope(value)

    @unittest.skipUnless(HAVE_REAL,"local source helpers absent")
    def test_new_terrain_catalog_declares_height_aware_source_weapons(self):
        result=po.build(REAL_BAR,REAL_SCRIPTS)
        for entry in result['catalog']['unit_catalog'].values():
            for weapon in entry['simulation']['weapons']:
                self.assertEqual(weapon.get('range_model'),'recoil')
                self.assertIn('elevation_range_v1',weapon.get('required_capabilities',[]))
        self.assertFalse(result['provenance']['elevation_range']['unresolved_sources'])


@unittest.skipUnless(HAVE_SCRIPTS, "MiniBAR helper scripts not found")
class MenuParsing(unittest.TestCase):
    def read(self, body):
        with tempfile.TemporaryDirectory() as tmp:
            path = write_unit(tmp, "boss", body)
            return po.read_menu(path, "boss")

    def test_implicit_list_keeps_written_order(self):
        menu = self.read('buildoptions = { "armmex", "armsolar", "armlab" },')
        self.assertEqual(menu["effective"], ["armmex", "armsolar", "armlab"])

    def test_explicit_sparse_list_orders_by_index_and_tolerates_gaps(self):
        menu = self.read('buildoptions = { [3] = "c", [1] = "a", [20] = "t" },')
        self.assertEqual(menu["effective"], ["a", "c", "t"])

    def test_positional_entries_win_over_explicit_keys_like_lua_51(self):
        # Lua stores positional constructor items after keyed ones, so index 1 is "y".
        menu = self.read('buildoptions = { [1] = "x", "y", "z" },')
        self.assertEqual(menu["effective"], ["y", "z"])
        self.assertEqual(menu["collisions"], [{"index": 1, "kept": "y", "dropped": "x"}])
        # Order of writing must not matter either (a dict-based reader would keep "x").
        menu = self.read('buildoptions = { "y", [1] = "x" },')
        self.assertEqual(menu["effective"], ["y"])

    def test_duplicates_keep_the_lowest_index_like_get_unique_array(self):
        menu = self.read('buildoptions = { "a", "b", "a", [9] = "b" },')
        self.assertEqual(menu["effective"], ["a", "b"])
        self.assertEqual(menu["duplicates"], ["a", "b"])

    def test_builder_without_menu_is_empty_not_an_error(self):
        self.assertEqual(self.read("health = 1,")["effective"], [])

    def test_unsupported_menu_shapes_are_refused(self):
        for body in ('buildoptions = { name = "armmex" },',
                     'buildoptions = { 1, 2 },',
                     'buildoptions = { [1.5] = "armmex" },',
                     'buildoptions = { [0] = "armmex" },'):
            with self.subTest(body=body), self.assertRaises(ValueError):
                self.read(body)

    def test_menu_keyword_inside_other_tables_is_not_the_unit_menu(self):
        menu = self.read('customparams = { buildoptions = { "decoy" } },\nbuildoptions = { "real" },')
        self.assertEqual(menu["effective"], ["real"])

    def test_two_menus_are_refused(self):
        with self.assertRaises(ValueError):
            self.read('buildoptions = { "a" },\nbuildoptions = { "b" },')


class MenuClosure(unittest.TestCase):
    MENUS = {"com": ["lab", "mex", "vp", "missing"], "lab": ["con", "bot"], "con": ["tower", "lab"],
             "bot": [], "mex": [], "tower": [], "vp": ["tank"], "tank": []}

    def test_reachable_units_follow_menus_in_discovery_order(self):
        reach, unreachable = po.menu_closure(self.MENUS, "com", ["com", "lab", "con", "bot", "mex", "tower", "tank"])
        self.assertEqual(reach, ["com", "lab", "mex", "con", "bot", "tower"])
        self.assertEqual(unreachable, {"tank": "no producer path from com inside the requested set"})

    def test_adding_the_producer_makes_the_unit_reachable(self):
        reach, unreachable = po.menu_closure(self.MENUS, "com", ["com", "vp", "tank"])
        self.assertEqual(reach, ["com", "vp", "tank"])
        self.assertEqual(unreachable, {})

    def test_root_must_be_requested(self):
        with self.assertRaises(ValueError):
            po.menu_closure(self.MENUS, "com", ["lab"])

    def test_filtered_menu_only_names_exported_units_and_records_the_rest(self):
        kept, omitted = po.filter_menu(["lab", "mex", "vp", "missing"], {"com", "lab", "mex"}, {"vp": "unreachable"})
        self.assertEqual(kept, ["lab", "mex"])
        self.assertEqual(omitted, [{"unit": "vp", "reason": "unreachable"},
                                   {"unit": "missing", "reason": "not in the requested set"}])


@unittest.skipUnless(HAVE_SCRIPTS, "MiniBAR helper scripts not found")
class SourceRefusals(unittest.TestCase):
    def test_missing_unit_file_is_refused(self):
        with tempfile.TemporaryDirectory() as tmp:
            write_unit(tmp, "armcom", 'health = 1,')
            with self.assertRaisesRegex(ValueError, "armghost"):
                po.locate_sources(tmp, ["armcom", "armghost"])

    def test_missing_bar_root_is_refused(self):
        with self.assertRaises(ValueError):
            po.locate_sources(Path(tempfile.gettempdir()) / "definitely-not-a-bar-checkout", ["armcom"])

    def test_duplicate_definitions_are_ambiguous(self):
        with tempfile.TemporaryDirectory() as tmp:
            write_unit(tmp, "armcom", "health = 1,", "units/A")
            write_unit(tmp, "armcom", "health = 2,", "units/B")
            with self.assertRaisesRegex(ValueError, "ambiguous"):
                po.locate_sources(tmp, ["armcom"])

    def test_file_that_defines_another_unit_is_refused(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "units" / "armcom.lua"
            path.parent.mkdir(parents=True)
            path.write_text("return { other = { health = 1 } }\n", encoding="utf-8")
            with self.assertRaisesRegex(ValueError, "does not define"):
                po.locate_sources(tmp, ["armcom"])

    def test_scavenger_and_other_folders_do_not_shadow_real_units(self):
        with tempfile.TemporaryDirectory() as tmp:
            write_unit(tmp, "armcom", "health = 1,", "units")
            write_unit(tmp, "armcom", "health = 2,", "units/Scavengers")
            write_unit(tmp, "armcom", "health = 3,", "units/other/evocom")
            self.assertEqual(len(po.locate_sources(tmp, ["armcom"])), 1)

    def test_non_neutral_modoption_defaults_are_refused(self):
        neutral = {key: value for key, value in po.NEUTRAL_MODOPTIONS.items()}
        self.assertEqual(po.check_modoptions(neutral)["multiplier_buildpower"], 1)
        for key, bad in (("multiplier_buildpower", 2), ("comrespawn", "all"), ("evocom", True)):
            with self.subTest(key=key), self.assertRaisesRegex(ValueError, key):
                po.check_modoptions({**neutral, key: bad})
        incomplete = dict(neutral)
        del incomplete["multiplier_buildpower"]
        with self.assertRaisesRegex(ValueError, "multiplier_buildpower"):
            po.check_modoptions(incomplete)

    def test_non_finite_or_negative_source_numbers_are_refused(self):
        good = {"metal_cost": 1.0, "energy_cost": 0.0, "build_time": 10.0, "health": 5.0,
                "simulation": {"max_speed": 0.0, "weapons": []}}
        po.validate_unit("x", good)
        for field, bad in (("metal_cost", math.nan), ("energy_cost", -1.0), ("build_time", 0.0),
                           ("health", math.inf)):
            with self.subTest(field=field), self.assertRaises(ValueError):
                po.validate_unit("x", {**good, field: bad})


@unittest.skipUnless(HAVE_REAL, "real Beyond-All-Reason checkout / MiniBAR helper scripts not found")
class RealSource(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.result = po.build(REAL_BAR, REAL_SCRIPTS)
        cls.catalog, cls.prov, cls.flat = cls.result["catalog"], cls.result["provenance"], cls.result["flat_map"]
        cls.units = cls.catalog["unit_catalog"]

    def test_requested_set_resolves_with_real_menu_closure(self):
        self.assertEqual(self.prov["requested_units"], list(po.DEFAULT_UNITS))
        self.assertEqual(sorted(self.units), sorted(set(po.DEFAULT_UNITS) - set(self.prov["unreachable_units"])))
        # armart is built by armvp, which is not in the requested set: a real closure failure.
        self.assertIn("armart", self.prov["unreachable_units"])
        self.assertNotIn("armart", self.units)
        for name, unit in self.units.items():
            self.assertTrue(set(unit["build_options"]) <= set(self.units), name)

    def test_menus_keep_source_order_and_report_every_omission(self):
        self.assertEqual(self.units["armcom"]["build_options"], ["armsolar", "armmex", "armlab", "armrad", "armllt"])
        # armlab source order is armck, armpw, armrectr, armrock, armham, armjeth, armwar, armflea.
        self.assertEqual(self.units["armlab"]["build_options"], ["armck", "armpw", "armrock", "armwar", "armflea"])
        self.assertIn("armguard", self.units["armck"]["build_options"])
        self.assertNotIn("armguard", self.units["armcom"]["build_options"])
        omitted = {o["unit"] for o in self.prov["units"]["armlab"]["omitted_options"]}
        self.assertEqual(omitted, {"armrectr", "armham", "armjeth"})
        # The sparse commander list ([19] is absent) must not truncate at the first gap.
        self.assertIn("armvp", {o["unit"] for o in self.prov["units"]["armcom"]["omitted_options"]})
        self.assertEqual(self.prov["units"]["armcom"]["source_menu_size"], 26)

    def test_commander_economy_is_the_source_economy(self):
        com = self.units["armcom"]
        self.assertEqual((com["metal_make"], com["energy_make"]), (2.0, 30.0))
        self.assertEqual((com["metal_storage"], com["energy_storage"]), (500.0, 500.0))
        self.assertEqual((com["metal_cost"], com["energy_cost"], com["build_time"]), (2700.0, 26000.0, 75000.0))
        self.assertEqual((com["build_speed"], com["build_distance"]), (300.0, 145.0))
        self.assertEqual(com["footprint"], [3, 3])
        self.assertEqual(com["movement_class"], "commanderbot")
        self.assertTrue(com["is_builder"] and com["is_mobile"] and not com["is_factory"])
        self.assertEqual((com["metal_upkeep"], com["energy_upkeep"], com["extracts_metal"]), (0.0, 0.0, 0.0))

    def test_solar_is_free_in_energy_and_produces_through_negative_upkeep(self):
        solar = self.units["armsolar"]
        self.assertEqual((solar["metal_cost"], solar["energy_cost"], solar["build_time"]), (155.0, 0.0, 2600.0))
        self.assertEqual(solar["energy_upkeep"], -20.0)
        self.assertEqual((solar["energy_make"], solar["metal_make"]), (0.0, 0.0))
        self.assertEqual(solar["footprint"], [5, 5])
        self.assertEqual(solar["yardmap"], "yyoyy yoooy ooooo yoooy yyoyy")
        self.assertTrue(solar["is_building"] and not solar["is_mobile"])

    def test_mex_extracts_metal_with_energy_upkeep_and_declared_range(self):
        mex = self.units["armmex"]
        self.assertEqual((mex["extracts_metal"], mex["energy_upkeep"], mex["metal_upkeep"]), (0.001, 3.0, 0.0))
        self.assertEqual((mex["metal_cost"], mex["energy_cost"], mex["build_time"]), (50.0, 500.0, 1800.0))
        self.assertEqual(mex["footprint"], [4, 4])
        self.assertTrue(mex["yardmap"])
        self.assertEqual(mex["extract_range"], 500.0)
        self.assertEqual(mex["metal_storage"], 50.0)
        self.assertIn("armmex.extract_range", {a["field"] for a in self.prov["approximations"]})

    def test_factory_and_constructor_construction_fields(self):
        lab, ck = self.units["armlab"], self.units["armck"]
        self.assertTrue(lab["is_factory"] and lab["is_builder"] and lab["is_building"])
        self.assertEqual((lab["build_speed"], lab["metal_cost"], lab["energy_cost"]), (150.0, 500.0, 950.0))
        self.assertEqual(lab["footprint"], [6, 6])
        self.assertTrue(ck["is_builder"] and not ck["is_factory"])
        self.assertGreater(ck["build_speed"], 0)

    def test_armed_units_have_ordinary_weapons_only(self):
        for name in ("armpw", "armwar", "armrock", "armllt", "armguard", "armflea", "armcom"):
            self.assertTrue(self.units[name]["simulation"]["weapons"], name)
        for name, unit in self.units.items():
            for weapon in unit["simulation"]["weapons"]:
                self.assertNotEqual(weapon["weapon_type"], "DGun", name)
                self.assertFalse(weapon.get("manual_fire"), f"{name}:{weapon['name']}")
                self.assertFalse(weapon.get("paralyzer"), f"{name}:{weapon['name']}")
                self.assertGreater(weapon["damage"], 0, f"{name} exports a zero-damage dummy weapon")

    def declared(self, unit, weapon_def):
        return next(m for m in self.prov["unsupported_mechanics"]
                    if m.get("unit") == unit and m.get("weapon_def") == weapon_def)

    def test_commander_dgun_is_declared_unsupported_and_not_approximated(self):
        dgun = self.declared("armcom", "disintegrator")
        self.assertEqual(dgun["mount"], 3)
        self.assertEqual(dgun["action"], "excluded from the weapon export")
        self.assertIn("DGun", dgun["reason"])
        self.assertIn("command-fire", dgun["reason"])

    def test_commander_sea_laser_is_excluded_because_its_script_never_aims_on_land(self):
        # ARMCOM_lus.lua AimWeapon returns false unless the arm is below water level.
        types = [(w["source_mount"], w["weapon_type"]) for w in self.units["armcom"]["simulation"]["weapons"]]
        self.assertEqual(types, [(1, "BeamLaser")])
        sea = self.declared("armcom", "armcomsealaser")
        self.assertEqual(sea["mount"], 2)
        self.assertIn("below water", sea["reason"])
        self.assertNotIn("armcomsealaser", json.dumps(self.prov["approximations"]))

    def test_changed_script_gate_is_refused_rather_than_trusted(self):
        raw = {"weapons": {1.0: {"def": "ARMCOMSEALASER"}},
               "weapondefs": {"armcomsealaser": {"weapontype": "BeamLaser", "waterweapon": True}}}
        with self.assertRaisesRegex(ValueError, "re-review"):
            po.mount_findings("armcom", raw, "-- script no longer gates the weapon", [], [])
        gate = ('elseif weapons[weapon] == "uwlaser" then\n if isAimingDgun == true then\n return false\n'
                ' elseif not BelowWater(rloarm) then\n return false\n end')
        excluded = []
        po.mount_findings("armcom", raw, gate, excluded, [])
        self.assertEqual(len(excluded), 1)

    def test_smart_select_pair_exports_only_the_priority_weapon_and_never_the_dummy(self):
        weapons = self.units["armguard"]["simulation"]["weapons"]
        self.assertEqual([(w["source_mount"], w["high_trajectory"]) for w in weapons], [(1, False)])
        backup, checker = self.declared("armguard", "plasma_high"), self.declared("armguard", "smart_trajectory_dummy")
        self.assertIn("double the fire", backup["reason"])
        self.assertIn("zero-damage", checker["reason"])
        self.assertIn("armguard.weapon[1].smart_select", {a["field"] for a in self.prov["approximations"]})

    def test_incomplete_smart_select_group_keeps_ordinary_weapons(self):
        def raw(*flags):
            defs = {f"w{i}": {"weapontype": "Cannon", "customparams": {flag: True} if flag else {}}
                    for i, flag in enumerate(flags)}
            return {"weapons": {float(i + 1): {"def": name} for i, name in enumerate(defs)}, "weapondefs": defs}
        excluded = []
        po.mount_findings("u", raw("smart_priority", "smart_backup"), "", excluded, [])
        self.assertEqual(excluded, [])
        po.mount_findings("u", raw("smart_priority", "smart_backup", "smart_trajectory_checker"), "", excluded, [])
        self.assertEqual([m["weapon_def"] for m in excluded], ["w1", "w2"])

    def test_omissions_cover_death_explosions_and_unexported_commander_behavior(self):
        text = json.dumps(self.prov["unsupported_mechanics"])
        for needle in ("explodeas", "autoheal", "cloak"):
            self.assertIn(needle, text)

    def test_every_number_is_finite_and_stock_is_the_1000_start(self):
        json.dumps(self.catalog, allow_nan=False)
        json.dumps(self.flat, allow_nan=False)
        self.assertEqual(self.catalog["starting_resources"], {"metal": 1000, "energy": 1000})
        for text in itertools.chain([json.dumps(self.catalog["starting_resources"])]):
            self.assertNotIn("1000000", text)
        self.assertEqual(self.catalog["type"], "hello")
        self.assertEqual(self.catalog["protocol"], 1)
        self.assertEqual(self.prov["start_options"]["startmetal"], 1000)
        self.assertEqual(self.prov["start_options"]["startenergystorage"], 1000)

    def test_provenance_records_source_commit_hashes_and_exporter_identities(self):
        commit = self.prov["bar"]["commit"]
        self.assertRegex(commit, r"^[0-9a-f]{40}$")
        self.assertEqual(self.prov["bar"]["relevant_paths_dirty"], [])
        com = self.prov["units"]["armcom"]
        self.assertEqual(com["source_file"], "units/armcom.lua")
        self.assertEqual(com["source_sha256"], sha(REAL_BAR / "units/armcom.lua"))
        self.assertEqual(com["catalog_entry_sha256"],
                         hashlib.sha256(json.dumps(self.units["armcom"], sort_keys=True,
                                                   separators=(",", ":")).encode()).hexdigest())
        exporters = self.prov["exporters"]
        for name in ("tools/prepare-opening.py", "make_catalog.py", "prepare_from_replays.py", "bar_lua.py",
                     "unit_db.py"):
            self.assertRegex(exporters[name]["sha256"], r"^[0-9a-f]{64}$", name)
        self.assertEqual(exporters["tools/prepare-opening.py"]["sha256"], sha(HERE / "prepare-opening.py"))
        self.assertEqual(self.prov["modoption_defaults"]["comrespawn"], "evocom")
        self.assertEqual(self.prov["modoption_defaults"]["evocom"], False)
        self.assertEqual(self.prov["catalog_sha256"], hashlib.sha256(po.dump(self.catalog).encode()).hexdigest())
        self.assertNotIn("generated_at", self.prov)

    def test_export_is_reproducible_byte_for_byte(self):
        again = po.build(REAL_BAR, REAL_SCRIPTS)
        self.assertEqual(po.dump(again["catalog"]), po.dump(self.catalog))
        self.assertEqual(po.dump(again["provenance"]), po.dump(self.prov))
        self.assertEqual(po.dump(again["flat_map"]), po.dump(self.flat))

    def test_requested_units_can_be_extended_and_reach_new_units(self):
        extended = po.build(REAL_BAR, REAL_SCRIPTS, units=list(po.DEFAULT_UNITS) + ["armvp"])
        self.assertIn("armart", extended["catalog"]["unit_catalog"])
        self.assertEqual(extended["provenance"]["unreachable_units"], {})

    def test_require_all_refuses_an_unreachable_request(self):
        with self.assertRaisesRegex(ValueError, "armart"):
            po.build(REAL_BAR, REAL_SCRIPTS, require_all=True)

    def test_outputs_are_not_training_inputs(self):
        for text in (po.dump(self.catalog), po.dump(self.prov), po.dump(self.flat)):
            self.assertNotIn("1000000", text)
        for document in (self.catalog, self.flat):
            self.assertFalse({"scenarios", "scenario", "opening", "brain", "brains", "training"} & set(document))
        self.assertIn("scenarios", self.prov["not_produced"])


@unittest.skipUnless(HAVE_REAL, "real Beyond-All-Reason checkout / MiniBAR helper scripts not found")
class FlatMap(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.result = po.build(REAL_BAR, REAL_SCRIPTS)
        cls.flat, cls.catalog = cls.result["flat_map"], cls.result["catalog"]

    def test_canonical_native_map_source_shape(self):
        for key in ("source_version", "map_name", "content_hash", "width", "depth", "water_level", "heights",
                    "passability", "metal_nodes", "continuous_metal", "geothermal_nodes", "static_blockers"):
            self.assertIn(key, self.flat)
        self.assertEqual(self.flat["source_version"], 1)
        self.assertIsNone(self.flat["continuous_metal"])
        self.assertEqual((self.flat["geothermal_nodes"], self.flat["static_blockers"]), ([], []))
        heights = self.flat["heights"]
        self.assertEqual(len(heights["values"]), heights["cols"] * heights["rows"])
        self.assertEqual(len(set(heights["values"])), 1)
        self.assertEqual((heights["cols"] - 1) * heights["step_x"], self.flat["width"])
        self.assertEqual((heights["rows"] - 1) * heights["step_z"], self.flat["depth"])

    def test_open_land_masks_match_every_mobile_catalog_movement_class(self):
        wanted = {u["movement_class"] for u in self.catalog["unit_catalog"].values() if u["is_mobile"]}
        self.assertIn("commanderbot", wanted)
        self.assertTrue(all(c == c.lower() and "bot" in c for c in wanted), wanted)
        masks = {m["movement_class"]: m for m in self.flat["passability"]}
        self.assertEqual(set(masks), wanted)
        for mask in masks.values():
            self.assertEqual(len(mask["passable"]), mask["cols"] * mask["rows"])
            self.assertTrue(all(mask["passable"]))
            self.assertEqual(mask["cols"] * mask["cell_size_x"], self.flat["width"])
            self.assertEqual(mask["rows"] * mask["cell_size_z"], self.flat["depth"])

    def test_node_clusters_are_mirrored_ordered_and_far_enough_apart(self):
        nodes = self.flat["metal_nodes"]
        self.assertGreaterEqual(len(nodes), 4)
        self.assertEqual(len(nodes) % 2, 0)
        half = len(nodes) // 2
        self.assertEqual([(n["x"], n["z"]) for n in nodes], po.FLAT_MAP_NODES_A + po.mirror(po.FLAT_MAP_NODES_A))
        for a, b in zip(nodes[:half], nodes[half:]):
            self.assertEqual((a["x"] + b["x"], a["z"] + b["z"]), (self.flat["width"], self.flat["depth"]))
            self.assertEqual(a["yield_value"], b["yield_value"])
        for a, b in itertools.combinations(nodes, 2):
            self.assertGreater(math.hypot(a["x"] - b["x"], a["z"] - b["z"]), 1000.0)
        for node in nodes:
            self.assertTrue(0 < node["x"] < self.flat["width"] and 0 < node["z"] < self.flat["depth"])

    def test_node_value_is_calibrated_to_two_metal_per_second_native_units(self):
        mex = self.catalog["unit_catalog"]["armmex"]
        for node in self.flat["metal_nodes"]:
            self.assertEqual(node["yield_value"], 2000.0)
            self.assertAlmostEqual(mex["extracts_metal"] * node["yield_value"], 2.0, places=9)

    def test_no_site_can_see_two_nodes_within_the_extract_range(self):
        radius = self.catalog["unit_catalog"]["armmex"]["extract_range"]
        nodes = self.flat["metal_nodes"]
        # A site within radius of two nodes needs those nodes <= 2*radius apart; spacing exceeds that.
        for a, b in itertools.combinations(nodes, 2):
            self.assertGreater(math.hypot(a["x"] - b["x"], a["z"] - b["z"]), 2 * radius)


@unittest.skipUnless(HAVE_REAL, "real Beyond-All-Reason checkout / MiniBAR helper scripts not found")
class Outputs(unittest.TestCase):
    def test_writes_exactly_three_files_and_leaves_frozen_catalogs_alone(self):
        before = {str(p): sha(p) for p in FROZEN if p.exists()}
        with tempfile.TemporaryDirectory() as tmp:
            out = Path(tmp) / "bar-opening" / "inputs"
            written = po.write_outputs(po.build(REAL_BAR, REAL_SCRIPTS), out)
            self.assertEqual(sorted(p.name for p in out.iterdir()), ["catalog.json", "flat-map.json", "provenance.json"])
            self.assertEqual(sorted(p.name for p in written), ["catalog.json", "flat-map.json", "provenance.json"])
            catalog = json.loads((out / "catalog.json").read_text(encoding="utf-8"))
            self.assertEqual(catalog["starting_resources"], {"metal": 1000, "energy": 1000})
            self.assertEqual(po.check_outputs(po.build(REAL_BAR, REAL_SCRIPTS), out), [])
            (out / "catalog.json").write_text("{}\n", encoding="utf-8")
            self.assertEqual(po.check_outputs(po.build(REAL_BAR, REAL_SCRIPTS), out), ["catalog.json"])
        self.assertEqual(before, {str(p): sha(p) for p in FROZEN if p.exists()})

    def test_refuses_to_write_into_other_example_directories(self):
        result = po.build(REAL_BAR, REAL_SCRIPTS)
        for target in (REPO / "examples/bar-terrain-battles/inputs", REPO / "examples", REPO / "runs/x"):
            with self.subTest(target=target), self.assertRaises(ValueError):
                po.write_outputs(result, target)

    def test_committed_inputs_match_a_fresh_export_when_present(self):
        # Original A-C inputs are frozen historical qualification evidence.
        out = REPO / "examples/bar-opening/terrain-inputs"
        if not (out / "catalog.json").exists():
            self.skipTest("inputs not generated yet")
        self.assertEqual(po.check_outputs(po.build(REAL_BAR, REAL_SCRIPTS), out), [])


if __name__ == "__main__":
    unittest.main(verbosity=2)
