"""Pure Stage D fixture generator checks; never invokes the simulator."""
import copy
import importlib.util
import json
from pathlib import Path
import tempfile
import unittest

SPEC = importlib.util.spec_from_file_location("placement", Path(__file__).with_name("prepare-opening-placement.py"))
placement = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(placement)


class PlacementFixtureTests(unittest.TestCase):
    def test_ridge_masks_follow_actual_corner_gradient_and_allterrain_slope(self):
        catalog = {"unit_catalog": {
            "ordinary": {"is_mobile": True, "movement_class": "bot", "max_slope": 20},
            "shared_strict": {"is_mobile": True, "movement_class": "bot", "max_slope": 14},
            "allterrain": {"is_mobile": True, "movement_class": "spider", "max_slope": 255},
        }}
        limits = placement.movement_limits(catalog)
        self.assertAlmostEqual(limits["bot"]["ratio"], __import__("math").tan(__import__("math").radians(14)))
        self.assertGreater(limits["spider"]["ratio"], 1000)
        heights = [10, 266, 10, 266]
        self.assertAlmostEqual(placement.cell_slope(heights, 2, 0, 0), 4.)

    def test_eight_preregistered_contrasts_and_exact_two_capture_choices(self):
        bundle = placement.build()
        manifest = bundle["manifest.json"]
        self.assertEqual(len(manifest["episodes"]), 8)
        self.assertEqual(sum(item["capture_replay"] for item in manifest["episodes"]), 2)
        self.assertEqual([e["variant_side"] for e in manifest["episodes"][:4]], [0] * 4)
        self.assertEqual([e["variant_side"] for e in manifest["episodes"][4:]], [1] * 4)
        self.assertTrue(manifest["optional_plasma"]["deferred"])
        self.assertNotIn("winner", manifest)

    def test_maps_are_connected_at_ground_gap_flat_on_plateau_and_protect_mex_slots(self):
        bundle = placement.build()
        for layout, gap in [(0, 2048), (1, 1408)]:
            world = bundle[f"map-layout{layout}.json"]
            nodes = world["metal_nodes"]
            self.assertEqual(len(nodes), 8)
            self.assertTrue(all(node["yield_value"] == 2000 for node in nodes))
            self.assertGreater(placement.minimum_node_separation(nodes), 1000)
            self.assertEqual(placement.height_at(world, 2048, gap), 10)
            self.assertEqual(placement.height_at(world, 2048, 256), 266)
            ordinary = next(layer for layer in world["passability"] if layer["movement_class"] == "bot2")
            spider = next(layer for layer in world["passability"] if layer["movement_class"] == "sbot2")
            self.assertTrue(ordinary["passable"][4 * 64 + 31])  # flat plateau, not an elevation ban
            self.assertFalse(ordinary["passable"][4 * 64 + 30])
            self.assertTrue(spider["passable"][4 * 64 + 30])
            self.assertTrue(all(ordinary["passable"][(gap // 64) * 64 + x] for x in range(64)))
            for x, z in [(1920, 768), (2176, 3328)]:
                self.assertTrue(all(placement.height_at(world, x + dx, z + dz) == 10 for dx in [-16, 0, 16] for dz in [-16, 0, 16]))

    def test_dependency_remap_and_uniform_army_start_resources_and_permissions(self):
        bundle = placement.build()
        baseline = json.loads(placement.DEFAULT_SCENARIO.read_text())["plans"]
        original_army = [[s["definition"] for s in plan if s["kind"] == "produce"] for plan in baseline]
        for episode in bundle["manifest.json"]["episodes"]:
            scenario = bundle[episode["scenario"]]
            self.assertEqual(scenario["max_ticks"], 9000)
            self.assertEqual(scenario["qualification_stage"], "D")
            self.assertEqual(scenario["starting_resources"], {"metal": 1000, "energy": 1000})
            self.assertEqual(scenario["investment_limit"], {"metal": 10000, "energy": 100000})
            for side, plan in enumerate(scenario["plans"]):
                self.assertEqual([s["definition"] for s in plan if s["kind"] == "produce"], original_army[side])
                for index, step in enumerate(plan):
                    self.assertTrue(all(0 <= dependency < index for dependency in step["after"]))
            variant = scenario["plans"][episode["variant_side"]]
            towers = [step for step in variant if step["definition"] == "armllt"]
            self.assertEqual(len(towers), {"no-defense": 0, "greed": 0, "choke": 2, "fortress": 4}[episode["contrast"]])
            if episode["contrast"] == "greed":
                extra = variant[-1]
                self.assertEqual(extra["definition"], "armmex")
                self.assertEqual(extra["producer_definition"], "armck")
                self.assertNotIn("siting", extra)
            if episode["contrast"] == "choke":
                self.assertTrue(all(step["siting"] == "approach" for step in towers))

    def test_removed_dependency_is_replaced_by_its_real_ancestors(self):
        steps = [{"after": []}, {"after": [0]}, {"after": [1]}]
        remapped, indices = placement.remove_steps(steps, {1})
        self.assertEqual(indices, {0: 0, 2: 1})
        self.assertEqual(remapped[1]["after"], [0])

    def test_output_checks_frozen_inputs_and_refuses_changed_existing_output(self):
        inputs = [placement.DEFAULT_SCENARIO, placement.DEFAULT_CATALOG, placement.DEFAULT_MAP]
        before = [path.read_bytes() for path in inputs]
        with tempfile.TemporaryDirectory() as temp:
            out = Path(temp) / "placement"
            placement.write_bundle(placement.build(), out)
            placement.write_bundle(placement.build(), out, check=True)
            (out / "map-layout0.json").write_text("{}")
            with self.assertRaises(ValueError): placement.write_bundle(placement.build(), out, check=True)
            with self.assertRaises(FileExistsError): placement.write_bundle(placement.build(), out)
        self.assertEqual([path.read_bytes() for path in inputs], before)


if __name__ == "__main__": unittest.main()
