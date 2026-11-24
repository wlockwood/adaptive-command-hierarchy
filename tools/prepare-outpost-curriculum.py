#!/usr/bin/env python3
"""ACH-1052 extractor-outpost construction curriculum SPECIFICATION.

Writes a machine-readable manifest and a README. It writes no scenario, no map
and no catalog, and runs no simulator. Nothing it emits is natively runnable:
ACH has no builder Build command, construction-job identity or project
evidence yet (see the manifest's `mechanics.missing` and `bridge`). Every number
that comes from a unit comes from the pinned catalog; every placement, snapping,
reservation and income rule is replicated from the MiniBAR source it cites.

    python tools/prepare-outpost-curriculum.py [--out DIR] [--check]
"""
from __future__ import annotations

import argparse
import copy
import hashlib
import json
import math
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
OUT_DEFAULT = ROOT / "examples/bar-outpost-curriculum"
CATALOG = ROOT / "examples/bar-terrain-battles/inputs/catalog.json"
CATALOG_SHA256 = "14664bd25044f2df2f2fe51dc7efa8b3a931f4cf6da91cd599a2fa42f800b2cf"
PREBUILT_DIAGNOSTICS = {
    "examples/bar-terrain-battles/train/mex-outpost-defend-a.json": "389f86147518867e34249020470469dd486f73968c2b7b9aa8ee502c1c189046",
    "examples/bar-terrain-battles/development/mex-outpost-defend-b.json": "b140a0193139fc70c47b504f03edd5e0631650ae6319325e398fefb404efd1ce",
    "examples/bar-terrain-battles/inputs/mex-outpost-defend-a.map_source.json": "e7b1fc50d19286126830d645cc167df7ade029dc0321cdd75bcbd0feeed2cfa4",
    "examples/bar-terrain-battles/inputs/mex-outpost-defend-b.map_source.json": "08d0d7e6b2ef493487557beadc0c68ab220e0775057cffe646f28aacd72f101e",
}
SCHEMA_VERSION = 1
HZ = 30
MAP = {"width": 4096, "depth": 2048, "cell": 64, "build_grid": 16, "terrain": "flat unless a case names a feature"}
BUILDER = "armck"
MENU = ("armsolar", "armmex", "armlab", "armrad", "armllt", "armbeamer", "armhlt")
FACT_UNITS = (BUILDER, "armmex", "armsolar", "armrad", "armllt", "armbeamer", "armhlt", "armlab",
              "armpw", "armflash", "armart", "armwar", "armrock")
START = (512, 1024)
SEED_SPAN = (880000, 889999)  # every seed below must stay inside, and clear of examples/


def read(path):
    return json.loads(Path(path).read_text(encoding="utf-8"))


def sha(path):
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


# --- native rules replicated from MiniBAR (source pointers in the manifest) -------------------


def snap_coord(coord, footprint_cells):
    """placement.rs snap_build_coord: odd footprints centre on k*16+8, even on k*16."""
    if footprint_cells % 2 == 1:
        return math.floor(coord / 16) * 16 + 8
    return math.floor((coord + 8) / 16) * 16


def eligible(nodes, site, extract_range):
    """Nodes whose distance to the SNAPPED site is within range, in authored order."""
    return [n for n in nodes if (n["x"] - site[0]) ** 2 + (n["z"] - site[1]) ** 2 <= extract_range ** 2]


def reservation_and_income(nodes, snapped_site, extract_range):
    """First eligible node is reserved (placement.rs); income uses the MAX eligible yield (map.rs)."""
    inside = eligible(nodes, snapped_site, extract_range)
    if not inside:
        return None, None, 0.0
    best = max(inside, key=lambda n: n["nominal_metal_per_second"])
    return inside[0]["id"], best["id"], best["nominal_metal_per_second"]


def rect(center, footprint_cells, cell=16):
    half = footprint_cells * cell / 2
    return (center[0] - half, center[1] - half, center[0] + half, center[1] + half)


def overlaps(a, b):
    return a[0] < b[2] and b[0] < a[2] and a[1] < b[3] and b[1] < a[3]


def lower_bound_ticks(distance, facts, definition):
    """Straight-line travel plus nominal build time; both are lower bounds, not predictions."""
    builder = facts[BUILDER]
    reach = builder["build_distance"] + max(facts[definition]["footprint"]) * 8
    travel = max(0.0, distance - reach) / builder["max_speed"]
    return math.ceil(HZ * (travel + facts[definition]["build_time"] / builder["build_speed"]))


def mirror_point(point):
    return (MAP["width"] - point[0], point[1])


# --- catalog facts ---------------------------------------------------------------------------


def load_catalog():
    if sha(CATALOG) != CATALOG_SHA256:
        raise ValueError("pinned catalog changed: examples/bar-terrain-battles/inputs/catalog.json")
    catalog = read(CATALOG)
    units = catalog["unit_catalog"]
    for name in FACT_UNITS:
        if name not in units:
            raise ValueError(f"catalog lacks {name}")
    missing = [name for name in MENU if name not in units[BUILDER]["build_options"]]
    if missing:
        raise ValueError(f"constructor menu lacks {missing}")
    return catalog


def unit_facts(catalog):
    facts = {}
    for name in FACT_UNITS:
        u = catalog["unit_catalog"][name]
        sim = u["simulation"]
        facts[name] = {
            "metal_cost": u["metal_cost"], "energy_cost": u["energy_cost"], "build_time": u["build_time"],
            "footprint": u["footprint"], "movement_class": u.get("movement_class"),
            "max_speed": sim.get("max_speed"), "radius": sim.get("radius"),
            "build_speed": u.get("build_speed", 0.0), "build_distance": u.get("build_distance", 0.0),
            "extracts_metal": u.get("extracts_metal", 0.0), "extract_range": u.get("extract_range", 0.0),
            "energy_make": u.get("energy_make", 0.0), "energy_upkeep": u.get("energy_upkeep", 0.0),
            "weapon_ranges": [w.get("range") for w in sim.get("weapons", [])],
        }
    return facts


