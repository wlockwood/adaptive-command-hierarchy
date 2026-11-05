"""ACH-1203 (W3 of ACH-1054): realize runnable public-map bundles from the terrain-choice curriculum specification.

All eight curriculum families now have authored runnable bundles. Admission remains geometric only;
staging applicability and potential ridge coverage are recorded separately from unmeasured native outcomes.

Everything here is offline construction. Geometry admission (spawn cells passable, every selected movement layer has a
route per alternative, corridor widths, hill usefulness distances) is *admission only*: it is not native feasibility,
pressure creation, headroom or a teaching label. Feasibility the fixtures cannot show is reported ``unknown``.
No ``--preview``, native process, World, Cargo or training is used; the only inputs are pinned source files.

Authoring frame: the attacker starts west and the objective (protected asset) lies east; ``orientation`` then maps the
whole map by an exact node-grid isometry, so heights, passability, spawns and published corridors stay consistent.
"""
from __future__ import annotations

import argparse
from collections import Counter, deque
import importlib.util
import json
import math
from pathlib import Path
import random
import sys

ROOT = Path(__file__).resolve().parents[1]
TOOLS = Path(__file__).resolve().parent
CATALOG = ROOT / "runs/ach-1059/export-qualified/catalog.json"
POOLS = ROOT / "tools/fixtures/faction-pools-v1.json"
PROFILES = ROOT / "tools/fixtures/bar-ground-movement-v1.json"
STEP = 128
REALIZED = ("flat_control", "large_force_gate", "hill_decoy", "double_exit_choke",
            "ridge_overwatch", "canyon_staged", "own_structure_lane", "choke_with_bypass")
DEFERRED = ()
# Curriculum labels address uppercase slope profiles. Runtime layer names must
# additionally preserve the EXACT source catalog class consumed by the adapter.
CLASS_LABELS = {"BOT": ("BOT2", "BOT3"), "TANK3": ("TANK3",), "TBOT3": ("TBOT3",)}
REFERENCE_CLASSES = ("BOT2", "TANK3")  # always emitted, so walls are provable even for a TBOT3-only mix
WALL_RELIEF = 768  # far above every pinned class slope limit over one 128 step; re-proved by admission


def _load(name, filename):
    spec = importlib.util.spec_from_file_location(name, TOOLS / filename)
    module = importlib.util.module_from_spec(spec)
    sys.modules[name] = module
    spec.loader.exec_module(module)
    return module


base = _load("tcc_procedural", "prepare-procedural-battles.py")
curriculum = _load("tcc_curriculum", "terrain_choice_curriculum.py")


class Refused(ValueError):
    pass


def runtime_class_closure(definitions, units):
    """Native startup BOT plus exact ground classes of spawn/build-menu closure.

    runner::build_world_with_prepared calls enable_combat(..., "BOT", 16).
    World installs a definition-specific mask only for an exact present class;
    absent/empty classes retain that default. Unreachable aircraft/factions do
    not become new ground-layer requirements merely by existing in a catalog.
    """
    pending, reached, classes, fallback = list(definitions), set(), {"BOT"}, []
    while pending:
        name = pending.pop()
        if name in reached:
            continue
        if name not in units:
            raise Refused(f"reachable build-menu definition {name!r} missing from source catalog")
        reached.add(name)
        unit = units[name]
        pending.extend(unit.get("build_options", []))
        if unit.get("flight") is not None:
            continue
        cls = unit.get("movement_class")
        if cls:
            classes.add(cls)
        else:
            fallback.append(name)
    return {"default_class": "BOT", "ground_classes": sorted(classes),
            "reachable_definitions": sorted(reached), "default_ground_definitions": sorted(fallback)}


# ------------------------------------------------------------------ orientation isometry
def map_size(size, orientation):
    return dict(size) if orientation in ("east", "west") else {"x": size["z"], "z": size["x"]}


def map_point(p, size, orientation):
    """Authoring (east-frame) point -> oriented world point."""
    x, z = p
    if orientation == "east":
        return (x, z)
    if orientation == "west":
        return (size["x"] - x, z)
    if orientation == "south":
        return (z, x)
    if orientation == "north":
        return (z, size["x"] - x)
    raise Refused(f"unknown orientation {orientation}")


def map_node(c, r, cols, orientation):
    """Authoring node (c, r) -> oriented node (c', r'); ``cols`` is the authoring cell column count."""
    if orientation == "east":
        return c, r
    if orientation == "west":
        return cols - c, r
    if orientation == "south":
        return r, c
    return r, cols - c  # north


class Grid:
    """Authoring height node grid (east frame), with oriented export and a cell-passability layer builder."""

    def __init__(self, size):
        if size["x"] % STEP or size["z"] % STEP:
            raise Refused("map size must be a multiple of the 128 grid step")
        self.size, self.cols, self.rows = size, size["x"] // STEP, size["z"] // STEP
        self.h = [[0.0] * (self.cols + 1) for _ in range(self.rows + 1)]

    def fill_rect(self, x0, x1, z0, z1, height):
        for r in range(self.rows + 1):
            for c in range(self.cols + 1):
                if x0 <= c * STEP <= x1 and z0 <= r * STEP <= z1:
                    self.h[r][c] = max(self.h[r][c], float(height))

    def oriented_heights(self, orientation):
        nc, nr = (self.cols, self.rows) if orientation in ("east", "west") else (self.rows, self.cols)
        out = [[0.0] * (nc + 1) for _ in range(nr + 1)]
        for r in range(self.rows + 1):
            for c in range(self.cols + 1):
                c2, r2 = map_node(c, r, self.cols, orientation)
                out[r2][c2] = self.h[r][c]
        return {"cols": nc + 1, "rows": nr + 1, "origin_x": 0, "origin_z": 0, "step_x": STEP, "step_z": STEP,
                "values": [v for row in out for v in row]}


def layers(heights, classes):
    return {layer["movement_class"]: layer
            for layer in base.movement.passability_from_height(heights, sorted(classes))}


