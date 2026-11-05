"""Synthetic tests for the ACH-1224 pressure-availability contract: pure dictionaries; no simulator, run or training."""
import copy
import importlib.util
import json
import unittest
from pathlib import Path

SPEC = importlib.util.spec_from_file_location("historical_nominal:pressure_availability", Path(__file__).with_name("pressure_availability.py"))
pa = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(pa)

CANCEL_REASON = "aborted: current observed weapon envelope threatens construction or builder"
RETREAT_REASON = "retreat: public body-clear route increases separation from observed threat"
SITE = {"x": 1000.0, "z": 0.0}
FRAME, BUILDER, PAWN, SCOUT = "f1", "b1", "t1", "t2"


def contract(**over):
    base = {
        "schema_version": 1, "id": "ach-1224-test", "registered_before_observation": True,
        "envelope_margin": 32, "max_contact_age_ticks": 30, "max_position_error": 64,
        "accepted_visibility": ["line_of_sight"], "require_identity": True,
        "threat_reason_codes": [CANCEL_REASON, RETREAT_REASON], "horizon_ticks": 600}
    base.update(over)
    return base


def pawn_contact(tick, x, **over):
    row = {"tick": tick, "threat": PAWN, "channel": "actor_visible", "visibility": "line_of_sight",
           "age_ticks": 0, "position_error": 0.0, "identity": "armpw", "position": {"x": x, "z": 0.0}}
    row.update(over)
    return row


def episode(**over):
    """Base case: a Pawn (range 180) approaches the site; the builder stands 160 from the site; frame canceled."""
    ep = {
        "frame": {"id": FRAME, "site": SITE, "placed_tick": 100, "terminal": {"kind": "canceled", "tick": 200}},
        "builder": {"id": BUILDER, "alive_at_end": True,
                    "track": [{"tick": t, "position": {"x": 840.0, "z": 0.0}, "hp": 760.0, "max_hp": 760.0} for t in (100, 150, 200, 250, 300)]},
        "threats": {PAWN: {"definition": "armpw", "range": 180.0, "armed": True}},
        "contacts": [pawn_contact(150, 1230.0), pawn_contact(160, 1210.0), pawn_contact(170, 1190.0)],
        "referee_track": [{"tick": t, "threat": PAWN, "position": {"x": 1230.0 - (t - 150) * 2.0, "z": 0.0}} for t in range(150, 301, 10)],
        "fire": [], "damage": [],
        "commands": [{"tick": 190, "kind": "cancel_construction", "reason": CANCEL_REASON, "accepted": True, "basis": "native_event"}],
        "cost": {"metal": 42.0, "energy": 426.0},
    }
    ep.update(over)
    binding = dict(side=0, job="j1", project="p1", frame=FRAME, builder=BUILDER,
                   builder_owner=10, builder_epoch=2)
    ep["binding"] = binding
    for i, cmd in enumerate(ep["commands"]):
        cmd["binding"] = copy.deepcopy(binding)
        if cmd["basis"] == "native_event" and cmd["kind"] == "cancel_construction":
            cmd["native_event"] = dict(kind="project_canceled", tick=ep["frame"]["terminal"]["tick"],
                                       binding=copy.deepcopy(binding))
        if cmd["basis"] == "accepted_command" and "ack_tick" in cmd:
            cmd["proposal"] = "proposal-" + str(i)
            cmd["ack"] = dict(proposal=cmd["proposal"], accepted=True, tick=cmd["ack_tick"],
                               binding=copy.deepcopy(binding))
    return ep


def verdict(ep, **kw):
    return pa.analyze(ep, contract(**kw))


