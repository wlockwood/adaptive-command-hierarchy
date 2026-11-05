#!/usr/bin/env python3
"""Finite, prospective plan for a TUNED SCRIPTED opening baseline sweep (not PPO, not learning).

python tools/opening_sweep_plan.py plan     --spec SPEC.json --out NEW_DIR
python tools/opening_sweep_plan.py verify   --plan NEW_DIR/sweep-plan.json --spec SPEC.json
python tools/opening_sweep_plan.py held-out --plan NEW_DIR/sweep-plan.json --spec SPEC.json --arm ARM --out NEW_DIR2

The plan varies a few existing AdaptiveEconomyConfig scalars (crates/ach-minibar/src/opening/economy.rs)
identically in every game state, under one frozen source/resource/layout/horizon/scoring contract. It is
a deterministic configuration search, kept as the control arm any learned arm must beat on held-out whole
layouts. This tool runs no simulator and no training, reads no outcome, and never ranks arms: it only
writes a bounded manifest (and an ACH-1140 paired-manifest skeleton) after every cap has been checked.
"""
from __future__ import annotations

import argparse
import hashlib
import importlib.util
import json
import math
import re
import sys
from pathlib import Path

SPEC_FORMAT = "opening-sweep-spec"
PLAN_FORMAT = "opening-sweep-plan"
SPLITS = ("training", "selection", "held_out")
STATEMENT = ("This is a tuned scripted policy: a finite deterministic search over global AdaptiveEconomyConfig "
             "scalars applied identically in every state. It has no policy network, log-probability, critic or "
             "sampling and is not PPO or learning. A learned arm is only a learning claim if it beats the best "
             "sweep arm on held-out whole layouts.")

# Mirrors AdaptiveEconomyConfig::default / validate (economy.rs:251-288); a test checks parity with the source.
SWEEPABLE = {  # field -> (kind, default, minimum, maximum, minimum_exclusive)
    "interval_ticks": ("int", 90, 1, 300, False),
    "max_expansions": ("int", 6, 0, 12, False),
    "max_defenses": ("int", 3, 0, 8, False),
    "max_power_topups": ("int", 4, 0, 8, False),
    "max_one_way_seconds": ("float", 45.0, 0.0, None, True),
    "min_productive_seconds": ("float", 35.0, 0.0, None, False),
    "target_metal_income": ("float", 12.0, 0.0, None, True),
    "energy_buffer_seconds": ("float", 15.0, 0.0, None, False),
}
FIXED_DEFAULTS = {
    "temporary_priority": True,
    "risk_priced_continuation": False,
    "observed_expansion_sites": False,
    "node_bound_extractor_sites": False,
    "resource_coupled_power": False,
    "streaming_construction_deadlines": False,
}
SAFETY_DEFAULTS = {"home_radius": 700.0, "escort_radius": 320.0, "min_escort_value": 70.0,
                   "lost_site_cooldown_ticks": 900, "require_forward_escort": True}

# Hard ceilings the spec's own caps may never exceed (root rules: <=4 parallel, 15 minute episode guard, no capture).
HARD = {"axes": 4, "values_per_axis": 6, "cross_product": 64, "episodes": 400, "parallel": 4,
        "episode_timeout_seconds": 900, "bytes": 1 << 30, "wall_seconds": 86400, "seeds_per_split": 8}
SELECTION_METRICS = ("recorded_score.total",)
FEASIBILITY_REQUIRED = ("jobs.rejected", "jobs.unresolved")

_comparison = None


class PlanError(ValueError):
    """A refusal. `code` is stable and machine-checkable."""

    def __init__(self, code, message):
        super().__init__(f"{code}: {message}")
        self.code = code


def _comparison_module():
    global _comparison
    if _comparison is None:
        path = Path(__file__).with_name("opening_comparison.py")
        spec = importlib.util.spec_from_file_location("opening_comparison", path)
        module = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(module)
        _comparison = module
    return _comparison


def _canonical(value):
    return json.dumps(value, sort_keys=True, separators=(",", ":"), allow_nan=False)


def _digest(value):
    return hashlib.sha256(_canonical(value).encode("utf-8")).hexdigest()


