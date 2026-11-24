#!/usr/bin/env python3
"""ACH-1311: offline re-evaluation of archived actors on a fresh stratified panel (ACH-1304 Stage 2).

Scores a closed campaign lane's ``actor-archive/iteration-*.json`` checkpoints (or an explicit list of actor
files) and the frozen initial actor on a *fresh* stratified panel (``raid``/``defend`` x ``flat``/``ridge``/``choke``)
with single-episode ``--pipeline-job`` ``evaluate`` requests, then feeds the paired per-case results to
``resilient_checkpoint_selection.select_stratified_panel_r1`` and reports, for every candidate, ``mean_delta``,
``se_delta``, ``z_stat``, ``raid_net_wins``, ``defend_net_wins`` and a mission/terrain stratum breakdown (including
``inert_cases`` from ``analyze_resilient_training._compute_mission_breakdown``).

Safety contract (nothing here trains, edits a campaign or promotes a policy):
* ``--dry-run`` validates the panel manifest, the candidates and every destination and prints the plan. It runs no
  process and writes no file. ``--execute`` is the only mode that launches the trainer and requires ``--trainer`` and an
  explicit ``--max-episodes`` bound that the plan must fit inside.
* The output directory must not exist. Every file this tool writes goes through ``report_output`` (source packages,
  archives, actors, scenarios, trainer and panel manifest are protected; links and collisions are refused).
* ``promotion`` in the report is always ``False``. The R1 verdict is reported as ``panel_rule_passed`` for a *single*
  panel only; adopting a policy needs a second, independent held-out panel and a root decision outside this tool.
* A failed or invalid episode aborts the run with an ``incomplete`` report and no selection verdict.

Panel manifest (JSON)::

    {"format": "stratified-panel-manifest", "schema_version": 1, "panel_id": "...",
     "cases": [{"case": "raid-flat-00", "path": "scenarios/a.json", "seed": 7,
                "mission": "raid", "terrain": "flat", "sha256": "<optional>", "side": 0}]}

Relative scenario paths resolve against the manifest folder. Every one of the six strata needs at least one case.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import math
import os
from pathlib import Path
import re
import subprocess
import sys
from typing import Any, Callable, Iterable, Sequence

TOOLS_DIR = Path(__file__).resolve().parent
if str(TOOLS_DIR) not in sys.path:
    sys.path.insert(0, str(TOOLS_DIR))

import analyze_resilient_training as analyzer  # noqa: E402
import report_output  # noqa: E402
from report_output import ReportOutputError  # noqa: E402
from resilient_checkpoint_selection import select_stratified_panel_r1  # noqa: E402

PANEL_FORMAT = "stratified-panel-manifest"
PLAN_FORMAT = "archive-stratified-reevaluation-plan"
REPORT_FORMAT = "archive-stratified-reevaluation-report"
MISSIONS = ("raid", "defend")
TERRAINS = ("flat", "ridge", "choke")
CELLS = tuple(f"{m}/{t}" for m in MISSIONS for t in TERRAINS)
INITIAL = "initial"
REWARD_PROFILE = "resource_value_v1"
MAX_JSON_BYTES = 64 * 1024 * 1024
DEFAULT_TIMEOUT_SECONDS = 1800.0
_SAFE_NAME = re.compile(r"^[A-Za-z0-9][A-Za-z0-9._-]*$")
_ARCHIVE_NAME = re.compile(r"^iteration-(\d+)\.json$")
PROMOTION_NOTE = (
    "promotion is always False here: one panel can only show panel_rule_passed. A policy needs the same rule on a "
    "second independent held-out panel and a root decision outside this tool."
)

Runner = Callable[[list, float], int]


class ReevaluationError(ValueError):
    """Raised with every problem found, never half-applied."""

    def __init__(self, problems: Sequence[str]):
        self.problems = list(problems)
        super().__init__("; ".join(self.problems))


# ----------------------------------------------------------------------------------------------- small helpers

def sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def sha256_file(path: Path) -> str:
    digest = hashlib.sha256()
    with open(path, "rb") as stream:
        for block in iter(lambda: stream.read(1 << 20), b""):
            digest.update(block)
    return digest.hexdigest()


def canonical(value: Any) -> str:
    return json.dumps(value, sort_keys=True, separators=(",", ":"), allow_nan=False)


def json_safe(value: Any) -> Any:
    """Replace non-finite floats (a zero-variance z_stat is +-inf) so output is strict JSON."""
    if isinstance(value, float):
        if math.isfinite(value):
            return value
        return "nan" if math.isnan(value) else ("inf" if value > 0 else "-inf")
    if isinstance(value, dict):
        return {str(k): json_safe(v) for k, v in value.items()}
    if isinstance(value, (list, tuple)):
        return [json_safe(v) for v in value]
    return value


def _read_json_object(path: Path, what: str) -> dict:
    try:
        if path.stat().st_size > MAX_JSON_BYTES:
            raise ReevaluationError([f"{what} is larger than {MAX_JSON_BYTES} bytes: {path}"])
        value = json.loads(path.read_text(encoding="utf-8-sig"))
    except ReevaluationError:
        raise
    except (OSError, UnicodeDecodeError, ValueError) as exc:
        raise ReevaluationError([f"cannot read {what} as JSON: {path}: {exc}"]) from exc
    if not isinstance(value, dict):
        raise ReevaluationError([f"{what} must be a JSON object: {path}"])
    return value


def _is_number(value: Any) -> bool:
    return type(value) in (int, float) and math.isfinite(value)


# --------------------------------------------------------------------------------------------- panel manifest

def load_panel_manifest(path: Path) -> dict:
    """Validate a stratified panel manifest and resolve/hash every scenario file."""
    path = Path(path).resolve()
    raw = _read_json_object(path, "panel manifest")
    problems: list[str] = []
    if raw.get("format") != PANEL_FORMAT or raw.get("schema_version") != 1:
        problems.append(f"panel manifest must have format {PANEL_FORMAT!r} and schema_version 1")
    rows = raw.get("cases")
    if not isinstance(rows, list) or not rows:
        problems.append("panel manifest needs a non-empty 'cases' list")
        raise ReevaluationError(problems)

    cases: list[dict] = []
    seen_ids: set[str] = set()
    seen_pairs: set[tuple[str, int]] = set()
    seen_hashes: dict[str, str] = {}
    for position, row in enumerate(rows):
        where = f"cases[{position}]"
        if not isinstance(row, dict):
            problems.append(f"{where} must be an object")
            continue
        case_id = row.get("case")
        if not isinstance(case_id, str) or not _SAFE_NAME.match(case_id) or case_id.endswith("."):
            problems.append(f"{where}: 'case' must be a plain id matching {_SAFE_NAME.pattern}")
            continue
        if case_id in seen_ids:
            problems.append(f"{where}: duplicate case id {case_id!r}")
            continue
        seen_ids.add(case_id)
        mission = row.get("mission")
        terrain = row.get("terrain")
        if mission not in MISSIONS:
            problems.append(f"{case_id}: mission must be one of {list(MISSIONS)}")
        if terrain not in TERRAINS:
            problems.append(f"{case_id}: terrain must be one of {list(TERRAINS)}")
        seed = row.get("seed")
        if type(seed) is not int or seed < 0:
            problems.append(f"{case_id}: seed must be a non-negative integer")
        side = row.get("side", 0)
        if type(side) is not int or side < 0:
            problems.append(f"{case_id}: side must be a non-negative integer")
        scenario_raw = row.get("path")
        if not isinstance(scenario_raw, str) or not scenario_raw:
            problems.append(f"{case_id}: 'path' must name a scenario file")
            continue
        scenario = Path(scenario_raw)
        if not scenario.is_absolute():
            scenario = path.parent / scenario
        scenario = Path(os.path.abspath(scenario))
        if not scenario.is_file():
            problems.append(f"{case_id}: scenario file not found: {scenario}")
            continue
        digest = sha256_file(scenario)
        if "sha256" in row and row["sha256"] != digest:
            problems.append(f"{case_id}: scenario sha256 does not match the manifest")
            continue
        if type(seed) is int:
            if (digest, seed) in seen_pairs:
                problems.append(f"{case_id}: same scenario bytes and seed already used by {seen_hashes[digest]}")
            seen_pairs.add((digest, seed))
        seen_hashes.setdefault(digest, case_id)
        cases.append({"case": case_id, "mission": mission, "terrain": terrain, "seed": seed, "side": side,
                      "scenario": str(scenario), "scenario_sha256": digest})

    counts = {cell: 0 for cell in CELLS}
    for case in cases:
        if case["mission"] in MISSIONS and case["terrain"] in TERRAINS:
            counts[f"{case['mission']}/{case['terrain']}"] += 1
    empty = [cell for cell, n in counts.items() if n == 0]
    if empty and not problems:
        problems.append(f"every stratum needs at least one case; empty: {empty}")
    if problems:
        raise ReevaluationError(problems)
    cases.sort(key=lambda c: c["case"])
    return {
        "panel_id": str(raw.get("panel_id") or path.stem),
        "manifest_path": str(path),
        "manifest_sha256": sha256_file(path),
        "cases": cases,
        "cell_counts": counts,
        "balanced": len(set(counts.values())) == 1,
    }


# ------------------------------------------------------------------------------------------------- candidates

def _actor_entry(name: str, path: Path, role: str) -> dict:
    path = Path(os.path.abspath(path))
    if not path.is_file():
        raise ReevaluationError([f"{role} actor file not found: {path}"])
    _read_json_object(path, f"{role} actor")
    return {"name": name, "path": str(path), "sha256": sha256_file(path)}


def discover_candidates(
    archive_dir: Path | None,
    explicit: Iterable[Path] = (),
    *,
    every: int = 1,
    limit: int | None = None,
) -> list[dict]:
    """Candidates from ``iteration-*.json`` files (sorted by iteration) plus explicit actor paths."""
    problems: list[str] = []
    entries: list[dict] = []
    if every < 1:
        raise ReevaluationError(["--every must be at least 1"])
    if archive_dir is not None:
        archive_dir = Path(archive_dir)
        if not archive_dir.is_dir():
            raise ReevaluationError([f"actor archive is not a directory: {archive_dir}"])
        found = []
        for item in archive_dir.iterdir():
            match = _ARCHIVE_NAME.match(item.name)
            if match and item.is_file():
                found.append((int(match.group(1)), item))
        for iteration, item in sorted(found):
            if iteration % every == 0:
                entries.append(_actor_entry(f"iteration-{iteration:06d}", item, "archive"))
    for item in explicit:
        stem = Path(item).stem
        entries.append(_actor_entry(stem, Path(item), "candidate"))
    if limit is not None:
        entries = entries[:limit]
    names: set[str] = set()
    for entry in entries:
        name = entry["name"]
        if not _SAFE_NAME.match(name) or name.endswith("."):
            problems.append(f"candidate name is not a plain file label: {name!r}")
        if name == INITIAL:
            problems.append("a candidate may not be named 'initial'")
        if name in names:
            problems.append(f"duplicate candidate name {name!r}")
        names.add(name)
    if not entries:
        problems.append("no candidates: need an --archive-dir with iteration-*.json files or --candidate paths")
    if problems:
        raise ReevaluationError(problems)
    return entries


# ------------------------------------------------------------------------------------------------------ plan

def build_plan(panel: dict, initial: dict, candidates: list[dict], trainer: str | None, out: Path) -> dict:
    """Pure episode plan: case-major so every policy meets a case back to back. Launches nothing."""
    out = Path(os.path.abspath(out))
    policies = [{**initial, "name": INITIAL}] + [dict(c) for c in candidates]
    episodes = []
    for case in panel["cases"]:
        for policy in policies:
            key = f"{policy['name']}__{case['case']}"
            job_path = out / "jobs" / f"{key}.json"
            result_dir = out / "results" / key
            job = {"schema_version": 1, "operation": "evaluate", "policy": policy["path"],
                   "scenario": case["scenario"], "seed": case["seed"], "side": case["side"],
                   "reward_profile": REWARD_PROFILE}
            episodes.append({
                "key": key, "policy": policy["name"], "case": case["case"], "mission": case["mission"],
                "terrain": case["terrain"], "job": job, "job_path": str(job_path), "result_dir": str(result_dir),
                "expected": {"policy_sha256": policy["sha256"], "scenario_sha256": case["scenario_sha256"],
                             "seed": case["seed"], "side": case["side"]},
                "argv": [trainer or "<trainer>", "--pipeline-job", str(job_path), "--out", str(result_dir)],
            })
    warnings = []
    by_hash: dict[str, list[str]] = {}
    for policy in policies:
        by_hash.setdefault(policy["sha256"], []).append(policy["name"])
    for names in by_hash.values():
        if len(names) > 1:
            warnings.append(f"identical actor bytes: {names}")
    plan = {
        "format": PLAN_FORMAT, "schema_version": 1, "out": str(out), "trainer": trainer,
        "panel": {k: panel[k] for k in ("panel_id", "manifest_path", "manifest_sha256", "cell_counts", "balanced")},
        "initial": initial, "candidates": candidates, "episodes": episodes,
        "accounting": {"policies": len(policies), "cases": len(panel["cases"]), "episodes": len(episodes)},
        "warnings": warnings,
    }
    plan["plan_sha256"] = sha256_bytes(canonical({k: v for k, v in plan.items() if k != "plan_sha256"}).encode("utf-8"))
    return plan


def _protected_sources(plan: dict, archive_dir: Path | None, campaign_dir: Path | None,
                       extra: Iterable[Path]) -> tuple[list[Path], list[Path]]:
    roots: list[Path] = []
    files: list[Path] = [Path(plan["initial"]["path"]), Path(plan["panel"]["manifest_path"])]
    files += [Path(c["path"]) for c in plan["candidates"]]
    files += [Path(e["job"]["scenario"]) for e in plan["episodes"]]
    if plan.get("trainer"):
        files.append(Path(plan["trainer"]))
    if archive_dir is not None:
        roots.append(Path(archive_dir))
        if Path(archive_dir).name == "actor-archive":
            roots.append(Path(archive_dir).parent)
    if campaign_dir is not None:
        found_roots, found_files = report_output.discover_package_sources(campaign_dir)
        roots += found_roots
        files += found_files
    roots += [Path(p) for p in extra]
    return roots, files


def check_output_boundary(plan: dict, roots: list[Path], files: list[Path]) -> None:
    """Nonmutating: the output folder is new, outside and not above any source, and each file path is acceptable."""
    out = Path(plan["out"])
    problems: list[str] = []
    if os.path.lexists(out):
        problems.append(f"output directory must be brand new, but it exists: {out}")
    out_key = os.path.normcase(os.path.realpath(out))
    for root in roots:
        root_key = os.path.normcase(os.path.realpath(root))
        if report_output._within(root_key, out_key):
            problems.append(f"output directory would contain source evidence {root}: {out}")
    for source in files:
        if report_output._within(os.path.normcase(os.path.realpath(source)), out_key):
            problems.append(f"output directory would contain source file {source}: {out}")
    for ancestor in [out, *out.parents]:
        if (ancestor / "resilient-manifest.json").is_file() or (ancestor / "actor-archive").is_dir():
            problems.append(f"output directory is inside a campaign package ({ancestor}): {out}")
            break
    if problems:
        raise ReevaluationError(problems)
    outputs = [("plan", out / "plan.json", None), ("report", out / "report.json", None),
               ("report-md", out / "report.md", None)]
    outputs += [(f"job:{e['key']}", e["job_path"], None) for e in plan["episodes"]]
    try:
        report_output.check_destinations(outputs, protected_roots=roots, protected_files=files)
    except ReportOutputError as exc:
        raise ReevaluationError(exc.reasons) from exc


# --------------------------------------------------------------------------------------------------- execution

def default_runner(argv: list, timeout: float) -> int:
    """Run one frozen-policy evaluation; trainer output is discarded (the result.json is the record)."""
    try:
        completed = subprocess.run(argv, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
                                   stderr=subprocess.DEVNULL, timeout=timeout, check=False)
    except subprocess.TimeoutExpired:
        return -9
    except OSError:
        return -1
    return completed.returncode


def validate_result(result: Any, episode: dict) -> dict:
    """Same acceptance test the resilient scheduler applies to a final evaluation, plus mission consistency."""
    expected = episode["expected"]
    if not isinstance(result, dict):
        raise ValueError("result.json is not an object")
    scenario = [r for r in result.get("bundle_inputs", []) if isinstance(r, dict) and r.get("role") == "pipeline_scenario"]
    problems = []
    if result.get("operation") != "evaluate":
        problems.append("operation is not evaluate")
    if result.get("outcome_valid") is not True or result.get("resource_valid") is not True:
        problems.append("outcome_valid/resource_valid is not true")
    for field in ("policy_sha256", "seed", "side"):
        if result.get(field) != expected[field]:
            problems.append(f"{field} does not match the request")
    if len(scenario) != 1 or scenario[0].get("sha256") != expected["scenario_sha256"]:
        problems.append("pipeline_scenario sha256 does not match the panel case")
    if not _is_number(result.get("score")):
        problems.append("score is not a finite number")
    if type(result.get("success")) is not bool:
        problems.append("success is not a boolean")
    if result.get("requested_mission") != episode["mission"]:
        problems.append("requested_mission does not match the panel mission")
    if result.get("reward_profile") != episode["job"]["reward_profile"]:
        problems.append("reward_profile does not match the request")
    outcome = result.get("outcome")
    if isinstance(outcome, dict) and isinstance(outcome.get("mission"), str):
        if outcome["mission"].strip().lower() != episode["mission"]:
            problems.append(f"result mission {outcome['mission']!r} differs from panel mission {episode['mission']!r}")
    if problems:
        raise ValueError("; ".join(problems))
    return {"score": float(result["score"]), "success": result["success"]}


def execute_episodes(plan: dict, runner: Runner, timeout: float) -> tuple[dict, list[str]]:
    """Run episodes in plan order and stop at the first failure. Returns (results by key, problems)."""
    results: dict[str, dict] = {}
    problems: list[str] = []
    for episode in plan["episodes"]:
        result_dir = Path(episode["result_dir"])
        if os.path.lexists(result_dir):
            problems.append(f"{episode['key']}: result folder already exists: {result_dir}")
            break
        code = runner(list(episode["argv"]), timeout)
        if code != 0:
            problems.append(f"{episode['key']}: trainer exited with code {code}")
            break
        result_path = result_dir / "result.json"
        try:
            raw = _read_json_object(result_path, "result.json")
            checked = validate_result(raw, episode)
        except (ReevaluationError, ValueError) as exc:
            problems.append(f"{episode['key']}: {exc}")
            break
        details = analyzer._extract_outcome_details(raw, Path(plan["out"]), Path(plan["out"]))
        results[episode["key"]] = {**checked, "details": details}
    return results, problems


# --------------------------------------------------------------------------------------------------- scoring

_RENAME = {"winner_success": "candidate_success", "winner_losses": "candidate_losses",
           "winner_lost_metal": "candidate_lost_metal"}


def _summarize(cases: list[dict], init: dict[str, dict], cand: dict[str, dict]) -> dict:
    """Stratum summary reusing analyzer._compute_mission_breakdown (the source of ``inert_cases``)."""
    pairs, raw = [], {}
    net_wins = 0
    for index, case in enumerate(cases):
        i, c = init[case["case"]], cand[case["case"]]
        pairs.append({"index": index, "initial_success": i["success"], "winner_success": c["success"],
                      "delta": c["score"] - i["score"]})
        for arm, row in (("initial", i), ("winner", c)):
            detail = dict(row["details"])
            detail["mission"] = case["mission"]
            raw[f"final-{arm}-{index:02d}"] = detail
        net_wins += (1 if c["success"] else 0) - (1 if i["success"] else 0)
    missions = analyzer._compute_mission_breakdown(pairs, raw)
    renamed = {m: {_RENAME.get(k, k): v for k, v in entry.items()} for m, entry in missions.items()}
    n = len(cases)
    return {
        "n": n,
        "mean_delta": sum(p["delta"] for p in pairs) / n if n else 0.0,
        "net_wins": net_wins,
        "initial_success": sum(1 for p in pairs if p["initial_success"]),
        "candidate_success": sum(1 for p in pairs if p["winner_success"]),
        "inert_cases": sum(e.get("inert_cases", 0) for e in renamed.values()),
        "by_mission": renamed,
    }


def strata_breakdown(panel_cases: list[dict], init: dict[str, dict], cand: dict[str, dict]) -> dict:
    return {
        "by_mission": {m: _summarize([c for c in panel_cases if c["mission"] == m], init, cand) for m in MISSIONS},
        "by_terrain": {t: _summarize([c for c in panel_cases if c["terrain"] == t], init, cand) for t in TERRAINS},
        "by_cell": {f"{m}/{t}": _summarize([c for c in panel_cases if c["mission"] == m and c["terrain"] == t], init, cand)
                    for m in MISSIONS for t in TERRAINS},
    }


def score_results(plan: dict, panel_cases: list[dict], results: dict[str, dict], z_threshold: float) -> dict:
    """Paired scoring of a complete result set under R1. ``promotion`` is hard-coded False."""
    by_policy: dict[str, dict[str, dict]] = {}
    for episode in plan["episodes"]:
        row = results[episode["key"]]
        by_policy.setdefault(episode["policy"], {})[episode["case"]] = row
    mission_of = {c["case"]: c["mission"] for c in panel_cases}

    def outcome_rows(policy: str) -> list[dict]:
        return [{"case": case, "mission": mission_of[case], "score": row["score"], "success": row["success"]}
                for case, row in sorted(by_policy[policy].items())]

    candidate_names = [c["name"] for c in plan["candidates"]]
    r1 = select_stratified_panel_r1(outcome_rows(INITIAL), {n: outcome_rows(n) for n in candidate_names},
                                    z_threshold=z_threshold)
    candidates_out = {}
    for entry in plan["candidates"]:
        name = entry["name"]
        ev = r1["candidates"][name]
        match = _ARCHIVE_NAME.match(Path(entry["path"]).name)
        candidates_out[name] = {
            "path": entry["path"], "sha256": entry["sha256"],
            "iteration": int(match.group(1)) if match else None,
            "n": ev["n"], "mean_delta": ev["mean_delta"], "se_delta": ev["se_delta"], "z_stat": ev["z_stat"],
            "required_delta": ev["required_delta"], "raid_net_wins": ev["raid_net_wins"],
            "defend_net_wins": ev["defend_net_wins"], "panel_rule_passed": ev["passed"],
            "rejection_reasons": ev["rejection_reasons"],
            "strata": strata_breakdown(panel_cases, by_policy[INITIAL], by_policy[name]),
        }
    return {
        "promotion": False,
        "promotion_note": PROMOTION_NOTE,
        "r1_verdict": {
            "selected_by_panel_rule": r1["selected"],
            "panel_rule_passed": bool(r1["promoted"]),
            "best_mean_delta": r1["best_mean_delta"],
            "z_threshold": r1["z_threshold"],
            "promotion": False,
        },
        "candidates": candidates_out,
    }


def render_markdown(report: dict) -> str:
    lines = [f"# Stratified re-evaluation: {report['panel']['panel_id']}", "",
             f"Status: {report['status']}. Promotion: **{report['promotion']}** ({report['promotion_note']})", ""]
    if report["status"] != "complete":
        lines += ["Problems:"] + [f"- {p}" for p in report["problems"]]
        return "\n".join(lines) + "\n"
    verdict = report["r1_verdict"]
    lines += [f"R1 single-panel verdict: selected `{verdict['selected_by_panel_rule']}` "
              f"(panel_rule_passed={verdict['panel_rule_passed']}, z>={verdict['z_threshold']}).", "",
              "| candidate | mean_delta | se_delta | z_stat | raid_net | defend_net | inert | pass |",
              "| --- | --- | --- | --- | --- | --- | --- | --- |"]
    for name, c in report["candidates"].items():
        z = c["z_stat"]
        z_text = f"{z:+.2f}" if isinstance(z, (int, float)) else str(z)
        lines.append(f"| {name} | {c['mean_delta']:+.2f} | {c['se_delta']:.2f} | {z_text} | {c['raid_net_wins']:+d} | "
                     f"{c['defend_net_wins']:+d} | {c['strata']['by_mission']['raid']['inert_cases']} | "
                     f"{'yes' if c['panel_rule_passed'] else 'no'} |")
    return "\n".join(lines) + "\n"


def build_report(plan: dict, status: str, problems: list[str], scored: dict | None, completed: int,
                 z_threshold: float) -> dict:
    report = {
        "format": REPORT_FORMAT, "schema_version": 1, "status": status, "promotion": False,
        "promotion_note": PROMOTION_NOTE, "plan_sha256": plan["plan_sha256"],
        "panel": plan["panel"], "initial": plan["initial"], "z_threshold": z_threshold,
        "accounting": {**plan["accounting"], "episodes_completed": completed},
        "warnings": plan["warnings"], "problems": problems, "r1_verdict": None, "candidates": {},
    }
    if scored is not None:
        report.update({"r1_verdict": scored["r1_verdict"], "candidates": scored["candidates"]})
    return json_safe(report)


# --------------------------------------------------------------------------------------------------- driver

def run(args: argparse.Namespace, runner: Runner | None = None) -> tuple[int, dict]:
    """Plan (and with ``--execute`` run) a re-evaluation. Returns (exit code, plan or report)."""
    out = Path(args.out)
    panel = load_panel_manifest(Path(args.panel))
    initial = _actor_entry(INITIAL, Path(args.initial_actor), "initial")
    archive_dir = Path(args.archive_dir) if args.archive_dir else None
    candidates = discover_candidates(archive_dir, [Path(p) for p in args.candidate or []],
                                     every=args.every, limit=args.max_candidates)
    trainer = None
    if args.trainer:
        trainer = os.path.abspath(args.trainer)
        if args.execute and not Path(trainer).is_file():
            raise ReevaluationError([f"trainer executable not found: {trainer}"])
    elif args.execute:
        raise ReevaluationError(["--execute requires --trainer"])
    plan = build_plan(panel, initial, candidates, trainer, out)
    problems = []
    if args.execute:
        if args.max_episodes is None:
            problems.append("--execute requires --max-episodes")
        elif plan["accounting"]["episodes"] > args.max_episodes:
            problems.append(f"plan needs {plan['accounting']['episodes']} episodes, above --max-episodes {args.max_episodes}")
    if problems:
        raise ReevaluationError(problems)
    roots, files = _protected_sources(plan, archive_dir, Path(args.campaign_dir) if args.campaign_dir else None,
                                      [Path(p) for p in args.protect or []])
    check_output_boundary(plan, roots, files)
    if not args.execute:
        plan["mode"] = "dry-run"
        return 0, plan

    runner = runner or default_runner
    outputs = [("plan", out / "plan.json", json.dumps(json_safe(plan), indent=2, sort_keys=True) + "\n")]
    outputs += [(f"job:{e['key']}", e["job_path"], json.dumps(e["job"], indent=2, sort_keys=True) + "\n")
                for e in plan["episodes"]]
    try:
        report_output.publish_reports(outputs, protected_roots=roots, protected_files=files)
    except ReportOutputError as exc:
        raise ReevaluationError(exc.reasons) from exc
    (out / "results").mkdir(exist_ok=True)

    results, run_problems = execute_episodes(plan, runner, args.timeout_seconds)
    scored = None
    status = "incomplete"
    if not run_problems and len(results) == len(plan["episodes"]):
        scored = score_results(plan, panel["cases"], results, args.z_threshold)
        status = "complete"
    report = build_report(plan, status, run_problems, scored, len(results), args.z_threshold)
    try:
        report_output.publish_reports(
            [("report", out / "report.json", json.dumps(report, indent=2, sort_keys=True) + "\n"),
             ("report-md", out / "report.md", render_markdown(report))],
            protected_roots=roots, protected_files=files)
    except ReportOutputError as exc:
        raise ReevaluationError(exc.reasons) from exc
    return (0 if status == "complete" else 2), report


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--panel", required=True, help="Stratified panel manifest JSON.")
    parser.add_argument("--initial-actor", required=True, help="Frozen initial-actor.json.")
    parser.add_argument("--archive-dir", help="Closed lane actor-archive folder holding iteration-*.json.")
    parser.add_argument("--candidate", action="append", help="Explicit candidate actor JSON (repeatable).")
    parser.add_argument("--every", type=int, default=1, help="Keep archive iterations divisible by this (default 1).")
    parser.add_argument("--max-candidates", type=int, help="Keep only the first N candidates (after --every).")
    parser.add_argument("--out", required=True, help="Brand-new output folder; never inside a source package.")
    parser.add_argument("--trainer", help="Frozen trainer executable (required with --execute).")
    parser.add_argument("--campaign-dir", help="Closed campaign root to protect in addition to the archive.")
    parser.add_argument("--protect", action="append", help="Extra folder the output must never be inside.")
    parser.add_argument("--z-threshold", type=float, default=2.87)
    parser.add_argument("--max-episodes", type=int, help="Hard episode bound; required with --execute.")
    parser.add_argument("--timeout-seconds", type=float, default=DEFAULT_TIMEOUT_SECONDS)
    parser.add_argument("--json", action="store_true", help="Print the full plan/report as JSON.")
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--dry-run", action="store_true", help="Validate and print the plan; run and write nothing.")
    mode.add_argument("--execute", action="store_true", help="Launch single-episode evaluations (native cost).")
    return parser


def main(argv: list[str] | None = None, runner: Runner | None = None) -> int:
    args = build_parser().parse_args(argv)
    try:
        code, payload = run(args, runner)
    except ReevaluationError as exc:
        print("refused:", file=sys.stderr)
        for problem in exc.problems:
            print(f"  - {problem}", file=sys.stderr)
        return 1
    if args.json:
        print(json.dumps(json_safe(payload), indent=2, sort_keys=True))
    elif args.dry_run:
        acct = payload["accounting"]
        print(f"dry-run OK: {acct['policies']} policies x {acct['cases']} cases = {acct['episodes']} episodes "
              f"-> {payload['out']} (promotion=False; nothing run or written)")
        for warning in payload["warnings"]:
            print(f"  warning: {warning}")
    else:
        print(f"status={payload['status']} promotion={payload['promotion']} "
              f"episodes={payload['accounting']['episodes_completed']}/{payload['accounting']['episodes']}")
        for problem in payload["problems"]:
            print(f"  problem: {problem}")
        if payload["r1_verdict"]:
            print(f"  selected_by_panel_rule={payload['r1_verdict']['selected_by_panel_rule']} "
                  f"panel_rule_passed={payload['r1_verdict']['panel_rule_passed']}")
    return code


if __name__ == "__main__":
    raise SystemExit(main())