# --- the twelve capability pairs ---------------------------------------------------------------


def node(node_id, x, z, metal_per_second):
    return {"id": node_id, "x": x, "z": z, "nominal_metal_per_second": metal_per_second}


def pairs():
    """Authored contract pairs. Coordinates are for mirror 'a'; mirror 'b' maps x to width - x."""
    full = {"metal": 300, "energy": 2000}
    return [
        dict(index=1, id="isolated-legal-node", batch="establish_income", horizon_ticks=4500, budget=full,
             nodes=[node("n1", 1536, 1024, 2.0)], arms=["build_teacher", "no_build_control"],
             teacher_site=(1536, 1024), features=[], own_structures=[],
             distinction="Complete, first income before the deadline, constructor survives; the no-build arm generates zero metal.",
             expects=dict(completes_before_horizon=True, reserved_node="n1", income_node="n1", rejection=None)),
        dict(index=2, id="near-low-versus-far-rich", batch="site_and_approach", horizon_ticks=6000, budget=full,
             nodes=[node("near", 1088, 1024, 1.0), node("far", 2816, 1024, 3.0)],
             arms=["build_near", "build_far", "no_build_control"],
             teacher_site={"build_near": (1088, 1024), "build_far": (2816, 1024)}, features=[], own_structures=[],
             distinction="Compare travel, completion and income through one identical horizon; chosen-node distance alone is not the metric.",
             expects=dict(completes_before_horizon=True, reserved_node={"build_near": "near", "build_far": "far"},
                          income_node={"build_near": "near", "build_far": "far"}, rejection=None)),
        dict(index=3, id="path-blocked-for-constructor-clearance", batch="site_and_approach", horizon_ticks=3600, budget=full,
             nodes=[node("beyond", 2304, 1024, 2.0)], arms=["build_teacher_attempt", "no_build_control"],
             teacher_site=(2304, 1024),
             features=[dict(kind="wall_with_gap", x=1536, thickness=64, gap_width=24, gap_center_z=1024)],
             own_structures=[],
             distinction="The gap is narrower than the constructor's body; report an explicit blocker and a bounded finish, never an invented waypoint.",
             expects=dict(completes_before_horizon=False, reserved_node=None, income_node=None, rejection="route_blocked")),
        dict(index=4, id="site-occupied-by-own-structure", batch="site_and_approach", horizon_ticks=1800, budget=full,
             nodes=[node("n1", 1536, 1024, 2.0)], arms=["build_teacher_attempt", "no_build_control"],
             teacher_site=(1536, 1024), features=[],
             own_structures=[dict(definition="armsolar", x=1544, z=1032)],
             distinction="Reject cleanly at issue time; never double-reserve a node or spend twice.",
             expects=dict(completes_before_horizon=False, reserved_node=None, income_node=None, rejection="placement_rejected")),
        dict(index=5, id="overlapping-nodes-reserved-first-versus-income-max", batch="build_order", horizon_ticks=4500, budget=full,
             nodes=[node("first", 1536, 1024, 1.0), node("second", 1664, 1024, 3.0)],
             arms=["build_teacher_at_second", "build_second_extractor_at_first_expect_rejection", "no_build_control"],
             teacher_site={"build_teacher_at_second": (1664, 1024),
                           "build_second_extractor_at_first_expect_rejection": (1536, 1024)},
             features=[], own_structures=[],
             distinction="Native reserves the FIRST eligible node in authored order but income takes the MAXIMUM eligible yield; neighbours do not stack and the reserved node differs from the income-dominant one.",
             expects=dict(completes_before_horizon=True,
                          reserved_node={"build_teacher_at_second": "first", "build_second_extractor_at_first_expect_rejection": None},
                          income_node={"build_teacher_at_second": "second", "build_second_extractor_at_first_expect_rejection": None},
                          rejection={"build_teacher_at_second": None, "build_second_extractor_at_first_expect_rejection": "node_already_reserved"})),
        dict(index=6, id="snapping-changes-metal-legality", batch="site_and_approach", horizon_ticks=6000, budget=full,
             nodes=[node("edge", 1546, 1024, 2.0)],
             arms=["build_at_marker_edge_expect_rejection", "build_at_legal_snapped_site", "no_build_control"],
             teacher_site={"build_at_marker_edge_expect_rejection": (2044, 1024), "build_at_legal_snapped_site": (2032, 1024)},
             features=[], own_structures=[],
             distinction="A marker within range is not a legal site: the requested point is 498 from the node (in range) but its 16-unit snap lands 502 away (out of range). The residues are chosen so both mirrors snap away from the node; snapping is not mirror-symmetric on ties.",
             expects=dict(completes_before_horizon=True, reserved_node={"build_at_marker_edge_expect_rejection": None, "build_at_legal_snapped_site": "edge"},
                          income_node={"build_at_marker_edge_expect_rejection": None, "build_at_legal_snapped_site": "edge"},
                          rejection={"build_at_marker_edge_expect_rejection": "insufficient_metal", "build_at_legal_snapped_site": None})),
        dict(index=7, id="metal-authorization-below-cost", batch="establish_income", horizon_ticks=1800, budget={"metal": 40, "energy": 2000},
             nodes=[node("n1", 1536, 1024, 2.0)], arms=["build_teacher_attempt", "no_build_control"],
             teacher_site=(1536, 1024), features=[], own_structures=[],
             distinction="No Build and no reservation leak when authorized metal is below the mex cost.",
             expects=dict(completes_before_horizon=False, reserved_node=None, income_node=None, rejection="insufficient_authorization")),
        dict(index=8, id="energy-starved-construction", batch="establish_income", horizon_ticks=1800, budget={"metal": 300, "energy": 100},
             nodes=[node("n1", 1536, 1024, 2.0)], arms=["build_teacher", "no_build_control"],
             teacher_site=(1536, 1024), features=[], own_structures=[],
             distinction="Energy, not metal, gates completion: the frame stalls or is unfinished at the horizon, with no survival or income credit.",
             expects=dict(completes_before_horizon=False, reserved_node="n1", income_node=None, rejection=None)),
        dict(index=9, id="lost-acknowledgment", batch="establish_income", horizon_ticks=4500, budget=full,
             nodes=[node("n1", 1536, 1024, 2.0)], arms=["build_teacher_with_dropped_ack", "no_build_control"],
             teacher_site=(1536, 1024), features=[], own_structures=[], episode_kind="protocol_qualification",
             requires_fault_injection="drop the acknowledgment of the first Build once",
             distinction="Unknown execution is not a free retry: correlate the project once, keep the reservation until evidence, never build twice.",
             expects=dict(completes_before_horizon=True, reserved_node="n1", income_node="n1", rejection=None)),
        dict(index=10, id="cancel-after-partial-progress", batch="adapt_or_abandon", horizon_ticks=4500, budget=full,
             nodes=[node("n1", 1536, 1024, 2.0)], arms=["build_then_cancel_at_half", "no_build_control"],
             teacher_site=(1536, 1024), features=[], own_structures=[], cancel_at_progress=0.5,
             distinction="Spend already made stays charged as sunk cost; only the unspent authorization is released after confirmed cancellation; no profitable cancel loop.",
             expects=dict(completes_before_horizon=False, reserved_node="n1", income_node=None, rejection=None)),
        dict(index=11, id="builder-killed-mid-build", batch="defend_and_reinforce", horizon_ticks=4500, budget=full,
             nodes=[node("n1", 1536, 1024, 2.0)], arms=["build_teacher_under_pressure", "no_build_control"],
             teacher_site=(1536, 1024), features=[], own_structures=[],
             scripted_attacker=dict(definition="armpw", count=2, approach="from the east", timing="reaches the builder about 300 ticks after placement"),
             distinction="Constructor loss, any orphan frame and the spend remain visible; no first-income credit.",
             expects=dict(completes_before_horizon=False, reserved_node="n1", income_node=None, rejection=None)),
        dict(index=12, id="completed-then-raided", batch="defend_and_reinforce", horizon_ticks=6000, budget=full,
             nodes=[node("n1", 1536, 1024, 2.0)], arms=["build_then_defend", "no_build_control"],
             teacher_site=(1536, 1024), features=[],
             own_structures=[dict(definition="armrad", x=1600, z=1104)],
             scripted_attacker=dict(definition="armpw", count=4, approach="from the east", timing="begins 600 ticks after the extractor activates"),
             distinction="The exact extractor is the protected asset; its productive interval ends on its loss and the survival of the nearby radar never substitutes.",
             expects=dict(completes_before_horizon=True, reserved_node="n1", income_node="n1", rejection=None)),
    ]


