"""ACH-1046 offline fixture checks; no simulator is launched."""
import importlib.util
import json
import math
from pathlib import Path
import tempfile
import unittest

HERE = Path(__file__).resolve().parent
SPEC = importlib.util.spec_from_file_location("scale_battles", HERE / "prepare-scale-battles.py")
scale = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(scale)


class ScaleBattles(unittest.TestCase):
    def test_witness_has_full_roster_plus_spare_with_body_and_inset_margins(self):
        for count in (10, 20, 40):
            witness = scale.assembly_witness(count, {"x": 1200.0, "z": 1536.0}, 17.5)
            points = witness["points"]
            self.assertEqual(len(points), count + 1)
            self.assertGreater(witness["radius"], 128.0)
            for index, point in enumerate(points):
                self.assertLessEqual(math.dist(tuple(point.values()), (1200, 1536)) + 35.5, witness["radius"])
                for other in points[index + 1:]:
                    self.assertGreaterEqual(math.dist(tuple(point.values()), tuple(other.values())), 192.0)

    def test_close_spawns_are_rejected_instead_of_silently_spread(self):
        units = scale.read(scale.CATALOG)["unit_catalog"]
        spawns = [{"definition": "armpw", "side": 0, "position": {"x": 100, "z": 100}},
                  {"definition": "armwar", "side": 1, "position": {"x": 110, "z": 100}}]
        with self.assertRaisesRegex(ValueError, "spacing"):
            scale.validate_layout(spawns, units)

    def test_generated_cells_have_exact_mobile_counts_and_competing_orders(self):
        with tempfile.TemporaryDirectory() as directory:
            bundle = Path(directory) / "bundle"
            manifest = scale.build(bundle)
            self.assertEqual(len(manifest["cases"]), 10)
            units = scale.read(bundle / "inputs/catalog.json")["unit_catalog"]
            self.assertEqual((bundle / "inputs/catalog.json").read_bytes(), scale.CATALOG.read_bytes())
            for case in manifest["cases"]:
                scenario = scale.read(bundle / case["file"])
                counts = [sum(s["side"] == side and units[s["definition"]]["is_mobile"] for s in scenario["spawns"]) for side in (0, 1)]
                self.assertEqual(counts, case["mobile_counts"])
                self.assertEqual(scenario["map_size"], {"x": 6144, "z": 3072})
                self.assertEqual(scenario["bots"][1]["mission"], "raid" if case["mission"] in ("withdraw", "defend") else "defend")
                self.assertFalse(case["positive_training_label"])
                scale.validate_layout(scenario["spawns"], units)
                names = {s.get("name"): s for s in scenario["spawns"]}
                for side, target in enumerate(scenario["mission_targets"]):
                    if target is not None:
                        self.assertIn(target, names)
                    if scenario["bots"][side]["mission"] == "raid":
                        target_position = names[target]["position"]
                        radars = [spawn for spawn in scenario["spawns"] if spawn["side"] == side
                                  and units[spawn["definition"]].get("radar_radius", 0) > 0]
                        self.assertTrue(any(scale.distance(radar["position"], target_position)
                            <= units[radar["definition"]]["radar_radius"] for radar in radars),
                            "Raid target must be legally radar-observable from tick0")
                if case["mission"] == "withdraw":
                    self.assertTrue(case["armed_support"]["entry_covered"])
                    self.assertTrue(case["armed_support"]["stations_covered"])
                    self.assertEqual(case["independent_fixed_counts"]["armed_support"], 4)
                    self.assertEqual(case["fixed_counts_by_side"]["0"]["radar"], 2)
                    self.assertEqual(case["fixed_counts_by_side"]["1"]["radar"], 1)
                    witness = case["assembly_circle"]
                    self.assertEqual(scenario["bots"][0]["arrival_radius"], witness["radius"])
                    self.assertEqual(len(witness["points"]), counts[0] + 1)
                    for point in witness["points"]:
                        for fixed in witness["fixed_reservations"]:
                            self.assertGreaterEqual(math.dist(tuple(point.values()), tuple(fixed.values())), 192)
            for family, *_ in scale.FAMILIES:
                variants = [case for case in manifest["cases"] if case["family"] == family]
                a, b = [scale.read(bundle / case["file"]) for case in variants]
                by_name = {spawn["name"]: spawn for spawn in b["spawns"]}
                for spawn in a["spawns"]:
                    mirrored = by_name[spawn["name"]]["position"]
                    self.assertEqual(spawn["position"]["x"] + mirrored["x"], 6144)
                    self.assertEqual(spawn["position"]["z"] + mirrored["z"], 3072)
                self.assertEqual(a["max_ticks"], b["max_ticks"])
                self.assertNotEqual(a["seed"], b["seed"])
            for relative, digest in manifest["outputs"].items():
                self.assertEqual(scale.sha(bundle / relative), digest)

    def test_existing_bundle_is_never_overwritten(self):
        with tempfile.TemporaryDirectory() as directory:
            with self.assertRaisesRegex(ValueError, "overwrite"):
                scale.build(Path(directory))


if __name__ == "__main__":
    unittest.main()
