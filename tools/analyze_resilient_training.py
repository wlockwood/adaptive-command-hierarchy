#!/usr/bin/env python3
"""Read-only analyzer and report generator for resilient training campaigns.

Inspects campaign manifests, hash-chained recovery journals, per-lane
checkpoints, and final evaluation receipts without modifying files, repairing
torn journals, reselecting checkpoints on held-out outcomes, pooling
independent lanes, or launching evaluations.
"""
from __future__ import annotations

import argparse
from datetime import datetime, timezone
import hashlib
import json
import math
from pathlib import Path
import struct
import sys
from typing import Any

TOOLS_DIR = Path(__file__).resolve().parent
if str(TOOLS_DIR) not in sys.path:
    sys.path.insert(0, str(TOOLS_DIR))

import report_output
from resilient_training_state import encoded

SCHEMA = "ach-resilient-campaign-report-v1"

# Two-sided 95% Student-t critical values for df = 1..30.
_T_95_TABLE = {
    1: 12.7062, 2: 4.3027, 3: 3.1824, 4: 2.7764, 5: 2.5706,
    6: 2.4469, 7: 2.3646, 8: 2.3060, 9: 2.2622, 10: 2.2281,
    11: 2.2010, 12: 2.1788, 13: 2.1604, 14: 2.1448, 15: 2.1314,
    16: 2.1199, 17: 2.1098, 18: 2.1009, 19: 2.0930, 20: 2.0860,
    21: 2.0796, 22: 2.0739, 23: 2.0687, 24: 2.0639, 25: 2.0595,
    26: 2.0555, 27: 2.0518, 28: 2.0484, 29: 2.0452, 30: 2.0423,
}


def _t_critical_95(df: int) -> float:
    if df <= 0:
        raise ValueError("degrees of freedom must be positive")
    if df in _T_95_TABLE:
        return _T_95_TABLE[df]
    # Standard asymptotic normal + 1/df correction for df > 30.
    z = 1.959964
    return z + (z**3 + z) / (4.0 * df)


def _sha256_file(path: Path) -> str | None:
    if not path.is_file():
        return None
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def _read_json(path: Path) -> tuple[Any | None, str | None]:
    if not path.is_file():
        return None, "missing"
    try:
        return json.loads(path.read_text(encoding="utf-8-sig")), None
    except (OSError, UnicodeDecodeError, ValueError) as exc:
        return None, f"invalid_json: {exc}"


def _parameter_bytes(actor: Any) -> bytes | None:
    if not isinstance(actor, dict) or not isinstance(actor.get("parameters"), list):
        return None
    try:
        vals = [float(x) for x in actor["parameters"]]
        if any(not math.isfinite(x) for x in vals):
            return None
        return b"".join(struct.pack("<f", x) for x in vals)
    except (TypeError, ValueError, struct.error):
        return None


def _actor_sha256(actor: Any) -> str | None:
    raw = _parameter_bytes(actor)
    return hashlib.sha256(raw).hexdigest() if raw is not None else None


def _is_finite_number(value: Any) -> bool:
    return type(value) in (int, float) and math.isfinite(value)


def _tree_bytes(root: Path) -> tuple[int, int]:
    total = 0
    count = 0
    if not root.exists():
        return 0, 0
    for item in root.rglob("*"):
        try:
            if item.is_file():
                total += item.stat().st_size
                count += 1
        except OSError:
            pass
    return total, count


def _verify_journal(journal_path: Path) -> dict[str, Any]:
    if not journal_path.is_file():
        return {
            "status": "missing",
            "valid": False,
            "entries": 0,
            "last_sequence": 0,
            "last_sha256": None,
            "file_sha256": None,
            "error": "journal.jsonl is missing",
            "state": None,
            "events": [],
        }

    file_sha = _sha256_file(journal_path)
    previous = "0" * 64
    sequence = 0
    prev_state: dict[str, Any] | None = None
    events: list[dict[str, Any]] = []

    with journal_path.open("rb") as stream:
        for line_no, raw_line in enumerate(stream, start=1):
            if not raw_line.endswith(b"\n"):
                return {
                    "status": "torn",
                    "valid": False,
                    "entries": len(events),
                    "last_sequence": sequence,
                    "last_sha256": previous if sequence else None,
                    "file_sha256": file_sha,
                    "error": f"line {line_no}: torn append (missing trailing newline)",
                    "state": prev_state,
                    "events": events,
                }
            try:
                row = json.loads(raw_line)
                if not isinstance(row, dict):
                    raise ValueError("journal line is not a JSON object")
                digest = row.get("sha256")
                if not isinstance(digest, str):
                    raise ValueError("missing sha256")
                payload = {k: v for k, v in row.items() if k != "sha256"}
                expected_digest = hashlib.sha256(encoded(payload)).hexdigest()
                if expected_digest != digest:
                    raise ValueError("sha256 mismatch")
                if row.get("previous") != previous or row.get("sequence") != sequence + 1:
                    raise ValueError("broken sequence or previous hash chain")
                state = row.get("state")
                if not isinstance(state, dict):
                    raise ValueError("missing state object")
                for counter in ("attempts", "episodes", "training_attempts", "training_episodes"):
                    val = state.get(counter, 0)
                    if type(val) is not int or val < 0:
                        raise ValueError(f"invalid counter {counter}")
                    if prev_state is not None and val < prev_state.get(counter, 0):
                        raise ValueError(f"journal counter {counter} decreased")
                previous = digest
                sequence = row["sequence"]
                prev_state = state
                events.append(
                    {
                        "sequence": sequence,
                        "event": row.get("event"),
                        "utc": row.get("utc"),
                        "fields": row.get("fields") or {},
                    }
                )
            except (KeyError, TypeError, ValueError) as exc:
                return {
                    "status": "torn",
                    "valid": False,
                    "entries": len(events),
                    "last_sequence": sequence,
                    "last_sha256": previous if sequence else None,
                    "file_sha256": file_sha,
                    "error": f"line {line_no}: {exc}",
                    "state": prev_state,
                    "events": events,
                }

    if prev_state is None:
        return {
            "status": "empty",
            "valid": False,
            "entries": 0,
            "last_sequence": 0,
            "last_sha256": None,
            "file_sha256": file_sha,
            "error": "journal.jsonl contains zero entries",
            "state": None,
            "events": [],
        }

    return {
        "status": "verified",
        "valid": True,
        "entries": len(events),
        "last_sequence": sequence,
        "last_sha256": previous,
        "file_sha256": file_sha,
        "error": None,
        "state": prev_state,
        "events": events,
    }


