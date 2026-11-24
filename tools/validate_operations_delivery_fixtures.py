#!/usr/bin/env python3
"""Validate the ACH-1317 two-front Operations capability-delivery fixtures.

Script-only: reads checked-in files under examples/bar-operations-delivery (and,
optionally, the tracked opening scenarios under examples/bar-opening for exposed
lineage collisions).  It launches no Cargo, World, trainer or optimizer and
writes nothing.  Tests run it on temp copies.

Rules (each failure carries a stable code):
  STRUCT_*    file presence, hash binding, mirror of the Rust OpeningConfig
              schema/validation, plan semantics against the catalog and map
  SPLIT_*     development / transfer isolation and lineage
  PAIR_*      each arm pair derives from one immutable scenario
  COST_*      catalog prices, plan cost, budget headroom
  HORIZON_*   at most 9,000 ticks everywhere
  ASSUMP_*    reach / pressure / timing assumptions stay visible and labelled
  CONTACT_*   legal contact basis and sensor-only discovery
  PROSPECT_*  prospectively recomputed values, slack, shortfall, paid role
  CTRL_*      negative controls really are controls
  TIMELINE_*  legal-snapshot timeline legality

The estimate/fact distinction is carried by the manifest ("kind").  Estimates
are never evidence of native outcomes; they are design-time arithmetic whose
inputs and sensitivity stay visible.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import math
import sys
from pathlib import Path
from typing import Any

SCHEMA = "ach-operations-delivery-fixtures-v1"
TIMELINE_SCHEMA = "ach-operations-delivery-timeline-v1"
TPS = 30
MAX_HORIZON = 9000
TOOLS_DIR = Path(__file__).resolve().parent
REPO_ROOT = TOOLS_DIR.parent
DEFAULT_ROOT = REPO_ROOT / "examples" / "bar-operations-delivery"
DEFAULT_EXPOSED_ROOT = REPO_ROOT / "examples" / "bar-opening"

# Source-derived constants.  The manifest repeats them; any difference fails.
SOURCE_CONSTANTS = {
    "ticks_per_second": 30,
    "max_horizon_ticks": 9000,
    "defend_value": 70.0,
    "raid_value": 400.0,
    "survey_radius": 700.0,
    "assembly_radii": [256, 128, 64, 32],
    "assembly_min_distance": 300.0,
    "assembly_margin": 32.0,
    "footprint_scale": 8.0,
    "strategic_poll_ticks": 150,
    "operations_interval_ticks": 30,
    "value_energy_divisor": 60.0,
    "supply_window_seconds": 8.0,
    "max_units_per_request": 1,
    "postures": {
        "ExpandEconomy": {"economy_share": 0.75, "defense_priority": 120, "raid_priority": 80,
                          "defense_multiplier": 1.0, "raid_multiplier": 0.5},
        "ReinforceDefense": {"economy_share": 0.25, "defense_priority": 200, "raid_priority": 100,
                             "defense_multiplier": 1.5, "raid_multiplier": 0.5},
        "ApplyPressure": {"economy_share": 0.25, "defense_priority": 140, "raid_priority": 180,
                          "defense_multiplier": 1.0, "raid_multiplier": 1.5},
        "RecoverEnergy": {"economy_share": 1.0, "defense_priority": 180, "raid_priority": 60,
                          "defense_multiplier": 1.0, "raid_multiplier": 0.25},
    },
    "source_refs": {
        "defend_value, raid_value, survey_radius": "crates/ach-minibar/src/opening/runner.rs OpeningOperationsConfig (70.0, 400.0, 700.0)",
        "assembly rule": "crates/ach-minibar/src/opening/operations.rs OpeningOperations::assembly",
        "posture table": "crates/ach-core/src/strategic_opening.rs (match posture)",
        "offer ordering, value, gate": "crates/ach-core/src/capability_supply.rs candidates()",
        "max_units 1": "crates/ach-minibar/src/opening/capability_runner.rs (SupplyDemand.max_units: 1)",
        "ETA formula": "crates/ach-core/src/brains/quartermaster.rs (build_time/power + distance/speed) * 30",
        "ticks_per_second": "crates/ach-core/src/opening_temporal.rs (TemporalOpening::new(30))",
        "strategic poll": "crates/ach-core/src/strategic_opening.rs StrategicOpeningConfig::default 150",
    },
}

OPENING_TOP_KEYS = {
    "schema_version", "name", "catalog_path", "map_path", "map_size", "seed", "max_ticks",
    "starting_resources", "total_starting_storage", "investment_limit", "decision_interval_ticks",
    "starts", "plans", "preserve_authored_extractors", "capture_replay", "full_rate_replay",
    "capture_construction_trace", "capture_release_trace", "capture_investment_offer_census",
    "capture_investment_site_witnesses", "capture_construction_safety", "bounded_builder_escape",
    "capture_capability_supply_records", "completed_history_capture", "combat_simulation",
    "operations", "qualification_stage", "scout_definitions", "adaptive_energy", "builder_work",
    "continued_production", "builder_scheduling", "adaptive_economy", "adaptive_economy_per_side",
    "macro_strategy_per_side", "temporal_scoring", "investment_policy", "investment_policy_per_side",
}
OPENING_REQUIRED = {
    "schema_version", "name", "catalog_path", "map_path", "map_size", "seed", "max_ticks",
    "starting_resources", "total_starting_storage", "investment_limit", "decision_interval_ticks",
    "starts", "plans",
}
STEP_KEYS = {"kind", "definition", "position", "facing", "deadline_ticks", "producer_definition",
             "builder_definition", "require_previous_productive", "after", "siting", "not_before_tick"}
STEP_REQUIRED = {"definition", "position", "facing", "deadline_ticks"}
FACINGS = {"south", "east", "north", "west"}
FORBIDDEN_SNAPSHOT_KEYS = {"referee", "hidden", "truth", "true_position", "hidden_world",
                           "enemy_total", "enemy_reserve", "oracle"}
REQUIRED_ASSUMPTIONS = [
    "A_latch", "A_request_lag", "A_queue_wait", "A_reset_ticks", "A_contribution_min",
    "A_report_latency", "A_reach_straight_line", "A_headroom_free_fraction", "A_stream_committed",
]
PRESSURE_ASSUMPTIONS = ["A_enemy_release_offset", "A_pressure_dispatch", "A_pressure_duration_min"]


class Report:
    def __init__(self) -> None:
        self.errors: list[tuple[str, str, str]] = []
        self.notes: list[str] = []

    def add(self, code: str, where: str, message: str) -> None:
        self.errors.append((code, where, message))

    def codes(self) -> set[str]:
        return {code for code, _, _ in self.errors}

    @property
    def ok(self) -> bool:
        return not self.errors


# ---------------------------------------------------------------- hashing / io
def canonical_sha256(obj: Any) -> str:
    text = json.dumps(obj, sort_keys=True, separators=(",", ":"), ensure_ascii=False)
    return hashlib.sha256(text.encode("utf-8")).hexdigest()


def raw_lf_sha256(path: Path) -> str:
    data = path.read_bytes().replace(b"\r\n", b"\n")
    return hashlib.sha256(data).hexdigest()


def load_json(path: Path) -> Any:
    with path.open("r", encoding="utf-8") as handle:
        return json.load(handle)


def point(p: dict) -> tuple[float, float]:
    return float(p["x"]), float(p["z"])


def dist(a: tuple[float, float], b: tuple[float, float]) -> float:
    return math.hypot(a[0] - b[0], a[1] - b[1])


def ceil_ticks(x: float) -> int:
    return int(math.ceil(x - 1e-9))


def close(a: Any, b: Any, tol: float = 0.51) -> bool:
    if isinstance(a, (int, float)) and isinstance(b, (int, float)) and not isinstance(a, bool):
        return abs(float(a) - float(b)) <= tol
    if isinstance(a, dict) and isinstance(b, dict):
        return a.keys() == b.keys() and all(close(a[k], b[k], tol) for k in a)
    if isinstance(a, (list, tuple)) and isinstance(b, (list, tuple)):
        return len(a) == len(b) and all(close(x, y, tol) for x, y in zip(a, b))
    return a == b


# --------------------------------------------------------------- catalog model
def unit_value(u: dict) -> float:
    return float(u["metal_cost"]) + float(u["energy_cost"]) / SOURCE_CONSTANTS["value_energy_divisor"]


def weapon_range(u: dict) -> float:
    weapons = (u.get("simulation") or {}).get("weapons") or []
    return max([float(w["range"]) for w in weapons], default=0.0)


def nominal_dps(u: dict) -> float:
    total = 0.0
    for w in (u.get("simulation") or {}).get("weapons") or []:
        reload = float(w["reload"])
        if reload > 0:
            total += float(w["damage"]) * float(w["burst"]) * float(w.get("projectiles", 1)) / reload
    return total


def is_ground_combat_product(u: dict) -> bool:
    cats = set(u.get("target_categories") or [])
    return (bool(u.get("is_mobile")) and weapon_range(u) > 0 and "GROUNDSCOUT" not in cats
            and not u.get("is_builder") and not u.get("is_factory"))


def build_ticks(u: dict, power: float) -> int:
    return ceil_ticks(float(u["build_time"]) / power * TPS)


def speed_of(u: dict) -> float:
    return float((u.get("simulation") or {}).get("max_speed") or 0.0)


def assembly(base_pos, base_def: dict, enemy_center, map_size) -> tuple[tuple[float, float], int] | None:
    """Mirror of OpeningOperations::assembly (authority covers the whole map)."""
    heading = math.atan2(enemy_center[1] - base_pos[1], enemy_center[0] - base_pos[0])
    fp = base_def.get("footprint") or [0, 0]
    footprint = math.hypot(fp[0], fp[1]) * SOURCE_CONSTANTS["footprint_scale"]
    body = max(footprint, float((base_def.get("simulation") or {}).get("radius", 0.0)))
    for radius in SOURCE_CONSTANTS["assembly_radii"]:
        if map_size[0] < 2 * radius or map_size[1] < 2 * radius:
            continue
        distance = max(SOURCE_CONSTANTS["assembly_min_distance"], body + radius + SOURCE_CONSTANTS["assembly_margin"])
        for offset in (0.0, 45.0, -45.0, 90.0, -90.0, 135.0, -135.0, 180.0):
            angle = heading + math.radians(offset)
            cx = min(max(base_pos[0] + math.cos(angle) * distance, radius), map_size[0] - radius)
            cz = min(max(base_pos[1] + math.sin(angle) * distance, radius), map_size[1] - radius)
            if dist((cx, cz), base_pos) > radius + body:
                return (cx, cz), radius
    return None


def step_def(units: dict, step: dict) -> dict:
    return units[step["definition"]]


def plan_cost(units: dict, plan: list[dict]) -> dict:
    return {
        "metal": sum(float(units[s["definition"]]["metal_cost"]) for s in plan),
        "energy": sum(float(units[s["definition"]]["energy_cost"]) for s in plan),
    }


# ------------------------------------------------------------ prospective model
def compute_family(sc: dict, units: dict, nodes: list[dict], fam: dict) -> dict:
    """Recompute every prospective number from catalog, scenario and assumptions."""
    design = fam["design"]
    assumptions = {a["id"]: a for a in fam["assumptions"]}

    def av(key: str) -> float:
        return float(assumptions[key]["value"])

    def lo(key: str) -> float:
        b = assumptions[key].get("bounds")
        return float(b[0]) if b else av(key)

    def hi(key: str) -> float:
        b = assumptions[key].get("bounds")
        return float(b[1]) if b else av(key)

    p0, p1 = sc["plans"]
    s0 = point(sc["starts"][0]["position"])
    s1 = point(sc["starts"][1]["position"])
    msize = (float(sc["map_size"]["x"]), float(sc["map_size"]["z"]))
    horizon = int(sc["max_ticks"])
    lab_i = design["lab_plan_index"]
    elab_i = design["enemy_lab_plan_index"]
    lab_pos = point(p0[lab_i]["position"])
    elab_pos = point(p1[elab_i]["position"])
    lab_def = units[p0[lab_i]["definition"]]
    power = float(lab_def["build_speed"])
    facts: dict[str, Any] = {}
    est: dict[str, Any] = {}

    facts["base_separation"] = dist(s0, s1)
    facts["lab_to_enemy_lab"] = dist(lab_pos, elab_pos)
    cost0, cost1 = plan_cost(units, p0), plan_cost(units, p1)
    limit = {"metal": float(sc["investment_limit"]["metal"]), "energy": float(sc["investment_limit"]["energy"])}
    facts["plan_cost_side0"] = cost0
    facts["plan_cost_side1"] = cost1
    facts["investment_limit"] = limit
    headroom = {"metal": limit["metal"] - cost0["metal"], "energy": limit["energy"] - cost0["energy"]}
    facts["headroom_after_plan"] = headroom

    # Products the one armlab can be asked for (ordinary ground combat only).
    products: dict[str, Any] = {}
    for name in sorted(lab_def["build_options"]):
        u = units[name]
        if not is_ground_combat_product(u):
            continue
        seconds = float(u["build_time"]) / power
        rate_den = max(seconds, SOURCE_CONSTANTS["supply_window_seconds"])
        products[name] = {
            "value": unit_value(u),
            "metal": float(u["metal_cost"]),
            "energy": float(u["energy_cost"]),
            "build_time": float(u["build_time"]),
            "build_ticks": build_ticks(u, power),
            "speed": speed_of(u),
            "range": weapon_range(u),
            "nominal_dps": nominal_dps(u),
            "stream_energy_per_second": float(u["energy_cost"]) / rate_den,
        }
    facts["products"] = products

    # Rally / assembly points the missions use (per objective; raid rallies at the lab).
    asm_lab = assembly(lab_pos, lab_def, s1, msize)
    rally: dict[str, Any] = {}
    for i in design["defend_plan_indices"]:
        step = p0[i]
        a = assembly(point(step["position"]), units[step["definition"]], s1, msize)
        rally[f"defend:{step['definition']}@{i}"] = list(a[0]) if a else None
    rally["raid:enemy-lab"] = list(asm_lab[0]) if asm_lab else None
    facts["rally"] = rally

    # Observation limits (facts from catalog sight/radar and scenario positions).
    target_pos = elab_pos
    scout_def = units["armflea"]
    scout_sight = float(scout_def["sight_distance"])
    commander = units[sc["starts"][0]["definition"]]
    sensors = [{"name": "start-commander", "pos": s0, "sight": float(commander["sight_distance"]),
                "radar": float(commander["radar_radius"])}]
    for i, step in enumerate(p0):
        u = units[step["definition"]]
        if u.get("is_mobile"):
            continue
        sensors.append({"name": f"plan0[{i}]:{step['definition']}", "pos": point(step["position"]),
                        "sight": float(u["sight_distance"]), "radar": float(u["radar_radius"])})
    los_margin = min(dist(target_pos, s["pos"]) - s["sight"] for s in sensors)
    radar_cover = [s["name"] for s in sensors if s["radar"] > 0 and dist(target_pos, s["pos"]) - s["radar"] <= 0]
    scout_index = design.get("scout_plan_index")
    survey = SOURCE_CONSTANTS["survey_radius"]
    facts["observation"] = {
        "target": list(target_pos),
        "target_distance_to_enemy_start": dist(target_pos, s1),
        "target_inside_survey_region": dist(target_pos, s1) <= survey,
        "scout_sight": scout_sight,
        "scout_plan_index": scout_index,
        "own_los_margin_min": los_margin,
        "own_radar_coverers_of_target": sorted(radar_cover),
        "scout_path_to_los_point": max(0.0, dist(lab_pos, target_pos) - scout_sight),
    }
    # Nodes the own builders could reach (trip budget 45 s at the slowest builder speed).
    reach = 45.0 * min(speed_of(units["armcom"]), speed_of(units["armck"]))
    enemy_points = [s1] + [point(s["position"]) for s in p1 if not units[s["definition"]].get("is_mobile")]
    near_enemy = []
    for n in nodes:
        npos = (float(n["x"]), float(n["z"]))
        if dist(npos, s0) <= reach or dist(npos, lab_pos) <= reach:
            near_enemy.append(min(dist(npos, e) for e in enemy_points))
    facts["observation"]["own_reachable_node_min_distance_to_enemy"] = min(near_enemy) if near_enemy else None

    # Enemy staging (Defend assembly of the enemy lab toward our start) vs own sensors.
    enemy_lab_def = units[p1[elab_i]["definition"]]
    asm_enemy = assembly(elab_pos, enemy_lab_def, s0, msize)
    if asm_enemy:
        margin = min(dist(asm_enemy[0], s["pos"]) - asm_enemy[1] - s["sight"] for s in sensors)
        facts["observation"]["enemy_staging_center"] = list(asm_enemy[0])
        facts["observation"]["enemy_staging_los_margin_min"] = margin

    # Shortfall: greedy whole-unit reserve allocation under a posture.
    reserve_units = [units[p0[i]["definition"]] for i in design["reserve_plan_indices"]]
    reserve_values = sorted((unit_value(u) for u in reserve_units), reverse=True)
    facts["reserve"] = {"count": len(reserve_values), "values": reserve_values, "total_value": sum(reserve_values)}
    strategy = fam["strategy"]
    free_fraction = lo("A_headroom_free_fraction")
    income_e = float(commander["energy_make"])
    for step in p0:
        u = units[step["definition"]]
        if u.get("is_mobile") or u.get("is_factory"):
            continue
        income_e += -float(u["energy_upkeep"])
    stream_available = income_e - av("A_stream_committed")
    est["energy_income_per_second"] = income_e
    raid_legal = bool(design.get("raid_expected", True))

    def predict(pname: str, values: list[float]) -> dict:
        post = SOURCE_CONSTANTS["postures"][pname]
        military_share = (1.0 - post["economy_share"]) * free_fraction
        allowance = {"metal": headroom["metal"] * military_share, "energy": headroom["energy"] * military_share}
        objectives = []
        for i in design["defend_plan_indices"]:
            objectives.append({"name": f"defend:{p0[i]['definition']}@{i}", "kind": "defend",
                               "priority": post["defense_priority"],
                               "desired": SOURCE_CONSTANTS["defend_value"] * post["defense_multiplier"]})
        if raid_legal:
            objectives.append({"name": "raid:enemy-lab", "kind": "raid", "priority": post["raid_priority"],
                               "desired": SOURCE_CONSTANTS["raid_value"] * post["raid_multiplier"]})
        assigned = [0.0] * len(objectives)
        for value in sorted(values, reverse=True):
            open_ = [k for k in range(len(objectives)) if objectives[k]["desired"] - assigned[k] > 1e-9]
            if not open_:
                break
            k = min(open_, key=lambda j: (-objectives[j]["priority"], objectives[j]["kind"] != "defend",
                                          -(objectives[j]["desired"] - assigned[j]), j))
            assigned[k] += value
        order = sorted(range(len(objectives)),
                       key=lambda k: (-objectives[k]["priority"], objectives[k]["kind"] != "defend", k))
        gaps = [{"objective": objectives[k]["name"], "kind": objectives[k]["kind"],
                 "priority": objectives[k]["priority"], "desired": objectives[k]["desired"],
                 "ready": assigned[k], "gap": max(0.0, objectives[k]["desired"] - assigned[k])} for k in order]
        request = next((g for g in gaps if g["gap"] > 1e-9), None)
        entry: dict[str, Any] = {"economy_share": post["economy_share"], "military_allowance_est": allowance,
                                 "gaps": gaps,
                                 "total_gap": sum(g["gap"] for g in gaps), "request": None}
        if request:
            offers = []
            for name, p in products.items():
                gates = {
                    "lifetime": headroom["metal"] + 1e-7 >= p["metal"] and headroom["energy"] + 1e-7 >= p["energy"],
                    "category": allowance["metal"] + 1e-7 >= p["metal"] and allowance["energy"] + 1e-7 >= p["energy"],
                    "stream": stream_available + 1e-7 >= p["stream_energy_per_second"],
                }
                offers.append({"definition": name, "value": p["value"],
                               "remaining": max(0.0, request["gap"] - p["value"]),
                               "metal": p["metal"], "energy": p["energy"], "gates": gates,
                               "passes": all(gates.values())})
            offers.sort(key=lambda o: (o["remaining"], o["metal"], o["energy"], o["definition"]))
            passing = [o for o in offers if o["passes"]]
            selected = passing[0] if passing else None
            entry["request"] = {"objective": request["objective"], "kind": request["kind"], "gap": request["gap"],
                                "offers": offers, "selected": selected["definition"] if selected else None,
                                "closes_fraction": (min(selected["value"], request["gap"]) / request["gap"])
                                if selected else 0.0}
        return entry

    est["postures"] = {pname: predict(pname, reserve_values) for pname in strategy["postures_considered"]}
    scout_ticks = scout_travel = 0
    if scout_index is not None:
        scout_ticks = build_ticks(scout_def, power)
        scout_travel = ceil_ticks(max(0.0, dist(lab_pos, target_pos) - scout_sight) / speed_of(scout_def) * TPS)
    scout_gate = int(p0[scout_index].get("not_before_tick", 0)) if scout_index is not None else 0
    cases = (("best", lo), ("expected", av), ("worst", hi))

    def chain_for(req: dict | None, starts: dict[str, float]) -> dict:
        """Best/expected/worst timing of one paid product for the given request."""
        if not (req and req["selected"] and rally.get(req["objective"])):
            return {"available": False}
        prod = products[req["selected"]]
        raid = req["kind"] == "raid"
        objective_rally = tuple(rally[req["objective"]])
        dist_to_rally = dist(lab_pos, objective_rally)
        travel_rally = ceil_ticks(dist_to_rally / prod["speed"] * TPS)
        march = 0
        if raid:
            march = ceil_ticks(max(0.0, dist(objective_rally, target_pos) - prod["range"]) / prod["speed"] * TPS)
        qm_eta = ceil_ticks((float(units[req["selected"]]["build_time"]) / power + dist_to_rally / prod["speed"]) * TPS)
        disc = {k: max(f("A_latch"), scout_gate) + scout_ticks + scout_travel if raid else 0 for k, f in cases}
        runs = {}
        for key, f in cases:
            t_req = max(starts[key], disc[key]) + f("A_request_lag")
            t_rel = t_req + f("A_queue_wait") + prod["build_ticks"]
            t_reset = t_rel + f("A_reset_ticks")
            t_asm = t_reset + travel_rally
            t_on = t_asm + march
            t_end = t_on + f("A_contribution_min")
            t_poll = t_end + f("A_report_latency") + SOURCE_CONSTANTS["strategic_poll_ticks"]
            runs[key] = {"request": t_req, "release": t_rel, "reset_done": t_reset, "assembly": t_asm,
                         "on_target": t_on, "contribution_end": t_end, "parent_poll": t_poll}
        return {"available": True, "product": req["selected"], "objective": req["objective"], "kind": req["kind"],
                "price": {"metal": prod["metal"], "energy": prod["energy"]},
                "qm_eta_ticks_formula": qm_eta, "production_ticks": prod["build_ticks"],
                "travel_to_rally_ticks": travel_rally, "march_to_target_ticks": march,
                "scout_discovery": disc if raid else None, **runs}

    primary = est["postures"][strategy["primary_posture"]]
    req = primary["request"]
    chain = chain_for(req, {k: f("A_latch") for k, f in cases})
    slack: dict[str, Any] = {}
    if chain["available"]:
        worst = chain["worst"]
        slack["horizon_after_parent_poll_worst"] = horizon - worst["parent_poll"]
        if "A_pressure_duration_min" in assumptions:
            first_enemy = next((s for s in p1 if s.get("kind") == "produce"
                                and units[s["definition"]].get("is_mobile")
                                and weapon_range(units[s["definition"]]) > 0), None)
            e_def = units[first_enemy["definition"]]
            e_power = float(units[p1[elab_i]["definition"]]["build_speed"])
            floor = int(first_enemy.get("not_before_tick", 0)) + build_ticks(e_def, e_power)
            travel_e = ceil_ticks(dist(elab_pos, s0) / speed_of(e_def) * TPS)
            p_start = {k: max(floor, f("A_latch") + f("A_enemy_release_offset")) + travel_e for k, f in cases}
            p_end_cons = p_start["best"] + lo("A_pressure_duration_min")
            contribution_start = max(worst["on_target"], p_start["best"])
            required = max(0.0, worst["on_target"] - p_start["best"]) + hi("A_contribution_min")
            radar_i = design.get("enemy_radar_plan_index")
            est["pressure"] = {
                "enemy_first_combat_gate_tick": int(first_enemy.get("not_before_tick", 0)),
                "enemy_release_floor_tick": floor, "enemy_travel_ticks": travel_e,
                "start": p_start, "end_conservative": p_end_cons,
                "enemy_to_ours_distance": dist(elab_pos, s0),
                "enemy_radar_covers_our_start": bool(
                    radar_i is not None
                    and dist(point(p1[radar_i]["position"]), s0) <= float(units["armrad"]["radar_radius"]) - 100.0),
            }
            slack["reset_and_travel_before_pressure_start"] = p_start["best"] - worst["assembly"]
            slack["pressure_window"] = p_end_cons - (contribution_start + hi("A_contribution_min"))
            slack["required_pressure_ticks"] = required
            slack["pressure_assumed_minus_required"] = lo("A_pressure_duration_min") - required
            slack["horizon_after_pressure_worst"] = horizon - (
                p_start["worst"] + hi("A_contribution_min") + hi("A_report_latency")
                + SOURCE_CONSTANTS["strategic_poll_ticks"])
    est["chain"] = chain
    est["slack"] = slack

    # Second phase: after the first delivery is reported the Defend gap is closed, the
    # parent may select ApplyPressure and ask for one product for the Raid.
    second: dict[str, Any] = {"available": False}
    if chain["available"] and raid_legal and "ApplyPressure" in SOURCE_CONSTANTS["postures"]:
        entry2 = predict("ApplyPressure", [])
        chain2 = chain_for(entry2["request"], {k: chain[k]["parent_poll"] for k, _ in cases})
        second = {"request": entry2["request"], "gaps": entry2["gaps"], "chain": chain2}
        if chain2["available"]:
            second["horizon_after_parent_poll_worst"] = horizon - chain2["worst"]["parent_poll"]
    est["second_phase"] = second

    # Late-control lower bound: earliest possible contribution given authored gates.
    if design.get("late_gate"):
        g = design["late_gate"]
        gate = int(p0[g["scout_plan_index"]].get("not_before_tick", 0))
        earliest_contact = gate + build_ticks(scout_def, power) + ceil_ticks(
            max(0.0, dist(lab_pos, target_pos) - scout_sight) / speed_of(scout_def) * TPS)
        best_total, best_name = None, None
        raid_rally = tuple(rally["raid:enemy-lab"])
        for name, p in products.items():
            trav_r = ceil_ticks(dist(lab_pos, raid_rally) / p["speed"] * TPS)
            march_r = ceil_ticks(max(0.0, dist(raid_rally, target_pos) - p["range"]) / p["speed"] * TPS)
            total = earliest_contact + p["build_ticks"] + int(lo("A_reset_ticks")) + trav_r + march_r \
                + int(lo("A_contribution_min"))
            if best_total is None or total < best_total:
                best_total, best_name = total, name
        e_steps = [s for s in p1 if s.get("kind") == "produce" and units[s["definition"]].get("is_mobile")]
        e_gate = min(int(s.get("not_before_tick", 0)) for s in e_steps) if e_steps else horizon
        e_def = units[e_steps[0]["definition"]] if e_steps else units["armpw"]
        e_power = float(units[p1[elab_i]["definition"]]["build_speed"])
        nearest_gap = min(max(0.0, dist(elab_pos, s["pos"]) - s["sight"]) for s in sensors)
        e_arrive = e_gate + build_ticks(e_def, e_power) + ceil_ticks(nearest_gap / speed_of(e_def) * TPS)
        est["late"] = {"scout_gate_tick": gate, "earliest_legal_contact_tick": earliest_contact,
                       "earliest_contribution_end_tick": best_total, "fastest_product": best_name,
                       "horizon": horizon, "late_margin_ticks": best_total - horizon,
                       "earliest_enemy_contact_with_our_sensors": e_arrive}
    return {"facts": facts, "estimates": est}


# --------------------------------------------------------------- manifest rules
def _read(report: Report, where: str, path: Path):
    if not path.is_file():
        report.add("STRUCT_MISSING_FILE", where, f"missing file {path.name}")
        return None
    try:
        return load_json(path)
    except (OSError, ValueError) as error:
        report.add("STRUCT_BAD_JSON", where, f"{path.name}: {error}")
        return None


def _hash_check(report: Report, where: str, path: Path, canon: str | None, raw: str | None) -> Any:
    obj = _read(report, where, path)
    if obj is None:
        return None
    if canon is not None and canonical_sha256(obj) != canon:
        report.add("STRUCT_HASH_MISMATCH", where, f"{path.name} canonical sha256 differs from manifest")
    if raw is not None and raw_lf_sha256(path) != raw:
        report.add("STRUCT_HASH_MISMATCH", where, f"{path.name} LF-normalized raw sha256 differs from manifest")
    return obj


def check_opening_structure(report: Report, where: str, sc: dict, units: dict, nodes: list[dict]) -> None:
    """Mirror OpeningConfig deserialization (deny_unknown_fields) and validate()."""
    unknown = set(sc) - OPENING_TOP_KEYS
    missing = OPENING_REQUIRED - set(sc)
    if unknown:
        report.add("STRUCT_UNKNOWN_FIELD", where, f"unknown top-level keys {sorted(unknown)}")
    if missing:
        report.add("STRUCT_MISSING_FIELD", where, f"missing required keys {sorted(missing)}")
    if missing:
        return
    horizon = sc["max_ticks"]
    if sc["schema_version"] != 1 or not isinstance(sc["name"], str) or not sc["name"].strip():
        report.add("STRUCT_SCHEMA", where, "schema_version must be 1 with a name")
    if not isinstance(horizon, int) or not (1 <= horizon <= MAX_HORIZON):
        report.add("HORIZON_EXCEEDED", where, f"max_ticks {horizon} outside 1..{MAX_HORIZON}")
    if not (1 <= sc["decision_interval_ticks"] <= 30):
        report.add("STRUCT_SCHEMA", where, "decision_interval_ticks must be 1..30")
    for key in ("starting_resources", "total_starting_storage"):
        if sc[key] != {"metal": 1000.0, "energy": 1000.0} and sc[key] != {"metal": 1000, "energy": 1000}:
            report.add("STRUCT_SCHEMA", where, f"{key} must be the qualified 1000/1000 commander start")
    if not isinstance(sc["investment_limit"], dict) or set(sc["investment_limit"]) != {"metal", "energy"}:
        report.add("STRUCT_SCHEMA", where, "investment_limit needs exactly metal and energy")
    msize = (sc["map_size"]["x"], sc["map_size"]["z"])

    def inside(p):
        return 0.0 <= p["x"] < msize[0] and 0.0 <= p["z"] < msize[1]

    if sc.get("operations"):
        if not sc.get("combat_simulation") or not sc.get("scout_definitions") or sc["decision_interval_ticks"] != 1:
            report.add("STRUCT_OPERATIONS", where, "Operations needs combat_simulation, scouts and per-tick decisions")
    macro = sc.get("macro_strategy_per_side")
    econ_side = sc.get("adaptive_economy_per_side")
    for side in range(2):
        cfg = macro[side] if macro else None
        if cfg is not None:
            if not (sc.get("builder_work") and sc.get("operations") and econ_side and econ_side[side] is not None):
                report.add("STRUCT_MACRO", where, "macro strategy needs BuilderWork, Operations and that side's economy")
            if cfg.get("feasible_supply") and sc.get("continued_production", True) is False:
                report.add("STRUCT_MACRO", where, "feasible supply requires continued_production")
            if cfg.get("selective_commitment") and not cfg.get("feasible_supply"):
                report.add("STRUCT_MACRO", where, "selective_commitment requires feasible_supply")
            if not (1 <= cfg.get("decision_interval_ticks", 150) <= 9000):
                report.add("STRUCT_MACRO", where, "strategic decision interval out of range")
    if macro and sc.get("adaptive_economy") is not None:
        report.add("STRUCT_MACRO", where, "adaptive_economy and per-side economy are mutually exclusive")
    node_set = {(float(n["x"]), float(n["z"])) for n in nodes}
    for side in range(2):
        start = sc["starts"][side]
        if start["definition"] not in units or not inside(start["position"]):
            report.add("STRUCT_START", where, f"side {side} start unknown or outside the map")
        plan = sc["plans"][side]
        if len(plan) > 64:
            report.add("STRUCT_PLAN", where, f"side {side} plan longer than 64")
        produced_by_index: dict[int, str] = {}
        for i, step in enumerate(plan):
            at = f"{where} side{side} step{i}"
            extra = set(step) - STEP_KEYS
            if extra:
                report.add("STRUCT_UNKNOWN_FIELD", at, f"unknown step keys {sorted(extra)}")
            if STEP_REQUIRED - set(step):
                report.add("STRUCT_MISSING_FIELD", at, f"missing {sorted(STEP_REQUIRED - set(step))}")
                continue
            if step["definition"] not in units:
                report.add("STRUCT_UNKNOWN_DEFINITION", at, f"{step['definition']} not in catalog")
                continue
            if not inside(step["position"]):
                report.add("STRUCT_PLAN", at, "position outside the map")
            if step["facing"] not in FACINGS:
                report.add("STRUCT_PLAN", at, "bad facing")
            if not (1 <= step["deadline_ticks"] <= MAX_HORIZON):
                report.add("HORIZON_EXCEEDED", at, "step deadline outside 1..9000")
            if "not_before_tick" in step and not (1 <= step["not_before_tick"] < horizon):
                report.add("HORIZON_EXCEEDED", at, "not_before_tick must satisfy 1 <= tick < max_ticks")
            after = step.get("after") or []
            if any(a >= i for a in after):
                report.add("STRUCT_PLAN", at, "dependencies must refer to earlier steps")
            kind = step.get("kind", "build")
            producer = step.get("producer_definition") or start["definition"]
            producer_def = units.get(producer)
            if producer_def is None:
                report.add("STRUCT_UNKNOWN_DEFINITION", at, f"producer {producer} not in catalog")
                continue
            if step["definition"] not in producer_def["build_options"]:
                report.add("STRUCT_PRODUCER_MENU", at, f"{producer} cannot build/produce {step['definition']}")
            if kind == "produce" and not producer_def.get("is_factory"):
                report.add("STRUCT_PRODUCER_MENU", at, "produce step needs a factory producer")
            if producer != start["definition"]:
                need_kind = "build" if producer_def.get("is_factory") else "produce"
                supplier = [j for j in range(i) if plan[j]["definition"] == producer
                            and plan[j].get("kind", "build") == need_kind]
                if not supplier:
                    report.add("STRUCT_PLAN", at, f"producer {producer} is never created earlier in the plan")
                elif not _depends_on(plan, i, supplier[0]):
                    report.add("STRUCT_PLAN", at, f"step does not depend on its producer {producer}")
            if step["definition"] == "armmex" and kind == "build":
                p = (float(step["position"]["x"]), float(step["position"]["z"]))
                if p not in node_set:
                    report.add("STRUCT_PLAN", at, "armmex is not on a map metal node")
            produced_by_index[i] = step["definition"]


def _depends_on(plan: list[dict], i: int, target: int) -> bool:
    seen = set()
    stack = [i]
    while stack:
        cur = stack.pop()
        for a in plan[cur].get("after") or []:
            if a == target:
                return True
            if a not in seen:
                seen.add(a)
                stack.append(a)
    return False


def check_map(report: Report, where: str, game_map: dict, sc: dict) -> list[dict]:
    nodes = game_map.get("metal_nodes") or []
    if not nodes:
        report.add("STRUCT_MAP", where, "map has no metal nodes")
    if (game_map.get("width"), game_map.get("depth")) != (sc["map_size"]["x"], sc["map_size"]["z"]):
        report.add("STRUCT_MAP", where, "map width/depth differ from the scenario map_size")
    for n in nodes:
        if not (0 <= n["x"] < sc["map_size"]["x"] and 0 <= n["z"] < sc["map_size"]["z"]):
            report.add("STRUCT_MAP", where, f"metal node {n} outside the map")
    return nodes


def check_assumptions(report: Report, where: str, fam: dict) -> None:
    items = fam.get("assumptions")
    if not isinstance(items, list) or not items:
        report.add("ASSUMP_MISSING", where, "no assumptions listed")
        return
    by_id = {}
    for a in items:
        by_id[a.get("id")] = a
        if a.get("kind") not in ("estimate", "fact"):
            report.add("ASSUMP_LABEL", where, f"{a.get('id')}: kind must be estimate or fact")
        if not str(a.get("basis", "")).strip():
            report.add("ASSUMP_NO_BASIS", where, f"{a.get('id')}: empty basis")
        if not str(a.get("sensitivity", "")).strip():
            report.add("ASSUMP_NO_SENSITIVITY", where, f"{a.get('id')}: empty sensitivity")
        if "value" not in a:
            report.add("ASSUMP_MISSING", where, f"{a.get('id')}: no value")
    needed = list(REQUIRED_ASSUMPTIONS)
    if fam["role"] == "positive":
        needed += PRESSURE_ASSUMPTIONS
    for key in needed:
        if key not in by_id:
            report.add("ASSUMP_MISSING", where, f"required assumption {key} is not visible")
        elif by_id[key].get("kind") != "estimate":
            report.add("ASSUMP_LABEL", where, f"{key} must be labelled estimate, not fact")
    for key in ("A_latch", "A_reset_ticks", "A_contribution_min", "A_request_lag", "A_report_latency",
                "A_queue_wait", "A_enemy_release_offset", "A_pressure_duration_min"):
        a = by_id.get(key)
        if a and a.get("bounds") is not None:
            b = a["bounds"]
            if not (len(b) == 2 and b[0] <= a["value"] <= b[1]):
                report.add("ASSUMP_BOUNDS", where, f"{key}: value outside its bounds")
        elif a and key in ("A_latch", "A_enemy_release_offset", "A_pressure_duration_min", "A_request_lag"):
            report.add("ASSUMP_BOUNDS", where, f"{key}: uncertainty bounds must be visible")


def check_family(report: Report, root: Path, manifest: dict, fam: dict, cache: dict) -> dict | None:
    fid = fam.get("id", "?")
    where = f"family {fid}"
    sc_path = root / fam["scenario"]
    sc = _hash_check(report, where, sc_path, fam.get("scenario_canonical_sha256"), fam.get("scenario_raw_lf_sha256"))
    if sc is None:
        return None
    cat_path = (sc_path.parent / sc["catalog_path"]).resolve()
    map_path = (sc_path.parent / sc["map_path"]).resolve()
    try:
        cat_path.relative_to(root.resolve())
        map_path.relative_to(root.resolve())
    except ValueError:
        report.add("SPLIT_PATH_ESCAPE", where, "catalog/map path leaves the fixture tree")
        return None
    catalog = _hash_check(report, where, cat_path, fam["catalog"]["canonical_sha256"], fam["catalog"]["raw_lf_sha256"])
    game_map = _hash_check(report, where, map_path, fam["map"]["canonical_sha256"], fam["map"]["raw_lf_sha256"])
    if catalog is None or game_map is None:
        return None
    if (root / fam["catalog"]["path"]).resolve() != cat_path or (root / fam["map"]["path"]).resolve() != map_path:
        report.add("PAIR_SCENARIO_INPUT", where, "manifest catalog/map path differs from the scenario's own references")
    units = catalog["unit_catalog"]
    nodes = check_map(report, where, game_map, sc)
    check_opening_structure(report, where, sc, units, nodes)
    if report.errors and any(c.startswith("STRUCT_") and c in ("STRUCT_MISSING_FIELD",) for c, _, _ in report.errors):
        return None
    check_assumptions(report, where, fam)
    cache[fid] = (sc, units, nodes, game_map, catalog)
    return sc


def check_arms(report: Report, root: Path, fam: dict, sc: dict) -> None:
    where = f"family {fam['id']}"
    arms = fam.get("arms") or []
    modes = sorted(a.get("mode") for a in arms)
    if modes != ["operations_delivery_v1", "scripted_feasible_supply"]:
        report.add("PAIR_ARMS", where, f"need exactly the baseline and treatment arm, got {modes}")
        return
    canon = canonical_sha256(sc)
    seen_paths = set()
    for arm in arms:
        path = root / arm["path"]
        data = _hash_check(report, where, path, arm.get("sha256_canonical"), None)
        if data is None:
            continue
        seen_paths.add(arm["path"])
        if data.get("schema") != "ach-operations-delivery-arm-v1":
            report.add("PAIR_ARMS", where, f"{arm['path']}: wrong arm schema")
        if data.get("scenario") != fam["scenario"] or data.get("scenario_canonical_sha256") != canon:
            report.add("PAIR_SCENARIO_HASH", where, f"{arm['path']}: arm is not bound to the immutable scenario hash")
        if fam.get("scenario_canonical_sha256") != canon:
            report.add("PAIR_SCENARIO_HASH", where, "manifest scenario hash differs from scenario content")
        if data.get("mode") != arm["mode"] or data.get("family") != fam["id"]:
            report.add("PAIR_ARMS", where, f"{arm['path']}: mode/family differ from the manifest")
        if data["mode"] == "scripted_feasible_supply":
            if data.get("config_overlay") != {}:
                report.add("PAIR_OVERLAY", where, "baseline arm must be the unmodified scenario (empty overlay)")
            cfg = (sc.get("macro_strategy_per_side") or [None])[0]
            if not cfg or not cfg.get("feasible_supply"):
                report.add("PAIR_BASELINE", where, "baseline needs side-0 scripted Strategy with feasible_supply")
        else:
            if data.get("config_overlay") is not None or data.get("overlay_status") != "blocked_on_ACH-1322":
                report.add("PAIR_OVERLAY", where, "treatment overlay must stay unspecified until ACH-1322 defines the field")
        allowed = {"schema", "family", "mode", "scenario", "scenario_canonical_sha256", "config_overlay",
                   "overlay_status", "differs_from_baseline_only_in", "native_episodes", "note"}
        if set(data) - allowed:
            report.add("PAIR_ARM_FIELDS", where, f"{arm['path']}: unexpected arm fields {sorted(set(data) - allowed)}")
        if data.get("native_episodes") != 1:
            report.add("PAIR_ARMS", where, "one native episode per arm")
    if len(seen_paths) != 2:
        report.add("PAIR_ARMS", where, "arm paths must be distinct")


def check_cost_and_prospect(report: Report, fam: dict, sc: dict, units: dict, nodes: list[dict]) -> None:
    where = f"family {fam['id']}"
    try:
        recomputed = compute_family(sc, units, nodes, fam)
    except (KeyError, IndexError, TypeError, ValueError, ZeroDivisionError) as error:
        report.add("PROSPECT_UNCOMPUTABLE", where, f"cannot recompute: {type(error).__name__} {error}")
        return
    stored = fam.get("computed")
    if not isinstance(stored, dict):
        report.add("PROSPECT_MISSING", where, "manifest has no computed block")
        return
    facts, est = recomputed["facts"], recomputed["estimates"]
    sf = stored.get("facts", {})
    # cost
    for name, product in facts["products"].items():
        s = (sf.get("products") or {}).get(name)
        if not s or not close(s.get("metal"), product["metal"], 1e-6) or not close(s.get("energy"), product["energy"], 1e-6):
            report.add("COST_MISMATCH", where, f"stored price of {name} differs from the catalog")
    if not close(sf.get("plan_cost_side0"), facts["plan_cost_side0"], 1e-6) or \
            not close(sf.get("plan_cost_side1"), facts["plan_cost_side1"], 1e-6):
        report.add("COST_MISMATCH", where, "stored plan cost differs from catalog prices")
    if not close(sf.get("headroom_after_plan"), facts["headroom_after_plan"], 1e-6):
        report.add("COST_HEADROOM", where, "stored budget headroom differs from limit minus plan cost")
    if facts["headroom_after_plan"]["metal"] < 0 or facts["headroom_after_plan"]["energy"] < 0:
        report.add("COST_HEADROOM", where, "plan costs exceed the investment limit")
    # recomputation equality for the rest of the facts and estimates
    for key in ("base_separation", "lab_to_enemy_lab", "rally", "observation", "reserve"):
        if not close(sf.get(key), facts.get(key), 1.01):
            report.add("PROSPECT_MISMATCH", where, f"stored facts.{key} differs from recomputation")
    if not close(stored.get("estimates"), est, 1.01):
        report.add("PROSPECT_MISMATCH", where, "stored estimates differ from recomputation")
    # semantic rules
    obs = facts["observation"]
    role = fam["role"]
    kind = fam.get("control_kind")
    thresholds = fam.get("thresholds") or {}
    min_slack = float(thresholds.get("min_slack_ticks", 150))
    margin_x = float(thresholds.get("min_allowance_over_price", 2.0))
    min_fraction = float(thresholds.get("min_useful_fraction", 0.25))
    min_los = float(thresholds.get("min_sensor_margin", 100.0))
    if role == "positive":
        if not obs["target_inside_survey_region"]:
            report.add("CONTACT_OUTSIDE_SURVEY", where, "raid target is outside the declared enemy survey region")
        if obs["scout_plan_index"] is None:
            report.add("CONTACT_NO_SENSOR", where, "positive family needs a scout in the plan")
        else:
            step = sc["plans"][0][obs["scout_plan_index"]]
            if step["definition"] != "armflea" or step.get("kind") != "produce":
                report.add("CONTACT_NO_SENSOR", where, "scout plan index is not a produced armflea")
        if obs["own_los_margin_min"] < min_los or obs["own_radar_coverers_of_target"]:
            report.add("CONTACT_OWN_SENSOR", where,
                       "an own static sensor already covers the raid target; discovery must come from the scout")
        mind = obs.get("own_reachable_node_min_distance_to_enemy")
        if mind is not None and mind < 680.0 + min_los:
            report.add("CONTACT_OWN_SENSOR", where, "an own-reachable expansion node can see the enemy base")
        if obs["scout_path_to_los_point"] <= 0:
            report.add("CONTACT_OWN_SENSOR", where, "scout needs a positive path to reach line of sight")
        pressure = est.get("pressure")
        if not pressure or not pressure["enemy_radar_covers_our_start"]:
            report.add("PROSPECT_NO_PRESSURE_BASIS", where, "no enemy radar basis for a pressure dispatch against our base")
        chain = est["chain"]
        if not chain.get("available"):
            report.add("PROSPECT_NO_ROLE", where, "no affordable product role for the primary posture")
        else:
            primary = est["postures"][fam["strategy"]["primary_posture"]]
            req = primary["request"]
            product = facts["products"][chain["product"]]
            if req["closes_fraction"] < min_fraction:
                report.add("PROSPECT_NO_ROLE", where, "selected product closes too little of the gap to be useful")
            if product["range"] <= 0 or product["speed"] <= 0:
                report.add("PROSPECT_NO_ROLE", where, "selected product cannot reach/engage")
            if primary["military_allowance_est"]["metal"] < margin_x * product["metal"]:
                report.add("COST_HEADROOM", where, "estimated military allowance is below the price margin")
            for pname, entry in est["postures"].items():
                if entry["total_gap"] <= 1e-9:
                    report.add("PROSPECT_NO_SHORTFALL", where, f"no genuine reserve shortfall under posture {pname}")
            slack = est["slack"]
            for key in ("reset_and_travel_before_pressure_start", "pressure_window", "horizon_after_parent_poll_worst",
                        "pressure_assumed_minus_required", "horizon_after_pressure_worst"):
                if key not in slack:
                    report.add("PROSPECT_SLACK", where, f"slack {key} is not computed")
                elif slack[key] < min_slack:
                    report.add("PROSPECT_SLACK", where, f"{key} = {slack[key]:.0f} < {min_slack:.0f}")
            second = est.get("second_phase") or {}
            chain2 = second.get("chain") or {}
            if not chain2.get("available"):
                report.add("PROSPECT_NO_ROLE", where, "no affordable product for the Raid after the first report")
            else:
                req2 = second["request"]
                if req2["closes_fraction"] < min_fraction:
                    report.add("PROSPECT_NO_ROLE", where, "Raid product closes too little of the Raid gap")
                if second["horizon_after_parent_poll_worst"] < min_slack:
                    report.add("PROSPECT_SLACK", where, "Raid delivery plus parent poll leaves no horizon slack")
                if chain2["scout_discovery"]["worst"] + chain2["production_ticks"] >= int(sc["max_ticks"]):
                    report.add("PROSPECT_SLACK", where, "raid discovery is too late for any delivery")
    else:
        if kind == "anonymous_radar_only":
            if any(s.get("definition") == "armflea" for s in sc["plans"][0]) or obs["scout_plan_index"] is not None:
                report.add("CTRL_RADAR_LEGAL_CONTACT", where, "radar-only control must not field a scout")
            if not obs["own_radar_coverers_of_target"]:
                report.add("CTRL_RADAR_NOT_VISIBLE", where, "radar-only control: enemy lab is not inside own radar")
            if obs["own_los_margin_min"] < min_los:
                report.add("CTRL_RADAR_LEGAL_CONTACT", where, "own sight covers the enemy lab; contact would be identified")
            if obs.get("enemy_staging_los_margin_min", 0) < min_los:
                report.add("CTRL_RADAR_LEGAL_CONTACT", where, "enemy staging units enter own line of sight")
            mind = obs.get("own_reachable_node_min_distance_to_enemy")
            if mind is not None and mind < 680.0 + min_los:
                report.add("CTRL_RADAR_LEGAL_CONTACT", where, "an own-reachable expansion node can see the enemy base")
            if not any(s.get("kind") == "produce" and units[s["definition"]].get("is_mobile") for s in sc["plans"][1]):
                report.add("CTRL_NO_ACTIVITY", where, "enemy has no real combat activity to be anonymous about")
            if any(not s.get("not_before_tick") is None and s.get("not_before_tick", 0) >= int(sc["max_ticks"])
                   for s in sc["plans"][1]):
                report.add("CTRL_NO_ACTIVITY", where, "enemy step gated past the horizon")
        elif kind == "late_delivery":
            late = est.get("late")
            if not late:
                report.add("CTRL_LATE_NOT_LATE", where, "late-delivery control has no authored late gate")
            else:
                if late["late_margin_ticks"] < float(thresholds.get("min_late_margin_ticks", 100)):
                    report.add("CTRL_LATE_NOT_LATE", where,
                               f"earliest possible contribution is only {late['late_margin_ticks']} ticks after the horizon")
                if late["earliest_legal_contact_tick"] >= int(sc["max_ticks"]):
                    report.add("CTRL_LATE_NOT_REAL", where, "the target is never legally discoverable before the horizon")
                if late["earliest_enemy_contact_with_our_sensors"] < late["earliest_legal_contact_tick"]:
                    report.add("CTRL_LATE_NOT_LATE", where, "an earlier legal contact exists, so the late bound is not a fact")
            mind = obs.get("own_reachable_node_min_distance_to_enemy")
            if mind is not None and mind < 680.0 + min_los:
                report.add("CTRL_LATE_NOT_LATE", where, "an own-reachable expansion node can see the enemy base")
            if obs["own_los_margin_min"] < min_los or obs["own_radar_coverers_of_target"]:
                report.add("CTRL_LATE_NOT_LATE", where, "an own sensor covers the target before the scout gate")
            if not obs["target_inside_survey_region"]:
                report.add("CTRL_LATE_NOT_REAL", where, "target outside the survey region; never discoverable")
            # affordability must be real: price fits the allowance, so lateness is the only blocker
            first = est["postures"][fam["strategy"]["primary_posture"]]
            if not first.get("request") or not first["request"].get("selected"):
                report.add("CTRL_LATE_NOT_REAL", where, "no affordable product exists; control would be an affordability control")
        else:
            report.add("CTRL_KIND", where, f"unknown control kind {kind}")


def check_horizon(report: Report, manifest: dict, fams: dict) -> None:
    if manifest.get("horizon_ticks") != SOURCE_CONSTANTS["max_horizon_ticks"] or \
            manifest["model_constants"].get("max_horizon_ticks") != MAX_HORIZON:
        report.add("HORIZON_EXCEEDED", "manifest", "declared horizon must be the 9000-tick bound")
    proposal = manifest.get("native_proposal", {})
    if proposal.get("executed") is not False:
        report.add("HORIZON_PROPOSAL", "manifest", "native proposal must say executed: false")
    if not (0 < proposal.get("max_episodes", 0) <= 12) or proposal.get("max_ticks_each", 0) > MAX_HORIZON:
        report.add("HORIZON_PROPOSAL", "manifest", "native proposal exceeds 12 episodes or 9000 ticks")
    for case in proposal.get("cases", []):
        if case.get("max_ticks", 0) > MAX_HORIZON:
            report.add("HORIZON_PROPOSAL", "manifest", f"case {case.get('case')} exceeds 9000 ticks")
    if len(proposal.get("cases", [])) != 2 * len(manifest.get("families", [])):
        report.add("HORIZON_PROPOSAL", "manifest", "native proposal must list one case per arm per family")


def check_constants(report: Report, manifest: dict) -> None:
    if manifest.get("schema") != SCHEMA:
        report.add("STRUCT_SCHEMA", "manifest", "wrong manifest schema")
    constants = manifest.get("model_constants") or {}
    for key, value in SOURCE_CONSTANTS.items():
        if key == "source_refs":
            continue
        if constants.get(key) != value:
            report.add("STRUCT_CONSTANTS", "manifest", f"model_constants.{key} differs from the source-derived value")
    if not constants.get("source_refs"):
        report.add("STRUCT_CONSTANTS", "manifest", "model_constants.source_refs missing")


def collect_opening_identity(sc: dict, game_map: dict | None) -> dict:
    return {
        "seed": sc.get("seed"),
        "name": sc.get("name"),
        "starts": [(point(s["position"])) for s in sc["starts"]],
        "map_hash": (game_map or {}).get("content_hash"),
    }


def scan_exposed(exposed_root: Path | None) -> dict:
    seeds, starts, names, map_hashes = set(), set(), set(), set()
    count = 0
    if exposed_root and exposed_root.is_dir():
        for path in exposed_root.rglob("*.json"):
            try:
                data = load_json(path)
            except (OSError, ValueError):
                continue
            if isinstance(data, dict) and "starts" in data and "plans" in data and "seed" in data:
                count += 1
                seeds.add(data["seed"])
                names.add(data.get("name"))
                try:
                    starts.add(tuple(point(s["position"]) for s in data["starts"]))
                except (KeyError, TypeError):
                    pass
            elif isinstance(data, dict) and "content_hash" in data and "metal_nodes" in data:
                map_hashes.add(data["content_hash"])
    return {"seeds": seeds, "starts": starts, "names": names, "map_hashes": map_hashes, "files": count}


def check_split(report: Report, root: Path, manifest: dict, fams: dict, exposed_root: Path | None) -> None:
    families = manifest["families"]
    lineage = manifest.get("lineage") or {}
    registry = lineage.get("exposed_registry") or {}
    reg_seeds = set(registry.get("seeds", []))
    reg_starts = {tuple(tuple(p) for p in pair) for pair in registry.get("start_pairs", [])}
    reg_names = set(registry.get("scenario_names", []))
    reg_maps = set(registry.get("map_content_hashes", []))
    scanned = scan_exposed(exposed_root)
    reg_seeds |= scanned["seeds"]
    reg_starts |= scanned["starts"]
    reg_names |= scanned["names"]
    reg_maps |= scanned["map_hashes"]
    if not registry.get("seeds") or not registry.get("sources"):
        report.add("SPLIT_LINEAGE", "manifest", "exposed registry must list seeds and its sources")
    t = lineage.get("transfer") or {}
    d = lineage.get("development") or {}
    if t.get("derived_from") != [] or t.get("outcome_guided") is not False or \
            t.get("frozen_before_development_outcomes") is not True:
        report.add("SPLIT_LINEAGE", "manifest", "transfer lineage must be non-derived, not outcome-guided and pre-frozen")
    if d.get("outcome_guided") is not False:
        report.add("SPLIT_LINEAGE", "manifest", "development lineage must declare no outcome guidance")
    by_split: dict[str, list[dict]] = {}
    for fam in families:
        by_split.setdefault(fam.get("split"), []).append(fam)
    if set(by_split) != {"development", "transfer"}:
        report.add("SPLIT_STRUCTURE", "manifest", "need exactly development and transfer splits")
        return
    dev, trn = by_split["development"], by_split["transfer"]
    roles = lambda items: sorted(f["role"] + ("/" + f["control_kind"] if f.get("control_kind") else "") for f in items)
    if roles(dev) != ["negative_control/anonymous_radar_only", "negative_control/late_delivery", "positive", "positive"]:
        report.add("SPLIT_STRUCTURE", "manifest", f"development must hold 2 positives + 2 controls, got {roles(dev)}")
    if roles(trn) != ["positive", "positive"]:
        report.add("SPLIT_STRUCTURE", "manifest", f"transfer must hold 2 positives, got {roles(trn)}")
    ids = [f["id"] for f in families]
    if len(set(ids)) != len(ids):
        report.add("SPLIT_STRUCTURE", "manifest", "duplicate family ids")
    dirs = {}
    for fam in families:
        top = Path(fam["scenario"]).parts[0]
        if top != fam["split"]:
            report.add("SPLIT_PHYSICAL", f"family {fam['id']}", f"{fam['split']} family lives under {top}/")
        for key in ("scenario",):
            dirs.setdefault(fam["split"], set()).add(Path(fam[key]).parts[0])
        for key in ("catalog", "map"):
            if Path(fam[key]["path"]).parts[0] != fam["split"]:
                report.add("SPLIT_PHYSICAL", f"family {fam['id']}", f"{key} file lives outside the {fam['split']} tree")
        for arm in fam.get("arms", []):
            if Path(arm["path"]).parts[0] != fam["split"]:
                report.add("SPLIT_PHYSICAL", f"family {fam['id']}", "arm file lives outside its split tree")
    # no file shared across splits, except declared source data (catalog, wind contract)
    shared = set(manifest.get("source_data", {}).get("declared_shared_across_splits", []))
    paths_by_split: dict[str, set[str]] = {"development": set(), "transfer": set()}
    for fam in families:
        for p in (fam["scenario"], fam["map"]["path"], fam["catalog"]["path"]):
            paths_by_split[fam["split"]].add(p)
    if paths_by_split["development"] & paths_by_split["transfer"]:
        report.add("SPLIT_SHARED_FILE", "manifest", "a file path is used by both splits")
    hashes: dict[str, set[str]] = {"development": set(), "transfer": set()}
    for fam in families:
        pairs = [("scenario", fam["scenario_canonical_sha256"]), ("map", fam["map"]["canonical_sha256"]),
                 ("catalog", fam["catalog"]["canonical_sha256"])]
        for kind, h in pairs:
            if kind in shared:
                continue
            if h in hashes["development" if fam["split"] == "transfer" else "transfer"]:
                report.add("SPLIT_SHARED_CONTENT", f"family {fam['id']}", f"{kind} content is identical across splits")
            hashes[fam["split"]].add(h)
    # per-scenario identity versus exposed ancestry and across splits
    ident: dict[str, list] = {}
    for fam in families:
        if fam["id"] not in fams:
            continue
        sc, units, nodes, game_map, catalog = fams[fam["id"]]
        info = collect_opening_identity(sc, game_map)
        ident[fam["id"]] = info
        where = f"family {fam['id']}"
        if info["seed"] in reg_seeds:
            report.add("SPLIT_EXPOSED_SEED", where, f"seed {info['seed']} was used by an exposed scenario")
        if tuple(info["starts"]) in reg_starts:
            report.add("SPLIT_EXPOSED_START", where, "start pair equals an exposed scenario")
        if info["name"] in reg_names:
            report.add("SPLIT_EXPOSED_NAME", where, "scenario name equals an exposed scenario")
        if info["map_hash"] in reg_maps:
            report.add("SPLIT_EXPOSED_MAP", where, "map content hash equals an exposed map")
    dev_ids = [f["id"] for f in dev if f["id"] in ident]
    trn_ids = [f["id"] for f in trn if f["id"] in ident]
    for a in dev_ids:
        for b in trn_ids:
            ia, ib = ident[a], ident[b]
            if ia["seed"] == ib["seed"]:
                report.add("SPLIT_SEED_OVERLAP", f"{a} vs {b}", "development and transfer share a seed")
            if ia["starts"] == ib["starts"] or ia["starts"][::-1] == ib["starts"]:
                report.add("SPLIT_START_OVERLAP", f"{a} vs {b}", "development and transfer share staging starts")
            if ia["map_hash"] == ib["map_hash"]:
                report.add("SPLIT_SHARED_CONTENT", f"{a} vs {b}", "development and transfer share a map content hash")
    seeds = [i["seed"] for i in ident.values()]
    if len(seeds) != len(set(seeds)):
        report.add("SPLIT_SEED_OVERLAP", "manifest", "two families share a seed")
    # geometric separation between transfer and development staging
    for a in dev_ids:
        for b in trn_ids:
            sa, sb = ident[a]["starts"], ident[b]["starts"]
            if min(dist(x, y) for x in sa for y in sb) < 400.0:
                report.add("SPLIT_START_OVERLAP", f"{a} vs {b}", "a transfer start lies within 400 of a development start")
    # fixed opponent identical across families
    signatures = set()
    for fam in families:
        if fam["id"] in fams:
            sc, units = fams[fam["id"]][0], fams[fam["id"]][1]
            sig = tuple((s.get("kind", "build"), s["definition"]) for s in sc["plans"][1] if s["definition"] != "armrad")
            signatures.add(sig)
    if len(signatures) > 1:
        report.add("SPLIT_OPPONENT", "manifest", "opponent composition differs between families")
    opp = manifest.get("opponent") or {}
    if not opp.get("id") or not opp.get("policy"):
        report.add("SPLIT_OPPONENT", "manifest", "fixed opponent identity/policy not declared")
    mod = {}
    for fam in families:
        if fam["id"] in fams:
            sc = fams[fam["id"]][0]
            if (sc.get("macro_strategy_per_side") or [None, None])[1] is not None:
                report.add("SPLIT_OPPONENT", f"family {fam['id']}", "fixed opponent must keep side-1 macro strategy null")


def check_timeline(report: Report, root: Path, manifest: dict, fams: dict) -> None:
    tl_info = manifest.get("timeline") or {}
    where = "timeline"
    path = root / tl_info.get("path", "missing")
    tl = _hash_check(report, where, path, tl_info.get("canonical_sha256"), tl_info.get("raw_lf_sha256"))
    if tl is None:
        return
    fam_id = tl_info.get("family")
    fam = next((f for f in manifest["families"] if f["id"] == fam_id), None)
    if fam is None or fam_id not in fams:
        report.add("TIMELINE_FAMILY", where, "timeline family not found")
        return
    sc, units, nodes, game_map, catalog = fams[fam_id]
    if tl.get("schema") != TIMELINE_SCHEMA or tl.get("family") != fam_id:
        report.add("TIMELINE_SCHEMA", where, "wrong timeline schema or family")
    if tl.get("scenario_canonical_sha256") != fam["scenario_canonical_sha256"]:
        report.add("TIMELINE_SCENARIO", where, "timeline is not bound to the family scenario hash")
    horizon = int(sc["max_ticks"])
    snaps = tl.get("snapshots") or []
    events = tl.get("events") or []
    decisions = tl.get("decisions") or []
    if not snaps or not decisions:
        report.add("TIMELINE_SCHEMA", where, "needs snapshots and decisions")
        return
    ticks = [s["tick"] for s in snaps]
    if ticks != sorted(set(ticks)):
        report.add("TIMELINE_ORDER", where, "snapshot ticks must be strictly increasing")
    span = max(ticks) - min(ticks)
    if max(ticks) > horizon or span > 1800:
        report.add("HORIZON_TIMELINE", where, f"timeline span {span} or end {max(ticks)} exceeds 1800 ticks / the horizon")
    msize = (sc["map_size"]["x"], sc["map_size"]["z"])
    snap_by_id = {s["id"]: s for s in snaps}
    event_by_id = {e["id"]: e for e in events}
    if len(snap_by_id) != len(snaps) or len(event_by_id) != len(events):
        report.add("TIMELINE_ORDER", where, "duplicate snapshot or event ids")
    for s in snaps:
        blob = json.dumps(s)
        for key in FORBIDDEN_SNAPSHOT_KEYS:
            if f'"{key}"' in blob:
                report.add("TIMELINE_HIDDEN_FIELD", where, f"snapshot {s['id']} carries hidden/referee field {key}")
        for u in s.get("own", []):
            if u["def"] not in units:
                report.add("TIMELINE_UNKNOWN_DEFINITION", where, f"{u['def']} not in catalog")
            x, z = u["pos"]
            if not (0 <= x < msize[0] and 0 <= z < msize[1]):
                report.add("TIMELINE_POSITION", where, f"own unit {u['id']} outside the map")
        for c in s.get("contacts", []):
            if c["visibility"] not in ("los", "radar", "remembered"):
                report.add("TIMELINE_VISIBILITY", where, f"contact {c['id']}: bad visibility")
            if c["visibility"] == "radar" and c.get("identity") is not None:
                report.add("TIMELINE_ANON_IDENTITY", where, f"radar contact {c['id']} carries an identity")
            if c.get("identity") is not None and c["identity"] not in units:
                report.add("TIMELINE_UNKNOWN_DEFINITION", where, f"contact identity {c['identity']} not in catalog")
    for e in events:
        if e["tick"] > horizon:
            report.add("HORIZON_TIMELINE", where, f"event {e['id']} after the horizon")
    # decisions
    report_events = {e["id"]: e for e in events if e["kind"] == "MissionReport"}
    competing = False
    second_after_report = False
    ds = sorted(decisions, key=lambda d: d["tick"])
    for d in decisions:
        cites = d.get("cites") or {}
        snap = snap_by_id.get(cites.get("snapshot"))
        if snap is None or snap["tick"] > d["tick"]:
            report.add("TIMELINE_FUTURE_CITE", where, f"decision {d['id']} cites a missing or future snapshot")
            continue
        for eid in cites.get("events", []):
            ev = event_by_id.get(eid)
            if ev is None or ev["tick"] > d["tick"]:
                report.add("TIMELINE_FUTURE_CITE", where, f"decision {d['id']} cites missing/future event {eid}")
        ops = d.get("opportunities") or []
        for op in ops:
            if op["kind"] == "raid":
                contact = next((c for c in snap.get("contacts", []) if c["id"] == op.get("contact")), None)
                if contact is None or contact["visibility"] != "los" or contact.get("identity") is None:
                    report.add("TIMELINE_RAID_NOT_LEGAL", where,
                               f"decision {d['id']}: raid needs a currently identified line-of-sight contact")
        kinds = {op["kind"] for op in ops}
        if {"defend", "raid"} <= kinds and d.get("chosen") and d.get("deferred"):
            competing = True
            if not d.get("shared_limited_resource"):
                report.add("TIMELINE_COMPETITION", where, f"decision {d['id']}: competing objectives need a shared limited resource")
        request = d.get("request")
        if request:
            prod = request["product"]
            if prod not in units:
                report.add("TIMELINE_UNKNOWN_DEFINITION", where, f"request product {prod}")
            else:
                if not close(request["price"], {"metal": units[prod]["metal_cost"], "energy": units[prod]["energy_cost"]}, 1e-6):
                    report.add("COST_MISMATCH", where, f"decision {d['id']} request price differs from the catalog")
        if d.get("decision_kind") in ("continue", "defer", "revise") and d.get("consumes_report"):
            rep = report_events.get(d["consumes_report"])
            if rep is None or rep["tick"] >= d["tick"] or d["consumes_report"] not in cites.get("events", []):
                report.add("TIMELINE_SECOND_DECISION", where, f"decision {d['id']} must cite an earlier mission report")
            else:
                earlier = [x for x in decisions if x["tick"] < rep["tick"]]
                if earlier:
                    second_after_report = True
                    if not d.get("reason"):
                        report.add("TIMELINE_SECOND_DECISION", where, "second decision needs a stated reason")
    if not competing:
        report.add("TIMELINE_COMPETITION", where, "no decision covers a competing Defend/Raid objective with a deferral")
    if not second_after_report:
        report.add("TIMELINE_SECOND_DECISION", where, "no second decision follows a mission report")
    # consistency with the family's prospective chain
    chain = (fam.get("computed") or {}).get("estimates", {}).get("chain") or {}
    anchors = tl.get("anchors") or {}
    if chain.get("available"):
        expected = chain["expected"]
        for key in ("request", "release", "reset_done", "assembly"):
            a = anchors.get(key)
            if a is None or abs(a - expected[key]) > 1:
                report.add("TIMELINE_ANCHOR", where, f"timeline anchor {key} differs from the family estimate")
        req = next((d["request"] for d in decisions if d.get("request")), None)
        if req is None or req["product"] != chain["product"]:
            report.add("TIMELINE_ANCHOR", where, "timeline request product differs from the family prediction")
        else:
            d = next(d for d in decisions if d.get("request"))
            if abs(d["tick"] - expected["request"]) > 1 + int(chain.get("production_ticks", 0)) * 0:
                report.add("TIMELINE_ANCHOR", where, "request tick differs from the family estimate")
            rel = next((e for e in events if e["kind"] == "ProductionReleased"), None)
            if rel is None or rel["tick"] < d["tick"] + chain["production_ticks"] - 1:
                report.add("TIMELINE_ANCHOR", where, "release precedes request tick plus production time")
            ack = next((e for e in events if e["kind"] == "ResetAck"), None)
            if rel is not None and (ack is None or ack["tick"] <= rel["tick"]):
                report.add("TIMELINE_ANCHOR", where, "reset ACK must follow the release")
    else:
        report.add("TIMELINE_ANCHOR", where, "timeline family has no available chain")


def validate(root: Path, exposed_root: Path | None = None) -> Report:
    report = Report()
    manifest_path = root / "manifest.json"
    manifest = _read(report, "manifest", manifest_path)
    if manifest is None:
        return report
    check_constants(report, manifest)
    if "families" not in manifest:
        report.add("STRUCT_MISSING_FIELD", "manifest", "families missing")
        return report
    fams: dict[str, tuple] = {}
    for fam in manifest["families"]:
        try:
            sc = check_family(report, root, manifest, fam, fams)
            if sc is None:
                continue
            check_arms(report, root, fam, sc)
            sc2, units, nodes, _, _ = fams[fam["id"]]
            check_cost_and_prospect(report, fam, sc2, units, nodes)
        except (KeyError, TypeError, IndexError) as error:
            report.add("STRUCT_MANIFEST", f"family {fam.get('id', '?')}", f"malformed family entry: {type(error).__name__} {error}")
    try:
        check_horizon(report, manifest, fams)
        check_split(report, root, manifest, fams, exposed_root)
        check_timeline(report, root, manifest, fams)
    except (KeyError, TypeError, IndexError, ValueError) as error:
        report.add("STRUCT_MANIFEST", "manifest", f"malformed manifest section: {type(error).__name__} {error}")
    return report


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--root", type=Path, default=DEFAULT_ROOT, help="fixture tree containing manifest.json")
    parser.add_argument("--exposed-root", type=Path, default=DEFAULT_EXPOSED_ROOT,
                        help="tracked opening scenarios scanned for lineage collisions")
    parser.add_argument("--no-exposed-scan", action="store_true", help="use only the manifest's exposed registry")
    args = parser.parse_args(argv)
    exposed = None if args.no_exposed_scan else args.exposed_root
    report = validate(args.root, exposed)
    if report.ok:
        manifest = load_json(args.root / "manifest.json")
        print(f"OK: {len(manifest['families'])} families, {2 * len(manifest['families'])} arms, "
              f"timeline and lineage checks passed (no Cargo, World or training launched).")
        return 0
    for code, where, message in report.errors:
        print(f"FAIL {code} [{where}] {message}")
    print(f"{len(report.errors)} problem(s)")
    return 1


if __name__ == "__main__":
    sys.exit(main())
