#!/usr/bin/env python3
"""Diagnostic probe comparing RaidPlanMask settings across inert and flipped Raids.

Re-evaluates selected Raid cases from an existing campaign under ``all``,
``no_screen``, and ``assault_only`` Raid masks using a fresh ``ach-train`` binary
in temporary scratch space (leaving the campaign directory untouched) so
selector-induced stalling can be separated from executor or scenario bottlenecks.
"""
from __future__ import annotations

import argparse
from concurrent.futures import ThreadPoolExecutor
import hashlib
import json
from pathlib import Path
import subprocess
import sys
import tempfile
from typing import Any

TOOLS_DIR = Path(__file__).resolve().parent
if str(TOOLS_DIR) not in sys.path:
    sys.path.insert(0, str(TOOLS_DIR))

import movement_terrain

DEFAULT_MASKS: tuple[str, ...] = ("all", "no_screen", "assault_only")


def _read_json(path: Path) -> Any:
    return json.loads(path.read_text(encoding="utf-8-sig"))


def _resolve_campaign_path(raw: str | None, run_root: Path, lane_dir: Path | None = None) -> Path | None:
    if not raw or not isinstance(raw, str):
        return None
    direct = Path(raw)
    if direct.exists():
        return direct
    parts = direct.parts
    if "lanes" in parts:
        idx = parts.index("lanes")
        candidate = run_root.joinpath(*parts[idx:])
        if candidate.exists():
            return candidate
    if lane_dir is not None:
        if "frozen" in parts:
            idx = parts.index("frozen")
            candidate = lane_dir.joinpath(*parts[idx:])
            if candidate.exists():
                return candidate
        if "final" in parts:
            idx = parts.index("final")
            candidate = lane_dir.joinpath(*parts[idx:])
            if candidate.exists():
                return candidate
    return direct


def _summarize_arm(res: dict[str, Any]) -> dict[str, Any]:
    outcome = res.get("outcome") or {}
    return {
        "success": bool(res.get("success")),
        "losses": int(outcome.get("losses") or 0),
        "target_damage": float(outcome.get("raid_target_damage_fraction") or 0.0),
        "score": float(res.get("score") or 0.0),
        "actor_reason": str(outcome.get("actor_reason") or ""),
        "ticks": int(res.get("native_ticks") or 0),
    }


def _is_inert(arm: dict[str, Any]) -> bool:
    return (not arm["success"]) and arm["losses"] == 0 and arm["target_damage"] == 0.0


