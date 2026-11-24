#!/usr/bin/env python3
"""Prepare and run the bounded opening, route and platoon qualification pilots.

The default command prints the budget without creating files.
--prepare writes new inputs and runs initialization and opening previews.
--run spends the prepared budget once. Use --lane for one lane.
The opening lane needs a review receipt binding the exact prepared contract.
"""

import argparse
import copy
import hashlib
import json
import math
import os
from pathlib import Path
import shutil
from statistics import fmean
import struct
import sys
import time

import calibrate_platoon_initial_actor as calibration
from opening_timing.process import OwnedRunner
from opening_timing.util import tree_bytes
from platoon_panel_recipe import (
    PLATOON_CASES_PER_STRATUM,
    PLATOON_MAX_NATIVE_CALLS,
    PLATOON_RATIOS,
    PLATOON_SPLIT_CASES,
    PLATOON_STRATA,
    apply_raid_perspective,
    build_platoon_case,
)
import prepare_contested_defend_panels as contested
from verify_first_update_readiness import audit_lane, audit_panels


ROOT = Path(__file__).resolve().parents[1]
REVIEW = ROOT / ".review"
FROZEN = REVIEW / "frozen-board-pursuit-v4"
ROUTES = REVIEW / "ach-1257-resource-asymmetry-20261118"
START_ACTOR = REVIEW / "ach1312-first-update-live-v1/input-actor.json"
MIB = 1 << 20
GIB = 1 << 30
LANES = ("opening", "route", "platoon")
EXPECTED_ERRORS = (ValueError, OSError, RuntimeError, KeyError, TypeError)


def require(condition, message):
    if not condition:
        raise ValueError(message)


def read(path):
    return json.loads(Path(path).read_bytes())


def write(path, data):
    with Path(path).open("x", encoding="utf-8", newline="\n") as stream:
        json.dump(data, stream, indent=2, allow_nan=False)
        stream.write("\n")
        stream.flush()
        os.fsync(stream.fileno())


def sha(path):
    digest = hashlib.sha256()
    with Path(path).open("rb") as stream:
        for block in iter(lambda: stream.read(MIB), b""):
            digest.update(block)
    return digest.hexdigest()


def pin(path):
    path = Path(path).resolve(strict=True)
    return {"path": str(path), "sha256": sha(path)}


def verify(reference):
    path = Path(reference["path"])
    require(sha(path) == reference["sha256"], f"changed input: {path}")
    return path


def binary(name):
    expected = read(FROZEN / "receipt.json")["executables"][name]
    actual = pin(FROZEN / "bin" / (name + ".exe"))
    require(actual["sha256"] == expected["sha256"], f"frozen executable mismatch: {name}")
    return actual


def owned_call(argv, directory, *, attempt="process", seconds=120, cap=64 * MIB, deadline=None):
    result = OwnedRunner().run(
        [str(arg) for arg in argv], directory / attempt, cwd=ROOT,
        wall_deadline=deadline or time.time() + seconds + 15, awake_seconds=seconds,
        byte_limit=cap, measure=lambda: tree_bytes(directory),
        min_free_bytes=GIB, free_bytes=lambda: shutil.disk_usage(directory).free,
    )
    write(directory / f"{attempt}-process.json", result)
    require(result["status"] == "exited" and result["tree_terminal"],
            f"{argv[0]} stopped with {result['status']}. See {directory / attempt}")
    return directory / attempt / "stdout.log"


def lane_plan(seed, lanes, opening_updates, baseline_screen=False):
    limits = {
        "opening": {"max_native_calls": 8 * opening_updates + 4, "max_updates": opening_updates},
        "route": {"max_native_calls": 8, "max_updates": 0},
        "platoon": {"max_native_calls": PLATOON_MAX_NATIVE_CALLS, "max_updates": 0 if baseline_screen else 1},
    }
    return {"seed": seed, "lanes": {lane: limits[lane] for lane in lanes}, "promotion": False}


def route_dense_model(model):
    weights, names, bias = model["weights"], model["input_names"], model["bias"]
    require(len(weights) == len(names) and all(math.isfinite(x) for x in [bias, *weights]),
            "invalid frozen route coefficients")
    return {
        "schema_version": 1, "feature_schema": "ach-terrain-route-features-v1",
        "input_names": names, "action_names": ["shortest", "safer"], "hidden": 0,
        "parameters": [0] * (len(weights) + 1) + [bias, *weights],
    }


