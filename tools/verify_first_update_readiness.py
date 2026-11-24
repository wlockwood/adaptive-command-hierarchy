#!/usr/bin/env python3
"""Unified pre-campaign first-update readiness audit (ACH-1312).

Short 1-to-3-update pilots (platoon or upper-layer policies) are audited by one
fail-closed gate before anyone commits a multi-hour campaign:

1. ``first_update_gate`` checks: development-score drop, positive credit share,
   initial logit-margin floor, and a ceiling on probability mass that lands on
   non-intended (masked-out or off-purpose) actions.
2. Panel composition: per mission/terrain stratum, neither ceiling saturation
   (case success at 1.0), floor saturation (case success at 0.0) nor inert cases
   (zero losses and zero damage) may exceed their configured caps in the
   training or development panel.
3. Positive-versus-negative advantage contrast across strata, taken from the
   first-update row's ``actor_advantage_by_stratum``.

The result is a machine-readable receipt with ``ready_to_scale: true | false``.
It is published through ``report_output`` so it can never replace the pilot
package it audits. The audit reads files only; it launches nothing, and a
``ready_to_scale`` of true is review input, not tactical qualification, model
improvement, or permission to start training.

Panel file (JSON): ``{"train": [case, ...], "development": [case, ...]}`` and
optionally ``"lanes": {"<lane>": {"train": [...], "development": [...]}}``.
A case has ``mission``, optional ``terrain``, ``initial_success`` (bool) or
``initial_success_rate`` (0..1), ``losses`` and ``target_damage`` (non-negative).

Probe file (JSON, required for ``--policy-kind upper_layer``): a list of
``{"name", "features": {input_name: value} | [values], "mask": [bool] | null,
"intended": [action_name, ...]}``.

Campaign layout read (same as ``first_update_gate.inspect_campaign``):
``<run_root>/lanes/<lane>/learning-*/{initial-state,checkpoint}.json``,
``training.jsonl`` and an optional ``actor-archive/iteration-N.json``.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import math
from pathlib import Path
import sys
from typing import Any

TOOLS_DIR = Path(__file__).resolve().parent
if str(TOOLS_DIR) not in sys.path:
    sys.path.insert(0, str(TOOLS_DIR))

import first_update_gate as fug
import report_output

SCHEMA = "ach-first-update-readiness/v1"
INTERPRETATION = (
    "pre-campaign readiness evidence only; not tactical qualification, model improvement, "
    "or permission to start training. Root review is still required."
)
POLICY_KINDS = ("platoon", "upper_layer")
PANEL_NAMES = ("train", "development")

DEFAULT_THRESHOLDS: dict[str, float] = {
    "max_dev_score_drop": 31.25,
    "max_raid_progress_drop": 0.5,
    "min_initial_margin": 0.15,
    "max_non_intended_prob": 0.5,
    "min_positive_credit_share": 0.0,  # strictly greater than
    "max_ceiling_rate": 0.75,
    "max_floor_rate": 0.75,
    "max_inert_rate": 0.5,
    "min_stratum_cases": 1,
    "max_pilot_updates": 3,
    "min_advantage_strata": 2,
    "min_strata_both_signs": 1,
}


def _finite(value: Any) -> bool:
    return type(value) in (int, float) and math.isfinite(value)


def _json_safe(value: Any) -> Any:
    if isinstance(value, float):
        return value if math.isfinite(value) else None
    if isinstance(value, dict):
        return {str(k): _json_safe(v) for k, v in value.items()}
    if isinstance(value, (list, tuple)):
        return [_json_safe(v) for v in value]
    return value


def _read_json(path: Path) -> Any:
    return json.loads(Path(path).read_text(encoding="utf-8-sig"))


def _sha256(path: Path) -> str:
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


# --------------------------------------------------------------------------
# Panel composition
# --------------------------------------------------------------------------

def _case_fields(case: Any, where: str) -> tuple[str, float, bool]:
    """Validate one case; return (stratum, success_rate, inert)."""
    if not isinstance(case, dict):
        raise ValueError(f"{where}: case must be an object")
    mission = case.get("mission")
    terrain = case.get("terrain", "unspecified")
    if not isinstance(mission, str) or not mission or not isinstance(terrain, str) or not terrain:
        raise ValueError(f"{where}: mission and terrain must be non-empty strings")
    if "initial_success_rate" in case:
        rate = case["initial_success_rate"]
    elif type(case.get("initial_success")) is bool:
        rate = 1.0 if case["initial_success"] else 0.0
    else:
        raise ValueError(f"{where}: needs initial_success_rate or boolean initial_success")
    if not _finite(rate) or not 0.0 <= rate <= 1.0:
        raise ValueError(f"{where}: initial success must be a finite number in [0, 1]")
    losses = case.get("losses", case.get("lost_units"))
    damage = case.get("target_damage", case.get("damage"))
    for label, value in (("losses", losses), ("target_damage", damage)):
        if not _finite(value) or value < 0:
            raise ValueError(f"{where}: {label} must be a finite non-negative number")
    return f"{mission}/{terrain}", float(rate), losses == 0 and damage == 0


def audit_panel(
    name: str,
    cases: Any,
    *,
    max_ceiling_rate: float = DEFAULT_THRESHOLDS["max_ceiling_rate"],
    max_floor_rate: float = DEFAULT_THRESHOLDS["max_floor_rate"],
    max_inert_rate: float = DEFAULT_THRESHOLDS["max_inert_rate"],
    min_stratum_cases: int = DEFAULT_THRESHOLDS["min_stratum_cases"],
) -> dict[str, Any]:
    """Audit one panel's saturation and inertness per mission/terrain stratum."""
    reasons: list[str] = []
    if not isinstance(cases, list) or not cases:
        return {"panel": name, "passed": False, "strata": {}, "reasons": [f"{name}: panel missing or empty"]}
    buckets: dict[str, dict[str, Any]] = {}
    for index, case in enumerate(cases):
        try:
            stratum, rate, inert = _case_fields(case, f"{name}[{index}]")
        except ValueError as exc:
            reasons.append(str(exc))
            continue
        b = buckets.setdefault(stratum, {"n": 0, "ceiling": 0, "floor": 0, "inert": 0, "success_sum": 0.0})
        b["n"] += 1
        b["ceiling"] += rate >= 1.0
        b["floor"] += rate <= 0.0
        b["inert"] += inert
        b["success_sum"] += rate
    strata: dict[str, Any] = {}
    for stratum in sorted(buckets):
        b = buckets[stratum]
        n = b["n"]
        entry = {
            "cases": n,
            "mean_initial_success": b["success_sum"] / n,
            "ceiling_rate": b["ceiling"] / n,
            "floor_rate": b["floor"] / n,
            "inert_rate": b["inert"] / n,
            "violations": [],
        }
        if n < min_stratum_cases:
            entry["violations"].append(f"cases {n} < {min_stratum_cases}")
        if entry["ceiling_rate"] > max_ceiling_rate:
            entry["violations"].append(f"ceiling_rate {entry['ceiling_rate']:.3f} > {max_ceiling_rate}")
        if entry["floor_rate"] > max_floor_rate:
            entry["violations"].append(f"floor_rate {entry['floor_rate']:.3f} > {max_floor_rate}")
        if entry["inert_rate"] > max_inert_rate:
            entry["violations"].append(f"inert_rate {entry['inert_rate']:.3f} > {max_inert_rate}")
        reasons.extend(f"{name}:{stratum}: {v}" for v in entry["violations"])
        strata[stratum] = entry
    if not strata and not reasons:
        reasons.append(f"{name}: no valid cases")
    return {"panel": name, "passed": not reasons, "strata": strata, "reasons": reasons}


