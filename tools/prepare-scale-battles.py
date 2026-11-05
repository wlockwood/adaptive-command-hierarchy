#!/usr/bin/env python3
"""Construct NEW ACH-1046 exposed scale battles without running the simulator.

Catalog bytes are pinned, old bundles are read only, existing output is refused.
The manifest declares geometry/acceptance before any result is available.
"""
from __future__ import annotations
import argparse
from collections import Counter
import hashlib
import importlib.util
import json
import math
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
CATALOG = ROOT / "examples/bar-withdrawal-controls/inputs/catalog.json"
PINNED_CATALOG_SHA256 = "e2d919964b4ab466529989c7872bccaa4959b5c920bf2c45cc5e2464fc4f6c48"
MAP_SOURCE = ROOT / "examples/bar-withdrawal-controls/inputs/map.json"
MAP = {"x": 6144, "z": 3072}
SPACING = 192.0
MIX = ("armwar", "armrock", "armart", "armpw", "armflash")
FAMILIES = (("20v20-raid", 20, 20, "raid"), ("20v20-defend", 20, 20, "defend"),
            ("10v40-supported-withdraw", 10, 40, "withdraw"),
            ("20v40-supported-withdraw", 20, 40, "withdraw"), ("40v10-raid", 40, 10, "raid"))
SEEDS = {"a": 701, "b": 709}


def read(path):
    return json.loads(Path(path).read_text(encoding="utf-8-sig"))


def sha(path):
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


def write(path, value):
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("x", encoding="utf-8", newline="\n") as handle:
        json.dump(value, handle, indent=2, sort_keys=True)
        handle.write("\n")


def point(x, z):
    return {"x": round(x, 4), "z": round(z, 4)}


def distance(a, b):
    return math.hypot(a["x"] - b["x"], a["z"] - b["z"])


def assembly_witness(count, center, body_radius):
    """Explicit simultaneous feasible centres for full roster plus one spare.

    192 is the largest current controller spacing, not its easier 96 minimum.
    A body radius plus 18-unit arrival inset remains inside the declared circle.
    """
    total = count + 1
    # Keep a physically reserved central support hole. Pick nearest lattice
    # centres in a deterministic order; all unit centres stay >=192 from it.
    extent = math.ceil(math.sqrt(total))
    offsets = sorted(((x, z) for x in range(-extent, extent + 1)
                      for z in range(-extent, extent + 1) if (x, z) != (0, 0)),
                     key=lambda p: (p[0] * p[0] + p[1] * p[1], p[0], p[1]))[:total]
    points = [point(center["x"] + x * SPACING, center["z"] + z * SPACING) for x, z in offsets]
    margin = body_radius + 18.0
    radius = math.ceil((max(distance(p, center) for p in points) + margin) / 20) * 20
    return {"radius": radius, "spacing": SPACING, "body_radius_margin": body_radius,
            "arrival_inset": 18.0, "obligated_mobile_units": count, "spare_stations": 1,
            "points": points, "center": center, "fixed_reservations": [],
            "claim": "simultaneous geometric capacity witness; native route/arrival remains unproven"}


