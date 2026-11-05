"""Focused offline tests. Run: python -B -m unittest discover -s tools -p test_prepare_withdrawal_purpose.py"""
import hashlib
import importlib.util
import json
from pathlib import Path
import tempfile
import unittest

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent
SPEC = importlib.util.spec_from_file_location("purpose", HERE / "prepare-withdrawal-purpose.py")
purpose = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(purpose)
BUNDLE = ROOT / "examples/bar-withdrawal-purpose"
CONSUMED_SEEDS = {7, 19, 31, 43, 53, 67, 79, 97, 101, 103, 307, 311, 313, 317, 401, 409}


def read(path):
    return json.loads(Path(path).read_text(encoding="utf-8"))


def sha(path):
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


class WithdrawalPurposeBundle(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.manifest = read(BUNDLE / "manifest.json")
        cls.units = read(BUNDLE / "inputs/catalog.json")["unit_catalog"]

    def test_recorded_hashes_match_and_frozen_entries_are_unchanged(self):
        for relative, digest in self.manifest["outputs"].items():
            self.assertEqual(sha(BUNDLE / relative), digest, relative)
        old = read(purpose.SOURCE / "inputs/catalog.json")["unit_catalog"]
        self.assertEqual([n for n in old if self.units.get(n) != old[n]], [])
        self.assertEqual(sha(BUNDLE / "inputs/map.json"), sha(purpose.SOURCE / "inputs/map.json"))
        self.assertEqual(self.manifest["historical_control"]["sha256"], sha(purpose.HISTORICAL))

    def test_ten_cases_two_alternatives_each_with_new_seeds_and_a_parity_control(self):
        cases = self.manifest["cases"]
        self.assertEqual(len(cases), 10)
        self.assertEqual({c["family"] for c in cases}, set(purpose.families()))
        self.assertEqual({c["split"] for c in cases}, {"train", "development"})
        for case in cases:
            self.assertEqual(set(case["files"]), {"withdraw", "hold"})
            self.assertNotIn(case["seed"], CONSUMED_SEEDS)
            self.assertTrue(case["reason_for_order"] and case["destination_advantage"])
        self.assertTrue(any(c["family"] == "parity-hold-control" for c in cases))

    def test_alternatives_share_forces_and_differ_only_in_the_own_bot_order(self):
        for case in self.manifest["cases"]:
            w = read(BUNDLE / case["files"]["withdraw"])
            h = read(BUNDLE / case["files"]["hold"])
            for key in set(w) - {"bots", "name"}:
                self.assertEqual(w[key], h[key], (case["id"], key))
            self.assertEqual(w["bots"][1], h["bots"][1])
            self.assertEqual((w["bots"][0]["mission"], h["bots"][0]["mission"]), ("withdraw", "hold"))
            self.assertEqual(w["mission_targets"], [None, "home-base"])

    def test_reasons_are_computed_from_the_catalog_not_asserted(self):
        for case in self.manifest["cases"]:
            ours = [s for s in read(BUNDLE / case["files"]["withdraw"])["spawns"]
                    if s["side"] == 0 and self.units[s["definition"]]["is_mobile"]]
            hp = sum(self.units[s["definition"]]["health"] * s.get("health_fraction", 1.0) for s in ours)
            self.assertAlmostEqual(hp, case["strength_authoring_table"]["ours"]["hp"], places=1)
        parity = [c for c in self.manifest["cases"] if c["family"] == "parity-hold-control"][0]["strength_authoring_table"]
        self.assertEqual(parity["ours"]["hp"], parity["pursuers"]["hp"])
        self.assertEqual(parity["ours"]["dps"], parity["pursuers"]["dps"])
        escape = [c for c in self.manifest["cases"] if c["family"] == "outmatched-escape"][0]["strength_authoring_table"]
        self.assertGreater(escape["ours"]["speed_min"], escape["pursuers"]["speed_max"])

    def test_rally_defenses_are_immobile_armed_and_at_the_rally(self):
        for case in self.manifest["cases"]:
            scenario = read(BUNDLE / case["files"]["withdraw"])
            defenses = [s for s in scenario["spawns"] if s.get("name", "").startswith("rally-defense")]
            self.assertEqual(bool(defenses), case["support_units_are_structures"])
            for spawn in defenses:
                unit = self.units[spawn["definition"]]
                self.assertFalse(unit["is_mobile"])
                self.assertTrue(unit["simulation"]["weapons"])
                dx = spawn["position"]["x"] - case["rally"]["x"]
                dz = spawn["position"]["z"] - case["rally"]["z"]
                self.assertLessEqual((dx * dx + dz * dz) ** 0.5, 200)
            base = [s for s in scenario["spawns"] if s.get("name") == "home-base"]
            self.assertEqual(base[0]["position"], case["rally"])

    def test_bad_family_and_existing_output_are_refused(self):
        with self.assertRaisesRegex(ValueError, "family invariant violated"):
            purpose.need(False, "x")
        with tempfile.TemporaryDirectory() as existing:
            with self.assertRaisesRegex(ValueError, "refusing to overwrite"):
                purpose.build(Path(existing), ROOT.parent / "minibar", ROOT.parent / "Beyond-All-Reason")


if __name__ == "__main__":
    unittest.main()
