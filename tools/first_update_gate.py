#!/usr/bin/env python3
"""First-update behavioral gate and canonical logit/margin probes.

Extends the mechanical headroom check in ``overnight_fixed_training.headroom``
with behavioral non-regression, credit balance, and deterministic probe checks
that detect near-tied initial logits and Raid non-assault leakage.
"""
from __future__ import annotations

import argparse
import json
import math
from pathlib import Path
import sys
from typing import Any

TOOLS_DIR = Path(__file__).resolve().parent
if str(TOOLS_DIR) not in sys.path:
    sys.path.insert(0, str(TOOLS_DIR))

import overnight_fixed_training as oft

ACH_PLATOON_FEATURES_V3_NAMES: list[str] = [
    "mission_hold",
    "mission_withdraw",
    "mission_delay",
    "mission_defend",
    "mission_raid",
    "intent_preserve",
    "intent_raid",
    "intent_sacrifice",
    "own_combat_count_16",
    "current_contacts_16",
    "unknown_contact_fraction",
    "own_health_fraction",
    "own_min_range_512",
    "own_max_range_512",
    "known_enemy_max_range_512",
    "known_contact_fraction",
    "own_mean_speed_100",
    "known_enemy_mean_speed_100",
    "squads_8",
    "centroid_to_objective_map_fraction",
    "centroid_to_rally_map_fraction",
    "protected_asset_present",
    "protected_asset_health_fraction",
    "nearest_contact_to_asset_map_fraction",
    "remaining_deadline_fraction",
    "current_direct",
    "current_screen",
    "current_pincer",
    "current_regroup",
    "plan_age_300_ticks",
    "mean_squad_quality",
    "support_cohesion_fraction",
    "stage_approach",
    "stage_staging",
    "stage_commit",
    "stage_screen",
    "stage_engaged",
    "stage_assemble",
    "stage_assembled",
    "stage_withdraw",
    "stage_expired",
    "stage_age_300_ticks",
    "plan_dwell_remaining_60_ticks",
    "target_position_known",
    "target_current_los",
    "target_dx_map_fraction",
    "target_dz_map_fraction",
    "target_distance_map_fraction",
    "target_health_known",
    "target_health_fraction",
    "own_sight_known_fraction",
    "best_geometric_witness_slack_512",
    "own_geometric_witness_fraction",
    "own_in_contact_weapon_range_fraction",
    "arrival_eta_spread_60_seconds",
    "arrival_lag_fraction",
    "min_pair_surface_clearance_256",
    "close_pair_surface_fraction",
    "local_known_enemy_health_share",
    "local_known_enemy_dps_share",
    "own_short_range_fraction",
    "own_long_range_fraction",
    "remembered_contact_fraction",
    "nearest_current_contact_map_fraction",
    "own_combat_count_scale",
    "current_contacts_scale",
    "live_squads_scale",
    "own_combat_value_scale",
    "identified_enemy_combat_value_scale",
    "identified_enemy_combat_value_share",
    "own_combat_cost_known_fraction",
    "current_enemy_cost_known_fraction",
    "combat_value_share_known",
    "own_resource_metal_scale",
    "own_resource_energy_scale",
    "unknown_current_contacts_scale",
]


def forward_logits(actor: dict[str, Any], features: list[float]) -> list[float]:
    """Evaluate a DensePolicy JSON dict on a single feature vector."""
    input_names = actor.get("input_names") or []
    action_names = actor.get("action_names") or []
    hidden = int(actor.get("hidden", 0))
    params = actor.get("parameters") or []

    n_in = len(input_names) if input_names else len(features)
    if len(features) != n_in:
        raise ValueError(f"feature count mismatch: expected {n_in}, got {len(features)}")
    n_act = len(action_names)
    if n_act == 0:
        raise ValueError("actor has no action_names")

    if hidden > 0:
        expected = hidden * (1 + n_in) + n_act * (1 + hidden)
    else:
        expected = n_act * (1 + n_in)
    if len(params) != expected:
        raise ValueError(f"parameter count mismatch: expected {expected}, got {len(params)}")

    offset = 0
    hidden_vals: list[float] = []
    if hidden > 0:
        for _ in range(hidden):
            acc = float(params[offset])
            offset += 1
            for x in features:
                acc += float(params[offset]) * float(x)
                offset += 1
            hidden_vals.append(math.tanh(acc))
        sources = hidden_vals
    else:
        sources = [float(x) for x in features]

    logits: list[float] = []
    for _ in range(n_act):
        acc = float(params[offset])
        offset += 1
        for src in sources:
            acc += float(params[offset]) * src
            offset += 1
        logits.append(acc)
    return logits


