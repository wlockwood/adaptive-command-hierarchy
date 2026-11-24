"""Synthetic authored fixtures only: no captures, runs, simulator, Cargo or training."""
import importlib.util
import json
import math
import tempfile
import unittest
from pathlib import Path

SPEC = importlib.util.spec_from_file_location(
    "scout_information_metrics", Path(__file__).with_name("scout_information_metrics.py"))
sim = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(sim)

SRC = "authored-fixture:test_scout_information_metrics"


def entry(metal, health, dps, weapon, sight, radar=0.0, energy=0.0, source=SRC):
    row = {"metal": metal, "energy": energy, "health": health, "nominal_dps": dps, "weapon_range": weapon,
           "sight_range": sight, "radar_range": radar, "sonar_range": 0.0}
    if source:
        row["source"] = source
    return row


def catalog():
    unknown_range = entry(30, 100, 0, 0, 0)
    del unknown_range["sight_range"]
    return {
        "synth_scout": entry(50, 100, 0, 0, 400, energy=500),
        "synth_radar": entry(80, 500, 0, 0, 100, radar=1500),
        "synth_tank": entry(200, 1000, 50, 300, 300),
        "synth_drone": entry(20, 100, 0, 0, 100),
        "synth_chaff": entry(10, 50, 0, 0, 200),
        "synth_gun": entry(150, 800, 40, 400, 250),
        "synth_unknown_range": unknown_range,
        "synth_unsourced": entry(999, 100, 0, 0, 100, source=None),
    }


def unit(uid, definition, x, z, health=100.0):
    return {"id": uid, "definition": definition, "position": {"x": x, "z": z}, "health": health,
            "max_health": 100.0, "active": True}


def contact(cid, x, z, vis="line_of_sight", identity="synth_tank", age=0.0, err=0.0, observers=None):
    row = {"id": cid, "position": {"x": x, "z": z}, "identity": identity, "health_fraction": 1.0,
           "visibility": vis, "age_seconds": age, "position_error": err}
    if observers is not None:
        row["observers"] = observers
    return row


def frame(tick, units=(), contacts=(), referee=None):
    return {"tick": tick,
            "actors": [{"side": 0, "units": list(units), "contacts": list(contacts), "resources": {}},
                       {"side": 1, "units": [], "contacts": [], "resources": {}}],
            "referee": referee if referee is not None else {"units": []}}


def run(frames, **kw):
    kw.setdefault("catalog", catalog())
    return sim.analyze({"frames": frames}, side=0, **kw)


def sole(result, family="identification"):
    return result["fresh_contact_coverage"][family]["fresh_seconds_by_category"]


class OverlapAndMarginal(unittest.TestCase):
    def test_overlapping_sensors_are_shared_and_marginal_differs_from_team_availability(self):
        units = [unit("s1", "synth_scout", 0, 0), unit("g1", "synth_gun", 0, 0)]
        shared = contact("shared", 100, 0)          # both scout (400) and gun (250) cover it
        alone = contact("alone", 350, 0)            # only the scout covers it
        r = run([frame(0, units, [shared, alone]), frame(30, units, [shared, alone]), frame(60, units, [shared, alone])],
                scouts=["s1"])
        by = sole(r)
        self.assertEqual((by["scout_sole"], by["scout_shared"]), (2.0, 2.0))
        cov = r["fresh_contact_coverage"]["identification"]
        self.assertEqual(cov["team_available_fresh_seconds"], 4.0)
        self.assertEqual(cov["scout_marginal_fraction"], {"lower": 0.5, "upper": 1.0})
        credit = r["information_credit"]["identification"]
        self.assertEqual(credit["scout_lower"], 1.0)      # only the sole-scout detection
        self.assertEqual(credit["scout_upper"], 2.0)      # shared detection is possible credit only
        self.assertEqual(credit["team_total"], 2.0)

    def test_two_scouts_overlapping_are_shared_individually(self):
        units = [unit("s1", "synth_scout", 0, 0), unit("s2", "synth_scout", 50, 0)]
        r = run([frame(0, units, [contact("e", 100, 0)]), frame(30, units, [contact("e", 100, 0)])],
                scouts=["s1", "s2"])
        self.assertEqual(sole(r)["scout_sole"], 1.0)     # the scout group is the only source
        per = r["information_credit"]["identification"]["per_scout"]
        self.assertEqual((per["s1"]["sole"], per["s1"]["shared"]), (0.0, 1.0))   # neither scout alone
        self.assertEqual((per["s2"]["sole"], per["s2"]["shared"]), (0.0, 1.0))

    def test_explicit_observers_override_geometry(self):
        units = [unit("s1", "synth_scout", 0, 0), unit("g1", "synth_gun", 0, 0)]
        r = run([frame(0, units, [contact("e", 100, 0, observers=["s1"])]),
                 frame(30, units, [contact("e", 100, 0, observers=["s1"])])], scouts=["s1"])
        self.assertEqual(sole(r)["scout_sole"], 1.0)
        self.assertNotIn("ReplayContact.observers", [u["field"] for u in r["unknowns"]])


