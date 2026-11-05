"""Prospective action-censoring semantics; synthetic clocks/identities only."""
import copy
import hashlib
import json
import unittest

from construction_pressure_availability import analyze


CATALOG = json.dumps({"unit_catalog": {"pawn": {"movement_class": "bot",
    "simulation": {"max_speed": 90, "weapons": [{"paralyzer": False,
    "interceptor": 0, "damage": 9, "range": 100, "reload": .3, "burst": 1,
    "projectiles": 1, "manual_fire": False, "stockpile": False,
    "only_target_categories": ["NOTSUB"]}]}}}}, sort_keys=True).encode()


def evidence():
    key = dict(side=0, job=7, project=8, frame=300, builder=200,
               builder_owner=10, builder_epoch=2)
    return {
        "schema_version": 1,
        "criteria": dict(contract_id="SYNTHETIC-unregistered", horizon_ticks=60,
                         max_frame_gap_ticks=1, ticks_per_second=30,
                         catalog_sha256=hashlib.sha256(CATALOG).hexdigest(),
                         reach_model_sha256="b" * 64),
        "project": dict(key=key, observed_key=copy.deepcopy(key), tick=10,
                        first_progress_tick=1, progress=.5, frame_live=True,
                        builder_live=True, frame_position=[0, 0], builder_position=[-10, 0],
                        terminal_tick=12, terminal_state="canceled"),
        "threats": [dict(unit=900, side=1, identity="pawn", weapon=0,
                         position=[50, 0], visibility="line_of_sight", observed_at=10,
                         position_error=0, alive=True, target=300,
                         fire_gate=dict(observed_at=10, effective_range=100,
                                        supported_range_model=True, ready=True,
                                        target_compatible=True, bearing=True, fire_path=True))],
        "response": dict(key=copy.deepcopy(key), decision_tick=10, applied_tick=12,
                         kind="cancel", reason="observed_armed_pressure", threat_ids=[900],
                         proposal=21, acknowledged_proposal=21, accepted=True),
        "events": [], "events_complete": True,
        "outcomes": dict(builder=dict(unit=200, alive=True, health_fraction=1),
                         target="canceled", canceled_cost=dict(metal=25, energy=250)),
    }


def closing():
    doc = evidence()
    t = doc["threats"][0]
    t["position"] = [130, 0]
    t["fire_gate"]["ready"] = None
    t["closing"] = dict(observed_at=10, model_sha256="b" * 64,
        source="actor_public_route", movement_class="bot", complete_path=True,
        path_clear=True, path=[[130, 0], [0, 0]], target_key=copy.deepcopy(doc["project"]["key"]),
        target_compatible=True, previous_tick=9, previous_position=[132, 0],
        previous_unit=900, previous_identity="pawn", previous_visibility="line_of_sight",
        previous_position_error=0,
        reach_interval_ticks=[10, 20], valid_until=70,
        bound_basis="conditional_observed_approach")
    return doc