class ContractTests(unittest.TestCase):
    def test_contract_must_be_declared_complete_and_registered_first(self):
        pa.validate_contract(contract())
        for key in pa.CONTRACT_KEYS - {"schema_version"}:
            bad = contract()
            del bad[key]
            with self.assertRaises(ValueError, msg=key):
                pa.validate_contract(bad)
        with self.assertRaises(ValueError):
            pa.validate_contract(contract(registered_before_observation=False))
        with self.assertRaises(ValueError):
            pa.validate_contract(dict(contract(), tuned_to_pass=True))
        with self.assertRaises(ValueError):
            pa.validate_contract(contract(envelope_margin=-1))
        with self.assertRaises(ValueError):
            pa.validate_contract(contract(accepted_visibility=[]))
        with self.assertRaises(ValueError):
            pa.validate_contract(contract(max_position_error=float("nan")))

    def test_report_echoes_the_contract_hash_so_a_changed_threshold_is_visible(self):
        a = verdict(episode())
        b = verdict(episode(), envelope_margin=33)
        self.assertEqual(a["contract_sha256"], pa.contract_sha256(contract()))
        self.assertNotEqual(a["contract_sha256"], b["contract_sha256"])


class CaseTests(unittest.TestCase):
    def test_cancellation_before_a_shot_keeps_pressure_visible_and_the_response_separate(self):
        """Final-v3 shape: legal envelope, correct cancel, weapon reach of the retained site only AFTER removal."""
        ep = episode(
            contacts=[pawn_contact(190, 1210.0)],
            referee_track=[{"tick": t, "threat": PAWN, "position": {"x": 1180.0 + (205 - t) * 2.0, "z": 0.0}} for t in range(150, 301, 5)],
            fire=[{"tick": 290, "shooter": PAWN}],
            damage=[{"tick": 295, "target": BUILDER, "attacker": None, "amount": 9.0}])
        r = verdict(ep)
        self.assertEqual(r["verdict"], "historical_nominal:pressure_available_response_before_harm")
        self.assertEqual(r["availability"]["status"], "credible_and_reached")
        self.assertEqual(r["availability"]["first_legal_envelope_tick"], 190)
        self.assertEqual(r["availability"]["physical_reach_kind"], "site_reached_after_removal_only")
        self.assertEqual(r["availability"]["physical_reach_tick"]["site_after_removal"], 205)
        self.assertIsNone(r["availability"]["physical_reach_tick"]["frame_while_unfinished"])
        self.assertEqual(r["response"]["lead_after_first_legal_envelope_ticks"], 10)
        self.assertEqual(r["response"]["status"], "confirmed")
        self.assertEqual(r["fire"]["status"], "recorded_fire_target_unknown")
        self.assertEqual(r["fire"]["relative_to_response"], "after")
        self.assertEqual(r["harm"]["frame"]["status"], "none")
        self.assertEqual(r["harm"]["builder"]["status"], "hp_loss_unattributed")
        self.assertEqual(r["harm"]["builder"]["relative_to_response"], "after")
        self.assertIn("a shooter for unattributed HP loss", r["not_claimed"])
        self.assertIn("that the removed frame would have been hit; reach after removal is site geometry only", r["not_claimed"])

    def test_the_strict_hit_gate_stays_a_different_question(self):
        """No hit before the cancel; the contract does not turn this into a hit or erase the pressure."""
        r = verdict(episode())
        self.assertNotEqual(r["verdict"], "historical_nominal:pressure_available_harm_before_response")
        self.assertEqual(r["harm"]["frame"]["status"], "none")
        self.assertNotEqual(r["availability"]["status"], "none")

    def test_successful_withdrawal_with_no_damage_is_credible_pressure_without_a_benefit_claim(self):
        ep = episode(
            frame={"id": FRAME, "site": SITE, "placed_tick": 100, "terminal": {"kind": "completed", "tick": 260}},
            commands=[{"tick": 175, "kind": "withdraw", "reason": RETREAT_REASON, "accepted": True, "basis": "accepted_command", "ack_tick": 176}],
            referee_track=[{"tick": t, "threat": PAWN, "position": {"x": 1500.0, "z": 400.0}} for t in range(150, 301, 10)])
        r = verdict(ep)
        self.assertEqual(r["verdict"], "historical_nominal:pressure_available_response_before_harm")
        self.assertEqual(r["availability"]["status"], "credible_not_reached")
        self.assertEqual(r["fire"]["status"], "none")
        self.assertEqual(r["harm"]["builder"]["status"], "none")
        self.assertEqual(r["outcomes"]["target_completion"], "completed")
        self.assertIn("any benefit of the policy; availability is not a policy comparison", r["not_claimed"])

    def test_spurious_proximity_without_a_credible_armed_threat(self):
        ep = episode(
            threats={SCOUT: {"definition": "armflea", "range": 0.0, "armed": False}},
            contacts=[dict(pawn_contact(150, 1100.0), threat=SCOUT, identity="armflea")],
            referee_track=[{"tick": 150, "threat": SCOUT, "position": {"x": 1100.0, "z": 0.0}}],
            commands=[])
        ep["frame"]["terminal"] = {"kind": "completed", "tick": 260}
        r = verdict(ep)
        self.assertEqual(r["verdict"], "historical_nominal:no_credible_pressure")
        self.assertEqual(r["availability"]["status"], "none")

    def test_stale_radar_anonymous_and_error_contacts_are_uncertain_never_credible(self):
        for name, over in {
            "stale": {"age_ticks": 31},
            "radar": {"visibility": "radar"},
            "anonymous": {"identity": None},
            "error": {"position_error": 65.0},
        }.items():
            ep = episode(contacts=[pawn_contact(150, 1200.0, **over)], commands=[])
            ep["frame"]["terminal"] = {"kind": "completed", "tick": 260}
            r = verdict(ep)
            self.assertEqual(r["verdict"], "historical_nominal:pressure_uncertain", name)
            self.assertEqual(r["availability"]["status"], "uncertain", name)
            self.assertIsNone(r["availability"]["first_legal_envelope_tick"], name)
            self.assertTrue(r["availability"]["uncertain_envelopes"], name)

    def test_a_cancel_on_only_uncertain_evidence_is_flagged_unsupported(self):
        ep = episode(contacts=[pawn_contact(150, 1200.0, visibility="radar")])
        r = verdict(ep)
        self.assertEqual(r["verdict"], "historical_nominal:pressure_uncertain")
        ep = episode(contacts=[], referee_track=[])
        r = verdict(ep)
        self.assertEqual(r["verdict"], "historical_nominal:no_credible_pressure_response_unsupported")

    def test_non_pressure_cancellation_is_not_a_threat_response(self):
        ep = episode(contacts=[], referee_track=[],
                     commands=[{"tick": 190, "kind": "cancel_construction", "reason": "aborted: insufficient energy", "accepted": True, "basis": "native_event"}])
        r = verdict(ep)
        self.assertEqual(r["verdict"], "historical_nominal:no_credible_pressure_response_unrelated")
        self.assertIs(r["response"]["threat_related"], False)
        # Even with real pressure present, a cancel for another reason is never credited as the response to it.
        r = verdict(episode(commands=[{"tick": 190, "kind": "cancel_construction", "reason": "aborted: insufficient energy", "accepted": True, "basis": "native_event"}]))
        self.assertEqual(r["verdict"], "historical_nominal:pressure_available_response_not_threat_related")

    def test_real_hit_before_cancel_is_an_attributed_hit(self):
        ep = episode(
            fire=[{"tick": 170, "shooter": PAWN, "target": FRAME}],
            damage=[{"tick": 172, "target": FRAME, "attacker": PAWN, "amount": 20.0}])
        r = verdict(ep)
        self.assertEqual(r["verdict"], "historical_nominal:pressure_available_harm_before_response")
        self.assertEqual(r["harm"]["frame"]["status"], "attributed_hit")
        self.assertEqual(r["harm"]["frame"]["relative_to_response"], "before")
        self.assertEqual(r["fire"]["status"], "recorded_fire_at_target")

    def test_unanswered_pressure_is_reported_as_such(self):
        ep = episode(commands=[])
        ep["frame"]["terminal"] = {"kind": "completed", "tick": 260}
        r = verdict(ep)
        self.assertEqual(r["verdict"], "historical_nominal:pressure_available_unanswered")
        self.assertEqual(r["response"]["status"], "none")