def _resolve_path(raw: str | None, campaign_dir: Path, lane_dir: Path | None = None) -> Path | None:
    if not raw or not isinstance(raw, str):
        return None
    candidate = Path(raw)
    if candidate.exists():
        return candidate
    for base in [lane_dir, campaign_dir]:
        if base is not None:
            rel = base / candidate.name
            if rel.exists():
                return rel
    return candidate


def _resolve_request_final_key(
    req: dict[str, Any],
    lane_manifest: dict[str, Any] | None,
    panel_rows: list[Any],
) -> str | None:
    pol_raw = str(req.get("policy") or "")
    init_raw = str((lane_manifest or {}).get("initial_policy") or "")
    arm: str | None = None
    if (init_raw and pol_raw == init_raw) or pol_raw.endswith("initial-actor.json"):
        arm = "initial"
    elif pol_raw.endswith("winner.json"):
        arm = "winner"
    if arm is None:
        return None

    scen_raw = str(req.get("scenario") or "")
    if not scen_raw:
        return None
    for idx, row in enumerate(panel_rows):
        if isinstance(row, dict) and str(row.get("path") or "") == scen_raw:
            return f"final-{arm}-{idx:02d}"
    scen_name = Path(scen_raw).name
    name_matches = [
        idx
        for idx, row in enumerate(panel_rows)
        if isinstance(row, dict) and Path(str(row.get("path") or "")).name == scen_name
    ]
    if len(name_matches) == 1:
        return f"final-{arm}-{name_matches[0]:02d}"
    return None


def _extract_outcome_details(res: dict[str, Any], campaign_dir: Path, lane_dir: Path) -> dict[str, Any]:
    """Extract normalized mission, casualties, lost metal, and target damage from a raw result."""
    outcome = res.get("outcome") if isinstance(res.get("outcome"), dict) else {}
    raw_mission = outcome.get("mission") if isinstance(outcome.get("mission"), str) else res.get("requested_mission")
    mission: str | None = None
    if isinstance(raw_mission, str):
        norm = raw_mission.strip().lower()
        if norm in ("raid", "defend"):
            mission = norm
    if mission is None and isinstance(res.get("scenario"), str):
        scen_path = _resolve_path(res.get("scenario"), campaign_dir, lane_dir)
        if scen_path is not None and scen_path.is_file():
            scen_obj, scen_err = _read_json(scen_path)
            if not scen_err and isinstance(scen_obj, dict):
                bots = scen_obj.get("bots")
                side_key = str(res.get("side")) if res.get("side") is not None else "0"
                if isinstance(bots, dict) and isinstance(bots.get(side_key), dict):
                    bot_mission = bots[side_key].get("mission")
                    if isinstance(bot_mission, str) and bot_mission.strip().lower() in ("raid", "defend"):
                        mission = bot_mission.strip().lower()

    raw_losses = outcome.get("losses")
    losses = int(raw_losses) if type(raw_losses) in (int, float) and math.isfinite(raw_losses) else None

    raw_metal = outcome.get("lost_metal")
    if raw_metal is None:
        raw_metal = ((outcome.get("combat_value") or {}).get("lost") or {}).get("metal")
    lost_metal = float(raw_metal) if _is_finite_number(raw_metal) else None

    raw_tdmg = outcome.get("raid_target_damage_fraction")
    if raw_tdmg is None:
        raw_tdmg = outcome.get("target_damage")
    target_damage = float(raw_tdmg) if _is_finite_number(raw_tdmg) else None

    return {
        "mission": mission,
        "losses": losses,
        "lost_metal": lost_metal,
        "target_damage": target_damage,
    }


def _compute_mission_breakdown(
    pairs: list[dict[str, Any]],
    raw_outcomes: dict[str, dict[str, Any]],
) -> dict[str, Any]:
    """Summarize paired final outcomes separately by mission type and count inert raids."""
    buckets: dict[str, dict[str, Any]] = {}
    for pair in pairs:
        i = pair["index"]
        o_init = raw_outcomes.get(f"final-initial-{i:02d}") or {}
        o_win = raw_outcomes.get(f"final-winner-{i:02d}") or {}
        mission = o_init.get("mission") or o_win.get("mission")
        if mission not in ("raid", "defend"):
            continue
        bucket = buckets.setdefault(
            mission,
            {
                "n": 0,
                "initial_success": 0,
                "winner_success": 0,
                "score_delta_sum": 0.0,
                "initial_losses": 0,
                "winner_losses": 0,
                "initial_lost_metal": 0.0,
                "winner_lost_metal": 0.0,
                "inert_cases": 0,
            },
        )
        bucket["n"] += 1
        bucket["initial_success"] += 1 if pair["initial_success"] else 0
        bucket["winner_success"] += 1 if pair["winner_success"] else 0
        bucket["score_delta_sum"] += float(pair["delta"])
        bucket["initial_losses"] += o_init.get("losses") or 0
        bucket["winner_losses"] += o_win.get("losses") or 0
        bucket["initial_lost_metal"] += o_init.get("lost_metal") or 0.0
        bucket["winner_lost_metal"] += o_win.get("lost_metal") or 0.0
        if mission == "raid":
            init_inert = (
                (not pair["initial_success"])
                and (o_init.get("losses") == 0)
                and (float(o_init.get("target_damage") or 0.0) == 0.0)
            )
            win_inert = (
                (not pair["winner_success"])
                and (o_win.get("losses") == 0)
                and (float(o_win.get("target_damage") or 0.0) == 0.0)
            )
            if init_inert and win_inert:
                bucket["inert_cases"] += 1

    out: dict[str, Any] = {}
    for mission in ("raid", "defend"):
        if mission not in buckets:
            continue
        b = buckets[mission]
        entry: dict[str, Any] = {
            "n": b["n"],
            "initial_success": b["initial_success"],
            "winner_success": b["winner_success"],
            "mean_score_delta": b["score_delta_sum"] / b["n"],
            "initial_losses": b["initial_losses"],
            "winner_losses": b["winner_losses"],
            "initial_lost_metal": b["initial_lost_metal"],
            "winner_lost_metal": b["winner_lost_metal"],
        }
        if mission == "raid":
            entry["inert_cases"] = b["inert_cases"]
        out[mission] = entry
    return out


