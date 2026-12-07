import unittest

import phase_b_calibration as calibration
import report_phase_b_calibration as report


class CalibrationPlanTests(unittest.TestCase):
    def test_combat_plan_covers_each_pair_on_both_terrain_profiles(self):
        plan = calibration.combat_plan()
        self.assertEqual(len(plan), 20)
        for terrain in ("flat", "hill"):
            rows = [row for row in plan if row["terrain"] == terrain]
            self.assertEqual(len(rows), 10)
            self.assertEqual(len({(row["attacker"], row["defender"]) for row in rows}), 10)
            self.assertEqual(sum(row["defender"] == "armllt" for row in rows), 4)

    def test_outcomes_do_not_call_surviving_both_sides_a_win(self):
        self.assertEqual(calibration.outcome([1, 1]), "unresolved")
        self.assertEqual(calibration.outcome([1, 0]), "attacker_win")
        self.assertEqual(calibration.outcome([0, 1]), "defender_win")
        self.assertEqual(calibration.outcome([0, 0]), "mutual_loss")

    def test_single_observation_uncertainty_is_not_overstated(self):
        lo, hi = report.wilson(1, 1)
        self.assertLess(lo, .21)
        self.assertEqual(hi, 1.)
        self.assertIsNone(report.wilson(0, 0))

    def test_percentiles_and_empty_censored_samples(self):
        self.assertIsNone(report.stats([]))
        result = report.stats([10, 20, 30])
        self.assertEqual(result["median"], 20)
        self.assertEqual(result["p10"], 12)
        self.assertEqual(result["p90"], 28)


if __name__ == "__main__":
    unittest.main()
