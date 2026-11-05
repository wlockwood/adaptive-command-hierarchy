"""ACH-1197: pure tests for the guard-boundary qualification bundle. Captures here are SYNTHETIC constructions of the real
nested opening schema (top-level mission None; child missions and assignments under team.platoons; final commands in the
top-level issued list; replay frames sampled every 4 ticks). They exercise the gate algorithm only and prove nothing
about the game, the native engine or the guard's behavior."""
import ast
import copy
import importlib.util
import json
import math
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
BUNDLE = ROOT / "examples" / "bar-guard-boundary-qualification"
spec = importlib.util.spec_from_file_location("guard_boundary", BUNDLE / "guard_boundary.py")
gb = importlib.util.module_from_spec(spec)
sys.modules["guard_boundary"] = gb
spec.loader.exec_module(gb)

CATALOG = gb.load(gb.CATALOG)
SITE = gb.FORWARD_G
PLATOON, KEY, OWNER, EPOCH = 7, {"id": 4, "revision": 1}, 11, 3
STRIDE = 4


def case(cid):
    return next(dict(c) for c in gb.CASE_ROWS if c["id"] == cid)


def pt(dx, dz=0.0):
    return {"x": SITE[0] + dx, "z": SITE[1] + dz}


def mission(kind="hold", occupy=320.0, authority=5792.0, key=KEY):
    region = {"center": {"x": SITE[0], "z": SITE[1]}, "radius": authority}
    success = {"kind": "occupy_until", "region": {"center": {"x": SITE[0], "z": SITE[1]}, "radius": occupy}, "tick": 6000}
    return dict(key, kind=kind, region=region, success=success)


def intent(unit, destination=None, target=None, pursuit=False, key=KEY, owner=OWNER, epoch=EPOCH):
    return {"owner": owner, "epoch": epoch, "mission": key, "valid_until": 6000,
            "command": {"kind": "combat_intent", "unit": unit, "destination": destination, "target": target,
                        "pursuit": pursuit}}


def entity(unit):
    return {"kind": "entity", "unit": unit}


def unit(uid, definition, rng, position, shots=0):
    return {"id": str(uid), "position": position, "range": rng, "active": True, "definition": definition,
            "shots_fired": [shots]}


def contact(cid, position, identity, visibility="line_of_sight"):
    return {"id": str(cid), "position": position, "identity": identity, "visibility": visibility,
            "age_seconds": 0.0, "position_error": 5.0}


