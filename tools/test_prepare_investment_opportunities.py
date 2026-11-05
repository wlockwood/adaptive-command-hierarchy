import importlib.util
import json
from pathlib import Path
import tempfile
import unittest

SPEC = importlib.util.spec_from_file_location("prepare_investment", Path(__file__).with_name("prepare-investment-opportunities.py"))
prepare = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(prepare)


class PreparationTests(unittest.TestCase):
    def test_four_families_are_deterministic_source_priced_commander_starts(self):
        a = prepare.build_matrix(1240)
        b = prepare.build_matrix(1240)
        self.assertEqual(a, b)
        self.assertEqual(set(a), {"energy-deficit", "local-pressure", "builders-vacancy", "normal-baseline"})
        for name, cell in a.items():
            config = cell["config"]
            self.assertEqual(config["max_ticks"], 9000)
            self.assertTrue(config["capture_investment_offer_census"])
            self.assertFalse(config["builder_scheduling"]["event_driven_refill"])
            self.assertEqual(config["starting_resources"], dict(metal=1000, energy=1000))
            self.assertTrue(any(s["definition"] in ("armsolar", "armwin") for s in config["plans"][0][4:]))
            self.assertEqual([x["definition"] for x in config["starts"]], ["armcom", "armcom"])
            self.assertIsNone(config["investment_policy_per_side"][1])
            self.assertEqual(cell["catalog"], prepare.source_inputs()["catalog"])
            self.assertGreater(cell["metadata"]["authored_prefix_costs"][0]["metal"], 0)
            self.assertEqual(cell["metadata"]["initial_support_units"], [])
            prepare.validate_cell(cell)

    def test_variation_changes_inputs_and_preserves_unknown_vacancies(self):
        a, b = prepare.build_matrix(1240), prepare.build_matrix(1241)
        self.assertNotEqual(a["energy-deficit"]["config"]["plans"], b["energy-deficit"]["config"]["plans"])
        self.assertEqual(sum(s["definition"] == "armlab" for s in a["energy-deficit"]["config"]["plans"][0]), 2)
        self.assertEqual(a["normal-baseline"]["map"], prepare.source_inputs()["map"])
        for cell in a.values():
            self.assertTrue(cell["config"]["adaptive_economy_per_side"][0]["observed_expansion_sites"])
            self.assertNotIn("observed_vacancies", cell["config"])
        builders = a["builders-vacancy"]["config"]["plans"][0]
        self.assertEqual(sum(s["definition"] == "armck" for s in builders), 2)
        self.assertIn("armrad", [s["definition"] for s in builders])
        self.assertEqual(sum(s["definition"] == "armlab" for s in builders), 1)
        self.assertEqual(sum(s["definition"] == "armlab" for s in a["local-pressure"]["config"]["plans"][0]), 1)
        self.assertGreaterEqual(a["builders-vacancy"]["map"]["wind_min"], 8)

    def test_source_capacity_can_create_need_without_asserting_runtime_activity(self):
        matrix = prepare.build_matrix(1240)
        units = prepare.source_inputs()["catalog"]["unit_catalog"]
        factory, constructor = units["armlab"], units["armck"]
        pawn, warrior = units["armpw"], units["armwar"]
        self.assertTrue(constructor["can_assist"])
        self.assertTrue(factory["can_be_assisted"])
        two_factory_demand = 2 * factory["build_speed"] * pawn["energy_cost"] / pawn["build_time"]
        helper_demand = (factory["build_speed"] + 2 * constructor["build_speed"]) * warrior["energy_cost"] / warrior["build_time"]
        # The existing80E/s planner can overshoot by at most one source
        # structure's output. Use a conservative100E/s bound, not a fabricated
        # world forecast; activity, stocks and co-legal masks remain unknown.
        maximum_power = 100 + units["armcom"]["energy_make"] + 2 * constructor["energy_make"]
        self.assertGreater(two_factory_demand, maximum_power)
        self.assertGreater(helper_demand, maximum_power)
        for cell in matrix.values():
            income = units["armcom"]["metal_make"] + cell["map"]["metal_nodes"][0]["yield_value"] * units["armmex"]["extracts_metal"]
            self.assertLess(income, cell["config"]["adaptive_economy_per_side"][0]["target_metal_income"])

    def test_generation_two_retains_failed_inputs_and_declares_post_bootstrap_pressure(self):
        old = prepare.build_matrix(1240)
        new = prepare.build_matrix(1240, generation=2)
        self.assertGreater(old["energy-deficit"]["config"]["plans"][0][-3]["position"]["x"], 1300)
        self.assertEqual(new["normal-baseline"]["config"], old["normal-baseline"]["config"])
        for name in prepare.OPPORTUNITY_FAMILIES:
            cfg = new[name]["config"]
            self.assertEqual(new[name]["metadata"]["generation"], 2)
            self.assertEqual(cfg["starting_resources"], dict(metal=1000, energy=1000))
            home = cfg["starts"][0]["position"]
            for step in cfg["plans"][0]:
                if step["kind"] == "build" and step["producer_definition"] == "armcom":
                    distance = ((step["position"]["x"] - home["x"])**2 + (step["position"]["z"] - home["z"])**2)**0.5
                    self.assertLessEqual(distance, cfg["adaptive_economy_per_side"][0]["safety"]["home_radius"])
            self.assertTrue(all(step["not_before_tick"] >= 4200 for step in cfg["plans"][1] if step["kind"] == "produce"))

    def test_source_class_closure_rejects_gift_or_unknown_product(self):
        cell = prepare.build_matrix(1240)["energy-deficit"]
        cell["config"]["plans"][0][0]["definition"] = "invented_mex"
        with self.assertRaises(ValueError):
            prepare.validate_cell(cell)

    def test_coverage_requires_each_opportunity_family_but_separates_reference(self):
        matrix = prepare.build_matrix(1240)
        self.assertEqual(matrix["normal-baseline"]["metadata"]["role"], "reference")
        self.assertEqual(prepare.CONTRACT["minimum_decisions"], 20)
        self.assertEqual(prepare.CONTRACT["minimum_class_opportunities"], 3)
        with tempfile.TemporaryDirectory() as directory:
            prepare.write_matrix(Path(directory) / "matrix", 1240)
            receipt = json.loads((Path(directory) / "matrix/manifest.json").read_text())
            self.assertEqual(len(receipt["cases"]), 4)
            self.assertTrue(all(c["fixed_opponent_sha256"] for c in receipt["cases"]))


if __name__ == "__main__":
    unittest.main()