def audit_panels(panels: Any, **caps: Any) -> dict[str, Any]:
    """Audit the training and development panels; both must be present."""
    if not isinstance(panels, dict):
        return {"passed": False, "panels": {}, "reasons": ["panels: expected an object with train and development"]}
    audits = {name: audit_panel(name, panels.get(name), **caps) for name in PANEL_NAMES}
    reasons = [r for audit in audits.values() for r in audit["reasons"]]
    return {"passed": all(a["passed"] for a in audits.values()), "panels": audits, "reasons": reasons}


# --------------------------------------------------------------------------
# Advantage contrast
# --------------------------------------------------------------------------

def audit_advantage_contrast(
    first_row: dict[str, Any],
    *,
    min_advantage_strata: int = DEFAULT_THRESHOLDS["min_advantage_strata"],
    min_strata_both_signs: int = DEFAULT_THRESHOLDS["min_strata_both_signs"],
) -> dict[str, Any]:
    """Require positive-vs-negative advantage contrast across strata."""
    by_stratum = first_row.get("actor_advantage_by_stratum")
    reasons: list[str] = []
    if not isinstance(by_stratum, dict) or not by_stratum:
        return {
            "checks": {k: False for k in ("advantage_both_signs", "advantage_strata_reported",
                                          "advantage_strata_both_signs", "advantage_strata_consistent")},
            "strata": {},
            "reasons": ["advantage: actor_advantage_by_stratum missing or empty"],
        }
    strata: dict[str, Any] = {}
    for key in sorted(by_stratum):
        raw = by_stratum[key]
        pos = raw.get("raw_positive") if isinstance(raw, dict) else None
        neg = raw.get("raw_negative") if isinstance(raw, dict) else None
        if type(pos) is not int or type(neg) is not int or pos < 0 or neg < 0:
            reasons.append(f"advantage:{key}: raw_positive/raw_negative must be non-negative integers")
            continue
        nonzero = pos + neg
        strata[key] = {
            "raw_positive": pos,
            "raw_negative": neg,
            "positive_share": pos / nonzero if nonzero else None,
            "net_contrast": (pos - neg) / nonzero if nonzero else None,
            "both_signs": pos > 0 and neg > 0,
        }
    total_pos = sum(s["raw_positive"] for s in strata.values())
    total_neg = sum(s["raw_negative"] for s in strata.values())
    contrasts = [s["net_contrast"] for s in strata.values() if s["net_contrast"] is not None]
    reported = sum(1 for s in strata.values() if s["raw_positive"] + s["raw_negative"] > 0)
    both = sum(1 for s in strata.values() if s["both_signs"])

    totals = first_row.get("actor_advantage") or first_row.get("credit_audit") or {}
    consistent = (
        not reasons
        and totals.get("raw_positive") == total_pos
        and totals.get("raw_negative") == total_neg
    )
    checks = {
        "advantage_both_signs": total_pos > 0 and total_neg > 0,
        "advantage_strata_reported": reported >= min_advantage_strata,
        "advantage_strata_both_signs": both >= min_strata_both_signs,
        "advantage_strata_consistent": consistent,
    }
    if not checks["advantage_both_signs"]:
        reasons.append(f"advantage: needs both signs overall (positive={total_pos}, negative={total_neg})")
    if not checks["advantage_strata_reported"]:
        reasons.append(f"advantage: {reported} strata with credit < {min_advantage_strata}")
    if not checks["advantage_strata_both_signs"]:
        reasons.append(f"advantage: {both} strata with both signs < {min_strata_both_signs}")
    if not consistent and not any("must be non-negative" in r for r in reasons):
        reasons.append("advantage: per-stratum counts do not sum to actor_advantage totals")
    return {
        "checks": checks,
        "strata": strata,
        "net_contrast_spread": (max(contrasts) - min(contrasts)) if contrasts else None,
        "reasons": reasons,
    }