class RadarVersusIdentification(unittest.TestCase):
    def test_radar_awareness_and_los_identification_are_separate(self):
        radar = unit("r1", "synth_radar", 0, 1000)
        t0 = [radar, unit("s1", "synth_scout", 0, 0)]
        t1 = [radar, unit("s1", "synth_scout", 900, 0)]
        r = run([frame(0, t0, [contact("e", 1000, 0, vis="radar", identity=None, err=50)]),
                 frame(30, t1, [contact("e", 1000, 0)]), frame(60, t1, [contact("e", 1000, 0)])], scouts=["s1"])
        credit = r["information_credit"]
        self.assertEqual(credit["awareness"]["by_category"]["other_only"], 1.0)
        self.assertEqual(credit["awareness"]["scout_lower"], 0.0)
        self.assertEqual(credit["identification"]["by_category"]["scout_sole"], 0.5)   # identify upgrade
        self.assertNotIn("combined", credit)
        self.assertEqual(r["fresh_contact_coverage"]["awareness"]["team_available_fresh_seconds"], 1.0)
        self.assertEqual(r["fresh_contact_coverage"]["identification"]["team_available_fresh_seconds"], 1.0)


class MissingAttribution(unittest.TestCase):
    def setUp(self):
        self.scout_alive = [unit("s1", "synth_scout", 0, 0), unit("g1", "synth_gun", -300, 0)]
        self.c = [contact("e", 350, 0)]

    def evented(self, attribution, scout_present=True, **extra):
        units = self.scout_alive if scout_present else self.scout_alive[1:]
        event = dict(tick=30, attacker_id="g1", target_id="e", damage=500, **extra)
        if attribution is not None:
            event["attribution"] = attribution
        frames = [frame(0, self.scout_alive, self.c), frame(30, units, self.c), frame(60, units, self.c)]
        return run(frames, scouts=["s1"], damage_events=[event])

    def test_cooccurrence_is_not_causation(self):
        r = self.evented(None)
        d = r["damage"]
        self.assertEqual(d["allied_damage_value"]["known"], 100.0)           # 500/1000 * 200
        self.assertEqual(d["scout_sole_cooccurring"]["value"]["known"], 100.0)
        self.assertFalse(d["scout_sole_cooccurring"]["causal_claim"])
        self.assertEqual(d["explicit_scout_attributed"]["value"]["known"], 0.0)
        self.assertFalse(any(e["causal_claim"] for e in d["events"]))

    def test_explicit_valid_attribution_is_a_causal_claim(self):
        r = self.evented({"scout_id": "s1", "evidence": "target acquired by scout line of sight"})
        d = r["damage"]["explicit_scout_attributed"]
        self.assertTrue(d["causal_claim"])
        self.assertEqual(d["value"]["known"], 100.0)

    def test_invalid_attribution_is_not_credited(self):
        for att, why in ((
                {"scout_id": "s1", "evidence": ""}, "missing"),
                ({"scout_id": "g1", "evidence": "x"}, "not_a_scout"),
                ({"evidence": "x"}, "missing")):
            r = self.evented(att)
            self.assertEqual(r["damage"]["explicit_scout_attributed"]["value"]["known"], 0.0)
            self.assertEqual(r["damage"]["explicit_scout_attributed"]["invalid_attributions"], 1)
            self.assertIn(why, r["damage"]["events"][0]["attribution"])
        dead = self.evented({"scout_id": "s1", "evidence": "x"}, scout_present=False)
        self.assertEqual(dead["damage"]["explicit_scout_attributed"]["invalid_attributions"], 1)
        self.assertIn("not_alive", dead["damage"]["events"][0]["attribution"])

    def test_events_without_a_recent_actor_frame_are_unsupported_not_guessed(self):
        event = dict(tick=900, attacker_id="g1", target_id="e", damage=10)
        r = run([frame(0, self.scout_alive, self.c)], scouts=["s1"], damage_events=[event])
        self.assertEqual(r["damage"]["counts"]["no_frame_events"], 1)
        self.assertFalse(r["damage"]["events"][0]["supported"])

    def test_missing_fields_are_reported_with_proposed_extension(self):
        r = run([frame(0, self.scout_alive, self.c), frame(30, self.scout_alive, self.c)])
        fields = [u["field"] for u in r["unknowns"]]
        for needed in ("ReplayContact.observers", "damage_events", "engagements", "assignments",
                       "expected_targets", "ReplayContact.occluded_by_terrain"):
            self.assertIn(needed, fields)
        ext = r["proposed_schema_extension"]
        self.assertIn("observers", ext["ReplayContact"])
        self.assertIn("sight_range", ext["ReplayUnit"])
        json.dumps(r, allow_nan=False)


