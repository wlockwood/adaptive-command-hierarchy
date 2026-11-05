import json
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import terrain_choice_table as t

UNITS = {
    "a": {"metal_cost": 100.0, "energy_cost": 600.0},  # value 110
    "b": {"metal_cost": 50.0, "energy_cost": 0.0},  # value 50
}


def row(case, mode, success, lost_metal, status="exited", ticks=1000, family="flat_control", partition="train"):
    base = {"case": case, "mode": mode, "family": family, "partition": partition, "units": [2, 2], "band": 0,
            "label": f"{case:02d}-{partition}-{family}-{mode}", "status": status}
    if status == "exited":
        base.update(success=success, losses=1, lost={"metal": lost_metal, "energy": 0.0}, ticks=ticks,
                    rejected=0, final_state_hash=case * 7 + len(mode))
    return base


class ArmTableTests(unittest.TestCase):
    def test_initial_value_uses_only_requested_side_mobile_units(self):
        scenario = {"spawns": [
            {"name": "mobile-0-0", "definition": "a"}, {"name": "mobile-0-1", "definition": "b"},
            {"name": "mobile-1-0", "definition": "a"}, {"name": "protected-asset", "definition": "a"}]}
        self.assertAlmostEqual(t.initial_mobile_value(scenario, UNITS, 0), 160.0)
        self.assertAlmostEqual(t.initial_mobile_value(scenario, UNITS, 1), 110.0)

    def test_value_is_metal_plus_energy_over_sixty(self):
        self.assertAlmostEqual(t.lost_value({"metal": 10, "energy": 120}), 12.0)

    def test_timeout_has_no_outcome_and_loss_fraction_is_capped(self):
        self.assertIsNone(t.outcome_from_row(row(0, "off", False, 0, status="timeout"), 100.0))
        o = t.outcome_from_row(row(0, "off", False, 500), 100.0)
        self.assertEqual(o["loss_fraction"], 1.0)
        self.assertEqual(o["score"], -1.0)

    def test_effective_difference_ignores_small_score_gaps_but_not_goal_flips(self):
        small = {"success": True, "score": 0.95}
        other = {"success": True, "score": 0.90}
        self.assertEqual(t.effective_difference(small, other), 0.0)
        flip_a = {"success": True, "score": 0.02}
        flip_b = {"success": False, "score": 0.0}
        self.assertAlmostEqual(t.effective_difference(flip_a, flip_b), 0.02)
        self.assertLess(t.effective_difference(flip_b, flip_a), 0)

    def _table(self):
        rows = []
        # case 0: safer rescues; case 1: shortest better; case 2: identical; case 3: safer timed out
        spec = {0: [(False, 100), (False, 100), (True, 10)], 1: [(True, 50), (True, 5), (False, 50)],
                2: [(True, 10), (True, 10), (True, 10)]}
        for case, arms in spec.items():
            for mode, (ok, lost) in zip(t.ARMS, arms):
                rows.append(row(case, mode, ok, lost))
        rows += [row(3, "off", True, 10), row(3, "shortest", True, 10), row(3, "safer", False, 0, status="timeout")]
        return t.build_table(rows, {0: 100.0, 1: 100.0, 2: 100.0, 3: 100.0})

    def test_labels_context_dependence_and_incomplete_cases_are_reported_not_dropped(self):
        stats = t.summarize(self._table())
        self.assertEqual(stats["labels"], {"safer_better": 1, "shortest_better": 1, "within_noise": 1, "incomplete": 1})
        self.assertEqual(stats["incomplete_cases"], [3])
        self.assertTrue(stats["context_dependent"])
        self.assertEqual(stats["complete_candidate_pairs"], 3)
        self.assertGreater(stats["headroom_over_best_constant"], 0.0)

    def test_oracle_never_below_any_constant_and_bootstrap_is_deterministic(self):
        a = t.summarize(self._table())
        b = t.summarize(self._table())
        self.assertEqual(a["headroom_over_best_constant_bootstrap_95"], b["headroom_over_best_constant_bootstrap_95"])
        self.assertGreaterEqual(a["mean_score"]["oracle"], max(a["mean_score"]["shortest"], a["mean_score"]["safer"]))
        lo, hi = a["headroom_over_best_constant_bootstrap_95"]
        self.assertLessEqual(lo, hi)
        self.assertGreaterEqual(lo, 0.0)

    def test_three_arm_keeps_off_first_on_ties_and_excludes_incomplete(self):
        s = t.summarize_with_off(self._table())
        self.assertEqual(s["complete_triples"], 3)
        self.assertEqual(s["excluded_cases"], [3])
        self.assertEqual(s["preferred_arm_by_case"]["2"], "off")
        self.assertEqual(s["preferred_arm_by_case"]["0"], "safer")
        self.assertEqual(s["preferred_arm_by_case"]["1"], "shortest")
        self.assertGreaterEqual(s["headroom_over_off"], 0.0)

    def test_goal_only_ignores_loss_fraction(self):
        g = t.goal_only(self._table())
        self.assertEqual(g["complete_triples"], 3)
        self.assertEqual(g["successes"], {"off": 2, "shortest": 2, "safer": 2})
        self.assertEqual(g["only_candidates_succeed"], [0])
        self.assertEqual(g["all_arms_succeed"], [2])
        self.assertEqual(g["all_arms_fail"], [])

    def test_against_off_lists_every_case_once_per_arm(self):
        ref = t.off_reference(self._table())
        for arm in t.CANDIDATE_ARMS:
            listed = sorted(sum((ref[arm][k] for k in ref[arm]), []))
            self.assertEqual(listed, [0, 1, 2, 3])
        self.assertEqual(ref["safer"]["incomplete"], [3])

    def test_cli_refuses_to_overwrite_existing_output(self):
        with tempfile.TemporaryDirectory() as d:
            out = Path(d) / "x.json"
            out.write_text("{}")
            with self.assertRaises(SystemExit):
                t.main(["--results", "r", "--scenarios", "s", "--catalog", "c", "--out", str(out)])


if __name__ == "__main__":
    unittest.main()
