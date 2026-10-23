"""Input qualification only; never load policy outcomes or execute any episode."""
import importlib.util
import json
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest

MODULE_PATH = Path(__file__).with_name("prepare-extended-platoon-curriculum.py")
SPEC = importlib.util.spec_from_file_location("extended_curriculum", MODULE_PATH)
curriculum = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(curriculum)


class ExtendedCurriculumTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.root = curriculum.ROOT / "examples/bar-extended-platoons"
        cls.manifest = json.loads((cls.root / "split-manifest.json").read_bytes())
        cls.catalog = json.loads((cls.root / "inputs/catalog.json").read_bytes())["unit_catalog"]

    def cases(self):
        for record in self.manifest["scenarios"]:
            yield record, json.loads((self.root / record["path"]).read_bytes())

    def test_frozen_bytes_exactly_reproduce_without_ignored_runs_or_other_generators(self):
        for path, expected in self.manifest["output_sha256"].items():
            self.assertEqual(curriculum.digest((self.root / path).read_bytes()), expected, path)
        with tempfile.TemporaryDirectory() as temp:
            isolated = Path(temp)
            tool = isolated / "tools" / MODULE_PATH.name
            tool.parent.mkdir()
            shutil.copyfile(MODULE_PATH, tool)
            archive = isolated / "examples/bar-diverse-platoon-sources"
            shutil.copytree(curriculum.BASE, archive)
            result = subprocess.run([sys.executable, str(tool)], cwd=isolated,
                                    capture_output=True, text=True, check=False)
            self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
            output = isolated / "examples/bar-extended-platoons"
            for path in output.rglob("*.json"):
                self.assertEqual(path.read_bytes(), (self.root / path.relative_to(output)).read_bytes(), str(path))

    def test_hash_mismatch_and_overwrite_refused_before_output_mutation(self):
        with self.assertRaisesRegex(ValueError, "refusing to overwrite"):
            curriculum.prepare(self.root)
        with tempfile.TemporaryDirectory() as temp:
            bad = Path(temp) / "bad.json"
            bad.write_bytes(b"{}\n")
            with self.assertRaisesRegex(ValueError, "source hash mismatch"):
                curriculum.checked_bytes(bad, "0"*64)

    def test_exact_partitions_and_seed_separation(self):
        counts = {}
        for record, obj in self.cases():
            partition = record["partition"]
            self.assertEqual(record["seeds"], curriculum.SEEDS[partition])
            self.assertEqual(obj["seed"], record["seeds"][0])
            counts[partition] = counts.get(partition, 0) + len(record["seeds"])
        self.assertEqual(counts, {"train": 16, "development": 12, "evaluation": 16})
        seed_sets = list(map(set, curriculum.SEEDS.values()))
        for i, seeds in enumerate(seed_sets):
            for other in seed_sets[i+1:]:
                self.assertFalse(seeds & other)
        self.assertFalse((seed_sets[0] | seed_sets[1]) & {7,19,31,43,101,103,211,223})
        missions = [obj["bots"][0]["mission"] for record,obj in self.cases() if record["partition"] == "development"]
        self.assertEqual(sorted(missions), ["defend", "raid", "raid", "raid", "raid", "withdraw"])

    def test_search_partition_metadata_declares_both_exposed_sets(self):
        self.assertEqual(self.manifest["rules"]["train"],
                         "Safe-search fitness and candidate ranking use both train and development (28 cells). "
                         "Development is exposed optimization/selection data, not held-out evaluation.")
        self.assertEqual(sum(len(r["seeds"]) for r in self.manifest["scenarios"]
                             if r["partition"] in ("train", "development")), 28)
        self.assertIn("Never execute or read outcomes", self.manifest["rules"]["evaluation"])

    def test_identity_dedup_against_earlier_input_receipts_only(self):
        earlier = set()
        # These are scenario identity receipts, never historical assessment outcomes.
        for folder in ("bar-diverse-platoons", "bar-headroom-platoons"):
            manifest = json.loads((curriculum.ROOT / "examples" / folder / "split-manifest.json").read_bytes())
            earlier.update(r["identity_sha256"] for r in manifest["scenarios"])
        for path in curriculum.BASE.rglob("*.json"):
            obj = json.loads(path.read_bytes())
            if isinstance(obj,dict) and "spawns" in obj:
                earlier.add(curriculum.signature(obj))
        identities = set()
        for record,obj in self.cases():
            identity = curriculum.signature(obj)
            self.assertNotIn(identity, earlier, record["path"])
            self.assertNotIn(identity, identities, record["path"])
            self.assertEqual(identity, record["identity_sha256"])
            identities.add(identity)
        self.assertEqual(len(identities),22)

    def test_actual_stats_missions_goals_sensors_and_legal_los_are_preserved(self):
        self.assertEqual(curriculum.digest((self.root/"inputs/catalog.json").read_bytes()), curriculum.CATALOG_SHA)
        self.assertEqual(curriculum.digest((self.root/"inputs/map.json").read_bytes()), curriculum.MAP_SHA)
        for record,obj in self.cases():
            source = json.loads((curriculum.BASE / record["source"]).read_bytes())
            curriculum.validate(obj,self.catalog)
            for key in ("max_ticks", "map_size", "sensors", "starting_resources", "mission_targets"):
                self.assertEqual(obj.get(key),source.get(key), record["path"])
            for actual,original in zip(obj["bots"],source["bots"]):
                actual = dict(actual)
                original = dict(original)
                rally = dict(original.pop("rally"))
                if record["mirrored_x"]:
                    rally["x"] = 3072-rally["x"]
                self.assertEqual(actual.pop("rally"),rally)
                self.assertEqual(actual,original)
            for spawn in obj["spawns"]:
                self.assertEqual(set(spawn)-{"name"}, {"definition", "side", "position"})
            self.assertEqual(curriculum.characterize(obj,self.catalog),
                             {key:record[key] for key in curriculum.characterize(obj,self.catalog)})

    def test_diversity_is_measured_and_reserved_is_more_than_seed_relabeling(self):
        records = self.manifest["scenarios"]
        exposed = [r for r in records if r["partition"] != "evaluation"]
        self.assertLess(min(r["hp_ratio"] for r in exposed),.9)
        self.assertGreater(max(r["hp_ratio"] for r in exposed),1.3)
        self.assertGreaterEqual(sum((r["arrival_time_spread_seconds"] or 0) >=25 for r in exposed),2)
        self.assertGreaterEqual(sum(bool(r["enemy_combat_indices_visible_at_tick0"]) for r in exposed),4)
        self.assertTrue(all(r["minimum_spawn_distance"] >=60 for r in records))
        for record,obj in self.cases():
            if "hidden-north" in obj["name"] or "hidden-south" in obj["name"] or "hidden-flash" in obj["name"]:
                self.assertIn(0,record["enemy_combat_indices_hidden_at_tick0"],record["path"])
        train_rosters = {json.dumps(r["rosters"],sort_keys=True) for r in records if r["partition"] == "train"}
        reserved_rosters = {json.dumps(r["rosters"],sort_keys=True) for r in records if r["partition"] == "evaluation"}
        self.assertGreaterEqual(len(reserved_rosters-train_rosters),5)
        self.assertLess(sum(p.stat().st_size for p in self.root.rglob("*") if p.is_file()),225*1024)


if __name__ == "__main__":
    unittest.main()