def _is_number(value):
    return isinstance(value, (int, float)) and not isinstance(value, bool) and math.isfinite(value)


def _read_json(path):
    data = Path(path).read_bytes()

    def refuse(token):
        raise PlanError("nonfinite_json", f"{path}: nonfinite value {token}")

    try:
        return json.loads(data.decode("utf-8-sig"), parse_constant=refuse), hashlib.sha256(data).hexdigest()
    except (UnicodeDecodeError, json.JSONDecodeError) as error:
        raise PlanError("malformed_json", f"{path}: {error}")


def _strict(obj, where, required, optional=()):
    if not isinstance(obj, dict):
        raise PlanError("malformed_spec", f"{where} must be an object")
    unknown = sorted(set(obj) - set(required) - set(optional))
    if unknown:
        raise PlanError("unknown_field", f"{where} has unknown field(s) {unknown}")
    missing = [key for key in required if key not in obj]
    if missing:
        raise PlanError("missing_field", f"{where} is missing {missing}")
    return obj


def _int(value, where, low, high):
    if type(value) is not int or not low <= value <= high:
        raise PlanError("invalid_value", f"{where} must be an integer within {low}..{high}, got {value!r}")
    return value


def _positive_number(value, where, allow_zero=False):
    if not _is_number(value) or value < 0 or (value == 0 and not allow_zero):
        raise PlanError("invalid_value", f"{where} must be a finite {'non-negative' if allow_zero else 'positive'} number")
    return value


# ------------------------------------------------------------------ config grid

def _canonical_value(field, value):
    kind, _, low, high, exclusive = SWEEPABLE[field]
    where = f"adaptive_economy.{field}"
    if not _is_number(value):
        raise PlanError("invalid_value", f"{where} must be a finite number, got {value!r}")
    if kind == "int":
        if type(value) is not int and float(value) != int(value):
            raise PlanError("invalid_value", f"{where} must be an integer, got {value!r}")
        value = int(value)
    else:
        value = float(value)
    if value < low or (exclusive and value == low) or (high is not None and value > high):
        raise PlanError("invalid_value", f"{where}={value!r} violates AdaptiveEconomyConfig::validate")
    return value


def resolve_economy(overrides):
    """Full resolved adaptive_economy dict (defaults filled, unknown fields refused)."""
    overrides = {} if overrides is None else overrides
    if not isinstance(overrides, dict):
        raise PlanError("malformed_spec", "baseline.adaptive_economy must be an object")
    known = set(SWEEPABLE) | set(FIXED_DEFAULTS) | {"safety"}
    unknown = sorted(set(overrides) - known)
    if unknown:
        raise PlanError("unknown_field", f"baseline.adaptive_economy has unknown AdaptiveEconomyConfig field(s) {unknown}")
    config = {field: spec[1] for field, spec in SWEEPABLE.items()}
    config.update(FIXED_DEFAULTS)
    config["safety"] = dict(SAFETY_DEFAULTS)
    for field, value in overrides.items():
        if field in SWEEPABLE:
            config[field] = _canonical_value(field, value)
        elif field == "safety":
            safety = overrides["safety"]
            if not isinstance(safety, dict) or set(safety) - set(SAFETY_DEFAULTS):
                raise PlanError("unknown_field", f"baseline safety has unknown field(s) {sorted(set(safety or {}) - set(SAFETY_DEFAULTS))}")
            for key, item in safety.items():
                if type(item) is not type(SAFETY_DEFAULTS[key]) and not (isinstance(SAFETY_DEFAULTS[key], float) and _is_number(item)):
                    raise PlanError("invalid_value", f"safety.{key} has the wrong type")
                config["safety"][key] = float(item) if isinstance(SAFETY_DEFAULTS[key], float) else item
        else:
            if type(value) is not bool:
                raise PlanError("invalid_value", f"adaptive_economy.{field} must be a boolean")
            config[field] = value
    return config