def masked_probabilities(logits: list[float], mask: list[bool]) -> list[float]:
    """Compute softmax probabilities over enabled actions (0.0 for disabled)."""
    if len(logits) != len(mask) or not any(mask):
        raise ValueError("mask must match logits length and enable at least one action")
    enabled = [float(v) for v, m in zip(logits, mask) if m]
    max_l = max(enabled)
    exps = [math.exp(float(v) - max_l) if m else 0.0 for v, m in zip(logits, mask)]
    total = sum(exps)
    return [val / total for val in exps]


def greedy_action_index(logits: list[float], mask: list[bool]) -> int:
    """Return index of highest-logit enabled action (ties keep first)."""
    if len(logits) != len(mask) or not any(mask):
        raise ValueError("mask must match logits length and enable at least one action")
    best: int | None = None
    for idx, (logit, enabled) in enumerate(zip(logits, mask)):
        if enabled and (best is None or float(logit) > float(logits[best])):
            best = idx
    assert best is not None
    return best


def logit_margin(logits: list[float], mask: list[bool]) -> float:
    """Return top1 - top2 logit margin among enabled actions (0.0 if < 2 enabled)."""
    if len(logits) != len(mask):
        raise ValueError("mask length must match logits length")
    enabled = sorted((float(v) for v, m in zip(logits, mask) if m), reverse=True)
    if len(enabled) < 2:
        return 0.0
    return enabled[0] - enabled[1]


def _encode_probe(input_names: list[str], overrides: dict[str, float]) -> list[float]:
    return [float(overrides.get(name, 0.0)) for name in input_names]


