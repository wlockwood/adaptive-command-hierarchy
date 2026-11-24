#!/usr/bin/env python3
"""Build the prospective two-front fixture pack using only checked-in sources."""
import argparse
import json
import sys
from pathlib import Path

# Keep the checkout path when examples is hosted through a filesystem junction.
HERE = Path(__file__).absolute().parent
REPO = HERE.parents[1]
sys.path.insert(0, str(REPO / "tools"))

from validate_operations_delivery_fixtures import (
    DEFAULT_EXPOSED_ROOT, MAX_HORIZON, SCHEMA, SOURCE_CONSTANTS, TIMELINE_SCHEMA,
    canonical_sha256, compute_family, load_json, raw_lf_sha256, scan_exposed,
)

CATALOG = REPO / "examples/bar-opening/strategic-v1/inputs/catalog.json"
SIZE = 4096
MODES = ["scripted_feasible_supply", "operations_delivery_v1"]
POSTURES = ["ReinforceDefense", "ApplyPressure", "ExpandEconomy", "RecoverEnergy"]

# Each row explicitly sets starts, lab sites, orientation, defender priority,
# pressure gate, assumed posture, and control status for one fresh family.
LAYOUTS = [
    ("east-extractor", "development", 131701, [(640, 864), (2368, 960)], [(912, 992), (2160, 944)],
     ["east", "west"], 10, [0, 1, 2], 4040, "ReinforceDefense", None),
    ("north-factory", "development", 131702, [(768, 2960), (1056, 1392)], [(960, 2704), (1200, 1664)],
     ["north", "south"], 14, [2, 0, 1], 4280, "ExpandEconomy", None),
    ("radar-screen", "development", 131703, [(560, 1888), (2528, 2144)], [(784, 2000), (2352, 2112)],
     ["east", "west"], 18, [0, 1, 2], 3980, "ReinforceDefense", "anonymous_radar_only"),
    ("late-recon", "development", 131704, [(656, 352), (2752, 432)], [(960, 496), (2432, 576)],
     ["east", "west"], 22, [0, 1, 2], 8350, "ApplyPressure", "late_delivery"),
    ("southern-screen", "transfer", 131751, [(3168, 1440), (3024, 3168)], [(3008, 1712), (3040, 2912)],
     ["south", "north"], 26, [1, 0, 2], 4200, "ReinforceDefense", None),
    ("western-crossing", "transfer", 131752, [(3408, 2336), (1808, 3040)], [(3136, 2448), (2096, 2944)],
     ["west", "east"], 31, [2, 1, 0], 4380, "ExpandEconomy", None),
]


def write(root, relative, value, *, compact=False):
    path = root / relative
    path.parent.mkdir(parents=True, exist_ok=True)
    layout = {"separators": (",", ":")} if compact else {"indent": 2}
    path.write_bytes((json.dumps(value, **layout) + "\n").encode("utf-8"))
    return descriptor(relative, path, value)


def descriptor(relative, path, value):
    return {"path": relative, "canonical_sha256": canonical_sha256(value), "raw_lf_sha256": raw_lf_sha256(path)}


def point(xz):
    return dict(zip(("x", "z"), xz))


def relative(start, facing, forward, lateral):
    dx, dz = {"east": (1, 0), "west": (-1, 0), "north": (0, -1), "south": (0, 1)}[facing]
    x, z = start
    return x + dx * forward - dz * lateral, z + dz * forward + dx * lateral


def add_step(plan, definition, position, facing, after, *, producer="armcom", gate=None):
    step = {
        "kind": "build" if producer == "armcom" else "produce", "definition": definition,
        "position": point(position), "facing": facing, "deadline_ticks": MAX_HORIZON,
        "producer_definition": producer, "after": after,
    }
    if gate is not None:
        step["not_before_tick"] = gate
    plan.append(step)
    return len(plan) - 1