def _grid_axes(grid):
    if not isinstance(grid, dict) or not grid:
        raise PlanError("malformed_spec", "grid must be a non-empty object of field -> list of values")
    if len(grid) > HARD["axes"]:
        raise PlanError("grid_too_large", f"{len(grid)} axes exceed the hard limit {HARD['axes']}")
    axes = {}
    for field in sorted(grid):
        if field not in SWEEPABLE:
            others = set(FIXED_DEFAULTS) | {"safety"}
            hint = "not sweepable in this plan" if field in others else "unknown AdaptiveEconomyConfig field"
            raise PlanError("unknown_field" if field not in others else "not_sweepable", f"grid axis {field!r}: {hint}")
        values = grid[field]
        if not isinstance(values, list) or not values:
            raise PlanError("malformed_spec", f"grid.{field} must be a non-empty list")
        if len(values) > HARD["values_per_axis"]:
            raise PlanError("grid_too_large", f"grid.{field} has {len(values)} values; hard limit {HARD['values_per_axis']}")
        axes[field] = sorted({_canonical_value(field, value) for value in values}), len(values)
    return axes


def _arms(baseline, axes, max_cross_product, max_arms):
    declared = 1
    for _, count in axes.values():
        declared *= count
    ceiling = min(max_cross_product, HARD["cross_product"])
    if declared > ceiling:
        raise PlanError("grid_too_large", f"declared cross product {declared} exceeds cap {ceiling}")
    fields = list(axes)
    combos = [{}]
    for field in fields:
        combos = [{**combo, field: value} for combo in combos for value in axes[field][0]]
    base_hash = _digest(baseline)
    arms, seen = [{"arm_id": "baseline", "role": "baseline", "overrides": {}, "config": baseline, "config_hash": base_hash}], {base_hash: "baseline"}
    merged = []
    for combo in combos:
        config = {**baseline, **combo}
        digest = _digest(config)
        if digest in seen:
            merged.append({"overrides": combo, "merged_into": seen[digest]})
            continue
        arm_id = f"arm-{digest[:10]}"
        seen[digest] = arm_id
        arms.append({"arm_id": arm_id, "role": "grid", "overrides": combo, "config": config, "config_hash": digest})
    if len(arms) > max_arms:
        raise PlanError("too_many_arms", f"{len(arms)} distinct arms (including baseline) exceed max_arms {max_arms}")
    return arms, merged, declared


# ---------------------------------------------------------------------- layouts

# Adapter for the whole-layout split manifest (ACH-1147). Only this table and _normalize_layouts know its spelling.
_ALIASES = {"id": ("id", "layout_id"), "split": ("split",), "family_id": ("family_id", "layout_family_id"),
            "content_hash": ("content_hash", "content_sha256"), "reversal_of": ("reversal_of", "reciprocal_id", "reciprocal_orientation_id")}
_SPLIT_NAMES = {"train": "training", "training": "training", "selection": "selection", "held_out": "held_out", "heldout": "held_out"}


def _pick(entry, name):
    for alias in _ALIASES[name]:
        if alias in entry:
            return entry[alias]
    return None


def _normalize_layouts(raw):
    if not isinstance(raw, dict) or not isinstance(raw.get("layouts"), list) or not raw["layouts"]:
        raise PlanError("malformed_layouts", "layout manifest must be an object with a non-empty layouts list")
    layouts = {}
    for entry in raw["layouts"]:
        if not isinstance(entry, dict):
            raise PlanError("malformed_layouts", "each layout must be an object")
        item = {name: _pick(entry, name) for name in _ALIASES}
        for name in ("id", "family_id", "content_hash"):
            if not isinstance(item[name], str) or not item[name]:
                raise PlanError("malformed_layouts", f"layout {item['id']!r} needs a string {name}")
        item["split"] = _SPLIT_NAMES.get(item["split"])
        if item["split"] is None:
            raise PlanError("malformed_layouts", f"layout {item['id']} split must be one of {SPLITS}")
        if item["reversal_of"] is not None and not isinstance(item["reversal_of"], str):
            raise PlanError("malformed_layouts", f"layout {item['id']} reversal_of must be a layout id")
        if item["id"] in layouts:
            raise PlanError("malformed_layouts", f"duplicate layout id {item['id']}")
        layouts[item["id"]] = item
    return layouts


