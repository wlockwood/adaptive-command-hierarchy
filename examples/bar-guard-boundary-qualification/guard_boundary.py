#!/usr/bin/env python
"""ACH-1197 guard-boundary qualification bundle: case generator, prospective checks and the post-run gate.

Usage (stdlib only; run with `python -I`):
  guard_boundary.py build            write the reflected map, three case configs, the criteria and the proposal
  guard_boundary.py check            offline: files, hashes, case relations and the prospective geometry
  guard_boundary.py gate CASE RUN    classify one finished native run directory (result.json + replay.json)

Nothing here launches a native process, `--preview`, Cargo, a World or training. The cases are static inputs for a
future frozen contract that root registers (at most 3 calls, 3 captures). A static case supports no pressure, success,
benefit or training claim; the gate classifies what a run produced and never retunes a case.

Why the opening runner: a Hold guard with an occupation site NARROWER than its movement authority is created only by
the opening construction-security path (`protected_sites.rs`: site radius = min(escort_radius, authority headroom),
authority = the map-centre circle of radius hypot(map)). Platoon scenarios set the occupation region equal to the order
region, so they cannot exercise ACH-1164's boundary. Hence the host is `ach-opening --scenario CASE --out DIR`.
"""
import copy
import hashlib
import json
import math
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
EXAMPLES = HERE.parent
OPENING = EXAMPLES / "bar-opening"
BASE = OPENING / "expansion" / "open-protected.json"
CATALOG = OPENING / "wind-inputs" / "catalog.json"
WIND = OPENING / "wind-inputs" / "wind-contract.json"
V2_MAP = OPENING / "pressure-v2" / "pressure-v2-map.json"
MIRROR_MAP = HERE / "guard-mirror-map.json"
CRITERIA = HERE / "acceptance-criteria.md"
MANIFEST = HERE / "qualification-proposal.json"

MAP = 4096
HORIZON = 6000
SEED = 1197
MIN_LEASH = 90.0  # platoon_plan.rs MIN_LEASH: the floor of the guard's weapon leash
SAFETY = {"escort_radius": 320, "home_radius": 700, "lost_site_cooldown_ticks": 900, "min_escort_value": 70,
          "require_forward_escort": True}
HOME = ((640, 768), (3456, 3328))
FIRST_MEX = ((768, 768), (3328, 3328))
FORWARD_G = (1920, 768)  # guarded by side 0 (the pressure-v2 forward node)
CRITERIA_VERSION = 3
# Replay frames are every `sample_stride` ticks; between frames a unit can move at most speed * stride / 30.
TICKS_PER_SECOND = 30
BODY_ALLOWANCE = 32.0  # physical excess tolerated beyond the emitted command scope: executor inset, reported separately


def load(path):
    return json.loads(Path(path).read_text(encoding="utf-8"))


def dump(obj):
    return json.dumps(obj, indent=2, sort_keys=True) + "\n"


def write(path, text):
    """LF bytes on every platform, so the pinned hashes do not depend on the OS newline."""
    Path(path).write_bytes(text.encode("utf-8"))


def sha(path):
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


def reflect(p):
    return (MAP - p[0], MAP - p[1])


def step(after, definition, kind, producer, x, z, facing, deadline=HORIZON):
    return {"after": list(after), "deadline_ticks": deadline, "definition": definition, "facing": facing,
            "kind": kind, "position": {"x": x, "z": z}, "producer_definition": producer}


# ------------------------------------------------------------------ source-backed unit statistics
def unit_stats(catalog, name):
    """Longest weapon range, sight, cost and speed straight from the frozen BAR catalog (no invented numbers)."""
    unit = catalog["unit_catalog"][name]
    ranges = [w["range"] for w in unit["simulation"].get("weapons", []) if w.get("range")]
    return {"range": max(ranges) if ranges else 0.0, "sight": unit["sight_distance"], "metal": unit["metal_cost"],
            "speed": unit["simulation"]["max_speed"], "radius": unit["simulation"]["radius"]}


def site_radius(site, escort_radius=SAFETY["escort_radius"]):
    """protected_sites.rs: min(escort_radius, authority.radius - distance(authority.center, site)); authority is the
    map-centre circle of radius hypot(map)."""
    headroom = math.hypot(MAP, MAP) - math.hypot(site[0] - MAP / 2, site[1] - MAP / 2)
    return min(float(escort_radius), max(headroom, 0.0))


def guard_scope_radius(site, longest_range, escort_radius=SAFETY["escort_radius"]):
    """platoon_plan.rs guard_scope: occupation radius plus the squad's longest weapon, floored at MIN_LEASH."""
    return site_radius(site, escort_radius) + max(longest_range, MIN_LEASH)


# ------------------------------------------------------------------ plans
def builder_plan(site_side, escorts, forward):
    """The guarded side. Home mex first (the opening must start with one), power, a lab, one constructor, one armflea
    scout (the only LEGAL source of knowledge about the distant enemy base) and the listed escorts in order. No LLT,
    no scripted forward mex: the forward extractor is the single adaptive expansion."""
    f = (lambda p: p) if site_side == 0 else reflect
    face = "east" if site_side == 0 else "west"

    def at(x, z):
        px, pz = f((x, z))
        return px, pz
    s = [step([], "armmex", "build", "armcom", *at(768, 768), face),
         step([0], "armsolar", "build", "armcom", *at(584, 1032), face),
         step([1], "armsolar", "build", "armcom", *at(936, 1032), face),
         step([2], "armlab", "build", "armcom", *at(1120, 736), face),
         step([3], "armck", "produce", "armlab", *at(1120, 736), face),
         step([3], "armflea", "produce", "armlab", *at(1120, 736), face),
         step([3], "armsolar", "build", "armcom", *at(584, 1320), face),
         step([6], "armsolar", "build", "armcom", *at(936, 1320), face)]
    previous = 4
    for unit in escorts:
        s.append(step([previous], unit, "produce", "armlab", *at(1120, 736), face))
        previous = len(s) - 1
    return s


def harasser_plan(side, units):
    """The opposing side: same economy shape, then the listed combat units. Mixed ranges are the point: armpw (180)
    and armrock (475) so one local threat outranges the short-range guards."""
    f = (lambda p: p) if side == 1 else reflect
    face = "west" if side == 1 else "east"

    def at(x, z):
        return f((x, z))
    s = [step([], "armmex", "build", "armcom", *at(3328, 3328), face),
         step([0], "armsolar", "build", "armcom", *at(3512, 3064), face),
         step([1], "armsolar", "build", "armcom", *at(3160, 3064), face),
         step([2], "armlab", "build", "armcom", *at(2976, 3360), face),
         # adaptive_energy REQUIRES a power step listed after the factory (energy.rs "missing later power slot")
         step([3], "armsolar", "build", "armcom", *at(3512, 2776), face)]
    for unit in units:
        s.append(step([3], unit, "produce", "armlab", *at(2976, 3360), face))
    return s