def estimates(control, enemy_gate):
    latch = (8500, [8350, 8650]) if control == "late_delivery" else (3300, [2900, 3700])
    rows = [
        ("A_latch", *latch, "Initial jobs need construction, travel, production, activation, and a Strategy poll.",
         "A later latch postpones downstream decisions."),
        ("A_request_lag", 60, [30, 90], "One to three Operations polling intervals.",
         "Later requests shift production, assembly and the parent poll."),
        ("A_queue_wait", 60, [0, 90], "One factory and no planned side-0 production after bootstrap.",
         "Occupied lanes or a stock shortage reduce delivery slack."),
        ("A_reset_ticks", 45, [30, 60], "Explicit reset followed by a fresh adapter acknowledgment.",
         "Delivery remains pending if the acknowledgment is late."),
        ("A_contribution_min", 120, [120, 180], "Four to six seconds of post-arrival opportunity.",
         "Longer contribution requirements shorten pressure and horizon margins."),
        ("A_report_latency", 30, [30, 60], "One to two Operations intervals to surface an observed effect.",
         "The subsequent Strategy poll is budgeted separately."),
        ("A_reach_straight_line", 1, [1, 1], "Level synthetic map with passable authored ground movement layers.",
         "Formation turns, avoidance and collision can increase travel time."),
        ("A_headroom_free_fraction", 0.85, [0.8, 1.0], "Capped expansion slots and a bounded initial program.",
         "Reduced headroom can change the queued recipe or reject a request."),
        ("A_stream_committed", 8, [0, 12], "Provisional available-income deduction after five solar plants activate.",
         "Additional active draw can exclude the expensive Raid product."),
    ]
    if not control:
        offset = enemy_gate - 3000
        rows.extend([
            ("A_enemy_release_offset", offset, [offset - 120, offset + 150],
             "The first combat step has an authored earliest start and follows enemy factory activation.",
             "A later release pushes pressure toward the horizon."),
            ("A_pressure_dispatch", 1, [0, 1],
             "Radar supplies regional awareness and the fielded scout can establish current visual contact.",
             "The scripted opponent can keep reserve at home if it lacks an actionable contact."),
            ("A_pressure_duration_min", 1200, [900, 1500],
             "Two light combat units and one medium unit can sustain contact after reconnaissance.",
             "Fast defeat, retreat or missing contact can eliminate the contribution window."),
        ])
    return [{"id": key, "kind": "estimate", "value": value, "bounds": bounds,
             "basis": basis, "sensitivity": sensitivity} for key, value, bounds, basis, sensitivity in rows]


def inputs(name, seed, starts, labs, facings, height, protect, enemy_gate, posture, control):
    radar = control == "anonymous_radar_only"
    late = control == "late_delivery"
    plans = [[], []]
    nodes = []
    for side, (plan, start, lab, facing) in enumerate(zip(plans, starts, labs, facings)):
        extractor_offsets = [(168, -120), (-120, 160)] if side == 0 else [(-368, -224), (-416, 240)]
        for offsets in extractor_offsets:
            p = relative(start, facing, *offsets)
            nodes.append({**point(p), "y": height, "yield_value": 2000.0})
            add_step(plan, "armmex", p, facing, [0] if plan else [])
        add_step(plan, "armlab", lab, facing, [1])
        for offsets in [(-200, -104), (-64, -216), (88, -248), (-240, 72), (48, 240)]:
            add_step(plan, "armsolar", relative(start, facing, *offsets), facing, [len(plan) - 1])

    own, enemy = plans
    design = {"lab_plan_index": 2, "enemy_lab_plan_index": 2, "defend_plan_indices": protect,
              "reserve_plan_indices": [], "raid_expected": not radar, "scout_plan_index": None}
    if radar:
        add_step(own, "armrad", relative(starts[0], facings[0], -96, -200), facings[0], [7])
    else:
        if not late:
            reserve = add_step(own, "armpw", labs[0], facings[0], [2], producer="armlab")
            design["reserve_plan_indices"] = [reserve]
        scout = add_step(own, "armflea", labs[0], facings[0], design["reserve_plan_indices"] or [2],
                         producer="armlab", gate=8200 if late else None)
        design["scout_plan_index"] = scout
        if late:
            design["late_gate"] = {"scout_plan_index": scout}

    radar_offsets = (-224, 200) if radar else (112, 224)
    design["enemy_radar_plan_index"] = add_step(
        enemy, "armrad", relative(starts[1], facings[1], *radar_offsets), facings[1], [7],
    )
    first = add_step(enemy, "armpw", labs[1], facings[1], [2], producer="armlab", gate=enemy_gate)
    wing = add_step(enemy, "armpw", labs[1], facings[1], [first], producer="armlab", gate=enemy_gate)
    add_step(enemy, "armwar", labs[1], facings[1], [wing], producer="armlab", gate=enemy_gate)
    add_step(enemy, "armflea", labs[1], facings[1], [first], producer="armlab",
             gate=8800 if radar else enemy_gate + 420)

    scenario = {
        "schema_version": 1, "name": f"ACH-1317 {name}", "seed": seed, "max_ticks": MAX_HORIZON,
        "catalog_path": "../inputs/catalog.json", "map_path": "map.json", "map_size": {"x": SIZE, "z": SIZE},
        "starting_resources": {"metal": 1000, "energy": 1000},
        "total_starting_storage": {"metal": 1000, "energy": 1000},
        "investment_limit": {"metal": 2700, "energy": 18000}, "decision_interval_ticks": 1,
        "starts": [{"definition": "armcom", "position": point(p)} for p in starts], "plans": plans,
        "capture_replay": False, "capture_release_trace": True, "capture_capability_supply_records": 256,
        "combat_simulation": True, "operations": True, "qualification_stage": "C", "scout_definitions": ["armflea"],
        "builder_work": True, "continued_production": True,
        "adaptive_economy_per_side": [{"max_expansions": 0, "max_defenses": 0, "max_power_topups": 0}, None],
        "macro_strategy_per_side": [{
            "assignment": "economy_first" if posture == "ExpandEconomy" else "military_first",
            "decision_interval_ticks": 150, "minimum_posture_hold_ticks": 300,
            "feasible_supply": True, "selective_commitment": False, "max_records": 256,
        }, None],
    }
    game_map = {
        "source_version": 1, "map_name": f"ACH-1317 {name}", "width": SIZE, "depth": SIZE,
        "water_level": 0.0, "wind_min": 0, "wind_max": 0, "tidal": 0.0,
        "heights": {"origin_x": 0, "origin_z": 0, "step_x": 256, "step_z": 256,
                    "rows": 17, "cols": 17, "values": [height] * 289},
        "passability": [{"movement_class": move, "rows": 16, "cols": 16, "cell_size_x": 256,
                         "cell_size_z": 256, "passable": [True] * 256}
                        for move in ("bot2", "bot3", "commanderbot", "sbot2")],
        "metal_nodes": nodes, "continuous_metal": None, "geothermal_nodes": [], "static_blockers": [],
    }
    game_map["content_hash"] = "synthetic:ach-1317:" + canonical_sha256(game_map)
    return scenario, game_map, design