class PressureAvailabilityTests(unittest.TestCase):
    def test_pre_shot_cancel_retains_instantaneous_availability_without_inventing_harm(self):
        report = analyze(evidence(), CATALOG)
        self.assertEqual(report["instantaneous_fire_opportunity"]["status"], "available")
        self.assertEqual(report["response"]["status"], "confirmed_pressure_cancel")
        self.assertEqual(report["channels"]["attributed_hits"]["before_terminal"], 0)
        self.assertEqual(report["channels"]["hp_loss"]["before_terminal"], 0)
        self.assertNotIn("benefit", report)

    def test_credible_closing_threat_survives_early_cancel_before_fire_opportunity(self):
        report = analyze(closing(), CATALOG)
        self.assertEqual(report["instantaneous_fire_opportunity"]["status"], "unknown")
        self.assertEqual(report["credible_closing_threat"]["status"], "available")
        self.assertEqual(report["response"]["status"], "confirmed_pressure_cancel")
        self.assertIn("conditional", report["credible_closing_threat"]["scope"])

    def test_successful_evasive_retreat_with_no_damage_preserves_separate_outcomes(self):
        doc = closing()
        doc["project"].update(terminal_tick=None, terminal_state="unfinished")
        doc["response"].update(kind="retreat", applied_tick=11)
        doc["outcomes"]["target"] = "censored_wip"
        report = analyze(doc, CATALOG)
        self.assertEqual(report["credible_closing_threat"]["status"], "available")
        self.assertEqual(report["response"]["status"], "confirmed_pressure_retreat")
        self.assertTrue(report["outcomes"]["builder"]["alive"])
        self.assertEqual(report["outcomes"]["target"], "censored_wip")

    def test_beeline_prediction_or_incomplete_route_never_qualifies_closing_pressure(self):
        for change in ["missing", "incomplete", "unclear", "wrong_model", "not_closing"]:
            doc = closing()
            t = doc["threats"][0]
            t["predicted_reach_tick"] = 15
            if change == "missing":
                t.pop("closing")
            elif change == "incomplete":
                t["closing"]["complete_path"] = False
            elif change == "unclear":
                t["closing"]["path_clear"] = None
            elif change == "wrong_model":
                t["closing"]["model_sha256"] = "c" * 64
            else:
                t["closing"]["previous_position"] = [129, 0]
            result = analyze(doc, CATALOG)
            self.assertEqual(result["credible_closing_threat"]["status"], "unknown", change)
            self.assertTrue(result["response"]["status"].startswith("unknown"), change)

    def test_spurious_proximity_with_explicitly_unarmed_source_is_not_pressure(self):
        raw = json.loads(CATALOG)
        raw["unit_catalog"]["pawn"]["simulation"]["weapons"] = []
        source = json.dumps(raw).encode()
        doc = evidence()
        doc["criteria"]["catalog_sha256"] = hashlib.sha256(source).hexdigest()
        result = analyze(doc, source)
        self.assertEqual(result["instantaneous_fire_opportunity"]["status"], "not_available_currently")
        self.assertEqual(result["credible_closing_threat"]["status"], "not_available_currently")

    def test_stale_radar_anonymous_or_uncertain_contacts_remain_unknown(self):
        for field, value in [("observed_at", 9), ("visibility", "radar"),
                             ("identity", None), ("position_error", 20)]:
            doc = closing()
            doc["threats"][0][field] = value
            result = analyze(doc, CATALOG)
            self.assertEqual(result["credible_closing_threat"]["status"], "unknown")
            self.assertTrue(result["response"]["status"].startswith("unknown"))

    def test_nonpressure_cancellation_does_not_assert_that_pressure_caused_the_response(self):
        doc = evidence()
        doc["response"]["reason"] = "budget_exhausted"
        result = analyze(doc, CATALOG)
        self.assertEqual(result["instantaneous_fire_opportunity"]["status"], "available")
        self.assertEqual(result["response"]["status"], "unknown_unrelated_reason")

    def test_hit_before_cancel_is_separate_from_launch_and_unattributed_hp_loss(self):
        doc = evidence()
        doc["events"] = [dict(kind="launch", tick=8, shooter=900, target=None, source="native_launch"),
                         dict(kind="hit", tick=9, shooter=900, target=300, source="native_attributed_hit"),
                         dict(kind="hp_loss", tick=9, shooter=None, target=300,
                              amount=9, source="native_target_hp")]
        result = analyze(doc, CATALOG)
        self.assertEqual(result["channels"]["launches"]["before_terminal"], 1)
        self.assertEqual(result["channels"]["attributed_hits"]["before_terminal"], 1)
        self.assertEqual(result["channels"]["hp_loss"]["before_terminal"], 1)

    def test_nearby_launch_plus_hp_drop_never_invents_shooter_target_attribution(self):
        doc = evidence()
        doc["events"] = [dict(kind="launch", tick=8, shooter=900, target=None, source="native_launch"),
                         dict(kind="hp_loss", tick=9, shooter=None, target=200,
                              amount=9, source="native_target_hp")]
        result = analyze(doc, CATALOG)
        self.assertEqual(result["channels"]["attributed_hits"]["before_terminal"], 0)
        self.assertEqual(result["channels"]["hp_loss"]["unknown_shooter"], 1)

    def test_removed_frame_hit_is_not_invented_and_later_builder_loss_stays_post_response(self):
        doc = evidence()
        doc["events"] = [dict(kind="hit", tick=13, shooter=900, target=300, source="native_attributed_hit"),
                         dict(kind="hp_loss", tick=14, shooter=None, target=200,
                              amount=9, source="native_target_hp")]
        result = analyze(doc, CATALOG)
        self.assertEqual(result["channels"]["attributed_hits"]["before_terminal"], 0)
        self.assertEqual(result["channels"]["hp_loss"]["after_terminal"], 1)
        self.assertIn("removed_frame_event", result["uncertainties"])

    def test_cancel_tick_event_order_without_substep_receipts_remains_ambiguous(self):
        doc = evidence()
        doc["events"] = [dict(kind="hit", tick=12, shooter=900, target=300, source="native_attributed_hit")]
        result = analyze(doc, CATALOG)
        self.assertEqual(result["channels"]["attributed_hits"]["before_terminal"], 0)
        self.assertIn("terminal_tick_order_unknown", result["uncertainties"])

    def test_selected_waypoint_is_not_a_native_acknowledgment(self):
        doc = closing()
        doc["response"].update(kind="retreat", applied_tick=None, acknowledged_proposal=None)
        result = analyze(doc, CATALOG)
        self.assertEqual(result["credible_closing_threat"]["status"], "available")
        self.assertEqual(result["response"]["status"], "unknown_native_application")

    def test_another_proposals_ack_or_explicit_rejection_never_confirms_response_application(self):
        for field, value in [("acknowledged_proposal", 22), ("accepted", False)]:
            doc = evidence()
            doc["response"][field] = value
            self.assertEqual(analyze(doc, CATALOG)["response"]["status"], "unknown_native_application")

    def test_wrong_builder_project_token_or_threat_binding_never_correlates_a_response(self):
        for field, value in [("builder", 201), ("project", 9), ("builder_epoch", 3)]:
            doc = evidence()
            doc["response"]["key"][field] = value
            self.assertEqual(analyze(doc, CATALOG)["response"]["status"], "unknown_response_identity")
        doc = evidence()
        doc["response"]["threat_ids"] = [901]
        self.assertEqual(analyze(doc, CATALOG)["response"]["status"], "unknown_threat_correlation")

    def test_future_or_stale_project_identity_and_missing_gates_remain_unknown(self):
        doc = evidence()
        doc["project"]["observed_key"]["frame"] = 301
        self.assertEqual(analyze(doc, CATALOG)["instantaneous_fire_opportunity"]["status"], "unknown")
        for gate in ["ready", "target_compatible", "bearing", "fire_path", "supported_range_model"]:
            doc = evidence()
            doc["threats"][0]["fire_gate"].pop(gate)
            self.assertEqual(analyze(doc, CATALOG)["instantaneous_fire_opportunity"]["status"], "unknown")

    def test_source_hash_mismatch_refuses_and_inputs_are_not_mutated(self):
        doc = evidence()
        original = copy.deepcopy(doc)
        analyze(doc, CATALOG)
        self.assertEqual(doc, original)
        doc["criteria"]["catalog_sha256"] = "a" * 64
        with self.assertRaises(ValueError):
            analyze(doc, CATALOG)

    def test_previous_anonymous_contact_cannot_become_an_identified_motion_proof(self):
        doc = closing()
        doc["threats"][0]["closing"]["previous_identity"] = None
        self.assertEqual(analyze(doc, CATALOG)["credible_closing_threat"]["status"], "unknown")

    def test_completed_frame_is_not_falsely_treated_as_removed_when_later_hit(self):
        doc = evidence()
        doc["project"]["terminal_state"] = "completed"
        doc["events"] = [dict(kind="hit", tick=13, shooter=900, target=300,
                              source="native_attributed_hit")]
        result = analyze(doc, CATALOG)
        self.assertEqual(result["channels"]["attributed_hits"]["after_terminal"], 1)
        self.assertNotIn("removed_frame_event", result["uncertainties"])

    def test_friendly_or_unknown_shooter_never_becomes_attributed_enemy_hit(self):
        for shooter in [None, 901]:
            doc = evidence()
            doc["events"] = [dict(kind="hit", tick=9, shooter=shooter, target=300,
                                  source="native_attributed_hit")]
            self.assertEqual(analyze(doc, CATALOG)["channels"]["attributed_hits"]["before_terminal"], 0)

    def test_registered_horizon_class_and_reach_interval_bind_closing_evidence(self):
        for name in ["horizon", "class", "impossible_interval", "wrong_project"]:
            doc = closing()
            proof = doc["threats"][0]["closing"]
            if name == "horizon":
                doc["criteria"]["horizon_ticks"] = 15
            elif name == "class":
                proof["movement_class"] = "hover"
            elif name == "impossible_interval":
                proof["reach_interval_ticks"] = [0, 1]
            else:
                proof["target_key"]["project"] = 9
            self.assertEqual(analyze(doc, CATALOG)["credible_closing_threat"]["status"], "unknown", name)

    def test_evaluator_damage_never_repairs_missing_actor_legal_contact(self):
        doc = evidence()
        doc["threats"][0]["visibility"] = "remembered"
        doc["events"] = [dict(kind="hit", tick=9, shooter=900, target=300,
                              source="native_attributed_hit")]
        result = analyze(doc, CATALOG)
        self.assertEqual(result["channels"]["attributed_hits"]["before_terminal"], 1)
        self.assertEqual(result["instantaneous_fire_opportunity"]["status"], "unknown")


if __name__ == "__main__":
    unittest.main()