def preparation_shape(plan):
    """Replicates the shape adaptive_energy needs (opening/energy.rs prepare_energy_plan_with_wind): the plan starts with
    armmex, has an armlab, a power step before it and a power step listed after it. Returns failure strings."""
    fail = []
    power = ("armsolar", "armwin")
    if not plan or plan[0]["definition"] != "armmex":
        fail.append("adaptive opening starts with mex")
    labs = [i for i, j in enumerate(plan) if j["definition"] == "armlab"]
    if not labs:
        return fail + ["adaptive opening needs lab reservation"]
    if not any(j["definition"] in power for j in plan[:labs[0]]):
        fail.append("missing initial power slot")
    if not any(j["definition"] in power for j in plan[labs[0] + 1:]):
        fail.append("missing later power slot")
    return fail


# id, file, role, guarded side, escorts, harassers, max_expansions, selected members the gate requires.
# PRODUCED is not SELECTED: construction escort demand is 70 (protected_sites.rs:447) and two healthy armpw are worth
# 138, so a third produced unit need not be selected. The gate therefore requires the SELECTED count to be observed.
CASES = [
    ("guard-hold-local-distant", "guard-hold-local-distant.json", "guard", 0, ["armpw", "armrock"],
     ["armpw", "armrock"], 1, 2),
    ("guard-mirror-crowded", "guard-mirror-crowded.json", "guard", 1, ["armpw", "armpw", "armrock"],
     ["armpw", "armrock"], 1, 3),
    ("raid-pursuit-control", "raid-pursuit-control.json", "raid_control", 0, ["armpw", "armrock"],
     ["armpw", "armrock"], 0, 0),
]
FIELDS = ("id", "file", "role", "guarded_side", "escorts", "harassers", "max_expansions", "selected_members_required")
CASE_ROWS = [dict(zip(FIELDS, c)) for c in CASES]


def forward_site(case):
    return FORWARD_G if case["guarded_side"] == 0 else reflect(FORWARD_G)


def build_mirror_map():
    m = copy.deepcopy(load(V2_MAP))
    nodes = [(int(n["x"]), int(n["z"])) for n in m["metal_nodes"]]
    out = []
    for n in m["metal_nodes"]:
        p = (int(n["x"]), int(n["z"]))
        q = reflect(p)
        out.append(dict(n, x=q[0], z=q[1]))
    assert sorted(nodes) == sorted(map(tuple, (FIRST_MEX[0], FORWARD_G, FIRST_MEX[1])))
    m["metal_nodes"] = sorted(out, key=lambda n: (n["x"], n["z"]))
    m["map_name"] = "ACH guard-boundary point-reflected single forward node"
    m["content_hash"] = "synthetic:ach-guard-boundary:"
    m["content_hash"] += hashlib.sha256(json.dumps(m, sort_keys=True).encode()).hexdigest()
    return m


def case_map_name(case):
    return "../bar-opening/pressure-v2/pressure-v2-map.json" if case["guarded_side"] == 0 else MIRROR_MAP.name


def plan_metal(catalog, plan):
    return sum(catalog["unit_catalog"][j["definition"]]["metal_cost"] for j in plan)


def build_case(base, case, catalog):
    cfg = copy.deepcopy(base)
    cfg["name"] = f"ACH-1197 {case['id']}"
    cfg["seed"] = SEED
    cfg["max_ticks"] = HORIZON
    cfg["catalog_path"] = "../bar-opening/wind-inputs/catalog.json"
    cfg["map_path"] = case_map_name(case)
    cfg["adaptive_energy"] = {"wind_contract_path": "../bar-opening/wind-inputs/wind-contract.json"}
    cfg["capture_replay"] = True
    cfg["full_rate_replay"] = True
    # Keep builder utility and adaptive construction, with the exact authored force.
    cfg["continued_production"] = False
    guarded, other = case["guarded_side"], 1 - case["guarded_side"]
    plans = [None, None]
    plans[guarded] = builder_plan(guarded, case["escorts"], forward_site(case))
    plans[other] = harasser_plan(other, case["harassers"])
    cfg["plans"] = plans
    # The shared ledger covers the larger declared plan; force size is separately
    # fixed by continued_production=false and checked in the actual host preview.
    most = max(plan_metal(catalog, p) for p in plans)
    cfg["investment_limit"] = {"energy": 100000, "metal": most + 100}
    safety = dict(SAFETY)
    if case["id"] == "guard-mirror-crowded":
        # protected_sites::combat_value uses metal+energy/60 at full health.
        # A floor above every two-unit subset requires the authored third
        # escort; production of three alone is not selection of three.
        values = sorted(catalog["unit_catalog"][name]["metal_cost"]
                        + catalog["unit_catalog"][name]["energy_cost"] / 60
                        for name in case["escorts"])
        safety["min_escort_value"] = sum(values[1:]) + values[0] * 0.5
    econ = cfg["adaptive_economy"]
    econ.update(max_expansions=case["max_expansions"], max_defenses=0, max_power_topups=0, safety=safety)
    econ.pop("risk_priced_continuation", None)
    return cfg


# ------------------------------------------------------------------ prospective checks (pure geometry)
def prospective(case, cfg, catalog):
    """Return (failures, facts). Facts are the exact numbers the post-run gate will use; failures are launch refusals."""
    fail, facts = [], {}
    site = forward_site(case)
    guarded = case["guarded_side"]
    home = HOME[guarded]
    stats = {u: unit_stats(catalog, u) for u in set(case["escorts"]) | set(case["harassers"]) | {"armflea"}}
    longest = max(stats[u]["range"] for u in case["escorts"])
    shortest = min(stats[u]["range"] for u in case["escorts"])
    facts["site"] = list(site)
    facts["site_radius"] = site_radius(site)
    facts["scope_radius_mixed"] = guard_scope_radius(site, longest)
    facts["scope_radius_short_only"] = guard_scope_radius(site, shortest)
    facts["escort_ranges"] = sorted({stats[u]["range"] for u in case["escorts"]})
    facts["threat_ranges"] = sorted({stats[u]["range"] for u in case["harassers"]})
    if case["role"] == "guard":
        if len(facts["escort_ranges"]) < 2:
            fail.append("escorts do not have mixed weapon ranges")
        if not max(facts["threat_ranges"]) > min(facts["escort_ranges"]):
            fail.append("no local threat outranges the shortest-range guard")
        if not facts["scope_radius_short_only"] < facts["scope_radius_mixed"]:
            fail.append("mixed ranges do not widen the scope beyond the short-range scope")
        if not math.dist(site, home) > SAFETY["home_radius"]:
            fail.append("forward site is inside the home radius, so no forward escort rule applies")
        if cfg["adaptive_economy"]["max_expansions"] != 1:
            fail.append("a guard case needs exactly one adaptive expansion")
    else:
        if cfg["adaptive_economy"]["max_expansions"] != 0:
            fail.append("the raid control must carry no expansion (and so no construction-security guard)")
    enemy_base = [reflect(p) if guarded == 1 else p for p in ((3328, 3328), (3512, 3064), (3160, 3064), (2976, 3360))]
    nearest = min(math.dist(site, p) for p in enemy_base)
    facts["enemy_base_nearest_distance"] = round(nearest, 3)
    if not nearest > facts["scope_radius_mixed"] + 1:
        fail.append("the distant team-known target is not outside the widest guard scope")
    # Legal knowledge of it: no own static sight from the start reaches it; only the scout's travel can.
    start_sight = max(stats[u]["sight"] for u in set(case["escorts"]) | {"armflea"})
    facts["own_start_to_enemy_base"] = round(math.dist(home, enemy_base[0]), 3)
    if not facts["own_start_to_enemy_base"] > start_sight:
        fail.append("the enemy base is visible from the own start, so the distant contact needs no scout")
    facts["legal_contact_sources"] = {"line_of_sight": "own unit sight_distance, catalog: " + ", ".join(
        f"{u}={stats[u]['sight']:g}" for u in sorted(stats) if u in case["escorts"] or u == "armflea"),
        "radar": "only from an own radar structure; none is planned", "referee": "never a legal contact source"}
    plans = cfg["plans"]
    for side, p in enumerate(plans):  # shape adaptive_energy needs, or shared preparation refuses before any guard exists
        fail += [f"side {side} plan: {f}" for f in preparation_shape(p)]
    produced = [[j["definition"] for j in p if j["kind"] == "produce"] for p in plans]
    facts["declared_production"] = produced
    facts["escort_selection_note"] = (
        "construction demand is 70 (protected_sites.rs:447) and, per the ACH-1195 review of fill_combat, two healthy armpw "
        "(source value 69 each) already satisfy it, so produced != selected: the gate requires the SELECTED count to be "
        f"observed ({case['selected_members_required']})")
    facts["metal_limit"] = cfg["investment_limit"]["metal"]
    for side, p in enumerate(plans):
        # DECLARED-plan slack only: adaptive energy rewrites the effective plan, so whether continued production
        # appends units can be decided only by root's `--preview` (check_preview), never by this pure check.
        facts[f"declared_metal_slack_side{side}"] = cfg["investment_limit"]["metal"] - plan_metal(catalog, p)
    return fail, facts