def build_family(root, catalog, catalog_info, row):
    name, split, seed, starts, labs, facings, height, protect, gate, posture, control = row
    base = f"{split}/{name}"
    scenario, game_map, design = inputs(name, seed, starts, labs, facings, height, protect, gate, posture, control)
    sc = write(root, f"{base}/scenario.json", scenario)
    family = {
        "id": name, "split": split, "role": "negative_control" if control else "positive",
        "scenario": sc["path"], "scenario_canonical_sha256": sc["canonical_sha256"],
        "scenario_raw_lf_sha256": sc["raw_lf_sha256"], "catalog": catalog_info[split],
        "map": write(root, f"{base}/map.json", game_map, compact=True),
        "strategy": {"primary_posture": posture, "postures_considered": POSTURES},
        "design": design, "assumptions": estimates(control, gate), "arms": [],
    }
    if control:
        family["control_kind"] = control
    family["computed"] = compute_family(scenario, catalog["unit_catalog"], game_map["metal_nodes"], family)
    for mode in MODES:
        arm = {"schema": "ach-operations-delivery-arm-v1", "family": name, "mode": mode,
               "scenario": sc["path"], "scenario_canonical_sha256": sc["canonical_sha256"],
               "config_overlay": {} if mode == MODES[0] else None, "native_episodes": 1}
        if mode == MODES[1]:
            arm.update(overlay_status="blocked_on_ACH-1322",
                       differs_from_baseline_only_in=["side-0 Operations selector", "observed capability delivery"])
        entry = write(root, f"{base}/{mode}.json", arm)
        family["arms"].append({"mode": mode, "path": entry["path"], "sha256_canonical": entry["canonical_sha256"]})
    return family, scenario