def check_layouts(layouts):
    """Whole-layout leakage and reversal-twin rules. Seeds are never a split."""
    by_family, by_content = {}, {}
    for item in layouts.values():
        by_family.setdefault(item["family_id"], set()).add(item["split"])
        by_content.setdefault(item["content_hash"], set()).add(item["split"])
    for label, groups in (("family", by_family), ("content", by_content)):
        for key, splits in sorted(groups.items()):
            if len(splits) > 1:
                raise PlanError("split_leakage", f"layout {label} {key} appears in splits {sorted(splits)}; splits must separate whole layouts")
    twins = {}
    for item in layouts.values():
        other = item["reversal_of"]
        if other is None:
            continue
        if other not in layouts or other == item["id"]:
            raise PlanError("reversal_invalid", f"layout {item['id']} reversal_of {other!r} must name another declared layout")
        if layouts[other]["reversal_of"] not in (None, item["id"]):
            raise PlanError("reversal_invalid", f"reversal chain through {item['id']} and {other}")
        if layouts[other]["split"] != item["split"]:
            raise PlanError("split_leakage", f"reversal twin {item['id']} ({item['split']}) and {other} ({layouts[other]['split']}) are in different splits")
        if layouts[other]["family_id"] != item["family_id"]:
            raise PlanError("reversal_invalid", f"reversal twins {item['id']} and {other} differ in family")
        twins[item["id"]] = twins[other] = True
    return twins


# ------------------------------------------------------------------------- spec

def _parse_spec(raw):
    _strict(raw, "spec", ("format", "schema_version", "id", "declaration", "registered", "baseline", "grid", "inputs",
                          "evaluation", "budget"))
    if raw["format"] != SPEC_FORMAT or raw["schema_version"] != 1 or type(raw["schema_version"]) is not int:
        raise PlanError("malformed_spec", f"spec must be format {SPEC_FORMAT!r} schema_version 1")
    if not isinstance(raw["id"], str) or not re.fullmatch(r"[A-Za-z0-9._-]{1,64}", raw["id"]):
        raise PlanError("malformed_spec", "id must be 1-64 characters of [A-Za-z0-9._-]")
    declaration = _strict(raw["declaration"], "declaration", ("policy_kind", "learning_claim"))
    if declaration != {"policy_kind": "tuned_scripted_baseline", "learning_claim": False}:
        raise PlanError("declaration_required", 'declaration must be {"policy_kind": "tuned_scripted_baseline", "learning_claim": false}')
    registered = _strict(raw["registered"], "registered", ("horizon_tick", "catalog_identity"),
                         ("reward_contract", "source_identities", "starting_resources"))
    _int(registered["horizon_tick"], "registered.horizon_tick", 1, 9000)
    if not isinstance(registered["catalog_identity"], str) or not registered["catalog_identity"]:
        raise PlanError("invalid_value", "registered.catalog_identity must be a non-empty string")
    for key in ("source_identities", "starting_resources"):
        if key in registered and (not isinstance(registered[key], dict) or not registered[key]):
            raise PlanError("invalid_value", f"registered.{key} must be a non-empty object when present")
    _parse_reward_contract(registered.get("reward_contract"))
    _strict(raw["baseline"], "baseline", (), ("adaptive_economy",))
    inputs = _strict(raw["inputs"], "inputs", ("layout_manifest", "layout_manifest_sha256"))
    if not isinstance(inputs["layout_manifest"], str) or not re.fullmatch(r"[0-9a-f]{64}", str(inputs["layout_manifest_sha256"])):
        raise PlanError("invalid_value", "inputs need a layout_manifest path and a 64-hex layout_manifest_sha256")
    evaluation = _strict(raw["evaluation"], "evaluation", ("search_splits", "seeds", "capture_replay"))
    if evaluation["capture_replay"] is not False:
        raise PlanError("capture_forbidden", "evaluation.capture_replay must be false; a captured episode is about 70 MB")
    search = evaluation["search_splits"]
    if not isinstance(search, list) or "selection" not in search or len(set(search)) != len(search):
        raise PlanError("invalid_value", "evaluation.search_splits must list unique splits and include selection")
    if "held_out" in search:
        raise PlanError("held_out_in_search", "held_out layouts may be evaluated only by the one-shot held-out stage")
    if set(search) - {"training", "selection"}:
        raise PlanError("invalid_value", "evaluation.search_splits may contain training and selection only")
    seeds = _strict(evaluation["seeds"], "evaluation.seeds", SPLITS[1:], ("training",))
    for split, items in seeds.items():
        if not isinstance(items, list) or not items or len(set(items)) != len(items) or len(items) > HARD["seeds_per_split"]:
            raise PlanError("invalid_value", f"seeds.{split} must be 1..{HARD['seeds_per_split']} unique integers")
        for seed in items:
            _int(seed, f"seeds.{split}", 0, 2 ** 53)
    if "training" in search and "training" not in seeds:
        raise PlanError("missing_field", "evaluation.seeds.training is required when training is a search split")
    budget = _strict(raw["budget"], "budget", ("max_arms", "max_cross_product", "max_episodes", "max_bytes", "max_wall_seconds",
                                               "max_parallel", "episode_timeout_seconds", "estimated_bytes_per_episode",
                                               "estimated_seconds_per_episode"))
    _int(budget["max_arms"], "budget.max_arms", 2, HARD["cross_product"] + 1)
    _int(budget["max_cross_product"], "budget.max_cross_product", 1, HARD["cross_product"])
    _int(budget["max_episodes"], "budget.max_episodes", 1, HARD["episodes"])
    _int(budget["max_bytes"], "budget.max_bytes", 1, HARD["bytes"])
    _int(budget["max_wall_seconds"], "budget.max_wall_seconds", 1, HARD["wall_seconds"])
    _int(budget["max_parallel"], "budget.max_parallel", 1, HARD["parallel"])
    _int(budget["episode_timeout_seconds"], "budget.episode_timeout_seconds", 1, HARD["episode_timeout_seconds"])
    _int(budget["estimated_bytes_per_episode"], "budget.estimated_bytes_per_episode", 1, HARD["bytes"])
    _positive_number(budget["estimated_seconds_per_episode"], "budget.estimated_seconds_per_episode")
    if budget["estimated_seconds_per_episode"] > budget["episode_timeout_seconds"]:
        raise PlanError("invalid_value", "estimated_seconds_per_episode exceeds episode_timeout_seconds")
    return raw