def check_preview(preview, case):
    """Root-run Stage-0 invariants on a schema-1 `ach-opening --preview` of the exact case file (never on the declared
    plan). Returns failure strings; a nonempty list means the case is not launched."""
    fail = []
    sides = preview.get("sides", [])
    if preview.get("schema_version") != 1 or [s.get("side") for s in sides] != [0, 1]:
        return ["preview must be schema 1 with sides 0 and 1"]
    declared = {0: None, 1: None}
    guarded = case["guarded_side"]
    declared[guarded] = ["armck", "armflea"] + list(case["escorts"])
    declared[1 - guarded] = list(case["harassers"])
    for side, record in enumerate(sides):
        boot, host = record["bootstrap_jobs"], record["host_jobs"]
        if host != boot:
            fail.append(f"side {side}: continued production changed the queue ({len(boot)} -> {len(host)} jobs)")
        made = [j["definition"] for j in boot if j["kind"] == "produce"]
        if made != declared[side]:
            fail.append(f"side {side}: effective production {made} != declared {declared[side]}")
        if any(j["definition"] in ("armllt", "armhlt", "armrl", "armdl", "armguard") for j in boot + host):
            fail.append(f"side {side}: a defense structure is in the effective plan")
        if any(not all(0 <= a < i for a in j["after"]) for i, j in enumerate(boot)):
            fail.append(f"side {side}: bootstrap dependencies are not backward/acyclic")
        mexes = [i for i, j in enumerate(boot) if j["definition"] == "armmex"]
        if mexes != [0]:
            fail.append(f"side {side}: exactly one scripted extractor, at index 0, is required (got {mexes})")
    return fail


# ------------------------------------------------------------------ the post-run gate
# Opening replays nest the real missions: the top-level DecisionRecord has mission None; the child platoon records live
# in decision.team.platoons[*].decision, and the FINAL reauthorized commands are the top-level `issued` list
# (opening/runner.rs reauthorizes before it appends). Child platoon_plan events retain stage and squad role;
# carry those deduplicated reports forward and join squad_owners to the final proposal owner.
CURRENT_VISIBILITY = ("line_of_sight", "radar", "sonar")  # Contact::current(); ghost / remembered are not current
SCOUTS = ("armflea",)  # excluded from combat guard value and allocation (scout_definitions)
STATUS_EXIT = {"pass": 0, "fail": 1, "unsuitable": 3, "malformed": 4}


class Malformed(ValueError):
    pass


def _id(value):
    return str(value)


def _tick(value):
    return value if isinstance(value, int) else int(value["0"]) if isinstance(value, dict) else int(value)


def _pt(p):
    return (float(p["x"]), float(p["z"]))


def _region(r):
    return _pt(r["center"]), float(r["radius"])


def validate_result(result):
    """Counters must be present: a missing rejection counter is malformed, never zero."""
    if not isinstance(result, dict) or type(result.get("rejected_actions")) is not int:
        raise Malformed("result.rejected_actions missing or not an integer")
    sides = result.get("sides")
    if not isinstance(sides, list) or not sides:
        raise Malformed("result.sides missing")
    for s in sides:
        if type(s.get("rejected")) is not int or type(s.get("unresolved")) is not int:
            raise Malformed("result.sides[*].rejected/unresolved missing or not integers")


def _frames(replay, side):
    """tick -> {"own": id -> unit, "contacts": id -> contact}; own = the focal actor's view only."""
    out = {}
    for frame in replay.get("frames", []):
        entry = {"own": {}, "contacts": {}}
        for actor in frame.get("actors", []):
            if actor.get("side") == side:
                entry["own"] = {_id(u["id"]): u for u in actor.get("units", [])}
                entry["contacts"] = {_id(c["id"]): c for c in actor.get("contacts", [])}
        out[_tick(frame["tick"])] = entry
    return out


def _unit_table(frames):
    table = {}
    for entry in frames.values():
        for uid, u in entry["own"].items():
            table.setdefault(uid, {"definition": u.get("definition"), "range": float(u.get("range", 0.0))})
    return table


def _records(replay, side):
    return sorted((d for d in replay.get("decisions", []) if d.get("side") == side), key=lambda d: _tick(d["tick"]))


def _children(record):
    for p in (record.get("team") or {}).get("platoons", []):
        mission = (p.get("decision") or {}).get("mission")
        if mission:
            yield p.get("platoon"), mission


def _planner_reports(records):
    """Carry event-deduplicated child planner reports by exact mission and platoon.

    The runtime emits platoon_plan only on change. Squad owners identify which
    current role owns a final proposal; physical arrival never grants scope.
    """
    current, rows = {}, {}
    for rec in sorted(records, key=lambda r: _tick(r["tick"])):
        for child in (rec.get("team") or {}).get("platoons", []):
            decision = child.get("decision") or {}
            mission = decision.get("mission")
            if not mission:
                continue
            key = (child.get("platoon"), _key(mission))
            for event in decision.get("events", []):
                if event.get("event") != "platoon_plan":
                    continue
                detail = event.get("detail")
                try:
                    report = json.loads(detail) if isinstance(detail, str) else detail
                    if isinstance(report, dict) and _key(report.get("mission") or {}) == _key(mission):
                        current[key] = report
                except (ValueError, KeyError, TypeError):
                    continue
            report = current.get(key)
            roles = {o.get("owner"): next((sq.get("role") for sq in (report or {}).get("squads", [])
                                          if sq.get("squad") == o.get("squad")), None)
                     for o in child.get("squad_owners", [])}
            rows[(_tick(rec["tick"]), *key)] = {"stage": (report or {}).get("stage"), "roles": roles}
    return rows


