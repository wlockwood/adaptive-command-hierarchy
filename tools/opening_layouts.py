#!/usr/bin/env python3
"""Whole-layout opening inputs (ACH-1147): a finite, source-backed layout/split manifest.

Pure geometry and file generation. No simulator, no outcomes, no native call: every
check here is a source or geometry property. Outputs are UNQUALIFIED PROPOSALS until
root runs the physical checks named in the manifest's `acceptance` list.

    python tools/opening_layouts.py generate --out DIR --seed N --train 3 --selection 1 --held-out 2
    python tools/opening_layouts.py verify DIR/manifest.json

Layout = terrain + metal resources + topology + one source wind regime (a "whole layout").
Reversal twins (orientation A/B: same map, `starts` and `plans` reversed) and episode
seeds are NEVER new layouts; the split unit is the whole layout and families never
cross splits. Movement masks come from local slope and the pinned BAR ground-movement
classes (tools/movement_terrain.py), never from absolute elevation.
"""
import argparse
import copy
import hashlib
import heapq
import json
import math
import os
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
from movement_terrain import load_profiles, passability_from_height  # noqa: E402

ROOT = HERE.parent
SCHEMA = "ach-opening-layouts-v1"
SOURCE_SCHEMA = "ach-opening-layouts-source-v1"
SPLITS = ("train", "selection", "held_out")
ARMS = ("baseline", "rolling", "protected")
ARM_KEYS = ("builder_scheduling", "adaptive_economy")
FACING_FLIP = {"east": "west", "west": "east", "north": "south", "south": "north"}


# ----------------------------------------------------------------------- basics

def encoded(value):
    return (json.dumps(value, indent=2, sort_keys=True, allow_nan=False) + "\n").encode("utf-8")


def sha(data):
    return hashlib.sha256(data).hexdigest()


def digest(value):
    return sha(encoded(value))


def _rel(path):
    path = Path(path).resolve()
    try:
        return path.relative_to(ROOT).as_posix()
    except ValueError:
        return str(path)


def _abs(text, base=ROOT):
    path = Path(text)
    return path if path.is_absolute() else (Path(base) / path)


def _read(path):
    data = Path(path).read_bytes()

    def refuse(token):
        raise ValueError(f"non-finite JSON constant {token} in {path}")
    return json.loads(data.decode("utf-8-sig"), parse_constant=refuse), sha(data), len(data)


def _is_int(value, low, high):
    return type(value) is int and low <= value <= high


def default_source_config():
    """Repository inputs and explicit generation bounds. Paths are repo-relative."""
    near = [[1792, 1920, 2500], [2304, 2176, 2500]]
    flank = [[1024, 3264, 2000], [3072, 832, 2000]]
    center = [[2048, 2048, 3000]]
    scenarios = "examples/bar-opening/scenarios/opening-adaptive-"
    return {
        "schema": SOURCE_SCHEMA,
        "wind_regimes": [{"name": "no-wind", "scenario": scenarios + "no-wind.json"},
                         {"name": "variable-wind", "scenario": scenarios + "variable-wind.json"},
                         {"name": "high-wind", "scenario": scenarios + "high-wind.json"}],
        "reference_scenario": scenarios + "variable-wind.json",
        "arm_sources": {"baseline": "examples/bar-opening/expansion/open-baseline.json",
                        "rolling": "examples/bar-opening/expansion/open-rolling.json",
                        "protected": "examples/bar-opening/expansion/open-protected.json"},
        "movement_profiles": "tools/fixtures/bar-ground-movement-v1.json",
        "commander_alias": {"COMMANDERBOT": "BOT3"},
        "bounds": {"max_layouts_total": 16, "max_per_split": 8, "max_seeds_per_layout": 8,
                   "min_node_separation": 500, "edge_margin": 256, "added_node_min_start_distance": 1200,
                   "blocker_clearance": 128, "base_flat_radius": 800, "economy_path_radius": 2600,
                   "nearest_k": 5, "max_side_imbalance": 0.35, "max_detour_factor": 3.0,
                   "ramp_safety": 0.7, "wall_rise": 256, "serpentine_half_gap": 192,
                   "yield_values": [2000, 2500, 3000], "ring_cells": 3},
        "node_sets": {"center": center, "near": near, "flank": flank, "wide": near + flank,
                      "hub-flank": center + flank},
        "families": [
            {"family": "open", "params": [{}], "node_sets": ["center", "near", "flank", "wide", "hub-flank"]},
            {"family": "ridge", "node_sets": ["near", "flank", "wide"],
             "params": [{"gap_z": 2048, "half": 128}, {"gap_z": 2048, "half": 320},
                        {"gap_z": 1408, "half": 128}, {"gap_z": 1408, "half": 320}]},
            {"family": "plateau", "node_sets": ["center", "near", "hub-flank"],
             "params": [{"rise": 192}, {"rise": 384}]},
            {"family": "serpentine", "node_sets": ["center", "flank", "wide"],
             "params": [{"gap_z": 1792}, {"gap_z": 1280}]}],
        "family_policy": "disjoint",
    }