def discover_raid_probe_cases(
    run_root: Path,
    *,
    lanes: list[str] | None = None,
    include_inert: bool = True,
    include_flips: bool = True,
) -> list[dict[str, Any]]:
    """Find inert and/or outcome-flipped Raid final cases across campaign lanes."""
    run_root = Path(run_root)
    lanes_dir = run_root / "lanes"
    if not lanes_dir.is_dir():
        return []

    wanted = set(lanes) if lanes is not None else None
    discovered: list[dict[str, Any]] = []

    for lane_dir in sorted(lanes_dir.iterdir()):
        if not lane_dir.is_dir():
            continue
        if wanted is not None and lane_dir.name not in wanted:
            continue
        final_dir = lane_dir / "final"
        manifest_path = lane_dir / "manifest.json"
        if not (final_dir.is_dir() and manifest_path.is_file()):
            continue

        lane_manifest = _read_json(manifest_path)
        panel_rows = (lane_manifest.get("panels") or {}).get("final") or []
        by_sha: dict[str, tuple[int, dict[str, Any]]] = {
            str(row.get("sha256")): (idx, row) for idx, row in enumerate(panel_rows) if isinstance(row, dict)
        }

        panel_meta_by_seed: dict[int, dict[str, Any]] = {}
        final_panel_manifest = lane_dir / "frozen" / "panels" / "final" / "manifest.json"
        if final_panel_manifest.is_file():
            pm = _read_json(final_panel_manifest)
            for cmeta in pm.get("cases") or []:
                if isinstance(cmeta, dict) and cmeta.get("generation_seed") is not None:
                    panel_meta_by_seed[int(cmeta["generation_seed"])] = cmeta

        cases_map: dict[int, dict[str, Any]] = {}
        for req_path in sorted(final_dir.glob("*-request.json")):
            aid = req_path.name[: -len("-request.json")]
            res_path = final_dir / f"{aid}-result" / "result.json"
            if not res_path.is_file():
                continue
            req = _read_json(req_path)
            res = _read_json(res_path)
            sc_inputs = [r for r in (res.get("bundle_inputs") or []) if isinstance(r, dict) and r.get("role") == "pipeline_scenario"]
            if len(sc_inputs) != 1:
                continue
            sc_sha = sc_inputs[0].get("sha256")
            if sc_sha not in by_sha:
                continue
            idx, row = by_sha[sc_sha]
            arm_name = "initial" if str(req.get("policy") or "").endswith("initial-actor.json") else "winner"
            pol_path = _resolve_campaign_path(req.get("policy"), run_root, lane_dir)
            sc_path = _resolve_campaign_path(row.get("path"), run_root, lane_dir)

            entry = cases_map.setdefault(
                idx,
                {
                    "lane": lane_dir.name,
                    "case_index": idx,
                    "scenario_path": sc_path,
                    "seed": int(row["seed"]),
                    "horizon_ticks": int(row.get("horizon_ticks") or 0),
                },
            )
            entry[f"{arm_name}_policy_path"] = pol_path
            entry[f"recorded_{arm_name}"] = _summarize_arm(res)
            entry[f"_{arm_name}_mission"] = str(((res.get("outcome") or {}).get("mission")) or res.get("requested_mission") or "").lower()

        for idx in sorted(cases_map):
            item = cases_map[idx]
            if "recorded_initial" not in item or "recorded_winner" not in item:
                continue
            mission = item.pop("_initial_mission", "") or item.pop("_winner_mission", "")
            if mission != "raid":
                continue

            rec_init = item["recorded_initial"]
            rec_win = item["recorded_winner"]
            init_inert = _is_inert(rec_init)
            win_inert = _is_inert(rec_win)
            flipped = rec_init["success"] != rec_win["success"]

            if init_inert and win_inert:
                category = "both_inert"
            elif (not init_inert) and win_inert:
                category = "winner_newly_inert"
            elif rec_init["success"] and (not rec_win["success"]):
                category = "success_to_failure"
            elif (not rec_init["success"]) and rec_win["success"]:
                category = "failure_to_success"
            else:
                category = None

            include = (include_inert and (init_inert or win_inert)) or (include_flips and flipped)
            if not include:
                continue

            cmeta = panel_meta_by_seed.get(item["seed"]) or {}
            item["terrain"] = cmeta.get("terrain", "unknown")
            item["initial_squad_counts"] = cmeta.get("initial_squad_counts")
            item["mobile_counts"] = cmeta.get("mobile_counts")
            item["category"] = category or "other"
            discovered.append(item)

    return discovered


def _remediate_map_choke_shelf(map_path: Path, dest_dir: Path, out_name: str) -> Path | None:
    """Cap off-wall choke shelf height pillars to 160 and recompute passability."""
    map_obj = _read_json(map_path)
    if "ridge" in str(map_obj.get("map_name") or "").lower():
        return None
    heights = map_obj.get("heights") or {}
    cols = heights.get("cols")
    rows = heights.get("rows")
    step_x = heights.get("step_x")
    width = map_obj.get("width")
    values = heights.get("values")
    if not (isinstance(cols, int) and isinstance(rows, int) and step_x and width and isinstance(values, list)):
        return None

    mid_x = float(width) / 2.0
    changed = False
    new_vals = list(values)
    for r in range(rows):
        for c in range(cols):
            idx = r * cols + c
            x = c * float(step_x)
            if abs(x - mid_x) > 192.0 and new_vals[idx] > 160:
                new_vals[idx] = 160
                changed = True
    if not changed:
        return None

    heights["values"] = new_vals
    classes = [layer["movement_class"] for layer in (map_obj.get("passability") or [])]
    if classes:
        map_obj["passability"] = movement_terrain.passability_from_height(heights, classes)
    if "content_hash" in map_obj:
        without_hash = {k: v for k, v in map_obj.items() if k != "content_hash"}
        raw = (json.dumps(without_hash, sort_keys=True, indent=2, allow_nan=False) + "\n").encode("utf-8")
        map_obj["content_hash"] = "authored-sha256:" + hashlib.sha256(raw).hexdigest()

    dest_dir.mkdir(parents=True, exist_ok=True)
    out_map = dest_dir / out_name
    out_map.write_text(json.dumps(map_obj, indent=2) + "\n", encoding="utf-8")
    return out_map