def canonical_probes(input_names: list[str] | None = None) -> dict[str, dict[str, Any]]:
    """Build deterministic canonical Raid and Defend state probes."""
    names = list(input_names) if input_names is not None else list(ACH_PLATOON_FEATURES_V3_NAMES)
    specs: dict[str, dict[str, Any]] = {
        "raid_multi_squad": {
            "mission": "raid",
            "multi_squad": True,
            "values": {
                "mission_raid": 1.0,
                "intent_raid": 1.0,
                "own_combat_count_16": 0.75,
                "current_contacts_16": 0.25,
                "unknown_contact_fraction": 0.25,
                "own_health_fraction": 0.95,
                "own_min_range_512": 0.5,
                "own_max_range_512": 0.7,
                "known_enemy_max_range_512": 0.5,
                "known_contact_fraction": 0.75,
                "own_mean_speed_100": 0.6,
                "known_enemy_mean_speed_100": 0.45,
                "squads_8": 0.375,
                "centroid_to_objective_map_fraction": 0.45,
                "centroid_to_rally_map_fraction": 0.45,
                "remaining_deadline_fraction": 0.8,
                "current_direct": 1.0,
                "mean_squad_quality": 0.8,
                "support_cohesion_fraction": 0.85,
                "stage_approach": 1.0,
                "target_position_known": 1.0,
                "target_distance_map_fraction": 0.45,
                "target_health_known": 1.0,
                "target_health_fraction": 1.0,
                "own_sight_known_fraction": 0.8,
                "local_known_enemy_health_share": 0.4,
                "local_known_enemy_dps_share": 0.35,
                "own_short_range_fraction": 0.5,
                "nearest_current_contact_map_fraction": 0.35,
                "own_combat_count_scale": 0.5,
                "current_contacts_scale": 0.25,
                "live_squads_scale": 0.375,
                "identified_enemy_combat_value_share": 0.4,
                "combat_value_share_known": 1.0,
            },
        },
        "raid_single_squad": {
            "mission": "raid",
            "multi_squad": False,
            "values": {
                "mission_raid": 1.0,
                "intent_raid": 1.0,
                "own_combat_count_16": 0.25,
                "current_contacts_16": 0.2,
                "unknown_contact_fraction": 0.2,
                "own_health_fraction": 0.9,
                "own_min_range_512": 0.5,
                "own_max_range_512": 0.65,
                "known_enemy_max_range_512": 0.5,
                "known_contact_fraction": 0.8,
                "own_mean_speed_100": 0.55,
                "known_enemy_mean_speed_100": 0.45,
                "squads_8": 0.125,
                "centroid_to_objective_map_fraction": 0.5,
                "centroid_to_rally_map_fraction": 0.5,
                "remaining_deadline_fraction": 0.8,
                "current_direct": 1.0,
                "mean_squad_quality": 0.75,
                "support_cohesion_fraction": 1.0,
                "stage_approach": 1.0,
                "target_position_known": 1.0,
                "target_distance_map_fraction": 0.5,
                "target_health_known": 1.0,
                "target_health_fraction": 1.0,
                "own_sight_known_fraction": 0.85,
                "local_known_enemy_health_share": 0.45,
                "local_known_enemy_dps_share": 0.4,
                "own_short_range_fraction": 0.6,
                "nearest_current_contact_map_fraction": 0.4,
                "own_combat_count_scale": 0.2,
                "current_contacts_scale": 0.2,
                "live_squads_scale": 0.125,
                "identified_enemy_combat_value_share": 0.45,
                "combat_value_share_known": 1.0,
            },
        },
        "raid_weak_force": {
            "mission": "raid",
            "multi_squad": True,
            "values": {
                "mission_raid": 1.0,
                "intent_raid": 1.0,
                "own_combat_count_16": 0.375,
                "current_contacts_16": 0.5,
                "unknown_contact_fraction": 0.15,
                "own_health_fraction": 0.6,
                "own_min_range_512": 0.45,
                "own_max_range_512": 0.6,
                "known_enemy_max_range_512": 0.6,
                "known_contact_fraction": 0.85,
                "own_mean_speed_100": 0.5,
                "known_enemy_mean_speed_100": 0.5,
                "squads_8": 0.25,
                "centroid_to_objective_map_fraction": 0.6,
                "centroid_to_rally_map_fraction": 0.6,
                "remaining_deadline_fraction": 0.6,
                "current_direct": 1.0,
                "mean_squad_quality": 0.65,
                "support_cohesion_fraction": 0.75,
                "stage_approach": 1.0,
                "target_position_known": 1.0,
                "target_distance_map_fraction": 0.6,
                "target_health_known": 1.0,
                "target_health_fraction": 1.0,
                "own_sight_known_fraction": 0.75,
                "local_known_enemy_health_share": 0.7,
                "local_known_enemy_dps_share": 0.7,
                "own_short_range_fraction": 0.7,
                "nearest_current_contact_map_fraction": 0.3,
                "own_combat_count_scale": 0.3,
                "current_contacts_scale": 0.45,
                "live_squads_scale": 0.25,
                "identified_enemy_combat_value_share": 0.7,
                "combat_value_share_known": 1.0,
            },
        },
        "defend_multi_squad": {
            "mission": "defend",
            "multi_squad": True,
            "values": {
                "mission_defend": 1.0,
                "intent_preserve": 1.0,
                "own_combat_count_16": 0.75,
                "current_contacts_16": 0.3125,
                "unknown_contact_fraction": 0.2,
                "own_health_fraction": 0.95,
                "own_min_range_512": 0.5,
                "own_max_range_512": 0.75,
                "known_enemy_max_range_512": 0.55,
                "known_contact_fraction": 0.8,
                "own_mean_speed_100": 0.55,
                "known_enemy_mean_speed_100": 0.5,
                "squads_8": 0.375,
                "centroid_to_objective_map_fraction": 0.25,
                "centroid_to_rally_map_fraction": 0.2,
                "protected_asset_present": 1.0,
                "protected_asset_health_fraction": 1.0,
                "nearest_contact_to_asset_map_fraction": 0.35,
                "remaining_deadline_fraction": 0.85,
                "current_direct": 1.0,
                "mean_squad_quality": 0.85,
                "support_cohesion_fraction": 0.9,
                "stage_approach": 1.0,
                "own_sight_known_fraction": 0.85,
                "local_known_enemy_health_share": 0.4,
                "local_known_enemy_dps_share": 0.35,
                "nearest_current_contact_map_fraction": 0.3,
                "own_combat_count_scale": 0.5,
                "current_contacts_scale": 0.3,
                "live_squads_scale": 0.375,
                "identified_enemy_combat_value_share": 0.35,
                "combat_value_share_known": 1.0,
            },
        },
        "defend_single_squad": {
            "mission": "defend",
            "multi_squad": False,
            "values": {
                "mission_defend": 1.0,
                "intent_preserve": 1.0,
                "own_combat_count_16": 0.25,
                "current_contacts_16": 0.2,
                "unknown_contact_fraction": 0.2,
                "own_health_fraction": 0.9,
                "own_min_range_512": 0.5,
                "own_max_range_512": 0.65,
                "known_enemy_max_range_512": 0.5,
                "known_contact_fraction": 0.8,
                "own_mean_speed_100": 0.5,
                "known_enemy_mean_speed_100": 0.45,
                "squads_8": 0.125,
                "centroid_to_objective_map_fraction": 0.2,
                "centroid_to_rally_map_fraction": 0.2,
                "protected_asset_present": 1.0,
                "protected_asset_health_fraction": 1.0,
                "nearest_contact_to_asset_map_fraction": 0.4,
                "remaining_deadline_fraction": 0.8,
                "current_direct": 1.0,
                "mean_squad_quality": 0.8,
                "support_cohesion_fraction": 1.0,
                "stage_approach": 1.0,
                "own_sight_known_fraction": 0.85,
                "local_known_enemy_health_share": 0.45,
                "local_known_enemy_dps_share": 0.4,
                "nearest_current_contact_map_fraction": 0.35,
                "own_combat_count_scale": 0.2,
                "current_contacts_scale": 0.2,
                "live_squads_scale": 0.125,
                "identified_enemy_combat_value_share": 0.4,
                "combat_value_share_known": 1.0,
            },
        },
    }
    return {
        probe_name: {
            "mission": spec["mission"],
            "multi_squad": spec["multi_squad"],
            "features": _encode_probe(names, spec["values"]),
        }
        for probe_name, spec in specs.items()
    }