def _normalize_source(raw, base=ROOT):
    """Merge over defaults, validate, and return a path-normalized copy that is safe to embed."""
    default = default_source_config()
    if raw is None:
        raw = {}
    if not isinstance(raw, dict):
        raise ValueError("source_config must be an object")
    unknown = set(raw) - set(default)
    if unknown:
        raise ValueError(f"unknown source_config keys: {sorted(unknown)}")
    cfg = copy.deepcopy(default)
    for key, value in raw.items():
        if key == "bounds":
            extra = set(value) - set(default["bounds"])
            if extra:
                raise ValueError(f"unknown bounds: {sorted(extra)}")
            cfg["bounds"].update(value)
        else:
            cfg[key] = copy.deepcopy(value)
    if cfg["schema"] != SOURCE_SCHEMA:
        raise ValueError(f"source_config schema must be {SOURCE_SCHEMA}")
    if cfg["family_policy"] != "disjoint":
        raise ValueError("only family_policy 'disjoint' is implemented")
    regimes = cfg["wind_regimes"]
    if not isinstance(regimes, list) or not regimes or len({r.get("name") for r in regimes}) != len(regimes):
        raise ValueError("wind_regimes need unique names")
    for regime in regimes:
        regime["scenario"] = _rel(_abs(regime["scenario"], base))
    cfg["reference_scenario"] = _rel(_abs(cfg["reference_scenario"], base))
    if set(cfg["arm_sources"]) != set(ARMS):
        raise ValueError(f"arm_sources must name exactly {ARMS}")
    cfg["arm_sources"] = {k: _rel(_abs(v, base)) for k, v in cfg["arm_sources"].items()}
    cfg["movement_profiles"] = _rel(_abs(cfg["movement_profiles"], base))
    for name, value in cfg["bounds"].items():
        if name == "yield_values":
            if not value or any(isinstance(v, bool) or not isinstance(v, (int, float)) or v <= 0 for v in value):
                raise ValueError("yield_values must be positive numbers")
        elif isinstance(value, bool) or not isinstance(value, (int, float)) or not math.isfinite(value) or value <= 0:
            raise ValueError(f"bound {name} must be a positive finite number")
    for name, nodes in cfg["node_sets"].items():
        for node in nodes:
            if len(node) != 3 or node[2] not in cfg["bounds"]["yield_values"]:
                raise ValueError(f"node set {name}: nodes are [x, z, yield] with a declared yield value")
    families = [f["family"] for f in cfg["families"]]
    if len(set(families)) != len(families):
        raise ValueError("duplicate family")
    for fam in cfg["families"]:
        if fam["family"] not in ("open", "ridge", "plateau", "serpentine"):
            raise ValueError(f"unknown family {fam['family']!r}")
        if not set(fam["node_sets"]) <= set(cfg["node_sets"]):
            raise ValueError(f"family {fam['family']} names an unknown node set")
    return cfg


def _check_inputs(seed, counts, cfg):
    bounds = cfg["bounds"]
    if not _is_int(seed, 0, 2 ** 31 - 1):
        raise ValueError("seed must be an integer in [0, 2**31)")
    if not isinstance(counts, dict):
        raise ValueError("counts must be an object")
    extra = set(counts) - set(SPLITS) - {"seeds_per_layout"}
    if extra:
        raise ValueError(f"unknown counts keys: {sorted(extra)}")
    result = {}
    for split in SPLITS:
        if not _is_int(counts.get(split), 1, bounds["max_per_split"]):
            raise ValueError(f"counts[{split!r}] must be an integer in 1..{bounds['max_per_split']} whole layouts")
        result[split] = counts[split]
    if sum(result.values()) > bounds["max_layouts_total"]:
        raise ValueError(f"total whole layouts exceeds max_layouts_total {bounds['max_layouts_total']}")
    seeds = counts.get("seeds_per_layout", 2)
    if not _is_int(seeds, 1, bounds["max_seeds_per_layout"]):
        raise ValueError("seeds_per_layout out of bounds")
    result["seeds_per_layout"] = seeds
    return result


# --------------------------------------------------------------------- context

class Context:
    pass


def _resolve_in(scenario_path, relative):
    return (Path(scenario_path).parent / relative).resolve()


def _load_context(cfg):
    ctx = Context()
    ctx.cfg = cfg
    ctx.bounds = cfg["bounds"]
    ctx.inputs = []

    def take(role, path):
        data, digest_, size = _read(path)
        ctx.inputs.append({"role": role, "path": _rel(path), "sha256": digest_, "bytes": size})
        return data

    ref_path = _abs(cfg["reference_scenario"])
    ctx.reference = take("reference_scenario", ref_path)
    ctx.catalog_path = _resolve_in(ref_path, ctx.reference["catalog_path"])
    ctx.contract_path = _resolve_in(ref_path, ctx.reference["adaptive_energy"]["wind_contract_path"])
    ctx.catalog = take("catalog", ctx.catalog_path)
    ctx.contract = take("wind_contract", ctx.contract_path)
    ctx.profile_path = _abs(cfg["movement_profiles"])
    take("movement_profiles", ctx.profile_path)
    ctx.catalog_sha = sha(ctx.catalog_path.read_bytes())
    ctx.contract_sha = sha(ctx.contract_path.read_bytes())
    units = ctx.catalog["unit_catalog"]
    ctx.units = units
    ctx.classes = sorted({u["movement_class"] for u in units.values() if u.get("is_mobile")})
    profiles = load_profiles(ctx.profile_path)
    for alias, source in cfg["commander_alias"].items():
        profiles[alias.upper()] = copy.deepcopy(profiles[source.upper()])
        profiles[alias.upper()]["movement_class"] = alias.upper()
    ctx.profiles = profiles
    ctx.regimes = []
    allowed_diff = {"content_hash", "wind_min", "wind_max", "name", "map_name"}
    for regime in cfg["wind_regimes"]:
        spath = _abs(regime["scenario"])
        scenario = take(f"scenario:{regime['name']}", spath)
        if _resolve_in(spath, scenario["catalog_path"]) != ctx.catalog_path:
            raise ValueError(f"regime {regime['name']} uses a different catalog")
        if _resolve_in(spath, scenario["adaptive_energy"]["wind_contract_path"]) != ctx.contract_path:
            raise ValueError(f"regime {regime['name']} uses a different wind contract")
        differs = {k for k in set(scenario) | set(ctx.reference) if scenario.get(k) != ctx.reference.get(k)}
        if differs - {"name", "map_path"}:
            raise ValueError(f"regime {regime['name']} scenario differs from the reference beyond name/map_path: {sorted(differs)}")
        mpath = _resolve_in(spath, scenario["map_path"])
        template = take(f"template_map:{regime['name']}", mpath)
        ctx.regimes.append({"name": regime["name"], "scenario": scenario, "template": template})
    first = ctx.regimes[0]["template"]
    for regime in ctx.regimes[1:]:
        t = regime["template"]
        if {k for k in set(t) | set(first) if t.get(k) != first.get(k)} - allowed_diff:
            raise ValueError(f"template map of {regime['name']} differs from {ctx.regimes[0]['name']} beyond wind fields")
    grid = first["heights"]
    values = grid["values"]
    ctx.base = values[0]
    if any(v != ctx.base for v in values) or first["static_blockers"] != ctx.regimes[-1]["template"]["static_blockers"]:
        raise ValueError("template maps must be flat with identical blockers")
    ctx.cols, ctx.rows, ctx.step = grid["cols"], grid["rows"], grid["step_x"]
    ctx.size = (first["width"], first["depth"])
    ctx.arms = _arm_overlays(ctx, cfg)
    return ctx