# --------------------------------------------------------------------------
# Probes
# --------------------------------------------------------------------------

def evaluate_custom_probes(
    initial_actor: dict[str, Any],
    updated_actor: dict[str, Any],
    probes: Any,
) -> dict[str, Any]:
    """Evaluate caller-supplied (e.g. upper-layer) probes with their own masks/intents."""
    if not isinstance(probes, list) or not probes:
        raise ValueError("probe set must be a non-empty list")
    names = list(initial_actor.get("input_names") or [])
    actions = list(initial_actor.get("action_names") or [])
    if list(updated_actor.get("action_names") or []) != actions:
        raise ValueError("initial and updated actors must share action_names")
    out: dict[str, Any] = {}
    margins: list[float] = []
    masses: list[float] = []
    for probe in probes:
        if not isinstance(probe, dict) or not isinstance(probe.get("name"), str):
            raise ValueError("each probe needs a name")
        label = probe["name"]
        if label in out:
            raise ValueError(f"duplicate probe name: {label}")
        feats = probe.get("features")
        if isinstance(feats, dict):
            unknown = sorted(set(feats) - set(names))
            if unknown:
                raise ValueError(f"probe {label}: unknown input names {unknown}")
            feats = [float(feats.get(n, 0.0)) for n in names]
        elif not isinstance(feats, list):
            raise ValueError(f"probe {label}: features must be an object or list")
        mask = probe.get("mask")
        mask = [True] * len(actions) if mask is None else [bool(m) for m in mask]
        if len(mask) != len(actions) or not any(mask):
            raise ValueError(f"probe {label}: mask must match action_names and enable an action")
        intended = probe.get("intended")
        if intended is not None:
            if not isinstance(intended, list) or not intended or set(intended) - set(actions):
                raise ValueError(f"probe {label}: intended must list known action names")
        init_logits = fug.forward_logits(initial_actor, feats)
        upd_logits = fug.forward_logits(updated_actor, feats)
        entry: dict[str, Any] = {
            "enabled_actions": sum(mask),
            "initial_greedy_action": actions[fug.greedy_action_index(init_logits, mask)],
            "updated_greedy_action": actions[fug.greedy_action_index(upd_logits, mask)],
        }
        if sum(mask) >= 2:
            entry["initial_margin"] = fug.logit_margin(init_logits, mask)
            margins.append(entry["initial_margin"])
        else:
            entry["initial_margin"] = None  # forced choice: margin is not meaningful
        if intended is not None:
            probs = fug.masked_probabilities(init_logits, mask)
            entry["initial_non_intended_prob"] = 1.0 - sum(p for p, a in zip(probs, actions) if a in intended)
            masses.append(entry["initial_non_intended_prob"])
        out[label] = entry
    return {
        "probes": out,
        "summary": {
            "probe_count": len(out),
            "margin_probe_count": len(margins),
            "min_initial_margin": min(margins) if margins else None,
            "intent_probe_count": len(masses),
            "max_non_intended_prob": max(masses) if masses else None,
        },
    }