def stage_masked_scenario(
    scenario_path: Path,
    dest_dir: Path,
    mask: str,
    *,
    side: int = 0,
    filename: str | None = None,
    remediate_choke_and_rally: bool = False,
) -> Path:
    """Write a copy of ``scenario_path`` with ``bots[side].raid_plan_mask`` set and paths resolved."""
    src = Path(scenario_path)
    scen = _read_json(src)
    bots = scen.get("bots")
    if not isinstance(bots, list) or not (0 <= side < len(bots)):
        raise ValueError(f"scenario {src} missing bots[{side}]")
    if mask == "default":
        bots[side].pop("raid_plan_mask", None)
    else:
        bots[side]["raid_plan_mask"] = mask

    for key in ("catalog_path", "map_path"):
        raw = scen.get(key)
        if isinstance(raw, str) and raw:
            p = Path(raw)
            if not p.is_absolute():
                scen[key] = str((src.parent / p).resolve())

    dest = Path(dest_dir)
    dest.mkdir(parents=True, exist_ok=True)
    stem = Path(filename).stem if filename else f"{src.stem}-{mask}"

    if remediate_choke_and_rally:
        for b_idx, bot in enumerate(bots):
            if b_idx == side or bot.get("platoon_policy", "legacy") != "legacy":
                bot["terrain_navigation"] = "shortest"
            if bot.get("mission") == "raid":
                mobiles = [
                    s["position"]
                    for s in (scen.get("spawns") or [])
                    if s.get("side") == b_idx and str(s.get("name") or "").startswith(f"mobile-{b_idx}-")
                ]
                if mobiles:
                    cx = round((sum(float(p["x"]) for p in mobiles) / len(mobiles)) / 16.0) * 16
                    cz = round((sum(float(p["z"]) for p in mobiles) / len(mobiles)) / 16.0) * 16
                    bot["rally"] = {"x": cx, "z": cz}
        raw_map = scen.get("map_path")
        if isinstance(raw_map, str) and Path(raw_map).is_file():
            remediated_map = _remediate_map_choke_shelf(Path(raw_map), dest, f"{stem}-map.json")
            if remediated_map is not None:
                scen["map_path"] = str(remediated_map.resolve())

    out_path = dest / (filename or f"{src.stem}-{mask}.json")
    out_path.write_text(json.dumps(scen, indent=2) + "\n", encoding="utf-8")
    return out_path


def classify_mask_probe(outcomes_by_mask: dict[str, dict[str, dict[str, Any]]]) -> str:
    """Classify whether AssaultOnly recovers inert/regressed Raid behavior or leaves it inert."""
    baseline = outcomes_by_mask.get("all") or {}
    assault = outcomes_by_mask.get("assault_only") or {}
    b_init = baseline.get("initial")
    b_win = baseline.get("winner")
    a_init = assault.get("initial")
    a_win = assault.get("winner")
    if not (b_init and b_win and a_init and a_win):
        return "incomplete"

    if _is_inert(b_init) and _is_inert(b_win) and _is_inert(a_init) and _is_inert(a_win):
        return "executor_or_scenario_inert_across_all_masks"

    if (_is_inert(b_init) and not _is_inert(a_init)) or (_is_inert(b_win) and not _is_inert(a_win)):
        return "selector_inert_activated_by_assault_only"

    if b_init["success"] and (not b_win["success"]) and a_win["success"]:
        return "selector_regression_recovered_by_assault_only"

    if float(a_win["target_damage"]) - float(b_win["target_damage"]) >= 0.10:
        return "selector_partial_damage_gain_under_assault_only"

    return "unchanged_by_mask"