def _summarize_final_pairs(
    lane_idx: int,
    lane_state: dict[str, Any],
    campaign_dir: Path,
    lane_dir: Path,
    lane_manifest: dict[str, Any] | None,
    controls: dict[str, Any],
    initial_sha: str | None,
    winner_sha: str | None,
    lineage_valid: bool,
) -> dict[str, Any]:
    final_dir = lane_dir / "final"
    summary_path = final_dir / "summary.json"
    summary_obj, summary_err = _read_json(summary_path)
    summary_sha = _sha256_file(summary_path)

    expected_count = controls.get("final_cases")
    if type(expected_count) is not int and isinstance(lane_manifest, dict):
        expected_count = len((lane_manifest.get("panels") or {}).get("final") or [])
    if type(expected_count) is not int or expected_count <= 0:
        return {
            "status": "unknown_final_panel",
            "trustworthy": False,
            "expected_cases": expected_count,
            "complete_pairs": 0,
            "missing_pairs": None,
            "reasons": ["missing or invalid expected final_cases count"],
            "summary_sha256": summary_sha,
            "pairs": [],
            "promotion": False,
        }

    expected_keys = {f"final-{label}-{i:02d}" for label in ("initial", "winner") for i in range(expected_count)}
    reasons: list[str] = []
    if not lineage_valid:
        reasons.append("refused_altered_lineage")

    # Collect final result rows from summary.json (preferred if present) and/or journal lane state.
    indexed: dict[str, dict[str, Any]] = {}
    if summary_obj is not None:
        if not isinstance(summary_obj, dict) or not isinstance(summary_obj.get("results"), list):
            reasons.append("malformed_final_summary")
        else:
            for row in summary_obj["results"]:
                if not isinstance(row, dict) or not isinstance(row.get("key"), str):
                    reasons.append("invalid_final_result_row")
                    continue
                key = row["key"]
                if key in indexed:
                    reasons.append(f"duplicate_final_pair_key:{key}")
                else:
                    indexed[key] = dict(row)
    elif summary_err and summary_err != "missing":
        reasons.append(f"summary_{summary_err}")

    state_results = lane_state.get("final_results") if isinstance(lane_state, dict) else None
    if isinstance(state_results, dict):
        for key, row in state_results.items():
            if not isinstance(row, dict):
                continue
            if key in indexed:
                if indexed[key].get("score") != row.get("score") or indexed[key].get("success") != row.get("success"):
                    reasons.append(f"summary_vs_journal_final_mismatch:{key}")
            else:
                indexed[key] = dict(row)

    # Verify individual *-request.json / *-result/result.json provenance when present on disk.
    panel_rows = ((lane_manifest or {}).get("panels") or {}).get("final") or []
    result_hashes: dict[str, str] = {}
    seen_raw_keys: set[str] = set()
    raw_outcomes: dict[str, dict[str, Any]] = {}
    if final_dir.is_dir():
        for req_path in sorted(final_dir.glob("*-request.json")):
            req, req_err = _read_json(req_path)
            if req_err or not isinstance(req, dict):
                continue
            attempt_prefix = req_path.name[: -len("-request.json")]
            receipt_obj, _ = _read_json(campaign_dir / "attempts" / attempt_prefix / "receipt.json")
            if isinstance(receipt_obj, dict) and receipt_obj.get("validated") is False:
                continue
            res_path = final_dir / f"{attempt_prefix}-result" / "result.json"
            if not res_path.is_file():
                continue
            res_sha = _sha256_file(res_path)
            if res_sha:
                result_hashes[attempt_prefix] = res_sha
            res, res_err = _read_json(res_path)
            if res_err or not isinstance(res, dict):
                reasons.append(f"corrupt_final_result_file:{res_path.name}")
                continue
            # Match request/result to final key via explicit key or request policy+scenario.
            matched_key = res.get("key") if isinstance(res.get("key"), str) else None
            if matched_key is None:
                matched_key = _resolve_request_final_key(req, lane_manifest, panel_rows)
            if matched_key:
                if matched_key in seen_raw_keys:
                    reasons.append(f"duplicate_final_pair_key:{matched_key}")
                seen_raw_keys.add(matched_key)
                raw_outcomes[matched_key] = _extract_outcome_details(res, campaign_dir, lane_dir)
                if matched_key not in indexed:
                    indexed[matched_key] = {
                        "key": matched_key,
                        "score": res.get("score"),
                        "success": res.get("success"),
                    }
                elif indexed[matched_key].get("score") != res.get("score") or indexed[matched_key].get("success") != res.get("success"):
                    reasons.append(f"raw_vs_summary_mismatch:{matched_key}")

            # Validate result flags and provenance against lane manifest & frozen policies.
            if res.get("operation") != "evaluate" or res.get("outcome_valid") is not True or res.get("resource_valid") is not True:
                reasons.append(f"invalid_outcome_flags:{attempt_prefix}")
            if not _is_finite_number(res.get("score")) or type(res.get("success")) is not bool:
                reasons.append(f"nonfinite_or_invalid_raw_score:{attempt_prefix}")
            if req.get("seed") is not None and res.get("seed") != req.get("seed"):
                reasons.append(f"mismatched_seed:{attempt_prefix}")
            if req.get("side") is not None and res.get("side") != req.get("side"):
                reasons.append(f"mismatched_side:{attempt_prefix}")

            # Check scenario hash against panel if key or index is known.
            scenario_inputs = [r for r in (res.get("bundle_inputs") or []) if isinstance(r, dict) and r.get("role") == "pipeline_scenario"]
            if len(scenario_inputs) != 1:
                reasons.append(f"missing_pipeline_scenario_input:{attempt_prefix}")
            else:
                sc_sha = scenario_inputs[0].get("sha256")
                if matched_key and matched_key.startswith("final-"):
                    try:
                        idx_num = int(matched_key.rsplit("-", 1)[-1])
                        if 0 <= idx_num < len(panel_rows):
                            exp_panel = panel_rows[idx_num]
                            if sc_sha != exp_panel.get("sha256"):
                                reasons.append(f"mismatched_scenario_sha256:{matched_key}")
                            if res.get("seed") != exp_panel.get("seed"):
                                reasons.append(f"mismatched_panel_seed:{matched_key}")
                    except ValueError:
                        pass

            # Check policy hash against initial/winner actor if matched_key or req['policy'] tells us which arm.
            pol_raw = str(req.get("policy") or "")
            expected_pol_sha = None
            if matched_key and "-initial-" in matched_key:
                expected_pol_sha = initial_sha
            elif matched_key and "-winner-" in matched_key:
                expected_pol_sha = winner_sha
            elif pol_raw.endswith("initial-actor.json"):
                expected_pol_sha = initial_sha
            elif pol_raw.endswith("winner.json"):
                expected_pol_sha = winner_sha
            if expected_pol_sha is not None and res.get("policy_sha256") != expected_pol_sha:
                reasons.append(f"mismatched_policy_sha256:{matched_key or attempt_prefix}")

    # ACH-1305: a journal or summary row is not evidence by itself. Every expected row must be backed by a
    # raw request + result pair on disk, otherwise the pair is unverified and the lane is refused (never
    # silently accepted as "complete" and never imputed).
    for key in sorted(k for k in indexed if k in expected_keys and k not in seen_raw_keys):
        reasons.append(f"unverified_raw_evidence:{key}")

    # Validate every collected row in indexed.
    for key, row in indexed.items():
        if key not in expected_keys:
            reasons.append(f"unexpected_final_key:{key}")
        score = row.get("score")
        if not _is_finite_number(score):
            reasons.append(f"nonfinite_score:{key}")
        if type(row.get("success")) is not bool:
            reasons.append(f"invalid_success_flag:{key}")

    failed_keys = sorted(
        set(
            (lane_state.get("final_failed") or [])
            + ((summary_obj or {}).get("failed_keys") or [])
        )
    )
    missing_keys = sorted(k for k in expected_keys if k not in indexed)

    # Check if any hard refusal occurred.
    refusal_prefixes = (
        "refused_",
        "duplicate_",
        "nonfinite_",
        "mismatched_",
        "invalid_outcome_flags",
        "missing_pipeline_scenario_input",
        "raw_vs_summary_mismatch",
        "summary_vs_journal_final_mismatch",
        "corrupt_",
        "malformed_",
        "unexpected_final_key",
        "unverified_raw_evidence",
    )
    hard_refusal = any(r.startswith(refusal_prefixes) for r in reasons)
    if hard_refusal:
        return {
            "status": "refused",
            "trustworthy": False,
            "expected_cases": expected_count,
            "complete_pairs": 0,
            "missing_pairs": expected_count,
            "missing_keys": missing_keys,
            "failed_keys": failed_keys,
            "reasons": sorted(set(reasons)),
            "summary_sha256": summary_sha,
            "result_sha256s": result_hashes,
            "pairs": [],
            "promotion": False,
        }

    # Pair only complete verified pairs; never impute missing sides as 0/tie/loss.
    pairs: list[dict[str, Any]] = []
    incomplete_indices: list[int] = []
    for i in range(expected_count):
        k_init = f"final-initial-{i:02d}"
        k_win = f"final-winner-{i:02d}"
        if k_init in indexed and k_win in indexed:
            before = indexed[k_init]
            after = indexed[k_win]
            delta = float(after["score"]) - float(before["score"])
            pairs.append(
                {
                    "index": i,
                    "initial": float(before["score"]),
                    "winner": float(after["score"]),
                    "delta": delta,
                    "initial_success": before["success"],
                    "winner_success": after["success"],
                }
            )
        else:
            incomplete_indices.append(i)

    censored = bool(missing_keys or failed_keys or incomplete_indices)
    if not indexed and lane_state.get("stage") in ("reserve", "unused", "failed"):
        return {
            "status": "not_run",
            "trustworthy": True,
            "expected_cases": expected_count,
            "complete_pairs": 0,
            "missing_pairs": expected_count,
            "missing_keys": missing_keys,
            "failed_keys": failed_keys,
            "reasons": [],
            "summary_sha256": summary_sha,
            "result_sha256s": result_hashes,
            "pairs": [],
            "promotion": False,
        }

    n = len(pairs)
    deltas = [p["delta"] for p in pairs]
    if n > 0:
        init_mean = sum(p["initial"] for p in pairs) / n
        win_mean = sum(p["winner"] for p in pairs) / n
        mean_delta = sum(deltas) / n
        sorted_d = sorted(deltas)
        mid = n // 2
        median_delta = sorted_d[mid] if n % 2 == 1 else 0.5 * (sorted_d[mid - 1] + sorted_d[mid])
        gains = sum(1 for d in deltas if d > 0)
        regressions = sum(1 for d in deltas if d < 0)
        ties = sum(1 for d in deltas if d == 0)
        s_to_f = sum(1 for p in pairs if p["initial_success"] and not p["winner_success"])
        f_to_s = sum(1 for p in pairs if not p["initial_success"] and p["winner_success"])
        if n >= 2:
            var = sum((d - mean_delta) ** 2 for d in deltas) / (n - 1)
            sd = math.sqrt(var)
            se = sd / math.sqrt(n)
            half_width = _t_critical_95(n - 1) * se
            ci95 = [mean_delta - half_width, mean_delta + half_width]
        else:
            sd = None
            se = None
            ci95 = None
    else:
        init_mean = win_mean = mean_delta = median_delta = sd = se = ci95 = None
        gains = regressions = ties = s_to_f = f_to_s = 0

    status = "incomplete_censored" if censored else "complete"
    return {
        "status": status,
        "trustworthy": not censored,
        "expected_cases": expected_count,
        "complete_pairs": n,
        "missing_pairs": len(incomplete_indices),
        "incomplete_indices": incomplete_indices,
        "missing_keys": missing_keys,
        "failed_keys": failed_keys,
        "reasons": sorted(set(reasons)),
        "initial_mean": init_mean,
        "winner_mean": win_mean,
        "paired_mean_delta": mean_delta,
        "median_delta": median_delta,
        "min_delta": min(deltas) if deltas else None,
        "max_delta": max(deltas) if deltas else None,
        "sd_delta": sd,
        "se_delta": se,
        "ci95_delta": ci95,
        "gains": gains,
        "regressions": regressions,
        "ties": ties,
        "success_to_failure": s_to_f,
        "failure_to_success": f_to_s,
        "summary_sha256": summary_sha,
        "result_sha256s": result_hashes,
        "mission_breakdown": _compute_mission_breakdown(pairs, raw_outcomes),
        "pairs": pairs,
        "promotion": False,
        "interpretation": (
            "Incomplete/censored finals: missing pairs are not treated as ties, losses, or zero scores."
            if censored
            else "Complete paired held-out evaluation; development-selected actor only, no automatic promotion."
        ),
    }