# --------------------------------------------------------------------------
# Lane / campaign audit
# --------------------------------------------------------------------------

def _evaluate_gate(
    policy_kind: str,
    initial_state: dict[str, Any],
    checkpoint: dict[str, Any],
    first_row: dict[str, Any],
    updated_actor: dict[str, Any] | None,
    t: dict[str, float],
) -> dict[str, Any]:
    """Return a ``first_update_gate.evaluate_first_update``-shaped result.

    Platoon policies use the gate directly (including its canonical probes). The
    gate's canonical probes are Raid/Defend masks that cannot be built for
    upper-layer action sets, so those lanes reuse the same mechanical headroom,
    development-delta and credit logic without them; the caller supplies probes.
    """
    kwargs = dict(
        updated_actor=updated_actor,
        max_dev_score_drop=t["max_dev_score_drop"],
        max_raid_progress_drop=t["max_raid_progress_drop"],
        near_tie_threshold=t["min_initial_margin"],
        allow_retrospective_archive=updated_actor is not None,
    )
    if policy_kind == "platoon":
        return fug.evaluate_first_update(initial_state, checkpoint, first_row, **kwargs)

    init_ckpt = initial_state["checkpoint"] if isinstance(initial_state.get("checkpoint"), dict) else initial_state
    post_actor = updated_actor if updated_actor is not None else checkpoint["actor"]
    mechanical = fug.oft.headroom(init_ckpt, checkpoint, first_row, max_dev_score_drop=t["max_dev_score_drop"])
    adv = first_row.get("actor_advantage") or first_row.get("credit_audit") or {}
    share = int(adv.get("raw_positive", 0) or 0) / max(1, int(adv.get("raw_nonzero", 0) or 0))
    init_dev, row_dev = init_ckpt.get("best_development_score"), first_row.get("development_score")
    delta = float(row_dev) - float(init_dev) if _finite(init_dev) and _finite(row_dev) else None
    init_succ, row_succ = init_ckpt.get("best_development_success_rate"), first_row.get("development_success_rate")
    succ_delta = float(row_succ) - float(init_succ) if _finite(init_succ) and _finite(row_succ) else None
    mech = mechanical["checks"]
    changed = fug.oft.parameter_bytes(post_actor) != fug.oft.parameter_bytes(init_ckpt["actor"])
    iterations_ok = (checkpoint.get("completed_iterations", 0) >= 1 if updated_actor is not None
                     else mech["exactly_one_iteration"])
    checks = {
        "mechanical_headroom": bool(mech["eligible"] and mech["nonzero_credit"] and mech["actor_adam_advanced"]
                                    and changed and iterations_ok),
        "actor_parameters_changed": changed,
        "development_non_regression": _finite(delta) and delta >= -float(t["max_dev_score_drop"]),
        "credit_not_all_negative": share > 0.0,
    }
    return {
        "checks": checks,
        "behavioral_gate_passed": all(checks.values()),
        "dev_score_delta": delta,
        "dev_success_delta": succ_delta,
        "raid_progress_delta": None,
        "positive_credit_share": share,
        "retrospective": updated_actor is not None and checkpoint.get("completed_iterations", 1) != 1,
    }