def route_arms(base, model):
    safer, learned = copy.deepcopy(base), copy.deepcopy(base)
    for cfg, navigation in ((safer, "safer"), (learned, "learned")):
        bot = cfg["bots"][0]
        bot.pop("terrain_route_pin", None)
        bot.pop("terrain_route_model", None)
        bot.update(terrain_navigation=navigation, terrain_selection_capture=True)
    learned["bots"][0]["terrain_route_model"] = model
    return safer, learned


def prepare_route(directory, seed):
    source = ROUTES / "successor-v2"
    model_path = ROUTES / "source-assisted-development-v2/train-linear-model.json"
    model = read(model_path)
    receipt = read(verify({**model["freeze_receipt"], "path": ROOT / model["freeze_receipt"]["path"]}))
    require(model["trained_split"] == "train" and model["frozen_before_development"]
            and len(model["input_names"]) == 31 and model["weights"] == receipt["weights"]
            and model["bias"] == receipt["bias"]
            and all(receipt[key] == 0 for key in ("used_development_rows", "used_held_out_rows", "used_negative_controls")),
            "route model provenance is not the frozen train-only fit")
    base, base_map = read(source / "pinned_shortest.json"), read(source / "map.json")
    catalog = directory / "catalog.json"
    shutil.copyfile(source / "catalog.json", catalog)
    cases = []
    deadlines = (10800, 13200, 15000, 11400)
    start_xs = (512, 448, 384, 576)
    guard_shifts = (0, 0, -128, 128)
    # The original cohorts span 1–9 barriers. Use new gaps, both threat orientations,
    # and distinct deadlines/start/guard geometry so the 4 feature vectors never repeat.
    for i, separators in enumerate(range(10, 14)):
        case = directory / f"topology-{separators:02d}"
        case.mkdir()
        cfg, terrain = copy.deepcopy(base), copy.deepcopy(base_map)
        direct = i % 2 == 1
        west = 1536 if direct else 1088
        layer = next(layer for layer in terrain["passability"] if layer["movement_class"] == "htank4")
        cols = layer["cols"]
        gaps = {west // 64 + j * ((3968 - west) // 64) // separators for j in range(1, separators)}
        layer["passable"] = [
            bit or x % cols * 64 < west or x % cols in gaps or (direct and x // cols * 64 >= 1600)
            for x, bit in enumerate(layer["passable"])
        ]
        terrain.pop("content_hash", None)
        terrain["map_name"] = f"ACH live route pilot, {separators} barriers"
        terrain["content_hash"] = "authored-sha256:" + hashlib.sha256(
            json.dumps(terrain, sort_keys=True, separators=(",", ":")).encode()).hexdigest()
        write(case / "map.json", terrain)
        if direct:
            for spawn in cfg["spawns"]:
                if spawn["definition"] == "armguard":
                    spawn["position"]["z"] = 352
                if spawn["name"] == "radar-2":
                    spawn["position"]["z"] = 848
            cfg["bots"][1]["rally"]["z"] = 352
        deadline = deadlines[i]
        cfg["max_ticks"] = deadline
        for bot in cfg["bots"]:
            bot["deadline"] = deadline
            bot["expires"] = deadline + 30
        for spawn in cfg["spawns"]:
            if spawn["name"] == "mobile-0-0":
                spawn["position"]["x"] = start_xs[i]
            elif guard_shifts[i] and (spawn["definition"] == "armguard" or spawn["name"] == "radar-2"):
                spawn["position"]["x"] += guard_shifts[i]
        if guard_shifts[i]:
            cfg["bots"][1]["rally"]["x"] += guard_shifts[i]
        cfg.update(name=f"ach-route-live-{seed}-{separators}", seed=seed + i,
                   map_path="map.json", catalog_path="../catalog.json")
        row = {"map": pin(case / "map.json"), "seed": cfg["seed"], "max_ticks": cfg["max_ticks"]}
        for name, arm in zip(("safer", "learned"), route_arms(cfg, route_dense_model(model)), strict=True):
            path = case / f"{name}.json"
            write(path, arm)
            row[name] = pin(path)
        cases.append(row)
    return {"exe": binary("ach-route-headroom"), "catalog": pin(catalog), "cases": cases,
            "train_model": pin(model_path), "max_native_calls": 8}


def float32(value):
    return struct.unpack("<f", struct.pack("<f", value))[0]


def route_choice(model, inputs):
    bias, *weights = model["parameters"][len(inputs) + 1:]
    value = float32(bias)
    for weight, feature in zip(weights, inputs, strict=True):
        value = float32(value + float32(float32(weight) * float32(feature)))
    return int(value > 0)


def read_route(result, row, catalog, arm):
    capture = read(result / "capture.json")
    terminal = read(result / "terminal-state.json")
    summary = terminal["summary"]
    require(capture["complete"] and capture["terminal_tick"] == summary["ticks"]
            and capture["consumed_catalog_sha256"] == catalog["sha256"]
            and capture["consumed_map_sha256"] == row["map"]["sha256"]
            and read(result / "input.json")["scenario_sha256"] == row[arm]["sha256"]
            and summary["seed"] == row["seed"] and 0 < summary["ticks"] <= row["max_ticks"],
            "route capture or consumed inputs failed validation")
    selection = None
    with (result / "route-trace.jsonl").open(encoding="utf-8") as stream:
        for line in stream:
            frame = json.loads(line)
            if selection is not None:
                if frame["kind"] == "native_results":
                    response = next((r for r in frame["results"] if r["proposal"] == proposal), None)
                    if response is not None:
                        selection["native_accepted"] = response["accepted"] is True
                        break
                continue
            if frame["kind"] != "decision" or frame["producer"] is None:
                continue
            for item in frame["producer"]["selections"]:
                if item["mask"] == [True, True] and item["candidates_distinct"]:
                    selection = item
                    sequences = dict(frame["native_sequences"])
                    raw_id = item.get("proposal_id")
                    proposal = int(raw_id) if raw_id is not None else None
                    selection["native_sequence"] = sequences.get(proposal)
                    selection["native_accepted"] = False
                    break
            if selection is not None and selection["native_sequence"] is None:
                break
    outcome = next(value for value in summary["outcomes"] if value["side"] == 0)
    return {"first_choice": selection, "score": read(result / "reward.json")["raw_score"],
            "success": outcome["success"], "losses": outcome["losses"],
            "success_tick": terminal["objective_success_ticks"][0], "rejected": summary["rejected"]}


def run_route(directory, inputs, budget):
    model_meta = read(verify(inputs["train_model"]))
    freeze_receipt = read(verify({**model_meta["freeze_receipt"], "path": ROOT / model_meta["freeze_receipt"]["path"]}))
    train_feature_vectors = {tuple(float32(x) for x in row["actor_inputs"]) for row in freeze_receipt["source_rows"]}
    registration = directory / "registration.json"
    schedule = [(row, arm, directory / f"{i:02d}-{arm}") for i, row in enumerate(inputs["cases"])
                for arm in ("safer", "learned")]
    require(len(schedule) == inputs["max_native_calls"] == 8, "route call budget mismatch")
    write(registration, {"authorization": "ROOT_REGISTERED_ACH1257_ROUTE_SOURCE_ASSISTED_PILOT_LIVE",
                         "max_calls": len(schedule), "executable": inputs["exe"],
                         "calls": [{"scenario": row[arm], "output": str(case / "native")} for row, arm, case in schedule]})
    observations = []
    for ordinal, (row, arm, case) in enumerate(schedule, 1):
        exe, scenario = verify(inputs["exe"]), verify(row[arm])
        verify(row["map"])
        verify(inputs["catalog"])
        case.mkdir()
        proof = case / "precharge.json"
        write(proof, {"scope": "ach1257_route_source_assisted_pilot_v1", "recorded_before_execution": True,
                      "no_refund": True, "call_ordinal": ordinal, "maximum_calls": len(schedule),
                      "scenario": row[arm], "executable": inputs["exe"], "registration": pin(registration),
                      "output": str(case / "native")})
        budget.append(1)
        owned_call([exe, "--scenario", scenario, "--output", case / "native", "--precharge", proof],
                   case, cap=GIB + MIB)
        observations.append(read_route(case / "native", row, inputs["catalog"], arm))
    pairs = []
    for row, safer, learned in zip(inputs["cases"], observations[::2], observations[1::2], strict=True):
        a, b = safer["first_choice"], learned["first_choice"]
        pair_keys = ("tick", "unit", "inputs", "mask", "polyline_hashes")
        matched = a is not None and b is not None and all(a[k] == b[k] for k in pair_keys)
        model = read(verify(row["learned"]))["bots"][0]["terrain_route_model"]
        model_used = b is not None and b["pin_status"] == "unpinned" and (
            b["applied_action"] == b["rule_choice"] == route_choice(model, b["inputs"]))
        pairs.append({"seed": row["seed"], "first_choice_matched": matched, "model_used": model_used,
                      "selection_changed": bool(matched and a["applied_action"] != b["applied_action"]),
                      "native_accepted_in_both_arms": bool(matched and a["native_accepted"] and b["native_accepted"]),
                      "score_delta": learned["score"] - safer["score"], "safer": safer, "learned": learned})
    observed_vectors = [
        tuple(float32(x) for x in p["learned"]["first_choice"]["inputs"])
        for p in pairs
        if p["learned"]["first_choice"] is not None
    ]
    passed = (all(p["first_choice_matched"] and p["model_used"] for p in pairs)
              and not any(arm["rejected"] for arm in observations)
              and any(p["selection_changed"] and p["native_accepted_in_both_arms"] for p in pairs))
    return {
        "status": "comparison_complete" if passed else "route_choice_inconclusive",
        "mean_score_delta": fmean(p["score_delta"] for p in pairs),
        "distinct_first_choice_feature_vectors": len(set(observed_vectors)),
        "train_feature_vector_matches": sum(1 for vec in observed_vectors if vec in train_feature_vectors),
        "pairs": pairs,
    }


def platoon_case_ratios(mission, terrain, baseline_screen):
    ratios = PLATOON_RATIOS[mission, terrain]
    if not baseline_screen:
        return ratios
    if (mission, terrain) == ("raid", "ridge"):
        ratios = (0.6, 0.85, 1.2, 1.75)
    return ratios * 2


def prepare_platoon(directory, seed, baseline_screen=False):
    raise ValueError('platoon pilot preparation is disabled: pipeline initialization cannot yet qualify mission-effect evidence; use a research-only gradient workflow or wait for a qualified pipeline')
    catalog = REVIEW / "ach1308-development-preflight/inputs/catalog.json"
    pools_path = ROOT / "tools/fixtures/faction-pools-v1.json"
    units, pools = read(catalog)["unit_catalog"], read(pools_path)["factions"]
    shutil.copyfile(catalog, directory / "catalog.json")
    panels = {}
    for split, split_seed in (("train", seed + 100), ("development", seed + 200)):
        panels[split] = rows = []
        cursor = 0
        for mission, target_terrain in PLATOON_STRATA:
            for ratio in platoon_case_ratios(mission, target_terrain, baseline_screen):
                selected = None
                while cursor < 1024:
                    case = build_platoon_case(
                        units, pools, seed=split_seed, partition=split, index=cursor, ratio=ratio,
                        gap=(640, 1024), min_units=2, max_units=32, energy_per_metal=60,
                        tolerance=.15, differential_terrain=True,
                    )
                    cursor += 1
                    if case["geometry"]["terrain"] == target_terrain and 0 < case["scenario"]["max_ticks"] <= 7800:
                        selected = case
                        break
                require(selected is not None, f"could not generate {mission}/{target_terrain} ratio={ratio} for {split}")
                cfg = selected["scenario"]
                if mission == "raid":
                    # The assault-only mask supplies opposing pressure for Defend;
                    # Raid needs its full action space on the pipeline's focal side.
                    apply_raid_perspective(cfg)
                label = f"{split}-{len(rows):02d}"
                cfg.update(map_path=label + "-map.json", catalog_path="catalog.json")
                path = directory / (label + ".json")
                write(directory / cfg["map_path"], selected["terrain"])
                write(path, cfg)
                rows.append({"scenario": pin(path), "map": pin(directory / cfg["map_path"]),
                             "seed": cfg["seed"], "mission": mission, "terrain": target_terrain,
                             "target_attacker_defender_ratio": ratio, "max_ticks": cfg["max_ticks"]})
        expected = PLATOON_SPLIT_CASES * (2 if baseline_screen else 1)
        require(len(rows) == expected, f"could not generate all mission/terrain strata for {split}")
    actor_path = directory / "actor.json"
    fit = calibration.run(START_ACTOR, out_actor=actor_path, json_out=directory / "calibration.json")
    require(fit["candidate"] is not None, "initial actor calibration failed")
    config = directory / "trainer.json"
    write(config, {"algorithm": "ppo", "train": [r["scenario"]["path"] for r in panels["train"]],
                   "development": [r["scenario"]["path"] for r in panels["development"]],
                   "seed": seed + 300, "side": 0, "iterations": 1, "epochs": 1, "batch_size": 128,
                   "hidden": read(actor_path)["hidden"], "initial_policy": str(actor_path),
                   "diagnostics": True, "scripted_baselines": False, "reward_profile": "resource_value_v3", "research_only": True})
    seeds = [row["seed"] for rows in panels.values() for row in rows]
    require(len(seeds) == len(set(seeds)), "platoon train/development seeds overlap")
    exe = binary("ach-train")
    init = directory / "initial"
    initialize = directory / "initialize.json"
    write(initialize, {"schema_version": 1, "operation": "initialize", "config": str(config)})
    owned_call([verify(exe), "--pipeline-job", initialize, "--out", init], directory,
               attempt="initialize", seconds=30, cap=512 * MIB)
    return {"exe": exe, "initial": pin(init / "checkpoint.json"), "initial_actor": pin(init / "actor.json"),
            "actor": pin(actor_path), "catalog": pin(directory / "catalog.json"),
            "config": pin(config), "panels": panels, "max_native_calls": PLATOON_MAX_NATIVE_CALLS,
            **({"baseline_screen": True} if baseline_screen else {})}


def mean_raid_progress(results):
    """Use the same per-episode units as the trainer's raid_progress_reward."""
    progress = []
    for result in results:
        outcome = result["outcome"]
        damage = 0.0
        if result["requested_mission"] == outcome["mission"] == "raid":
            damage = outcome["raid_target_damage_fraction"] or 0.0
            require(math.isfinite(damage), "invalid observed Raid target damage")
        progress.append(20 * min(1.0, max(0.0, damage)))
    return fmean(progress)


def run_platoon(directory, inputs, budget, seed):
    exe = verify(inputs["exe"])
    verify(inputs["actor"])
    verify(inputs["catalog"])
    verify(inputs["config"])
    snapshot = verify(inputs["initial"])
    initial = verify(inputs["initial_actor"])
    initial_state = read(snapshot)["state"]
    profile = initial_state["config"]["reward_profile"]
    train, dev = (inputs["panels"][name] for name in ("train", "development"))
    baseline_screen = inputs.get("baseline_screen", False)
    expected = PLATOON_SPLIT_CASES * (2 if baseline_screen else 1)
    require(len(train) == len(dev) == expected and inputs["max_native_calls"] == PLATOON_MAX_NATIVE_CALLS,
            "platoon call budget mismatch")

    def job(name, operation, row=None, **fields):
        case = directory / name
        case.mkdir()
        spec = case / "job.json"
        if row is not None:
            require(len(budget) < inputs["max_native_calls"] and 0 < row["max_ticks"] <= 7800,
                    "platoon native call outside the registered envelope")
            fields.update(scenario=str(verify(row["scenario"])), seed=row["seed"])
            verify(row["map"])
        write(spec, {"schema_version": 1, "operation": operation, **fields})
        verify(inputs["exe"])
        if row is not None:
            write(case / "precharge.json", {"ordinal": len(budget) + 1, "job": pin(spec), "no_retry": True})
            budget.append(1)
        owned_call([exe, "--pipeline-job", spec, "--out", case / "out"], case)
        result = read(case / "out" / "result.json")
        if row is not None:
            consumed = {p["role"]: p["sha256"] for p in result["bundle_inputs"]}
            require(result["seed"] == row["seed"] and 0 < result["native_ticks"] <= row["max_ticks"]
                    and consumed["pipeline_scenario"] == row["scenario"]["sha256"]
                    and consumed["pipeline_map"] == row["map"]["sha256"]
                    and consumed["pipeline_catalog"] == inputs["catalog"]["sha256"],
                    "wrong platoon scenario or consumed assets")
        return result

    def evaluate(label, rows, actor):
        fingerprint = sha(actor)
        results = []
        for i, row in enumerate(rows):
            result = job(f"{label}-{i:02d}", "evaluate", row, policy=str(actor), side=0, reward_profile=profile)
            require(result["policy_sha256"] == fingerprint and result["requested_mission"] == row["mission"]
                    and result["reward_profile"] == profile and result["outcome_valid"]
                    and result["resource_valid"], "platoon evaluation failed validation")
            results.append(result)
        return results

    def panel(rows, results):
        return [{"mission": row["mission"], "terrain": row["terrain"], "initial_success": r["success"],
                 "losses": r["outcome"]["losses"], "target_damage": r["outcome"][
                     "raid_target_damage_fraction" if row["mission"] == "raid" else "protected_target_health_deficit"]}
                for row, r in zip(rows, results, strict=True)]

    initial_train = evaluate("train-before", train, initial)
    initial_dev = evaluate("dev-before", dev, initial)
    panels = {"train": panel(train, initial_train), "development": panel(dev, initial_dev)}
    composition = audit_panels(panels)
    if baseline_screen:
        return {"status": "baseline_screen_complete", "ready_to_scale": False,
                "baseline_passed": composition["passed"], "audit": composition, "updates": 0}
    if not composition["passed"]:
        return {"status": "baseline_panel_failed", "ready_to_scale": False, "audit": composition, "updates": 0}
    rollouts, experience = [], []
    for i, row in enumerate(train):
        name = f"rollout-{i:02d}"
        rollouts.append(job(name, "rollout", row, snapshot=str(snapshot),
                            sampler_seed=seed + 400 + i, job_id=name))
        experience.append(str(directory / name / "out/experience.json"))
    update = job("update", "update", snapshot=str(snapshot), experiences=experience)
    updated = directory / "update/out"
    checkpoint = read(updated / "checkpoint.json")
    require(update["model_version"] == 1 and update["accepted_episodes"] == len(train)
            and update["snapshot_sha256"] == checkpoint["parent_snapshot_sha256"] == inputs["initial"]["sha256"]
            and update["actor_sha256"] == sha(updated / "actor.json")
            and update["checkpoint_sha256"] == sha(updated / "checkpoint.json"), "first-update lineage mismatch")
    write(directory / "committed-update.json", {"result": pin(updated / "result.json"),
                                                "checkpoint": pin(updated / "checkpoint.json")})
    after = evaluate("dev-after", dev, updated / "actor.json")
    state = initial_state
    state.update(best_development_score=fmean(r["score"] for r in initial_dev),
                 best_development_success_rate=fmean(r["success"] for r in initial_dev),
                 development_reward_components={"raid_progress": mean_raid_progress(initial_dev)})
    history = {**update, "development_score": fmean(r["score"] for r in after),
               "development_success_rate": fmean(r["success"] for r in after),
               "development_reward_components": {"raid_progress": mean_raid_progress(after)},
               "train_rollout_score_before_update": fmean(r["reward"] for r in rollouts)}
    audit = audit_lane(state, checkpoint["state"], history, panels)
    return {"status": "first_update_measured" if audit["ready"] else "first_update_gate_failed",
            "ready_to_scale": audit["ready"], "audit": audit, "updates": 1}


def opening_coverage(rows):
    options = [sum(row["mask"][1:]) for row in rows]
    decisions = len(options)
    timing = sum(n > 0 for n in options)
    multiclass = sum(n >= 2 for n in options)
    forced = decisions - timing
    return {"decisions": decisions, "timing_opportunities": timing, "multiclass_opportunities": multiclass,
            "forced_defer": forced, "passed": decisions >= 20 and timing >= 6 and multiclass >= 3
            and forced <= .85 * decisions}


def main(argv=None):
    from next_training_opening import prepare_opening, run_opening
    from opening_timing.contract import check, verify_review
    parser = argparse.ArgumentParser(
        description=__doc__,
        epilog="Keep --out, --seed and --opening-updates the same for prepare and run. "
               "The prepared opening/inputs.json contains the review fields. "
               "Each native run needs a fresh execution directory.",
    )
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--prepare", action="store_true")
    mode.add_argument("--run", action="store_true")
    parser.add_argument("--out", type=Path, default=REVIEW / "next-training-pilot-ready-v4")
    parser.add_argument("--lane", choices=("all", *LANES), default="all")
    parser.add_argument("--seed", type=int, default=2718192026)
    parser.add_argument("--opening-updates", type=int, choices=(1, 2, 3), default=1)
    parser.add_argument("--opening-review", type=Path, help="Review receipt for the exact prepared opening contract")
    parser.add_argument("--platoon-baseline-screen", action="store_true",
                        help="Evaluate the initial actor on larger panels without training. Requires --lane platoon.")
    args = parser.parse_args(argv)
    if args.platoon_baseline_screen and args.lane != "platoon":
        parser.error("--platoon-baseline-screen requires --lane platoon")
    require(0 < args.seed < 2**53 - 1000, "seed must be positive and smaller than 2**53 - 1000")
    root = args.out.resolve()
    lanes = LANES if args.lane == "all" else (args.lane,)
    if args.run and "opening" in lanes and args.opening_review is None:
        parser.error("--opening-review is required when running the opening lane. See opening/inputs.json in the prepared package.")
    summary = lane_plan(args.seed, lanes, args.opening_updates, args.platoon_baseline_screen)
    summary.update(output=str(root), native_launched=False)
    if not (args.prepare or args.run):
        print(json.dumps(summary, indent=2))
        return 0
    if args.run:
        prepared = {lane: read(root / lane / "inputs.json") for lane in lanes}
        for lane, record in prepared.items():
            require(record["seed"] == args.seed
                    and record["inputs"]["max_native_calls"] == summary["lanes"][lane]["max_native_calls"],
                    "run arguments differ from a prepared seed or budget")
            if lane == "platoon":
                require(record["inputs"].get("baseline_screen", False) == args.platoon_baseline_screen,
                        "run must match the prepared platoon screen mode")
        if "opening" in prepared:
            opening = prepared["opening"]["inputs"]
            check(root / "opening/campaign", opening["contract"]["sha256"])
            verify_review(args.opening_review, opening["contract"]["sha256"], opening["review_fields"]["study"])
    else:
        root.mkdir(parents=True, exist_ok=True)
    for lane in lanes:
        directory = root / lane
        item = summary["lanes"][lane]
        try:
            if args.prepare:
                directory.mkdir()
                if lane == "opening":
                    inputs = prepare_opening(directory, args.seed, args.opening_updates)
                elif lane == "route":
                    inputs = prepare_route(directory, args.seed)
                else:
                    inputs = prepare_platoon(directory, args.seed, args.platoon_baseline_screen)
                write(directory / "inputs.json", {"seed": args.seed, "inputs": inputs})
                item.update(status="prepared", inputs=pin(directory / "inputs.json"))
            else:
                inputs = prepared[lane]["inputs"]
                print(f"Running {lane} pilot with a cap of {item['max_native_calls']} episodes.", file=sys.stderr)
                if lane == "opening":
                    outcome = run_opening(directory, inputs, args.opening_review)
                else:
                    execution = directory / "execution"
                    execution.mkdir()
                    budget = []
                    try:
                        if lane == "route":
                            outcome = run_route(execution, inputs, budget)
                        else:
                            outcome = run_platoon(execution, inputs, budget, args.seed)
                    finally:
                        write(execution / "accounting.json", {"charged_native_calls": len(budget),
                                                               "maximum": item["max_native_calls"]})
                    outcome["charged_native_calls"] = len(budget)
                    write(execution / "result.json", outcome)
                item.update(status=outcome["status"], result=outcome)
        except EXPECTED_ERRORS as error:
            item.update(status="blocked", error=str(error))
    summary.pop("native_launched", None)
    print(json.dumps(summary, indent=2, allow_nan=False))
    return int(any(lane["status"] in {"blocked", "baseline_panel_failed", "first_update_gate_failed",
                                      "opening_gate_stopped", "route_choice_inconclusive"}
                   for lane in summary["lanes"].values()))


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except EXPECTED_ERRORS as error:
        raise SystemExit(str(error))