def _analyze_lane(
    lane_idx: int,
    lane_entry: dict[str, Any],
    lane_state: dict[str, Any],
    campaign_dir: Path,
    controls: dict[str, Any],
) -> dict[str, Any]:
    lane_dir = _resolve_path(lane_entry.get("root"), campaign_dir) or (campaign_dir / "lanes" / f"lane-{lane_idx:02d}")
    lmanifest_path = lane_dir / "manifest.json"
    lane_manifest, lmanifest_err = _read_json(lmanifest_path)
    lmanifest_sha = _sha256_file(lmanifest_path)

    lineage_reasons: list[str] = []
    if lmanifest_err or not isinstance(lane_manifest, dict):
        lineage_reasons.append(f"lane_manifest_{lmanifest_err or 'invalid'}")

    initial_policy_path = _resolve_path((lane_manifest or {}).get("initial_policy"), campaign_dir, lane_dir)
    initial_policy_obj, init_pol_err = _read_json(initial_policy_path) if initial_policy_path else (None, "missing")
    initial_policy_file_sha = _sha256_file(initial_policy_path) if initial_policy_path else None
    initial_actor_sha = _actor_sha256(initial_policy_obj) if initial_policy_obj is not None else None

    run_dir = _resolve_path(lane_state.get("run"), campaign_dir, lane_dir) if lane_state.get("run") else None
    initial_state_path = (run_dir / "initial-state.json") if run_dir else None
    checkpoint_path = (run_dir / "checkpoint.json") if run_dir else None

    initial_state_obj, _ = _read_json(initial_state_path) if initial_state_path else (None, "missing")
    checkpoint_obj, checkpoint_err = _read_json(checkpoint_path) if checkpoint_path else (None, "missing")
    initial_state_sha = _sha256_file(initial_state_path) if initial_state_path else None
    checkpoint_file_sha = _sha256_file(checkpoint_path) if checkpoint_path else None

    # Validate initial-state lineage when present.
    if isinstance(initial_state_obj, dict) and isinstance(lane_manifest, dict):
        init_ckpt = initial_state_obj.get("checkpoint") or {}
        init_ckpt_actor_sha = _actor_sha256(init_ckpt.get("actor"))
        if initial_actor_sha is not None and init_ckpt_actor_sha != initial_actor_sha:
            lineage_reasons.append("initial_state_actor_mismatch")
        cfg_path = _resolve_path(lane_manifest.get("config"), campaign_dir, lane_dir)
        if cfg_path and cfg_path.is_file():
            if initial_state_obj.get("config_source_sha256") != _sha256_file(cfg_path):
                lineage_reasons.append("initial_state_config_sha_mismatch")
        trainer_path = _resolve_path(lane_manifest.get("trainer"), campaign_dir, lane_dir)
        if trainer_path and trainer_path.is_file():
            if initial_state_obj.get("executable_sha256") != _sha256_file(trainer_path):
                lineage_reasons.append("initial_state_trainer_sha_mismatch")

    # Validate latest checkpoint & development-selected best_actor lineage.
    dev_selected_info: dict[str, Any] = {
        "best_iteration": None,
        "best_development_score": None,
        "best_actor_sha256": None,
        "winner_file_sha256": None,
        "recorded_winner_sha256": lane_state.get("winner_sha256"),
    }
    latest_info: dict[str, Any] = {
        "completed_iterations": lane_state.get("last_commit", 0),
        "completed_episodes": (lane_state.get("snapshot") or {}).get("completed_episodes"),
        "native_ticks": (lane_state.get("snapshot") or {}).get("native_ticks"),
        "actor_sha256": None,
        "checkpoint_sha256": checkpoint_file_sha,
    }

    if isinstance(checkpoint_obj, dict):
        ckpt_iter = checkpoint_obj.get("completed_iterations")
        if type(ckpt_iter) is not int or ckpt_iter < 0:
            lineage_reasons.append("invalid_checkpoint_iterations")
        elif ckpt_iter < lane_state.get("last_commit", 0):
            lineage_reasons.append("checkpoint_behind_committed_journal")
        latest_info["completed_iterations"] = ckpt_iter
        latest_info["completed_episodes"] = checkpoint_obj.get("completed_episodes")
        latest_info["native_ticks"] = checkpoint_obj.get("native_ticks")
        latest_info["actor_sha256"] = _actor_sha256(checkpoint_obj.get("actor"))

        dev_selected_info["best_iteration"] = checkpoint_obj.get("best_iteration")
        dev_selected_info["best_development_score"] = checkpoint_obj.get("best_development_score")
        dev_selected_info["best_actor_sha256"] = _actor_sha256(checkpoint_obj.get("best_actor"))

        expected_build = (lane_manifest or {}).get("build_identity") or {}
        ckpt_build = checkpoint_obj.get("build_identity") or {}
        if any(ckpt_build.get(k) != v for k, v in expected_build.items() if k != "stage"):
            lineage_reasons.append("checkpoint_build_identity_mismatch")
    elif run_dir is not None and lane_state.get("last_commit", 0) > 0:
        lineage_reasons.append(f"committed_checkpoint_{checkpoint_err or 'missing'}")

    winner_path = lane_dir / "final" / "winner.json"
    winner_obj, winner_err = _read_json(winner_path)
    winner_file_sha = _sha256_file(winner_path)
    dev_selected_info["winner_file_sha256"] = winner_file_sha
    winner_actor_sha = _actor_sha256(winner_obj) if winner_obj is not None else None
    dev_selected_info["winner_actor_sha256"] = winner_actor_sha

    if winner_path.is_file():
        if winner_err or winner_actor_sha is None:
            lineage_reasons.append("corrupt_winner_json")
        if lane_state.get("winner_sha256") and winner_file_sha != lane_state["winner_sha256"]:
            lineage_reasons.append("winner_file_sha_mismatch_vs_journal")
        if dev_selected_info["best_actor_sha256"] and winner_actor_sha != dev_selected_info["best_actor_sha256"]:
            lineage_reasons.append("winner_actor_differs_from_checkpoint_best_actor")
    elif lane_state.get("winner_sha256"):
        lineage_reasons.append("missing_frozen_winner_json")

    lineage_valid = len(lineage_reasons) == 0

    stage = lane_state.get("stage")
    if stage == "completed":
        category = "completed"
    elif stage in ("reserve", "unused"):
        category = "unused_reserve"
    elif stage == "failed":
        category = "retired_or_failed"
    else:
        category = "interrupted_or_in_progress"

    finals = _summarize_final_pairs(
        lane_idx=lane_idx,
        lane_state=lane_state,
        campaign_dir=campaign_dir,
        lane_dir=lane_dir,
        lane_manifest=lane_manifest,
        controls=controls,
        initial_sha=initial_policy_file_sha,
        winner_sha=winner_file_sha or lane_state.get("winner_sha256"),
        lineage_valid=lineage_valid,
    )

    return {
        "lane": lane_idx,
        "root": str(lane_dir),
        "stage": stage,
        "category": category,
        "training_reason": lane_state.get("training_reason"),
        "gate_passed": lane_state.get("gate"),
        "startups": lane_state.get("startups"),
        "recoveries": lane_state.get("recoveries"),
        "failures": lane_state.get("failures"),
        "lineage": {
            "valid": lineage_valid,
            "status": "verified" if lineage_valid else "refused_altered_lineage",
            "reasons": sorted(set(lineage_reasons)),
            "lane_manifest_sha256": lmanifest_sha,
            "initial_state_sha256": initial_state_sha,
        },
        "checkpoints": {
            "initial": {
                "path": str(initial_policy_path) if initial_policy_path else None,
                "file_sha256": initial_policy_file_sha,
                "actor_sha256": initial_actor_sha,
                "error": init_pol_err if init_pol_err != "missing" else None,
            },
            "development_selected": dev_selected_info,
            "latest": latest_info,
        },
        "finals": finals,
    }