def _narrow_hold(m):
    if m.get("kind") != "hold" or m.get("success", {}).get("kind") != "occupy_until":
        return None
    site, r_occ = _region(m["success"]["region"])
    _, r_auth = _region(m["region"])
    return (site, r_occ, r_auth) if r_occ < r_auth - 1 else None


def _key(m):
    return (_id(m["id"]), m.get("revision"))


def _members(record, platoon):
    return [_id(a["unit"]) for a in (record.get("team") or {}).get("assignments", [])
            if a.get("platoon") == platoon and str(a.get("state", "")).lower() == "assigned"]


def _final_commands(record):
    """(proposal, owner_status) for every FINAL combat_intent. owner_status: ok | stale | unverified."""
    owners = {_id(o["unit"]): o for o in record.get("ownership", [])}
    for p in record.get("issued", []):
        c = p.get("command", {})
        if c.get("kind") != "combat_intent" or not p.get("mission"):
            continue
        o = owners.get(_id(c["unit"]))
        if o is None:
            status = "unverified"
        else:
            status = "ok" if (o.get("owner") == p.get("owner") and o.get("epoch") == p.get("epoch")) else "stale"
        yield p, status


def _weapon_range(catalog, identity):
    try:
        return unit_stats(catalog, identity)["range"] if catalog and identity else 0.0
    except KeyError:
        return 0.0