def audit_lane(
    initial_state: dict[str, Any],
    checkpoint: dict[str, Any],
    first_row: dict[str, Any],
    panels: Any,
    *,
    policy_kind: str = "platoon",
    probes: Any = None,
    updated_actor: dict[str, Any] | None = None,
    thresholds: dict[str, float] | None = None,
) -> dict[str, Any]:
    """Run every readiness check for one lane; never raises on malformed evidence."""
    if policy_kind not in POLICY_KINDS:
        raise ValueError(f"policy_kind must be one of {POLICY_KINDS}")
    t = dict(DEFAULT_THRESHOLDS)
    t.update(thresholds or {})
    reasons: list[str] = []
    checks: dict[str, bool] = {}
    detail: dict[str, Any] = {}

    completed = checkpoint.get("completed_iterations")
    checks["pilot_length"] = type(completed) is int and 1 <= completed <= t["max_pilot_updates"]
    if not checks["pilot_length"]:
        reasons.append(f"pilot: completed_iterations {completed!r} outside 1..{int(t['max_pilot_updates'])}")

    # 1. first_update_gate checks
    init_ckpt = initial_state["checkpoint"] if isinstance(initial_state.get("checkpoint"), dict) else initial_state
    try:
        gate = _evaluate_gate(policy_kind, initial_state, checkpoint, first_row, updated_actor, t)
    except (KeyError, TypeError, ValueError) as exc:
        gate = None
        reasons.append(f"first_update_gate: could not evaluate ({exc.__class__.__name__}: {exc})")
    if gate is not None:
        delta = gate["dev_score_delta"]
        share = gate["positive_credit_share"]
        checks["first_update_behavioral_gate"] = bool(gate["behavioral_gate_passed"])
        checks["dev_score_delta_floor"] = _finite(delta) and delta >= -float(t["max_dev_score_drop"])
        checks["positive_credit_share"] = _finite(share) and share > t["min_positive_credit_share"]
        for key, ok in gate["checks"].items():
            if not ok:
                reasons.append(f"first_update_gate: {key} failed")
        if not checks["dev_score_delta_floor"]:
            reasons.append(f"first_update_gate: dev_score_delta {delta!r} below -{t['max_dev_score_drop']}")
        if not checks["positive_credit_share"]:
            reasons.append(f"first_update_gate: positive_credit_share {share!r} <= {t['min_positive_credit_share']}")
        post_actor = updated_actor if updated_actor is not None else checkpoint["actor"]

        if policy_kind == "platoon":
            summary = gate["probes"]["summary"]
            min_margin = summary["min_initial_margin"]
            leak = max(summary["mean_raid_non_assault_prob_all"], summary["mean_raid_non_assault_prob_no_screen"])
            probe_detail: dict[str, Any] = {"source": "canonical_platoon", "summary": summary}
        else:
            try:
                custom = evaluate_custom_probes(init_ckpt["actor"], post_actor, probes)
                min_margin = custom["summary"]["min_initial_margin"]
                leak = custom["summary"]["max_non_intended_prob"]
                probe_detail = {"source": "supplied", **custom}
            except (KeyError, TypeError, ValueError) as exc:
                min_margin = leak = None
                probe_detail = {"source": "supplied", "error": str(exc)}
                reasons.append(f"probes: {exc}")
        checks["initial_logit_margin_floor"] = _finite(min_margin) and min_margin >= t["min_initial_margin"]
        checks["non_intended_probability_ceiling"] = _finite(leak) and leak <= t["max_non_intended_prob"]
        if not checks["initial_logit_margin_floor"]:
            reasons.append(f"probes: min initial margin {min_margin!r} < {t['min_initial_margin']}")
        if not checks["non_intended_probability_ceiling"]:
            reasons.append(f"probes: non-intended probability {leak!r} > {t['max_non_intended_prob']} (or unavailable)")
        detail["first_update_gate"] = {
            "checks": gate["checks"],
            "dev_score_delta": delta,
            "dev_success_delta": gate["dev_success_delta"],
            "raid_progress_delta": gate["raid_progress_delta"],
            "positive_credit_share": share,
            "retrospective": gate["retrospective"],
        }
        detail["probes"] = probe_detail
    else:
        for key in ("first_update_behavioral_gate", "dev_score_delta_floor", "positive_credit_share",
                    "initial_logit_margin_floor", "non_intended_probability_ceiling"):
            checks[key] = False

    # 2. panel composition
    panel_audit = audit_panels(
        panels,
        max_ceiling_rate=t["max_ceiling_rate"], max_floor_rate=t["max_floor_rate"],
        max_inert_rate=t["max_inert_rate"], min_stratum_cases=int(t["min_stratum_cases"]),
    )
    for name in PANEL_NAMES:
        audit = panel_audit["panels"].get(name)
        checks[f"{name}_panel_caps"] = bool(audit and audit["passed"])
    reasons.extend(panel_audit["reasons"])
    detail["panels"] = panel_audit["panels"]

    # 3. advantage contrast across strata
    contrast = audit_advantage_contrast(
        first_row,
        min_advantage_strata=int(t["min_advantage_strata"]),
        min_strata_both_signs=int(t["min_strata_both_signs"]),
    )
    checks.update(contrast["checks"])
    reasons.extend(contrast["reasons"])
    detail["advantage"] = {k: contrast[k] for k in ("strata", "net_contrast_spread") if k in contrast}

    return {
        "ready": all(checks.values()) and bool(checks),
        "checks": checks,
        "failed_checks": sorted(k for k, ok in checks.items() if not ok),
        "reasons": reasons,
        **detail,
    }