def _raid_masks(action_names: list[str], multi_squad: bool) -> dict[str, list[bool]]:
    return {
        "all": [True for _ in action_names],
        "no_screen": [name != "screen" for name in action_names],
        "assault_only": [
            name == "direct" or (name == "pincer" and multi_squad)
            for name in action_names
        ],
    }


def _non_assault_mass(probs: list[float], action_names: list[str]) -> float:
    return sum(p for p, name in zip(probs, action_names) if name in ("screen", "regroup"))


def evaluate_actor_probes(
    initial_actor: dict[str, Any],
    updated_actor: dict[str, Any],
    *,
    near_tie_threshold: float = 0.15,
) -> dict[str, Any]:
    """Compare initial and updated actor logits, margins, and masks on canonical probes."""
    action_names = list(initial_actor.get("action_names") or [])
    if list(updated_actor.get("action_names") or []) != action_names:
        raise ValueError("initial_actor and updated_actor must share action_names")
    input_names = list(initial_actor.get("input_names") or [])
    probes = canonical_probes(input_names)

    results: dict[str, Any] = {}
    all_initial_margins: list[float] = []
    near_tied_count = 0
    flip_count = 0
    raid_leak_all: list[float] = []
    raid_leak_no_screen: list[float] = []
    raid_leak_assault: list[float] = []

    for probe_name, spec in probes.items():
        features = spec["features"]
        mission = spec["mission"]
        multi_squad = bool(spec["multi_squad"])
        init_logits = forward_logits(initial_actor, features)
        upd_logits = forward_logits(updated_actor, features)

        all_mask = [True for _ in action_names]
        init_margin = logit_margin(init_logits, all_mask)
        upd_margin = logit_margin(upd_logits, all_mask)
        init_idx = greedy_action_index(init_logits, all_mask)
        upd_idx = greedy_action_index(upd_logits, all_mask)
        near_tied = init_margin < near_tie_threshold
        flipped = init_idx != upd_idx

        all_initial_margins.append(init_margin)
        if near_tied:
            near_tied_count += 1
        if flipped:
            flip_count += 1

        entry: dict[str, Any] = {
            "mission": mission,
            "multi_squad": multi_squad,
            "initial_logits": init_logits,
            "updated_logits": upd_logits,
            "initial_margin": init_margin,
            "updated_margin": upd_margin,
            "near_tied_initial": near_tied,
            "initial_greedy_action": action_names[init_idx],
            "updated_greedy_action": action_names[upd_idx],
            "greedy_choice_flipped": flipped,
        }

        if mission == "raid":
            masks = _raid_masks(action_names, multi_squad)
            non_assault_by_mask: dict[str, dict[str, float]] = {}
            for mask_name, mask in masks.items():
                init_p = masked_probabilities(init_logits, mask)
                upd_p = masked_probabilities(upd_logits, mask)
                non_assault_by_mask[mask_name] = {
                    "initial": _non_assault_mass(init_p, action_names),
                    "updated": _non_assault_mass(upd_p, action_names),
                }
            entry["raid_non_assault_prob_by_mask"] = non_assault_by_mask
            raid_leak_all.append(non_assault_by_mask["all"]["initial"])
            raid_leak_no_screen.append(non_assault_by_mask["no_screen"]["initial"])
            raid_leak_assault.append(non_assault_by_mask["assault_only"]["initial"])

            assault_mask = masks["assault_only"]
            a_init_idx = greedy_action_index(init_logits, assault_mask)
            a_upd_idx = greedy_action_index(upd_logits, assault_mask)
            entry["assault_only_initial_greedy"] = action_names[a_init_idx]
            entry["assault_only_updated_greedy"] = action_names[a_upd_idx]
            entry["assault_only_greedy_flipped"] = a_init_idx != a_upd_idx
            entry["assault_only_initial_margin"] = logit_margin(init_logits, assault_mask)

        results[probe_name] = entry

    summary = {
        "probe_count": len(results),
        "near_tied_probe_count": near_tied_count,
        "greedy_flip_count": flip_count,
        "mean_initial_margin": sum(all_initial_margins) / len(all_initial_margins),
        "min_initial_margin": min(all_initial_margins),
        "mean_raid_non_assault_prob_all": sum(raid_leak_all) / len(raid_leak_all),
        "mean_raid_non_assault_prob_no_screen": sum(raid_leak_no_screen) / len(raid_leak_no_screen),
        "mean_raid_non_assault_prob_assault_only": sum(raid_leak_assault) / len(raid_leak_assault),
    }
    return {"summary": summary, "probes": results}