def _run_eval_job(
    trainer_bin: Path,
    policy_path: Path,
    scenario_path: Path,
    seed: int,
    work_dir: Path,
    *,
    side: int = 0,
    reward_profile: str = "resource_value_v1",
) -> dict[str, Any]:
    work_dir.mkdir(parents=True, exist_ok=True)
    req_path = work_dir / "request.json"
    out_dir = work_dir / "result"
    req_path.write_text(
        json.dumps(
            {
                "schema_version": 1,
                "operation": "evaluate",
                "policy": str(policy_path),
                "scenario": str(scenario_path),
                "seed": int(seed),
                "side": int(side),
                "reward_profile": reward_profile,
            }
        )
        + "\n",
        encoding="utf-8",
    )
    proc = subprocess.run(
        [str(trainer_bin), "--pipeline-job", str(req_path), "--out", str(out_dir)],
        capture_output=True,
        text=True,
        check=False,
    )
    if proc.returncode != 0:
        raise RuntimeError(f"ach-train evaluate failed ({proc.returncode}): {proc.stderr.strip()}")
    res = _read_json(out_dir / "result.json")
    return _summarize_arm(res)


def run_probe(
    run_root: Path,
    trainer_bin: Path,
    *,
    lanes: list[str] | None = None,
    masks: tuple[str, ...] = DEFAULT_MASKS,
    max_cases: int | None = None,
    workers: int = 8,
    remediate_choke_and_rally: bool = False,
) -> dict[str, Any]:
    """Run live mask evaluation across inert and flipped Raid cases from ``run_root``."""
    trainer_bin = Path(trainer_bin).resolve(strict=True)
    cases = discover_raid_probe_cases(run_root, lanes=lanes)
    if max_cases is not None:
        cases = cases[:max_cases]

    if not cases:
        return {
            "campaign": str(Path(run_root).resolve()),
            "trainer": str(trainer_bin),
            "masks": list(masks),
            "remediate_choke_and_rally": remediate_choke_and_rally,
            "case_count": 0,
            "classifications": {},
            "by_terrain": {},
            "cases": [],
        }

    jobs: list[tuple[int, str, str, Path, Path, int, Path]] = []
    with tempfile.TemporaryDirectory(prefix="ach-raid-mask-probe-") as tmp:
        scratch = Path(tmp)
        for c_idx, case in enumerate(cases):
            for mask in masks:
                staged = stage_masked_scenario(
                    case["scenario_path"],
                    scratch / "scenarios" / f"case-{c_idx:03d}",
                    mask,
                    filename=f"{case['lane']}-c{case['case_index']:02d}-{mask}.json",
                    remediate_choke_and_rally=remediate_choke_and_rally,
                )
                for arm in ("initial", "winner"):
                    pol = case[f"{arm}_policy_path"]
                    job_dir = scratch / "jobs" / f"case-{c_idx:03d}" / f"{mask}-{arm}"
                    jobs.append((c_idx, mask, arm, pol, staged, case["seed"], job_dir))

        per_case_masks: list[dict[str, dict[str, Any]]] = [{} for _ in cases]
        with ThreadPoolExecutor(max_workers=max(1, workers)) as pool:
            futs = [
                (c_idx, mask, arm, pool.submit(_run_eval_job, trainer_bin, pol, staged, seed, job_dir))
                for c_idx, mask, arm, pol, staged, seed, job_dir in jobs
            ]
            for c_idx, mask, arm, fut in futs:
                per_case_masks[c_idx].setdefault(mask, {})[arm] = fut.result()

    classifications: dict[str, int] = {}
    by_terrain: dict[str, dict[str, int]] = {}
    case_reports: list[dict[str, Any]] = []

    for case, mask_res in zip(cases, per_case_masks):
        label = classify_mask_probe(mask_res)
        classifications[label] = classifications.get(label, 0) + 1
        terr = str(case.get("terrain") or "unknown")
        terr_counts = by_terrain.setdefault(terr, {})
        terr_counts[label] = terr_counts.get(label, 0) + 1
        case_reports.append(
            {
                "lane": case["lane"],
                "case_index": case["case_index"],
                "category": case["category"],
                "terrain": terr,
                "initial_squad_counts": case["initial_squad_counts"],
                "mobile_counts": case["mobile_counts"],
                "seed": case["seed"],
                "horizon_ticks": case["horizon_ticks"],
                "classification": label,
                "outcomes_by_mask": mask_res,
            }
        )

    return {
        "campaign": str(Path(run_root).resolve()),
        "trainer": str(trainer_bin),
        "masks": list(masks),
        "remediate_choke_and_rally": remediate_choke_and_rally,
        "case_count": len(case_reports),
        "classifications": dict(sorted(classifications.items())),
        "by_terrain": by_terrain,
        "cases": case_reports,
    }


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("run_root", type=Path, help="Campaign directory containing lanes/.")
    parser.add_argument("--trainer", type=Path, required=True, help="Path to ach-train executable.")
    parser.add_argument("--lanes", nargs="*", default=None, help="Optional lane filter (e.g. lane-00 lane-01).")
    parser.add_argument("--max-cases", type=int, default=None, help="Optional cap on discovered cases.")
    parser.add_argument("--workers", type=int, default=8, help="Concurrent evaluation subprocesses.")
    parser.add_argument(
        "--remediate-choke-and-rally",
        action="store_true",
        help="Apply Raid rally home-center, shortest terrain navigation, and choke shelf <=160 cap before probing.",
    )
    parser.add_argument("--json", action="store_true", help="Print full JSON report.")
    args = parser.parse_args(argv)

    report = run_probe(
        args.run_root,
        args.trainer,
        lanes=args.lanes,
        max_cases=args.max_cases,
        workers=args.workers,
        remediate_choke_and_rally=args.remediate_choke_and_rally,
    )
    if args.json:
        print(json.dumps(report, indent=2))
    else:
        print(f"RaidPlanMask Probe: {report['campaign']} ({report['case_count']} cases)")
        print(f"  Classifications: {report['classifications']}")
        print(f"  By terrain:      {report['by_terrain']}")
        for c in report["cases"]:
            all_arm = c["outcomes_by_mask"].get("all", {})
            ao_arm = c["outcomes_by_mask"].get("assault_only", {})
            ai, aw = all_arm.get("initial", {}), all_arm.get("winner", {})
            oi, ow = ao_arm.get("initial", {}), ao_arm.get("winner", {})
            print(
                f"  {c['lane']} c{c['case_index']:02d} [{c['category']}, {c['terrain']}, sq={c['initial_squad_counts']}, cnt={c['mobile_counts']}] -> {c['classification']}\n"
                f"    all:          init=(ok={ai.get('success')}, loss={ai.get('losses')}, td={ai.get('target_damage'):.2f}, reason={ai.get('actor_reason')}) | "
                f"win=(ok={aw.get('success')}, loss={aw.get('losses')}, td={aw.get('target_damage'):.2f}, reason={aw.get('actor_reason')})\n"
                f"    assault_only: init=(ok={oi.get('success')}, loss={oi.get('losses')}, td={oi.get('target_damage'):.2f}, reason={oi.get('actor_reason')}) | "
                f"win=(ok={ow.get('success')}, loss={ow.get('losses')}, td={ow.get('target_damage'):.2f}, reason={ow.get('actor_reason')})"
            )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