def _lane_panels(panels: Any, lane: str) -> Any:
    if isinstance(panels, dict) and isinstance(panels.get("lanes"), dict) and lane in panels["lanes"]:
        return panels["lanes"][lane]
    return panels


def _earliest_archive(archive_dir: Path) -> Path | None:
    if not archive_dir.is_dir():
        return None
    for path in sorted(archive_dir.glob("iteration-*.json")):
        stem = path.stem.split("-")[-1]
        if not path.name.endswith(".metadata.json") and stem.isdigit() and int(stem) >= 1:
            return path
    return None


def audit_campaign(
    run_root: Path,
    panels: Any,
    *,
    policy_kind: str = "platoon",
    probes: Any = None,
    thresholds: dict[str, float] | None = None,
    inputs: dict[str, Path] | None = None,
) -> dict[str, Any]:
    """Audit every lane of a pilot campaign and return the full receipt dict."""
    t = dict(DEFAULT_THRESHOLDS)
    t.update(thresholds or {})
    root = Path(run_root)
    lanes_dir = root / "lanes"
    lanes: dict[str, Any] = {}
    reasons: list[str] = []
    if lanes_dir.is_dir():
        for lane_dir in sorted(p for p in lanes_dir.iterdir() if p.is_dir()):
            name = lane_dir.name
            learning = sorted(d for d in lane_dir.glob("learning-*") if d.is_dir())
            try:
                if not learning:
                    raise ValueError("no learning-* folder")
                ldir = learning[-1]
                for required in ("initial-state.json", "checkpoint.json", "training.jsonl"):
                    if not (ldir / required).is_file():
                        raise ValueError(f"missing {required}")
                rows = [ln for ln in (ldir / "training.jsonl").read_text(encoding="utf-8").splitlines() if ln.strip()]
                if not rows:
                    raise ValueError("training.jsonl has no rows")
                archive = _earliest_archive(ldir / "actor-archive")
                result = audit_lane(
                    _read_json(ldir / "initial-state.json"), _read_json(ldir / "checkpoint.json"),
                    json.loads(rows[0]), _lane_panels(panels, name),
                    policy_kind=policy_kind, probes=probes,
                    updated_actor=_read_json(archive) if archive is not None else None,
                    thresholds=t,
                )
                result["archive_used"] = archive.name if archive is not None else None
            except (OSError, ValueError, KeyError, TypeError) as exc:
                result = {"ready": False, "checks": {}, "failed_checks": ["lane_inputs"],
                          "reasons": [f"lane inputs unusable: {exc}"]}
            lanes[name] = result
    if not lanes:
        reasons.append("campaign: no auditable lanes found")
    for name, result in lanes.items():
        reasons.extend(f"{name}: {r}" for r in result["reasons"])

    ready = bool(lanes) and all(r["ready"] for r in lanes.values())
    receipt = {
        "schema": SCHEMA,
        "ready_to_scale": ready,
        "policy_kind": policy_kind,
        "campaign": str(root.resolve()),
        "lanes_ready": sorted(n for n, r in lanes.items() if r["ready"]),
        "lanes_not_ready": sorted(n for n, r in lanes.items() if not r["ready"]),
        "thresholds": t,
        "inputs": {label: {"path": str(Path(p).resolve()), "sha256": _sha256(p)}
                   for label, p in (inputs or {}).items() if p is not None and Path(p).is_file()},
        "reasons": reasons,
        "lanes": lanes,
        "interpretation": INTERPRETATION,
    }
    return _json_safe(receipt)


