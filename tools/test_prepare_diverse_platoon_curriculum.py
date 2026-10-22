"""Static qualification only: these tests never execute the heldout episodes."""
import importlib.util
import json
import math
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest

MODULE_PATH = Path(__file__).with_name("prepare-diverse-platoon-curriculum.py")
SPEC = importlib.util.spec_from_file_location("diverse_curriculum", MODULE_PATH)
curriculum = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(curriculum)


class DiverseCurriculumTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.root = curriculum.ROOT / "examples/bar-diverse-platoons"
        cls.manifest = json.loads((cls.root / "split-manifest.json").read_bytes())
        cls.catalog = json.loads((cls.root / "inputs/catalog.json").read_bytes())["unit_catalog"]

    def test_frozen_hashes_and_seed_partition(self):
        for relative, expected in self.manifest["output_sha256"].items():
            self.assertEqual(curriculum.digest((self.root / relative).read_bytes()), expected, relative)
        counts = {partition: 0 for partition in curriculum.SEEDS}
        identities = set()
        for record in self.manifest["scenarios"]:
            scenario = json.loads((self.root / record["path"]).read_bytes())
            counts[record["partition"]] += len(record["seeds"])
            self.assertEqual(record["seeds"], curriculum.SEEDS[record["partition"]])
            self.assertNotIn(curriculum.signature(scenario), identities)
            identities.add(curriculum.signature(scenario))
        self.assertEqual(counts, dict.fromkeys(curriculum.SEEDS, 8))
        self.assertFalse(set(curriculum.SEEDS["evaluation"]) &
                         set(sum([curriculum.SEEDS[p] for p in ["diagnostic", "training", "regression"]], [])))
        # Training config intentionally belongs to the executor; no hidden path
        # can accidentally enter a generator-created TrainerConfig.
        for path in self.root.glob("*.json"):
            obj = json.loads(path.read_bytes())
            self.assertNotIn("train", obj)
            self.assertNotIn("development", obj)

    def test_geometry_catalog_visibility_and_schema(self):
        for record in self.manifest["scenarios"]:
            scenario = json.loads((self.root / record["path"]).read_bytes())
            for point in curriculum.points(scenario):
                self.assertTrue(0 < point["x"] < 3072 and 0 < point["z"] < 1536, record["path"])
            spawns = scenario["spawns"]
            for spawn in spawns:
                self.assertLessEqual(set(spawn), {"definition", "name", "position", "side", "health_fraction"})
                self.assertIn(spawn["definition"], self.catalog)
            for index, first in enumerate(spawns):
                for second in spawns[index + 1:]:
                    distance = math.dist(list(first["position"].values()), list(second["position"].values()))
                    radii = sum(self.catalog[s["definition"]]["simulation"]["radius"] for s in [first, second])
                    self.assertGreater(distance, radii, record["path"])
            for side, target_name in enumerate(scenario.get("mission_targets", [])):
                if scenario["bots"][side]["mission"] != "raid":
                    continue
                target = next(s for s in spawns if s.get("name") == target_name)
                visible = any(math.dist(list(ally["position"].values()), list(target["position"].values()))
                              <= self.catalog[ally["definition"]]["sight_distance"]
                              for ally in spawns if ally["side"] == side)
                self.assertTrue(visible, record["path"])
            self.assertNotIn("hold", [b["mission"] for b in scenario["bots"]])
            self.assertTrue((self.root / record["partition"] / scenario["map_path"]).resolve().exists())

    def test_untouched_guards_and_reproducible_generator(self):
        for guard in self.manifest["existing_guards"]:
            archived = curriculum.archived_guard_path(guard["path"])
            self.assertEqual(curriculum.digest(archived.read_bytes()), guard["sha256"])
            scenario = json.loads(archived.read_bytes())
            for key, frozen in [("catalog_path", "inputs/catalog.json"), ("map_path", "inputs/map.json")]:
                resource = (archived.parent / scenario[key]).resolve()
                self.assertTrue(resource.is_file())
                self.assertEqual(curriculum.digest(resource.read_bytes()), self.manifest["output_sha256"][frozen])
        for record in self.manifest["scenarios"]:
            self.assertEqual(curriculum.digest((curriculum.BASE / record["source"]).read_bytes()), record["source_sha256"])
        with tempfile.TemporaryDirectory() as temp:
            output = Path(temp) / "new"
            generated = curriculum.prepare(output)
            self.assertEqual(json.loads(curriculum.encode(generated)), self.manifest)
            for path in self.root.rglob("*.json"):
                self.assertEqual(path.read_bytes(), (output / path.relative_to(self.root)).read_bytes())
            with self.assertRaises(ValueError):
                curriculum.prepare(output)

    def test_generator_with_only_preserved_source_archive(self):
        # A clean layout has no historical runs or older curriculum checkout.
        # Reproduction must depend only on the byte-preserved archive.
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            (root / 'tools').mkdir()
            script = root / 'tools' / MODULE_PATH.name
            shutil.copyfile(MODULE_PATH, script)
            shutil.copytree(curriculum.BASE, root / 'examples/bar-diverse-platoon-sources')
            output = root / 'generated'
            result = subprocess.run([sys.executable, str(script), '--out', str(output)],
                                    capture_output=True, text=True)
            self.assertEqual(result.returncode, 0, result.stderr)
            for path in self.root.rglob('*.json'):
                self.assertEqual(path.read_bytes(), (output / path.relative_to(self.root)).read_bytes())


if __name__ == "__main__":
    unittest.main()
