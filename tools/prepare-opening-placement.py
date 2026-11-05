#!/usr/bin/env python3
"""Freeze eight bounded Stage D opening contrasts; no simulator or outcome input.

python tools/prepare-opening-placement.py [--check] [--out DIR]
"""
from __future__ import annotations

import argparse
import copy
import hashlib
import json
import math
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
DEFAULT_SCENARIO = ROOT / "examples/bar-opening/scenarios/opening-selfplay.json"
DEFAULT_CATALOG = ROOT / "examples/bar-opening/terrain-inputs/catalog.json"
DEFAULT_MAP = ROOT / "examples/bar-opening/terrain-inputs/flat-map.json"
DEFAULT_OUT = ROOT / "examples/bar-opening/placement"
SIZE, CELL, RIDGE_RISE = 4096, 64, 256
GAPS = (2048, 1408)
CONTRASTS = ("no-defense", "greed", "choke", "fortress")


def encoded(value):
    return (json.dumps(value, indent=2, sort_keys=True, allow_nan=False) + "\n").encode()


def receipt(path):
    return {"path": str(Path(path).resolve()), "sha256": hashlib.sha256(Path(path).read_bytes()).hexdigest()}


def read(path):
    return json.loads(Path(path).read_text(encoding="utf-8-sig"), parse_constant=lambda value: (_ for _ in ()).throw(ValueError(f"nonfinite {value}")))


def movement_limits(catalog):
    groups = {}
    for name, unit in sorted(catalog["unit_catalog"].items()):
        if not unit.get("is_mobile"):
            continue
        movement = unit.get("movement_class")
        angle = unit.get("max_slope")
        if not movement or isinstance(angle, bool) or not isinstance(angle, (int, float)) or not math.isfinite(angle) or angle < 0:
            raise ValueError(f"missing/invalid source mobile slope: {name}")
        ratio = 1e9 if angle >= 90 else math.tan(math.radians(angle))
        group = groups.setdefault(movement, {"ratio": ratio, "source_units": []})
        group["ratio"] = min(group["ratio"], ratio)
        group["source_units"].append({"definition": name, "max_slope_degrees": angle, "ratio": ratio})
    if not groups:
        raise ValueError("no native mobile movement classes")
    return groups


def cell_slope(values, cols, x, z):
    """Maximum bilinear surface-gradient magnitude at the four cell corners."""
    h00, h10 = values[z * cols + x:z * cols + x + 2]
    h01, h11 = values[(z + 1) * cols + x:(z + 1) * cols + x + 2]
    dx0, dx1 = (h10 - h00) / CELL, (h11 - h01) / CELL
    dz0, dz1 = (h01 - h00) / CELL, (h11 - h10) / CELL
    return max(math.hypot(dx, dz) for dx in (dx0, dx1) for dz in (dz0, dz1))


def minimum_node_separation(nodes):
    return min(math.hypot(a["x"] - b["x"], a["z"] - b["z"])
               for index, a in enumerate(nodes) for b in nodes[index + 1:])


def height_at(world, x, z):
    grid = world["heights"]
    fx, fz = x / CELL, z / CELL
    ix, iz = min(int(fx), grid["cols"] - 2), min(int(fz), grid["rows"] - 2)
    tx, tz = fx - ix, fz - iz
    values, cols = grid["values"], grid["cols"]
    low = values[iz * cols + ix] * (1 - tx) + values[iz * cols + ix + 1] * tx
    high = values[(iz + 1) * cols + ix] * (1 - tx) + values[(iz + 1) * cols + ix + 1] * tx
    return low * (1 - tz) + high * tz


def make_map(template, limits, layout):
    world = copy.deepcopy(template)
    world.pop("content_hash", None)
    grid = world["heights"]
    if world.get("width") != SIZE or world.get("depth") != SIZE or grid["cols"] != 65 or grid["rows"] != 65 or grid["step_x"] != CELL or grid["step_z"] != CELL:
        raise ValueError("Stage D requires the declared 4096 map / 64 grid")
    if len(set(grid["values"])) != 1:
        raise ValueError("expected new terrain-inputs flat template")
    base = grid["values"][0]
    protected = [(node["x"], node["z"]) for node in world["metal_nodes"] if abs(node["x"] - 2048) <= 128]
    gap = GAPS[layout]
    grid["values"] = [base + (RIDGE_RISE if 1984 <= x <= 2112 and abs(z - gap) > 128
                              and not any(math.hypot(x - nx, z - nz) <= 96 for nx, nz in protected) else 0)
                      for z in range(0, SIZE + 1, CELL) for x in range(0, SIZE + 1, CELL)]
    slopes = [cell_slope(grid["values"], 65, x, z) for z in range(64) for x in range(64)]
    world["passability"] = [{"movement_class": name, "cols": 64, "rows": 64,
                              "cell_size_x": CELL, "cell_size_z": CELL,
                              "passable": [slope <= facts["ratio"] + 1e-9 for slope in slopes]}
                             for name, facts in sorted(limits.items())]
    # Preserve native selection order of all original nodes, then append the
    # mirrored fourth-node pair. No hidden occupancy or placement mask is added.
    world["metal_nodes"] += [{"x": x, "y": base, "z": z, "yield_value": 2000}
                              for x, z in [(1024, 3264), (3072, 832)]]
    if minimum_node_separation(world["metal_nodes"]) <= 1000:
        raise ValueError("extractor nodes must remain more than 1000 apart")
    world["map_name"] = f"ACH opening Stage D ridge layout {layout}; public gap z={gap}"
    world["content_hash"] = "synthetic:ach-opening-placement-v1:" + hashlib.sha256(encoded(world)).hexdigest()
    return world