def analyze(case, result, replay, catalog=None):
    """Classify one finished native run. `pass` (boundary respected in a case that created its conditions), `fail`
    (violation there) or `unsuitable` (conditions or evidence missing; never a pass, never retuned)."""
    validate_result(result)
    side = case["guarded_side"]
    unsuitable, failures, report = [], [], {"case": case["id"], "role": case["role"]}
    if result["rejected_actions"] or any(s["rejected"] or s["unresolved"] for s in result["sides"]):
        unsuitable.append("defect")
    frames = _frames(replay, side)
    if not frames:
        return {"status": "unsuitable", "reasons": unsuitable + ["no_replay_frames"], "failures": [], "report": report}
    ticks = sorted(frames)
    table = _unit_table(frames)
    records = _records(replay, side)
    report["sample_stride"] = replay.get("sample_stride", 1)
    if case["role"] == "raid_control":
        return _raid_control(case, records, frames, unsuitable, report)
    planner_rows = _planner_reports(records)
    guards = {}
    for rec in records:
        for pid, m in _children(rec):
            narrow = _narrow_hold(m)
            if not narrow:
                continue
            g = guards.setdefault((_key(m), pid), {"site": narrow[0], "occupy": narrow[1], "authority": narrow[2],
                                                  "first": _tick(rec["tick"]), "last": _tick(rec["tick"]),
                                                  "timeline": {}})
            g["last"] = _tick(rec["tick"])
            members = _members(rec, pid)
            combat = [u for u in members if u in table and table[u]["range"] > 0
                      and table[u]["definition"] not in SCOUTS]
            ranges = sorted({table[u]["range"] for u in combat})
            reach = max(ranges) if ranges else 0.0
            planner = planner_rows.get((_tick(rec["tick"]), pid, _key(m)), {})
            owners = {_id(o["unit"]): o.get("owner") for o in rec.get("ownership", [])}
            guard_members = [u for u in combat if planner.get("stage") in ("screen", "engaged") and
                             planner.get("roles", {}).get(owners.get(u)) in ("screen", "cover_left", "cover_right")]
            g["timeline"][_tick(rec["tick"])] = {"members": combat, "guard_members": guard_members, "ranges": ranges,
                                                 "complete": all(u in table for u in members),
                                                 "scope": g["occupy"] + max(reach, MIN_LEASH),
                                                 "planner": planner_rows.get((_tick(rec["tick"]), pid, _key(m)), {})}
    report["guard_missions"] = [{"mission": list(k[0]), "platoon": k[1], "site": list(v["site"]),
                                 "occupy_radius": v["occupy"], "authority_radius": v["authority"],
                                 "first_tick": v["first"], "last_tick": v["last"]} for k, v in guards.items()]
    if not guards:
        return {"status": "unsuitable", "reasons": unsuitable + ["no_narrow_hold_guard"], "failures": [], "report": report}
    expected = tuple(forward_site(case))
    if not any(math.dist(g["site"], expected) < 1.0 for g in guards.values()):
        failures.append("guard_site_is_not_the_registered_forward_node")
    required = case.get("selected_members_required", 0)
    cond = {"guard_arrived": False, "occupation_command": False, "joint_mixed_threat_distant": False,
            "selected_members": 0, "joint_boundary_crowding": False}
    parts = {"mixed": False, "threat": False, "distant": False}
    audits = []
    for (key, pid), g in guards.items():
        stamps = sorted(g["timeline"])

        def at(tick, stamps=stamps, g=g):
            earlier = [t for t in stamps if t <= tick]
            return g["timeline"][earlier[-1]] if earlier else None
        arrival = {}
        for f in ticks:
            e = at(f) if g["first"] <= f <= g["last"] else None
            if e:
                for u in e["members"]:
                    unit = frames[f]["own"].get(u)
                    if unit and math.dist(_pt(unit["position"]), g["site"]) <= g["occupy"]:
                        arrival.setdefault(u, f)
        cond["guard_arrived"] |= bool(arrival)
        counts = {"occupation": 0, "transit": 0, "stale_owner": 0, "unverified_owner": 0, "unverified_scope": 0,
                  "unverified_contact_legality": 0, "verified_target_checks": 0}
        transit_excess = 0.0
        for rec in records:
            t = _tick(rec["tick"])
            if not g["first"] <= t <= g["last"]:
                continue
            for p, owner in _final_commands(rec):
                if (_id(p["mission"]["id"]), p["mission"].get("revision")) != key:
                    continue
                c = p["command"]
                if owner != "ok":
                    counts["stale_owner" if owner == "stale" else "unverified_owner"] += 1
                    continue
                e = at(t)
                if e is None or not e["complete"] or not e["ranges"]:
                    counts["unverified_scope"] += 1
                    continue
                scope = e["scope"]
                u = _id(c["unit"])
                if u not in e["members"]:
                    counts["unverified_scope"] += 1
                    continue
                planner = e["planner"]
                role = planner.get("roles", {}).get(p.get("owner"))
                if role is None or planner.get("stage") is None:
                    counts["unverified_scope"] += 1
                    continue
                occupation = role in ("screen", "cover_left", "cover_right") and planner["stage"] in ("screen", "engaged")
                if not occupation:  # retained Transit/Regroup/Withdraw role keeps broad authority
                    counts["transit"] += 1
                    if c.get("destination") is not None:
                        transit_excess = max(transit_excess, math.dist(_pt(c["destination"]), g["site"]) - scope)
                    continue
                frame = frames.get(t)
                if frame is None or any(member not in frame["own"] for member in e["members"]):
                    counts["unverified_scope"] += 1
                    if (c.get("target") or {}).get("kind") == "entity":
                        counts["unverified_contact_legality"] += 1
                    continue
                present_ranges = [float(frame["own"][member]["range"]) for member in e["members"]
                                  if frame["own"][member].get("active", True)]
                if not present_ranges:
                    counts["unverified_scope"] += 1
                    continue
                scope = g["occupy"] + max(max(present_ranges), MIN_LEASH)
                counts["occupation"] += 1
                cond["occupation_command"] = True
                if c.get("destination") is not None and math.dist(_pt(c["destination"]), g["site"]) > scope + 1.0:
                    failures.append(f"command_destination_outside_scope@{t}")
                target = c.get("target")
                if target and target.get("kind") == "entity":
                    frame = frames.get(t)
                    if frame is None:  # sampled replay: no exact actor snapshot at this tick
                        counts["unverified_contact_legality"] += 1
                        continue
                    counts["verified_target_checks"] += 1
                    contact = frame["contacts"].get(_id(target["unit"]))
                    if contact is None or contact.get("visibility") not in CURRENT_VISIBILITY:
                        failures.append(f"target_not_current_actor_contact@{t}")
                    elif math.dist(_pt(contact["position"]), g["site"]) > scope + 1.0:
                        failures.append(f"focus_on_distant_contact@{t}")
        # one active interval: the conditions must hold TOGETHER at one exact sampled frame
        excess, over, fired, silent = 0.0, [], 0, 0
        previous = None
        for f in ticks:
            e = at(f) if g["first"] <= f <= g["last"] else None
            if e is None:
                previous = f
                continue
            present = [u for u in e["guard_members"] if u in frames[f]["own"] and frames[f]["own"][u].get("active", True)]
            active_ranges = [float(frames[f]["own"][u]["range"]) for u in e["members"]
                             if u in frames[f]["own"] and frames[f]["own"][u].get("active", True)]
            scope_at_frame = g["occupy"] + max(max(active_ranges, default=0), MIN_LEASH)
            roles = e["planner"].get("roles", {}).values()
            occupation_role = e["planner"].get("stage") in ("screen", "engaged") and any(
                role in ("screen", "cover_left", "cover_right") for role in roles)
            cond["selected_members"] = max(cond["selected_members"], len(present))
            rngs = sorted({float(frames[f]["own"][u]["range"]) for u in present})
            mixed = len(rngs) >= 2
            current = [c for c in frames[f]["contacts"].values() if c.get("visibility") in CURRENT_VISIBILITY]
            threat = False
            for c in current:
                crange = _weapon_range(catalog, c.get("identity"))
                d = math.dist(_pt(c["position"]), g["site"])
                if crange > 0 and rngs and d <= scope_at_frame + crange and crange > rngs[0]:
                    before = frames[previous]["contacts"].get(_id(c["id"])) if previous is not None else None
                    if before is not None and before.get("visibility") in CURRENT_VISIBILITY and math.dist(_pt(before["position"]), g["site"]) > d:
                        threat = True  # damaging, outranges the shortest guard, and is closing on the site
            distant = any(math.dist(_pt(c["position"]), g["site"]) > scope_at_frame + _weapon_range(catalog, c.get("identity")) + 1.0
                          for c in current)
            parts["mixed"] |= mixed
            parts["threat"] |= threat
            parts["distant"] |= distant
            cond["joint_mixed_threat_distant"] |= mixed and threat and distant and occupation_role
            if required >= 3 and len(present) >= required and occupation_role:
                # Registered geometric condition, independent of whether any
                # physical excursion or command violation was observed.
                near = [u for u in present if abs(math.dist(_pt(frames[f]["own"][u]["position"]), g["site"]) - scope_at_frame) <= 64.0]
                crowded = any(math.dist(_pt(frames[f]["own"][u]["position"]), _pt(frames[f]["own"][v]["position"])) <=
                              float(catalog["unit_catalog"][frames[f]["own"][u]["definition"]]["simulation"]["radius"]) +
                              float(catalog["unit_catalog"][frames[f]["own"][v]["definition"]]["simulation"]["radius"]) + 64.0
                              for i, u in enumerate(near) for v in near[i + 1:]) if catalog else False
                cond["joint_boundary_crowding"] |= mixed and threat and distant and crowded
            for u in present:  # physical samples only while the unit is a selected member
                off = math.dist(_pt(frames[f]["own"][u]["position"]), g["site"]) - scope_at_frame
                excess = max(excess, off)
                if off > BODY_ALLOWANCE:
                    over.append(f)
            if previous is not None and at(previous) is not None:
                for u in present:
                    ua, ub = frames[previous]["own"].get(u), frames[f]["own"][u]
                    sa, sb = (ua or {}).get("shots_fired"), ub.get("shots_fired")
                    if ua is None or not isinstance(sa, list) or not isinstance(sb, list):
                        continue
                    if any(c.get("identity") is not None and c.get("visibility") in CURRENT_VISIBILITY
                           and math.dist(_pt(ua["position"]), _pt(c["position"])) <= float(ua["range"])
                           for c in frames[previous]["contacts"].values()):
                        if sum(sb) > sum(sa):
                            fired += 1
                        else:
                            silent += 1
            previous = f
        audits.append({"mission": list(key), "platoon": pid, "commands": counts,
                       "transit_destination_excess_over_scope": round(transit_excess, 3),
                       "physical": {"sampled_max_excess_over_scope": round(excess, 3),
                                    "sampled_frames_over_allowance": over[:20],
                                    "note": "samples only while a selected member; a physical excursion is NOT a "
                                            "command-scope violation and never changes the verdict"},
                       "opportunity_shot_cooccurrence": {"intervals_with_shots": fired, "intervals_without_shots": silent,
                                                         "note": "co-occurrence of a current in-range contact and "
                                                                 "shots; not proof of targeting, suppression or "
                                                                 "preserved fire"}})
    report["audits"] = audits
    report["conditions"] = dict(cond, parts=parts, selected_members_required=required)
    for name in ("guard_arrived", "occupation_command", "joint_mixed_threat_distant"):
        if not cond[name]:
            unsuitable.append(f"conditions_not_created:{name}")
    if required >= 3 and not cond["joint_boundary_crowding"]:
        unsuitable.append("conditions_not_created:joint_boundary_crowding")
    if cond["selected_members"] < required:
        unsuitable.append(f"conditions_not_created:selected_members<{required}")
    unknown_scope = sum(a["commands"]["unverified_scope"] + a["commands"]["unverified_owner"] for a in audits)
    if unknown_scope and not failures:
        unsuitable.append(f"scope_or_owner_unverified:{unknown_scope}")
    unverified = sum(a["commands"]["unverified_contact_legality"] for a in audits)
    if unverified and not failures:
        unsuitable.append(f"contact_legality_unverified:{unverified}")
    if unsuitable and not failures:
        return {"status": "unsuitable", "reasons": unsuitable, "failures": [], "report": report}
    return {"status": "fail" if failures else "pass", "reasons": unsuitable, "failures": sorted(set(failures)),
            "report": report}