class GhostAndRemembered(unittest.TestCase):
    def test_stale_contacts_are_never_fresh_coverage_or_credit(self):
        units = [unit("s1", "synth_scout", 0, 0)]
        stale = [contact("g", 100, 0, vis="ghost", age=5), contact("m", 120, 0, vis="remembered", age=20),
                 contact("old", 140, 0, vis="radar", age=3, identity=None)]
        r = run([frame(0, units, stale), frame(30, units, stale), frame(60, units, stale)], scouts=["s1"])
        self.assertEqual(r["tracks"]["tracks_ever_fresh"], 0)
        self.assertIsNone(r["tracks"]["fresh_track_fraction"])
        for family in sim.FAMILIES:
            self.assertEqual(r["information_credit"][family]["team_total"], 0.0)
            self.assertEqual(r["fresh_contact_coverage"][family]["team_available_fresh_seconds"], 0.0)

    def test_loss_to_ghost_then_reacquisition_is_discounted(self):
        units = [unit("s1", "synth_scout", 0, 0)]
        frames = [frame(0, units, [contact("e", 100, 0)]),
                  frame(30, units, [contact("e", 100, 0, vis="ghost", age=1)]),
                  frame(60, units, [contact("e", 100, 0, vis="remembered", age=2)])]
        frames += [frame(90 + 30 * i, units, [contact("e", 100, 0)]) for i in range(2)]
        r = run(frames, scouts=["s1"])
        self.assertEqual(r["tracks"]["losses"], 1)
        self.assertEqual(r["tracks"]["loss_events"][0]["reason"], "ghost")
        self.assertEqual(r["tracks"]["reacquisitions"], 1)
        self.assertEqual(r["information_credit"]["identification"]["team_total"], 1.5)   # 1 + 0.5
        self.assertEqual(r["information_credit"]["identification"]["reacquisition_credit"], 0.5)
        self.assertGreater(r["tracks"]["longest_gap_seconds"], 2.0)


class OcclusionAndUnknownRange(unittest.TestCase):
    def test_in_range_without_a_contact_earns_nothing(self):
        units = [unit("s1", "synth_scout", 0, 0)]
        r = run([frame(0, units), frame(30, units)], scouts=["s1"])
        self.assertEqual(r["information_credit"]["identification"]["scout_upper"], 0.0)
        self.assertEqual(r["tracks"]["tracks_ever_fresh"], 0)

    def test_unknown_range_widens_only_the_upper_bound(self):
        units = [unit("u1", "synth_unknown_range", 0, 0)]
        fr = [frame(0, units, [contact("e", 100, 0)]), frame(30, units, [contact("e", 100, 0)])]
        r = run(fr, scouts=["u1"])
        self.assertEqual(sole(r)["unattributed"], 1.0)
        credit = r["information_credit"]["identification"]
        self.assertEqual((credit["scout_lower"], credit["scout_upper"]), (0.0, 1.0))
        self.assertIn("synth_unknown_range", " ".join(
            str(u.get("definitions", "")) for u in r["unknowns"]))

    def test_contact_with_no_source_in_range_is_unattributed_and_excludes_scout(self):
        units = [unit("s1", "synth_scout", 0, 0)]
        far = contact("e", 900, 0)   # visible, but scout range 400: occluded/unknown source
        r = run([frame(0, units, [far]), frame(30, units, [far])], scouts=["s1"])
        self.assertEqual(sole(r)["unattributed"], 1.0)
        credit = r["information_credit"]["identification"]
        self.assertEqual((credit["scout_lower"], credit["scout_upper"]), (0.0, 0.0))

    def test_radar_only_contact_inside_scout_los_range_is_flagged(self):
        units = [unit("s1", "synth_scout", 0, 0), unit("r1", "synth_radar", 0, 1000)]
        c = contact("e", 100, 0, vis="radar", identity=None)
        r = run([frame(0, units, [c]), frame(30, units, [c])], scouts=["s1"])
        self.assertGreaterEqual(r["radar_inside_scout_los_range_contacts"], 1)
        self.assertEqual(r["information_credit"]["awareness"]["by_category"]["other_only"], 1.0)