def _reconcile_attempts(campaign_dir: Path, journal: dict[str, Any], lanes: list[dict[str, Any]]) -> dict[str, Any]:
    state = journal.get("state") or {}
    charged_attempts = state.get("attempts", 0) if isinstance(state, dict) else 0
    charged_episodes = state.get("episodes", 0) if isinstance(state, dict) else 0
    charged_train_attempts = state.get("training_attempts", 0) if isinstance(state, dict) else 0
    charged_train_episodes = state.get("training_episodes", 0) if isinstance(state, dict) else 0

    committed_updates = 0
    committed_episodes: int | None = 0
    for lane in lanes:
        latest = lane["checkpoints"]["latest"]
        committed_updates += latest.get("completed_iterations") or 0
        ep = latest.get("completed_episodes")
        if ep is None and (latest.get("completed_iterations") or 0) > 0:
            committed_episodes = None
        elif committed_episodes is not None and ep is not None:
            committed_episodes += ep

    receipts_by_action: dict[str, int] = {}
    attempts_dir = campaign_dir / "attempts"
    if attempts_dir.is_dir():
        for rec_path in sorted(attempts_dir.glob("*/receipt.json")):
            rec, rec_err = _read_json(rec_path)
            if rec_err or not isinstance(rec, dict):
                receipts_by_action["corrupt_receipt"] = receipts_by_action.get("corrupt_receipt", 0) + 1
                continue
            label = str(rec.get("action") or rec.get("reason") or "unknown")
            receipts_by_action[label] = receipts_by_action.get(label, 0) + 1

    pending = state.get("pending") if isinstance(state, dict) else {}
    pending_count = len(pending) if isinstance(pending, dict) else 0
    uncommitted_train_episodes = (
        max(0, charged_train_episodes - committed_episodes)
        if (type(charged_train_episodes) is int and committed_episodes is not None)
        else None
    )

    return {
        "charged_attempts": charged_attempts,
        "charged_episodes": charged_episodes,
        "charged_training_attempts": charged_train_attempts,
        "charged_training_episodes": charged_train_episodes,
        "charged_final_attempts": (
            charged_attempts - charged_train_attempts
            if type(charged_attempts) is int and type(charged_train_attempts) is int
            else None
        ),
        "charged_final_episodes": (
            charged_episodes - charged_train_episodes
            if type(charged_episodes) is int and type(charged_train_episodes) is int
            else None
        ),
        "committed_updates": committed_updates,
        "committed_episodes": committed_episodes,
        "uncommitted_training_episodes": uncommitted_train_episodes,
        "pending_attempts_in_state": pending_count,
        "receipt_actions": receipts_by_action,
    }


