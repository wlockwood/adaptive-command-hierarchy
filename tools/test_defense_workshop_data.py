"""Workshop source contract tests; no native campaigns or sibling writes."""
import copy
import hashlib
import json
from pathlib import Path
import tempfile
import unittest

try:
    import defense_workshop_data as data
except ModuleNotFoundError:
    data = None


class WorkshopDataTests(unittest.TestCase):
    def setUp(self):
        self.assertIsNotNone(data, "workshop preparation implementation is missing")

    def test_stationary_alias_changes_only_mobility_and_building_fields(self):
        source = {"is_mobile": True, "is_building": False, "movement_class": "tank3",
                  "max_slope": 15, "footprint": [3, 3], "health": 620,
                  "metal_cost": 135, "energy_cost": 2200, "build_time": 3000,
                  "simulation": {"max_speed": 54, "acceleration": 24.543,
                    "braking": 90, "turn_rate": 64.9, "reverse_speed": 0,
                    "turn_in_place": True, "radius": 17.5,
                    "weapons": [{"range": 710, "damage": 182, "reload": 4.3,
                                 "projectile_gravity": 248.4}]}}
        catalog = {"unit_catalog": {"armart": source}}
        original = copy.deepcopy(catalog)
        converted, report = data.stationary_catalog(catalog)
        self.assertEqual(catalog, original, "conversion must not mutate source/mobile units")
        self.assertEqual(converted["unit_catalog"]["armart"], source)
        alias = converted["unit_catalog"]["stationary_armart"]
        self.assertEqual(alias["simulation"]["weapons"], source["simulation"]["weapons"])
        for key in ("health", "metal_cost", "energy_cost", "build_time", "footprint"):
            self.assertEqual(alias[key], source[key])
        self.assertFalse(alias["is_mobile"])
        self.assertTrue(alias["is_building"])
        self.assertIsNone(alias["movement_class"])
        self.assertEqual(alias["simulation"]["max_speed"], 0)
        self.assertAlmostEqual(alias["max_slope"], 0.2679491924311227)
        self.assertEqual(report[0]["source_definition"], "armart")
        self.assertEqual(report[0]["definition"], "stationary_armart")
        allowed = {"is_mobile", "is_building", "movement_class", "max_slope", "simulation"}
        self.assertLessEqual({k for k in alias if alias[k] != source[k]}, allowed)
        self.assertEqual(alias["simulation"]["radius"], 17.5)

    def test_palette_and_recipes_keep_source_factions_and_mobile_artillery(self):
        for faction, prefix, artillery in (("armada", "arm", "armart"),
                                           ("cortex", "cor", "corwolv")):
            entries = [u for u in data.PALETTE if u[1] == faction]
            self.assertEqual({u[2] for u in entries},
                             {"llt", "mlt", "hlt", "mrpc", "teeth", "wall", "artillery"})
            self.assertTrue(all(u[0].removeprefix("stationary_").startswith(prefix) for u in entries))
            self.assertEqual(data.RECIPES[faction]["artillery"], [artillery])
            self.assertEqual(data.EXTRACTORS[faction], prefix + "mex")

    def test_cortex_mrpc_exports_both_source_modes_with_shared_cooldown(self):
        self.assertTrue(hasattr(data, "export_workshop_source"),
                        "Cortex MRPC needs audited shared-script qualification")
        if not data.DEFAULT_BAR.is_dir():
            self.skipTest("local BAR source is unavailable")
        with tempfile.TemporaryDirectory() as td:
            exported = data.export_workshop_source(Path(td), data.DEFAULT_BAR,
                                                   ("armguard", "corpun"), 90, "test map radius")
            weapons = exported["catalog"]["unit_catalog"]["corpun"]["simulation"]["weapons"]
            self.assertEqual([w["source_mount"] for w in weapons], [1, 2])
            self.assertEqual({w["exclusive_group"] for w in weapons}, {"corpun:smart_trajectory"})
            self.assertEqual([w["high_trajectory"] for w in weapons], [False, True])
            self.assertEqual([w["damage"] for w in weapons], [350.0, 350.0])
            # Existing native source exporter normalizes weapon floats to four
            # decimal places; source reloadtime is 3.16667 in both modes.
            self.assertEqual([w["reload"] for w in weapons], [3.1667, 3.1667])

    def test_copy_map_checks_registered_bytes_and_preserves_all_map_layers(self):
        with tempfile.TemporaryDirectory() as td:
            source, destination = Path(td) / "original.json", Path(td) / "copy.json"
            raw = b'{"content_hash":"source-identity","heights":{"values":[3]},"metal_nodes":[{"yield_value":4}],"passability":[true]}'
            source.write_bytes(raw)
            data.copy_registered_map(source, destination, hashlib.sha256(raw).hexdigest())
            self.assertEqual(destination.read_bytes(), raw)
            with self.assertRaisesRegex(ValueError, "hash"):
                data.copy_registered_map(source, destination, "0" * 64)
            self.assertEqual(destination.read_bytes(), raw)


class PreparedBundleTests(unittest.TestCase):
    def test_prepared_bundle_catalogs_are_map_projected_and_aliases_preserve_weapons(self):
        self.assertIsNotNone(data, "workshop preparation implementation is missing")
        path = data.DEFAULT_OUTPUT / "bundle.json"
        if not path.exists():
            self.skipTest("run prepare-defense-workshop.py for source integration checks")
        bundle = json.loads(path.read_bytes())
        self.assertEqual(bundle["schema_version"], 1)
        self.assertEqual(len(bundle["cases"]), 4)
        self.assertEqual(len(bundle["maps"]), 2)
        self.assertEqual(len(bundle["units"]), 14)
        for map_id, record in bundle["maps"].items():
            world = json.loads(Path(record["path"]).read_bytes())
            catalog = json.loads(Path(record["catalog_path"]).read_bytes())["unit_catalog"]
            projection = json.loads(Path(record["projection_path"]).read_bytes())
            self.assertEqual(projection["gravity"], world["ach_provenance"]["gravity"])
            self.assertEqual(projection["extractor_radius"], world["continuous_metal"]["extractor_radius"])
            self.assertEqual(hashlib.sha256(Path(record["path"]).read_bytes()).hexdigest(), record["source_sha256"])
            for original in ("armart", "corwolv"):
                self.assertTrue(catalog[original]["is_mobile"])
                self.assertEqual(catalog[original]["simulation"]["weapons"],
                                 catalog["stationary_" + original]["simulation"]["weapons"])
            for faction, threats in bundle["recipes"].items():
                self.assertGreater(catalog[bundle["extractors"][faction]]["extracts_metal"], 0)
                for ids in threats.values():
                    for definition in ids:
                        self.assertTrue(catalog[definition]["is_mobile"])
            for case in (c for c in bundle["cases"] if c["map_id"] == map_id):
                self.assertEqual(case["bounds"]["max"], [world["width"], world["depth"]])
                for income in case["metal_income"]:
                    node = world["metal_nodes"][income["node_index"]]
                    self.assertEqual(income["raw_deposit_value"], node["yield_value"])
                    self.assertAlmostEqual(income["metal_per_second"], node["yield_value"] * 0.001)
        for unit in bundle["units"]:
            cost = unit["cost"]
            self.assertAlmostEqual(cost["resource_value"], cost["metal"] + cost["energy"] / 60)


if __name__ == "__main__":
    unittest.main()
