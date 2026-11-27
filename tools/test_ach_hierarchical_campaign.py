import contextlib
import io
import json
import tempfile
import unittest
from unittest import mock
from pathlib import Path

from tools import ach_hierarchical_campaign as campaign
from tools.ach_hierarchical_grounding import physical_objective_evidence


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

    def test_quartermaster_only_does_not_require_scripted_operations_choices(self):
        panel = self.panel((10, 10, 12, 12))
        for row in panel:
            for arm in row.values():
                arm["operations_choices"] = 0
        report = campaign.score_panel(panel, candidate_layers=("quartermaster",))
        self.assertEqual(report["promote"], ["quartermaster"])
        panel[0]["both"]["investment_choices"] = 0
        self.assertEqual(campaign.score_panel(panel, candidate_layers=("quartermaster",))["promote"], [])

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

    def test_site_identity_survives_native_unit_renumbering(self):
        def evidence(unit, x):
            success = {"kind": "protect_until", "target": unit}
            objective = {"physical_success": True, "mission": {"success": success}}
            owned = {"unit": unit, "definition": "armmex", "role": "structure",
                     "position": {"x": x, "z": 864.0}, "active": True, "health": 300.0}
            sides = [{"side": 0, "units": [owned], "jobs": []},
                     {"side": 1, "units": [], "jobs": []}]
            return physical_objective_evidence(sides, [objective])

        self.assertEqual(evidence(4294967317, 1216.0), evidence(4294967323, 1216.0))
        self.assertNotEqual(evidence(4294967317, 1216.0), evidence(4294967317, 1120.0))

    def test_destroyed_site_requires_a_completed_enemy_build_with_a_position(self):
        objectives = [{"physical_success": True, "mission": {"success": {"kind": "destroy", "target": 9}}}]
        building = {"frame": 9, "definition": "armlab", "requested_position": {"x": 72, "z": 64},
                    "completed_tick": 42, "activated": True}
        sides = [{"side": 0, "units": [], "jobs": []}, {"side": 1, "units": [], "jobs": [building]}]
        self.assertEqual(physical_objective_evidence(sides, objectives),
                         ([("destroy", 1, "armlab", 72, 64)], []))
        building["requested_position"] = None
        self.assertEqual(physical_objective_evidence(sides, objectives), ([], [("destroy", 9)]))
        panel = self.panel()
        panel[0]["both"]["unresolved_objective_targets"] = [("destroy", 9)]
        self.assertEqual(campaign.score_panel(panel)["promote"], [])

    def test_incomplete_matrix_is_rejected(self):
        panel = self.panel()
        del panel[1]["both"]
        with self.assertRaises(ValueError):
            campaign.score_panel(panel)

    def promotion_panel(self):
        panel = self.panel() + self.panel()
        for row in panel:
            for arm in row.values():
                arm.update(active_casualties=1, unfinished_casualties=0, casualty_metal=120.0)
        return panel

    def test_small_casualty_trade_can_pass_the_bounded_multi_seed_gate(self):
        panel = self.promotion_panel()
        for name in ("operations", "both"):
            panel[0][name].update(casualties=2, active_casualties=2, casualty_metal=108.0)
        report = campaign.score_panel(panel, bounded_losses=True)
        self.assertEqual(report["promote"], ["operations", "quartermaster"])
        self.assertEqual(report["loss_budget_use"]["operations"]["additional_active"], 1)
        self.assertEqual(report["loss_budget_use"]["operations"]["additional_metal"], 0.0)
        self.assertEqual(campaign.score_panel(panel)["promote"], [])
        with self.assertRaisesRegex(ValueError, "at least four"):
            campaign.score_panel(panel[:2], bounded_losses=True)

    def test_bounded_losses_enforce_case_and_panel_limits(self):
        for affected, count, metal, expected in (
            (1, 3, 0, "active casualties"),
            (3, 1, 0, "panel active casualty budget"),
            (1, 0, 121, "casualty metal"),
            (3, 0, 100, "panel casualty metal budget"),
        ):
            with self.subTest(expected=expected):
                panel = self.promotion_panel()
                for row in panel[:affected]:
                    row["both"].update(casualties=1+count, active_casualties=1+count,
                                       casualty_metal=120.0+metal)
                report = campaign.score_panel(panel, bounded_losses=True)
                self.assertEqual(report["promote"], [])
                self.assertTrue(any(expected in failure for failure in report["failures"]))

    def test_bounded_loss_budget_cannot_override_hard_failures(self):
        for changes in (
            {"audit": {"disposition": "invalid"}},
            {"resource_violations": ["energy"]},
            {"successful_objectives": []},
            {"unserved_requests": 1},
            {"unfinished_casualties": 1, "casualties": 2},
        ):
            with self.subTest(changes=changes):
                panel = self.promotion_panel()
                panel[0]["both"].update(changes)
                self.assertEqual(campaign.score_panel(panel, bounded_losses=True)["promote"], [])

    def test_bounded_gate_refuses_missing_or_non_finite_loss_evidence(self):
        for metal in (None, float("nan"), -1.0):
            with self.subTest(metal=metal):
                panel = self.promotion_panel()
                panel[0]["both"]["casualty_metal"] = metal
                with self.assertRaisesRegex(ValueError, "casualty evidence"):
                    campaign.score_panel(panel, bounded_losses=True)

    def test_publication_still_depends_on_positive_holdout_and_fresh_panel(self):
        validation = {
            "operations": {"holdout": {"candidate_score": 2, "baseline_score": 1}},
            "quartermaster": {"holdout": {"candidate": {"mean_score": 1}, "teacher": {"mean_score": 1}}},
        }
        with tempfile.TemporaryDirectory() as scratch, mock.patch.object(campaign, "publish_bundle") as publish:
            root = Path(scratch)
            state, decision = campaign.finish_grounding(
                root, root / "active.json", None, {}, validation,
                {"promote": ["operations", "quartermaster"]}, False, False, 0,
            )
            self.assertEqual(state, "diagnostic")
            self.assertEqual(decision["eligible"], ["operations"])
            self.assertEqual(decision["promoted"], [])
            publish.assert_not_called()

    def test_operations_warm_start_requires_frozen_calibration_and_retention(self):
        errors = io.StringIO()
        with contextlib.redirect_stderr(errors), self.assertRaises(SystemExit):
            campaign.main(["--operations-warm-start", "historical-actor.json"])
        self.assertIn("--operations-warm-start requires --operations-calibration and --operations-retention",
                      errors.getvalue())

    def test_single_layer_holdout_only_qualifies_the_trained_layer(self):
        validation = {"quartermaster": {
            "holdout": {"candidate": {"mean_score": 2}, "teacher": {"mean_score": 1}},
        }}
        with tempfile.TemporaryDirectory() as scratch:
            root = Path(scratch)
            state, decision = campaign.finish_grounding(
                root, root / "active.json", None, {}, validation,
                {"promote": ["operations", "quartermaster"]}, True, True, 0,
            )
        self.assertEqual(state, "diagnostic")
        self.assertEqual(decision["eligible"], ["quartermaster"])

    def test_warmed_quartermaster_must_select_a_changed_trained_actor(self):
        fit = {
            "holdout": {"candidate": {"mean_score": 2}, "teacher": {"mean_score": 1}},
            "warm_start_sha256": "frozen-input",
            "native_retention": {"selected_update": 2},
            "selected_actor_changed": False,
        }
        with tempfile.TemporaryDirectory() as scratch:
            root = Path(scratch)

            def finish():
                return campaign.finish_grounding(
                    root, root / "active.json", None, {}, {"quartermaster": fit},
                    {"promote": ["quartermaster"]}, True, True, 0,
                )[1]

            self.assertEqual(finish()["eligible"], [])
            fit["selected_actor_changed"] = True
            self.assertEqual(finish()["eligible"], ["quartermaster"])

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

    def test_renamed_terrain_remains_exposed_to_fresh_campaigns(self):
        with tempfile.TemporaryDirectory() as scratch:
            root = Path(scratch)
            bundle = root / "active.json"
            def reserve(name, seed, height):
                path = root / f"{name}.json"
                path.write_text(json.dumps(dict(map_name=name, content_hash=name, heights=[height])))
                cases = {name: ({"seed": seed, "map_path": str(path)}, {"map_path": campaign.sha256(path)})}
                return campaign.reserve_panel(bundle, root / name, cases)

            self.assertTrue(reserve("first", 1, 20))
            self.assertFalse(reserve("renamed", 2, 20))
            self.assertTrue(reserve("different", 3, 21))


if __name__ == "__main__":
    unittest.main()
