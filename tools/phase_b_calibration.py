"""Prepare the bounded Phase B physical calibration without running games."""
import argparse
import hashlib
import json
import math
import subprocess
import time
from itertools import combinations
from pathlib import Path

import defense_templates as defense
from movement_terrain import passability_from_height


SQUADS = ("armpw", "armrock", "armwar", "mixed")


def combat_plan():
    pairs = [(squad, "armllt") for squad in SQUADS]
    pairs.extend(combinations(SQUADS, 2))
    return [
        {"terrain": terrain, "attacker": attacker, "defender": defender,
         "seed": 20311207000100 + index}
        for terrain in ("flat", "hill")
        for index, (attacker, defender) in enumerate(pairs)
    ]


def outcome(survivors):
    attacker, defender = survivors
    if attacker and defender:
        return "unresolved"
    if attacker:
        return "attacker_win"
    if defender:
        return "defender_win"
    return "mutual_loss"


def composition(name):
    return ["armpw", "armpw", "armrock", "armrock"] if name == "mixed" else [name] * 4


def terrain_map(terrain):
    if terrain not in ("flat", "hill"):
        raise ValueError("unknown terrain profile")
    values = []
    for z in range(25):
        for x in range(33):
            bump = max(0, 1 - math.hypot((x * 64 - 1376) / 768, (z * 64 - 768) / 1024)) * 100
            values.append(10.0 + (bump if terrain == "hill" else 0))
    heights = dict(cols=33, rows=25, origin_x=0.0, origin_z=0.0, step_x=64.0, step_z=64.0, values=values)
    world = dict(source_version=1, map_name=f"SYNTHETIC phase B {terrain}", width=2048.0, depth=1536.0,
                 heights=heights, passability=passability_from_height(heights, ["bot2", "bot3"]),
                 metal_nodes=[], geothermal_nodes=[], static_blockers=[], continuous_metal=None,
                 water_level=0.0, wind_min=0.0, wind_max=0.0, tidal=0.0, extractor_radius=64.0,
                 ach_provenance=dict(kind="synthetic_controlled", family=terrain,
                                     approximations=["64-unit sampled height grid", "no BAR map transfer claim"]))
    world["content_hash"] = "synthetic:phase-b:" + hashlib.sha256(defense.canonical_bytes(world)).hexdigest()
    return world


def prepare(root, catalog_path, opening, defense_exe, scout_root):
    """Freeze every request and binary hash before any of the 24 calls."""
    root = Path(root)
    inputs = root / "inputs"
    inputs.mkdir(parents=True, exist_ok=False)
    map_paths = {}
    for terrain in ("flat", "hill"):
        world = terrain_map(terrain)
        path = inputs / f"{terrain}.json"
        defense.write_json(path, world)
        map_paths[terrain] = path.resolve()
    requests = []
    for index, row in enumerate(combat_plan()):
        attacker = composition(row["attacker"])
        defender = ["armllt"] if row["defender"] == "armllt" else composition(row["defender"])
        name = f"combat-{index + 1:02d}-{row['terrain']}-{row['attacker']}-vs-{row['defender']}"
        request = dict(schema_version=1, case_id=name, map_path=str(map_paths[row["terrain"]]),
                       catalog_path=str(Path(catalog_path).resolve()), max_ticks=1800, seed=row["seed"],
                       movement_class="bot2", energy_income=500.0, sample_stride=1,
                       extractor_definition="armmex", extractor_radius=64.0, protected_nodes=[],
                       allow_mobile_defenders=True,
                       attackers=[dict(definition=unit, position=[700, 672 + 64 * i]) for i, unit in enumerate(attacker)],
                       defenders=[dict(definition=unit, position=[1216, 672 + 64 * i]) for i, unit in enumerate(defender)],
                       attack_goal=[1376, 768], mission=dict(kind="deny_region", min=[1280, 448], max=[1952, 1152]))
        path = inputs / f"{name}.json"
        defense.write_json(path, request)
        requests.append({**row, "request": str(path.resolve()), "sha256": defense.sha256(path)})
    delivery = []
    for index, case in enumerate(("scout1-early_rush-01", "scout1-early_rush-02",
                                  "scout1-greedy_eco-01", "scout1-greedy_eco-02")):
        source = Path(scout_root) / case / "matrix" / case / "baseline/scenario.json"
        scenario = json.loads(source.read_text(encoding="utf-8"))
        scenario.update(name=f"phase-b-delivery-{index + 1:02d}", seed=20311207000200 + index,
                        capture_release_trace=True, capture_construction_trace=True)
        path = inputs / f"delivery-{index + 1:02d}.json"
        defense.write_json(path, scenario)
        delivery.append({"source_case": case, "request": str(path.resolve()), "sha256": defense.sha256(path),
                         "seed": scenario["seed"], "map_sha256": defense.sha256(scenario["map_path"]),
                         "catalog_sha256": defense.sha256(scenario["catalog_path"])})
    registration = dict(schema_version=1, max_native_calls=24, combat_calls=20, delivery_calls=4,
                        retry_policy="none; failed and timed out calls consume budget", sealed_calls=0,
                        terrain="synthetic controlled flat and hill; not BAR map transfer",
                        combat_protocol="four attackers vs one armllt or four stationary defending mobiles; no side swap",
                        confidence="one seed per matchup and terrain; Wilson intervals describe Bernoulli uncertainty, not map transfer",
                        opening_binary=str(Path(opening).resolve()), opening_sha256=defense.sha256(opening),
                        combat_binary=str(Path(defense_exe).resolve()), combat_sha256=defense.sha256(defense_exe),
                        catalog_sha256=defense.sha256(catalog_path),
                        map_sha256={name: defense.sha256(path) for name, path in map_paths.items()},
                        combat=requests, delivery=delivery)
    defense.write_json(root / "preregistration.json", registration)
    return registration