class ScoutLoss(unittest.TestCase):
    def frames(self):
        s = unit("s1", "synth_scout", 200, 0)
        c = contact("e", 350, 0)
        return [frame(0, [s], [c]), frame(30, [s], [c]),
                frame(60, [], [contact("e", 350, 0, vis="ghost", age=1)]),
                frame(90, [], [contact("e", 350, 0, vis="remembered", age=2)])]

    def test_loss_value_exposure_and_non_causal_track_loss(self):
        r = run(self.frames(), scouts=["s1"])
        s = r["scouts"]["s1"]
        self.assertTrue(s["lost"])
        self.assertEqual(s["loss_tick"], 60)
        self.assertEqual(s["loss_cause"], "unknown")
        self.assertEqual(s["value"], 50.0)           # metal only: no energy_per_metal declared
        self.assertEqual(s["value_lost"], 50.0)
        self.assertEqual(s["known_threat_seconds"], 2.0)
        self.assertEqual(s["value_at_risk_seconds"]["known"], 100.0)
        loss = r["tracks"]["loss_events"][0]
        self.assertTrue(loss["coincident_with_scout_loss"])
        self.assertFalse(loss["causal_claim"])
        self.assertEqual(r["scout_summary"]["lost"], 1)

    def test_energy_is_in_scalar_value_only_when_a_ratio_is_declared(self):
        r = run(self.frames(), scouts=["s1"], params=sim.Params(energy_per_metal=10.0))
        self.assertEqual(r["scouts"]["s1"]["value"], 100.0)

    def test_survivor_has_no_loss(self):
        s = unit("s1", "synth_scout", 0, 0)
        r = run([frame(0, [s]), frame(30, [s])], scouts=["s1"])
        self.assertFalse(r["scouts"]["s1"]["lost"])
        self.assertEqual(r["scouts"]["s1"]["value_lost"], 0.0)

    def test_zero_health_counts_as_lost_and_unsourced_value_is_bounded_unknown(self):
        dead = unit("x1", "synth_unsourced", 0, 0, health=0.0)
        live = unit("x1", "synth_unsourced", 0, 0)
        r = run([frame(0, [live]), frame(30, [dead])], scouts=["x1"])
        self.assertTrue(r["scouts"]["x1"]["lost"])
        self.assertIsNone(r["scouts"]["x1"]["value"])
        lost = r["scout_summary"]["value_lost"]
        self.assertEqual((lost["lower"], lost["unknown_count"], lost["upper"]), (0.0, 1, None))
        self.assertIn("synth_unsourced", r["inputs"]["unsourced_definitions"])


