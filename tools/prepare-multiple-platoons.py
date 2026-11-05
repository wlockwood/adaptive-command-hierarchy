#!/usr/bin/env python3
"""ACH-1100: freeze source-backed multiple-platoon qualification fixtures.

Creates a NEW portable bundle of team scenarios (two Raid/Defend objectives per
side, an explicit armed reserve) plus the preregistered 32-call native budget.
Nothing here runs MiniBAR or reads an outcome. Source statistics come only from
the supplied source-backed catalog and faction pools; a missing or inconsistent
unit fails generation rather than being invented.

    python -B tools/prepare-multiple-platoons.py \\
        --catalog runs/ach-1059/export-qualified/catalog.json \\
        --out examples/bar-multiple-platoons

Both sides are teams. Side 0 differs between a Fixed and a ReserveByShortfall
arm in exactly the `allocation` setting; side 1 is always Fixed.
"""
from __future__ import annotations

import argparse
import hashlib
import importlib.util
import json
import math
import random
import sys
from collections import deque
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
GENERATOR_VERSION = "ach-multiple-platoons-v1"
MASTER_SEED = 2026102601
ENERGY_PER_METAL = 60.0
DEMO_VALUE_CAP = 700.0  # metal + energy/60; keeps 12 to 20 unit forces meaningful
RETENTION = ROOT / "examples/bar-retention-guards"

_spec = importlib.util.spec_from_file_location("procedural_battles", Path(__file__).with_name("prepare-procedural-battles.py"))
procedural = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(procedural)
movement = procedural.movement

LAYOUTS = {
    "flat": {"letter": "A", "size": (6400, 3840), "ratio": 1.0, "tolerance": 0.10, "range": (0.9, 1.1),
             "counts": (20, 20), "shares": ([("raid", 0.40), ("defend", 0.30), ("reserve", 0.30)],
                                            [("raid", 0.45), ("defend", 0.55), ("reserve", 0.0)]),
             "mixes": {"m1": ("armada", "cortex"), "m2": ("legion", "armada")}},
    "choke": {"letter": "B", "size": (4864, 2688), "ratio": 1.25, "tolerance": 0.15, "range": (1.0, 1.5),
              "counts": (12, 18), "shares": ([("raid", 0.34), ("defend", 0.33), ("reserve", 0.33)],
                                             [("raid", 0.45), ("defend", 0.55), ("reserve", 0.0)]),
              "mixes": {"m1": ("cortex", "legion"), "m2": ("armada", "legion")}},
}
PRIORITY = {"defend": 6, "raid": 4}
OPERATIONS_INTERVAL = 60
ARMS = ("fixed", "adaptive")
ALLOCATION = {"fixed": "fixed", "adaptive": "reserve_by_shortfall"}
LEGACY = [("raid", "examples/bar-retention-guards/scenarios/00-raid-westbound-stagger.json"),
          ("defend", "examples/bar-retention-guards/scenarios/03-defend-reflected-yard.json"),
          ("withdraw", "examples/bar-retention-guards/scenarios/07-withdraw-east-column.json")]
COMPARISON_CRITERIA = [
    "Both objectives on side 0 are active together for at least 300 consecutive ticks with disjoint membership.",
    "Any reserve transfer follows a legal shortfall report for the receiving platoon, happens once per unchanged request, never takes from a Defend platoon, and both reset acknowledgments precede the unit's first tactical order.",
    "Zero rejected native actions; every capture reconstructs its compact final state hash exactly.",
    "Per-objective physical result, actor confirmation, success tick and assigned losses are reported separately; platoon plus reserve losses equal the side total.",
    "Every unmet request is listed with a reason; a path failure is never counted as arrival.",
]


def read(path):
    return json.loads(Path(path).read_text(encoding="utf-8-sig"))


def raw(value):
    return (json.dumps(value, sort_keys=True, indent=2, allow_nan=False) + "\n").encode()


def digest(data):
    return hashlib.sha256(data).hexdigest()


def point(x, z):
    return {"x": round(float(x), 4), "z": round(float(z), 4)}


def region(x, z, radius):
    return {"center": point(x, z), "radius": float(radius)}


# ---- pure geometry -------------------------------------------------------------