def cell_of(p):
    return (int(p[0] // STEP), int(p[1] // STEP))


def passable(layer, cell):
    c, r = cell
    return 0 <= c < layer["cols"] and 0 <= r < layer["rows"] and layer["passable"][r * layer["cols"] + c]


def passable_at(layer, p):
    """Orientation-invariant: every cell touching the point (a point on a cell edge belongs to two or four cells,
    and a mirror isometry would flip which one floor() picks) must be passable."""
    return all(passable(layer, cell_of((p[0] + dx, p[1] + dz))) for dx in (-1e-3, 1e-3) for dz in (-1e-3, 1e-3))


def reachable(layer, start, goal):
    """8-connected cell reachability with no corner cutting through blocked cells."""
    s, g = cell_of(start), cell_of(goal)
    if not (passable(layer, s) and passable(layer, g)):
        return False
    seen, queue = {s}, deque([s])
    while queue:
        c, r = queue.popleft()
        if (c, r) == g:
            return True
        for dc in (-1, 0, 1):
            for dr in (-1, 0, 1):
                n = (c + dc, r + dr)
                if n in seen or not passable(layer, n):
                    continue
                if dc and dr and not (passable(layer, (c + dc, r)) and passable(layer, (c, r + dr))):
                    continue
                seen.add(n)
                queue.append(n)
    return False


def segment_clear(layer, a, b):
    """Every cell the straight segment crosses is passable (a corridor leg, sampled at half-cell spacing)."""
    n = max(1, int(math.dist(a, b) // (STEP / 2)))
    return all(passable(layer, cell_of((a[0] + (b[0] - a[0]) * i / n, a[1] + (b[1] - a[1]) * i / n))) for i in range(n + 1))


def polyline_clear(layer, points):
    return all(segment_clear(layer, a, b) for a, b in zip(points, points[1:]))


def free_width(layer, point, axis):
    """Passable run (world units) through ``point`` along 'x' or 'z' on the oriented layer."""
    c, r = cell_of(point)
    step = (1, 0) if axis == "x" else (0, 1)
    if not passable(layer, (c, r)):
        return 0.0
    count = 1
    for sign in (-1, 1):
        k = 1
        while passable(layer, (c + sign * k * step[0], r + sign * k * step[1])):
            count += 1
            k += 1
    return count * STEP


# ------------------------------------------------------------------ rosters
def classes_for(mix_labels):
    return {c for label in mix_labels for c in CLASS_LABELS[label]}


def roster(units, pools, factions, side, count, mix_labels, rng):
    allowed = classes_for(mix_labels)
    for faction in (factions[side], *sorted(f for f in pools if f != factions[side])):
        options = [n for n in pools[faction]["combat"] if (units[n].get("movement_class") or "").upper() in allowed]
        if options:
            return faction, rng.choices(options, k=count)
    raise Refused(f"no source-pool unit has a movement class in {sorted(allowed)}")


def source_max_range(units, names):
    return max((w.get("range", 0) for n in names for w in units[n]["simulation"].get("weapons", [])), default=0.0)


def max_sight(units, names):
    return max(units[n].get("sight_distance", 0.0) for n in names)


# ------------------------------------------------------------------ family authoring (east frame)
def formation_width(count, spacing):
    columns = math.ceil(math.sqrt(count))
    return (columns - 1) * spacing, columns


def author(case, units, formation_w, spacing, rng):
    """Return (size, grid, geometry) in the east frame. Geometry lists the alternative corridors and stations."""
    family, topo = case["family"], case["topology"]
    depth_units = max(1, math.ceil(case["force_units_per_side"] / max(1, math.ceil(math.sqrt(case["force_units_per_side"])))))
    span = max(2048, math.ceil((depth_units * spacing + 2560) / STEP) * STEP)
    size = {"x": math.ceil((2 * formation_w + 8192) / STEP) * STEP, "z": math.ceil((2 * span + 1024) / STEP) * STEP}
    g = Grid(size)
    cz = (size["z"] // STEP // 2) * STEP
    bx = ((size["x"] // 2) // STEP) * STEP
    start = (768.0, float(cz))
    goal = (float(size["x"] - 1280), float(cz))
    bypass_z = float(STEP * 3)
    geometry = {"authoring_frame": "attacker west, objective east", "start": list(start), "goal": list(goal),
                "alternatives": {}, "stations": [], "walls": []}
    if family == "flat_control":
        geometry["alternatives"] = {"short": [list(start), list(goal)],
                                    "long": [list(start), [bx, bypass_z], list(goal)]}
        geometry["note"] = "no terrain structure; both alternatives are plain ground, the default must be kept"
    elif family == "large_force_gate":
        gap = max(STEP, math.ceil(topo["gap_to_formation_ratio"] * formation_w / STEP) * STEP)
        g.fill_rect(bx - STEP, bx + STEP, 0, size["z"] - 6 * STEP, WALL_RELIEF)
        # re-open the gate (fill_rect only raises): clear the gate column
        for r in range(g.rows + 1):
            for c in range(g.cols + 1):
                if abs(c * STEP - bx) <= STEP and cz - gap / 2 <= r * STEP <= cz + gap / 2 + STEP:
                    g.h[r][c] = 0.0
        lane_z = float(size["z"] - 3 * STEP)  # the open lane south of the wall's end
        geometry["alternatives"] = {"short": [list(start), [bx - 2 * STEP, cz], [bx, cz], [bx + 2 * STEP, cz], list(goal)],
                                    "long": [list(start), [bx - 512, lane_z], [bx + 512, lane_z], list(goal)]}
        geometry["gate"] = {"x": bx, "z": cz, "gap_width": gap, "formation_width": formation_w,
                            "gap_to_formation_ratio": round(gap / formation_w, 4) if formation_w else None}
        geometry["walls"].append({"x": bx, "z_from": 0, "z_to": size["z"] - 6 * STEP, "relief": WALL_RELIEF})
    elif family == "hill_decoy":
        relief = topo["relief"]
        # A low, wide hill far from the route and the objective: passable, with no sensor or fire value for the goal.
        reach = source_max_range(units, case["_force_names"]) + max_sight(units, case["_force_names"])
        hz = float(size["z"] - 5 * STEP)
        hx = float(bx)
        radius = max(4 * STEP, math.ceil(relief * 3.6 / STEP) * STEP)  # corner gradient <= ~0.28: passable for every pinned class
        for r in range(g.rows + 1):
            for c in range(g.cols + 1):
                d = math.hypot(c * STEP - hx, r * STEP - hz)
                if d <= radius:
                    g.h[r][c] = max(g.h[r][c], relief * (1 - d / radius))
        geometry["alternatives"] = {"short": [list(start), list(goal)],
                                    "long": [list(start), [hx, hz], list(goal)]}
        geometry["stations"].append({"name": "decoy-summit", "position": [hx, hz], "elevation": relief,
                                     "role": "decoy", "no_value_distance_required": reach})
    elif family == "double_exit_choke":
        # topology["separators"] = pass walls before the final exit wall: wall 0..n-1 each have ONE central opening
        # (the pass, then the inner choke), the last wall has the two exits a basin leads to.
        passes = topo["separators"]
        total = passes + 1
        centres = []
        for k in range(total):
            x = round((bx + (k - (total - 1) / 2) * 6 * STEP) / STEP) * STEP
            geometry["walls"].append({"x": x, "relief": WALL_RELIEF, "openings_z": []})
            g.fill_rect(x - STEP, x + STEP, 0, size["z"], WALL_RELIEF)
            openings = [cz - 4 * STEP, cz + 4 * STEP] if k == total - 1 else [cz]
            for oz in openings:
                for r in range(g.rows + 1):
                    for c in range(g.cols + 1):
                        if abs(c * STEP - x) <= STEP and abs(r * STEP - oz) <= STEP:
                            g.h[r][c] = 0.0
            geometry["walls"][-1]["openings_z"] = openings
            centres.append((x, openings))
        exits = [(centres[-1][0], oz) for oz in centres[-1][1]]
        def through(x, z):  # cross a wall perpendicular to it, never diagonally through its flank
            return [[x - 2 * STEP, z], [x, z], [x + 2 * STEP, z]]
        approach = [p for x, _ in centres[:-1] for p in through(x, cz)]
        geometry["alternatives"] = {
            "short": [list(start), *approach, *through(*exits[0]), list(goal)],
            "long": [list(start), *approach, *through(*exits[1]), list(goal)]}
        geometry["stations"] = [{"name": "exit-a", "position": list(exits[0]), "role": "deploy_around_exit"},
                                {"name": "exit-b", "position": list(exits[1]), "role": "deploy_around_exit"}]
    elif family == "ridge_overwatch":
        # A traversable ridge beside the route. Source-distance coverage is a
        # potential station use, never a native LOS or an elevation bonus claim.
        weapon = source_max_range(units, case["_attacker_names"])
        sight = max_sight(units, case["_attacker_names"])
        dx = max(64.0, min(weapon, sight) * 0.55)
        hx, hz = goal[0] - dx, goal[1] + min(96.0, dx * 0.5)
        relief = float(topo["relief"])
        radius = max(512.0, math.ceil(relief * 4.0 / STEP) * STEP)
        for r in range(g.rows + 1):
            for c in range(g.cols + 1):
                d = math.hypot(c * STEP - hx, r * STEP - hz)
                g.h[r][c] = max(0.0, relief * (1.0 - d / radius))
        geometry["alternatives"] = {"short": [list(start), list(goal)],
                                    "long": [list(start), [hx, hz], list(goal)]}
        geometry["stations"] = [{"name": "ridge-overwatch", "position": [hx, hz], "elevation": relief,
                                  "role": "potential_sensor_fire_coverage", "objective": list(goal),
                                  "source_max_weapon_range": weapon, "source_max_sight": sight}]
    elif family in ("canyon_staged", "choke_with_bypass"):
        canyon = family == "canyon_staged"
        count = 1 if canyon else topo["separators"]
        centres = [bx + (k - (count - 1) / 2) * 6 * STEP for k in range(count)]
        gap = max(STEP, math.ceil(topo["gap_to_formation_ratio"] * formation_w / STEP) * STEP) if canyon else 2 * STEP
        # Finite wall ends create the bypass; the canyon wall reaches map edges.
        end = size["z"] if canyon else size["z"] - 6 * STEP
        for x in centres:
            g.fill_rect(x - STEP, x + STEP, 0, end, WALL_RELIEF)
            for r in range(g.rows + 1):
                for c in range(g.cols + 1):
                    if abs(c * STEP - x) <= STEP and cz - gap / 2 <= r * STEP <= cz + gap / 2 + STEP:
                        g.h[r][c] = 0.0
            geometry["walls"].append({"x": x, "z_from": 0, "z_to": end, "relief": WALL_RELIEF})
        short = [list(start), *[[x + dx, cz] for x in centres for dx in (-2 * STEP, 0, 2 * STEP)], list(goal)]
        if canyon:
            stage = [bx - max(6 * STEP, formation_w), cz + 4 * STEP]
            long = [list(start), stage, [bx - 2 * STEP, cz], [bx, cz], [bx + 2 * STEP, cz], list(goal)]
            geometry["stations"] = [{"name": "staging-area", "position": stage, "role": "stage_before_crossing",
                                      "formation_width": formation_w, "staging_width": max(formation_w, 4 * STEP)}]
        else:
            lane = size["z"] - 3 * STEP
            long = [list(start), [centres[0] - 2 * STEP, lane], [centres[-1] + 2 * STEP, lane], list(goal)]
        geometry["alternatives"] = {"short": short, "long": long}
        geometry["gate"] = {"x": centres[0], "z": cz, "gap_width": gap, "formation_width": formation_w}
    elif family == "own_structure_lane":
        # Friendly bodies are scenario entities, deliberately absent from the
        # map mask: the runtime must include own/nanoframe occupancy itself.
        body = units[case["_blocker_name"]]["simulation"]["radius"]
        mover = max(units[n]["simulation"]["radius"] for n in case["_force_names"])
        gap = max(24.0, mover)
        geometry["own_bodies"] = [{"position": [bx, cz + sign * (2 * body + gap)],
                                   "radius": body, "definition": case["_blocker_name"]} for sign in (0, 1)]
        geometry["alternatives"] = {"short": [list(start), list(goal)],
                                    "long": [list(start), [bx - 512, cz + 768], [bx + 512, cz + 768], list(goal)]}
        geometry["lane"] = {"body_gap": gap, "largest_mobile_diameter": 2 * mover}
    else:
        raise Refused(f"unrealized family {family}")
    return size, g, geometry


# ------------------------------------------------------------------ one case
def realize(case, units, pools, profiles_classes=None):
    if case["family"] in DEFERRED:
        raise Refused(f"family {case['family']} is not realized in this slice (deferred: {', '.join(DEFERRED)})")
    if case["family"] not in REALIZED:
        raise Refused(f"unknown family {case['family']}")
    rng = random.Random(case["seed"])
    count = case["force_units_per_side"]
    quiet_control = case["threat_pattern"] == "quiet_choke_defense"
    factions = [rng.choice(sorted(pools)), rng.choice(sorted(pools))]
    rosters, used = [], []
    for side in (0, 1):
        faction, names = roster(units, pools, factions, side, count, _labels(case), rng)
        factions[side] = faction
        rosters.append(names)
        used.append(names)
    case = dict(case, _force_names=sorted({n for r in rosters for n in r}),
                _blocker_name=pools[factions[0]]["asset"], _attacker_names=sorted(set(rosters[0])))
    radius = max(units[n]["simulation"]["radius"] for r in rosters for n in r)
    spacing = max(128, math.ceil((2 * radius + 40) / 16) * 16)
    fw, columns = formation_width(count, spacing)
    size, grid, geometry = author(case, units, fw, spacing, rng)
    orientation = case["orientation"]
    osize = map_size(size, orientation)
    heights = grid.oriented_heights(orientation)
    all_classes = classes_for(_labels(case)) | {units[n]["movement_class"].upper() for r in rosters for n in r}
    selected = sorted(all_classes | set(REFERENCE_CLASSES))
    closure_seeds = [name for names in rosters for name in names] + [pools[factions[1]]["asset"]]
    closure_seeds += [body["definition"] for body in geometry.get("own_bodies", [])]
    if not quiet_control:
        closure_seeds += [pools[factions[side]]["radar"] for side in (0, 1)]
    class_closure = runtime_class_closure(closure_seeds, units)
    runtime_classes = set(class_closure["ground_classes"])
    terrain_layers = base.movement.passability_from_height(heights, sorted(set(selected) | runtime_classes))
    terrain = {"source_version": 1, "map_name": f"ACH terrain-choice {case['family']} {case['id']}",
               "width": osize["x"], "depth": osize["z"], "heights": heights, "passability": terrain_layers,
               "water_level": 0, "static_blockers": [], "metal_nodes": [], "continuous_metal": None,
               "geothermal_nodes": [], "wind_min": 0, "wind_max": 0, "tidal": 0}
    terrain["content_hash"] = "authored-sha256:" + base.digest(base.raw(terrain))
    # Oriented corridors/stations.
    def o(p):
        return [round(v, 3) for v in map_point(p, size, orientation)]
    alternatives = {name: [o(p) for p in pts] for name, pts in geometry["alternatives"].items()}
    start, goal = o(geometry["start"]), o(geometry["goal"])
    stations = [dict(s, position=o(s["position"])) for s in geometry["stations"]]
    # spawns: packed on a collision-free lattice in the east frame, then mapped by the orientation isometry
    east_layers = {l["movement_class"]: l for l in base.movement.passability_from_height(grid.oriented_heights("east"), selected)}
    taken = [(geometry["goal"], 160.0)]
    for dz in (-320, 320):
        taken.append(((geometry["goal"][0], geometry["goal"][1] + dz), 80.0))
    for body in geometry.get("own_bodies", []):
        taken.append((body["position"], body["radius"] + spacing / 2))
    anchors = _anchors(case, geometry, size, spacing)
    placed = []
    for side, names in enumerate(rosters):
        for i, name in enumerate(names):
            anchor, xlimits = anchors[(side, i)]
            cls = units[name]["movement_class"].upper()
            p = _place(east_layers[cls], anchor, xlimits, units[name]["simulation"]["radius"], spacing, taken, size)
            taken.append((p, spacing / 2))
            placed.append((side, i, name, p))
    spawns = [{"definition": name, "side": side, "name": f"mobile-{side}-{i}",
               "position": dict(zip(("x", "z"), (round(v, 3) for v in map_point(p, size, orientation))))}
              for side, i, name, p in placed]
    for i, body in enumerate(geometry.get("own_bodies", [])):
        spawns.append({"definition": body["definition"], "side": 0, "name": f"lane-body-{i}",
                       "position": dict(zip(("x", "z"), o(body["position"])))})
    asset_pos = dict(zip(("x", "z"), goal))
    spawns.append({"definition": pools[factions[1]]["asset"], "side": 1, "name": "protected-asset", "position": asset_pos})
    for side in (0, 1):
        if quiet_control:
            continue  # no remote radar/scout may inject enemy contacts into the quiet control
        dz = -320 if side == 0 else 320
        p = map_point((geometry["goal"][0], geometry["goal"][1] + dz), size, orientation)
        spawns.append({"definition": pools[factions[side]]["radar"], "side": side, "name": f"radar-{side}",
                       "position": {"x": round(p[0], 3), "z": round(p[1], 3)}})
    base.validate_layout(spawns, units, osize)
    slowest = min(units[n]["simulation"]["max_speed"] for r in rosters for n in r)
    horizon = math.ceil(((2 * (osize["x"] + osize["z"]) / slowest) + 120) * 30 / 300) * 300
    allowance = base.weapon_energy_allowance(spawns, units, horizon)
    bank = max(100000, math.ceil(max(allowance) / 1000) * 1000)
    bots = []
    for side in (0, 1):
        bots.append({"mission": "raid" if side == 0 else "defend", "rally": asset_pos,
                     "region": {"center": {"x": osize["x"] / 2, "z": osize["z"] / 2},
                                "radius": math.hypot(osize["x"], osize["z"]) / 2 + 64},
                     "deadline": horizon, "expires": horizon + 30, "cadences": {"execution": 15},
                     "combat_execution": "coordinated", "platoon_policy": "coordinated",
                     "initial_squad_size": min(count, 8), "request_reinforcement": False,
                     "product": pools[factions[side]]["product"], "destruction_evidence": "witnessed",
                     "station_recovery": "supported", "surround_transit": "separated"})
    role_contracts = []
    if quiet_control:
        # OperationsController::order maps Hold to OccupyUntil { region,
        # tick: deadline }. This is an actual supported role, with no RAID
        # target or implied damage/pressure objective on either side.
        for side, bot in enumerate(bots):
            own = [s for s in spawns if s["side"] == side and s["name"].startswith("mobile-")]
            authored_anchor = anchors[(side, 0)][0]
            center = o(authored_anchor)
            radius = max(math.dist(center, (s["position"]["x"], s["position"]["z"])) +
                         units[s["definition"]]["simulation"]["radius"] + 64.0 for s in own)
            radius = max(256.0, math.ceil(radius / 16) * 16)
            bot.update(mission="hold", rally=dict(zip(("x", "z"), center)),
                       region={"center": dict(zip(("x", "z"), center)), "radius": radius})
            role_contracts.append({"side": side, "mission": "hold", "success_kind": "occupy_until",
                                   "region": bot["region"], "until_tick": horizon,
                                   "role": "quiet_choke_occupation" if side == 0 else "remote_hold_control",
                                   "target": None, "requires_pressure": False,
                                   "native_acceptance": "actual issued mission must be Hold with matching OccupyUntil region/deadline; observed occupation/pressure unqualified"})
    else:
        role_contracts = [{"side": 0, "mission": "raid", "success_kind": "destroy", "target": "protected-asset"},
                          {"side": 1, "mission": "defend", "success_kind": "protect_until", "target": "protected-asset"}]
    scenario = {"schema_version": 1, "name": f"terrain-choice-{case['split']}-{case['family']}-{case['id']}",
                "seed": case["seed"], "map_size": osize, "max_ticks": horizon, "catalog_path": "../inputs/catalog.json",
                "map_path": None, "spawns": spawns, "mission_targets": [None, None] if quiet_control else ["protected-asset"] * 2, "bots": bots,
                "scout_assignments": [[], []], "starting_resources": {"metal": 0, "energy": bank},
                "base_storage": {"metal": 1000, "energy": bank},
                "sensors": [{"sight": 0, "radar": 0, "error": 8} for _ in (0, 1)]}
    details = {"id": case["id"], "split": case["split"], "family": case["family"], "variant": case["variant"],
               "ancestry": curriculum.ancestry_of(case), "orientation": orientation, "class_mix": case["class_mix"],
               "threat_pattern": case["threat_pattern"], "force_units_per_side": count, "seed": case["seed"],
               "factions": factions, "selected_movement_layers": sorted(all_classes), "reference_movement_layers": list(REFERENCE_CLASSES),
               "source_movement_layers": sorted(runtime_classes),
               "native_class_closure": class_closure,
               "mobile_definitions": [dict(sorted(Counter(r).items())) for r in rosters],
               "mobile_values": [sum(base.value(units[n], 60) for n in r) for r in rosters],
               "resource_parity": "NOT balanced: sampled equal unit counts, source resource values recorded only",
               "start": start, "goal": goal, "alternatives": alternatives, "stations": stations,
               "walls": geometry["walls"], "gate": geometry.get("gate"),
               "own_bodies": [dict(b, position=o(b["position"])) for b in geometry.get("own_bodies", [])],
               "lane": geometry.get("lane"),
               "formation_width": fw, "spacing": spacing,
               "threatened_alternatives": sorted(_threatened(case["threat_pattern"])),
               "positive_teaching_label": False, "native_feasibility": "unknown", "pressure": "unknown",
               "headroom": "unknown",
               "family_geometry_realized": True,
               "role_contracts": role_contracts,
               "scenario_role_admission": ("typed quiet Hold/OccupyUntil control realized for both sides; observed occupation and pressure remain unqualified"
                    if quiet_control else
                    "Raid/Defend fixture; stations, staging/refusal and exit deployment are inspectable intent, not selectable runtime actions"),
               "actual_bot_missions": [b["mission"] for b in bots]}
    details["admission"] = admit(scenario, terrain, details, units, case)
    return scenario, terrain, details


def _labels(case):
    return {"bot_only": ["BOT"], "tank_only": ["TANK3"], "bot_tank": ["BOT", "TANK3"], "tbot_all_terrain": ["TBOT3"],
            "bot_tbot": ["BOT", "TBOT3"]}[case["class_mix"]]


def _threatened(pattern):
    return {"short_threatened_long_safe": {"short"}, "short_safe_long_threatened": {"long"},
            "both_threatened": {"short", "long"}, "neither_threatened": set(), "unknown_enemy_profile": {"short"},
            "quiet_choke_defense": set()}[pattern]


def _anchors(case, geometry, size, spacing):
    """(side, index) -> (anchor point, (xmin, xmax)). Attackers start west of the first wall; threatened alternatives are
    held by half the defenders just beyond that alternative's last turn, the rest guard the objective."""
    count = case["force_units_per_side"]
    threatened = sorted(_threatened(case["threat_pattern"]))
    wall_xs = [w["x"] for w in geometry["walls"]]
    west_limit = (min(wall_xs) - 3 * STEP) if wall_xs else size["x"] / 2 - 3 * STEP
    goal = geometry["goal"]
    holders = (count + 1) // 2 if threatened else 0
    out = {}
    for i in range(count):
        if case["threat_pattern"] == "quiet_choke_defense":
            width, _ = formation_width(count, spacing)
            guard_x = min(wall_xs) - max(4 * STEP, width + 2 * STEP)
            out[(0, i)] = ((guard_x, geometry["start"][1]), (16.0, west_limit))
        else:
            out[(0, i)] = (tuple(geometry["start"]), (16.0, west_limit))
        if i < holders:
            leg = geometry["alternatives"][threatened[i % len(threatened)]][-2]
            out[(1, i)] = ((leg[0] + 384, leg[1]), (min(wall_xs, default=0) + 3 * STEP, goal[0] - 640))
        else:
            out[(1, i)] = ((goal[0] - 512, goal[1] + 768), (min(wall_xs, default=0) + 3 * STEP, size["x"] - 16.0))
    return out


def _place(layer, anchor, xlimits, radius, spacing, taken, size):
    """Nearest lattice point to the anchor that is passable, inside the map and x limits, and clear of every taken disc."""
    ring = 0
    while ring < 400:
        for dx in range(-ring, ring + 1):
            for dz in range(-ring, ring + 1):
                if max(abs(dx), abs(dz)) != ring:
                    continue
                p = (anchor[0] + dx * spacing, anchor[1] + dz * spacing)
                if not (xlimits[0] <= p[0] <= xlimits[1]) or not (radius + 16 <= p[1] <= size["z"] - radius - 16):
                    continue
                if not passable_at(layer, p):
                    continue
                if all(math.dist(p, q) >= max(r, spacing / 2) + spacing / 2 for q, r in taken):
                    return p
        ring += 1
    raise Refused("no clear lattice position for a unit")


# ------------------------------------------------------------------ offline geometry admission
def admit(scenario, terrain, details, units, case):
    """Admission only. Returns {problems, checks}; a nonempty problems list means the case is not emitted."""
    problems, checks = [], {}
    by_class = {layer["movement_class"]: layer for layer in terrain["passability"]}
    class_closure = runtime_class_closure([spawn["definition"] for spawn in scenario["spawns"]], units)
    checks["native_class_closure"] = class_closure
    if "BOT" not in by_class:
        problems.append("native startup default BOT movement class absent from emitted map")
    for cls in class_closure["ground_classes"]:
        if cls not in by_class:
            problems.append(f"reachable runtime movement class {cls!r} absent from emitted map")
    for spawn in scenario["spawns"]:
        cls = units[spawn["definition"]].get("movement_class") or ""
        if cls and cls not in by_class:
            problems.append(f"{spawn['name']} runtime movement class {cls!r} absent from emitted map")
        elif cls and not passable(by_class[cls], cell_of((spawn["position"]["x"], spawn["position"]["z"]))):
            problems.append(f"{spawn['name']} stands on a cell impassable for {cls}")
        elif not cls and spawn["name"].startswith("mobile-"):
            problems.append(f"{spawn['name']} has no known runtime movement class")
    checks["source_movement_layers"] = sorted({units[s["definition"]].get("movement_class") for s in scenario["spawns"]
        if units[s["definition"]].get("movement_class")})
    if problems:
        checks["geometry_status"] = "offline admission refused; exact runtime classes unavailable; native feasibility UNKNOWN"
        return {"problems": problems, "checks": checks}
    access = {}
    sides0 = {units[s["definition"]]["movement_class"] for s in scenario["spawns"]
              if s["side"] == 0 and s["name"].startswith("mobile-")}
    for name, pts in details["alternatives"].items():
        access[name] = {cls: polyline_clear(by_class[cls], [tuple(p) for p in pts]) for cls in sorted(sides0)}
    checks["alternative_clear_by_attacker_class"] = access
    checks["any_route_exists_per_attacker_class"] = {
        cls: reachable(by_class[cls], tuple(details["start"]), tuple(details["goal"])) for cls in sorted(sides0)}
    fam = case["family"]
    if fam == "flat_control":
        if not all(all(v.values()) for v in access.values()):
            problems.append("flat control must be fully passable for every attacker class")
    elif fam == "large_force_gate":
        gate = details["gate"]
        checks["gate_width"], checks["formation_width"] = gate["gap_width"], gate["formation_width"]
        checks["staging_infeasible_by_construction"] = gate["gap_width"] < gate["formation_width"]
        if details["force_units_per_side"] >= 41 and not gate["gap_width"] < gate["formation_width"]:
            problems.append("large-force gate is not narrower than the formation")
        gate_point = tuple(map_point((gate["x"], gate["z"]), _auth_size(terrain, details), details["orientation"]))
        across = "z" if details["orientation"] in ("east", "west") else "x"
        measured = {cls: free_width(by_class[cls], gate_point, across) for cls in sorted(sides0)}
        checks["measured_gate_free_width_by_class"] = measured
        for cls, width in measured.items():
            if width < STEP:
                problems.append(f"gate is blocked or narrower than one cell for {cls}")
            constrained = not all(by_class[cls]["passable"])  # an all-terrain class sees no gate at all
            if constrained and details["force_units_per_side"] >= 41 and not width < details["formation_width"]:
                problems.append(f"measured gate for {cls} is not narrower than the formation")
        if not all(access["long"].values()):
            problems.append("the exterior bypass lane is blocked for an attacker class")
    elif fam == "hill_decoy":
        station = details["stations"][0]
        goal = tuple(details["goal"])
        required = station["no_value_distance_required"]
        far = math.dist(tuple(station["position"]), goal)
        route = [tuple(p) for p in details["alternatives"]["short"]]
        nearest_route = min(math.dist(tuple(station["position"]), (a[0] + (b[0] - a[0]) * t / 20, a[1] + (b[1] - a[1]) * t / 20))
                            for a, b in zip(route, route[1:]) for t in range(21))
        checks["decoy_to_objective"], checks["decoy_to_short_route"], checks["required_no_value_distance"] = far, nearest_route, required
        if not far > required or not nearest_route > required:
            problems.append("hill is within sensor/weapon reach of the route or objective, so it is not a decoy")
        if not station["elevation"] > 0:
            problems.append("hill has no relief")
    elif fam == "double_exit_choke":
        a, b = (tuple(s["position"]) for s in details["stations"])
        checks["exit_separation"] = math.dist(a, b)
        if not checks["exit_separation"] >= 4 * STEP:
            problems.append("the two exits are not separated")
        for cls in sorted(sides0):
            if not all(access[n][cls] for n in access):
                problems.append(f"both exits must be passable for {cls}")
    if fam in ("canyon_staged", "choke_with_bypass"):
        if not all(all(v.values()) for v in access.values()):
            problems.append("an authored crossing or bypass is blocked")
        gate = details["gate"]
        point = tuple(map_point((gate["x"], gate["z"]), _auth_size(terrain, details), details["orientation"]))
        across = "z" if details["orientation"] in ("east", "west") else "x"
        checks["measured_gate_free_width_by_class"] = {c: free_width(by_class[c], point, across) for c in sorted(sides0)}
        checks["narrower_than_formation_by_class"] = {c: w < details["formation_width"] for c, w in checks["measured_gate_free_width_by_class"].items()}
        checks["staging_intent_applicable"] = fam == "canyon_staged" and any(checks["narrower_than_formation_by_class"].values())
        checks["quiet_control_pressure"] = "unknown; quiet is deployment intent, not measured absence of pressure" if case["threat_pattern"] == "quiet_choke_defense" else "not quiet control"
    if fam == "ridge_overwatch":
        station = details["stations"][0]
        d = math.dist(station["position"], details["goal"])
        checks["station_to_objective"] = d
        checks["source_weapon_distance_coverage"] = d <= station["source_max_weapon_range"]
        checks["source_sight_distance_coverage"] = d <= station["source_max_sight"]
        checks["sensor_fire_gain"] = "unknown; source distance coverage is not LOS or relative gain"
        if not all(all(v.values()) for v in access.values()) or not checks["source_weapon_distance_coverage"] or not checks["source_sight_distance_coverage"]:
            problems.append("ridge station lacks passable access or source-distance coverage")
    if fam == "own_structure_lane":
        def segment_distance(p, a, b):
            dx, dz = b[0] - a[0], b[1] - a[1]
            t = max(0.0, min(1.0, ((p[0] - a[0]) * dx + (p[1] - a[1]) * dz) / max(1e-12, dx*dx + dz*dz)))
            return math.dist(p, (a[0] + t*dx, a[1] + t*dz))
        mobile_radius = max(units[s["definition"]]["simulation"]["radius"] for s in scenario["spawns"] if s["name"].startswith("mobile-0-"))
        clear = {name: all(segment_distance(body["position"], a, b) > body["radius"] + mobile_radius
                          for a, b in zip(points, points[1:]) for body in details["own_bodies"])
                 for name, points in details["alternatives"].items()}
        checks["own_body_clear_alternatives"] = clear
        checks["own_bodies_runtime_occupancy"] = "scenario entities; not terrain passability"
        if clear["short"] or not clear["long"]:
            problems.append("friendly bodies must block direct body clearance while preserving the bypass")
    checks["blocked_wall_cells_present"] = any(not all(by_class[c]["passable"]) for c in REFERENCE_CLASSES) if fam not in (
        "flat_control", "hill_decoy", "ridge_overwatch", "own_structure_lane") else None
    checks["tbot3_unconstrained_by_walls"] = (all(by_class["TBOT3"]["passable"]) if "TBOT3" in by_class
                                              and fam not in ("flat_control", "hill_decoy", "ridge_overwatch", "own_structure_lane") else None)
    if fam not in ("flat_control", "hill_decoy", "ridge_overwatch", "own_structure_lane") and not checks["blocked_wall_cells_present"]:
        problems.append("walls produced no impassable cells (relief below every class slope limit)")
    role_errors = validate_role_contracts(scenario, details)
    problems.extend(role_errors)
    checks["typed_scenario_roles"] = details["role_contracts"]
    if case["threat_pattern"] == "quiet_choke_defense":
        checks["quiet_control_has_attack_order"] = any(b["mission"] == "raid" for b in scenario["bots"])
        checks["quiet_control_has_remote_contact_sensor"] = any(s["name"].startswith("radar-") for s in scenario["spawns"])
        checks["quiet_initial_nominal_range_overlap"] = any(
            math.dist((a["position"]["x"], a["position"]["z"]), (b["position"]["x"], b["position"]["z"])) <=
                source_max_range(units, [a["definition"]]) + units[b["definition"]]["simulation"]["radius"]
            for a in scenario["spawns"] if a["name"].startswith("mobile-")
            for b in scenario["spawns"] if b["side"] != a["side"] and b["name"].startswith("mobile-"))
    checks["geometry_status"] = "offline admission only; native feasibility, pressure and headroom are UNKNOWN"
    return {"problems": problems, "checks": checks}


def validate_role_contracts(scenario, details):
    """Pure source-backed semantic admission, distinct from observed success.

    See ach-core brains/operations.rs initial Hold/Defend/Raid order mapping.
    A later native validity receipt must join the actual mission records; this
    function cannot observe native occupation or pressure.
    """
    problems = []
    for contract in details["role_contracts"]:
        side = contract["side"]
        bot = scenario["bots"][side]
        if bot["mission"] != contract["mission"]:
            problems.append(f"side{side} role differs from typed contract")
        target = scenario["mission_targets"][side]
        if contract["success_kind"] == "occupy_until":
            if bot["mission"] != "hold" or target is not None or bot.get("target") is not None:
                problems.append(f"side{side} quiet control must be target-free Hold, never Raid/Destroy")
            if bot["region"] != contract["region"] or bot["deadline"] != contract["until_tick"]:
                problems.append(f"side{side} Hold region/deadline differs from OccupyUntil contract")
            center = tuple(bot["region"]["center"][k] for k in ("x", "z"))
            for spawn in scenario["spawns"]:
                if spawn["side"] == side and spawn["name"].startswith("mobile-") and math.dist(
                        center, (spawn["position"]["x"], spawn["position"]["z"])) > bot["region"]["radius"]:
                    problems.append(f"{spawn['name']} starts outside its declared Hold occupation region")
        elif target != contract["target"]:
            problems.append(f"side{side} target differs from typed contract")
    return problems


def _auth_size(terrain, details):
    return {"x": terrain["width"], "z": terrain["depth"]} if details["orientation"] in ("east", "west") else {
        "x": terrain["depth"], "z": terrain["width"]}


# ------------------------------------------------------------------ bundle
def build(out, *, catalog_path=CATALOG, pools_path=POOLS, seed=1054, families=REALIZED, cases_per_ancestry=None,
          consumed=frozenset()):
    out = Path(out)
    if out.exists():
        raise Refused("refusing to overwrite existing output")
    unknown = set(families) - set(REALIZED)
    if unknown:
        raise Refused(f"unrealized families requested: {sorted(unknown)} (realized: {list(REALIZED)})")
    units = base.read(catalog_path)["unit_catalog"]
    pools = base.read(pools_path)["factions"]
    base.validate_inputs(units, pools, 60)
    full = curriculum.build(seed, cases_per_ancestry)
    problems = curriculum.validate(full, consumed) if cases_per_ancestry is None else []
    if problems:
        raise Refused("curriculum specification invalid: " + "; ".join(problems[:3]))
    selected = [c for c in full if c["family"] in families]
    deferred = Counter(c["family"] for c in full if c["family"] not in families)
    files = {"inputs/catalog.json": Path(catalog_path).read_bytes(), "inputs/faction-pools.json": Path(pools_path).read_bytes(),
             "inputs/movement-profiles.json": PROFILES.read_bytes()}
    records = []
    for index, case in enumerate(selected):
        scenario, terrain, details = realize(case, units, pools)
        if details["admission"]["problems"]:
            raise Refused(f"{case['id']} ({case['family']}): admission failed: {details['admission']['problems']}")
        rel = f"{case['split']}/{index:04d}-{case['family']}-{case['id']}.json"
        map_file = f"map-{case['id']}.json"
        scenario["map_path"] = "../inputs/" + map_file
        files[rel] = base.raw(scenario)
        files["inputs/" + map_file] = base.raw(terrain)
        records.append(dict(details, file=rel, map_file=map_file))
    splits = {s: sorted({r["ancestry"] for r in records if r["split"] == s}) for s in curriculum.SPLITS}
    manifest = {
        "schema_version": 1, "format": "ach-1203-terrain-choice-realized-v1",
        "status": "all family geometries constructed; scenario-role limitations explicit; no native/preview/pressure/headroom/teaching label",
        "generator_sha256": base.digest(Path(__file__).read_bytes()), "python_version": sys.version.split()[0],
        "settings": {"seed": seed, "families": list(families), "cases_per_ancestry": cases_per_ancestry},
        "source_sha256": {"catalog": base.digest(Path(catalog_path).read_bytes()), "pools": base.digest(Path(pools_path).read_bytes()),
                          "profiles": base.digest(PROFILES.read_bytes()),
                          "curriculum": base.digest((TOOLS / "terrain_choice_curriculum.py").read_bytes()),
                          "movement_helper": base.digest(Path(base.movement.__file__).read_bytes())},
        "realized_families": list(families), "not_yet_realized": dict(sorted(deferred.items())),
        "ancestries_by_split": splits, "cases": records,
        "limitations": [
            "Authored map with the pinned binary corner-slope approximation, not native BAR terrain parity.",
            "Geometry admission shows connectivity, widths and hill-distance facts only; it is not native feasibility.",
            "Equal sampled unit counts are not resource parity; source values are recorded, not balanced.",
            "Defender placement is deployment intent: runtime contact identity, fire coverage and route clearance remain unknown.",
            "Quiet controls use actual supported Hold/OccupyUntil roles; observed occupation/pressure still requires separate validity receipts.",
            "Station selection, staging/refusal and deployment-around-exits remain intent, not runtime action execution.",
            "Ridge distance coverage does not prove LOS, sensor/fire gain or height benefit."],
        "outputs": {k: base.digest(v) for k, v in sorted(files.items())},
    }
    out.mkdir(parents=True)
    for name, data in files.items():
        path = out / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(data)
    (out / "manifest.json").write_bytes(base.raw(manifest))
    return manifest


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--seed", type=int, default=1054)
    parser.add_argument("--families", nargs="+", default=list(REALIZED))
    parser.add_argument("--cases-per-ancestry", type=int, help="small template: this many cases per ancestry")
    args = parser.parse_args(argv)
    try:
        counts = None if args.cases_per_ancestry is None else {s: args.cases_per_ancestry for s in curriculum.SPLITS}
        manifest = build(args.out, seed=args.seed, families=tuple(args.families), cases_per_ancestry=counts)
    except (Refused, ValueError, OSError, KeyError) as error:
        parser.exit(1, f"prepare_terrain_choice_curriculum: {error}\n")
    print(json.dumps({"output": str(args.out), "cases": len(manifest["cases"]), "not_yet_realized": manifest["not_yet_realized"],
                      "status": manifest["status"]}, indent=1))


if __name__ == "__main__":
    main()