class AdversarialTests(unittest.TestCase):
    def test_a_launch_is_never_a_hit(self):
        r = verdict(episode(fire=[{"tick": 170, "shooter": PAWN}]))
        self.assertEqual(r["fire"]["status"], "recorded_fire_target_unknown")
        self.assertEqual(r["harm"]["frame"]["status"], "none")
        self.assertEqual(r["harm"]["builder"]["status"], "none")
        self.assertIn("the target of recorded fire; a launch is not a hit", r["not_claimed"])

    def test_damage_to_a_removed_frame_is_an_invalid_record_not_a_hit(self):
        ep = episode(damage=[{"tick": 201, "target": FRAME, "attacker": PAWN, "amount": 5.0}])
        with self.assertRaises(ValueError):
            pa.analyze(ep, contract())

    def test_hp_loss_with_no_attacker_is_never_credited_to_a_shooter(self):
        ep = episode(damage=[{"tick": 170, "target": FRAME, "attacker": None, "amount": 5.0}])
        r = verdict(ep)
        self.assertEqual(r["harm"]["frame"]["status"], "hp_loss_unattributed")
        self.assertNotEqual(r["verdict"], "historical_nominal:pressure_available_harm_before_response")

    def test_an_unknown_attacker_id_is_not_a_threat(self):
        ep = episode(damage=[{"tick": 170, "target": FRAME, "attacker": "someone-else", "amount": 5.0}])
        self.assertEqual(verdict(ep)["harm"]["frame"]["status"], "hp_loss_unattributed")

    def test_a_selected_waypoint_is_not_a_native_application(self):
        ep = episode(
            frame={"id": FRAME, "site": SITE, "placed_tick": 100, "terminal": {"kind": "completed", "tick": 260}},
            commands=[{"tick": 175, "kind": "withdraw", "reason": RETREAT_REASON, "accepted": None, "basis": "selected_waypoint"}])
        r = verdict(ep)
        self.assertEqual(r["response"]["status"], "unconfirmed")
        self.assertEqual(r["response"]["ordering_basis"], "issued_only")
        self.assertIn("native application of the response; a selected waypoint is not an acknowledgement", r["not_claimed"])
        with self.assertRaises(ValueError):
            pa.analyze(episode(commands=[{"tick": 1, "kind": "withdraw", "accepted": None, "basis": "accepted_command"}]), contract())

    def test_referee_knowledge_never_makes_a_threat_credible(self):
        """True enemy positions establish reach, but with only referee contacts there is no actor-legal basis."""
        ep = episode(contacts=[dict(pawn_contact(150, 1230.0), channel="referee")], commands=[])
        ep["frame"]["terminal"] = {"kind": "completed", "tick": 260}
        r = verdict(ep)
        self.assertIsNone(r["availability"]["first_legal_envelope_tick"])
        self.assertEqual(r["availability"]["status"], "uncertain")
        self.assertEqual(r["verdict"], "historical_nominal:pressure_uncertain")

    def test_physical_reach_without_a_legal_contact_stays_uncertain(self):
        ep = episode(contacts=[], commands=[])
        ep["frame"]["terminal"] = {"kind": "completed", "tick": 260}
        r = verdict(ep)
        self.assertEqual(r["availability"]["status"], "uncertain")
        self.assertEqual(r["availability"]["physical_reach_kind"], "frame_reached_while_unfinished")

    def test_missing_observation_channels_are_unobservable_not_none(self):
        ep = episode()
        for key in ("contacts", "referee_track"):
            del ep[key]
        r = verdict(ep)
        self.assertEqual(r["availability"]["status"], "unobservable")
        ep = episode()
        del ep["damage"], ep["fire"]
        r = verdict(ep)
        self.assertEqual(r["harm"]["frame"]["status"], "unobservable")
        self.assertEqual(r["fire"]["status"], "unobservable")

    def test_no_referee_track_means_reach_is_unobservable_not_not_reached(self):
        ep = episode(referee_track=[])
        r = verdict(ep)
        self.assertEqual(r["availability"]["status"], "credible_reach_unobservable")

    def test_unknown_armament_is_uncertain(self):
        ep = episode(threats={PAWN: {"definition": "armpw", "range": None, "armed": None}}, commands=[])
        ep["frame"]["terminal"] = {"kind": "completed", "tick": 260}
        r = verdict(ep)
        self.assertEqual(r["availability"]["status"], "uncertain")
        self.assertEqual(r["availability"]["uncertain_envelopes"][0]["reasons"], ["armament_unknown"])

    def test_envelope_margin_is_the_registered_one(self):
        # 1230 -> site 1000 is 230 away: covered with range 180 + margin 32 only when error widens it to 50+.
        ep = episode(contacts=[pawn_contact(150, 1232.0)], commands=[])
        ep["frame"]["terminal"] = {"kind": "completed", "tick": 260}
        self.assertIsNone(verdict(ep)["availability"]["first_legal_envelope_tick"])
        self.assertEqual(verdict(ep, envelope_margin=60)["availability"]["first_legal_envelope_tick"], 150)

    def test_referee_contacts_are_not_even_uncertain_actor_evidence(self):
        ep = episode(contacts=[dict(pawn_contact(150, 1200.0), channel="referee")], referee_track=[], commands=[])
        ep["frame"]["terminal"] = {"kind": "completed", "tick": 260}
        r = verdict(ep)
        self.assertEqual(r["availability"]["uncertain_envelopes"], [])
        self.assertEqual(r["availability"]["status"], "none")

    def test_an_unarmed_contact_inside_the_envelope_is_uncertain_not_credible(self):
        ep = episode(
            threats={SCOUT: {"definition": "armflea", "range": 0.0, "armed": False}},
            contacts=[dict(pawn_contact(150, 1010.0), threat=SCOUT, identity="armflea")],
            referee_track=[], commands=[])
        ep["frame"]["terminal"] = {"kind": "completed", "tick": 260}
        r = verdict(ep)
        self.assertEqual(r["availability"]["status"], "uncertain")
        self.assertEqual(r["availability"]["uncertain_envelopes"][0]["reasons"], ["unarmed"])

    def test_declared_position_error_widens_the_envelope(self):
        ep = episode(contacts=[pawn_contact(150, 1232.0, position_error=30.0)], commands=[])
        ep["frame"]["terminal"] = {"kind": "completed", "tick": 260}
        self.assertEqual(verdict(ep)["availability"]["first_legal_envelope_tick"], 150)
        ep["contacts"][0]["position_error"] = 0.0
        self.assertIsNone(verdict(ep)["availability"]["first_legal_envelope_tick"])

    def test_cancellation_cost_is_only_reported_for_a_canceled_frame(self):
        ep = episode()
        ep["frame"]["terminal"] = {"kind": "completed", "tick": 260}
        self.assertIsNone(verdict(ep)["outcomes"]["cancellation_cost"])

    def test_a_destroyed_builder_is_not_a_coverable_position(self):
        ep = episode(commands=[], contacts=[pawn_contact(250, 840.0 + 150.0, visibility="radar")])
        ep["frame"]["terminal"] = {"kind": "completed", "tick": 120}
        ep["builder"]["destroyed_tick"] = 200
        self.assertEqual(verdict(ep)["availability"]["uncertain_envelopes"], [])
        ep["builder"]["destroyed_tick"] = None
        self.assertEqual(len(verdict(ep)["availability"]["uncertain_envelopes"]), 1)

    def test_the_site_is_only_threatened_while_the_frame_is_unfinished(self):
        ep = episode(commands=[], contacts=[pawn_contact(250, 1150.0)], referee_track=[])  # frame canceled at 200
        self.assertIsNone(verdict(ep)["availability"]["first_legal_envelope_tick"])
        ep["contacts"] = [pawn_contact(150, 1150.0)]
        self.assertEqual(verdict(ep)["availability"]["first_legal_envelope_tick"], 150)
        ep["contacts"] = [pawn_contact(99, 1150.0)]  # before placement
        self.assertIsNone(verdict(ep)["availability"]["first_legal_envelope_tick"])

    def test_a_response_before_any_legal_envelope_is_not_called_supported(self):
        ep = episode(contacts=[pawn_contact(190, 900.0)], referee_track=[])
        ep["frame"]["terminal"] = {"kind": "canceled", "tick": 150}  # builder, not the removed frame, is covered at 190
        ep["commands"][0]["tick"] = 140
        ep["commands"][0]["native_event"]["tick"] = 150
        ep["builder"]["track"].append(dict(tick=190, position={"x":840.0,"z":0.0}, hp=760, max_hp=760))
        r = verdict(ep)
        self.assertEqual(r["response"]["lead_after_first_legal_envelope_ticks"], -40)
        self.assertEqual(r["verdict"], "historical_nominal:pressure_available_response_preceded_legal_envelope")
        # The same evidence with the response after the envelope keeps the ordinary verdict.
        ep["frame"]["terminal"] = {"kind": "canceled", "tick": 200}
        ep["commands"][0]["tick"] = 190
        ep["commands"][0]["native_event"]["tick"] = 200
        ep["contacts"] = [pawn_contact(150, 1190.0)]
        self.assertEqual(verdict(ep)["verdict"], "historical_nominal:pressure_available_response_before_harm")

    def test_ordering_uses_the_native_terminal_for_cancellation(self):
        ep = episode(commands=[{"tick": 180, "kind": "cancel_construction", "reason": CANCEL_REASON, "accepted": True, "basis": "accepted_command", "ack_tick": 200}])
        r = verdict(ep)
        self.assertEqual(r["response"]["first_tick"], 200)
        self.assertEqual(r["response"]["ordering_basis"], "matched_native_command_ack")

    def test_same_tick_shot_and_response_is_unordered(self):
        r = verdict(episode(fire=[{"tick": 200, "shooter": PAWN}]))
        self.assertEqual(r["fire"]["relative_to_response"], "same_tick_unordered")

    def test_outcome_axes_stay_separate(self):
        r = verdict(episode())
        self.assertEqual(set(r["outcomes"]), {"safe_builder", "target_completion", "cancellation_cost", "time_value"})
        self.assertEqual(r["outcomes"]["cancellation_cost"], {"metal": 42.0, "energy": 426.0})
        self.assertEqual(r["outcomes"]["time_value"]["ticks"], 100)
        self.assertEqual(r["outcomes"]["safe_builder"]["min_health_fraction"], 1.0)

    def test_analysis_is_pure_and_deterministic(self):
        ep = episode()
        before = copy.deepcopy(ep)
        a = pa.analyze(ep, contract())
        self.assertEqual(ep, before)
        self.assertEqual(json.dumps(a, sort_keys=True), json.dumps(pa.analyze(ep, contract()), sort_keys=True))

    def test_malformed_episodes_are_refused(self):
        for mutate in (
            lambda e: e["frame"].pop("site"),
            lambda e: e["frame"]["terminal"].update(kind="vanished"),
            lambda e: e["frame"]["terminal"].update(tick=50),
            lambda e: e["contacts"][0].update(channel="oracle"),
            lambda e: e["contacts"][0].update(threat="ghost"),
            lambda e: e["threats"][PAWN].update(range=-1),
            lambda e: e["builder"].pop("id"),
        ):
            ep = episode()
            mutate(ep)
            with self.assertRaises(ValueError):
                pa.analyze(ep, contract())