def _parse_reward_contract(contract):
    if contract is None:
        raise PlanError("reward_contract_missing", "registered.reward_contract is required")
    _strict(contract, "reward_contract", ("temporal_scoring", "selection"))
    scoring = _strict(contract["temporal_scoring"], "reward_contract.temporal_scoring", ("normalizers", "weights"))
    channels = ("usable_metal", "usable_energy", "combat_dps", "combat_hp")
    for name, allow_zero in (("normalizers", False), ("weights", True)):
        block = _strict(scoring[name], f"temporal_scoring.{name}", channels)
        for channel in channels:
            _positive_number(block[channel], f"temporal_scoring.{name}.{channel}", allow_zero)
    selection = _strict(contract["selection"], "reward_contract.selection",
                        ("metric", "aggregate", "min_improvement", "feasibility", "tie_break"))
    allowed = set(_comparison_module().HEADLINE)
    if selection["metric"] not in SELECTION_METRICS:
        raise PlanError("invalid_value", f"selection.metric must be one of {SELECTION_METRICS}")
    if selection["aggregate"] != "mean_delta_over_selection_pair_sides" or selection["tie_break"] != "baseline":
        raise PlanError("invalid_value", "selection aggregate must be mean_delta_over_selection_pair_sides and tie_break baseline")
    _positive_number(selection["min_improvement"], "selection.min_improvement", True)
    feasibility = selection["feasibility"]
    if not isinstance(feasibility, dict) or any(key not in feasibility for key in FEASIBILITY_REQUIRED):
        raise PlanError("reward_contract_missing", f"selection.feasibility must bound {FEASIBILITY_REQUIRED}")
    for key, limit in feasibility.items():
        if key not in allowed:
            raise PlanError("unknown_field", f"selection.feasibility metric {key!r} is not a comparison headline metric")
        if not _is_number(limit) or limit < 0:
            raise PlanError("invalid_value", f"selection.feasibility.{key} must be a non-negative tolerance")


# ------------------------------------------------------------------------- plan

def _episode_id(stage, arm, layout, seed):
    return f"{stage}__{arm}__{layout}__s{seed}"