def _raid_control(case, records, frames, unsuitable, report):
    """Control only: no narrow Hold guard may exist, a Raid must exist and issue a FINAL pursuit command on a current
    contact verified at the exact command tick. It proves no benefit."""
    raids, verified, unverified, narrow = set(), 0, 0, False
    for rec in records:
        for _, m in _children(rec):
            narrow |= _narrow_hold(m) is not None
            if m.get("kind") == "raid":
                raids.add(_key(m))
        for p, owner in _final_commands(rec):
            c = p["command"]
            if owner != "ok" or (_id(p["mission"]["id"]), p["mission"].get("revision")) not in raids:
                continue
            target = c.get("target") or {}
            if c.get("pursuit") and target.get("kind") == "entity":
                frame = frames.get(_tick(rec["tick"]))
                if frame is None:
                    unverified += 1
                elif (frame["contacts"].get(_id(target["unit"])) or {}).get("visibility") in CURRENT_VISIBILITY:
                    verified += 1
    report.update(raid_missions=len(raids), verified_pursuit_commands=verified, unverified_pursuit_commands=unverified,
                  hold_guard_present=narrow)
    if narrow:
        return {"status": "fail", "reasons": unsuitable, "failures": ["control_contains_a_narrow_hold_guard"], "report": report}
    if not raids:
        unsuitable.append("conditions_not_created:no_raid")
    elif not verified:
        unsuitable.append("contact_legality_unverified" if unverified else "conditions_not_created:no_pursuit_on_current_contact")
    if unsuitable:
        return {"status": "unsuitable", "reasons": unsuitable, "failures": [], "report": report}
    return {"status": "pass", "reasons": [], "failures": [], "report": report}


# ------------------------------------------------------------------ outputs
CRITERIA_TEXT = """# ACH-1197 guard-boundary acceptance criteria (written before any native observation of these cases)

These criteria classify what a run produced. They never retune a case. A case that does not create its conditions
stays recorded as `unsuitable` and is not renamed, reseeded, re-planned or re-run. Static inputs and this pure gate
support no pressure, success, benefit or training claim. Old ACH-1179/1184/1168 cases and contracts are untouched
and unreused.

## Why this host

Only the opening construction-security path creates a Hold whose occupation circle (radius = min(escort_radius,
authority headroom) = 320 at the forward node) is narrower than its movement authority (map-centre circle, radius
hypot(4096, 4096) = 5792.6). Platoon scenarios use occupation == region, so they cannot exercise the ACH-1164
boundary. Host: `ach-opening --scenario CASE --out DIR` of a NEW frozen build, `capture_replay` true and
`full_rate_replay` true. Root independently qualifies capture-on/off parity before spending the finite case budget.

## Cases (registered in qualification-proposal.json; seed 1197, horizon 6000)

1. `guard-hold-local-distant`: side 0 guards the forward node (1920,768) with armpw (range 180) and armrock (475). Side 1
   fields armpw and armrock (local threat outranging the short guard). Distant team-known target: side 1's base,
   learnable only through the armflea scout's line of sight.
2. `guard-mirror-crowded`: the point-reflected map and plans; side 1 requests armpw, armpw, armrock at (2176,3328).
   Its guard-value floor is the largest two source `metal+energy/60` values plus half the smallest, requiring all
   three healthy escorts rather than allowing two Pawns to satisfy the request. Actual selection and boundary
   occupancy still require the native gate; side 0 is the harasser.
3. `raid-pursuit-control`: case 1 with `max_expansions = 0`: no forward project, so no narrow Hold guard exists, and a
   Raid on a legal contact must remain free to pursue.

## Prospective checks (`guard_boundary.py check`, before any call)

Source-backed numbers come from the frozen BAR catalog: armpw 180, armrock 475, armflea 140, sight 429/380/600.
Scope radius = occupation radius + max(longest guard weapon, 90) (`platoon_plan.rs guard_scope`, MIN_LEASH 90):
mixed escorts = 320 + 475 = 795, short-only = 320 + 180 = 500. Checks: mixed weapon ranges (>= 2 distinct), a local
threat that outranges the shortest guard, the enemy base farther than the widest scope, the enemy base outside every
own start sight (so contact needs the scout, a legal LineOfSight source; the referee is never a source), forward node
outside the home radius, case relations (case 3 differs from case 1 only in name and `max_expansions`). Declared metal
slack is reported only. Explicit `continued_production=false` preserves builder work while disabling queue augmentation.
Root must still verify the exact effective program with `--preview` (`guard_boundary.check_preview`: host jobs == bootstrap jobs,
effective production census == declared, no defense structure, acyclic jobs, one scripted extractor). This author ran
no preview, so effective-plan feasibility is UNKNOWN until root does. Every declared plan must also have the shape adaptive_energy
demands (`preparation_shape`, from `opening/energy.rs`): mex first, a lab, a power step before it AND one listed after
it; a plan without the later slot is refused by shared preparation before any guard could exist.

## Native gates (`guard_boundary.py gate CASE RUN_DIR`, reading `result.json`, `replay.json`, `manifest.json`)

Record shape. Opening decision records have top-level `mission = None`. Missions are read from
`decision.team.platoons[*].decision.mission`; commands are the TOP-LEVEL final `issued` list (child `issued` may hold
superseded proposals and is never used). A proposal counts only if its `owner`/`epoch` equals the record's `ownership`
entry for that unit (`stale` and `unverified` are counted and excluded, never graded). A guard mission is a child
mission of kind `hold` with `success.kind == occupy_until` whose occupation radius is strictly inside its authority.

- **B0 binding and defects.** `manifest.json` must show the registered case (name, seed, horizon, capture flag, ordered
  plan shape) and an `executable_identity`; otherwise exit 4 `malformed`. Missing `rejected_actions`, `rejected` or
  `unresolved` counters are `malformed`, never zero. Nonzero counters are `unsuitable:defect`.
  Result and replay must also have schema 1, the registered name/seed and full registered terminal tick. Full-rate
  replay must retain every ordered tick 0..max_ticks exactly once, with stride 1. Decision sides/ticks must be valid;
  the final observe-only record may exist at max_ticks only with empty issued commands. Root binds output hashes to
  the owned invocation separately: equal metadata alone does not establish process provenance.
- **B1 identity.** A guard mission exists at the registered forward node: else `unsuitable:no_narrow_hold_guard` or
  `fail:guard_site_is_not_the_registered_forward_node`.
- **B2 bound per command tick.** For each command the scope is rebuilt from the CURRENT members: the record's
  `team.assignments` (state assigned, platoon = the guard's) intersected with units seen in the replay, excluding scouts
  and non-armed units; scope = occupation radius + max(longest CURRENT member range, 90). A long-range unit that joined
  later, died, or never emitted a command is handled by membership, not by lifetime union. Range/liveness uses an
  exact command-tick actor frame; an absent frame is unverified_scope, not a retained-lifetime substitute. An unknown member makes the
  command `unverified_scope` (excluded). The prospective 795/500 figures are design facts, never the grading bound.
- **B3 occupation versus transit.** Child `platoon_plan` events retain stage and per-squad role. Carry changed
  reports forward by exact mission key/platoon, join `squad_owners.owner` to final proposal owner. Only Screen/Cover
  roles in screen/engaged stages use the narrow scope. Transit/Regroup/Withdraw keep broad movement authority,
  even after physical arrival. Missing planner/owner evidence is unsuitable, never inferred from position.
- **B4 emitted command scope (verdict).** For occupation commands: any `destination` must lie within the B2 scope (+1).
  An entity `target` needs an EXACT-tick actor snapshot. Replay frames are sampled (stride = ceil(horizon/1500), 4 at
  6000) by default, but these NEW cases request `full_rate_replay=true` (root must prove on/off behavior parity).
  If an exact command-tick actor frame is nevertheless absent, those commands are counted
  `unverified_contact_legality` and are neither violations nor passes. Where a frame exists the target must be a current
  contact (`line_of_sight`/`radar`/`sonar`; ghost and remembered are not current) and its actor-estimated position must
  be within scope (+1 numerical tolerance), as planner `focusable` checks. Position uncertainty does not widen scope,
  else `fail:target_not_current_actor_contact` / `fail:focus_on_distant_contact`. If no failure was found but any
  command was unverified the case is `unsuitable:contact_legality_unverified:N`, never `pass`.
- **B5 conditions, jointly.** At ONE sampled frame inside the active guard interval: simultaneously mixed live ranges
  among present selected members; a current identified opponent with a source-backed weapon range that outranges the
  shortest present guard, lies within scope + its range of the site, and is closer to the site than at the previous
  retained frame (approach); and a current distant contact outside scope + its range. Any component alone is only
  reported (`conditions.parts`). The crowded case additionally requires >=3 selected simultaneous members and a
  pair within 64 world units of their scope boundary and within sum(source body radii)+64 of each other at that SAME
  mixed/threat/distant frame; otherwise joint_boundary_crowding is unsuitable. Also needed: a sampled arrival, one graded occupation command, and
  `selected_members >= selected_members_required` (2, 3, 0). PRODUCED is not SELECTED: the construction demand is 70 and
  two armpw already satisfy it, so a third produced unit need not be a guard. The crowded case is graded on observed
  simultaneous selected members; boundary-adjacent crowding geometry is not asserted. Missing conditions are
  `unsuitable:conditions_not_created:<name>`.
- **B6 physical, reported separately.** Sampled distance minus scope for selected members only, frames above the
  32-unit allowance. A physical excursion is never a command violation. No bound is claimed for samples between frames.
- **B7 shots, reported only.** Intervals with a current identified contact inside a selected member's range and whether
  its cumulative shots rose: co-occurrence only, not proof of targeting, suppression or preserved fire.

Raid control. `pass` only if no child mission is a narrow Hold, a child Raid mission exists, and a FINAL owned `combat_intent`
with `pursuit` targets an entity that is a current contact in the exact-tick frame. Pursuit commands without an exact frame
are `unsuitable:contact_legality_unverified`. A control proves no benefit.

Exit codes: 0 pass, 1 fail, 3 unsuitable, 4 malformed. Root must parse `status`; exit 0 is the only qualification-compatible
code, and the verdict echoes the gate and criteria hashes, the case config hash and the run's executable identity.

## What this cannot establish

The narrow Hold exists only until a real frame is seen: `protected_sites.rs` then converts it to Defend of the builder
(and later the completed asset). Whether local pressure and a distant scout contact coexist inside that window is UNKNOWN
and the harasser has no staging or delayed release; many runs will honestly be `unsuitable`. Exact-tick contact legality
needs a retained exact snapshot that the sampled replay does not provide; root must decide whether a bounded evidence path is
warranted before spending calls, and no extra call may be made just to learn that it was absent.

## Verdict meaning

`pass` = boundary respected in a case that created its conditions with verified evidence. `fail` = a verified violation.
`unsuitable` = conditions or evidence never arose. Three finite calls give a diagnostic, not a distribution; they cannot show
that historical losses are prevented or that guard play is better.
"""


