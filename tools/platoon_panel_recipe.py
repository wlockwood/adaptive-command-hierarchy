"""Terrain-balanced contested platoon panel recipe (ACH-1308 / pilot-v3+).

Keeps pure standard-library + ``prepare_contested_defend_panels`` dependencies
only so ``prepare_resilient_profile.closure`` can freeze it cleanly alongside
``resilient_training.py``.
"""
from __future__ import annotations

import hashlib
import json
import math
from pathlib import Path

import prepare_contested_defend_panels as contested


PLATOON_CASES_PER_STRATUM = 4
PLATOON_SPLIT_CASES = 4 * PLATOON_CASES_PER_STRATUM
PLATOON_MAX_NATIVE_CALLS = 4 * PLATOON_SPLIT_CASES
PLATOON_STRATA = (("defend", "flat"), ("defend", "ridge"), ("raid", "flat"), ("raid", "ridge"))
PLATOON_RATIOS = {
    ("defend", "flat"): (0.65, 0.85, 1.0, 1.2),
    ("raid", "flat"): (0.65, 0.85, 1.0, 1.2),
    ("defend", "ridge"): (1.0, 1.25, 1.5, 1.75),
    ("raid", "ridge"): (1.25, 1.5, 1.75, 2.0),
}


def build_platoon_case(units, pools, *, seed, partition, index, ratio, gap, min_units, max_units,
                       energy_per_metal, tolerance, differential_terrain):
    """Build one contested case, supporting attacker/defender ratios in [0.25, 4.0]."""
    if isinstance(ratio, bool) or not isinstance(ratio, (int, float)) or not math.isfinite(ratio) or ratio < 0.25:
        raise ValueError(f"platoon ratio must be finite and >= 0.25, got {ratio!r}")
    if ratio >= 1.0:
        return contested.build_case(
            units, pools, seed=seed, partition=partition, index=index, ratio=ratio, gap=gap,
            min_units=min_units, max_units=max_units, energy_per_metal=energy_per_metal,
            tolerance=tolerance, differential_terrain=differential_terrain,
        )
    last_error = None
    for attempt in range(contested.MAX_ATTEMPTS):
        generated_seed = contested.case_seed(seed, partition, index, attempt)
        rng = contested.GapRandom(generated_seed)
        ours = contested.generator.sample_size(rng, min_units, max_units, index)
        factions = [rng.choice(sorted(pools)), rng.choice(sorted(pools))]
        try:
            inv = contested.sample_pressure_match(
                units, pools, rng, own_count=ours, own_faction=factions[1], enemy_faction=factions[0],
                max_units=max_units, ratio=1.0 / ratio, energy_per_metal=energy_per_metal,
                tolerance=tolerance, min_units=min_units,
            )
            match = {
                "own": inv["enemy"],
                "enemy": inv["own"],
                "own_value": inv["enemy_value"],
                "enemy_value": inv["own_value"],
                "target_enemy_own_ratio": float(ratio),
                "budget_attempts": inv["budget_attempts"],
            }
            rng.gap_range = contested.effective_gap_range(gap, units, [match["own"], match["enemy"]])
            scenario, terrain, geometry = contested.generator.encounter(
                match, units, pools, factions, rng, 2 * index + 1, generated_seed,
                differential_terrain=differential_terrain,
            )
            if rng.gap_calls != 1:
                raise RuntimeError("procedural encounter no longer draws the formation gap as expected")
            contested.configure_contested_bots(scenario, geometry["terrain"])
            contested.validate_case(scenario, terrain, units, gap_range=rng.gap_range)
        except ValueError as error:
            last_error = error
            continue
        scenario["name"] = f"contested-defend-{generated_seed}"
        return {
            "scenario": scenario,
            "terrain": terrain,
            "geometry": geometry,
            "match": match,
            "factions": factions,
            "generation_seed": generated_seed,
            "attempt": attempt,
            "gap_range": list(rng.gap_range),
        }
    raise ValueError(
        f"no feasible contested case for {partition}/{index} after {contested.MAX_ATTEMPTS} attempts: {last_error}"
    )