def execute(root):
    """Execute only the frozen list. A failure stops the matrix; no retries."""
    root = Path(root)
    prereg = root / "preregistration.json"
    reg = json.loads(prereg.read_text(encoding="utf-8"))
    if reg["max_native_calls"] != 24 or len(reg["combat"]) != 20 or len(reg["delivery"]) != 4:
        raise ValueError("calibration allocation differs from 20 + 4")
    for path, expected in ((reg["combat_binary"], reg["combat_sha256"]),
                           (reg["opening_binary"], reg["opening_sha256"])):
        if defense.sha256(path) != expected:
            raise ValueError("registered native executable changed")
    for row in reg["combat"] + reg["delivery"]:
        if defense.sha256(row["request"]) != row["sha256"]:
            raise ValueError("registered request changed")
    for row in reg["delivery"]:
        scenario = json.loads(Path(row["request"]).read_text(encoding="utf-8"))
        for key, digest in (("map_path", row["map_sha256"]), ("catalog_path", row["catalog_sha256"])):
            if defense.sha256(scenario[key]) != digest:
                raise ValueError("delivery input changed")
        subprocess.run([reg["opening_binary"], "--preview", row["request"]],
                       check=True, stdout=subprocess.DEVNULL, timeout=90)
    runner = defense.NativeRunner(reg["combat_binary"], root / "combat", 20, timeout=300)
    for index, row in enumerate(reg["combat"]):
        request = json.loads(Path(row["request"]).read_text(encoding="utf-8"))
        if defense.sha256(request["map_path"]) != reg["map_sha256"][row["terrain"]] or \
                defense.sha256(request["catalog_path"]) != reg["catalog_sha256"]:
            raise ValueError("combat fixture changed")
        record = runner.evaluate(request, f"combat-{index + 1:02d}")
        if record["status"] != "ok":
            raise RuntimeError(f"calibration stopped after spent combat call {index + 1}: {record['status']}")
    folder = root / "delivery"
    folder.mkdir(exist_ok=False)
    qualification = folder / "qualification.json"
    defense.write_json(qualification, dict(schema_version=2, max_calls=4, max_captures=0,
                                          matrix_sha256=defense.sha256(prereg), opening_sha256=reg["opening_sha256"],
                                          expectations=["Four preregistered delivery captures; no retries or sealed calls"]))
    for index, row in enumerate(reg["delivery"]):
        target = folder / f"case-{index + 1:02d}"
        started = time.monotonic()
        result = subprocess.run([reg["opening_binary"], "--scenario", row["request"], "--out", str(target),
                                 "--qualification", str(qualification)], capture_output=True, timeout=900)
        (folder / f"case-{index + 1:02d}.stdout.txt").write_bytes(result.stdout)
        (folder / f"case-{index + 1:02d}.stderr.txt").write_bytes(result.stderr)
        print(f"delivery {index + 1}/4: exit {result.returncode}, {time.monotonic() - started:.1f}s", flush=True)
        if result.returncode != 0:
            raise RuntimeError(f"calibration stopped after spent delivery call {index + 1}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root")
    parser.add_argument("catalog")
    parser.add_argument("opening")
    parser.add_argument("defense_exe")
    parser.add_argument("scout_root")
    parser.add_argument("--execute", action="store_true")
    args = parser.parse_args()
    if args.execute:
        execute(args.root)
    else:
        result = prepare(args.root, args.catalog, args.opening, args.defense_exe, args.scout_root)
        print(f"Registered {len(result['combat'])} combat and {len(result['delivery'])} delivery requests; no games run.")