def evaluate_first_update(
    initial_state: dict[str, Any],
    checkpoint: dict[str, Any],
    first_row: dict[str, Any],
    *,
    updated_actor: dict[str, Any] | None = None,
    max_dev_score_drop: float = 31.25,
    max_raid_progress_drop: float = 0.5,
    near_tie_threshold: float = 0.15,
    allow_retrospective_archive: bool = False,
) -> dict[str, Any]:
    """Evaluate mechanical + behavioral first-update gate on iteration 1."""
    init_ckpt = initial_state["checkpoint"] if isinstance(initial_state.get("checkpoint"), dict) else initial_state
    post_actor = updated_actor if updated_actor is not None else checkpoint["actor"]

    mechanical = oft.headroom(init_ckpt, checkpoint, first_row, max_dev_score_drop=max_dev_score_drop)
    adv = first_row.get("actor_advantage") or first_row.get("credit_audit") or {}
    raw_positive = int(adv.get("raw_positive", 0) or 0)
    raw_nonzero = int(adv.get("raw_nonzero", 0) or 0)
    positive_credit_share = raw_positive / max(1, raw_nonzero)

    init_dev_score = init_ckpt.get("best_development_score")
    if init_dev_score is None:
        init_dev_score = initial_state.get("initial_development_score")
    row_dev_score = first_row.get("development_score")
    dev_score_delta = (
        float(row_dev_score) - float(init_dev_score)
        if isinstance(init_dev_score, (int, float)) and isinstance(row_dev_score, (int, float))
        else None
    )

    init_dev_succ = init_ckpt.get("best_development_success_rate")
    if init_dev_succ is None:
        init_dev_succ = initial_state.get("initial_development_success_rate")
    row_dev_succ = first_row.get("development_success_rate")
    dev_success_delta = (
        float(row_dev_succ) - float(init_dev_succ)
        if isinstance(init_dev_succ, (int, float)) and isinstance(row_dev_succ, (int, float))
        else None
    )

    init_train_score = init_ckpt.get("best_train_rollout_score_before_update")
    if init_train_score is None:
        init_train_score = initial_state.get("initial_train_score")
    row_train_score = first_row.get("train_rollout_score_before_update")
    sampled_vs_greedy_train_delta = (
        float(row_train_score) - float(init_train_score)
        if isinstance(init_train_score, (int, float)) and isinstance(row_train_score, (int, float))
        else None
    )

    init_comps = init_ckpt.get("development_reward_components") or initial_state.get("initial_development_reward_components") or {}
    row_comps = first_row.get("development_reward_components") or {}
    if isinstance(init_comps.get("raid_progress"), (int, float)) and isinstance(row_comps.get("raid_progress"), (int, float)):
        raid_progress_delta: float | None = float(row_comps["raid_progress"]) - float(init_comps["raid_progress"])
    else:
        raid_progress_delta = None

    actor_changed = oft.parameter_bytes(post_actor) != oft.parameter_bytes(init_ckpt["actor"])
    mech_checks = dict(mechanical["checks"])
    if allow_retrospective_archive and updated_actor is not None:
        mech_ok = (
            mech_checks["eligible"]
            and mech_checks["nonzero_credit"]
            and mech_checks["actor_adam_advanced"]
            and actor_changed
            and checkpoint.get("completed_iterations", 0) >= 1
        )
    else:
        mech_ok = (
            mech_checks["eligible"]
            and mech_checks["nonzero_credit"]
            and mech_checks["actor_adam_advanced"]
            and actor_changed
            and mech_checks["exactly_one_iteration"]
        )

    dev_non_regression = (
        dev_score_delta is not None
        and math.isfinite(dev_score_delta)
        and dev_score_delta >= -float(max_dev_score_drop)
    )
    raid_non_regression = (
        True
        if raid_progress_delta is None
        else (math.isfinite(raid_progress_delta) and raid_progress_delta >= -float(max_raid_progress_drop))
    )
    credit_positive_present = positive_credit_share > 0.0

    checks = {
        "mechanical_headroom": mech_ok,
        "actor_parameters_changed": actor_changed,
        "development_non_regression": dev_non_regression,
        "raid_progress_non_regression": raid_non_regression,
        "credit_not_all_negative": credit_positive_present,
    }
    probes = evaluate_actor_probes(
        init_ckpt["actor"],
        post_actor,
        near_tie_threshold=near_tie_threshold,
    )

    return {
        "iteration": int(first_row.get("iteration", 1)),
        "retrospective": bool(allow_retrospective_archive and checkpoint.get("completed_iterations", 1) != 1),
        "completed_iterations_in_checkpoint": checkpoint.get("completed_iterations"),
        "mechanical_headroom": mechanical,
        "behavioral_gate_passed": all(checks.values()),
        "checks": checks,
        "initial_development_score": init_dev_score,
        "first_development_score": row_dev_score,
        "dev_score_delta": dev_score_delta,
        "dev_success_delta": dev_success_delta,
        "sampled_vs_greedy_train_delta": sampled_vs_greedy_train_delta,
        "raid_progress_delta": raid_progress_delta,
        "positive_credit_share": positive_credit_share,
        "probes": probes,
    }