def build():
    catalog = load(CATALOG)
    base = load(BASE)
    write(MIRROR_MAP, dump(build_mirror_map()))
    cases = []
    for row in CASE_ROWS:
        cfg = build_case(base, row, catalog)
        path = HERE / row["file"]
        write(path, dump(cfg))
        _, facts = prospective(row, cfg, catalog)
        cases.append(dict(row, config_sha256=sha(path), prospective=facts))
    write(CRITERIA, CRITERIA_TEXT)
    proposal = {
        "format": "guard-boundary-qualification-proposal", "schema_version": 1, "criteria_version": CRITERIA_VERSION,
        "budget": {"max_native_calls": 3, "max_captures": 3, "one_process_at_a_time": True,
                   "note": "root registers and freezes a NEW contract; no ACH-1179/1184 budget is reused"},
        "host": "ach-opening --scenario CASE --out DIR (new frozen build)",
        "inputs": {"base_example": {"path": "../bar-opening/expansion/open-protected.json", "sha256": sha(BASE)},
                   "catalog": {"path": "../bar-opening/wind-inputs/catalog.json", "sha256": sha(CATALOG)},
                   "wind_contract": {"path": "../bar-opening/wind-inputs/wind-contract.json", "sha256": sha(WIND)},
                   "map_side0": {"path": "../bar-opening/pressure-v2/pressure-v2-map.json", "sha256": sha(V2_MAP)},
                   "map_side1_mirror": {"path": MIRROR_MAP.name, "sha256": sha(MIRROR_MAP)}},
        "acceptance_criteria": {"path": CRITERIA.name, "sha256": sha(CRITERIA)},
        "gate_identity": {"path": Path(__file__).name, "sha256": sha(Path(__file__))},
        "root_preflight": ["freeze a NEW ach-opening build and pin its sha256 (a mutable Cargo target is refused)",
                           "root verifies full_rate_replay capture-on/off semantic parity; exact command-tick actor frames required",
                           "per case: `ach-opening --preview CASE` then guard_boundary.check_preview must return []",
                           "run each case once: `ach-opening --scenario CASE --out DIR`, then "
                           "`python -I guard_boundary.py gate CASE_ID DIR`",
                           "never re-run, reseed or re-plan a case after its first observation"],
        "cases": cases,
        "not_claimed": ["pressure was created", "the guard boundary prevents historical losses", "any training benefit",
                        "native feasibility: no preview or World was run for these inputs"],
    }
    write(MANIFEST, dump(proposal))
    return proposal


