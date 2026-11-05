"""Focused offline tests. Run: python -B -m unittest discover -s tools -p test_prepare_withdrawal_controls.py"""
import hashlib
import importlib.util
import json
import math
from pathlib import Path
import tempfile
import unittest

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent
SPEC = importlib.util.spec_from_file_location("controls", HERE / "prepare-withdrawal-controls.py")
controls = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(controls)
BUNDLE = ROOT / "examples/bar-withdrawal-controls"
OLD = ROOT / "examples/bar-withdrawal-purpose"
FIXED = {"armlab", "armhlt", "armllt", "armbeamer", "armrad"}


def read(path):
    return json.loads(Path(path).read_text(encoding="utf-8"))


def sha(path):
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


class WithdrawalControls(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.manifest = read(BUNDLE / "manifest.json")
        cls.units = read(BUNDLE / "inputs/catalog.json")["unit_catalog"]

    def test_hashes_frozen_entries_and_previous_bundle_are_untouched(self):
        for relative, digest in self.manifest["outputs"].items():
            self.assertEqual(sha(BUNDLE / relative), digest, relative)
        old = read(controls.SOURCE / "inputs/catalog.json")["unit_catalog"]
        self.assertEqual([n for n in old if self.units[n] != old[n]], [])
        previous = read(OLD / "manifest.json")
        for relative, digest in previous["outputs"].items():
            self.assertEqual(sha(OLD / relative), digest, relative)

    def test_the_assembly_circle_holds_every_obligated_unit_plus_one(self):
        for case in self.manifest["cases"]:
            circle = case["assembly_circle"]
            self.assertGreaterEqual(circle["stations_that_fit"], circle["obligated_mobile_units"] + 1)
            rally = case["rally"]
            again = controls.capacity(rally, circle["fixed_reservations"])
            self.assertEqual(again, circle["stations_that_fit"])
            for point in circle["fixed_reservations"]:
                self.assertGreaterEqual(math.hypot(point["x"] - rally["x"], point["z"] - rally["z"]), controls.SUPPORT_MIN_DISTANCE)

    def test_greedy_search_finds_fewer_stations_than_units_at_the_old_rally(self):
        # Lower bound only: a greedy search, not a proof that six cannot fit.
        # ACH-1041 rally: base plus three defenses at the rally.
        old = read(OLD / "manifest.json")
        case = [c for c in old["cases"] if c["id"] == "supported-fallback-a"][0]
        scenario = read(OLD / case["files"]["withdraw"])
        fixed = [s["position"] for s in scenario["spawns"] if s["side"] == 0 and s["definition"] in FIXED]
        mobile = [s for s in scenario["spawns"] if s["side"] == 0 and s["definition"] not in FIXED]
        self.assertLess(controls.capacity(case["rally"], fixed), len(mobile))

    def test_three_alternatives_share_every_spawn_and_differ_only_in_own_orders(self):
        for case in self.manifest["cases"]:
            arms = {a: read(BUNDLE / f) for a, f in case["files"].items()}
            self.assertEqual(set(arms), {"withdraw", "defend", "counterattack"})
            base = arms["withdraw"]
            for name, scenario in arms.items():
                self.assertEqual(scenario["spawns"], base["spawns"], name)
                self.assertEqual(scenario["bots"][1], base["bots"][1], name)
                self.assertEqual(scenario["mission_targets"][1], "pursuit-target")
            self.assertEqual([arms[a]["bots"][0]["mission"] for a in ("withdraw", "defend", "counterattack")],
                             ["withdraw", "defend", "raid"])
            self.assertEqual(arms["defend"]["mission_targets"][0], "hold-asset")
            self.assertEqual(arms["counterattack"]["mission_targets"][0], "counterattack-target")
            self.assertEqual(base["bots"][0]["arrival_radius"], controls.ARRIVAL_RADIUS)

    def test_pursuit_uses_only_legal_tracking_and_targets_the_slowest_unit(self):
        for case in self.manifest["cases"]:
            scenario = read(BUNDLE / case["files"]["withdraw"])
            names = {s.get("name"): s for s in scenario["spawns"]}
            ours = [s for s in scenario["spawns"] if s["side"] == 0 and s["definition"] not in FIXED]
            speeds = [self.units[s["definition"]]["simulation"]["max_speed"] for s in ours]
            self.assertEqual(self.units[names["pursuit-target"]["definition"]]["simulation"]["max_speed"], min(speeds))
            self.assertEqual(names["pursuer-radar"]["side"], 1)
            self.assertEqual(names["pursuer-radar"]["definition"], "armrad")
            flea = names["recon-side-1"]
            gap = math.hypot(flea["position"]["x"] - names["pursuit-target"]["position"]["x"],
                             flea["position"]["z"] - names["pursuit-target"]["position"]["z"])
            self.assertLessEqual(gap, self.units["armflea"]["sight_distance"])
            self.assertIn("no referee data", case["pursuit"]["legal_tracking"])

    def test_acceptance_is_declared_before_execution_and_new_seeds_are_unused(self):
        ids = {a["id"] for a in self.manifest["acceptance_declared_before_execution"]}
        self.assertEqual(ids, {"A1", "A2", "A3", "A4", "A5", "A6"})
        used = {307, 311, 313, 317, 401, 409, 601, 607}
        for case in self.manifest["cases"]:
            self.assertNotIn(case["seed"], used)

    def test_existing_output_is_refused(self):
        with tempfile.TemporaryDirectory() as existing:
            with self.assertRaisesRegex(ValueError, "refusing to overwrite"):
                controls.build(Path(existing), ROOT.parent / "minibar", ROOT.parent / "Beyond-All-Reason")


if __name__ == "__main__":
    unittest.main()