class ReconciledReceiptTests(unittest.TestCase):
    def test_v1_is_explicitly_historical_nonqualifying(self):
        report = verdict(episode())
        self.assertEqual(report["analysis_mode"], "historical_nominal_nonqualifying")
        self.assertFalse(report["qualification_eligible"])
        self.assertTrue(report["verdict"].startswith("historical_nominal:"))

    def test_accepted_label_without_ack_and_wrong_proposal_never_confirm(self):
        for ack in [None, dict(proposal="wrong", tick=180, accepted=True)]:
            ep = episode(frame={"id": FRAME, "site": SITE, "placed_tick": 100,
                                "terminal": {"kind": "completed", "tick": 260}},
                         commands=[dict(tick=175, kind="withdraw", basis="accepted_command",
                                        accepted=True, reason=RETREAT_REASON)])
            ep["commands"][0]["proposal"] = "right"
            if ack is not None:
                ep["commands"][0]["ack"] = dict(ack, binding=copy.deepcopy(ep["binding"]))
            self.assertEqual(verdict(ep)["response"]["status"], "unconfirmed")

    def test_command_binding_checks_exact_builder_job_project_owner_epoch(self):
        for field in ["builder", "job", "project", "builder_owner", "builder_epoch"]:
            ep = episode()
            ep["commands"][0]["binding"][field] = "wrong"
            self.assertEqual(verdict(ep)["response"]["status"], "unconfirmed", field)

    def test_ack_application_time_orders_damage_not_command_issue_time(self):
        ep = episode(frame={"id": FRAME, "site": SITE, "placed_tick": 100,
                            "terminal": {"kind": "completed", "tick": 260}},
                     commands=[dict(tick=175, kind="withdraw", basis="accepted_command",
                                    accepted=True, ack_tick=190, reason=RETREAT_REASON)],
                     damage=[dict(tick=180, target=BUILDER, attacker=PAWN, amount=9)])
        r = verdict(ep)
        self.assertEqual(r["response"]["first_tick"], 190)
        self.assertEqual(r["harm"]["builder"]["relative_to_response"], "before")

    def test_identity_profile_mismatch_is_not_a_credible_actor_envelope(self):
        ep = episode(contacts=[pawn_contact(150, 1190, identity="armflea")])
        self.assertIsNone(verdict(ep)["availability"]["first_legal_envelope_tick"])

    def test_unrelated_fire_target_does_not_become_frame_builder_fire(self):
        r = verdict(episode(fire=[dict(tick=170, shooter=PAWN, target="other")]))
        self.assertEqual(r["fire"]["status"], "recorded_fire_at_other_target")

    def test_horizon_and_own_position_freshness_are_enforced(self):
        with self.assertRaises(ValueError):
            verdict(episode(contacts=[pawn_contact(700, 900)]))
        ep = episode(contacts=[pawn_contact(250, 900)], referee_track=[], commands=[])
        ep["builder"]["track"] = [ep["builder"]["track"][0]]
        self.assertIsNone(verdict(ep)["availability"]["first_legal_envelope_tick"])

    def test_completed_frame_remains_physical_after_completion(self):
        ep = episode(frame={"id": FRAME, "site": SITE, "placed_tick": 100,
                            "terminal": {"kind": "completed", "tick": 260}},
                     damage=[dict(tick=270, target=FRAME, attacker=PAWN, amount=9)])
        self.assertEqual(verdict(ep)["harm"]["frame"]["status"], "attributed_hit")

    def test_public_v2_is_the_only_prospective_path_and_keeps_conditional_closing(self):
        import sys
        sys.path.insert(0, str(Path(__file__).resolve().parent))
        from test_construction_pressure_availability import closing, CATALOG
        doc = closing()
        criteria = doc.pop("criteria")
        doc["schema_version"] = 2
        c = dict(schema_version=2, id="synthetic-v2", registered_before_observation=False,
                 catalog_sha256=criteria["catalog_sha256"], reach_model_sha256=criteria["reach_model_sha256"],
                 reaction_horizon_ticks=60, max_frame_gap_ticks=1, ticks_per_second=30,
                 evaluation_horizon_ticks=600)
        r = pa.analyze(doc, c, catalog_bytes=CATALOG)
        self.assertEqual(r["analysis_mode"], "prospective_v2")
        self.assertTrue(r["availability_candidate"])
        self.assertEqual(r["credible_closing_threat"]["status"], "available")
        self.assertEqual(r["response"]["status"], "confirmed_pressure_cancel")
        self.assertFalse(r["qualification_eligible"])
        self.assertFalse(r["registered_before_observation"])
        doc["events"] = [dict(kind="launch", tick=601, shooter=900, target=None, source="native_launch")]
        with self.assertRaises(ValueError):
            pa.analyze(doc, c, catalog_bytes=CATALOG)


if __name__ == "__main__":
    unittest.main()
