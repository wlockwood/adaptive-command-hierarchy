"""Pure prospective-input checks; no executable/native API is imported or run."""
import copy
import importlib.util
from pathlib import Path
import tempfile
import unittest

SPEC = importlib.util.spec_from_file_location("strategic_preparation", Path(__file__).with_name("prepare-strategic-opening.py"))
MODULE = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(MODULE)


class StrategicPreparation(unittest.TestCase):
    def setUp(self):
        self.base = MODULE.read(MODULE.ROOT / MODULE.SOURCE_PINS["base-open-rolling.json"][0])
        self.catalog = MODULE.read(MODULE.ROOT / MODULE.SOURCE_PINS["catalog.json"][0])["unit_catalog"]

    def test_pairs_change_only_assignment_and_name(self):
        for left, right in ((0, 1), (2, 3)):
            configs = [MODULE.case_config(self.base, MODULE.CASES[i]) for i in (left, right)]
            self.assertNotEqual(configs[0]["macro_strategy_per_side"], configs[1]["macro_strategy_per_side"])
            for c in configs:
                c.pop("name")
                c["macro_strategy_per_side"][0].pop("assignment")
            self.assertEqual(*configs)

    def test_disabled_control_has_same_normal_mechanics(self):
        enabled = MODULE.case_config(self.base, MODULE.CASES[0])
        disabled = MODULE.case_config(self.base, MODULE.CASES[4])
        self.assertNotIn("macro_strategy_per_side", disabled)
        enabled.pop("macro_strategy_per_side")
        for c in (enabled, disabled):
            for key in ("name", "capture_replay", "full_rate_replay"):
                c.pop(key)
        self.assertEqual(enabled, disabled)

    def test_stock_resources_producers_and_recon_classification_are_preserved(self):
        for row in MODULE.CASES:
            c = MODULE.case_config(self.base, row)
            MODULE.validate_case(c, self.catalog)
            self.assertEqual(c["starting_resources"], self.base["starting_resources"])
            self.assertEqual(c["scout_definitions"], ["armflea"])
            products = [j["definition"] for j in c["plans"][0] if j["kind"] == "produce"]
            self.assertEqual(products, ["armck", "armwar", "armpw", "armpw", "armflea"])
            self.assertIsNone(c["adaptive_economy_per_side"][1])
            self.assertTrue(c["continued_production"])

    def test_low_wind_changes_no_yield_terrain_or_resource_stats(self):
        base_map = MODULE.read(MODULE.ROOT / MODULE.SOURCE_PINS["base-map.json"][0])
        normal = MODULE.map_config(base_map)
        stress = MODULE.map_config(base_map, True)
        self.assertEqual((normal["wind_min"], normal["wind_max"]), (0, 20))
        self.assertEqual((stress["wind_min"], stress["wind_max"]), (0, 4))
        for m in (normal, stress):
            for key in ("map_name", "content_hash", "wind_max"):
                m.pop(key)
        self.assertEqual(normal, stress)
        self.assertEqual(sorted(n["yield_value"] for n in normal["metal_nodes"]), sorted(n["yield_value"] for n in base_map["metal_nodes"]))

    def test_source_analytic_allowances_contest_first_discretionary_warrior(self):
        # These are authored cost arithmetic, not a duplicate native planner.
        stock = lambda name: self.catalog[name]["metal_cost"]
        fixed = sum(stock(n) for n in ("armmex", "armlab", "armck", "armwar", "armpw", "armpw", "armflea"))
        normal = fixed + stock("armsolar") + 5 * stock("armwin")
        stress = fixed + 4 * stock("armsolar")
        self.assertEqual((normal, stress), (1414, 1679))
        for bootstrap in (normal, stress):
            free = MODULE.INVESTMENT_METAL - bootstrap
            self.assertLess(free * .25, stock("armwar"))
            self.assertGreaterEqual(free * .75, stock("armwar"))

    def test_new_only_preparation_uses_copied_inputs_and_rejects_tampering(self):
        with tempfile.TemporaryDirectory() as tmp:
            out = Path(tmp) / "bundle"
            manifest = MODULE.prepare(out)
            self.assertEqual(MODULE.check(out), [])
            self.assertEqual(sum(row["capture_replay"] for row in manifest["cases"]), 4)
            with self.assertRaises(FileExistsError):
                MODULE.prepare(out)
            target = out / "normal-military.json"
            c = MODULE.read(target)
            c["plans"][1].append(copy.deepcopy(c["plans"][1][-1]))
            target.write_bytes(MODULE.canonical(c))
            self.assertTrue(MODULE.check(out))


if __name__ == "__main__":
    unittest.main()
