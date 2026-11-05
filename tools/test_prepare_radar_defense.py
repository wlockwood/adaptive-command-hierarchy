"""Focused offline tests. Run: python -B -m unittest discover -s tools -p test_prepare_radar_defense.py"""
import copy
import hashlib
import importlib.util
import json
from pathlib import Path
import tempfile
import unittest

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent
SPEC = importlib.util.spec_from_file_location("radar", HERE / "prepare-radar-defense.py")
radar = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(radar)
BUNDLE = ROOT / "examples/bar-radar-defense"


def read(path):
    return json.loads(Path(path).read_text(encoding="utf-8"))


def sha(path):
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


class RadarDefenseBundle(unittest.TestCase):
    def test_every_recorded_output_hash_matches_the_bundle(self):
        manifest = read(BUNDLE / "manifest.json")
        self.assertEqual(set(manifest["outputs"]), {
            "development/defend-offset-yard-radar-control.json",
            "development/defend-offset-yard-radar.json",
            "inputs/catalog.json", "inputs/manifest.json", "inputs/map.json", "inputs/unit-db-records.json"})
        for relative, digest in manifest["outputs"].items():
            self.assertEqual(sha(BUNDLE / relative), digest, relative)
        self.assertEqual(manifest["catalog_sha256"], sha(BUNDLE / "inputs/catalog.json"))

    def test_existing_unit_entries_map_and_source_scenario_are_unchanged(self):
        old = read(radar.SOURCE / "inputs/catalog.json")
        new = read(BUNDLE / "inputs/catalog.json")
        self.assertEqual(radar.changed_entries(old, new), [])
        self.assertEqual(set(new["unit_catalog"]) - set(old["unit_catalog"]), {"armrad"})
        self.assertEqual(sha(BUNDLE / "inputs/map.json"), sha(radar.SOURCE / "inputs/map.json"))
        manifest = read(BUNDLE / "manifest.json")
        self.assertEqual(manifest["source_scenario_sha256"], sha(radar.SOURCE_SCENARIO))

    def test_pair_differs_only_by_the_radar_spawn(self):
        with_radar = read(BUNDLE / "development/defend-offset-yard-radar.json")
        control = read(BUNDLE / "development/defend-offset-yard-radar-control.json")
        source = read(radar.SOURCE_SCENARIO)
        extra = [s for s in with_radar["spawns"] if s not in control["spawns"]]
        self.assertEqual(extra, [{"definition": "armrad", "name": "home-radar",
                                  "position": radar.RADAR_POSITION, "side": 0}])
        self.assertEqual(control["spawns"], source["spawns"])
        for key in set(source) - {"name", "catalog_path", "map_path", "spawns"}:
            self.assertEqual(with_radar[key], source[key], key)
            self.assertEqual(control[key], source[key], key)
        mobile_roster = [s for s in with_radar["spawns"] if s["side"] == 0 and s["definition"] != "armrad"]
        self.assertEqual(len(mobile_roster), len(source["spawns"]) - 6)

    def test_radar_source_facts_and_geometry_are_recorded_not_assumed(self):
        manifest = read(BUNDLE / "manifest.json")
        facts = manifest["added_definition_facts"]
        self.assertEqual((facts["radar_radius"], facts["weapons"], facts["is_mobile"]), (2100.0, 0, False))
        geometry = manifest["radar_geometry"]
        self.assertEqual(geometry["enemy_spawns_covered_at_tick0"], geometry["enemy_spawns"])
        self.assertEqual(geometry["avenue_samples_covered"], geometry["avenue_samples"])
        self.assertGreaterEqual(manifest["radar_spawn"]["min_spawn_clearance"], radar.MIN_SPAWN_CLEARANCE)
        scenario = read(BUNDLE / "development/defend-offset-yard-radar.json")
        again = radar.coverage(facts["radar_radius"], radar.RADAR_POSITION, scenario)
        self.assertEqual(again, geometry)

    def test_changed_frozen_entry_and_existing_output_are_refused(self):
        old = read(radar.SOURCE / "inputs/catalog.json")
        mutated = copy.deepcopy(old)
        mutated["unit_catalog"]["armwar"]["health"] += 1
        self.assertEqual(radar.changed_entries(old, mutated), ["armwar"])
        with tempfile.TemporaryDirectory() as existing:
            with self.assertRaisesRegex(ValueError, "refusing to overwrite"):
                radar.build(Path(existing), ROOT.parent / "minibar", ROOT.parent / "Beyond-All-Reason")


if __name__ == "__main__":
    unittest.main()