def analyze_campaign(campaign_dir: Path) -> dict[str, Any]:
    campaign_dir = Path(campaign_dir).resolve()
    manifest_path = campaign_dir / "resilient-manifest.json"
    journal_path = campaign_dir / "journal.jsonl"
    status_path = campaign_dir / "status.json"

    manifest, manifest_err = _read_json(manifest_path)
    manifest_sha = _sha256_file(manifest_path)
    status_obj, status_err = _read_json(status_path)
    status_sha = _sha256_file(status_path)
    journal = _verify_journal(journal_path)
    tree_bytes, file_count = _tree_bytes(campaign_dir)

    issues: list[str] = []
    if manifest_err or not isinstance(manifest, dict):
        issues.append(f"manifest_{manifest_err or 'invalid'}")
    if not journal["valid"]:
        issues.append(f"journal_{journal['status']}: {journal['error']}")

    controls = (manifest or {}).get("controls") or {}
    limits = (manifest or {}).get("limits") or {}
    lane_entries = (manifest or {}).get("lanes") or []
    state = journal.get("state") or {}
    state_lanes = state.get("lanes") if isinstance(state, dict) else None

    lanes_out: list[dict[str, Any]] = []
    if isinstance(lane_entries, list):
        for idx, entry in enumerate(lane_entries):
            lstate = state_lanes[idx] if isinstance(state_lanes, list) and idx < len(state_lanes) else {}
            lanes_out.append(_analyze_lane(idx, entry, lstate, campaign_dir, controls))

    if isinstance(state_lanes, list) and len(state_lanes) != len(lane_entries):
        issues.append(f"lane_count_mismatch: manifest={len(lane_entries)}, journal={len(state_lanes)}")

    for lane in lanes_out:
        if not lane["lineage"]["valid"]:
            issues.append(f"lane_{lane['lane']}_lineage_refused: {', '.join(lane['lineage']['reasons'])}")
        if lane["finals"]["status"] == "refused":
            issues.append(f"lane_{lane['lane']}_finals_refused: {', '.join(lane['finals']['reasons'])}")
        elif lane["finals"]["status"] == "incomplete_censored":
            issues.append(f"lane_{lane['lane']}_finals_incomplete_censored")

    # Detect status.json vs journal.jsonl counter disagreement.
    if isinstance(status_obj, dict) and isinstance(state, dict) and journal["valid"]:
        if status_obj.get("charged_attempts") is not None and status_obj.get("charged_attempts") != state.get("attempts"):
            issues.append("status_vs_journal_charged_attempts_mismatch")
        if status_obj.get("charged_episodes") is not None and status_obj.get("charged_episodes") != state.get("episodes"):
            issues.append("status_vs_journal_charged_episodes_mismatch")
        if status_obj.get("terminal") is not None and status_obj.get("terminal") != state.get("terminal"):
            issues.append("status_vs_journal_terminal_mismatch")

    reconciliation = _reconcile_attempts(campaign_dir, journal, lanes_out)
    terminal = state.get("terminal") if isinstance(state, dict) else None
    blocked = state.get("blocked") if isinstance(state, dict) else None

    lane_groups = {
        "completed": [l["lane"] for l in lanes_out if l["category"] == "completed"],
        "retired_or_failed": [l["lane"] for l in lanes_out if l["category"] == "retired_or_failed"],
        "unused_reserves": [l["lane"] for l in lanes_out if l["category"] == "unused_reserve"],
        "interrupted_or_in_progress": [l["lane"] for l in lanes_out if l["category"] == "interrupted_or_in_progress"],
    }

    authority_conflict = any(issue.startswith(("manifest_", "journal_", "lane_count_mismatch:",
                                             "status_vs_journal_")) for issue in issues)
    if not journal["valid"] or manifest_err or authority_conflict:
        overall_status = "refused_corrupt_or_incomplete_authority"
    elif blocked:
        overall_status = "terminal_blocked"
    elif terminal is True:
        any_bad = any(
            (not l["lineage"]["valid"]) or l["finals"]["status"] in ("refused", "incomplete_censored")
            for l in lanes_out
        )
        overall_status = "terminal_with_refusals_or_censored_finals" if any_bad else "terminal_verified"
    else:
        overall_status = "non_terminal_interrupted_or_running"

    return {
        "schema": SCHEMA,
        "generated_utc": datetime.now(timezone.utc).isoformat(),
        "campaign_dir": str(campaign_dir),
        "overall_status": overall_status,
        "trustworthy": journal["valid"] and manifest_err is None and not authority_conflict and not any(
            (not l["lineage"]["valid"]) or l["finals"]["status"] == "refused" for l in lanes_out
        ),
        "terminal": terminal,
        "blocked": blocked,
        "pooling_allowed": False,
        "promotion": False,
        "launch_authority": {
            "relaunch_permitted": False,
            "checkpoint_bytes_complete": None,
            "note": "This report never grants permission to relaunch or extend a campaign. A terminal "
                    "campaign stays closed and spent allowance is not refunded; whether retained checkpoint "
                    "bytes are complete is assessed only by the lineage auditor (audit_training_lineage.py).",
        },
        "inputs": {
            "manifest_sha256": manifest_sha,
            "journal_sha256": journal["file_sha256"],
            "journal_last_entry_sha256": journal["last_sha256"],
            "journal_status": journal["status"],
            "journal_entries": journal["entries"],
            "journal_error": journal["error"],
            "status_sha256": status_sha,
            "status_error": status_err if status_err != "missing" else None,
        },
        "resources": {
            "cap_bytes": manifest.get("cap_bytes") if isinstance(manifest, dict) else None,
            "min_free_bytes": manifest.get("min_free_bytes") if isinstance(manifest, dict) else None,
            "measured_tree_bytes": tree_bytes,
            "measured_file_count": file_count,
            "limits": limits,
            "controls": {
                k: controls.get(k)
                for k in (
                    "slots", "reserves", "workers", "iterations", "chunk",
                    "recoveries", "consecutive_recoveries", "final_retries",
                    "train_cases", "development_cases", "final_cases",
                    "train_deadline", "final_deadline",
                )
            } if isinstance(controls, dict) else {},
        },
        "reconciliation": reconciliation,
        "lane_groups": lane_groups,
        "issues": sorted(set(issues)),
        "lanes": lanes_out,
    }