def packing_capacity(area, body_radius, separation):
    """Bodies of `body_radius` that fit in the circle on a hex lattice with `separation`."""
    if not separation > 0:
        raise ValueError("separation must be positive")
    reach = float(area["radius"]) - float(body_radius)
    if reach < 0:
        return 0
    row_step = separation * math.sqrt(3) / 2
    count = 0
    for j in range(-int(reach // row_step), int(reach // row_step) + 1):
        z = j * row_step
        offset = separation / 2 if j % 2 else 0.0
        span = math.sqrt(max(0.0, reach * reach - z * z))
        first = math.ceil((-span - offset) / separation)
        last = math.floor((span - offset) / separation)
        count += max(0, last - first + 1)
    return count


def _cell(layer, size, at):
    x, z = at
    if not (0 <= x <= size["x"] and 0 <= z <= size["z"]):
        return None
    col, row = min(int(x // layer["cell_size_x"]), layer["cols"] - 1), min(int(z // layer["cell_size_z"]), layer["rows"] - 1)
    return col, row


def route_exists(layer, size, start, goal):
    """Eight-connected passable-cell reachability without diagonal corner cutting."""
    a, b = _cell(layer, size, start), _cell(layer, size, goal)
    if a is None or b is None:
        return False
    cols, rows, passable = layer["cols"], layer["rows"], layer["passable"]
    open_cell = lambda c, r: 0 <= c < cols and 0 <= r < rows and passable[r * cols + c]
    if not (open_cell(*a) and open_cell(*b)):
        return False
    seen, queue = {a}, deque([a])
    while queue:
        c, r = queue.popleft()
        if (c, r) == b:
            return True
        for dc, dr in ((1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1)):
            n = (c + dc, r + dr)
            if n in seen or not open_cell(*n):
                continue
            if dc and dr and not (open_cell(c + dc, r) and open_cell(c, r + dr)):
                continue
            seen.add(n)
            queue.append(n)
    return False


def value(units, name):
    return procedural.value(units[name], ENERGY_PER_METAL)


def partition(units, roster, shares, energy_per_metal):
    """Deterministic value-share split of roster indices; every positive share gets a unit."""
    cost = lambda i: float(units[roster[i]]["metal_cost"]) + float(units[roster[i]]["energy_cost"]) / energy_per_metal
    total = sum(cost(i) for i in range(len(roster)))
    groups = {name: [] for name, _ in shares}
    held = {name: 0.0 for name, _ in shares}
    for i in sorted(range(len(roster)), key=lambda i: (-cost(i), roster[i], i)):
        name = max((n for n, s in shares if s > 0), key=lambda n: (dict(shares)[n] * total - held[n], -[s[0] for s in shares].index(n)))
        groups[name].append(i)
        held[name] += cost(i)
    for name, share in shares:
        if share > 0 and not groups[name]:
            donor = max((n for n in groups if len(groups[n]) > 1), key=lambda n: (len(groups[n]), -[s[0] for s in shares].index(n)))
            groups[name].append(min(groups[donor], key=lambda i: (cost(i), i)))
            groups[donor].remove(groups[name][-1])
    return {name: sorted(members) for name, members in groups.items()}


def block(count, center, spacing):
    cols = max(1, math.ceil(math.sqrt(count / 2)))
    rows = math.ceil(count / cols)
    width, depth = (cols - 1) * spacing, (rows - 1) * spacing
    spots = [(round(center[0] - width / 2 + (i % cols) * spacing, 4), round(center[1] - depth / 2 + (i // cols) * spacing, 4))
             for i in range(count)]
    return spots, math.hypot(width / 2, depth / 2)


def staging_radius(count, body_radius, centre, minimum=96.0):
    """Smallest 16-unit radius whose lattice capacity holds `count` bodies."""
    radius = minimum
    while packing_capacity(region(*centre, radius), body_radius, 2 * body_radius + 24) < count:
        radius += 16
        if radius > 2048:
            raise ValueError("no staging radius holds the platoon")
    return radius


# ---- source validation --------------------------------------------------------


def demo_pools(units, pools):
    """Pool restricted to armed, mobile ground units under the demonstration value cap."""
    result = {}
    for faction, pool in pools.items():
        combat = []
        for name in pool["combat"]:
            weapons = units[name]["simulation"].get("weapons", [])
            if value(units, name) <= DEMO_VALUE_CAP and any(w.get("damage", 0) > 0 for w in weapons):
                combat.append(name)
        if len(combat) < 4:
            raise ValueError(f"faction {faction} has too few armed units under the demonstration cap")
        result[faction] = {**pool, "combat": combat, "scouts": []}
    return result


def sample_forces(units, pools, rng, own_faction, enemy_faction, counts, ratio, tolerance):
    own_names, enemy_names = pools[own_faction]["combat"], pools[enemy_faction]["combat"]
    for attempt in range(400):
        weights = [rng.uniform(0.15, 1.5) for _ in own_names]
        own = rng.choices(own_names, weights=weights, k=counts[0])
        if len(set(own)) < 3:
            continue
        own_value = sum(value(units, n) for n in own)
        enemy = procedural.budget_roster(units, enemy_names, counts[1], own_value * ratio, rng, ENERGY_PER_METAL, tolerance)
        if enemy is not None:
            return own, enemy, own_value, sum(value(units, n) for n in enemy)
    raise ValueError(f"no feasible value-matched forces for {own_faction} v {enemy_faction}")


# ---- layout geometry ------------------------------------------------------------


def transform(layout, size, side, x, z):
    """Side 0 coordinates as authored; side 1 is the rotation (flat) or x-mirror (choke)."""
    if side == 0:
        return x, z
    return (size[0] - x, size[1] - z) if layout == "flat" else (size[0] - x, z)


def layout_anchor(layout, size, gap_z):
    """Side-0 anchor points. Raid and Defend assemblies, blocks, reserve, lab and radar."""
    if layout == "flat":
        return {"home": (1152, 1920), "radar": (3392, 1664), "raid_block": (2112, 1152), "raid_assembly": (3216, 1424),
                "defend_block": (1536, 1920), "defend_assembly": (1536, 1920), "reserve_block": (1536, 1408)}
    gz = round(gap_z / 16) * 16
    return {"home": (896, 1280), "radar": (2368, 896), "raid_block": (1664, gz), "raid_assembly": (1952, gz),
            "defend_block": (1280, 1280), "defend_assembly": (1280, 1280), "reserve_block": (1408, 1792)}


def build_map(layout, size, classes, rng, spacing):
    kind = "flat" if layout == "flat" else "choke"
    terrain = procedural.terrain_map({"x": size[0], "z": size[1]}, classes, kind, rng, max(512, spacing * 2))
    gap_z = None
    if kind == "choke":
        grid = terrain["heights"]
        wall_col = round((size[0] / 2) / grid["step_x"])
        low = [r * grid["step_z"] for r in range(grid["rows"]) if grid["values"][r * grid["cols"] + wall_col] == 0
               and r * grid["step_z"] < size[1] - 1024]
        if not low:
            raise ValueError("choke wall has no gap")
        gap_z = sum(low) / len(low)
    return terrain, gap_z


def horizon_for(spawns, units):
    mobile = [s for s in spawns if s["name"].startswith("mobile-")]
    homes = [s for s in spawns if s["name"].startswith("home-")]
    slowest = min(units[s["definition"]]["simulation"]["max_speed"] for s in mobile)
    far = max(math.dist((m["position"]["x"], m["position"]["z"]), (h["position"]["x"], h["position"]["z"])) for m in mobile for h in homes)
    return math.ceil((1.8 * far / slowest + 45) / 10) * 300


def settings_for(mission, centre, radius, size, deadline, product, squad_size):
    return {"mission": mission, "rally": point(*centre), "region": region(size[0] / 2, size[1] / 2, math.hypot(*size) / 2 + 64),
            "deadline": int(deadline), "expires": int(deadline) + 30, "cadences": {"execution": 15},
            "combat_execution": "coordinated", "platoon_policy": "coordinated", "initial_squad_size": int(squad_size),
            "request_reinforcement": False, "budget": {"metal":0.0,"energy":0.0}, "terrain_navigation":"shortest", "product": product, "destruction_evidence": "witnessed",
            "station_recovery": "supported", "surround_transit": "separated"}


def base_case(layout, mix, seed_index, units, pools):
    """Everything shared by a fixed/adaptive pair (and by negatives derived from it)."""
    spec = LAYOUTS[layout]
    size = spec["size"]
    seed = procedural.case_seed(MASTER_SEED, f"{layout}-{mix}", seed_index)
    rng = random.Random(seed)
    own_faction, enemy_faction = spec["mixes"][mix]
    own, enemy, own_value, enemy_value = sample_forces(units, pools, rng, own_faction, enemy_faction, spec["counts"], spec["ratio"], spec["tolerance"])
    rosters = [own, enemy]
    max_radius = max(units[n]["simulation"]["radius"] for r in rosters for n in r)
    spacing = max(104, math.ceil((2 * max_radius + 40) / 16) * 16)
    classes = {"BOT"} | {units[n]["movement_class"] for r in rosters for n in r}
    terrain, gap_z = build_map(layout, size, classes, random.Random(seed ^ 0x5EED), spacing)
    return {"layout": layout, "mix": mix, "seed_index": seed_index, "seed": seed, "size": size, "factions": [own_faction, enemy_faction],
            "rosters": rosters, "values": [own_value, enemy_value], "spacing": spacing, "max_radius": max_radius,
            "terrain": terrain, "gap_z": gap_z, "anchor": layout_anchor(layout, size, gap_z or 0.0),
            "groups": [partition(units, rosters[s], spec["shares"][s], ENERGY_PER_METAL) for s in (0, 1)]}


def render(case, arm, units, pools, case_id, mods=None):
    """Scenario JSON and record for one arm; `mods` adjusts negatives before assembly."""
    mods = mods or {}
    layout, size, spec = case["layout"], case["size"], LAYOUTS[case["layout"]]
    anchor, spacing = case["anchor"], case["spacing"]
    spawns, teams, bots = [], [], []
    groups_by_side = mods.get("groups") or case["groups"]
    for side in (0, 1):
        faction = case["factions"][side]
        roster, groups = case["rosters"][side], groups_by_side[side]
        index = 0
        regions, values = {}, {}
        for name in ("raid", "defend", "reserve"):
            members = groups.get(name, [])
            if not members:
                regions[name] = None
                continue
            centre_key = {"raid": "raid_block", "defend": "defend_block", "reserve": "reserve_block"}[name]
            centre = mods.get("block_centres", {}).get((side, name)) or transform(layout, size, side, *anchor[centre_key])
            body = max(units[roster[i]]["simulation"]["radius"] for i in members)
            step = max(104, math.ceil((2 * body + 40) / 16) * 16)
            spots, half = block(len(members), centre, step)
            names = []
            for i, spot in zip(members, spots):
                label = f"mobile-{side}-{index}"
                index += 1
                spawns.append({"definition": roster[i], "side": side, "name": label, "position": point(*spot)})
                names.append(label)
            values[name] = sum(value(units, roster[i]) for i in members)
            if name == "raid":
                assembly_centre = transform(layout, size, side, *anchor["raid_assembly"])
                regions[name] = (names, region(*assembly_centre, staging_radius(len(members), body, assembly_centre)))
            else:
                regions[name] = (names, region(*centre, max(96.0, math.ceil((half + body + 32) / 16) * 16)))
        home = transform(layout, size, side, *anchor["home"])
        radar = transform(layout, size, side, *anchor["radar"])
        spawns.append({"definition": pools[faction]["asset"], "side": side, "name": f"home-{side}", "position": point(*home)})
        spawns.append({"definition": pools[faction]["radar"], "side": side, "name": f"radar-{side}", "position": point(*radar)})
        case.setdefault("_homes", {})[side] = home
        case.setdefault("_regions", {})[side] = regions
        case.setdefault("_values", {})[side] = values
    horizon = mods.get("horizon") or horizon_for(spawns, units)
    for side in (0, 1):
        faction, regions, values = case["factions"][side], case["_regions"][side], case["_values"][side]
        enemy_home = case["_homes"][1 - side]
        own_home = case["_homes"][side]
        platoons = []
        for pid, name in ((1, "raid"), (2, "defend")):
            members, assembly = regions[name]
            deadline = mods.get("deadlines", {}).get((side, name), horizon)
            squad = min(4, len(members))
            target_centre = enemy_home if name == "raid" else own_home
            target_name = f"home-{1 - side}" if name == "raid" else f"home-{side}"
            objective = region(*target_centre, 480.0)
            platoons.append({"id": pid, "settings": settings_for(name, (assembly["center"]["x"], assembly["center"]["z"]), assembly["radius"], size, deadline, pools[faction]["product"], squad),
                             "members": members, "target_name": target_name, "priority": PRIORITY[name],
                             "objective_region": objective, "assembly_region": assembly, "desired_combat_value": round(values[name], 6)})
        reserve_info = regions.get("reserve")
        reserve_members, reserve_region = reserve_info if reserve_info else ([], region(*transform(layout, size, side, *anchor["reserve_block"]), 128.0))
        allocation = ALLOCATION["adaptive" if (side == 0 and arm == "adaptive") else "fixed"]
        teams.append({"schema_version": 1, "platoons": platoons, "reserve": reserve_members, "reserve_region": mods.get("reserve_region", {}).get(side, reserve_region),
                      "allocation": mods.get("allocation", {}).get(side, allocation), "operations_interval": OPERATIONS_INTERVAL,
                      "budget": {"metal": 0.0, "energy": 0.0}})
        bots.append({k: v for k, v in platoons[0]["settings"].items()})
    deadlines = [p["settings"]["deadline"] for t in teams for p in t["platoons"]]
    mobile = [{"definition": s["definition"], "side": s["side"]} for s in spawns if s["name"].startswith("mobile-")]
    allowance = procedural.weapon_energy_allowance(mobile, units, max(deadlines) + 30)
    bank = max(100000, math.ceil(max(allowance) / 1000) * 1000)
    map_file = mods.get("map_file") or f"map-{case_id.rsplit('-', 1)[0]}.json"
    scenario = {"schema_version": 1, "name": case_id, "seed": case["seed"], "map_size": {"x": size[0], "z": size[1]},
                "max_ticks": max(deadlines) + 30, "catalog_path": "../inputs/catalog.json", "map_path": "../inputs/" + map_file,
                "spawns": spawns, "teams": teams, "bots": bots, "sensors": [{"sight": 0, "radar": 0, "error": 8}] * 2,
                "starting_resources": {"metal": 0, "energy": bank}, "base_storage": {"metal": 1000, "energy": bank}}
    return scenario, map_file


def static_validate(scenario, terrain, units, pools):
    """Fail loudly on body overlap, impassable spawns, missing radar coverage or insufficient staging."""
    size = {"x": scenario["map_size"]["x"], "z": scenario["map_size"]["z"]}
    procedural.validate_layout(scenario["spawns"], units, size)
    layers = {layer["movement_class"]: layer for layer in terrain["passability"]}
    by_name = {s["name"]: s for s in scenario["spawns"]}
    for spawn in scenario["spawns"]:
        entry = units[spawn["definition"]]
        if entry.get("is_mobile"):
            at = (spawn["position"]["x"], spawn["position"]["z"])
            cell = _cell(layers[entry["movement_class"]], size, at)
            if cell is None or not layers[entry["movement_class"]]["passable"][cell[1] * layers[entry["movement_class"]]["cols"] + cell[0]]:
                raise ValueError(f"spawn {spawn['name']} stands on an impassable cell")
    for side in (0, 1):
        radar, enemy_home = by_name[f"radar-{side}"], by_name[f"home-{1 - side}"]
        reach = units[radar["definition"]]["radar_radius"]
        if math.dist((radar["position"]["x"], radar["position"]["z"]), (enemy_home["position"]["x"], enemy_home["position"]["z"])) >= 0.95 * reach:
            raise ValueError(f"radar-{side} does not cover the opposing target with margin")
        team = scenario["teams"][side]
        for platoon in team["platoons"]:
            body = max(units[by_name[m]["definition"]]["simulation"]["radius"] for m in platoon["members"])
            if packing_capacity(platoon["assembly_region"], body, 2 * body + 24) < len(platoon["members"]):
                raise ValueError(f"platoon {platoon['id']} exceeds its assembly capacity")
        if team["reserve"]:
            body = max(units[by_name[m]["definition"]]["simulation"]["radius"] for m in team["reserve"])
            if packing_capacity(team["reserve_region"], body, 2 * body + 24) < len(team["reserve"]):
                raise ValueError("reserve exceeds its staging capacity")


def sanitize_routes(scenario, terrain, units, allow_blocked=False):
    size = scenario["map_size"]
    layers = {layer["movement_class"]: layer for layer in terrain["passability"]}
    by_name = {s["name"]: s for s in scenario["spawns"]}
    for side in (0, 1):
        team = scenario["teams"][side]
        groups = [(p["members"], p["assembly_region"]["center"]) for p in team["platoons"]] + ([(team["reserve"], team["reserve_region"]["center"])] if team["reserve"] else [])
        for members, goal in groups:
            for name in members:
                unit = by_name[name]
                cls = units[unit["definition"]]["movement_class"]
                ok = route_exists(layers[cls], size, (unit["position"]["x"], unit["position"]["z"]), (goal["x"], goal["z"]))
                if not ok and not allow_blocked:
                    raise ValueError(f"no static route for {name} to its staging region")


# ---- negatives -------------------------------------------------------------------------


def ring_map(terrain, centre, inner, width=256.0, relief=1024.0):
    """Raise a steep annulus so the enclosed pocket has no passable exit."""
    result = json.loads(json.dumps(terrain))
    grid = result["heights"]
    for r in range(grid["rows"]):
        for c in range(grid["cols"]):
            if inner <= math.dist((c * grid["step_x"], r * grid["step_z"]), centre) <= inner + width:
                grid["values"][r * grid["cols"] + c] = relief
    classes = [layer["movement_class"] for layer in terrain["passability"]]
    result["passability"] = movement.passability_from_height(grid, classes)
    result.pop("content_hash", None)
    result["content_hash"] = "authored-sha256:" + digest(raw(result))
    return result


def build_negatives(base, units, pools):
    layout, size = base["layout"], base["size"]
    out = []
    # N1: the reserve is enclosed by a steep ring far from every other region, so it has no static route out.
    pocket_centre = (1536.0, 3200.0) if layout == "flat" else None
    if pocket_centre is None:
        raise ValueError("N1 is defined on the flat layout")
    scenario, map_file = render(base, "adaptive", units, pools, "N1-blocked-route",
                                {"map_file": "map-N1-blocked-route.json", "block_centres": {(0, "reserve"): pocket_centre}})
    pocket = scenario["teams"][0]["reserve_region"]["radius"]
    n1_map = ring_map(base["terrain"], pocket_centre, pocket + 96.0, width=160.0)
    layers = {layer["movement_class"]: layer for layer in n1_map["passability"]}
    by_name = {s["name"]: s for s in scenario["spawns"]}
    goal = next(p for p in scenario["teams"][0]["platoons"] if p["settings"]["mission"] == "defend")["assembly_region"]["center"]
    for name in scenario["teams"][0]["reserve"]:
        unit = by_name[name]
        cls = units[unit["definition"]]["movement_class"]
        if route_exists(layers[cls], {"x": size[0], "z": size[1]}, (unit["position"]["x"], unit["position"]["z"]), (goal["x"], goal["z"])):
            raise ValueError("N1 ring leaves a static route out of the reserve pocket")
    out.append(("N1-blocked-route", scenario, n1_map, map_file, {
        "expected_conditions": ["The reserve has no static route to the Defend assembly region; any request for it is recorded unmet with a no-qualified-route blocker, and no transfer occurs.",
                                "A path failure is never counted as arrival."],
        "static_checks": {"reserve_enclosed_by_steep_ring": True, "pocket_radius": pocket}}))
    # N2: the reserve starts too far away to arrive before the shortened Defend deadline.
    far = (size[0] / 2, size[1] - 512.0)
    n2_mods = {"block_centres": {(0, "reserve"): far}}
    probe, _ = render(base, "adaptive", units, pools, "N2-late-eta", n2_mods)
    by_name = {s["name"]: s for s in probe["spawns"]}
    defend = next(p for p in probe["teams"][0]["platoons"] if p["settings"]["mission"] == "defend")
    goal = defend["assembly_region"]["center"]
    eta = min(math.dist((by_name[m]["position"]["x"], by_name[m]["position"]["z"]), (goal["x"], goal["z"])) / units[by_name[m]["definition"]]["simulation"]["max_speed"] * 30
              for m in probe["teams"][0]["reserve"])
    enemy_raid = next(p for p in probe["teams"][1]["platoons"] if p["settings"]["mission"] == "raid")
    home = by_name["home-0"]
    threat = min(math.dist((by_name[m]["position"]["x"], by_name[m]["position"]["z"]), (home["position"]["x"], home["position"]["z"])) / units[by_name[m]["definition"]]["simulation"]["max_speed"] * 30
                 for m in enemy_raid["members"])
    deadline = int(math.ceil((threat + 0.8 * eta) / 30) * 30)
    n2_mods["deadlines"] = {(0, "defend"): deadline}
    scenario, map_file = render(base, "adaptive", units, pools, "N2-late-eta", n2_mods)
    out.append(("N2-late-eta", scenario, base["terrain"], map_file, {
        "expected_conditions": ["The shortened Defend deadline leaves less time than the reserve's straight-line ETA after the earliest plausible threat; no transfer is expected to be qualified and the request is recorded unmet for insufficient time."],
        "static_checks": {"minimum_reserve_eta_ticks": round(eta, 1), "earliest_plausible_threat_tick": round(threat, 1),
                          "defend_deadline": deadline, "minimum_reserve_eta_ticks_exceeds_remaining": eta > deadline - threat}}))
    # N3: no reserve; every combat unit belongs to a platoon.
    merged = json.loads(json.dumps(base["groups"]))
    merged[0]["defend"] = sorted(merged[0]["defend"] + merged[0]["reserve"])
    merged[0]["reserve"] = []
    scenario, map_file = render(base, "adaptive", units, pools, "N3-empty-reserve", {"groups": merged})
    out.append(("N3-empty-reserve", scenario, base["terrain"], map_file, {
        "expected_conditions": ["Reserve is empty; any shortfall request is recorded unmet with an empty-reserve blocker and no transfer occurs."],
        "static_checks": {"reserve_members": 0}}))
    # N4: the Raid deadline is well before the Defend deadline, so the Raid may finish early while Defend continues.
    probe, _ = render(base, "adaptive", units, pools, "N4-early-raid")
    horizon = probe["teams"][0]["platoons"][0]["settings"]["deadline"]
    raid_deadline = int(math.ceil(horizon * 0.5 / 30) * 30)
    scenario, map_file = render(base, "adaptive", units, pools, "N4-early-raid", {"deadlines": {(0, "raid"): raid_deadline}, "horizon": horizon})
    out.append(("N4-early-raid", scenario, base["terrain"], map_file, {
        "expected_conditions": ["If the Raid completes or its deadline passes first, the episode must not end while the Defend objective is pending, and the Raid latch must not reset.",
                                "This case does not assume the Raid succeeds; a failed Raid before the Defend deadline is equally informative."],
        "static_checks": {"raid_deadline": raid_deadline, "defend_deadline": horizon, "defend_minus_raid_ticks": horizon - raid_deadline}}))
    return out


# ---- legacy controls -----------------------------------------------------------------------


def legacy_scout_final(files):
    """A NEW legacy single-platoon Raid with its existing armflea given an evasive reconnaissance job (copy of the 00 control)."""
    source = read(ROOT / LEGACY[0][1])
    scouts = [s for s in source["spawns"] if s["side"] == 0 and s["definition"] == "armflea"]
    if len(scouts) != 1 or not scouts[0].get("name"):
        raise ValueError("legacy Raid control no longer has exactly one named side-0 armflea")
    source["name"] = "legacy-scout-final-raid"
    source["bots"][0]["scouting"] = {"policy": "evasive", "seed": 20261026}
    source["scout_assignments"] = [[{"name": scouts[0]["name"], "job": "reconnaissance", "from": 0, "until": source["max_ticks"]}], []]
    source["catalog_path"], source["map_path"] = "inputs/catalog.json", "inputs/map.json"
    files["legacy/scout-final-raid.json"] = raw(source)
    files["legacy/inputs/catalog.json"] = (RETENTION / "inputs/catalog.json").read_bytes()
    files["legacy/inputs/map.json"] = (RETENTION / "inputs/map.json").read_bytes()


# ---- build ----------------------------------------------------------------------------------


def build(out, catalog_path, pools_path=None):
    out = Path(out)
    if out.exists():
        raise ValueError("refusing to overwrite existing output")
    pools_path = Path(pools_path) if pools_path else ROOT / "tools/fixtures/faction-pools-v1.json"
    catalog = read(catalog_path)
    units = catalog["unit_catalog"]
    pool_doc = read(pools_path)
    procedural.validate_inputs(units, pool_doc["factions"], ENERGY_PER_METAL)
    pools = demo_pools(units, pool_doc["factions"])
    files = {"inputs/catalog.json": Path(catalog_path).read_bytes(), "inputs/faction-pools.json": pools_path.read_bytes()}
    records, scenarios = [], {}

    def add(case_id, scenario, terrain, map_file, record):
        static_validate(scenario, terrain, units, pools)
        sanitize_routes(scenario, terrain, units, allow_blocked=case_id == "N1-blocked-route")
        files[f"scenarios/{case_id}.json"] = raw(scenario)
        files["inputs/" + map_file] = raw(terrain)
        by_side = [scenario["teams"][s] for s in (0, 1)]
        values = [sum(procedural.value(units[sp["definition"]], ENERGY_PER_METAL) for sp in scenario["spawns"]
                      if sp["side"] == s and sp["name"].startswith("mobile-")) for s in (0, 1)]
        records.append({"id": case_id, "file": f"scenarios/{case_id}.json", "map_file": map_file,
                        "mobile_counts": [sum(len(p["members"]) for p in t["platoons"]) + len(t["reserve"]) for t in by_side],
                        "group_sizes": [{"raid": len(next(p for p in t["platoons"] if p["settings"]["mission"] == "raid")["members"]),
                                         "defend": len(next(p for p in t["platoons"] if p["settings"]["mission"] == "defend")["members"]),
                                         "reserve": len(t["reserve"])} for t in by_side],
                        "mobile_values": values, "enemy_own_value_ratio": values[1] / values[0], **record})

    base_by_cell = {}
    for layout, spec in LAYOUTS.items():
        for mix in spec["mixes"]:
            for seed_index in (1, 2):
                base = base_case(layout, mix, seed_index, units, pools)
                base_by_cell[(layout, mix, seed_index)] = base
                for arm in ARMS:
                    case_id = f"{spec['letter']}-{mix}-s{seed_index}-{arm}"
                    scenario, map_file = render(base, arm, units, pools, case_id)
                    add(case_id, scenario, base["terrain"], map_file, {
                        "kind": "team_comparison", "layout": layout, "mix": mix, "seed_index": seed_index, "arm": arm,
                        "factions": base["factions"], "generation_seed": base["seed"], "terrain_gap_z": base["gap_z"],
                        "declared_value_ratio_range": list(spec["range"]), "expected_conditions": COMPARISON_CRITERIA})
    negative_base = base_by_cell[("flat", "m1", 1)]
    for case_id, scenario, terrain, map_file, extra in build_negatives(negative_base, units, pools):
        add(case_id, scenario, terrain, map_file, {"kind": "negative", "layout": "flat", "mix": "m1", "seed_index": 1, "arm": "adaptive",
                                                    "factions": negative_base["factions"], "generation_seed": negative_base["seed"],
                                                    "declared_value_ratio_range": list(LAYOUTS["flat"]["range"]), **extra})
    legacy_scout_final(files)
    legacy = [{"control": name, "path": path, "sha256": digest((ROOT / path).read_bytes())} for name, path in LEGACY]
    legacy.append({"control": "scout_final", "path": "examples/bar-multiple-platoons/legacy/scout-final-raid.json",
                   "sha256": digest(files["legacy/scout-final-raid.json"])})
    comparisons = [r["id"] for r in records if r["kind"] == "team_comparison"]
    negatives = [r["id"] for r in records if r["kind"] == "negative"]
    plan = {"ceiling": 32, "no_retry_no_extra_search": True,
            "legacy_parity": [{"control": e["control"], "scenario": e["path"], "binary": b} for e in legacy for b in ("frozen_v7", "new")],
            "team_comparisons": comparisons, "negative_cases": negatives,
            "captures": ["A-m1-s1-fixed", "A-m1-s1-adaptive", "B-m1-s1-adaptive", "N4-early-raid"],
            "note": "Captures re-run cases already counted above and must match their compact final state hash. Root freezes binary, config, model, map and catalog hashes and the acceptance text before collecting."}
    manifest = {"schema_version": 1, "generator_version": GENERATOR_VERSION, "generator_sha256": digest(Path(__file__).read_bytes()),
                "python_version": sys.version.split()[0],
                "settings": {"master_seed": MASTER_SEED, "energy_per_metal": ENERGY_PER_METAL, "demo_value_cap": DEMO_VALUE_CAP,
                             "layouts": {k: {"size": list(v["size"]), "counts": list(v["counts"]), "ratio": v["ratio"], "tolerance": v["tolerance"],
                                             "mixes": {m: list(f) for m, f in v["mixes"].items()}} for k, v in LAYOUTS.items()}},
                "source_sha256": {"catalog": digest(Path(catalog_path).read_bytes()), "pools": digest(pools_path.read_bytes()),
                                  "procedural_generator": digest(Path(procedural.__file__).read_bytes()),
                                  "movement_helper": digest(Path(movement.__file__).read_bytes())},
                "scope": "static fixtures only; no episode executed, no outcome read; sizing uses metal + energy/60 as a heuristic, not combat power",
                "briefing": "Initial target disclosure comes from each side's physical radar tower (inside 95 percent of its radar radius of the opposing lab); side sensors are the catalog defaults. Choke radars sit on the ridge plateau so terrain does not screen the opposing lab.",
                "limitations": ["Ground subset below the demonstration value cap; source pools are not all faction units.",
                                "Binary corner-gradient slope masks; no claim of Recoil terrain resampling parity. Routes are static eight-connected reachability, not native steering.",
                                "The choke map keeps the generator's open northern strip in addition to its wall gap.",
                                "bots[side] on team sides is an inert placeholder copy of the Raid platoon settings (the runner validates only team platoons).",
                                "The scout-final legacy control is a new scenario derived by copy from the 00 Raid control; the other three legacy controls are unmodified existing files."],
                "legacy_controls": legacy, "preregistration": plan, "scenarios": records}
    files["README.md"] = readme(plan, records).encode()
    # Frozen JSON bytes are hash-bound; keep git from normalizing line endings.
    files[".gitattributes"] = b"*.json -text" + chr(10).encode()
    manifest["outputs"] = {name: digest(data) for name, data in sorted(files.items())}
    out.mkdir(parents=True)
    for name, data in files.items():
        path = out / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(data)
    (out / "manifest.json").write_bytes(raw(manifest))
    return manifest


def readme(plan, records):
    lines = ["# Multiple-platoon qualification fixtures (ACH-1100)", "",
             "Generated by `tools/prepare-multiple-platoons.py`; static fixtures only. No scenario here has been run and no outcome was read.", "",
             "Regenerate into a NEW directory:", "",
             "```", "python -B tools/prepare-multiple-platoons.py --catalog runs/ach-1059/export-qualified/catalog.json --out examples/bar-multiple-platoons", "```", "",
             "Fixed and adaptive arms differ only in `teams[0].allocation`. Preregistered native budget (ceiling 32, no retry or extra search):", ""]
    for key in ("team_comparisons", "negative_cases", "captures"):
        lines.append(f"- **{key}**: " + ", ".join(plan[key]))
    lines.append("- **legacy_parity**: " + ", ".join(f"{p['control']}:{p['binary']}" for p in plan["legacy_parity"]))
    lines += ["", "See `manifest.json` for per-case forces, source hashes, expected conditions and static checks.", ""]
    return "\n".join(lines)


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--catalog", type=Path, required=True)
    parser.add_argument("--pools", type=Path, default=ROOT / "tools/fixtures/faction-pools-v1.json")
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    try:
        manifest = build(args.out, args.catalog, args.pools)
    except (ValueError, OSError, KeyError) as error:
        parser.exit(1, f"prepare-multiple-platoons: {error}\n")
    print(json.dumps({"output": str(args.out), "scenarios": len(manifest["scenarios"])}, indent=2))


if __name__ == "__main__":
    main()