def receipt_text(receipt: dict[str, Any]) -> str:
    return json.dumps(receipt, indent=2, sort_keys=True, allow_nan=False) + "\n"


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("run_root", type=Path, help="Pilot campaign directory containing lanes/.")
    parser.add_argument("--panels", type=Path, required=True, help="Panel composition JSON.")
    parser.add_argument("--probes", type=Path, help="Probe-set JSON (required for upper_layer).")
    parser.add_argument("--policy-kind", choices=POLICY_KINDS, default="platoon")
    parser.add_argument("--json-out", type=Path, help="Write the receipt here via report_output (guarded).")
    parser.add_argument("--replace-existing", action="store_true",
                        help="Explicitly allow replacing an existing receipt (never a source file).")
    parser.add_argument("--json", action="store_true", help="Print the full receipt JSON.")
    for key, default in DEFAULT_THRESHOLDS.items():
        parser.add_argument("--" + key.replace("_", "-"), dest=key, type=float, default=default)
    args = parser.parse_args(argv)

    protected_roots, protected_files = report_output.discover_package_sources(args.run_root)
    protected_files = [*protected_files, args.panels, *([args.probes] if args.probes else [])]
    guard = dict(protected_roots=protected_roots, protected_files=protected_files,
                 replace_existing=args.replace_existing)
    try:
        report_output.check_destinations([("--json-out", args.json_out, None)], **guard)
    except report_output.ReportOutputError as exc:
        print(f"report output refused (nothing written): {exc}", file=sys.stderr)
        return 2

    try:
        panels = _read_json(args.panels)
        probes = _read_json(args.probes) if args.probes else None
    except (OSError, ValueError) as exc:
        print(f"cannot read audit inputs: {exc}", file=sys.stderr)
        return 2
    thresholds = {key: getattr(args, key) for key in DEFAULT_THRESHOLDS}
    receipt = audit_campaign(
        args.run_root, panels, policy_kind=args.policy_kind, probes=probes, thresholds=thresholds,
        inputs={"panels": args.panels, "probes": args.probes},
    )
    text = receipt_text(receipt)
    try:
        report_output.publish_reports([("--json-out", args.json_out, text)], **guard)
    except report_output.ReportOutputError as exc:
        print(f"report output refused (nothing written): {exc}", file=sys.stderr)
        return 2

    if args.json:
        print(text, end="")
    else:
        print(f"First-update readiness: {receipt['campaign']} ready_to_scale={str(receipt['ready_to_scale']).lower()}")
        for lane, result in receipt["lanes"].items():
            failed = ", ".join(result["failed_checks"]) or "-"
            print(f"  {lane}: {'READY' if result['ready'] else 'NOT READY'} | failed: {failed}")
        for reason in receipt["reasons"][:20]:
            print(f"  - {reason}")
    return 0 if receipt["ready_to_scale"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
