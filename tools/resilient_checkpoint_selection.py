#!/usr/bin/env python3
"""Noise-robust checkpoint selection rules for resilient training campaigns.

Implements two complementary selection filters that reject best-of-N winner's-curse
spikes on small noisy development panels:
1. ``select_from_history``: neighborhood-mean and minimum-gain filtering over
   training history checkpoints (with optional Raid progress non-regression).
2. ``select_stratified_panel_r1``: paired stratified-panel rule (ACH-1304 R1)
   requiring Delta_k >= z * SE_k and mission-specific net-win guards.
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

import analyze_resilient_training as analyzer


def select_from_history(
    rows: list[dict[str, Any]],
    initial_score: float,
    *,
    window: int = 5,
    min_gain: float = 31.25,
    archive_interval: int | None = 10,
    initial_raid_progress: float | None = None,
) -> dict[str, Any]:
    """Select a noise-robust checkpoint from training.jsonl rows or keep initial."""
    ordered = sorted(rows, key=lambda r: int(r.get("iteration", 0)))
    init_score = float(initial_score)

    if not ordered:
        return {
            "selected_iteration": 0,
            "selected_policy": "initial",
            "selected_score": init_score,
            "selected_neighborhood_mean": init_score,
            "initial_score": init_score,
            "naive_best_iteration": 0,
            "naive_best_score": init_score,
            "rejection_reason": "no_training_iterations",
            "candidate_count": 0,
            "passing_count": 0,
        }

    scores = [float(r["development_score"]) for r in ordered]
    naive_best_idx = max(range(len(ordered)), key=lambda idx: (scores[idx], -int(ordered[idx]["iteration"])))
    naive_nonzero_score = scores[naive_best_idx]
    naive_nonzero_iter = int(ordered[naive_best_idx]["iteration"])
    if naive_nonzero_score > init_score:
        naive_best_iteration = naive_nonzero_iter
        naive_best_score = naive_nonzero_score
    else:
        naive_best_iteration = 0
        naive_best_score = init_score

    evaluated: list[dict[str, Any]] = []
    passing: list[dict[str, Any]] = []

    for idx, row in enumerate(ordered):
        iteration = int(row["iteration"])
        if iteration <= 0:
            continue
        if archive_interval is not None and archive_interval > 0 and (iteration % archive_interval) != 0:
            continue
        lo = max(0, idx - window)
        hi = min(len(ordered), idx + window + 1)
        nbr_mean = sum(scores[lo:hi]) / (hi - lo)
        score = scores[idx]

        cond_gain = score >= init_score + float(min_gain)
        cond_nbr = nbr_mean >= init_score + 0.5 * float(min_gain)
        raid_prog = (row.get("development_reward_components") or {}).get("raid_progress")
        if initial_raid_progress is not None and isinstance(raid_prog, (int, float)):
            cond_raid = float(raid_prog) >= float(initial_raid_progress)
        else:
            cond_raid = True

        if not cond_gain:
            reason = "below_min_gain_threshold"
        elif not cond_nbr:
            reason = "isolated_spike_below_neighborhood_floor"
        elif not cond_raid:
            reason = "raid_progress_regression"
        else:
            reason = None

        entry = {
            "iteration": iteration,
            "score": score,
            "neighborhood_mean": nbr_mean,
            "raid_progress": float(raid_prog) if isinstance(raid_prog, (int, float)) else None,
            "rejection_reason": reason,
        }
        evaluated.append(entry)
        if reason is None:
            passing.append(entry)

    if passing:
        best = max(
            passing,
            key=lambda e: (e["neighborhood_mean"], e["score"], -e["iteration"]),
        )
        return {
            "selected_iteration": best["iteration"],
            "selected_policy": f"iteration-{best['iteration']:06d}",
            "selected_score": best["score"],
            "selected_neighborhood_mean": best["neighborhood_mean"],
            "initial_score": init_score,
            "naive_best_iteration": naive_best_iteration,
            "naive_best_score": naive_best_score,
            "rejection_reason": None,
            "candidate_count": len(evaluated),
            "passing_count": len(passing),
        }

    if evaluated:
        top_rejected = max(evaluated, key=lambda e: (e["score"], e["neighborhood_mean"], -e["iteration"]))
        rejection_reason = top_rejected["rejection_reason"]
    else:
        rejection_reason = (
            "below_min_gain_threshold"
            if naive_nonzero_score < init_score + float(min_gain)
            else "no_archived_candidates_at_interval"
        )

    return {
        "selected_iteration": 0,
        "selected_policy": "initial",
        "selected_score": init_score,
        "selected_neighborhood_mean": init_score,
        "initial_score": init_score,
        "naive_best_iteration": naive_best_iteration,
        "naive_best_score": naive_best_score,
        "rejection_reason": rejection_reason,
        "candidate_count": len(evaluated),
        "passing_count": 0,
    }


def select_stratified_panel_r1(
    initial_outcomes: list[dict[str, Any]],
    candidate_outcomes: dict[str, list[dict[str, Any]]],
    *,
    z_threshold: float = 2.87,
) -> dict[str, Any]:
    """Select candidate policy under ACH-1304 R1 stratified panel rule or keep 'initial'."""
    init_by_case = {str(row["case"]): row for row in initial_outcomes}
    if not init_by_case:
        raise ValueError("initial_outcomes must be non-empty")

    evals: dict[str, dict[str, Any]] = {}
    passing: list[tuple[str, float]] = []

    for name, rows in candidate_outcomes.items():
        cand_by_case = {str(row["case"]): row for row in rows}
        if set(cand_by_case.keys()) != set(init_by_case.keys()):
            raise ValueError(f"candidate '{name}' case keys do not match initial_outcomes")

        diffs: list[float] = []
        defend_net_wins = 0
        raid_net_wins = 0
        for case_id in sorted(init_by_case):
            b = init_by_case[case_id]
            c = cand_by_case[case_id]
            diffs.append(float(c["score"]) - float(b["score"]))
            mission = str(b.get("mission") or c.get("mission") or "").strip().lower()
            win_diff = (1 if bool(c["success"]) else 0) - (1 if bool(b["success"]) else 0)
            if mission == "defend":
                defend_net_wins += win_diff
            elif mission == "raid":
                raid_net_wins += win_diff

        n = len(diffs)
        delta = sum(diffs) / n
        if n >= 2:
            var = sum((d - delta) ** 2 for d in diffs) / (n - 1)
            se = math.sqrt(var) / math.sqrt(n)
        else:
            se = 0.0

        if se > 0.0:
            z_stat = delta / se
            passes_se = delta >= z_threshold * se
        else:
            z_stat = float("inf") if delta > 0.0 else (0.0 if delta == 0.0 else float("-inf"))
            passes_se = delta > 0.0

        passes_defend = defend_net_wins >= -1
        passes_raid = raid_net_wins >= 0
        passed = bool(passes_se and passes_defend and passes_raid)

        reasons: list[str] = []
        if not passes_se:
            reasons.append("below_se_z_floor")
        if not passes_defend:
            reasons.append("defend_net_wins_below_minus_1")
        if not passes_raid:
            reasons.append("raid_net_wins_negative")

        evals[name] = {
            "n": n,
            "mean_delta": delta,
            "se_delta": se,
            "z_stat": z_stat,
            "required_delta": z_threshold * se,
            "defend_net_wins": defend_net_wins,
            "raid_net_wins": raid_net_wins,
            "passed": passed,
            "rejection_reasons": reasons,
        }
        if passed:
            passing.append((name, delta))

    if passing:
        best_name, best_delta = max(passing, key=lambda item: (item[1], item[0]))
        return {
            "selected": best_name,
            "promoted": True,
            "best_mean_delta": best_delta,
            "z_threshold": z_threshold,
            "candidates": evals,
        }

    return {
        "selected": "initial",
        "promoted": False,
        "best_mean_delta": 0.0,
        "z_threshold": z_threshold,
        "candidates": evals,
    }


def _lane_case_missions(campaign_dir: Path, lane_dir: Path) -> dict[int, str]:
    """Resolve final-panel case index -> normalized mission ('raid'/'defend') from raw results."""
    manifest_path = lane_dir / "manifest.json"
    lane_manifest, manifest_err = analyzer._read_json(manifest_path)
    if manifest_err or not isinstance(lane_manifest, dict):
        return {}
    panel_rows = (lane_manifest.get("panels") or {}).get("final") or []
    final_dir = lane_dir / "final"
    if not final_dir.is_dir():
        return {}

    missions: dict[int, str] = {}
    for req_path in sorted(final_dir.glob("*-request.json")):
        req, req_err = analyzer._read_json(req_path)
        if req_err or not isinstance(req, dict):
            continue
        aid = req_path.name[: -len("-request.json")]
        res_path = final_dir / f"{aid}-result" / "result.json"
        res, res_err = analyzer._read_json(res_path)
        if res_err or not isinstance(res, dict):
            continue
        key = res.get("key") if isinstance(res.get("key"), str) else analyzer._resolve_request_final_key(req, lane_manifest, panel_rows)
        if not key or not key.startswith("final-"):
            continue
        try:
            idx = int(key.rsplit("-", 1)[-1])
        except ValueError:
            continue
        if idx in missions:
            continue
        details = analyzer._extract_outcome_details(res, campaign_dir, lane_dir)
        if details.get("mission"):
            missions[idx] = details["mission"]
    return missions


def evaluate_campaign_finals_r1(
    run_root: Path,
    *,
    z_threshold: float = 2.87,
) -> dict[str, Any]:
    """Score verified completed lanes under the ACH-1304 R1 stratified panel rule."""
    campaign_dir = Path(run_root).resolve()
    if not (campaign_dir / "resilient-manifest.json").is_file():
        return {
            "available": False,
            "campaign": str(campaign_dir),
            "z_threshold": z_threshold,
            "lanes": {},
            "promoted_lanes": [],
        }

    report = analyzer.analyze_campaign(campaign_dir)
    if not report.get("trustworthy"):
        return {
            "available": False,
            "campaign": str(campaign_dir),
            "z_threshold": z_threshold,
            "issues": report.get("issues", []),
            "lanes": {},
            "promoted_lanes": [],
        }

    per_lane: dict[str, Any] = {}
    promoted_lanes: list[str] = []
    for lane in report.get("lanes") or []:
        finals = lane.get("finals") or {}
        if not (lane.get("lineage", {}).get("valid") and finals.get("trustworthy") and finals.get("status") == "complete"):
            continue
        pairs = finals.get("pairs") or []
        if not pairs:
            continue
        lane_name = f"lane-{lane['lane']:02d}"
        lane_dir = Path(lane["root"])
        missions = _lane_case_missions(campaign_dir, lane_dir)
        init_outcomes = [
            {
                "case": f"{p['index']:02d}",
                "mission": missions.get(p["index"], ""),
                "score": p["initial"],
                "success": p["initial_success"],
            }
            for p in pairs
        ]
        win_outcomes = [
            {
                "case": f"{p['index']:02d}",
                "mission": missions.get(p["index"], ""),
                "score": p["winner"],
                "success": p["winner_success"],
            }
            for p in pairs
        ]
        r1 = select_stratified_panel_r1(init_outcomes, {"winner": win_outcomes}, z_threshold=z_threshold)
        cand = r1["candidates"]["winner"]
        per_lane[lane_name] = {
            "selected": r1["selected"],
            "promoted": r1["promoted"],
            "n": cand["n"],
            "mean_delta": cand["mean_delta"],
            "se_delta": cand["se_delta"],
            "z_stat": cand["z_stat"],
            "raid_net_wins": cand["raid_net_wins"],
            "defend_net_wins": cand["defend_net_wins"],
            "rejection_reasons": cand["rejection_reasons"],
        }
        if r1["promoted"]:
            promoted_lanes.append(lane_name)

    return {
        "available": True,
        "campaign": str(campaign_dir),
        "z_threshold": z_threshold,
        "lanes": per_lane,
        "promoted_lanes": promoted_lanes,
    }


def inspect_campaign(
    run_root: Path,
    *,
    window: int = 5,
    min_gain: float = 31.25,
    archive_interval: int | None = 10,
    z_threshold: float = 2.87,
) -> dict[str, Any]:
    """Compare original best-of-N checkpoint selection against noise-robust selection."""
    finals_r1 = evaluate_campaign_finals_r1(run_root, z_threshold=z_threshold)
    lanes_dir = Path(run_root) / "lanes"
    lanes_out: list[dict[str, Any]] = []
    if lanes_dir.is_dir():
        for lane_dir in sorted(lanes_dir.iterdir()):
            if not lane_dir.is_dir():
                continue
            ldirs = sorted(d for d in lane_dir.glob("learning-*") if d.is_dir())
            if not ldirs:
                continue
            ldir = ldirs[-1]
            init_path = ldir / "initial-state.json"
            ckpt_path = ldir / "checkpoint.json"
            train_path = ldir / "training.jsonl"
            if not (init_path.is_file() and ckpt_path.is_file() and train_path.is_file()):
                continue
            init_ckpt = json.loads(init_path.read_text(encoding="utf-8-sig")).get("checkpoint") or {}
            ckpt = json.loads(ckpt_path.read_text(encoding="utf-8-sig"))
            rows = [json.loads(ln) for ln in train_path.read_text(encoding="utf-8").splitlines() if ln.strip()]
            initial_score = float(init_ckpt.get("best_development_score") or 0.0)
            res = select_from_history(
                rows,
                initial_score,
                window=window,
                min_gain=min_gain,
                archive_interval=archive_interval,
            )
            res["lane"] = lane_dir.name
            res["checkpoint_best_iteration"] = ckpt.get("best_iteration")
            res["checkpoint_best_development_score"] = ckpt.get("best_development_score")
            res["completed_iterations"] = ckpt.get("completed_iterations")
            res["finals_r1"] = finals_r1["lanes"].get(lane_dir.name)
            lanes_out.append(res)

    return {
        "campaign": str(Path(run_root).resolve()),
        "window": window,
        "min_gain": min_gain,
        "archive_interval": archive_interval,
        "z_threshold": z_threshold,
        "finals_r1": finals_r1,
        "lanes": lanes_out,
    }


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("run_root", type=Path, help="Campaign directory containing lanes/.")
    parser.add_argument("--window", type=int, default=5)
    parser.add_argument("--min-gain", type=float, default=31.25)
    parser.add_argument("--archive-interval", type=int, default=10)
    parser.add_argument("--z-threshold", type=float, default=2.87)
    parser.add_argument("--json", action="store_true")
    args = parser.parse_args(argv)

    report = inspect_campaign(
        args.run_root,
        window=args.window,
        min_gain=args.min_gain,
        archive_interval=args.archive_interval,
        z_threshold=args.z_threshold,
    )
    if args.json:
        print(json.dumps(report, indent=2))
    else:
        print(
            f"Noise-Robust Checkpoint Selection: {report['campaign']} "
            f"(window={args.window}, min_gain={args.min_gain}, archive_interval={args.archive_interval}, R1 z>={args.z_threshold})"
        )
        for lane in report["lanes"]:
            r1 = lane.get("finals_r1")
            if r1:
                r1_s = (
                    f" | R1={'PROMOTE' if r1['promoted'] else 'KEEP_INITIAL'} "
                    f"(delta={r1['mean_delta']:+.2f}, se={r1['se_delta']:.2f}, z={r1['z_stat']:+.2f}, "
                    f"raid_net={r1['raid_net_wins']:+d}, def_net={r1['defend_net_wins']:+d})"
                )
            else:
                r1_s = ""
            print(
                f"  {lane['lane']} (iters={lane['completed_iterations']}): "
                f"recorded_best=iter {lane['checkpoint_best_iteration']} ({lane['checkpoint_best_development_score']:.2f}) "
                f"| robust_selected={lane['selected_policy']} ({lane['selected_score']:.2f}) "
                f"| reason={lane['rejection_reason']}{r1_s}"
            )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