def _read_json(path: Path) -> Any:
    return json.loads(path.read_text(encoding="utf-8-sig"))


def _earliest_nonzero_archive(archive_dir: Path) -> Path | None:
    if not archive_dir.is_dir():
        return None
    for path in sorted(archive_dir.glob("iteration-*.json")):
        if path.name.endswith(".metadata.json"):
            continue
        stem = path.stem.split("-")[-1]
        if stem.isdigit() and int(stem) >= 1:
            return path
    return None


def inspect_campaign(
    run_root: Path,
    *,
    max_dev_score_drop: float = 31.25,
    max_raid_progress_drop: float = 0.5,
) -> dict[str, Any]:
    """Evaluate iteration 1 across all lanes in a campaign directory."""
    lanes_dir = Path(run_root) / "lanes"
    lanes_out: list[dict[str, Any]] = []
    if lanes_dir.is_dir():
        for lane_dir in sorted(lanes_dir.iterdir()):
            if not lane_dir.is_dir():
                continue
            learning_dirs = sorted(d for d in lane_dir.glob("learning-*") if d.is_dir())
            if not learning_dirs:
                continue
            ldir = learning_dirs[-1]
            init_path = ldir / "initial-state.json"
            ckpt_path = ldir / "checkpoint.json"
            train_path = ldir / "training.jsonl"
            if not (init_path.is_file() and ckpt_path.is_file() and train_path.is_file()):
                continue
            lines = [ln for ln in train_path.read_text(encoding="utf-8").splitlines() if ln.strip()]
            if not lines:
                continue
            initial_state = _read_json(init_path)
            checkpoint = _read_json(ckpt_path)
            first_row = json.loads(lines[0])
            arch_path = _earliest_nonzero_archive(ldir / "actor-archive")
            iter1_actor = _read_json(arch_path) if arch_path is not None else None
            gate = evaluate_first_update(
                initial_state,
                checkpoint,
                first_row,
                updated_actor=iter1_actor,
                max_dev_score_drop=max_dev_score_drop,
                max_raid_progress_drop=max_raid_progress_drop,
                allow_retrospective_archive=True,
            )
            gate["lane"] = lane_dir.name
            gate["archive_used"] = str(arch_path) if arch_path is not None else None
            lanes_out.append(gate)

    return {
        "campaign": str(Path(run_root).resolve()),
        "max_dev_score_drop": max_dev_score_drop,
        "lanes_passed": [l["lane"] for l in lanes_out if l["behavioral_gate_passed"]],
        "lanes_failed": [l["lane"] for l in lanes_out if not l["behavioral_gate_passed"]],
        "lanes": lanes_out,
    }


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("run_root", type=Path, help="Campaign directory containing lanes/.")
    parser.add_argument("--max-dev-score-drop", type=float, default=31.25)
    parser.add_argument("--json", action="store_true", help="Print full JSON report.")
    args = parser.parse_args(argv)

    report = inspect_campaign(args.run_root, max_dev_score_drop=args.max_dev_score_drop)
    if args.json:
        print(json.dumps(report, indent=2))
    else:
        print(f"First-Update Gate Report: {report['campaign']} (max_dev_score_drop={args.max_dev_score_drop})")
        for lane in report["lanes"]:
            ps = lane["probes"]["summary"]
            delta = lane["dev_score_delta"]
            train_gap = lane["sampled_vs_greedy_train_delta"]
            delta_s = f"{delta:+.2f}" if delta is not None else "n/a"
            gap_s = f"{train_gap:+.2f}" if train_gap is not None else "n/a"
            status = "PASS" if lane["behavioral_gate_passed"] else "FAIL"
            print(
                f"  {lane['lane']}: {status} | dev_delta={delta_s} | sampled-greedy_train={gap_s} "
                f"| pos_credit={lane['positive_credit_share']:.3f} | near_tied={ps['near_tied_probe_count']}/{ps['probe_count']} "
                f"| flips={ps['greedy_flip_count']}/{ps['probe_count']} "
                f"| raid_non_assault(all/assault_only)={ps['mean_raid_non_assault_prob_all']:.3f}/{ps['mean_raid_non_assault_prob_assault_only']:.3f}"
            )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