def army(count, side, center):
    columns = math.ceil(math.sqrt(count))
    rows = math.ceil(count / columns)
    return [{"definition": MIX[i % len(MIX)], "side": side, "name": f"mobile-{side}-{i:02d}",
             "position": point(center["x"] + (i % columns - (columns - 1) / 2) * SPACING,
                               center["z"] + (i // columns - (rows - 1) / 2) * SPACING)} for i in range(count)]


def validate_layout(spawns, units):
    for i, spawn in enumerate(spawns):
        radius = units[spawn["definition"]]["simulation"]["radius"]
        p = spawn["position"]
        if not (radius + 32 <= p["x"] <= MAP["x"] - radius - 32
                and radius + 32 <= p["z"] <= MAP["z"] - radius - 32):
            raise ValueError("spawn body exceeds map margin")
        for other in spawns[i + 1:]:
            other_radius = units[other["definition"]]["simulation"]["radius"]
            if distance(p, other["position"]) + 0.001 < max(SPACING, radius + other_radius + 24):
                raise ValueError(f"initial spacing violation: {spawn.get('name')} / {other.get('name')}")


def table(spawns, units):
    total = {"units": len(spawns), "definitions": dict(Counter(s["definition"] for s in spawns)),
             "metal": 0.0, "energy": 0.0, "health": 0.0, "nominal_dps": 0.0}
    for spawn in spawns:
        unit = units[spawn["definition"]]
        total["metal"] += unit["metal_cost"]
        total["energy"] += unit["energy_cost"]
        total["health"] += unit["health"]
        for weapon in unit["simulation"]["weapons"]:
            if not weapon.get("paralyzer", False) and weapon.get("reload", 0) > 0:
                total["nominal_dps"] += weapon["damage"] * weapon.get("burst", 1) * weapon.get("projectiles", 1) / weapon["reload"]
    total["nominal_dps_note"] = "catalog damage*burst*projectiles/reload; not delivered damage, target eligibility or force parity"
    return total


def bot(mission, rally, horizon, arrival_radius=None, *, opponent=False):
    value = {"mission": mission, "deadline": horizon, "expires": horizon + 30,
             "rally": rally, "region": {"center": point(3072, 1536), "radius": 3500},
             "cadences": {"execution": 15}, "combat_execution": "coordinated",
             "platoon_policy": "legacy" if opponent else "coordinated",
             "product": "armpw", "destruction_evidence": "witnessed",
             "station_recovery": "supported", "surround_transit": "separated"}
    if arrival_radius is not None:
        value["arrival_radius"] = arrival_radius
    return value


def acceptance():
    return [
        {"id": "S1", "rule": "Exactly declared mobile Combat counts, no detached mobile scouts or hidden garrison; fixed support/sensors/targets counted separately."},
        {"id": "S2", "rule": "Full-roster simultaneous arrival witness at 192 spacing includes body + 18 inset, fixed reservations and map margins before any episode; do not widen after outcomes."},
        {"id": "S3", "rule": "Supported withdrawal requires independently owned static damaging-weapon coverage of the incoming assembly entry; unsupported arrival is never a positive teaching label."},
        {"id": "S4", "rule": "Report own/enemy losses, metal and energy separately, surviving HP, protected-target health, completion time, actual opposing mobile launches and support launches, command churn and rejection/disagreement counts."},
        {"id": "S5", "rule": "Actual competing mobile fire is required for battle-pressure qualification; a quiet win or unsupported withdrawal is retained and marked unsuitable, never relabeled as teaching success."},
        {"id": "S6", "rule": "Root compares default coordinated with the applicable opt-in on identical physical cells/seeds; no controller promotion or training from ten exposed cells. Goal pass alone cannot override resource/protection regressions."},
        {"id": "S7", "rule": "20v20 Defend retains existing 256 asset leash; measure crowding, reachability and firing deficits rather than silently relaxing controller safety."},
    ]


def build(out):
    out = Path(out)
    if out.exists():
        raise ValueError(f"refusing to overwrite existing bundle: {out}")
    if sha(CATALOG) != PINNED_CATALOG_SHA256:
        raise ValueError("pinned catalog changed")
    spec = importlib.util.spec_from_file_location("armed_support", ROOT / "tools/armed_support.py")
    helper = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(helper)
    catalog = read(CATALOG)
    units = catalog["unit_catalog"]
    cases = []
    pending = []
    for family, own_count, enemy_count, mission in FAMILIES:
        for variant, seed in SEEDS.items():
            rally = point(1200, 1536)
            own_center = point(3000 if mission == "withdraw" else 3500 if mission == "defend" else 1900, 1536)
            enemy_center = point(4200 if mission == "withdraw" else 1800 if mission == "defend" else 4000, 1536)
            ours, theirs = army(own_count, 0, own_center), army(enemy_count, 1, enemy_center)
            radars = [{"definition": "armrad", "name": "own-forward-radar", "side": 0,
                       "position": point(own_center["x"] + (1100 if mission == "raid" else 0), 600)},
                      {"definition": "armrad", "name": "opponent-radar", "side": 1,
                       "position": point(enemy_center["x"] + (700 if mission == "defend" else 0), 600)}]
            targets, support, assets, witness = [None, None], [], [], None
            if mission == "withdraw":
                max_body = max(units[s["definition"]]["simulation"]["radius"] for s in ours)
                witness = assembly_witness(own_count, rally, max_body)
                support = [{"definition": "armhlt", "name": "independent-support-center", "side": 0,
                            "position": dict(rally)}]
                support.extend({"definition": "armhlt", "name": f"independent-support-front-{i}", "side": 0,
                                "position": point(rally["x"] + witness["radius"] + 260, rally["z"] + offset)}
                               for i, offset in enumerate((-300, 0, 300)))
                radars.append({"definition": "armrad", "name": "own-rally-radar", "side": 0, "position": point(1000, 2500)})
                target = min(ours, key=lambda s: units[s["definition"]]["simulation"]["max_speed"])
                targets[1] = target["name"]
            else:
                asset_side = 0 if mission == "defend" else 1
                asset = {"definition": "armlab", "name": "protected-asset", "side": asset_side,
                         "position": point(4300 if mission == "defend" else 4700, 1536)}
                assets.append(asset)
                targets = [asset["name"], asset["name"]]
                rally = asset["position"]
            if variant == "b":
                mirror = lambda p: point(MAP["x"] - p["x"], MAP["z"] - p["z"])
                for spawn in ours + theirs + radars + support + assets:
                    spawn["position"] = mirror(spawn["position"])
                rally = mirror(rally)
                own_center, enemy_center = mirror(own_center), mirror(enemy_center)
                if witness:
                    witness["points"] = [mirror(p) for p in witness["points"]]
                    witness["center"] = rally
            spawns = ours + theirs + support + assets + radars
            validate_layout(spawns, units)
            armed = None
            if witness:
                fixed = [s["position"] for s in support + assets + radars if s["side"] == 0]
                witness["fixed_reservations"] = fixed
                for p in witness["points"]:
                    if not (witness["body_radius_margin"] + 18 <= p["x"] <= MAP["x"] - witness["body_radius_margin"] - 18
                            and witness["body_radius_margin"] + 18 <= p["z"] <= MAP["z"] - witness["body_radius_margin"] - 18):
                        raise ValueError("arrival witness exceeds map body/inset margins")
                    if any(distance(p, f) < SPACING for f in fixed):
                        raise ValueError("fixed reservation obstructs arrival witness")
                armed = helper.validate_armed_support(catalog, support, [s["name"] for s in ours], rally,
                                                      witness["radius"], side=0, approach=own_center,
                    assembly_stations=[{"id": f"station-{i}", "position": p, "radius": witness["body_radius_margin"]}
                                       for i, p in enumerate(witness["points"])])
                if armed["entry_covered"] is not True or armed["stations_covered"] is not True:
                    raise ValueError(f"unsupported withdrawal: {armed}")
            minimum_speed = min(units[s["definition"]]["simulation"]["max_speed"] for s in ours)
            travel_bound = max(distance(s["position"], p) for s in ours for p in (witness["points"] if witness else [rally]))
            own_travel_seconds = travel_bound / minimum_speed
            enemy_approach_seconds = 0.0
            if mission == "defend":
                enemy_slowest = min(units[s["definition"]]["simulation"]["max_speed"] for s in theirs)
                enemy_approach_seconds = max(distance(s["position"], rally) for s in theirs) / enemy_slowest
            horizon = math.ceil((1.5 * max(own_travel_seconds, enemy_approach_seconds) + 30) / 10) * 300
            enemy_mission = "defend" if mission == "raid" else "raid"
            own_bot = bot(mission, rally, horizon, witness["radius"] if witness else None)
            enemy_bot = bot(enemy_mission, enemy_center, horizon, opponent=True)
            scenario = {"schema_version": 1, "name": f"{family}-{variant}", "seed": seed,
                        "catalog_path": "../inputs/catalog.json", "map_path": "../inputs/map.json", "map_size": MAP,
                        "max_ticks": horizon + 30, "starting_resources": {"metal": 20000, "energy": 100000},
                        "sensors": [{"sight": 0, "radar": 0, "error": 8}, {"sight": 0, "radar": 0, "error": 8}],
                        "bots": [own_bot, enemy_bot], "mission_targets": targets, "spawns": spawns}
            relative = f"{'train' if variant == 'a' else 'development'}/{family}-{variant}.json"
            pending.append((relative, scenario))
            cases.append({"id": scenario["name"], "family": family, "variant": variant, "seed": seed,
                          "mission": mission, "file": relative, "mobile_counts": [own_count, enemy_count],
                          "independent_fixed_counts": {"armed_support": len(support), "radar": len(radars), "target_asset": len(assets)},
                          "fixed_counts_by_side": {str(side): {"armed_support": sum(s["side"] == side for s in support),
                              "radar": sum(s["side"] == side for s in radars),
                              "target_asset": sum(s["side"] == side for s in assets)} for side in (0, 1)},
                          "forces": {"own_mobile": table(ours, units), "opponent_mobile": table(theirs, units),
                                     "independent_support": table(support, units), "sensors": table(radars, units), "target_assets": table(assets, units)},
                          "assembly_circle": witness, "armed_support": armed,
                          "support_coverage_requirement": "incoming entry and every declared station body disk covered by actual damaging weapon range",
                          "deadline_derivation": {"travel_distance_upper_bound": travel_bound, "slowest_speed": minimum_speed,
                                                  "opposing_attack_approach_seconds": enemy_approach_seconds,
                                                  "transit_multiplier": 1.5, "engagement_allowance_seconds": 30, "ticks_per_second": 30, "deadline": horizon},
                          "pressure": "ordinary opposing Raid or Defend with own physical radar contacts; no referee inputs or detached mobile scout",
                          "positive_training_label": False,
                          "label_note": "authored exposed measurement case only; competing-fire and preservation evidence required before any teaching claim"})
    out.mkdir(parents=True)
    (out / "inputs").mkdir()
    (out / "inputs/catalog.json").write_bytes(CATALOG.read_bytes())
    terrain = read(MAP_SOURCE)
    terrain["map_size"] = [MAP["x"], MAP["z"]]
    terrain["map_name"] = "ACH-1046 scaled synthetic flat battle geometry (new map, unchanged unit catalog)"
    write(out / "inputs/map.json", terrain)
    for relative, scenario in pending:
        write(out / relative, scenario)
    manifest = {"schema_version": 1, "task": "ACH-1046", "status": "NEW exposed training/development cells; acceptance precedes native runs",
                "map_size": MAP, "catalog_source": str(CATALOG.relative_to(ROOT)), "catalog_sha256": sha(CATALOG),
                "source_map_sha256": sha(MAP_SOURCE), "game_version": catalog.get("game_version"),
                "generator_sha256": sha(Path(__file__)), "armed_support_helper_sha256": sha(ROOT / "tools/armed_support.py"),
                "provenance": "byte-identical pinned ACH-1043 catalog; no native catalog/physics edits; new scaled synthetic map only",
                "ownership": "all mobile Combat units join their side's platoon; armed stationary non-factory buildings remain independent Structure, not mobile garrison",
                "acceptance_declared_before_execution": acceptance(), "cases": cases,
                "run_budget": {"compact_cells": 10, "comparison_arms": 2, "maximum_full_captures": 2,
                               "preselected_captures": ["20v20-raid-a", "10v40-supported-withdraw-a"], "capture_budget_mib_each": 300},
                "outputs": {p.relative_to(out).as_posix(): sha(p) for p in sorted(out.rglob("*.json"))}}
    write(out / "manifest.json", manifest)
    return manifest


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=Path, default=ROOT / "examples/bar-scale-battles")
    args = parser.parse_args()
    result = build(args.out)
    print(f"Wrote {len(result['cases'])} new cells to {args.out}; no simulator executed")