def format_markdown(report: dict[str, Any]) -> str:
    lines = [
        f"# Resilient Campaign Analysis ({report['schema']})",
        "",
        f"- **Campaign:** `{report['campaign_dir']}`",
        f"- **Overall status:** `{report['overall_status']}` (trustworthy={report['trustworthy']}, terminal={report['terminal']}, blocked={report['blocked']})",
        f"- **Journal:** `{report['inputs']['journal_status']}` ({report['inputs']['journal_entries']} entries, file SHA-256 `{report['inputs']['journal_sha256']}`)",
        f"- **Manifest SHA-256:** `{report['inputs']['manifest_sha256']}`",
        "- **Pooling / promotion:** independent lanes are never pooled (`pooling_allowed=False`, `promotion=False`).",
        "- **Relaunch:** this report never permits relaunching or extending a campaign (`relaunch_permitted=False`); "
        "checkpoint-byte completeness is assessed only by the lineage auditor.",
        "",
        "## Work Reconciliation",
        "",
    ]
    rec = report["reconciliation"]
    lines.extend(
        [
            f"- Charged attempts: {rec['charged_attempts']} (training={rec['charged_training_attempts']}, final={rec['charged_final_attempts']})",
            f"- Charged episodes: {rec['charged_episodes']} (training={rec['charged_training_episodes']}, final={rec['charged_final_episodes']})",
            f"- Committed updates: {rec['committed_updates']} | Committed episodes: {rec['committed_episodes']} | Uncommitted training episodes: {rec['uncommitted_training_episodes']}",
            f"- Disk usage: {report['resources']['measured_tree_bytes']} bytes across {report['resources']['measured_file_count']} files (cap={report['resources']['cap_bytes']}, min_free={report['resources']['min_free_bytes']})",
            "",
        ]
    )

    groups = report["lane_groups"]
    lines.extend(
        [
            "## Lane Disposition",
            "",
            f"- Completed: {groups['completed']}",
            f"- Retired or failed: {groups['retired_or_failed']}",
            f"- Unused reserves: {groups['unused_reserves']}",
            f"- Interrupted or in progress: {groups['interrupted_or_in_progress']}",
            "",
        ]
    )

    if report["issues"]:
        lines.append("## Issues and Refusals")
        lines.append("")
        for issue in report["issues"]:
            lines.append(f"- `{issue}`")
        lines.append("")

    lines.append("## Per-Lane Summary")
    lines.append("")
    for lane in report["lanes"]:
        ckpts = lane["checkpoints"]
        finals = lane["finals"]
        lines.append(
            f"### Lane {lane['lane']:02d} — `{lane['stage']}` ({lane['category']}, reason=`{lane['training_reason']}`)"
        )
        lines.append("")
        lines.append(
            f"- Lineage: `{lane['lineage']['status']}`"
            + (f" ({', '.join(lane['lineage']['reasons'])})" if lane["lineage"]["reasons"] else "")
        )
        lines.append(
            f"- Checkpoints: initial actor `{ckpts['initial']['actor_sha256']}`, "
            f"dev-selected best_iter={ckpts['development_selected']['best_iteration']} "
            f"(dev_score={ckpts['development_selected']['best_development_score']}, "
            f"winner_sha=`{ckpts['development_selected']['winner_file_sha256']}`), "
            f"latest iter={ckpts['latest']['completed_iterations']}"
        )
        if finals["status"] in ("complete", "incomplete_censored"):
            ci = finals.get("ci95_delta")
            ci_str = f"[{ci[0]:.4f}, {ci[1]:.4f}]" if ci else "unavailable"
            lines.append(
                f"- Finals (`{finals['status']}`): {finals['complete_pairs']}/{finals['expected_cases']} complete pairs, "
                f"mean_delta={finals['paired_mean_delta']:.4f}, 95% CI={ci_str}, "
                f"gains={finals['gains']}, regressions={finals['regressions']}, ties={finals['ties']}"
                if finals["paired_mean_delta"] is not None
                else f"- Finals (`{finals['status']}`): 0/{finals['expected_cases']} complete pairs"
            )
            mb = finals.get("mission_breakdown") or {}
            mission_parts: list[str] = []
            for mname in ("raid", "defend"):
                mstats = mb.get(mname)
                if not mstats or (mstats.get("n") or 0) <= 0:
                    continue
                extra = f", inert={mstats.get('inert_cases', 0)}" if mname == "raid" else ""
                mission_parts.append(
                    f"{mname}: {mstats['initial_success']}->{mstats['winner_success']}/{mstats['n']} wins "
                    f"(mean_delta={mstats['mean_score_delta']:.4f}{extra})"
                )
            if mission_parts:
                lines.append(f"  - Mission breakdown: {'; '.join(mission_parts)}")
        else:
            lines.append(f"- Finals (`{finals['status']}`): reasons={finals.get('reasons', [])}")
        lines.append("")

    return "\n".join(lines)


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("campaign", type=Path, help="Path to resilient campaign directory.")
    parser.add_argument(
        "--format",
        choices=("json", "markdown", "both"),
        default="json",
        help="Stdout format (default: json).",
    )
    parser.add_argument("--json-out", type=Path, default=None, help="Optional separate JSON output file.")
    parser.add_argument("--markdown-out", type=Path, default=None, help="Optional separate Markdown output file.")
    parser.add_argument(
        "--replace-existing",
        action="store_true",
        help="Explicitly allow replacing an existing report file (never a source file or link alias).",
    )
    args = parser.parse_args(argv)

    # ACH-1305: validate every output before reading or writing anything.
    protected_roots, protected_files = report_output.discover_package_sources(args.campaign)
    guard = dict(protected_roots=protected_roots, protected_files=protected_files,
                 replace_existing=args.replace_existing)
    try:
        report_output.check_destinations(
            [("--json-out", args.json_out, None), ("--markdown-out", args.markdown_out, None)], **guard)
    except report_output.ReportOutputError as exc:
        print(f"report output refused (nothing written): {exc}", file=sys.stderr)
        return 2

    report = analyze_campaign(args.campaign)
    md = format_markdown(report)
    js = json.dumps(report, indent=2) + "\n"

    try:
        report_output.publish_reports(
            [("--json-out", args.json_out, js), ("--markdown-out", args.markdown_out, md)], **guard)
    except report_output.ReportOutputError as exc:
        print(f"report output refused (nothing written): {exc}", file=sys.stderr)
        return 2

    if args.format == "json":
        print(js, end="")
    elif args.format == "markdown":
        print(md)
    else:
        print(js, end="")
        print("\n---\n")
        print(md)

    return 0 if report["trustworthy"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