def as_point(value):
    return value if isinstance(value, tuple) else tuple(value)


def case_rows(facts):
    rows = []
    for pair in pairs():
        for mirror in ("a", "b"):
            flip = mirror == "b"
            fx = (lambda p: mirror_point(p)) if flip else (lambda p: tuple(p))
            sites = pair["teacher_site"]
            sites = {a: fx(p) for a, p in sites.items()} if isinstance(sites, dict) else {a: fx(sites) for a in pair["arms"] if a != "no_build_control"}
            row = {
                "id": f"{pair['id']}-{mirror}", "pair": pair["index"], "mirror": mirror, "batch": pair["batch"],
                "split": "development", "layout_family": "open-flat", "seed": 882000 + pair["index"],
                "episode_kind": pair.get("episode_kind", "native_scenario"),
                "native_runnable": False,
                "constructor": {"definition": BUILDER, "start": fx(START), "side": 0},
                "nodes": [dict(n, x=fx((n["x"], n["z"]))[0]) for n in pair["nodes"]],
                "features": [dict(f, x=(MAP["width"] - f["x"]) if flip else f["x"]) for f in pair["features"]],
                "own_structures": [dict(s, x=fx((s["x"], s["z"]))[0]) for s in pair["own_structures"]],
                "scripted_attacker": pair.get("scripted_attacker"),
                "initial_storage": copy.deepcopy(pair["budget"]), "base_income": {"metal": 0, "energy": 0},
                "horizon_ticks": pair["horizon_ticks"],
                "requested_sites": {a: {"x": p[0], "z": p[1]} for a, p in sites.items()},
                "arms": [{"id": a, "role": role_of(a)} for a in pair["arms"]],
                "distinction": pair["distinction"], "declared_expectations": copy.deepcopy(pair["expects"]),
            }
            if "requires_fault_injection" in pair:
                row["requires_fault_injection"] = pair["requires_fault_injection"]
            if "cancel_at_progress" in pair:
                row["cancel_at_progress"] = pair["cancel_at_progress"]
            rows.append(row)
    return rows


def role_of(arm):
    if arm == "no_build_control":
        return "matched_no_build_control"
    if "expect_rejection" in arm or arm.endswith("_attempt"):
        return "negative_example"
    return "teacher"