class ChaffAssignments(unittest.TestCase):
    def test_chaff_credit_is_excluded_from_scout_and_reported_separately(self):
        units = [unit("c1", "synth_chaff", 0, 0), unit("s1", "synth_scout", 2000, 0)]
        c = contact("e", 100, 0)
        fr = [frame(0, units, [c]), frame(30, units, [c]), frame(60, units[1:], [c])]
        event = dict(tick=30, attacker_id="c1", target_id="e", damage=100, harassment=True)
        r = run(fr, assignments=[{"unit_id": "c1", "role": "chaff"}, {"unit_id": "s1", "role": "scout"}],
                damage_events=[event])
        self.assertEqual(sole(r)["chaff_only"], 2.0)     # frames at ticks 0 and 30 (the last frame has dt 0)
        for family in sim.FAMILIES:
            self.assertEqual(r["information_credit"][family]["scout_upper"], 0.0)
        self.assertEqual(r["chaff"]["incidental_credit_excluded_from_scout_totals"]["identification"], 1.0)
        self.assertEqual(r["scouts"]["c1"]["role"], "chaff")
        self.assertEqual(r["scouts"]["c1"]["information_credit"], "excluded_chaff")
        self.assertTrue(r["scouts"]["c1"]["lost"])
        self.assertEqual(r["chaff"]["value_lost"]["known"], 10.0)
        self.assertEqual(r["scout_summary"]["count"], 1)
        self.assertEqual(r["damage"]["harassment"]["events"], 0)
        self.assertEqual(r["damage"]["chaff_harassment"]["events"], 1)
        self.assertIn("unknown", r["chaff"]["diversion"])

    def test_assignment_windows_select_role_by_tick(self):
        units = [unit("a1", "synth_scout", 0, 0)]
        c = contact("e", 100, 0)
        fr = [frame(0, units, [c]), frame(30, units, [c]), frame(60, units, [c]), frame(90, units, [c])]
        r = run(fr, assignments=[{"unit_id": "a1", "role": "chaff", "end_tick": 29},
                                 {"unit_id": "a1", "role": "scout", "start_tick": 30}])
        by = sole(r)
        self.assertEqual((by["chaff_only"], by["scout_sole"]), (1.0, 2.0))


class UndefendedTargets(unittest.TestCase):
    def harass(self, target_x, extra=()):
        units = [unit("s1", "synth_scout", 0, 0)]
        t = contact("t", target_x, 0, identity="synth_drone")
        fr = [frame(0, units, [t, *extra]), frame(30, units, [t, *extra])]
        events = [dict(tick=30, attacker_id="s1", target_id="t", damage=50, harassment=True),
                  dict(tick=30, attacker_id="s1", target_id="t", damage=40)]
        return run(fr, scouts=["s1"], damage_events=events, params=sim.Params(defense_radius=100.0))

    def test_status_classification(self):
        guard = contact("d", 150, 0, identity="synth_tank")
        blob = contact("b", 150, 0, vis="radar", identity=None)
        cases = {"undefended": self.harass(100), "defended": self.harass(100, [guard]),
                 "possibly_defended": self.harass(100, [blob]), "unknown": self.harass(350)}
        for status, r in cases.items():
            self.assertEqual(list(r["damage"]["harassment"]["by_defense_status"]), [status], status)
        undefended = cases["undefended"]["damage"]["harassment"]
        self.assertEqual(undefended["events"], 1)
        self.assertEqual(undefended["value"]["known"], 10.0)                # 0.5 * 20
        self.assertEqual(undefended["unflagged_scout_events"], 1)           # not counted as harassment
        self.assertEqual(undefended["unflagged_scout_damage"], 40.0)

    def test_unsourced_harassment_target_value_is_bounded_unknown(self):
        units = [unit("s1", "synth_scout", 0, 0)]
        t = contact("t", 100, 0, identity="synth_unsourced")
        ev = dict(tick=30, attacker_id="s1", target_id="t", damage=50, harassment=True)
        r = run([frame(0, units, [t]), frame(30, units, [t])], scouts=["s1"], damage_events=[ev])
        value = r["damage"]["harassment"]["value"]
        self.assertEqual((value["known"], value["unknown_count"], value["upper"]), (0.0, 1, None))
        none_known = {"synth_scout": entry(0, 100, 0, 0, 400), "synth_unsourced": entry(1, 1, 0, 0, 1, source=None)}
        none_known["synth_scout"]["metal"] = None
        r2 = run([frame(0, units, [t]), frame(30, units, [t])], scouts=["s1"], damage_events=[ev],
                 catalog=none_known)
        self.assertIsNone(r2["damage"]["harassment"]["value"]["upper"])

    def test_kill_retires_track_without_counting_a_loss(self):
        units = [unit("g1", "synth_gun", 0, 0)]
        fr = [frame(0, units, [contact("e", 100, 0)]), frame(30, units, [contact("e", 100, 0)]),
              frame(60, units, [contact("e", 100, 0, vis="remembered", age=1)])]
        ev = dict(tick=45, attacker_id="g1", target_id="e", damage=1, kill=True)
        r = run(fr, damage_events=[ev])
        self.assertEqual(r["tracks"]["losses"], 0)
        self.assertEqual(r["damage"]["allied_damage_value"]["known"], 200.0)


