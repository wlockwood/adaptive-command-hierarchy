import tempfile
import unittest
from pathlib import Path

from tools import ach_hierarchical_campaign as campaign


class GroundingGateTests(unittest.TestCase):
    def panel(self, scores=(10, 12, 13, 15)):
        return [{
            arm: dict(score=score, audit={"disposition": "verified"}, casualties=1,
                      resource_violations=[], unserved_requests=0, operations_choices=1,
                      investment_choices=1, successful_objectives=[["protect_until", 3]])
            for arm, score in zip(campaign.ARMS, scores, strict=True)
        } for _ in range(2)]

    def test_solo_gains_and_neutral_interaction_can_promote_both(self):
        report = campaign.score_panel(self.panel())
        self.assertEqual(report["promote"], ["operations", "quartermaster"])
        self.assertEqual(report["interaction"], 0)

    def test_one_independent_gain_can_promote_only_that_actor(self):
        report = campaign.score_panel(self.panel((10, 12, 10, 12)))
        self.assertEqual(report["promote"], ["operations"])

    def test_joint_regression_or_missing_evidence_keeps_bundle(self):
        for field, value in (("audit", {"disposition": "incomplete"}), ("casualties", 2),
                             ("resource_violations", ["energy"]), ("unserved_requests", 1),
                             ("investment_choices", 0), ("operations_choices", 0)):
            with self.subTest(field=field):
                panel = self.panel()
                panel[0]["both"][field] = value
                self.assertEqual(campaign.score_panel(panel)["promote"], [])
        self.assertEqual(campaign.score_panel(self.panel((10, 12, 13, 14)))["promote"], [])

    def test_average_cannot_hide_a_case_regression(self):
        panel = self.panel((10, 40, 10, 40))
        for arm in ("operations", "both"):
            panel[0][arm]["score"] = 0
        self.assertEqual(campaign.score_panel(panel)["promote"], [])

    def test_gain_cannot_replace_a_previously_successful_objective(self):
        panel = self.panel()
        panel[0]["both"]["successful_objectives"] = [["destroy", 5]]
        self.assertEqual(campaign.score_panel(panel)["promote"], [])

    def test_incomplete_matrix_is_rejected(self):
        panel = self.panel()
        del panel[1]["both"]
        with self.assertRaises(ValueError):
            campaign.score_panel(panel)

    def test_active_bundle_has_compare_before_publish(self):
        with tempfile.TemporaryDirectory() as scratch:
            bundle = Path(scratch) / "active.json"
            campaign.publish_bundle(bundle, None, {"schema": campaign.BUNDLE_SCHEMA, "layers": {}})
            original = bundle.read_bytes()
            with self.assertRaises(ValueError):
                campaign.publish_bundle(bundle, None, {"schema": campaign.BUNDLE_SCHEMA, "layers": {}})
            self.assertEqual(bundle.read_bytes(), original)

    def test_grounding_history_marks_interrupted_or_reused_maps_and_seeds(self):
        with tempfile.TemporaryDirectory() as scratch:
            target = Path(scratch)
            bundle = target / "active.json"

            def register(run, seed, map_hash):
                cases = {"case": ({"seed": seed}, {"map_path": map_hash})}
                return campaign.reserve_panel(bundle, target / run, cases)

            self.assertTrue(register("first", 1, "a"))
            self.assertFalse(register("same-map", 2, "a"))
            self.assertFalse(register("same-seed", 1, "b"))
            self.assertTrue(register("independent", 3, "c"))


if __name__ == "__main__":
    unittest.main()