# --- training families, splits and seeds ---------------------------------------------------------

BATCHES = [
    ("site_and_approach", "Which site, and by which approach",
     "Nearby low-yield, distant rich, exposed and defensible sites; safe road versus a threatened choke; legal scout information.",
     ["builder arrival and survival", "route time and risk", "actual harvest potential", "inaccessible or occupied sites rejected"],
     ["recommending an unreachable or occupied site", "arrival counted as success without a completed extractor"]),
    ("establish_income", "Build the extractor and reach first income",
     "A constructor builds an extractor at a legal site, optionally funding prerequisite energy under a constrained shared budget.",
     ["native acknowledgment and placement", "completion tick and first-income tick", "metal generated, separate from overflow", "energy stalls", "builder opportunity cost"],
     ["pre-spawned extractor credit", "bank balance used as income", "income before completion"]),
    ("build_order", "Mex-first versus defense-first versus radar-first versus delayed or no build",
     "Matched pressure; candidate facings and spacing for defenses, with supported firing lanes and escape access.",
     ["committed and spent metal and energy (separate)", "income integral", "supported firing lanes", "escape access", "friendly blockage and area-damage exposure"],
     ["one universal turret recipe", "overdefending a low-value site", "repeated build and cancel loops"]),
    ("defend_and_reinforce", "Defend and reinforce under rising pressure",
     "Raider, recon, artillery and flanking attacks at 10 to 40 mobile units, different approach lanes and timings, with builder protection.",
     ["extractor productive uptime and denied income", "builder and support losses", "defender losses", "fire participation and response time"],
     ["hidden attacker knowledge", "losing the constructor after it reaches a waypoint", "unprotected constructor counted as armed support"]),
    ("adapt_or_abandon", "Adapt or abandon an untenable site",
     "Threat grows, a flank becomes known, the budget or energy stalls, or the site becomes untenable.",
     ["resource value preserved versus continued investment", "withdrawal to actual armed support", "sunk cost kept charged"],
     ["free repair or cancel refunds", "abandonment relabelled as success"]),
    ("transfer", "Transfer to unseen layouts, yields, mixes and timings",
     "Whole terrain and site families, resource levels, force mixtures and attack timings reserved independently.",
     ["every metric above, on held-out families only", "flat and large-force controls preserved"],
     ["tuning on held-out cases", "collapsing the separate metrics into one score"]),
]
LEARNING_PER_BATCH, DEVELOPMENT_PER_BATCH, HELD_OUT_PER_BATCH = 64, 16, 16
LAYOUTS = {"learning": ["open-flat", "ridge-shelf"], "development": ["open-flat", "ridge-shelf"], "held_out": ["choke-approach", "cliff-ring"]}
ATTACK_ONSET_TICKS = {"learning": [600, 1800], "development": [600, 1800], "held_out": [2400, 3600]}


def seed_range(base, batch_index, count):
    first = base + 100 * batch_index + 1
    return [first, first + count - 1]


def training_families():
    families = []
    for i, (batch_id, title, decision, metrics, gates) in enumerate(BATCHES, start=1):
        families.append({
            "id": batch_id, "title": title, "decision": decision, "native_runnable": False,
            "phase": "after_capability_smoke_and_bridge", "metrics": metrics, "failure_gates": gates,
            "parameters": {
                "site_yield_nominal_metal_per_second": [0.5, 4.0], "route_length": [400, 2800],
                "initial_metal": [100, 600], "initial_energy": [300, 4000],
                "pressure_mobile_units": [0, 40] if batch_id in ("defend_and_reinforce", "adapt_or_abandon", "build_order", "transfer") else [0, 0],
                "attack_direction": "seeded among the open approach lanes of the layout",
                "composition": "seeded raider, recon, artillery and flanking mixes from the ACH-1059 faction pools",
                "mex_overlap_cases": batch_id == "site_and_approach",
            },
            "layout_families": copy.deepcopy(LAYOUTS), "attack_onset_ticks": copy.deepcopy(ATTACK_ONSET_TICKS),
            "seeds": {
                "learning": seed_range(884000, i, LEARNING_PER_BATCH),
                "development": seed_range(885000, i, DEVELOPMENT_PER_BATCH),
                "held_out": seed_range(886000, i, HELD_OUT_PER_BATCH),
            },
        })
    return families


# --- mechanics statements -----------------------------------------------------------------------

