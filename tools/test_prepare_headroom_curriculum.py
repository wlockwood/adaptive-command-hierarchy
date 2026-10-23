"""Static qualification only: these tests never execute an episode (D2 or reserved R2)."""
import importlib.util
import json
import math
from pathlib import Path
import tempfile
import unittest

MODULE_PATH = Path(__file__).with_name("prepare-headroom-curriculum.py")
SPEC = importlib.util.spec_from_file_location("headroom_curriculum", MODULE_PATH)
curriculum = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(curriculum)
ROOT = curriculum.ROOT


class HeadroomCurriculumTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.root = ROOT / "examples/bar-headroom-platoons"
        cls.manifest = json.loads((cls.root / "split-manifest.json").read_bytes())
        cls.catalog = json.loads((cls.root / "inputs/catalog.json").read_bytes())["unit_catalog"]

    def test_frozen_hashes_and_exact_reproduction(self):
        for relative, expected in self.manifest["output_sha256"].items():
            self.assertEqual(curriculum.digest((self.root / relative).read_bytes()), expected, relative)
        with tempfile.TemporaryDirectory() as temp:
            out = Path(temp) / "regenerated"
            curriculum.prepare(out)
            for path in sorted(out.rglob("*.json")):
                relative = path.relative_to(out)
                self.assertEqual(path.read_bytes(), (self.root / relative).read_bytes(), str(relative))

    def test_partitions_seeds_and_no_overlap_with_exposed_or_consumed_cases(self):
        counts = {}
        identities = set()
        for record in self.manifest["scenarios"]:
            counts[record["partition"]] = counts.get(record["partition"], 0) + len(record["seeds"])
            scenario = json.loads((self.root / record["path"]).read_bytes())
            ident = curriculum.signature(scenario)
            self.assertNotIn(ident, identities)
            identities.add(ident)
        self.assertEqual(counts, {"d2_train": 8, "d2_dev": 8, "r2": 12})
        reserved = set(curriculum.SEEDS["r2"])
        for seed in [7, 19, 31, 43, 101, 103, 211, 223]:
            self.assertNotIn(seed, reserved)
        # Name/seed/path independent identities differ from every earlier scenario file,
        # including the consumed evaluation set (hashes only; no outcome is read).
        earlier = set()
        for folder in ["examples/bar-diverse-platoons", "examples/bar-diverse-platoon-sources"]:
            for path in (ROOT / folder).rglob("*.json"):
                obj = json.loads(path.read_bytes())
                if isinstance(obj, dict) and "spawns" in obj and "bots" in obj:
                    earlier.add(curriculum.signature(obj))
        self.assertFalse(identities & earlier)

    def test_geometry_catalog_and_declared_initial_visibility(self):
        for record in self.manifest["scenarios"]:
            scenario = json.loads((self.root / record["path"]).read_bytes())
            for spawn in scenario["spawns"]:
                p = spawn["position"]
                self.assertTrue(0 < p["x"] < 3072 and 0 < p["z"] < 1536, record["path"])
                self.assertIn(spawn["definition"], self.catalog)
            self.assertEqual(sorted(record["enemy_visible_at_tick0"]),
                             sorted(curriculum.initial_visibility(scenario, self.catalog)), record["path"])
            mobiles = [s for s in scenario["spawns"] if s["definition"] != "armlab"]
            for i, a in enumerate(mobiles):
                for b in mobiles[i + 1:]:
                    self.assertGreaterEqual(math.dist(tuple(a["position"].values()), tuple(b["position"].values())), 60)
            # Inherited mission, caps and learner options; real catalog statistics only.
            source = json.loads((curriculum.BASE / curriculum.SOURCES[
                "defend" if record["path"].endswith("yard.json") else
                ("long" if record["max_ticks"] == 2010 else "short")]).read_bytes())
            self.assertEqual(scenario["max_ticks"], source["max_ticks"])
            learner = scenario["bots"][0]
            self.assertEqual(learner["station_recovery"], "supported")
            self.assertEqual(learner["surround_transit"], "separated")
            self.assertNotIn("policy_trace", learner)

    def test_declared_dimensions_actually_vary(self):
        spreads = [r["arrival_time_spread_seconds"] for r in self.manifest["scenarios"] if r["arrival_time_spread_seconds"]]
        ratios = [r["nominal_strength"]["hp_ratio"] for r in self.manifest["scenarios"]]
        self.assertGreaterEqual(max(spreads), 25)
        self.assertLess(min(ratios), 1.3)
        self.assertTrue(any(r["enemy_visible_at_tick0"] for r in self.manifest["scenarios"]))
        self.assertTrue(any(r["partition"] == "r2" and r["mission_pair"][0] == "defend" for r in self.manifest["scenarios"]))


if __name__ == "__main__":
    unittest.main()