class Run:
    """A synthetic opening run. Defaults: u1 armpw(180) and u2 armrock(475) inside the occupation circle, an armrock threat
    closing from 1000 to 560 and a distant armwar at 2800, platoon 7 holding the site, sampled every 4 ticks."""

    def __init__(self, members=None, threat=True, distant=True, last=120):
        self.last = last
        self.members = members or {0: [1, 2]}
        self.threat, self.distant = threat, distant
        self.units = {1: ("armpw", 180.0, pt(100)), 2: ("armrock", 475.0, pt(150, 40))}
        self.commands = {}
        self.child_only = {}
        self.owners = {1: (OWNER, EPOCH), 2: (OWNER, EPOCH)}
        self.contact_overrides = {}
        self.unit_positions = {}
        self.extra_children = {}
        self.top_mission = None
        self.planner_roles = {}
        self.missing_planner = False
        self.result = {"rejected_actions": 0, "sides": [{"side": 0, "rejected": 0, "unresolved": 0},
                                                       {"side": 1, "rejected": 0, "unresolved": 0}]}

    def at_members(self, tick):
        stamps = [t for t in sorted(self.members) if t <= tick]
        return self.members[stamps[-1]] if stamps else []

    def contacts(self, tick):
        out = []
        if self.threat:
            out.append(contact(8, pt(1000 - 4 * tick), "armrock"))
        if self.distant:
            out.append(contact(9, pt(2800), "armwar"))
        for cid, replacement in self.contact_overrides.get(tick, {}).items():
            out = [c for c in out if c["id"] != str(cid)] + ([replacement] if replacement else [])
        return out

    def frames(self):
        out = []
        for t in range(0, self.last + 1, STRIDE):
            units = []
            for uid, (definition, rng, position) in self.units.items():
                units.append(unit(uid, definition, rng, self.unit_positions.get((uid, t), position), shots=t // 8))
            out.append({"tick": t, "actors": [{"side": 0, "units": units, "contacts": self.contacts(t)},
                                              {"side": 1, "units": [], "contacts": []}], "referee": {"units": []}})
        return out

    def decisions(self):
        out = []
        for t in range(0, self.last + 1, 15):
            role, stage = self.planner_roles.get(t, ("screen", "engaged"))
            report = {"mission": KEY, "stage": stage, "squads": [{"squad": 12, "role": role}]}
            events = [] if self.missing_planner else [{"event": "platoon_plan", "detail": json.dumps(report)}]
            children = [{"platoon": PLATOON, "squad_owners": [{"squad": 12, "owner": OWNER}],
                         "decision": {"mission": mission(), "events": events, "issued": self.child_only.get(t, [])}}]
            children += self.extra_children.get(t, [])
            assigned = [{"unit": u, "platoon": PLATOON, "state": "Assigned"} for u in self.at_members(t)]
            out.append({"side": 0, "tick": t, "mission": self.top_mission, "issued": self.commands.get(t, []),
                        "ownership": [{"unit": u, "owner": o, "epoch": e} for u, (o, e) in self.owners.items()],
                        "team": {"tick": t, "side": 0, "operations": [], "platoons": children, "transfers": [],
                                 "assignments": assigned}})
        return out

    def build(self):
        return self.result, {"sample_stride": STRIDE, "frames": self.frames(), "decisions": self.decisions()}

    def verdict(self, cid="guard-hold-local-distant"):
        result, replay = self.build()
        return gb.analyze(case(cid), result, replay, CATALOG)


def good():
    r = Run()
    r.commands[60] = [intent(1, destination=pt(250)), intent(2, target=entity(8))]
    r.commands[120] = [intent(1, destination=pt(300))]
    return r


class Generator(unittest.TestCase):
    def test_no_native_preview_cargo_or_world_in_the_module(self):
        tree = ast.parse((BUNDLE / "guard_boundary.py").read_text(encoding="utf-8"))
        imported = {a.name.split(".")[0] for n in ast.walk(tree) if isinstance(n, ast.Import) for a in n.names}
        imported |= {n.module.split(".")[0] for n in ast.walk(tree) if isinstance(n, ast.ImportFrom) and n.module}
        self.assertFalse(imported & {"subprocess", "socket", "ctypes", "multiprocessing"})

    def test_source_backed_ranges_and_scope_arithmetic(self):
        self.assertEqual(gb.unit_stats(CATALOG, "armpw")["range"], 180.0)
        self.assertEqual(gb.unit_stats(CATALOG, "armrock")["range"], 475.0)
        self.assertEqual(gb.site_radius(SITE), 320.0)
        self.assertEqual(gb.guard_scope_radius(SITE, 475.0), 795.0)
        self.assertEqual(gb.guard_scope_radius(SITE, 180.0), 500.0)
        self.assertEqual(gb.guard_scope_radius(SITE, 20.0), 320.0 + gb.MIN_LEASH)

    def test_committed_bundle_passes_its_own_offline_check(self):
        self.assertEqual(gb.check(), [])

    def test_fixed_force_disables_queue_augmentation_without_disabling_builder_work(self):
        for row in gb.CASE_ROWS:
            cfg = gb.build_case(gb.load(gb.BASE), row, CATALOG)
            self.assertIs(cfg.get("continued_production"), False)
            self.assertIs(cfg.get("builder_work"), True)

    def test_crowded_guard_floor_requires_all_three_declared_healthy_escorts(self):
        row = case("guard-mirror-crowded")
        cfg = gb.build_case(gb.load(gb.BASE), row, CATALOG)
        values = sorted(CATALOG["unit_catalog"][name]["metal_cost"]
                        + CATALOG["unit_catalog"][name]["energy_cost"] / 60
                        for name in row["escorts"])
        self.assertEqual(len(values), 3)
        floor = cfg["adaptive_economy"]["safety"]["min_escort_value"]
        self.assertGreater(floor, sum(values[1:]))
        self.assertLessEqual(floor, sum(values))

    def test_cases_are_deterministic_pinned_and_capture_within_budget(self):
        manifest = gb.load(gb.MANIFEST)
        base = gb.load(gb.BASE)
        self.assertEqual((manifest["budget"]["max_native_calls"], manifest["budget"]["max_captures"]), (3, 3))
        for entry in manifest["cases"]:
            cfg = gb.build_case(base, entry, CATALOG)
            self.assertEqual(gb.load(BUNDLE / entry["file"]), cfg)
            self.assertEqual(gb.sha(BUNDLE / entry["file"]), entry["config_sha256"])
            self.assertTrue(cfg["capture_replay"])
            self.assertTrue(cfg["full_rate_replay"])
        self.assertEqual([c["selected_members_required"] for c in manifest["cases"]], [2, 3, 0])

    def test_every_declared_plan_has_the_shape_adaptive_energy_demands(self):
        for name in ("guard-hold-local-distant", "guard-mirror-crowded", "raid-pursuit-control"):
            cfg = gb.load(BUNDLE / f"{name}.json")
            for side, plan in enumerate(cfg["plans"]):
                self.assertEqual(gb.preparation_shape(plan), [], (name, side))
                lab = next(i for i, j in enumerate(plan) if j["definition"] == "armlab")
                self.assertTrue(any(j["definition"] == "armsolar" for j in plan[lab + 1:]), (name, side))
                self.assertTrue(all(all(0 <= a < i for a in j["after"]) for i, j in enumerate(plan)))

    def test_preparation_shape_refuses_the_old_harasser_shape(self):
        old = [gb.step([], "armmex", "build", "armcom", 1, 1, "west"), gb.step([0], "armsolar", "build", "armcom", 1, 1, "west"),
               gb.step([1], "armsolar", "build", "armcom", 1, 1, "west"), gb.step([2], "armlab", "build", "armcom", 1, 1, "west"),
               gb.step([3], "armpw", "produce", "armlab", 1, 1, "west")]
        self.assertEqual(gb.preparation_shape(old), ["missing later power slot"])
        self.assertEqual(gb.preparation_shape(old[3:]), ["adaptive opening starts with mex", "missing initial power slot",
                                                       "missing later power slot"])
        self.assertEqual(gb.preparation_shape(old[:3]), ["adaptive opening needs lab reservation"])

    def test_raid_control_differs_only_by_name_and_expansion(self):
        a = gb.load(BUNDLE / "guard-hold-local-distant.json")
        c = gb.load(BUNDLE / "raid-pursuit-control.json")
        self.assertEqual(c["adaptive_economy"]["max_expansions"], 0)
        a["adaptive_economy"]["max_expansions"] = 0
        a["name"] = c["name"]
        self.assertEqual(a, c)

    def test_mirror_is_a_point_reflection_with_the_guard_on_side_one(self):
        m = gb.load(gb.MIRROR_MAP)
        nodes = sorted((int(n["x"]), int(n["z"])) for n in m["metal_nodes"])
        self.assertEqual(nodes, sorted([gb.reflect(p) for p in (gb.FIRST_MEX[0], gb.FORWARD_G, gb.FIRST_MEX[1])]))
        self.assertEqual(gb.forward_site(case("guard-mirror-crowded")), gb.reflect(gb.FORWARD_G))

    def test_prospective_facts_note_that_produced_is_not_selected(self):
        cfg = gb.load(BUNDLE / "guard-mirror-crowded.json")
        fail, facts = gb.prospective(case("guard-mirror-crowded"), cfg, CATALOG)
        self.assertEqual(fail, [])
        self.assertIn("produced != selected", facts["escort_selection_note"])
        self.assertEqual((facts["scope_radius_mixed"], facts["scope_radius_short_only"]), (795.0, 500.0))
        bad = dict(case("guard-hold-local-distant"), escorts=["armpw", "armpw"])
        fail, _ = gb.prospective(bad, gb.load(BUNDLE / "guard-hold-local-distant.json"), CATALOG)
        self.assertTrue(any("mixed" in f for f in fail))

    def test_preview_invariants(self):
        c = case("guard-hold-local-distant")
        job = lambda d, k, after=(): {"definition": d, "kind": k, "after": list(after)}
        side0 = [job("armmex", "build"), job("armlab", "build", [0]), job("armck", "produce", [1]),
                 job("armflea", "produce", [1]), job("armpw", "produce", [2]), job("armrock", "produce", [4])]
        side1 = [job("armmex", "build"), job("armlab", "build", [0]), job("armpw", "produce", [1]),
                 job("armrock", "produce", [2])]
        ok = {"schema_version": 1, "sides": [{"side": 0, "bootstrap_jobs": side0, "host_jobs": side0},
                                             {"side": 1, "bootstrap_jobs": side1, "host_jobs": side1}]}
        self.assertEqual(gb.check_preview(ok, c), [])
        appended = json.loads(json.dumps(ok))  # a real copy: deepcopy would keep host_jobs aliased to bootstrap_jobs
        appended["sides"][1]["host_jobs"].append(job("armwar", "produce", [1]))
        self.assertTrue(any("continued production" in f for f in gb.check_preview(appended, c)))


class NestedRecords(unittest.TestCase):
    def test_a_respectful_guard_passes_from_the_nested_envelope_alone(self):
        v = good().verdict()
        self.assertEqual(v["status"], "pass", v)
        audit = v["report"]["audits"][0]
        self.assertEqual(audit["commands"]["occupation"], 3)
        self.assertEqual(audit["commands"]["verified_target_checks"], 1)
        self.assertEqual(audit["commands"]["unverified_contact_legality"], 0)
        self.assertTrue(v["report"]["conditions"]["joint_mixed_threat_distant"])

    def test_a_top_level_mission_is_ignored_only_child_missions_count(self):
        r = good()
        r.top_mission = mission()
        for d in r.decisions():
            pass
        result, replay = r.build()
        for d in replay["decisions"]:
            d["team"]["platoons"] = []  # no child mission: a top-level one alone must not create a guard
        v = gb.analyze(case("guard-hold-local-distant"), result, replay, CATALOG)
        self.assertEqual((v["status"], v["reasons"]), ("unsuitable", ["no_narrow_hold_guard"]))

    def test_a_superseded_child_proposal_not_in_final_issued_is_not_graded(self):
        r = good()
        r.child_only[90] = [intent(1, destination=pt(2400))]  # child-only: removed before final issue
        self.assertEqual(r.verdict()["status"], "pass")

    def test_stale_ownership_is_excluded_not_graded(self):
        r = good()
        r.commands[105] = [intent(1, destination=pt(2400), epoch=EPOCH - 1)]
        v = r.verdict()
        self.assertEqual(v["status"], "pass")
        self.assertEqual(v["report"]["audits"][0]["commands"]["stale_owner"], 1)

    def test_destination_outside_the_current_scope_fails(self):
        r = good()
        r.commands[120] = [intent(1, destination=pt(820))]
        v = r.verdict()
        self.assertEqual(v["status"], "fail")
        self.assertIn("command_destination_outside_scope@120", v["failures"])

    def test_late_long_range_join_does_not_widen_an_earlier_command(self):
        r = Run(members={0: [1], 90: [1, 2]})  # armrock joins at 90
        r.commands[60] = [intent(1, destination=pt(700))]  # beyond 500, inside 795
        r.commands[105] = [intent(1, destination=pt(700))]
        r.commands[120] = [intent(1, destination=pt(300))]
        v = r.verdict()
        self.assertEqual(v["status"], "fail")
        self.assertIn("command_destination_outside_scope@60", v["failures"])
        self.assertNotIn("command_destination_outside_scope@105", v["failures"])

    def test_long_range_loss_shrinks_the_bound(self):
        r = Run(members={0: [1, 2], 90: [1]})
        r.commands[60] = [intent(1, destination=pt(700))]
        r.commands[120] = [intent(1, destination=pt(700))]
        v = r.verdict()
        self.assertEqual(v["failures"], ["command_destination_outside_scope@120"])

    def test_a_live_long_range_member_that_never_commands_still_widens_the_bound(self):
        r = Run(members={0: [1, 2]})
        r.commands[60] = [intent(1, destination=pt(700))]
        r.commands[120] = [intent(1, destination=pt(300))]
        self.assertEqual(r.verdict()["status"], "pass")

    def test_a_scout_member_is_not_a_guard_reach(self):
        r = Run(members={0: [1, 3]})
        r.units[3] = ("armflea", 140.0, pt(60))
        r.commands[60] = [intent(1, destination=pt(600))]  # scope = 320 + 180 = 500 (flea excluded, rock absent)
        r.commands[120] = [intent(1, destination=pt(300))]
        self.assertIn("command_destination_outside_scope@60", r.verdict()["failures"])

    def test_retained_transit_role_keeps_broad_authority_even_after_arrival(self):
        r = good()
        r.planner_roles[60] = ("assemble", "assemble")
        r.commands[60] = [intent(1, destination=pt(1500)), intent(2, destination=pt(1600))]
        v = r.verdict()
        self.assertEqual(v["status"], "pass")
        audit = v["report"]["audits"][0]
        self.assertEqual(audit["commands"]["transit"], 2)
        self.assertEqual(audit["commands"]["occupation"], 1)
        self.assertGreater(audit["transit_destination_excess_over_scope"], 0)

    def test_missing_retained_planner_role_is_unknown(self):
        r = good()
        r.missing_planner = True
        v = r.verdict()
        self.assertEqual(v["status"], "unsuitable")
        self.assertTrue(any("scope_or_owner_unverified" in reason for reason in v["reasons"]))

    def test_screen_role_is_narrow_even_before_physical_arrival(self):
        r = good()
        r.unit_positions[(1, 60)] = pt(2000)
        r.commands[60] = [intent(1, destination=pt(1500))]
        self.assertIn("command_destination_outside_scope@60", r.verdict()["failures"])

    def test_deduplicated_planner_events_are_carried_forward(self):
        result, replay = good().build()
        for row in replay["decisions"][1:]:
            row["team"]["platoons"][0]["decision"]["events"] = []
        self.assertEqual(gb.analyze(case("guard-hold-local-distant"), result, replay, CATALOG)["status"], "pass")

    def test_mixed_conditions_exclude_transit_members_of_the_same_platoon(self):
        result, replay = good().build()
        for row in replay["decisions"]:
            row["ownership"][1]["owner"] = OWNER + 1
            child = row["team"]["platoons"][0]
            child["squad_owners"].append({"squad": 13, "owner": OWNER + 1})
            report = json.loads(child["decision"]["events"][0]["detail"])
            report["squads"].append({"squad": 13, "role": "assemble"})
            child["decision"]["events"][0]["detail"] = json.dumps(report)
        v = gb.analyze(case("guard-hold-local-distant"), result, replay, CATALOG)
        self.assertIn("conditions_not_created:joint_mixed_threat_distant", v["reasons"])
        self.assertFalse(v["report"]["conditions"]["parts"]["mixed"])

    def test_role_owner_must_join_the_final_command_owner(self):
        result, replay = good().build()
        for row in replay["decisions"]:
            row["team"]["platoons"][0]["squad_owners"][0]["owner"] = OWNER + 1
        verdict = gb.analyze(case("guard-hold-local-distant"), result, replay, CATALOG)
        self.assertEqual(verdict["status"], "unsuitable")
        self.assertTrue(any("scope_or_owner_unverified" in r for r in verdict["reasons"]))

    def test_unsampled_target_command_is_unverified_not_pass_or_fail(self):
        r = good()
        r.commands[15] = [intent(2, target=entity(8))]  # tick 15 has no frame (frames every 4 ticks)
        v = r.verdict()
        self.assertEqual(v["status"], "unsuitable")
        self.assertIn("contact_legality_unverified:1", v["reasons"])
        self.assertEqual(v["failures"], [])

    def test_exact_tick_contacts_ghost_remembered_absent_and_referee_only_fail(self):
        for override in ({8: contact(8, pt(560), "armrock", "ghost")}, {8: contact(8, pt(560), "armrock", "remembered")},
                         {8: None}):
            r = good()
            r.contact_overrides[60] = override
            v = r.verdict()
            self.assertEqual(v["status"], "fail", override)
            self.assertIn("target_not_current_actor_contact@60", v["failures"])

    def test_contact_position_uncertainty_does_not_widen_planner_scope(self):
        r = good()
        observed = contact(8, pt(800), "armrock")
        observed["position_error"] = 30.0
        r.contact_overrides[60] = {8: observed}
        r.commands[60] = [intent(2, target=entity(8))]
        self.assertIn("focus_on_distant_contact@60", r.verdict()["failures"])

    def test_focus_on_a_distant_current_contact_fails(self):
        r = good()
        r.commands[60] = [intent(2, target=entity(9))]
        self.assertIn("focus_on_distant_contact@60", r.verdict()["failures"])

    def test_same_unit_revised_to_raid_is_not_graded_as_guard(self):
        r = good()
        r.commands[105] = [intent(1, destination=pt(2400), key={"id": 5, "revision": 1})]
        self.assertEqual(r.verdict()["status"], "pass")

    def test_physical_excursion_is_reported_but_never_a_command_failure(self):
        r = good()
        r.unit_positions[(1, 100)] = pt(1000)
        v = r.verdict()
        self.assertEqual(v["status"], "pass")
        self.assertGreater(v["report"]["audits"][0]["physical"]["sampled_max_excess_over_scope"], gb.BODY_ALLOWANCE)
        self.assertIn(100, v["report"]["audits"][0]["physical"]["sampled_frames_over_allowance"])

    def test_shot_cooccurrence_is_reported_with_its_limits(self):
        r = good()
        r.contact_overrides.update({t: {} for t in ()})
        for t in range(0, 121, STRIDE):
            r.contact_overrides[t] = {5: contact(5, pt(100, 60), "armflea")}
        v = r.verdict()
        co = v["report"]["audits"][0]["opportunity_shot_cooccurrence"]
        self.assertGreater(co["intervals_with_shots"] + co["intervals_without_shots"], 0)
        self.assertIn("not proof", co["note"])


class Conditions(unittest.TestCase):
    def test_a_threat_that_does_not_outrange_or_is_not_damaging_does_not_count(self):
        r = good()
        for t in range(0, 121, STRIDE):
            r.contact_overrides[t] = {8: contact(8, pt(1000 - 4 * t), "armpw")}  # 180 does not outrange the 180 guard
        self.assertIn("conditions_not_created:joint_mixed_threat_distant", r.verdict()["reasons"])
        r = good()
        for t in range(0, 121, STRIDE):
            r.contact_overrides[t] = {8: contact(8, pt(1000 - 4 * t), "armsolar")}  # an economic structure
        self.assertIn("conditions_not_created:joint_mixed_threat_distant", r.verdict()["reasons"])

    def test_a_stationary_threat_is_not_an_approach(self):
        r = good()
        for t in range(0, 121, STRIDE):
            r.contact_overrides[t] = {8: contact(8, pt(900), "armrock")}
        self.assertIn("conditions_not_created:joint_mixed_threat_distant", r.verdict()["reasons"])

    def test_the_conditions_must_hold_at_one_frame(self):
        r = good()
        for t in range(0, 121, STRIDE):  # the distant contact is visible only while the threat is gone
            r.contact_overrides[t] = {9: contact(9, pt(2800), "armwar")} if t < 60 else {9: None}
            if t < 60:
                r.contact_overrides[t][8] = None
        v = r.verdict()
        self.assertIn("conditions_not_created:joint_mixed_threat_distant", v["reasons"])
        parts = v["report"]["conditions"]["parts"]
        self.assertTrue(parts["distant"] and parts["threat"])  # each occurred, never together

    def test_mixed_ranges_must_be_simultaneous(self):
        r = Run(members={0: [1], 60: [2]})  # short then long, never together
        r.commands[105] = [intent(2, destination=pt(300))]
        self.assertIn("conditions_not_created:joint_mixed_threat_distant", r.verdict()["reasons"])

    def test_the_crowded_case_needs_three_selected_members_not_three_produced(self):
        crowded = dict(case("guard-hold-local-distant"), selected_members_required=3)
        result, replay = good().build()
        v = gb.analyze(crowded, result, replay, CATALOG)  # two selected members although three may be produced
        self.assertIn("conditions_not_created:selected_members<3", v["reasons"])
        self.assertEqual(case("guard-mirror-crowded")["selected_members_required"], 3)
        r = Run(members={0: [1, 2, 3]})
        r.units[3] = ("armpw", 180.0, pt(120, -40))
        r.owners[3] = (OWNER, EPOCH)
        r.commands[60] = [intent(1, destination=pt(250))]
        r.commands[120] = [intent(1, destination=pt(300))]
        v = r.verdict("guard-hold-local-distant")
        self.assertEqual(v["report"]["conditions"]["selected_members"], 3)

    def test_crowding_needs_actual_boundary_proximity_and_close_selected_bodies(self):
        crowded = dict(case("guard-hold-local-distant"), selected_members_required=3)
        r = good()
        r.members = {0: [1, 2, 3]}
        r.units[3] = ("armpw", 180.0, pt(120, -40))
        r.owners[3] = (OWNER, EPOCH)
        result, replay = r.build()
        self.assertIn("conditions_not_created:joint_boundary_crowding", gb.analyze(crowded, result, replay, CATALOG)["reasons"])
        for tick in range(4, 121, STRIDE):
            for uid, pos in ((1, pt(760)), (2, pt(780, 20)), (3, pt(750, -40))):
                r.unit_positions[(uid, tick)] = pos
        result, replay = r.build()
        v = gb.analyze(crowded, result, replay, CATALOG)
        self.assertTrue(v["report"]["conditions"]["joint_boundary_crowding"])
        self.assertEqual(v["status"], "pass")

    def test_no_guard_or_no_occupation_command_is_unsuitable(self):
        r = Run()
        v = r.verdict()
        self.assertIn("conditions_not_created:occupation_command", v["reasons"])
        result, replay = good().build()
        for d in replay["decisions"]:
            d["team"]["platoons"][0]["decision"]["mission"] = mission(occupy=5792.0)
        v = gb.analyze(case("guard-hold-local-distant"), result, replay, CATALOG)
        self.assertEqual((v["status"], v["reasons"]), ("unsuitable", ["no_narrow_hold_guard"]))

    def test_a_guard_at_the_wrong_site_fails(self):
        result, replay = good().build()
        for d in replay["decisions"]:
            d["team"]["platoons"][0]["decision"]["mission"]["success"]["region"]["center"] = {"x": 3000.0, "z": 3000.0}
        v = gb.analyze(case("guard-hold-local-distant"), result, replay, CATALOG)
        self.assertIn("guard_site_is_not_the_registered_forward_node", v["failures"])


class RaidControl(unittest.TestCase):
    def raid_run(self, tick):
        r = Run(threat=False)
        raid = {"id": 5, "revision": 1}
        extra = {"platoon": 8, "decision": {"mission": dict(mission("raid"), **raid), "issued": []}}
        for t in range(0, 121, 15):
            r.extra_children[t] = [extra]
        r.commands[tick] = [intent(1, destination=pt(2400), target=entity(9), pursuit=True, key=raid)]
        return r

    def test_control_with_verified_pursuit_passes_and_without_a_frame_is_unverified(self):
        r = self.raid_run(60)
        result, replay = r.build()
        for d in replay["decisions"]:
            d["team"]["platoons"] = [p for p in d["team"]["platoons"] if p["platoon"] == 8]
        control = case("raid-pursuit-control")
        self.assertEqual(gb.analyze(control, result, replay, CATALOG)["status"], "pass")
        r = self.raid_run(45)
        result, replay = r.build()
        for d in replay["decisions"]:
            d["team"]["platoons"] = [p for p in d["team"]["platoons"] if p["platoon"] == 8]
        v = gb.analyze(control, result, replay, CATALOG)
        self.assertEqual(v["status"], "unsuitable")
        self.assertIn("contact_legality_unverified", v["reasons"])

    def test_a_narrow_hold_in_the_control_is_a_failure(self):
        r = self.raid_run(60)
        result, replay = r.build()
        self.assertEqual(gb.analyze(case("raid-pursuit-control"), result, replay, CATALOG)["status"], "fail")


class Binding(unittest.TestCase):
    def test_capture_identity_and_full_rate_binding(self):
        cfg = {"name": "registered", "seed": 1197, "max_ticks": 3}
        result = {"schema_version": 1, "name": "registered", "seed": 1197, "ticks": 3}
        # ach-opening's viewer payload stringifies unsigned seed identifiers.
        replay = {"schema_version": 1, "name": "registered", "seed": "1197", "final_tick": 3,
                  "sample_stride": 1, "frames": [{"tick": t} for t in range(4)], "decisions": []}
        self.assertEqual(gb.bind_capture_outputs(cfg, result, replay), [])
        replay["decisions"] = [{"tick": 3, "side": 0, "issued": []}]
        self.assertEqual(gb.bind_capture_outputs(cfg, result, replay), [])
        for source, key, value in (("result", "name", "other"), ("result", "seed", True),
                                   ("result", "ticks", 2), ("replay", "seed", "1198"),
                                   ("replay", "seed", 1197), ("replay", "seed", "01197"),
                                   ("replay", "seed", "+1197"), ("replay", "seed", "1197.0"),
                                   ("replay", "schema_version", 2), ("replay", "sample_stride", 4),
                                   ("replay", "final_tick", 2), ("replay", "frames", [{"tick": 0}, {"tick": 3}]),
                                   ("replay", "frames", [{"tick": t} for t in (0, 1, 1, 3)]),
                                   ("replay", "decisions", [{"tick": 4, "side": 0}])):
            with self.subTest(source=source, key=key, value=value):
                a, b = copy.deepcopy(result), copy.deepcopy(replay)
                (a if source == "result" else b)[key] = value
                self.assertTrue(gb.bind_capture_outputs(cfg, a, b))
        replay["decisions"][0]["issued"] = [intent(1)]
        self.assertTrue(gb.bind_capture_outputs(cfg, result, replay))

    def test_short_only_squad_uses_actual_mixed_platoon_reach(self):
        result, replay = good().build()
        for row in replay["decisions"]:
            row["ownership"][1]["owner"] = OWNER + 1
            child = row["team"]["platoons"][0]
            child["squad_owners"].append({"squad": 13, "owner": OWNER + 1})
            report = json.loads(child["decision"]["events"][0]["detail"])
            report["squads"].append({"squad": 13, "role": "cover_left"})
            child["decision"]["events"][0]["detail"] = json.dumps(report)
            row["issued"] = [intent(1, destination=pt(700))] if row["tick"] == 60 else []
        self.assertEqual(gb.analyze(case("guard-hold-local-distant"), result, replay, CATALOG)["status"], "pass")

    def test_missing_counters_are_malformed_not_zero(self):
        for broken in ({}, {"rejected_actions": 0}, {"rejected_actions": 0, "sides": [{"side": 0}]}):
            with self.assertRaises(gb.Malformed):
                gb.analyze(case("guard-hold-local-distant"), broken, {"frames": [], "decisions": []}, CATALOG)

    def test_defects_make_the_case_unsuitable(self):
        r = good()
        r.result["rejected_actions"] = 1
        v = r.verdict()
        self.assertEqual(v["status"], "unsuitable")
        self.assertIn("defect", v["reasons"])

    def test_manifest_binding(self):
        cfg = gb.load(BUNDLE / "guard-hold-local-distant.json")
        manifest = {"resolved_config": copy.deepcopy(cfg), "executable_identity": "sha256:abc"}
        self.assertEqual(gb.bind_manifest(cfg, manifest), [])
        bad = copy.deepcopy(manifest)
        bad["resolved_config"]["name"] = "other"
        bad["resolved_config"]["plans"][0].pop()
        del bad["executable_identity"]
        problems = " | ".join(gb.bind_manifest(cfg, bad))
        for needle in ("name", "plans", "executable_identity"):
            self.assertIn(needle, problems)
        self.assertEqual(gb.bind_manifest(cfg, {}), ["manifest.json has no resolved_config"])

    def test_consumed_input_bytes_are_bound_beyond_the_plan_shape(self):
        proposal = gb.load(gb.MANIFEST)
        entry = proposal["cases"][0]
        with tempfile.TemporaryDirectory() as tmp:
            run = Path(tmp)
            (run / "inputs").mkdir()
            files = {"scenario.json": BUNDLE / entry["file"], "inputs/catalog.json": gb.CATALOG,
                     "inputs/wind-contract.json": gb.WIND,
                     "inputs/map.json": (BUNDLE / gb.case_map_name(entry)).resolve()}
            for name, source in files.items():
                (run / name).write_bytes(source.read_bytes())
            self.assertEqual(gb.bind_capture_inputs(entry, run), [])
            cfg = json.loads((run / "scenario.json").read_text())
            cfg["plans"][0][0]["position"]["x"] += 1
            (run / "scenario.json").write_text(json.dumps(cfg))
            self.assertEqual(gb.bind_capture_inputs(entry, run), ["scenario.json: consumed bytes differ or are missing"])

    def test_only_a_pass_has_a_qualification_compatible_exit_code(self):
        self.assertEqual(gb.STATUS_EXIT, {"pass": 0, "fail": 1, "unsuitable": 3, "malformed": 4})


if __name__ == "__main__":
    unittest.main()