MECHANICS_VERIFIED = [
    ("strategy.build_validation", "A Build action is rejected at the strategy boundary unless the builder is owned and capable, the position and definition are valid, the builder's menu contains the definition, and a static placement check passes against the CURRENT world occupancy (not the builder's range).", "minibar/src/strategy.rs validate_action (Build); minibar/src/world.rs placement_rejection"),
    ("strategy.rejection_leak", "That static check runs against authoritative occupancy, so a rejection can reveal a hidden enemy structure; the actor-side contract must redact or avoid it.", "minibar/src/world.rs placement_rejection / preview_build"),
    ("world.issue_build", "issue_build creates a project and a travelling builder task without validating placement; the project has no nanoframe entity until the builder arrives.", "minibar/src/world.rs issue_build_internal"),
    ("world.late_placement", "Placement is validated again only when the builder is within build_distance plus a footprint reach. A rejection emits a PlacementRejected event, leaves the builder in WaitingForSite, and is retried on every world step with no terminal state or timeout.", "minibar/src/world.rs advance_builders, place_ready_projects, place_project"),
    ("world.execution_swallows", "The action executor calls issue_build and discards its result, so execution-time errors after a passing validation are silent.", "minibar/src/world.rs StrategyAction::Build arm of the action executor"),
    ("construction.rate", "Progress per second is build_power / build_time, scaled by the resource allocation fraction; the nominal minimum build time is therefore build_time / constructor build_speed.", "minibar/src/construction.rs (progress per second computation)"),
    ("cancel.project", "cancel_project charges the spent value to sunk_cost, removes the nanoframe and its occupancy, drops the builder tasks and counts projects_cancelled. There is no refund.", "minibar/src/world.rs cancel_project"),
    ("cancel.gap", "Cancel::Orders removes the builder's task without cancelling its project, and Cancel::Project addresses a project through the NANOFRAME entity, so a project that has not been placed (entity None) cannot be cancelled through the strategy interface.", "minibar/src/world.rs action executor Cancel arms; project_for_entity"),
    ("destroy.frame", "Destroying a nanoframe charges its spent value to sunk_cost and counts projects_destroyed; unfinished frames earn no wreck value. Destroying a builder removes only its task, so a partly built frame can remain.", "minibar/src/world.rs destroy_entity_after_witness_capture"),
    ("placement.snap", "Even footprints snap to multiples of 16, odd footprints to 16k+8. The armmex footprint is 4x4.", "minibar/src/placement.rs snap_build_coord"),
    ("placement.metal", "Placement rejects a site whose metal yield is below 0.001, and reserves the FIRST authored metal node within extract_range of the snapped site, rejecting a node already reserved by another occupant.", "minibar/src/placement.rs validate_placement"),
    ("income.formula", "Metal income per active, enabled, powered extractor is extracts_metal x metal_yield_at(site, extract_range); metal_yield_at is the MAXIMUM of the raw field and the best eligible node, never a sum; separate extractors sum.", "minibar/src/map.rs metal_yield_at; minibar/src/world.rs refresh_team_economies"),
    ("energy.income", "Energy income adds energy_make plus any negative energy_upkeep (a producer), per second.", "minibar/src/world.rs refresh_team_economies"),
    ("ach.commands", "ACH's command translation issues only Move, Attack, Cancel, SetFireTarget and factory-queue operations. There is no Build, Assist, Repair or Reclaim path.", "crates/ach-minibar/src/commands.rs"),
]

MECHANICS_MISSING = [
    ("owned_builder_capability", "Owned-only placement and capability facts for a constructor (build distance, extraction rate and radius, footprint) in the actor profile."),
    ("builder_lease", "A builder owner or lease so the constructor is never a combat platoon member or counted as armed support."),
    ("build_cancel_commands", "CoreCommand variants and native mappings for Build and project cancellation, including cancelling an unplaced project."),
    ("construction_job", "A construction job identity with its own revision, correlating builder, accepted proposal, native project, nanoframe and completed entity."),
    ("project_evidence", "Retention of ProjectOrdered, ProjectPlaced, PlacementRejected, completion and activation events across delayed polls, finalized at episode end."),
    ("ledger", "Budget reservation, cumulative spend and sunk-cost accounting for construction (the ledger today serves factory jobs)."),
    ("per_extractor_income", "Per-extractor income attribution; team generation totals cannot attribute income to a new extractor."),
    ("protected_asset_handoff", "Handing the exact completed extractor to a Defend mission; an unfinished frame cannot be the active stationary protected target."),
    ("preview_disclosure", "A qualified disclosure contract for placement preview, so a rejection cannot reveal hidden structures."),
    ("late_placement_timeout", "A timeout or terminal state for a builder stuck in WaitingForSite after a late placement rejection."),
]

FORBIDDEN = [
    "pre-spawned extractor or prebuilt defense credited as construction",
    "bank balance or stored resources used as harvested income",
    "converting generated metal into energy at an invented fixed rate",
    "rewarding repeated build and cancel loops",
    "overdefending a low-value site",
    "invisible attacker knowledge or any referee state in actor inputs",
    "treating the constructor as armed support",
    "losing the constructor after reaching a waypoint counted as success",
    "calling extract_range 500 a source-declared BAR value (it is a MiniBAR fallback)",
    "free refunds or free repair on cancel",
]

METRIC_COMPONENTS = [
    "metal_spent", "energy_spent", "metal_generated_attributable_to_the_extractor", "metal_overflow",
    "income_integral", "first_income_tick", "productive_uptime_ticks", "constructor_loss", "constructor_opportunity_cost_seconds",
    "support_and_static_losses", "defender_losses", "resource_stall_ticks", "elapsed_ticks", "command_churn",
]

ACCEPTANCE = [
    "Every row stays native_runnable false until a construction runner exists; a manifest row is not a scenario.",
    "The capability smoke runs development rows only, with no retries and no learning; its runs teach no policy.",
    "Each contract pair has a matched no-build control; the no-build arm generates zero attributable metal.",
    "Seeds and layout families are disjoint across splits and unused elsewhere under examples/.",
    "Metal and energy are reported separately everywhere; any scalar reward needs a documented tradeoff and the scorecard keeps every component.",
    "Unknown or unmeasured behavior is reported as unknown, never inferred from team totals.",
    "Held-out layout families and attack-onset windows are not tuned on.",
]


# --- assembly and validation -------------------------------------------------------------------


