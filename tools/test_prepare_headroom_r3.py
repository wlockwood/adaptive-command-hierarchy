"""Static qualification only: these tests never execute an episode on the reserved R3 set."""
import importlib.util
import json
from pathlib import Path
import tempfile
import unittest

MODULE_PATH = Path(__file__).with_name("prepare-headroom-r3.py")
SPEC = importlib.util.spec_from_file_location("headroom_r3", MODULE_PATH)
r3 = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(r3)
ROOT = r3.ROOT


class HeadroomR3Tests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.root = ROOT / "examples/bar-headroom-platoons-r3"
        cls.manifest = json.loads((cls.root / "split-manifest.json").read_bytes())

    def test_frozen_hashes_and_exact_reproduction(self):
        for relative, expected in self.manifest["output_sha256"].items():
            self.assertEqual(r3.base.digest((self.root / relative).read_bytes()), expected, relative)
        with tempfile.TemporaryDirectory() as temp:
            out = Path(temp) / "regenerated"
            r3.prepare(out)
            for path in sorted(out.rglob("*.json")):
                self.assertEqual(path.read_bytes(), (self.root / path.relative_to(out)).read_bytes())

    def test_no_overlap_with_any_earlier_scenario_or_seed(self):
        identities = {r["identity_sha256"] for r in self.manifest["scenarios"]}
        self.assertEqual(len(identities), 6)
        earlier = set()
        for folder in ["examples/bar-diverse-platoons", "examples/bar-diverse-platoon-sources", "examples/bar-headroom-platoons"]:
            for path in (ROOT / folder).rglob("*.json"):
                obj = json.loads(path.read_bytes())
                if isinstance(obj, dict) and "spawns" in obj and "bots" in obj:
                    earlier.add(r3.base.signature(obj))
        self.assertFalse(identities & earlier)
        self.assertFalse(set(self.manifest["seeds"]["r3"]) & {7, 19, 31, 43, 101, 103, 211, 223, 401, 409, 501, 502, 503, 504})

    def test_declared_visibility_and_inherited_options(self):
        catalog = json.loads((self.root / "inputs/catalog.json").read_bytes())["unit_catalog"]
        for record in self.manifest["scenarios"]:
            scenario = json.loads((self.root / record["path"]).read_bytes())
            self.assertEqual(sorted(record["enemy_visible_at_tick0"]),
                             sorted(r3.base.initial_visibility(scenario, catalog)))
            self.assertEqual(scenario["bots"][0]["station_recovery"], "supported")
            self.assertNotIn("policy_trace", scenario["bots"][0])


if __name__ == "__main__":
    unittest.main()