def _pair_manifest(spec, layouts, arms, stage, split_names, seeds, description):
    chosen = {name: item for name, item in layouts.items() if item["split"] in split_names}
    pairs = []
    for arm in arms:
        if arm["role"] == "baseline":
            continue
        for name in sorted(chosen):
            for seed in seeds[chosen[name]["split"]]:
                pairs.append({"id": f"{stage}__{arm['arm_id']}__{name}__s{seed}", "layout": name,
                              "baseline": {"run": "runs/" + _episode_id(stage, "baseline", name, seed)},
                              "candidate": {"run": "runs/" + _episode_id(stage, arm["arm_id"], name, seed)}})
    registered = {"horizon_tick": spec["registered"]["horizon_tick"], "catalog_identity": spec["registered"]["catalog_identity"],
                  "temporal_scoring": spec["registered"]["reward_contract"]["temporal_scoring"]}
    for key in ("starting_resources", "source_identities"):
        if key in spec["registered"]:
            registered[key] = spec["registered"][key]
    return {"format": _comparison_module().FORMAT, "schema_version": 1, "id": f"{spec['id']}-{stage}", "description": description,
            "registered": registered,
            "intentional_differences": [f"resolved_config.adaptive_economy.{field}" for field in sorted(spec["grid"])],
            "layouts": [{"id": name, "split": chosen[name]["split"],
                         **({"reversal_of": chosen[name]["reversal_of"]} if chosen[name]["reversal_of"] else {})}
                        for name in sorted(chosen)],
            "pairs": pairs}