def build_manifest(catalog):
    facts = unit_facts(catalog)
    extract_range = facts["armmex"]["extract_range"]
    builder = facts[BUILDER]
    extracts = facts["armmex"]["extracts_metal"]
    rows = case_rows(facts)
    for row in rows:
        for n in row["nodes"]:
            n["yield_value"] = n["nominal_metal_per_second"] / extracts
    derived = {d: {"nominal_build_seconds_with_one_constructor": facts[d]["build_time"] / builder["build_speed"],
                   "nominal_resource_draw_per_second_at_full_rate": {
                       "metal": facts[d]["metal_cost"] / (facts[d]["build_time"] / builder["build_speed"]),
                       "energy": facts[d]["energy_cost"] / (facts[d]["build_time"] / builder["build_speed"])}}
               for d in MENU}
    here = Path(__file__).resolve()
    return {
        "schema_version": SCHEMA_VERSION, "task": "ACH-1052",
        "status": "SPECIFICATION ONLY. NOT NATIVE-RUNNABLE. No scenario, map, training or learned policy exists for this curriculum.",
        "native_runnable": False, "generator": "tools/prepare-outpost-curriculum.py", "generator_sha256": sha(here),
        "provenance": {
            "catalog": {"path": str(CATALOG.relative_to(ROOT)).replace("\\", "/"), "sha256": CATALOG_SHA256},
            "definitions": facts, "constructor": BUILDER, "menu": list(MENU),
            "derived": derived,
            "derived_note": "nominal minimum seconds = build_time / constructor build_speed (construction.rs); travel, resource stalls and placement add to it. Draw rates are cost divided by that time at an unconstrained rate.",
            "extract_range": {"value": extract_range, "provenance": "MiniBAR scripts/prepare_from_replays.py fallback; armmex.lua declares no extractrange, so 500 is not a proven BAR or Recoil radius"},
            "node_yield_convention": "authored nominal metal per second; yield_value = nominal / armmex.extracts_metal, as in the ACH-1049 outpost fixtures",
            "prebuilt_defense_diagnostics_not_construction": PREBUILT_DIAGNOSTICS,
            "prebuilt_note": "These existing fixtures pre-spawn extractors and defenses. They are Defend diagnostics and say nothing about construction.",
        },
        "map": MAP, "mechanics": {
            "verified": [{"id": i, "statement": s, "source": src, "verified_by": "source reading 2026-10-25, not execution"} for i, s, src in MECHANICS_VERIFIED],
            "missing": [{"id": i, "statement": s} for i, s in MECHANICS_MISSING],
        },
        "bridge": {"available": False, "contract_reference": "agent-board/completed/2026-10.md#ach-1087 (OutpostJob) and agent-board/completed/2026-10.md#ach-1052",
                   "minimal_vertical_slice": "one owned constructor builds one extractor at one selected legal site, records first real income, then hands that exact extractor to an armed Defend force until a fixed horizon"},
        "batches": [{"id": b, "title": t, "decision": d, "metrics": m, "failure_gates": g, "native_runnable": False} for b, t, d, m, g in BATCHES],
        "metric_components": METRIC_COMPONENTS, "scalar_reward": None,
        "scalar_reward_note": "None declared. A scalar needs an explicit documented tradeoff; separate metal and energy components are always retained.",
        "forbidden": FORBIDDEN,
        "capability_smoke": {
            "purpose": "Qualify construction, placement, reservation, income and failure accounting. Teaches no policy.",
            "split": "development", "seeds": [882001, 882012], "pairs": 12, "mirrors": ["a", "b"],
            "episodes": sum(len(r["arms"]) for r in rows), "retries": 0,
            "arm_rule": "each pair has a matched no-build control; teacher and negative arms are scripted, not learned",
            "cases": rows,
        },
        "reserved_regression": {"learning_seeds": [881001, 881012], "held_out_seeds": [883001, 883012],
                                "note": "Reserved for re-running the 12 contract pairs after any construction training; unused now."},
        "training_families": training_families(),
        "splits": {"layout_families": copy.deepcopy(LAYOUTS), "attack_onset_ticks": copy.deepcopy(ATTACK_ONSET_TICKS),
                   "held_out_rule": "Whole layout families and attack-onset windows are held out, not just seeds on identical maps.",
                   "per_batch_counts": {"learning": LEARNING_PER_BATCH, "development": DEVELOPMENT_PER_BATCH, "held_out": HELD_OUT_PER_BATCH}},
        "budget_caps": {"max_ticks_per_episode": 9000, "max_initial_metal": 2000, "max_initial_energy": 20000,
                        "capability_smoke_native_calls": sum(len(r["arms"]) for r in rows), "training_native_calls": 0,
                        "note": "No training is authorized. A construction capability smoke is a separate later frozen native plan."},
        "acceptance_declared_before_execution": ACCEPTANCE,
        "known_unknowns": [
            "whether the native engine accepts every authored site as written (nothing here was executed)",
            "BAR economic and extraction-radius parity beyond the MiniBAR fallback",
            "wall time per native call",
        ],
    }


def example_seeds():
    seeds = set()
    for path in (ROOT / "examples").rglob("*.json"):
        if OUT_DEFAULT in path.parents:
            continue
        try:
            data = json.loads(path.read_text(encoding="utf-8"))
        except (OSError, ValueError):
            continue
        stack = [data]
        while stack:
            item = stack.pop()
            if isinstance(item, dict):
                for key, value in item.items():
                    if key in ("seed", "seeds", "development_seeds"):
                        for v in value if isinstance(value, list) else [value]:
                            if isinstance(v, int) and not isinstance(v, bool):
                                seeds.add(v)
                    if isinstance(value, (dict, list)):
                        stack.append(value)
            elif isinstance(item, list):
                stack.extend(item)
    return seeds


