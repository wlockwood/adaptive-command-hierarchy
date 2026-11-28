import unittest
from unittest import mock
from pathlib import Path

from tools import ach_hierarchical_grounding as grounding


class StrategyGroundingTests(unittest.TestCase):
    def row(self):
        return {
            arm: dict(score=score, audit={"disposition": "verified"}, casualties=0,
                      active_casualties=0, unfinished_casualties=0, casualty_metal=0,
                      resource_violations=[], unserved_requests=0,
                      operations_choices=1, strategy_choices=1,
                      successful_objectives=[["protect_until", 3]])
            for arm, score in zip(("baseline", "strategy", "operations", "both"),
                                  (10, 11, 12, 13), strict=True)
        }

    def test_strategy_must_improve_both_matched_operations_conditions(self):
        panel = [self.row() for _ in range(4)]
        self.assertEqual(grounding.score_strategy_panel(panel)["promote"], ["strategy"])
        for row in panel:
            row["both"]["score"] = row["operations"]["score"]
        self.assertEqual(grounding.score_strategy_panel(panel)["promote"], [])

    def test_strategy_requires_native_evidence_and_retains_protected_sites(self):
        for field, value in (("resource_violations", ["energy"]),
                             ("audit", {"disposition": "incomplete"}),
                             ("strategy_choices", 0), ("operations_choices", 0),
                             ("successful_objectives", [])):
            with self.subTest(field=field):
                panel = [self.row() for _ in range(4)]
                panel[0]["both"][field] = value
                self.assertEqual(grounding.score_strategy_panel(panel)["promote"], [])

    def test_oracle_ignores_score_gains_that_fail_audit_or_lose_an_objective(self):
        base = self.row()["baseline"]
        fixed = dict(base, score=11, strategy_overrides=1)
        rows = {"test": {"baseline": base, "identity": base,
                         "expand_economy": dict(fixed, score=30, successful_objectives=[]),
                         "reinforce_defense": dict(fixed, score=23, audit={"disposition": "incomplete"}),
                         "apply_pressure": fixed,
                         "recover_energy": dict(fixed, score=17, strategy_overrides=0)}}
        report = grounding.score_strategy_headroom(rows, {"test": "early_rush"})
        self.assertEqual(report["by_regime"]["early_rush"]["mean_gain"], 1)
        self.assertEqual(report["oracle"]["test"]["posture"], "apply_pressure")

    def test_evaluate_keeps_strategy_scoped_to_side_zero_and_preserves_other_settings(self):
        strategy = {"feature_schema": "ach-strategy-policy-v1"}
        operations = {"feature_schema": "ach-operations-policy-v1"}
        stock = {"assignment": "military_first", "bootstrap_economy": True}
        opponent = {"assignment": "economy_first"}
        referee = [{"behavior": "teacher"}, None]
        config = dict(name="early", seed=7, macro_strategy_per_side=[stock, opponent],
                      investment_policy_per_side=referee)

        def native(opening, output, cases, actors, command, expectations, *, scenario_for_arm,
                   before_execution):
            overlays = {arm: scenario_for_arm(config, arm, models)
                        for arm, models in actors.items()}
            self.assertEqual(overlays["baseline"]["macro_strategy_per_side"], [stock, opponent])
            self.assertEqual(overlays["strategy"]["operations_policy_per_side"], [None, None])
            self.assertEqual(overlays["operations"]["operations_policy_per_side"], [operations, None])
            self.assertEqual(overlays["both"]["macro_strategy_per_side"],
                             [dict(stock, posture_policy=strategy), opponent])
            self.assertEqual(overlays["both"]["investment_policy_per_side"], referee)
            self.assertNotIn("posture_policy", stock)
            return {str(i): self.row() for i in range(4)}, {"native_calls": 16}

        with mock.patch.object(grounding, "execute_matrix", side_effect=native), \
                mock.patch.object(grounding, "persist"):
            report = grounding.evaluate_strategy(Path("opening"), Path("output"), {}, strategy,
                                                 operations, None)
        self.assertEqual(report["native_calls"], 16)
        self.assertEqual(report["promote"], ["strategy"])