def remove_steps(plan, removed):
    indices = {old: new for new, old in enumerate(index for index in range(len(plan)) if index not in removed)}
    def ancestors(index):
        return [index] if index not in removed else [ancestor for dependency in plan[index]["after"] for ancestor in ancestors(dependency)]
    result = []
    for old, step in enumerate(plan):
        if old in removed:
            continue
        new = copy.deepcopy(step)
        new["after"] = sorted({indices[ancestor] for dependency in step["after"] for ancestor in ancestors(dependency)})
        result.append(new)
    return result, indices


def validate_plan(plan):
    for index, step in enumerate(plan):
        if not isinstance(step.get("after"), list) or any(type(dependency) is not int or dependency < 0 or dependency >= index for dependency in step["after"]):
            raise ValueError("opening dependencies must name earlier steps")


def variant_plan(plan, contrast, side, gap):
    validate_plan(plan)
    tower_indices = {index for index, step in enumerate(plan) if step["definition"] == "armllt"}
    if len(tower_indices) != 1:
        raise ValueError("baseline must have exactly one local LLT")
    first_tower = next(iter(tower_indices))
    if contrast in ("no-defense", "greed"):
        result, indices = remove_steps(plan, tower_indices)
        if contrast == "greed":
            constructor = next(indices[index] for index, step in enumerate(plan) if step["kind"] == "produce" and step["definition"] == "armck")
            prior_expansion = max(indices[index] for index, step in enumerate(plan) if index in indices and step.get("producer_definition") == "armck")
            step = copy.deepcopy(plan[first_tower])
            step.update(definition="armmex", producer_definition="armck",
                        position={"x": 1024 if side == 0 else 3072, "z": 3264 if side == 0 else 832},
                        after=sorted({constructor, prior_expansion}))
            step.pop("siting", None)
            result.append(step)
    else:
        result = copy.deepcopy(plan)
        tower = result[first_tower]
        tower["siting"] = "approach" if contrast == "choke" else "coverage"
        if contrast == "choke":
            tower["position"] = {"x": 1888 if side == 0 else 2208, "z": gap}
        last = first_tower
        for _ in range((2 if contrast == "choke" else 4) - 1):
            additional = copy.deepcopy(tower)
            additional["after"] = [last]
            result.append(additional)
            last = len(result) - 1
    validate_plan(result)
    return result


def costs(plan, catalog):
    return {resource: sum(catalog["unit_catalog"][step["definition"]][f"{resource}_cost"] for step in plan)
            for resource in ("metal", "energy")}