def _arm_overlays(ctx, cfg):
    reference, overlays = ctx.reference, {}
    for arm in ARMS:
        path = _abs(cfg["arm_sources"][arm])
        config = take_json(ctx, f"arm_source:{arm}", path)
        if _resolve_in(path, config["catalog_path"]) != ctx.catalog_path or \
                _resolve_in(path, config["adaptive_energy"]["wind_contract_path"]) != ctx.contract_path:
            raise ValueError(f"arm {arm} binds a different catalog or wind contract")
        changed = {k: config[k] for k in config
                   if k not in ("name", "map_path", "capture_replay", "catalog_path", "adaptive_energy") and reference.get(k) != config[k]}
        if set(reference) - set(config) - {"name", "map_path", "capture_replay"}:
            raise ValueError(f"arm {arm} drops reference keys")
        if set(changed) - set(ARM_KEYS):
            raise ValueError(f"arm {arm} changes protected keys {sorted(set(changed) - set(ARM_KEYS))}")
        if arm == "baseline" and changed:
            raise ValueError("baseline arm must equal the reference scenario")
        overlays[arm] = changed
    return overlays


def take_json(ctx, role, path):
    data, digest_, size = _read(path)
    ctx.inputs.append({"role": role, "path": _rel(path), "sha256": digest_, "bytes": size})
    return data


# -------------------------------------------------------------------- geometry

def _gradient_limit(scalar):
    return 4.0 if scalar >= 1 else min(4.0, math.sqrt(1 / (1 - scalar) ** 2 - 1))


def _terrain(ctx, family, params):
    cols, rows, step, base = ctx.cols, ctx.rows, ctx.step, float(ctx.base)
    grid = [[base] * cols for _ in range(rows)]
    rise = float(ctx.bounds["wall_rise"])
    if cols != 65 or rows != 65 or ctx.size != (4096, 4096) or step != 64:
        raise ValueError("families are defined for the declared 4096 map on a 65x65 node grid")
    half_turn = lambda i: cols - 1 - i  # exact 180-degree node index image
    if family == "ridge":
        ix = 32
        for iz in range(rows):
            if abs(iz * step - params["gap_z"]) > params["half"]:
                grid[iz][ix] += rise
    elif family == "serpentine":
        half = ctx.bounds["serpentine_half_gap"]
        for iz in range(rows):
            if abs(iz * step - params["gap_z"]) > half:
                grid[iz][24] += rise
            if abs(iz * step - (4096 - params["gap_z"])) > half:
                grid[iz][40] += rise
    elif family == "plateau":
        height = float(params["rise"])
        limit = min(_gradient_limit(p["maxslope_scalar"]) for c, p in ctx.profiles.items() if c.lower() in ctx.classes)
        run = math.ceil(height / (ctx.bounds["ramp_safety"] * limit) / step)
        for iz in range(23, 42):
            for ix in range(23, 42):
                grid[iz][ix] = base + height
        for k in range(1, run + 1):  # west ramp rows z=2240..2368 and its half-turn image on the east
            level = base + height * (run - k) / run
            for iz in (35, 36, 37):
                grid[iz][23 - k] = level
                grid[half_turn(iz)][half_turn(23 - k)] = level
        ctx.last_ramp = {"run_cells": run, "gradient": height / (run * step), "limit": limit}
    elif family != "open":
        raise ValueError(f"unknown family {family}")
    return grid


def _height_at(world, x, z):
    g = world["heights"]
    step, cols, rows, values = g["step_x"], g["cols"], g["rows"], g["values"]
    fx, fz = min(max(x / step, 0), cols - 1), min(max(z / step, 0), rows - 1)
    ix, iz = min(int(fx), cols - 2), min(int(fz), rows - 2)
    tx, tz = fx - ix, fz - iz
    a = values[iz * cols + ix] * (1 - tx) + values[iz * cols + ix + 1] * tx
    b = values[(iz + 1) * cols + ix] * (1 - tx) + values[(iz + 1) * cols + ix + 1] * tx
    return a * (1 - tz) + b * tz


def _site_slope(world, x, z, footprint):
    """Height span over footprint diagonal on a 9-point bilinear sample (square = 8 elmos)."""
    w, h = footprint[0] * 8.0, footprint[1] * 8.0
    heights = [_height_at(world, x + dx * w / 2, z + dz * h / 2) for dx in (-1, 0, 1) for dz in (-1, 0, 1)]
    return (max(heights) - min(heights)) / math.hypot(w, h)


def _regime_facts(ctx, template):
    lo, hi = template["wind_min"], template["wind_max"]
    allowed = (lo + hi) / 2 >= ctx.contract["disable_mean_below"]
    expected = None
    for row in ctx.contract["average_lookup"]:
        if row["min"] == lo and row["max"] == hi:
            expected = min(ctx.contract["source_wind_cap"], row["expected"])
    if expected is None:
        expected = min(ctx.contract["source_wind_cap"], max(lo, .75 * hi))
    return {"min": lo, "max": hi, "allowed": allowed, "expected": expected}


def _build_world(ctx, regime, family, params, node_set_name, geometry_id, layout_name):
    world = copy.deepcopy(regime["template"])
    world.pop("content_hash", None)
    grid = _terrain(ctx, family, params)
    world["heights"]["values"] = [float(v) for row in grid for v in row]
    for x, z, value in ctx.cfg["node_sets"][node_set_name]:
        world["metal_nodes"].append({"x": float(x), "y": 0.0, "z": float(z), "yield_value": float(value)})
    for node in world["metal_nodes"]:
        node["y"] = float(_height_at(world, node["x"], node["z"]))
    world["passability"] = passability_from_height(world["heights"], ctx.classes, ctx.profiles)
    world["map_name"] = world["name"] = f"ACH layouts {layout_name}"
    world["content_hash"] = f"synthetic:{SCHEMA}:" + digest(world)
    return world


def _hashes(world, ctx):
    flat = all(v == ctx.base for v in world["heights"]["values"])
    nodes = sorted((n["x"], n["z"], n["yield_value"]) for n in world["metal_nodes"])
    return {"map_content": world["content_hash"],
            "terrain": digest(world["heights"]),
            "resource": digest({"nodes": nodes, "geothermal": world["geothermal_nodes"], "continuous": world["continuous_metal"]}),
            "geometry": digest({"heights": world["heights"], "nodes": nodes, "blockers": world["static_blockers"]}),
            "topology": digest(world["passability"])}, flat


# ------------------------------------------------------------------- pure paths