def _budget(spec, selection_episodes, held_out_episodes):
    budget = spec["budget"]
    total = selection_episodes + held_out_episodes
    waves = -(-total // budget["max_parallel"])
    anticipated = {"episodes": {"selection": selection_episodes, "held_out_reserved": held_out_episodes, "total": total},
                   "bytes": total * budget["estimated_bytes_per_episode"],
                   "wall_seconds_conservative": waves * budget["episode_timeout_seconds"],
                   "wall_seconds_expected": waves * budget["estimated_seconds_per_episode"]}
    for name, used, cap in (("episodes", total, budget["max_episodes"]), ("bytes", anticipated["bytes"], budget["max_bytes"]),
                            ("wall_seconds", anticipated["wall_seconds_conservative"], budget["max_wall_seconds"])):
        if used > cap:
            raise PlanError("budget_exceeded", f"anticipated {name} {used} exceed cap {cap}")
    return anticipated


def _load(spec_path):
    spec_path = Path(spec_path).resolve()
    raw, spec_sha = _read_json(spec_path)
    spec = _parse_spec(raw)
    layout_path = (spec_path.parent / spec["inputs"]["layout_manifest"]).resolve()
    try:
        layout_raw, layout_sha = _read_json(layout_path)
    except OSError as error:
        raise PlanError("unreadable_input", f"{layout_path}: {error}")
    if layout_sha != spec["inputs"]["layout_manifest_sha256"]:
        raise PlanError("input_hash_mismatch", f"layout manifest sha256 {layout_sha} differs from the registered {spec['inputs']['layout_manifest_sha256']}")
    return spec, spec_sha, layout_sha, _normalize_layouts(layout_raw)


def build_plan(spec_path):
    spec, spec_sha, layout_sha, layouts = _load(spec_path)
    return _build(spec, spec_sha, layout_sha, layouts)[0]


def _build(spec, spec_sha, layout_sha, layouts):
    twins = check_layouts(layouts)
    search = spec["evaluation"]["search_splits"]
    seeds = spec["evaluation"]["seeds"]
    by_split = {split: sorted(n for n, item in layouts.items() if item["split"] == split) for split in SPLITS}
    for split in set(search) | {"held_out"}:
        if not by_split[split]:
            raise PlanError("split_empty", f"no {split} layouts in the layout manifest")
        missing = [n for n in by_split[split] if n not in twins]
        if missing:
            raise PlanError("reversal_twin_missing", f"{split} layouts {missing} have no side-reversed twin; both orientations are required")
    baseline = resolve_economy(spec["baseline"].get("adaptive_economy"))
    axes = _grid_axes(spec["grid"])
    budget = spec["budget"]
    arms, merged, declared = _arms(baseline, axes, budget["max_cross_product"], budget["max_arms"])
    selection_layouts = [n for split in SPLITS if split in search for n in by_split[split]]
    selection_episodes = sum(len(arms) * len(by_split[split]) * len(seeds[split]) for split in search)
    held_out_episodes = 2 * len(by_split["held_out"]) * len(seeds["held_out"])
    anticipated = _budget(spec, selection_episodes, held_out_episodes)  # every cap is checked before anything is written
    episodes = [{"episode_id": _episode_id("selection", arm["arm_id"], name, seed), "arm_id": arm["arm_id"], "layout": name,
                 "split": layouts[name]["split"], "seed": seed, "config_hash": arm["config_hash"],
                 "use": "choice" if layouts[name]["split"] == "selection" else "diagnostic_only"}
                for arm in arms for name in selection_layouts for seed in seeds[layouts[name]["split"]]]
    registered = spec["registered"]
    plan = {
        "schema_version": 1, "format": PLAN_FORMAT, "spec_id": spec["id"], "status": "proposal_unapproved",
        "statement": STATEMENT, "declaration": spec["declaration"],
        "native_calls_made": 0, "requires_root_budget_ruling": True, "outcomes_read": False,
        "frozen": {"baseline_config_hash": arms[0]["config_hash"], "baseline_adaptive_economy": baseline,
                   "scoring_hash": _digest(registered["reward_contract"]["temporal_scoring"]),
                   "selection_rule_hash": _digest(registered["reward_contract"]["selection"]),
                   "catalog_identity": registered["catalog_identity"], "horizon_tick": registered["horizon_tick"],
                   "starting_resources": registered.get("starting_resources"), "source_identities": registered.get("source_identities"),
                   "reward_contract": registered["reward_contract"], "capture_replay": False},
        "inputs": {"spec_sha256": spec_sha, "layout_manifest_sha256": layout_sha,
                   "layout_split_hash": _digest(sorted(layouts.values(), key=lambda item: item["id"]))},
        "layouts": {split: by_split[split] for split in SPLITS},
        "seeds": {split: seeds[split] for split in seeds},
        "grid": {"axes": {field: {"values": values, "declared_values": count} for field, (values, count) in axes.items()},
                 "declared_cross_product": declared, "distinct_arms_including_baseline": len(arms),
                 "merged_duplicates": merged},
        "arms": [{key: arm[key] for key in ("arm_id", "role", "overrides", "config_hash")} for arm in arms],
        "anticipated": anticipated, "caps": {key: budget[key] for key in sorted(budget)} | {"hard_ceilings": HARD},
        "stages": {
            "selection": {"splits": search, "episode_count": selection_episodes, "episodes": episodes,
                          "paired_manifest": "paired-manifest.selection.json",
                          "rule": "choice uses selection-split pairs only; training pairs are diagnostic and never decide"},
            "held_out": {"status": "locked_until_selection", "finalist_arm": None, "episode_count_reserved": held_out_episodes,
                         "layouts": by_split["held_out"], "seeds": seeds["held_out"],
                         "rule": "baseline and exactly one finalist, evaluated once; no held-out layout appears in the selection stage"}},
        "notes": ["Selection rule, scoring contract and baseline are frozen by hash; changing any of them requires a new spec and a new plan.",
                  "Both sides of a runner episode currently share one OpeningConfig, so an arm's economy applies to both sides unless the host later binds it per side.",
                  "No scalar ranking, held-out metric or reward fitting is performed here; the ACH-1140 comparison reports the vector."],
    }
    plan["plan_id"] = _digest(plan)
    manifest = _pair_manifest(spec, layouts, arms, "selection", search, seeds,
                              "Selection-stage skeleton for tools/opening_comparison.py; run directories do not exist yet.")
    return plan, manifest, arms, layouts


def write_plan(spec_path, out_dir):
    out = Path(out_dir)
    if out.exists():
        raise PlanError("output_exists", f"{out} already exists; sweep outputs are immutable")
    spec, spec_sha, layout_sha, layouts = _load(spec_path)
    plan, manifest, _, _ = _build(spec, spec_sha, layout_sha, layouts)
    texts = {"sweep-plan.json": _dump(plan), "paired-manifest.selection.json": _dump(manifest)}
    out.mkdir(parents=True, exist_ok=False)
    for name, text in texts.items():
        with open(out / name, "x", encoding="utf-8", newline="\n") as handle:
            handle.write(text)
    return plan


def _dump(value):
    return json.dumps(value, indent=2, sort_keys=True, allow_nan=False) + "\n"


def verify_plan(plan_path, spec_path):
    """Refuse unless the stored plan is exactly what the unchanged registered inputs regenerate."""
    stored, _ = _read_json(plan_path)
    fresh = build_plan(spec_path)  # raises input_hash_mismatch if the layout manifest changed
    if stored != fresh:
        raise PlanError("plan_stale", "stored plan differs from the plan regenerated from the registered inputs")
    return fresh


def held_out_manifest(plan, spec_path, arm_id):
    """Paired manifest for the one-shot held-out stage: baseline versus a finalist chosen by the registered rule."""
    spec, spec_sha, layout_sha, layouts = _load(spec_path)
    fresh, _, arms, layouts = _build(spec, spec_sha, layout_sha, layouts)
    if plan != fresh:
        raise PlanError("plan_stale", "plan does not match the registered inputs")
    chosen = [arm for arm in arms if arm["arm_id"] == arm_id]
    if not chosen or chosen[0]["role"] == "baseline":
        raise PlanError("unknown_arm", f"{arm_id!r} is not a non-baseline arm of this plan")
    pair_arms = [arms[0], chosen[0]]
    manifest = _pair_manifest(spec, layouts, pair_arms, "held_out", ("held_out",), spec["evaluation"]["seeds"],
                              "One-shot held-out stage; finalist " + arm_id)
    manifest["finalist_arm"] = {"arm_id": arm_id, "config_hash": chosen[0]["config_hash"], "overrides": chosen[0]["overrides"]}
    manifest["plan_id"] = plan["plan_id"]
    return manifest


def write_held_out(plan_path, spec_path, arm_id, out_dir):
    plan_path, out = Path(plan_path), Path(out_dir)
    if out.exists():
        raise PlanError("output_exists", f"{out} already exists")
    plan, _ = _read_json(plan_path)
    manifest = held_out_manifest(plan, spec_path, arm_id)
    lock = {"plan_id": plan["plan_id"], "finalist_arm": arm_id}
    try:
        with open(plan_path.with_name("held-out-lock.json"), "x", encoding="utf-8", newline="\n") as handle:
            handle.write(_dump(lock))
    except FileExistsError:
        raise PlanError("held_out_already_used", "held-out stage was already finalized for this plan; it is evaluated once")
    out.mkdir(parents=True, exist_ok=False)
    with open(out / "paired-manifest.held_out.json", "x", encoding="utf-8", newline="\n") as handle:
        handle.write(_dump(manifest))
    return manifest


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = parser.add_subparsers(dest="command", required=True)
    plan = sub.add_parser("plan")
    plan.add_argument("--spec", required=True, type=Path)
    plan.add_argument("--out", required=True, type=Path)
    verify = sub.add_parser("verify")
    verify.add_argument("--plan", required=True, type=Path)
    verify.add_argument("--spec", required=True, type=Path)
    held = sub.add_parser("held-out")
    held.add_argument("--plan", required=True, type=Path)
    held.add_argument("--spec", required=True, type=Path)
    held.add_argument("--arm", required=True)
    held.add_argument("--out", required=True, type=Path)
    args = parser.parse_args(argv)
    try:
        if args.command == "plan":
            result = write_plan(args.spec, args.out)
            print(f"Wrote sweep plan {result['plan_id'][:12]} ({result['anticipated']['episodes']['total']} anticipated episodes) to {args.out}; "
                  "no simulator, training or native call was made.")
        elif args.command == "verify":
            result = verify_plan(args.plan, args.spec)
            print(f"Plan {result['plan_id'][:12]} matches its registered inputs.")
        else:
            write_held_out(args.plan, args.spec, args.arm, args.out)
            print(f"Wrote one-shot held-out manifest for {args.arm} to {args.out}.")
    except (PlanError, OSError) as error:
        print(f"opening sweep plan: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