def build(scenario_path=DEFAULT_SCENARIO, catalog_path=DEFAULT_CATALOG, map_path=DEFAULT_MAP):
    original, catalog, flat = read(scenario_path), read(catalog_path), read(map_path)
    if original["max_ticks"] != 9000 or original["starting_resources"] != {"metal": 1000, "energy": 1000}:
        raise ValueError("require normal commander-start full-horizon source scenario")
    limits = movement_limits(catalog)
    bundle, episodes = {}, []
    baseline = copy.deepcopy(original["plans"])
    for plan in baseline:
        validate_plan(plan)
        for step in plan:
            if step["definition"] == "armllt": step["siting"] = "coverage"
    for layout, gap in enumerate(GAPS):
        bundle[f"map-layout{layout}.json"] = make_map(flat, limits, layout)
        variant_side = layout
        for contrast in CONTRASTS:
            scenario = copy.deepcopy(original)
            name = f"layout{layout}-{contrast}.json"
            scenario.update(name=f"Stage D layout{layout}: {contrast} side{variant_side} vs local-LLT",
                            catalog_path="../terrain-inputs/catalog.json", map_path=f"map-layout{layout}.json",
                            qualification_stage="D", max_ticks=9000,
                            investment_limit={"metal": 10000, "energy": 100000},
                            capture_replay=(layout == 0 and contrast == "choke") or (layout == 1 and contrast == "fortress"))
            scenario["plans"] = copy.deepcopy(baseline)
            scenario["plans"][variant_side] = variant_plan(baseline[variant_side], contrast, variant_side, gap)
            bundle[name] = scenario
            episodes.append({"id": f"D-layout{layout}-{contrast}", "scenario": name, "layout": layout,
                             "held_out_layout": layout == 1, "contrast": contrast, "variant_side": variant_side,
                             "baseline_side": 1 - variant_side, "seed": scenario["seed"], "horizon_ticks": 9000,
                             "capture_replay": scenario["capture_replay"],
                             "planned_source_cost_by_side": [costs(plan, catalog) for plan in scenario["plans"]],
                             "scenario_sha256": hashlib.sha256(encoded(scenario)).hexdigest(),
                             "expected_checks": ["complete registered 9000 ticks; no early objective-terminal stop",
                                 "report rejected/unresolved jobs, ideally zero; retain failures and repeats",
                                 "record actual chosen sites, owned lifecycle, production handoffs and legal routing",
                                 "report real firing pressure and exact actor/referee asset outcomes separately",
                                 "no scalar fitness, winner selection or outcome-conditioned fixture changes"]})
    guard = catalog["unit_catalog"]["armguard"]
    constructor = catalog["unit_catalog"]["armck"]
    bundle["manifest.json"] = {"schema_version": 1, "stage": "D", "episode_count": 8,
        "native_calls_authorized_by_this_generator": 0, "native_execution_owner": "root; existing Stage D allocation at most 8",
        "frozen_before_native_outcomes": True, "episodes": episodes,
        "inputs": {"scenario": receipt(scenario_path), "catalog": receipt(catalog_path), "flat_map": receipt(map_path), "generator": receipt(Path(__file__))},
        "map_contract": {"size": SIZE, "grid_step": CELL, "ridge_center_x": 2048,
                         "plateau_x": [1984, 2112], "ridge_rise": RIDGE_RISE,
                         "gap_centers_z": list(GAPS), "flat_gap_width": 256,
                         "near_ridge_mex_flat_apron_radius": 96,
                         "fourth_nodes": [[1024, 3264], [3072, 832]],
                         "minimum_node_separation": minimum_node_separation(bundle["map-layout0.json"]["metal_nodes"]),
                         "node_yield": 2000, "movement_class_limits": limits},
        "approximations": ["Synthetic bilinear height field; no BAR terrain-normal, leveling or pathfinding parity claim.",
            "Cell passability is the maximum experienced bilinear gradient at its four 64-unit corner samples, not an elevation ban.",
            "Mobile source max_slope degrees convert via tan; source >=90 degrees gets ratio 1e9 for all-terrain.",
            "Shared movement classes use the most restrictive member slope; this is a conservative class-mask approximation.",
            "Static max_slope in terrain-inputs is already a native footprint ratio and is not converted again.",
            "Flat 96-unit aprons preserve existing near-ridge mex footprints; narrow public notches remain part of both maps.",
            "Node order preserved; 500-unit extraction radius remains an exported approximation; node separations exceed 1000.",
            "Coverage/approach are actor candidate requests; native placement, route access and actual fire remain final authority."],
        "comparison_limits": ["Eight bounded deterministic contrasts, not a defense tournament or generalization result.",
            "Layout1 changes the whole public gap layout and mirrors the variant side; seed remains fixed, not selected from outcomes.",
            "Uniform authorization is permission, not native cash; stock/storage remain 1000 metal and energy."],
        "optional_plasma": {"definition": "armguard", "deferred": True,
            "source_cost": {"metal": guard["metal_cost"], "energy": guard["energy_cost"]},
            "baseline_source_cost": costs(baseline[0], catalog),
            "constructor_build_seconds": guard["build_time"] / constructor["build_speed"],
            "approximate_five_minute_metal_available": 2600,
            "reason": "Baseline 2098 metal plus 1250 for plasma exceeds the approximately 2600-metal opening estimate, before extra sensing and travel; one constructor also needs 241.25 build-seconds. No unaffordable MRPC completion or hill victory is fabricated."}}
    bundle["README.md"] = {"text": "# Stage D preregistered opening contrasts\n\nEight 9000-tick commander-start cases. See manifest.json for fixed contrasts, separate resource costs, movement-slope approximation and expected checks. Root owns native execution within the existing eight-call Stage D budget. Exactly layout0-choke and layout1-fortress request full captures. No outcomes have been used to select these fixtures.\n\nRegenerate verification: `python tools/prepare-opening-placement.py --check`. Original Stage A-C inputs and the corrected terrain-inputs catalog remain untouched.\n"}
    return bundle


def write_bundle(bundle, out, check=False):
    out = Path(out)
    files = {name: value["text"].encode() if name.endswith(".md") else encoded(value) for name, value in bundle.items()}
    if check:
        for name, expected in files.items():
            path = out / name
            if not path.is_file() or path.read_bytes() != expected:
                raise ValueError(f"generated fixture differs: {path}")
        return
    if out.exists() and any(out.iterdir()):
        raise FileExistsError("placement output must be new or empty; use --check to verify frozen fixtures")
    out.mkdir(parents=True, exist_ok=True)
    for name, value in files.items():
        (out / name).write_bytes(value)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=Path, default=DEFAULT_OUT)
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    try:
        write_bundle(build(), args.out, args.check)
    except (OSError, ValueError, KeyError) as error:
        parser.exit(1, f"opening placement: {error}\n")
    print("Verified preregistered fixtures." if args.check else "Wrote eight Stage D fixtures; no native calls made.")


if __name__ == "__main__": main()