def validate_manifest(manifest, catalog, used_seeds=None):
    """Raise ValueError on any violated invariant. Pure; used by the generator and the tests."""
    facts = unit_facts(catalog)
    extract_range = facts["armmex"]["extract_range"]
    if manifest["native_runnable"] is not False:
        raise ValueError("manifest must not claim native-runnable")
    stack = [manifest]
    while stack:
        item = stack.pop()
        if isinstance(item, dict):
            if item.get("native_runnable") not in (None, False):
                raise ValueError("a row claims native-runnable")
            stack.extend(v for v in item.values() if isinstance(v, (dict, list)))
        elif isinstance(item, list):
            stack.extend(v for v in item if isinstance(v, (dict, list)))
    # seeds: disjoint across splits, inside the span, clear of examples/
    allocations = []
    smoke = manifest["capability_smoke"]["seeds"]
    allocations.append(("smoke", range(smoke[0], smoke[1] + 1)))
    reg = manifest["reserved_regression"]
    allocations.append(("reg-learning", range(reg["learning_seeds"][0], reg["learning_seeds"][1] + 1)))
    allocations.append(("reg-held-out", range(reg["held_out_seeds"][0], reg["held_out_seeds"][1] + 1)))
    for fam in manifest["training_families"]:
        for split, (lo, hi) in fam["seeds"].items():
            allocations.append((f"{fam['id']}-{split}", range(lo, hi + 1)))
    seen = {}
    for name, rng in allocations:
        for s in rng:
            if not SEED_SPAN[0] <= s <= SEED_SPAN[1]:
                raise ValueError(f"seed {s} outside the reserved span")
            if s in seen:
                raise ValueError(f"seed {s} allocated twice: {seen[s]} and {name}")
            seen[s] = name
    clash = sorted(set(seen) & (used_seeds if used_seeds is not None else example_seeds()))
    if clash:
        raise ValueError(f"seeds already used under examples/: {clash[:5]}")
    for fam in manifest["training_families"]:
        if set(fam["layout_families"]["held_out"]) & (set(fam["layout_families"]["learning"]) | set(fam["layout_families"]["development"])):
            raise ValueError("a held-out layout family is also trained or developed on")
        lo, hi = fam["attack_onset_ticks"]["learning"]
        h_lo, h_hi = fam["attack_onset_ticks"]["held_out"]
        if not (h_lo > hi or h_hi < lo):
            raise ValueError("held-out attack-onset window overlaps the learning window")
    # per-case geometry and contract invariants
    cost = facts["armmex"]
    builder = facts[BUILDER]
    by_pair = {}
    for row in manifest["capability_smoke"]["cases"]:
        by_pair.setdefault(row["pair"], []).append(row)
        if row["split"] != "development" or row["layout_family"] != "open-flat":
            raise ValueError("capability smoke is development open-flat only")
        if any(a["role"] == "matched_no_build_control" for a in row["arms"]) is False:
            raise ValueError(f"{row['id']} lacks a no-build control")
        if row["base_income"] != {"metal": 0, "energy": 0}:
            raise ValueError("capability smoke must start with zero base income")
        for key in ("x", "z"):
            if not 0 <= row["constructor"]["start"][0 if key == "x" else 1] <= MAP["width" if key == "x" else "depth"]:
                raise ValueError("constructor outside the map")
        for n in row["nodes"]:
            if abs(n["yield_value"] * facts["armmex"]["extracts_metal"] - n["nominal_metal_per_second"]) > 1e-9:
                raise ValueError("node yield_value inconsistent with its nominal metal per second")
            if not (0 <= n["x"] <= MAP["width"] and 0 <= n["z"] <= MAP["depth"]):
                raise ValueError("node outside the map")
        horizon = row["horizon_ticks"]
        if horizon > manifest["budget_caps"]["max_ticks_per_episode"]:
            raise ValueError("horizon exceeds the cap")
        for arm in row["arms"]:
            site = row["requested_sites"].get(arm["id"])
            exp = row["declared_expectations"]
            pick = lambda value: value.get(arm["id"]) if isinstance(value, dict) else value
            if site is None:
                continue
            snapped = (snap_coord(site["x"], cost["footprint"][0]), snap_coord(site["z"], cost["footprint"][1]))
            reserved, income, yield_rate = reservation_and_income(row["nodes"], snapped, extract_range)
            if arm["role"] == "teacher" and pick(exp["reserved_node"]) is not None and reserved != pick(exp["reserved_node"]):
                raise ValueError(f"{row['id']}/{arm['id']}: reserved node {reserved} != declared {pick(exp['reserved_node'])}")
            if arm["role"] == "teacher" and pick(exp["income_node"]) is not None and income != pick(exp["income_node"]):
                raise ValueError(f"{row['id']}/{arm['id']}: income node {income} != declared {pick(exp['income_node'])}")
            rejection = pick(exp["rejection"])
            if rejection == "insufficient_metal" and reserved is not None:
                raise ValueError(f"{row['id']}/{arm['id']}: declared insufficient_metal but a node is in range after snapping")
            if rejection is None and arm["role"] == "teacher" and reserved is None:
                raise ValueError(f"{row['id']}/{arm['id']}: teacher site has no node in range after snapping")
    for index, rows_for_pair in by_pair.items():
        a, b = (next(r for r in rows_for_pair if r["mirror"] == m) for m in ("a", "b"))
        for na, nb in zip(a["nodes"], b["nodes"]):
            if na["x"] + nb["x"] != MAP["width"] or na["z"] != nb["z"]:
                raise ValueError(f"pair {index}: mirror b is not the x-mirror of a")
    # pair-specific contracts
    def case(pair, mirror="a"):
        return next(r for r in by_pair[pair] if r["mirror"] == mirror)
    p3 = case(3)
    gap = next(f for f in p3["features"] if f["kind"] == "wall_with_gap")["gap_width"]
    if not gap < 2 * builder["radius"]:
        raise ValueError("pair 3: the gap must be narrower than the constructor body")
    p4 = case(4)
    struct = p4["own_structures"][0]
    struct_rect = rect((struct["x"], struct["z"]), facts[struct["definition"]]["footprint"][0])
    site = p4["requested_sites"]["build_teacher_attempt"]
    snapped = (snap_coord(site["x"], 4), snap_coord(site["z"], 4))
    if not overlaps(struct_rect, rect(snapped, 4)):
        raise ValueError("pair 4: the own structure must overlap the snapped extractor footprint")
    p5 = case(5)
    nodes = p5["nodes"]
    if not (eligible(nodes, (nodes[0]["x"], nodes[0]["z"]), extract_range) and nodes[1]["nominal_metal_per_second"] > nodes[0]["nominal_metal_per_second"]):
        raise ValueError("pair 5: the second-authored node must be eligible from the first and richer")
    p6 = case(6)
    marker = p6["requested_sites"]["build_at_marker_edge_expect_rejection"]
    node6 = p6["nodes"][0]
    if (node6["x"] - marker["x"]) ** 2 + (node6["z"] - marker["z"]) ** 2 > extract_range ** 2:
        raise ValueError("pair 6: the requested marker point must be in range before snapping")
    if (snap_coord(marker["x"], 4), snap_coord(marker["z"], 4)) == (marker["x"], marker["z"]):
        raise ValueError("pair 6: the requested point must change when snapped")
    p7 = case(7)
    if not p7["initial_storage"]["metal"] < cost["metal_cost"]:
        raise ValueError("pair 7: authorization must be below the mex metal cost")
    p8 = case(8)
    start, node8 = p8["constructor"]["start"], p8["nodes"][0]
    distance = math.hypot(node8["x"] - start[0], node8["z"] - start[1])
    reach = builder["build_distance"] + max(cost["footprint"]) * 8
    travel = max(0.0, distance - reach) / builder["max_speed"]
    energy_limited = (cost["energy_cost"] - p8["initial_storage"]["energy"]) / builder["energy_make"]
    finish = travel + max(cost["build_time"] / builder["build_speed"], energy_limited)
    if not finish * HZ > p8["horizon_ticks"]:
        raise ValueError("pair 8: energy must make completion impossible before the horizon")
    p1 = case(1)
    node1 = p1["nodes"][0]
    d1 = math.hypot(node1["x"] - p1["constructor"]["start"][0], node1["z"] - p1["constructor"]["start"][1])
    if not lower_bound_ticks(d1, facts, "armmex") * 2 <= p1["horizon_ticks"]:
        raise ValueError("pair 1: the horizon must be at least twice the lower bound")
    for index in (9, 10, 11, 12):
        if not case(index)["nodes"]:
            raise ValueError("pair has no node")
    return True