def timeline(family, scenario):
    computation = family["computed"]
    chain = computation["estimates"]["chain"]
    anchors = {key: int(chain["expected"][key]) for key in ("request", "release", "reset_done", "assembly")}
    request, release, reset, arrival = anchors.values()
    report = arrival + 900
    review = ((report // 150) + 1) * 150
    own_lab = list(scenario["plans"][0][2]["position"].values())
    target = list(scenario["plans"][1][2]["position"].values())
    depot = list(scenario["plans"][0][0]["position"].values())
    rally = computation["facts"]["rally"][chain["objective"]]
    own = [{"id": "extractor", "def": "armmex", "pos": depot},
           {"id": "factory", "def": "armlab", "pos": own_lab},
           {"id": "reserve", "def": "armpw", "pos": [810, 760]},
           {"id": "commander", "def": "armcom", "pos": [640, 864]},
           {"id": "scout", "def": "armflea", "pos": [1680, 985]}]
    delivery = {"id": "reinforcement", "def": chain["product"]}
    factory = {"id": "enemy-factory", "visibility": "los", "identity": "armlab", "pos": target}
    events = [
        {"id": "admission", "kind": "SupplyAdmitted", "tick": request + 1, "request": "resupply-1"},
        {"id": "payment", "kind": "SupplyPaid", "tick": request + 2, "request": "resupply-1", "price": chain["price"]},
        {"id": "release", "kind": "ProductionReleased", "tick": release, "unit": "reinforcement"},
        {"id": "reset", "kind": "ResetAck", "tick": reset, "unit": "reinforcement"},
        {"id": "join", "kind": "MissionJoined", "tick": reset + 1, "unit": "reinforcement", "mission": "defend-extractor"},
        {"id": "arrival", "kind": "MissionArrived", "tick": arrival, "unit": "reinforcement", "mission": "defend-extractor"},
        {"id": "contribution", "kind": "MissionEffect", "tick": report - 30, "unit": "reinforcement",
         "mission": "defend-extractor", "effect": "engaged_incursion"},
        {"id": "first-report", "kind": "MissionReport", "tick": report, "mission": "defend-extractor",
         "status": "active", "effect": "engaged_incursion", "remaining_shortfall": 0},
    ]
    return {
        "schema": TIMELINE_SCHEMA, "family": family["id"], "kind": "authored_legal_actor_snapshots",
        "scenario_canonical_sha256": family["scenario_canonical_sha256"], "anchors": anchors,
        "snapshots": [
            {"id": "competing", "tick": request, "own": own, "contacts": [factory]},
            {"id": "arrived", "tick": arrival, "own": own + [{**delivery, "pos": rally}], "contacts": [factory]},
            {"id": "after-report", "tick": review, "own": own[:-1] + [{**delivery, "pos": [1110, 780]}],
             "contacts": [
                 {**factory, "visibility": "remembered"},
                 {"id": "approaching-combat", "visibility": "los", "identity": "armpw", "pos": [1240, 790]},
                 {"id": "new-contact", "visibility": "radar", "identity": None, "pos": [1190, 1280]},
             ]},
        ],
        "events": events,
        "decisions": [
            {"id": "first-decision", "tick": request, "decision_kind": "dispatch",
             "cites": {"snapshot": "competing", "events": []},
             "opportunities": [{"kind": "defend", "asset": "extractor"}, {"kind": "raid", "contact": "enemy-factory"}],
             "chosen": "defend-extractor", "deferred": ["raid-factory"],
             "shared_limited_resource": "one free reserve combat unit and one eligible factory admission",
             "request": {"id": "resupply-1", "product": chain["product"], "price": chain["price"]}},
            {"id": "second-decision", "tick": review, "decision_kind": "continue",
             "cites": {"snapshot": "after-report", "events": ["arrival", "contribution", "first-report"]},
             "opportunities": [{"kind": "defend", "asset": "extractor"}], "chosen": "defend-extractor",
             "consumes_report": "first-report",
             "reason": "The reinforcement contributed. Pressure persists and the factory contact is now remembered."},
        ],
    }


def build(root):
    catalog = load_json(CATALOG)
    catalog_info = {}
    for split in ("development", "transfer"):
        path = f"{split}/inputs/catalog.json"
        dest = root / path
        dest.parent.mkdir(parents=True, exist_ok=True)
        dest.write_bytes(CATALOG.read_bytes().replace(b"\r\n", b"\n"))
        catalog_info[split] = descriptor(path, dest, catalog)
    cases = [build_family(root, catalog, catalog_info, row) for row in LAYOUTS]
    tl = timeline(*cases[0])
    tl_hash = write(root, "development/east-extractor/legal-snapshot-timeline.json", tl)
    exposed = scan_exposed(DEFAULT_EXPOSED_ROOT)
    write(root, "manifest.json", {
        "schema": SCHEMA, "horizon_ticks": MAX_HORIZON, "model_constants": SOURCE_CONSTANTS,
        "opponent": {"id": "armada-scripted-two-front", "policy": "Scripted Operations with side-1 macro and economy unset",
                     "composition": ["armpw", "armpw", "armwar", "armflea"]},
        "source_data": {"declared_shared_across_splits": ["catalog"], "catalog": CATALOG.relative_to(REPO).as_posix()},
        "lineage": {
            "exposed_registry": {
                "sources": ["examples/bar-opening/**/*.json"], "seeds": sorted(exposed["seeds"]),
                "start_pairs": sorted(exposed["starts"]),
                "scenario_names": sorted(n for n in exposed["names"] if n),
                "map_content_hashes": sorted(exposed["map_hashes"]),
            },
            "development": {"derived_from": [], "outcome_guided": False},
            "transfer": {"derived_from": [], "outcome_guided": False, "frozen_before_development_outcomes": True},
        },
        "timeline": {**tl_hash, "family": tl["family"]}, "families": [family for family, _ in cases],
        "native_proposal": {"executed": False, "max_episodes": 12, "max_ticks_each": MAX_HORIZON,
                            "cases": [
                                {"case": f"{family['id']}/{arm['mode']}", "arm": arm["path"], "max_ticks": MAX_HORIZON}
                                for family, _ in cases for arm in family["arms"]
                            ]},
    })


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", required=True, type=Path, help="directory for regenerated fixture files")
    build(parser.parse_args().output)