class NoveltyAndBounds(unittest.TestCase):
    def test_unrelated_catalog_maximum_does_not_bound_an_unknown_value(self):
        # Unknown definitions may cost more than every sourced catalog entry.
        result = sim._bounded(50.0, 1, 200.0)
        self.assertIsNone(result['upper'])
        self.assertEqual(result['lower'], 50.0)
        self.assertEqual(sim._bounded(50.0, 0, 200.0)['upper'], 50.0)

    def test_reacquiring_one_harmless_unit_is_bounded(self):
        units = [unit("s1", "synth_scout", 0, 0)]
        frames = [frame(30 * i, units, [contact("h", 100, 0, identity="synth_drone")] if i % 2 == 0 else [])
                  for i in range(21)]
        r = run(frames, scouts=["s1"])
        credit = r["information_credit"]["identification"]["team_total"]
        self.assertEqual(r["tracks"]["reacquisitions"], 10)
        self.assertAlmostEqual(credit, 0.25 * (2 - 2 ** -10), places=9)
        p = sim.Params()
        self.assertLess(credit, p.harmless_weight * p.reacquisition_cap_factor())
        # two distinct armed units found once each are worth more than 10 re-findings of a drone
        two = run([frame(0, units, [contact("a", 100, 0), contact("b", 120, 0)]), frame(30, units)], scouts=["s1"])
        self.assertGreater(two["information_credit"]["identification"]["team_total"], credit)

    def test_flicker_shorter_than_gap_is_not_a_new_acquisition(self):
        units = [unit("s1", "synth_scout", 0, 0)]
        c = contact("e", 100, 0)
        r = run([frame(0, units, [c]), frame(10, units, []), frame(20, units, [c]), frame(40, units, [c])],
                scouts=["s1"])
        self.assertEqual(r["tracks"]["reacquisitions"], 0)
        self.assertEqual(r["information_credit"]["identification"]["team_total"], 1.0)


class EngagementAndExpectedTargets(unittest.TestCase):
    def test_information_during_engagement_and_expected_coverage(self):
        units = [unit("s1", "synth_scout", 0, 0), unit("g1", "synth_gun", 0, 0)]
        fr = [frame(0, units, [contact("e", 350, 0)]),
              frame(30, units, [contact("e", 350, 0, vis="ghost", age=1)]),
              frame(60, units, [contact("e", 350, 0, vis="ghost", age=2)])]
        r = run(fr, scouts=["s1"],
                engagements=[{"id": "fight", "start_tick": 0, "end_tick": 60, "ally_ids": ["g1"],
                              "target_ids": ["e"]}],
                expected_targets=["e", {"id": "never_seen", "from_tick": 0, "to_tick": 30}])
        e = r["engagements"][0]
        self.assertEqual(e["target_seconds"], 2.0)
        self.assertEqual(e["team_available_fresh_fraction"], 0.5)
        self.assertEqual(e["los_identified_fraction"], 0.5)
        self.assertEqual(e["radar_awareness_only_fraction"], 0.0)
        self.assertEqual(e["stale_or_absent_fraction"], 0.5)
        self.assertEqual(e["scout_sole_fraction"], 0.5)
        self.assertEqual(e["allies_alive_fraction"], 1.0)
        self.assertEqual(e["novel_credit_in_window"]["identification"]["scout_lower"], 1.0)
        x = r["expected_target_coverage"]
        self.assertEqual(x["expected_seconds"], 4.0)      # e: 2 s; never_seen: frames at ticks 0 and 30, 1 s each
        self.assertEqual(x["fresh_seconds"], 1.0)
        self.assertNotIn("expected_targets", [u["field"] for u in r["unknowns"]])

    def test_radar_only_engaged_target_is_awareness_not_identification(self):
        units = [unit("r1", "synth_radar", 0, 0), unit("g1", "synth_gun", 0, 0)]
        c = contact("e", 1000, 0, vis="radar", identity=None)
        r = run([frame(0, units, [c]), frame(30, units, [c])],
                engagements=[{"id": "f", "start_tick": 0, "end_tick": 30, "target_ids": ["e"]}])
        e = r["engagements"][0]
        self.assertEqual((e["radar_awareness_only_fraction"], e["los_identified_fraction"]), (1.0, 0.0))