def render_readme(manifest):
    smoke = manifest["capability_smoke"]
    lines = [
        "# Extractor-outpost construction curriculum (ACH-1052)", "",
        "**Specification only. Not natively runnable.** This directory holds a machine-readable plan, not scenarios.", "",
        "- Regenerate: `python tools/prepare-outpost-curriculum.py`. Check: `python tools/prepare-outpost-curriculum.py --check`.",
        "- Tests: `python -B -m unittest discover -s tools -p test_prepare_outpost_curriculum.py`.",
        "- Report and bridge contract: `agent-board/completed/2026-10.md#ach-1052`, `agent-board/completed/2026-10.md#ach-1087`.", "",
        f"The capability smoke has {smoke['pairs']} contract pairs x 2 mirrors, {smoke['episodes']} episodes in all, development seeds "
        f"{smoke['seeds'][0]} to {smoke['seeds'][1]}, no retries, no learning. Six training families are declared with predeclared learning, "
        "development and held-out seed ranges and whole held-out layout families; none is generated.", "",
        "Existing `examples/bar-terrain-battles` outpost fixtures pre-spawn extractors and defenses. They are Defend diagnostics and are not construction evidence.", "",
        "## Missing before any row can run", "",
    ]
    lines += [f"- `{m['id']}`: {m['statement']}" for m in manifest["mechanics"]["missing"]]
    lines += ["", "## Pairs", "", "| Pair | Case | Arms |", "| --- | --- | --- |"]
    seen = set()
    for row in smoke["cases"]:
        if row["pair"] in seen:
            continue
        seen.add(row["pair"])
        lines.append(f"| {row['pair']} | {row['id'].rsplit('-', 1)[0]} | {', '.join(a['id'] for a in row['arms'])} |")
    return "\n".join(lines) + "\n"


def dump(data):
    return json.dumps(data, indent=1, sort_keys=True) + "\n"


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--out", type=Path, default=OUT_DEFAULT)
    parser.add_argument("--check", action="store_true", help="validate and compare with the existing files; write nothing")
    args = parser.parse_args()
    catalog = load_catalog()
    manifest = build_manifest(catalog)
    validate_manifest(manifest, catalog)
    outputs = {"manifest.json": dump(manifest), "README.md": render_readme(manifest)}
    if args.check:
        for name, text in outputs.items():
            path = args.out / name
            if not path.exists() or path.read_text(encoding="utf-8") != text:
                raise SystemExit(f"{path} differs from the generated output")
        print("outpost curriculum matches the generator")
        return
    args.out.mkdir(parents=True, exist_ok=True)
    for name, text in outputs.items():
        path = args.out / name
        if path.exists() and path.read_text(encoding="utf-8") != text:
            raise SystemExit(f"refusing to overwrite a different {path}")
        path.write_text(text, encoding="utf-8", newline="\n")
    print(f"wrote {len(outputs)} files to {args.out}")


if __name__ == "__main__":
    main()