def check():
    problems = []
    catalog = load(CATALOG)
    base = load(BASE)
    manifest = load(MANIFEST)
    pins = manifest["inputs"]
    for name, entry in pins.items():
        path = (HERE / entry["path"]).resolve()
        if not path.is_file() or sha(path) != entry["sha256"]:
            problems.append(f"{name}: missing or bytes differ from the pinned hash")
    if sha(Path(__file__)) != manifest.get("gate_identity", {}).get("sha256"):
        problems.append("guard gate differs from the proposal source hash")
    if sha(CRITERIA) != manifest["acceptance_criteria"]["sha256"]:
        problems.append("acceptance-criteria.md differs from the pinned hash")
    if len(manifest["cases"]) != 3 or manifest["budget"]["max_native_calls"] != 3:
        problems.append("the proposal must register exactly three cases and three calls")
    captures = 0
    for case in manifest["cases"]:
        cfg_path = HERE / case["file"]
        captures += bool(cfg_path.is_file() and load(cfg_path).get("capture_replay"))
    if captures > manifest["budget"]["max_captures"]:
        problems.append(f"{captures} capturing cases exceed max_captures {manifest['budget']['max_captures']}")
    configs = {}
    for case in manifest["cases"]:
        path = HERE / case["file"]
        if sha(path) != case["config_sha256"]:
            problems.append(f"{case['id']}: config bytes differ from the pinned hash")
            continue
        cfg = load(path)
        configs[case["id"]] = cfg
        if cfg != build_case(base, case, catalog):
            problems.append(f"{case['id']}: config is not the deterministic generator output")
        failures, _ = prospective(case, cfg, catalog)
        problems += [f"{case['id']}: {f}" for f in failures]
    a, c = configs.get("guard-hold-local-distant"), configs.get("raid-pursuit-control")
    if a and c:
        diff = sorted(k for k in set(a) | set(c) if a.get(k) != c.get(k))
        econ = sorted(k for k in set(a["adaptive_economy"]) | set(c["adaptive_economy"])
                      if a["adaptive_economy"].get(k) != c["adaptive_economy"].get(k))
        if diff != ["adaptive_economy", "name"] or econ != ["max_expansions"]:
            problems.append(f"raid control differs from case 1 beyond name and max_expansions: {diff} {econ}")
    return problems


def bind_manifest(cfg, run_manifest):
    """The run must have executed THIS case: same name, seed, horizon, capture flag and the same ordered plan shape.
    Executable identity is echoed into the verdict so root can compare it with its frozen receipt."""
    problems = []
    resolved = run_manifest.get("resolved_config")
    if not isinstance(resolved, dict):
        return ["manifest.json has no resolved_config"]
    for key in ("name", "seed", "max_ticks", "capture_replay", "full_rate_replay"):
        if resolved.get(key) != cfg.get(key):
            problems.append(f"resolved_config.{key} {resolved.get(key)!r} != registered {cfg.get(key)!r}")
    shape = lambda plans: [[(j["definition"], j["kind"], tuple(j["after"])) for j in side] for side in plans]
    try:
        if shape(resolved.get("plans", [])) != shape(cfg["plans"]):
            problems.append("resolved_config.plans differ from the registered plans")
    except (KeyError, TypeError):
        problems.append("resolved_config.plans unreadable")
    if not run_manifest.get("executable_identity"):
        problems.append("manifest.json has no executable_identity")
    return problems


def bind_capture_outputs(cfg, result, replay):
    """Reject mixed, incomplete or sampled artifacts before interpreting decisions.

    This is consistency binding, not process provenance: root still pins all output
    bytes to the owned invocation and frozen executable receipt.
    """
    problems = []
    for label, obj in (("result", result), ("replay", replay)):
        if not isinstance(obj, dict):
            problems.append(f"{label}: expected object")
            continue
        # The CLI serializes result directly, but viewer_payload stringifies
        # replay seed identifiers to canonical unsigned decimal strings.
        seed = cfg["seed"] if label == "result" else str(cfg["seed"])
        for key, expected in (("schema_version", 1), ("name", cfg["name"]), ("seed", seed),
                              ("ticks" if label == "result" else "final_tick", cfg["max_ticks"])):
            if type(obj.get(key)) is not type(expected) or obj.get(key) != expected:
                problems.append(f"{label}.{key}: differs from registered case")
    if not isinstance(replay, dict):
        return problems
    if type(replay.get("sample_stride")) is not int or replay.get("sample_stride") != 1:
        problems.append("replay.sample_stride: full-rate stride 1 required")
    frames = replay.get("frames")
    if not isinstance(frames, list) or len(frames) != cfg["max_ticks"] + 1 or any(
            not isinstance(f, dict) or type(f.get("tick")) is not int or f["tick"] != t
            for t, f in enumerate(frames or [])):
        problems.append("replay.frames: exact ordered ticks 0..max_ticks required")
    decisions = replay.get("decisions")
    if not isinstance(decisions, list) or any(
            not isinstance(d, dict) or type(d.get("tick")) is not int or not 0 <= d["tick"] <= cfg["max_ticks"]
            or type(d.get("side")) is not int or d["side"] not in (0, 1)
            or (d["tick"] == cfg["max_ticks"] and d.get("issued") != []) for d in decisions or []):
        problems.append("replay.decisions: valid side and command tick required")
    return problems


def bind_capture_inputs(case, run):
    """Bind actual CLI-retained consumed bytes, not merely names/plan shapes."""
    proposal = load(MANIFEST)
    expected = {"scenario.json": case["config_sha256"],
                "inputs/catalog.json": proposal["inputs"]["catalog"]["sha256"],
                "inputs/wind-contract.json": proposal["inputs"]["wind_contract"]["sha256"],
                "inputs/map.json": sha((HERE / case_map_name(case)).resolve())}
    return [f"{name}: consumed bytes differ or are missing" for name, digest in expected.items()
            if not (Path(run) / name).is_file() or sha(Path(run) / name) != digest]


def main(argv):
    if len(argv) >= 2 and argv[1] == "build":
        build()
        return 0
    if len(argv) >= 2 and argv[1] == "check":
        problems = check()
        for p in problems:
            print("FAIL", p)
        print("ok" if not problems else f"{len(problems)} problem(s)")
        return 1 if problems else 0
    if len(argv) == 4 and argv[1] == "gate":
        manifest = load(MANIFEST)
        case = next((c for c in manifest["cases"] if c["id"] == argv[2]), None)
        if case is None:
            print("unknown case", argv[2])
            return 2
        run = Path(argv[3])
        try:
            problems = check()
            problems += bind_capture_inputs(case, run)
            cfg = load(HERE / case["file"])
            result, replay = load(run / "result.json"), load(run / "replay.json")
            problems += bind_manifest(cfg, load(run / "manifest.json"))
            problems += bind_capture_outputs(cfg, result, replay)
            if problems:
                raise Malformed("run is not bound to the registered case: " + "; ".join(problems))
            verdict = analyze(case, result, replay, load(CATALOG))
        except (Malformed, OSError, ValueError, KeyError, TypeError) as error:
            print(dump({"status": "malformed", "reasons": [str(error)], "failures": []}))
            return STATUS_EXIT["malformed"]
        verdict["binding"] = {"gate_sha256": sha(Path(__file__)), "criteria_sha256": sha(CRITERIA),
                              "case_config_sha256": case["config_sha256"],
                              "run_executable_identity": load(run / "manifest.json").get("executable_identity")}
        print(dump(verdict))
        # Exit 0 only for a pass: unsuitable (3) and malformed (4) are never mistaken for qualification.
        return STATUS_EXIT[verdict["status"]]
    print(__doc__)
    return 2


if __name__ == "__main__":
    sys.exit(main(sys.argv))