def apply_raid_perspective(cfg):
    """Flip a Defend-vs-Raid encounter so side 0 is the focal full-action Raid side."""
    cfg["bots"][1].pop("raid_plan_mask", None)
    for field in ("bots", "sensors", "mission_targets", "scout_assignments"):
        cfg[field].reverse()
    for spawn in cfg["spawns"]:
        spawn["side"] = 1 - spawn["side"]
    return cfg


def _raw_json(value):
    return (json.dumps(value, sort_keys=True, indent=2, allow_nan=False) + "\n").encode("utf-8")


def build_panel(out, catalog_path, pools_path, *, seed, count, partition="train", min_units=2,
                max_units=32, gap=(640, 1024), energy_per_metal=60, tolerance=0.15,
                differential_terrain=True, max_ticks_limit=7800):
    """Build a balanced four-stratum contested platoon panel in ``prepare-procedural-battles`` layout."""
    out = Path(out)
    if out.exists():
        raise ValueError("refusing to overwrite existing platoon panel output")
    if type(count) is not int or count < 1:
        raise ValueError("count must be a positive integer")
    catalog_bytes = Path(catalog_path).read_bytes()
    pools_bytes = Path(pools_path).read_bytes()
    units = json.loads(catalog_bytes.decode("utf-8-sig"))["unit_catalog"]
    pools = json.loads(pools_bytes.decode("utf-8-sig"))["factions"]
    files = {"inputs/catalog.json": catalog_bytes, "inputs/faction-pools.json": pools_bytes}
    cases = []
    cursor = 0
    cursor_limit = max(1024, count * 32)
    for i in range(count):
        mission, target_terrain = PLATOON_STRATA[i % len(PLATOON_STRATA)]
        rungs = PLATOON_RATIOS[(mission, target_terrain)]
        ratio = rungs[(i // len(PLATOON_STRATA)) % len(rungs)]
        selected = None
        while cursor < cursor_limit:
            case = build_platoon_case(
                units, pools, seed=seed, partition=partition, index=cursor, ratio=ratio,
                gap=gap, min_units=min_units, max_units=max_units, energy_per_metal=energy_per_metal,
                tolerance=tolerance, differential_terrain=differential_terrain,
            )
            cursor += 1
            if case["geometry"]["terrain"] == target_terrain and 0 < case["scenario"]["max_ticks"] <= max_ticks_limit:
                selected = case
                break
        if selected is None:
            raise ValueError(f"could not generate {mission}/{target_terrain} ratio={ratio} for {partition}")
        cfg = selected["scenario"]
        if mission == "raid":
            apply_raid_perspective(cfg)
        relative = f"{partition}/{i:04d}.json"
        map_file = f"map-{partition}-{i:04d}.json"
        cfg.update(catalog_path="../inputs/catalog.json", map_path="../inputs/" + map_file)
        files[relative] = _raw_json(cfg)
        files["inputs/" + map_file] = _raw_json(selected["terrain"])
        cases.append({
            "file": relative,
            "map_file": map_file,
            "partition": partition,
            "generation_seed": cfg["seed"],
            "mission": mission,
            "terrain": target_terrain,
            "target_attacker_defender_ratio": ratio,
            "max_ticks": cfg["max_ticks"],
        })
    seeds = [row["generation_seed"] for row in cases]
    if len(seeds) != len(set(seeds)):
        raise ValueError("platoon panel generated duplicate seeds")
    manifest = {
        "schema_version": 1,
        "generator_version": "ach-platoon-contested-balanced-v1",
        "generator_sha256": hashlib.sha256(Path(__file__).read_bytes()).hexdigest(),
        "panel_recipe": "contested_balanced",
        "settings": {
            "seed": seed,
            "count": count,
            "partition": partition,
            "min_units": min_units,
            "max_units": max_units,
            "gap": list(gap),
            "energy_per_metal": energy_per_metal,
            "tolerance": tolerance,
            "differential_terrain": differential_terrain,
            "max_ticks_limit": max_ticks_limit,
        },
        "cases": cases,
    }
    out.mkdir(parents=True)
    for rel, data in files.items():
        dest = out / rel
        dest.parent.mkdir(parents=True, exist_ok=True)
        dest.write_bytes(data)
    (out / "manifest.json").write_bytes(_raw_json(manifest))
    return manifest