def _cell(world, x, z):
    p = world["passability"][0]
    return min(p["rows"] - 1, int(z // p["cell_size_z"])) * p["cols"] + min(p["cols"] - 1, int(x // p["cell_size_x"]))


def _layer(world, label):
    for layer in world["passability"]:
        if layer["movement_class"] == label:
            return layer
    raise ValueError(f"no movement layer {label}")


def _distances(layer, x, z):
    cols, rows, cs = layer["cols"], layer["rows"], layer["cell_size_x"]
    ok = layer["passable"]
    dist = [math.inf] * (cols * rows)
    start = min(rows - 1, int(z // cs)) * cols + min(cols - 1, int(x // cs))
    if not ok[start]:
        return dist
    dist[start] = 0.0
    heap = [(0.0, start)]
    while heap:
        d, cur = heapq.heappop(heap)
        if d > dist[cur]:
            continue
        cx, cz = cur % cols, cur // cols
        for dx in (-1, 0, 1):
            for dz in (-1, 0, 1):
                nx, nz = cx + dx, cz + dz
                if (dx or dz) and 0 <= nx < cols and 0 <= nz < rows and ok[nz * cols + nx]:
                    if dx and dz and not (ok[cz * cols + nx] and ok[nz * cols + cx]):
                        continue  # no corner cutting
                    nd = d + cs * (1.41421356 if dx and dz else 1.0)
                    if nd < dist[nz * cols + nx]:
                        dist[nz * cols + nx] = nd
                        heapq.heappush(heap, (nd, nz * cols + nx))
    return dist


def _factory(plan, start):
    for step in plan:
        if step["kind"] == "build" and step["definition"] == "armlab":
            return step["position"]
    return start["position"]


def _side_metrics(ctx, world, scenario):
    b = ctx.bounds
    nodes = world["metal_nodes"]
    commander = ctx.units[scenario["starts"][0]["definition"]]["movement_class"]
    result = []
    for start, plan in zip(scenario["starts"], scenario["plans"]):
        fac = _factory(plan, start)
        com = _distances(_layer(world, commander), start["position"]["x"], start["position"]["z"])
        ck = _distances(_layer(world, "bot2"), fac["x"], fac["z"])
        com_d = [com[_cell(world, n["x"], n["z"])] for n in nodes]
        ck_d = [ck[_cell(world, n["x"], n["z"])] for n in nodes]
        finite = sorted(d for d in ck_d if d < math.inf)
        k = min(int(b["nearest_k"]), len(nodes))
        sites = []
        for step in plan:
            if step["kind"] == "build" and step["definition"] == "armmex":
                p = step["position"]
                path = ck[_cell(world, p["x"], p["z"])]
                direct = math.hypot(p["x"] - fac["x"], p["z"] - fac["z"])
                sites.append(path / direct if direct else 1.0)
        result.append({
            "unreachable_for_commander": sum(1 for d in com_d if d == math.inf),
            "unreachable_for_builder": sum(1 for d in ck_d if d == math.inf),
            "yield_within_radius": float(sum(n["yield_value"] for n, d in zip(nodes, ck_d) if d <= b["economy_path_radius"])),
            "nearest_k_mean_path": round(sum(finite[:k]) / k, 3) if len(finite) >= k else math.inf,
            "max_scripted_detour": round(max(sites), 4) if sites else 1.0})
    for item in result:  # JSON cannot carry inf
        for key, value in item.items():
            if isinstance(value, float) and not math.isfinite(value):
                item[key] = None
    return result


def _rotate(step, size):
    out = copy.deepcopy(step)
    out["position"] = {"x": size[0] - step["position"]["x"], "z": size[1] - step["position"]["z"]}
    if "facing" in step:
        out["facing"] = FACING_FLIP.get(step["facing"], step["facing"])
    return out


def _check(checks, name, ok, detail=""):
    checks.append({"id": name, "pass": bool(ok), "detail": detail if not ok else (detail or "ok")})


def _geometry_checks(ctx, world, scenario, regime):
    """Pure parity checks for one map under the scenario's starts/plans. Returns (checks, metrics)."""
    b, units, size = ctx.bounds, ctx.units, ctx.size
    checks = []
    starts, plans = scenario["starts"], scenario["plans"]
    ref = ctx.reference
    # catalog, commander starts, resources
    defs = {s["definition"] for s in starts} | {st["definition"] for p in plans for st in p} | {st["producer_definition"] for p in plans for st in p}
    _check(checks, "closed_catalog", defs <= set(units) and all(s["definition"] == "armcom" for s in starts)
           and scenario["catalog_path"] == ref["catalog_path"], f"definitions outside catalog: {sorted(defs - set(units))}")
    _check(checks, "commander_starts_and_resources",
           starts == ref["starts"] and all(scenario[k] == ref[k] for k in ("starting_resources", "total_starting_storage", "investment_limit", "max_ticks", "map_size")),
           "starts/resources differ from the reference scenario")
    reciprocal = len(plans) == 2 and plans[1] == [_rotate(s, size) for s in plans[0]] and \
        all(starts[1]["position"] == _rotate(starts[0], size)["position"] for _ in (0,))
    _check(checks, "plan_reciprocity", reciprocal, "plans[1] is not the half-turn image of plans[0]; reversal twins would not be equivalent")
    # base nodes and added nodes
    template_nodes = regime["template"]["metal_nodes"]
    nodes = world["metal_nodes"]
    _check(checks, "base_nodes_preserved", nodes[:len(template_nodes)] == template_nodes, "original nodes/order changed")
    added = nodes[len(template_nodes):]
    problems = []
    for n in nodes:
        if not (b["edge_margin"] <= n["x"] <= size[0] - b["edge_margin"] and b["edge_margin"] <= n["z"] <= size[1] - b["edge_margin"]):
            problems.append(f"node {n['x']},{n['z']} inside edge margin")
    for i, a in enumerate(nodes):
        for c in nodes[i + 1:]:
            if math.hypot(a["x"] - c["x"], a["z"] - c["z"]) <= b["min_node_separation"]:
                problems.append(f"nodes {a['x']},{a['z']} and {c['x']},{c['z']} closer than separation")
    for n in added:
        if n["yield_value"] not in b["yield_values"]:
            problems.append("undeclared yield")
        for s in starts:
            if math.hypot(n["x"] - s["position"]["x"], n["z"] - s["position"]["z"]) < b["added_node_min_start_distance"]:
                problems.append(f"added node {n['x']},{n['z']} too close to a start")
    for blocker in world["static_blockers"]:
        for n in nodes:
            if math.hypot(n["x"] - blocker["x"], n["z"] - blocker["z"]) < b["blocker_clearance"]:
                problems.append("node on a static blocker")
    _check(checks, "node_rules", not problems, "; ".join(problems[:4]))
    # flat base area
    bad = []
    for s in starts:
        p = s["position"]
        g = world["heights"]
        for iz in range(g["rows"]):
            for ix in range(g["cols"]):
                if math.hypot(ix * g["step_x"] - p["x"], iz * g["step_z"] - p["z"]) <= b["base_flat_radius"] + g["step_x"] \
                        and g["values"][iz * g["cols"] + ix] != ctx.base:
                    bad.append((ix, iz))
    _check(checks, "base_area_flat", not bad, f"{len(bad)} base-area nodes differ from base height")
    # buildability of every scripted site and every resource node
    slopes = []
    for plan in plans:
        for step in plan:
            unit = units[step["definition"]]
            if unit.get("is_building") and unit.get("max_slope") is not None:
                p = step["position"]
                if _site_slope(world, p["x"], p["z"], unit["footprint"]) > unit["max_slope"]:
                    slopes.append(f"{step['definition']}@{p['x']},{p['z']}")
    mex = units["armmex"]
    for n in nodes:
        if _site_slope(world, n["x"], n["z"], mex["footprint"]) > mex["max_slope"]:
            slopes.append(f"armmex node {n['x']},{n['z']}")
    _check(checks, "site_buildability", not slopes, "too steep: " + ", ".join(slopes[:4]))
    # movement masks: slope/source classes only, never elevation
    again = passability_from_height(world["heights"], ctx.classes, ctx.profiles)
    lifted = copy.deepcopy(world["heights"])
    lifted["values"] = [v + 1000.0 for v in lifted["values"]]
    _check(checks, "mask_matches_slope_profiles", again == world["passability"], "emitted masks differ from the pinned slope profiles")
    _check(checks, "mask_elevation_invariant", passability_from_height(lifted, ctx.classes, ctx.profiles) == world["passability"],
           "masks changed when all heights were raised by 1000")
    _check(checks, "mask_classes_cover_catalog", [l["movement_class"] for l in world["passability"]] == ctx.classes,
           "mask classes differ from the catalog's mobile classes")
    # reachability and factory egress
    metrics = _side_metrics(ctx, world, scenario)
    reach = all(m["unreachable_for_commander"] == 0 and m["unreachable_for_builder"] == 0 for m in metrics)
    _check(checks, "resources_reachable", reach, f"unreachable nodes: {[(m['unreachable_for_commander'], m['unreachable_for_builder']) for m in metrics]}")
    egress = []
    for plan in plans:
        produced = {units[s["definition"]]["movement_class"] for s in plan if s["kind"] == "produce" and s["producer_definition"] == "armlab"}
        fac = _factory(plan, plan[0])
        cx, cz = fac["x"] // 64, fac["z"] // 64
        for label in sorted(produced):
            layer = _layer(world, label)
            for dz in range(-int(b["ring_cells"]), int(b["ring_cells"]) + 1):
                for dx in range(-int(b["ring_cells"]), int(b["ring_cells"]) + 1):
                    if not layer["passable"][int(cz + dz) * layer["cols"] + int(cx + dx)]:
                        egress.append(label)
    _check(checks, "factory_egress", not egress, f"blocked egress for classes {sorted(set(egress))}")
    # yield / path parity
    imbalance = {}
    for key in ("yield_within_radius", "nearest_k_mean_path", "max_scripted_detour"):
        a, c = metrics[0][key], metrics[1][key]
        imbalance[key] = None if a is None or c is None else round(abs(a - c) / max(a, c, 1e-9), 6)
    ok = all(v is not None and (v <= b["max_side_imbalance"] or k == "max_scripted_detour") for k, v in imbalance.items())
    detour = max(m["max_scripted_detour"] or math.inf for m in metrics)
    _check(checks, "metal_yield_parity", ok and detour <= b["max_detour_factor"],
           f"side imbalance {imbalance}, detour {detour}")
    return checks, {"side_metrics": metrics, "side_imbalance": imbalance}


# ------------------------------------------------------------------- candidates

def _candidates(ctx):
    pool, rejected = [], []
    regime = ctx.regimes[0]
    for fam in ctx.cfg["families"]:
        for params in fam["params"]:
            tag = "flat" if fam["family"] == "open" else "".join(f"{k.replace('_', '')}{v}" for k, v in sorted(params.items()))
            for node_set in fam["node_sets"]:
                geometry_id = f"{fam['family']}.{tag}-{node_set}"
                world = _build_world(ctx, regime, fam["family"], params, node_set, geometry_id, geometry_id)
                checks, metrics = _geometry_checks(ctx, world, ctx.regimes[0]["scenario"], regime)
                failed = [c for c in checks if not c["pass"]]
                hashes, flat = _hashes(world, ctx)
                if failed:
                    rejected.append({"geometry_id": geometry_id, "reasons": [f"{c['id']}: {c['detail']}" for c in failed]})
                    continue
                pool.append({"family": fam["family"], "params": params, "node_set": node_set, "geometry_id": geometry_id,
                             "tag": tag, "geometry": hashes["geometry"], "terrain": hashes["terrain"], "flat": flat})
    seen = {}
    for c in pool:  # identical geometry under two names would be a hidden duplicate layout
        seen.setdefault(c["geometry"], []).append(c["geometry_id"])
    dup = {k: v for k, v in seen.items() if len(v) > 1}
    if dup:
        raise ValueError(f"candidate pool contains duplicate geometry: {sorted(dup.values())}")
    return pool, rejected


def _key(seed, *parts):
    return digest(f"{seed}|" + "|".join(parts))


def _round_robin(by_family, families, need, seed):
    """Deterministic: prefer unseen terrain, cycle families, break ties by seed-keyed hash."""
    lists = {f: sorted(by_family[f], key=lambda c: _key(seed, "geo", c["geometry_id"])) for f in families}
    picks, terrains = [], set()
    for require_new in (True, False):
        progress = True
        while len(picks) < need and progress:
            progress = False
            for f in families:
                for c in lists[f]:
                    if c not in picks and (not require_new or c["terrain"] not in terrains):
                        picks.append(c)
                        terrains.add(c["terrain"])
                        progress = True
                        break
                if len(picks) == need:
                    break
    return picks


def _allocate(pool, counts, seed):
    by_family = {}
    for c in pool:
        by_family.setdefault(c["family"], []).append(c)
    remaining = sorted(by_family, key=lambda f: _key(seed, "family", f))
    result = {}
    for split in ("held_out", "selection", "train"):
        need = counts[split]
        taken = []
        while remaining and (split == "train" or sum(len(by_family[f]) for f in taken) < need):
            taken.append(remaining.pop(0))
        if sum(len(by_family[f]) for f in taken) < need:
            raise ValueError(f"not enough valid candidates for {split}: need {need} whole layouts from families disjoint from the other splits")
        result[split] = _round_robin(by_family, taken, need, seed)
    return result


# ------------------------------------------------------------------------- build

def _config_for(ctx, layout_id, role, arm, wind, out, map_sha, scenario):
    cfg_dir = Path(out).resolve() / "configs"

    def path_to(target):
        try:
            return os.path.relpath(target, cfg_dir).replace("\\", "/")
        except ValueError:
            return str(target)
    config = copy.deepcopy(scenario)
    config["name"] = f"ACH layouts {layout_id} {role} {arm}"
    config["catalog_path"] = path_to(ctx.catalog_path)
    config["map_path"] = f"../maps/{layout_id}.json"
    config["adaptive_energy"] = {"wind_contract_path": path_to(ctx.contract_path)}
    config["capture_replay"] = False
    if role == "B":
        config["starts"] = list(reversed(config["starts"]))
        config["plans"] = list(reversed(config["plans"]))
    for key, value in ctx.arms[arm].items():
        config[key] = copy.deepcopy(value)
    identity = copy.deepcopy(config)
    for key in ("name", "seed", "capture_replay"):
        identity.pop(key)
    identity["catalog_path"], identity["map_path"] = ctx.catalog_sha, map_sha
    identity["adaptive_energy"] = {"wind_contract_sha256": ctx.contract_sha}
    return config, digest(identity)


def _plan(source, seed, counts, out):
    """Build everything in memory: (manifest without hashes of itself, {relative path: bytes})."""
    cfg = _normalize_source(source)
    counts = _check_inputs(seed, counts, cfg)
    ctx = _load_context(cfg)
    pool, rejected = _candidates(ctx)
    chosen = _allocate(pool, counts, seed)
    files, whole, orientation_records, splits = {}, [], [], {s: [] for s in SPLITS}
    names = [r["name"] for r in ctx.regimes]
    for split in SPLITS:
        ordered = sorted(chosen[split], key=lambda c: _key(seed, "geo", c["geometry_id"]))
        offset = int(_key(seed, "wind", split)[:8], 16) % len(names)
        for i, cand in enumerate(ordered):
            regime = ctx.regimes[(offset + i) % len(names)]
            layout_id = f"{cand['geometry_id']}@{regime['name']}"
            world = _build_world(ctx, regime, cand["family"], cand["params"], cand["node_set"], cand["geometry_id"], layout_id)
            map_bytes = encoded(world)
            map_path = f"maps/{layout_id}.json"
            files[map_path] = map_bytes
            hashes, flat = _hashes(world, ctx)
            checks, metrics = _geometry_checks(ctx, world, regime["scenario"], regime)
            facts = _regime_facts(ctx, regime["template"])
            _check(checks, "wind_regime_source", regime["template"]["wind_min"] == world["wind_min"]
                   and regime["template"]["wind_max"] == world["wind_max"] and world["heights"]["cols"] == ctx.cols,
                   "wind fields differ from the source regime map")
            entry_orients, side_metrics = [], {}
            configs = {}
            for role in ("A", "B"):
                scenario = copy.deepcopy(regime["scenario"])
                if role == "B":
                    scenario["starts"], scenario["plans"] = scenario["starts"][::-1], scenario["plans"][::-1]
                side_metrics[role] = _side_metrics(ctx, world, scenario)
                configs[role] = {}
                for arm in ARMS:
                    config, ident = _config_for(ctx, layout_id, role, arm, facts, out, sha(map_bytes), regime["scenario"])
                    data = encoded(config)
                    path = f"configs/{layout_id}.{role}.{arm}.json"
                    files[path] = data
                    configs[role][arm] = {"path": path, "sha256": sha(data), "identity_hash": ident, "_config": config}
            twin_ok = all(
                {k: v for k, v in configs["A"][arm]["_config"].items() if k not in ("name", "starts", "plans")}
                == {k: v for k, v in configs["B"][arm]["_config"].items() if k not in ("name", "starts", "plans")}
                and configs["A"][arm]["_config"]["starts"] == configs["B"][arm]["_config"]["starts"][::-1]
                and configs["A"][arm]["_config"]["plans"] == configs["B"][arm]["_config"]["plans"][::-1]
                for arm in ARMS)
            _check(checks, "twin_parity", twin_ok, "orientation B differs from A beyond the reversed starts/plans")
            _check(checks, "reciprocal_side_metrics", side_metrics["A"] == side_metrics["B"][::-1],
                   "orientation B side metrics are not the reverse of A")
            for role in ("A", "B"):
                for arm in ARMS:
                    configs[role][arm].pop("_config")
            ids = {role: f"{layout_id}#{role}" for role in ("A", "B")}
            for role in ("A", "B"):
                other = "B" if role == "A" else "A"
                orientation_records.append({
                    "id": ids[role], "orientation_id": ids[role], "layout_id": layout_id, "family_id": cand["family"],
                    "split": split, "content_hash": world["content_hash"], "reversal_of": ids[other],
                    "reciprocal_orientation_id": ids[other], "role": role, "sides_swapped": role == "B",
                    "hashes": hashes, "configs": configs[role], "side_metrics": side_metrics[role],
                    "episode_seeds": None})
            seeds = []
            salt = 0
            while len(seeds) < counts["seeds_per_layout"]:
                value = int(_key(seed, "episode", cand["geometry_id"], str(salt))[:8], 16) & 0x7FFFFFFF
                salt += 1
                if value not in seeds:
                    seeds.append(value)
            for rec in orientation_records[-2:]:
                rec["episode_seeds"] = seeds
            whole.append({
                "layout_id": layout_id, "family_id": cand["family"], "geometry_id": cand["geometry_id"], "split": split,
                "terrain_flat": flat, "wind": {"regime": regime["name"], **facts}, "hashes": hashes,
                "map": {"path": map_path, "sha256": sha(map_bytes), "bytes": len(map_bytes)},
                "nodes": {"total": len(world["metal_nodes"]), "added": len(world["metal_nodes"]) - 6,
                          "total_yield": sum(n["yield_value"] for n in world["metal_nodes"])},
                "params": cand["params"], "node_set": cand["node_set"], "episode_seeds": seeds,
                "orientations": [ids["A"], ids["B"]], "metrics": metrics,
                "parity": {"checks": checks, "all_pass": all(c["pass"] for c in checks)}})
            splits[split].append(layout_id)
    failed = [(w["layout_id"], c["id"], c["detail"]) for w in whole for c in w["parity"]["checks"] if not c["pass"]]
    if failed:
        raise ValueError(f"parity checks failed after selection: {failed[:3]}")
    manifest = {
        "schema": SCHEMA, "status": "unqualified-proposal", "outcomes_read": False, "native_calls_made": 0,
        "generator": {"tool": "tools/opening_layouts.py", "sha256": sha(Path(__file__).read_bytes()),
                      "movement_terrain_sha256": sha((HERE / "movement_terrain.py").read_bytes())},
        "seed": seed, "counts": counts, "source_config": cfg, "source_config_sha256": digest(cfg),
        "inputs": sorted(ctx.inputs, key=lambda i: (i["role"], i["path"])),
        "bounds": cfg["bounds"], "wind_regimes": [{"name": r["name"], **_regime_facts(ctx, r["template"])} for r in ctx.regimes],
        "splits": splits, "layouts": orientation_records, "whole_layouts": whole,
        "leakage": {"family_policy": cfg["family_policy"],
                    "disjoint_across_splits": ["family_id", "content_hash", "hashes.geometry", "hashes.terrain (non-flat)", "layout_id"],
                    "exempt": "flat terrain is shared by the open family only, which stays in one split",
                    "resource_overlap": _resource_overlap(whole), "violations": []},
        "rejected_candidates": rejected,
        "acceptance": _acceptance(whole, counts),
        "shortlist": _shortlist(whole, orientation_records, seed),
    }
    manifest["leakage"]["violations"] = check_split_leakage(manifest)
    if manifest["leakage"]["violations"]:
        raise ValueError(f"split leakage: {manifest['leakage']['violations']}")
    return manifest, files


def _resource_overlap(whole):
    by_hash = {}
    for w in whole:
        by_hash.setdefault(w["hashes"]["resource"], set()).add(w["split"])
    return sum(1 for splits in by_hash.values() if len(splits) > 1)


def _shortlist(whole, orientations, seed):
    """Representative, outcome-free subset for later finite physical qualification (never held-out)."""
    pool = sorted((w for w in whole if w["split"] != "held_out"), key=lambda w: _key(seed, "short", w["layout_id"]))
    chosen, families, winds = [], set(), set()
    while pool and len(chosen) < 4:
        best = max(pool, key=lambda w: ((w["family_id"] not in families) * 2 + (w["wind"]["regime"] not in winds), not w["terrain_flat"]))
        pool.remove(best)
        chosen.append(best)
        families.add(best["family_id"])
        winds.add(best["wind"]["regime"])
    by_id = {o["id"]: o for o in orientations}
    items = [{"layout_id": w["layout_id"], "orientation_id": oid, "arm": "rolling",
              "config": by_id[oid]["configs"]["rolling"]["path"], "seed": w["episode_seeds"][0]}
             for w in chosen for oid in w["orientations"]]
    return {"purpose": "finite physical qualification of inputs (load, egress, movement) only; held-out layouts excluded",
            "max_native_calls_if_run": len(items), "items": items}


def _acceptance(whole, counts):
    episodes = len(whole) * 2 * counts["seeds_per_layout"] * len(ARMS)
    return [
        {"id": "AR-01", "checker": "pure", "status": "passed" if all(w["parity"]["all_pass"] for w in whole) else "failed",
         "requirement": "Every parity check of every layout passes at generation: closed catalog, unchanged commander starts and resources, base nodes preserved, node rules, flat base area, site buildability, slope-only masks (elevation invariant), reachability, factory egress, yield parity, twin parity."},
        {"id": "AR-02", "checker": "pure", "status": "pending",
         "requirement": "verify_manifest(manifest.json) returns no problems immediately before any consumer registers a plan or call; consumers pin the sha256 of the final manifest.json bytes."},
        {"id": "AR-03", "checker": "pure", "status": "pending",
         "requirement": "Every inputs[].sha256 still matches the files on disk; any changed input, bound or generator hash requires a new manifest and new layout IDs, never an in-place edit."},
        {"id": "AR-04", "checker": "root-native", "status": "pending",
         "requirement": "Root loads each shortlist config natively with no scoring read and records only validity; held-out layouts get a separate validity-only load before first use."},
        {"id": "AR-05", "checker": "root-native", "status": "pending",
         "requirement": "Root compares native commander and builder pathing from each start and factory to every metal node against the pure reachability recorded here; the pure masks are slope approximations and any contradiction invalidates the layout."},
        {"id": "AR-06", "checker": "root-native", "status": "pending",
         "requirement": "Native runs show no rejected orders, site-admission failures or factory-egress stalls caused by terrain, and ordinary Armada commander starts, resources and the closed catalog unchanged."},
        {"id": "AR-07", "checker": "process", "status": "pending",
         "requirement": "Training and parameter choice use train and selection layouts only; held-out layouts are evaluated once per arm; no layout, orientation or map edit follows any outcome."},
        {"id": "AR-08", "checker": "process", "status": "pending",
         "requirement": "Twin orientations are always run and reported together as a pair; seeds replicate within a layout and never raise the layout count; paired deltas are per whole layout."},
        {"id": "AR-09", "checker": "process", "status": "pending",
         "requirement": f"Anticipated episodes ({episodes} if every arm, orientation and seed ran once) are registered against an explicit root budget before execution; capture_replay stays false in generated configs."},
        {"id": "AR-10", "checker": "process", "status": "pending",
         "requirement": "Generated configs change only map_path, name, capture_replay, reversed starts/plans and the three expansion-arm overlays; observations, masks, builder leases, admission, egress, risk fences and accounting are untouched."}]


# ---------------------------------------------------------------------- leakage

def check_split_leakage(manifest):
    """Violations of whole-layout separation. Pure; accepts a manifest or a {layouts, whole_layouts} dict."""
    problems = []
    layouts, whole = manifest.get("layouts", []), manifest.get("whole_layouts", [])
    by_id = {}
    for rec in layouts:
        if rec["id"] in by_id:
            problems.append(f"duplicate orientation id {rec['id']}")
        by_id[rec["id"]] = rec
    for rec in layouts:
        other = by_id.get(rec.get("reversal_of"))
        if other is None or other["id"] == rec["id"] or other.get("reversal_of") != rec["id"] \
                or rec.get("reciprocal_orientation_id") != rec.get("reversal_of"):
            problems.append(f"orientation {rec['id']} is not reciprocally paired")
            continue
        for key in ("split", "family_id", "content_hash", "layout_id"):
            if other.get(key) != rec.get(key):
                problems.append(f"reversal twins {rec['id']} and {other['id']} differ in {key}")
    layout_ids = [w["layout_id"] for w in whole]
    if len(set(layout_ids)) != len(layout_ids):
        problems.append("duplicate layout_id")
    split_of = {w["layout_id"]: w["split"] for w in whole}
    for rec in layouts:
        if split_of.get(rec["layout_id"]) != rec["split"]:
            problems.append(f"orientation {rec['id']} split differs from its whole layout")
    counts = {}
    for rec in layouts:
        counts[rec["layout_id"]] = counts.get(rec["layout_id"], 0) + 1
    if any(n != 2 for n in counts.values()) or set(counts) != set(layout_ids):
        problems.append("every whole layout needs exactly two orientation records")
    geometry = {}
    for w in whole:  # a seed, wind or orientation variant of existing geometry is not a new layout
        geometry.setdefault(w["hashes"]["geometry"], []).append(w["layout_id"])
    for ids in geometry.values():
        if len(ids) > 1:
            problems.append(f"duplicate geometry counted as separate layouts: {ids}")
    keyed = {"family_id": lambda w: w["family_id"], "content_hash": lambda w: w["hashes"]["map_content"],
             "geometry": lambda w: w["hashes"]["geometry"],
             "terrain": lambda w: None if w.get("terrain_flat") else w["hashes"]["terrain"]}
    for label, fn in keyed.items():
        seen = {}
        for w in whole:
            value = fn(w)
            if value is not None:
                seen.setdefault(value, set()).add(w["split"])
        for value, splits in seen.items():
            if len(splits) > 1:
                problems.append(f"{label} {str(value)[:24]} appears in splits {sorted(splits)}")
    return sorted(set(problems))


# -------------------------------------------------------------------------- API

def generate_layouts(source_config, out, seed, counts):
    """Write an immutable layout/split bundle to `out` and return its manifest dict."""
    if isinstance(source_config, (str, Path)):
        path = Path(source_config)
        source_config = _read(path)[0]
        base = path.resolve().parent
    else:
        base = ROOT
    cfg = _normalize_source(source_config, base)
    out = Path(out)
    if out.exists() and (not out.is_dir() or any(out.iterdir())):
        raise FileExistsError(f"{out} exists and is not an empty directory; layout bundles are immutable")
    manifest, files = _plan(cfg, seed, counts, out)
    manifest["files"] = [{"path": p, "sha256": sha(files[p]), "bytes": len(files[p])} for p in sorted(files)]
    manifest["manifest_body_sha256"] = digest({k: v for k, v in manifest.items() if k != "manifest_body_sha256"})
    out.mkdir(parents=True, exist_ok=True)
    for rel in sorted(files):
        target = out / rel
        target.parent.mkdir(parents=True, exist_ok=True)
        with open(target, "xb") as handle:
            handle.write(files[rel])
    data = encoded(manifest)
    with open(out / "manifest.json", "xb") as handle:
        handle.write(data)
    with open(out / "manifest.sha256", "x", encoding="ascii", newline="\n") as handle:
        handle.write(f"{sha(data)}  manifest.json\n")
    return manifest


def verify_manifest(path):
    """Return a list of problems; empty means files, hashes, leakage and parity all reproduce."""
    path = Path(path)
    problems = []
    try:
        manifest = json.loads(path.read_bytes().decode("utf-8"))
    except (OSError, ValueError) as exc:
        return [f"cannot read manifest: {exc}"]
    if manifest.get("schema") != SCHEMA:
        return ["unknown manifest schema"]
    body = {k: v for k, v in manifest.items() if k != "manifest_body_sha256"}
    if digest(body) != manifest.get("manifest_body_sha256"):
        problems.append("manifest_body_sha256 mismatch")
    problems += [f"leakage: {p}" for p in check_split_leakage(manifest)]
    out = path.parent
    for entry in manifest.get("files", []):
        target = out / entry["path"]
        if not target.is_file():
            problems.append(f"missing file {entry['path']}")
        elif sha(target.read_bytes()) != entry["sha256"]:
            problems.append(f"file hash mismatch {entry['path']}")
    try:
        fresh, files = _plan(manifest["source_config"], manifest["seed"], manifest["counts"], out)
    except Exception as exc:  # inputs changed, bounds violated, ...
        return problems + [f"cannot regenerate from recorded inputs: {exc}"]
    for rel, data in files.items():
        target = out / rel
        if not target.is_file() or target.read_bytes() != data:
            problems.append(f"{rel} does not reproduce from the recorded inputs")
    for key in fresh:
        if key not in ("files", "manifest_body_sha256") and fresh[key] != manifest.get(key):
            problems.append(f"manifest field {key} does not reproduce")
    return sorted(set(problems))


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = parser.add_subparsers(dest="command", required=True)
    gen = sub.add_parser("generate")
    gen.add_argument("--out", type=Path, required=True)
    gen.add_argument("--seed", type=int, required=True)
    gen.add_argument("--train", type=int, required=True)
    gen.add_argument("--selection", type=int, required=True)
    gen.add_argument("--held-out", type=int, required=True)
    gen.add_argument("--seeds-per-layout", type=int, default=2)
    gen.add_argument("--source-config", type=Path)
    ver = sub.add_parser("verify")
    ver.add_argument("manifest", type=Path)
    args = parser.parse_args(argv)
    if args.command == "verify":
        problems = verify_manifest(args.manifest)
        print("\n".join(problems) if problems else "manifest verified")
        return int(bool(problems))
    counts = {"train": args.train, "selection": args.selection, "held_out": args.held_out, "seeds_per_layout": args.seeds_per_layout}
    try:
        manifest = generate_layouts(args.source_config, args.out, args.seed, counts)
    except (ValueError, FileExistsError) as exc:
        print(f"refused: {exc}", file=sys.stderr)
        return 2
    final = sha((args.out / "manifest.json").read_bytes())
    print(f"Wrote {len(manifest['whole_layouts'])} whole layouts ({len(manifest['layouts'])} orientations) to {args.out}; "
          f"manifest.json sha256 {final}; no simulator run, outcomes unread; unqualified proposal.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
