import copy
import json
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import terrain_choice_curriculum as c

ROOT = Path(__file__).resolve().parents[1]
CONSUMED = [ROOT / "examples/bar-extended-platoons/split-manifest.json",
            ROOT / "examples/bar-terrain-battles/manifest.json"]


class CurriculumTests(unittest.TestCase):
    def setUp(self):
        self.cases = c.build()
        self.consumed = c.consumed_seeds([p for p in CONSUMED if p.exists()])

    def test_default_curriculum_satisfies_its_own_contract(self):
        self.assertEqual(c.validate(self.cases, self.consumed), [])

    def test_generation_is_deterministic_and_seed_sensitive(self):
        self.assertEqual(c.build(), self.cases)
        other = c.build(seed=7)
        self.assertNotEqual([x["force_units_per_side"] for x in other], [x["force_units_per_side"] for x in self.cases])

    def test_consumed_manifests_are_actually_read(self):
        present = [p for p in CONSUMED if p.exists()]
        if not present:
            self.skipTest("consumed manifests absent")
        self.assertIn(751, self.consumed)  # terrain-battles seed
        self.assertTrue(all(not (c.SEED_RANGE[0] <= s <= c.SEED_RANGE[1]) for s in self.consumed))

    def test_no_ancestry_crosses_a_split_and_mirrors_stay_together(self):
        where = {}
        for case in self.cases:
            where.setdefault(c.ancestry_of(case), set()).add(case["split"])
        self.assertTrue(all(len(v) == 1 for v in where.values()))
        for ancestry, splits in where.items():
            orientations = {x["orientation"] for x in self.cases if c.ancestry_of(x) == ancestry}
            self.assertGreater(len(orientations), 1 if ancestry.startswith(("choke", "ridge")) else 0)

    def test_assessment_contains_unseen_ancestries_and_a_unseen_family(self):
        train = {c.ancestry_of(x) for x in self.cases if x["split"] in ("optimization", "validation")}
        assess = {c.ancestry_of(x) for x in self.cases if x["split"] == "assessment"}
        self.assertFalse(train & assess)
        fams = lambda s: {x["family"] for x in self.cases if x["split"] in s}
        self.assertTrue(fams(("assessment",)) - fams(("optimization", "validation")))

    def test_training_covers_orientations_classes_and_threat_patterns(self):
        for split in ("optimization", "validation"):
            group = [x for x in self.cases if x["split"] == split]
            self.assertEqual({x["orientation"] for x in group}, set(c.ORIENTATIONS))
            self.assertEqual({x["class_mix"] for x in group}, set(c.CLASS_MIXES))
            self.assertTrue({"short_threatened_long_safe", "short_safe_long_threatened", "both_threatened"}
                            <= {x["threat_pattern"] for x in group})

    def test_retention_holds_flat_large_force_and_quiet_choke_controls(self):
        group = [x for x in self.cases if x["split"] == "retention"]
        self.assertTrue(any(x["family"] == "flat_control" for x in group))
        self.assertTrue(any(x["force_units_per_side"] >= 121 for x in group))
        self.assertTrue(any(x["threat_pattern"] == "quiet_choke_defense" for x in group))
        self.assertTrue(any(x["family"] == "hill_decoy" for x in group))

    def test_force_sizes_span_singleton_to_hundreds_in_training(self):
        sizes = [x["force_units_per_side"] for x in self.cases if x["split"] == "optimization"]
        self.assertLessEqual(min(sizes), 3)
        self.assertGreaterEqual(max(sizes), 121)
        self.assertLessEqual(max(x["force_units_per_side"] for x in self.cases), 256)

    def test_hill_decoy_is_in_training_so_a_hill_bonus_would_be_penalized(self):
        self.assertTrue(any(x["family"] == "hill_decoy" and x["split"] == "optimization" for x in self.cases))
        self.assertTrue(all(not x["height_is_relevant"] or x["family"] in ("ridge_overwatch", "hill_decoy")
                            for x in self.cases))

    def test_violations_are_detected(self):
        bad = copy.deepcopy(self.cases)
        bad[0]["seed"] = bad[1]["seed"]
        self.assertTrue(any("duplicate seed" in p for p in c.validate(bad, self.consumed)))
        bad = copy.deepcopy(self.cases)
        victim = next(x for x in bad if x["split"] == "assessment")
        victim["split"] = "optimization"
        victim["id"] = c.case_id(victim)
        self.assertTrue(any("crosses splits" in p for p in c.validate(bad, self.consumed)))
        bad = copy.deepcopy(self.cases)
        self.assertTrue(any("already consumed" in p for p in c.validate(bad, {bad[0]["seed"]})))
        bad = copy.deepcopy(self.cases)
        bad[2]["force_units_per_side"] += 1
        self.assertTrue(any("does not match content" in p for p in c.validate(bad, self.consumed)))
        bad = [x for x in copy.deepcopy(self.cases) if x["family"] != "flat_control"]
        self.assertTrue(any("flat control" in p for p in c.validate(bad, self.consumed)))

    def test_budget_counts_every_arm_and_flags_authorization(self):
        budget = c.call_budget(self.cases)
        self.assertEqual(budget["arms_per_case"], 4)
        expected = sum(n * 4 for n in budget["per_split_cases"].values()) + sum(budget["determinism_twin_calls"].values())
        self.assertEqual(budget["total_calls"], expected)

    def test_cli_writes_and_refuses_overwrite(self):
        with tempfile.TemporaryDirectory() as d:
            out = Path(d) / "curriculum.json"
            c.main(["--out", str(out), "--consumed", *[str(p) for p in CONSUMED if p.exists()]])
            manifest = json.loads(out.read_text())
            self.assertIn("specification only", manifest["status"])
            self.assertEqual(len(manifest["cases"]), len(self.cases))
            with self.assertRaises(SystemExit):
                c.main(["--out", str(out)])


if __name__ == "__main__":
    unittest.main()