class Isolation(unittest.TestCase):
    def test_referee_block_is_never_read(self):
        units = [unit("s1", "synth_scout", 0, 0)]
        tricks = [{"units": []}, {"units": [{"id": "e", "position": {"x": 0, "z": 0}}]},
                  {"units": "not even a list", "positions": float("nan")}, None]
        results = []
        for referee in tricks:
            fr = [frame(0, units, [contact("e", 100, 0)], referee), frame(30, units, [contact("e", 100, 0)], referee)]
            if referee is None:
                for f in fr:
                    del f["referee"]
            results.append(json.dumps(run(fr, scouts=["s1"]), sort_keys=True))
        self.assertEqual(len(set(results)), 1)
        self.assertFalse(json.loads(results[0])["inputs"]["referee_read"])

    def test_opponent_actor_view_is_ignored(self):
        units = [unit("s1", "synth_scout", 0, 0)]
        f = frame(0, units, [contact("e", 100, 0)])
        f["actors"][1]["contacts"] = [contact("zz", 5, 5)]
        r = run([f, frame(30, units, [contact("e", 100, 0)])], scouts=["s1"])
        self.assertEqual(r["tracks"]["tracks_ever_fresh"], 1)


class Validation(unittest.TestCase):
    def test_rejects_malformed_input(self):
        u = [unit("s1", "synth_scout", 0, 0)]
        with self.assertRaises(ValueError):
            run([frame(0, u, [contact("e", 1, 1), contact("e", 2, 2)])])
        with self.assertRaises(ValueError):
            run([frame(0, u, [contact("e", math.nan, 1)])])
        with self.assertRaises(ValueError):
            run([frame(30, u), frame(30, u)])
        with self.assertRaises(ValueError):
            run([frame(0, u, [contact("e", 1, 1, vis="telepathy")])])
        with self.assertRaises(ValueError):
            run([frame(0, u, [contact("e", 1, 1, age=-1)])])
        with self.assertRaises(ValueError):
            run([])
        with self.assertRaises(ValueError):
            run([frame(0, u)], assignments=[{"unit_id": "s1", "role": "commander"}])
        with self.assertRaises(ValueError):
            run([frame(0, u)], catalog={"bad": {"metal": -1, "source": SRC}})
        with self.assertRaises(ValueError):
            sim.Params(reacquire_discount=1.0)

    def test_unsourced_catalog_entry_is_wholly_unknown(self):
        cat = sim.normalize_catalog(catalog())
        self.assertIsNone(cat["synth_unsourced"]["metal"])
        self.assertFalse(cat["synth_unsourced"]["sourced"])
        self.assertEqual(cat["synth_tank"]["source"], SRC)

    def test_sparse_sampling_is_held_at_most_max_hold(self):
        u = [unit("s1", "synth_scout", 0, 0)]
        c = contact("e", 100, 0)
        r = run([frame(0, u, [c]), frame(900, u, [c])], scouts=["s1"])        # 30 s gap
        self.assertEqual(sole(r)["scout_sole"], 5.0)
        self.assertEqual(r["inputs"]["unobserved_gap_seconds"], 25.0)


class CommandLine(unittest.TestCase):
    def test_cli_round_trip_with_temporary_files(self):
        u = [unit("s1", "synth_scout", 0, 0)]
        spec = {"capture": {"frames": [frame(0, u, [contact("e", 100, 0)]), frame(30, u, [contact("e", 100, 0)])]},
                "side": 0, "catalog": catalog(), "scouts": ["s1"], "params": {"fresh_age_s": 2.0}}
        with tempfile.TemporaryDirectory() as tmp:
            src, out = Path(tmp, "in.json"), Path(tmp, "out.json")
            src.write_text(json.dumps(spec), encoding="utf-8")
            self.assertEqual(sim.main(["--input", str(src), "--out", str(out)]), 0)
            result = json.loads(out.read_text(encoding="utf-8"))
        self.assertEqual(result["schema"], sim.SCHEMA)
        self.assertTrue(result["diagnostics_only"])
        self.assertEqual(result["inputs"]["params"]["fresh_age_s"], 2.0)


if __name__ == "__main__":
    unittest.main()
