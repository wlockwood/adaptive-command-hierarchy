import copy
import unittest

from tools import phase_b_continuity_smoke as smoke


class ContinuitySmokeTests(unittest.TestCase):
    def test_scenario_reuses_the_pinned_layout_without_mutating_its_source(self):
        source = {"name": "old [baseline]", "seed": 7, "map_path": "old-map",
                  "catalog_path": "old-catalog", "schema_version": 3,
                  "macro_strategy_per_side": [{"feasible_supply": True}, {"reactive": True}],
                  "multiwave": {"reactive_opponent": "early_raider"}}
        original = copy.deepcopy(source)
        result = smoke.fresh_scenario(source, "early_raider", 123)
        self.assertEqual(source, original)
        self.assertEqual(result["name"], "schema3-continuity-early_raider")
        self.assertEqual(result["seed"], 123)
        self.assertEqual(result["map_path"], source["map_path"])
        self.assertEqual(result["macro_strategy_per_side"], source["macro_strategy_per_side"])

    def test_wrong_or_non_schema3_style_is_rejected(self):
        with self.assertRaises(ValueError):
            smoke.fresh_scenario({"schema_version": 2, "multiwave": {}}, "early_raider", 123)
        with self.assertRaises(ValueError):
            smoke.fresh_scenario({"schema_version": 3, "multiwave": {"reactive_opponent": "eco_greed"}}, "early_raider", 123)


if __name__ == "__main__":
    unittest.main()
