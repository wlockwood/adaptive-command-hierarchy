"""Measure a sealed hierarchy counterfactual without training or publishing."""

from __future__ import annotations

import argparse
import math
import os
from pathlib import Path
import shutil
import sys
import time

if __package__:
    from .ach_data_paths import data_root, runs_root
    from .ach_hierarchical_grounding import execute_matrix, freeze_cases, read, sha256
    from .diagnose_hierarchy_transfer import investment_choice_coverage, operations_summary
    from .overnight_fixed_training import persist
    from .prepare_quartermaster_leverage_panel import ACTIONS as INVESTMENT_ACTIONS
    from .prepare_squad_grounding_panel import map_geometry_sha256
    from .resilient_training_process import OwnedProcess
    from .resilient_training_state import OutputLock
else:
    from ach_data_paths import data_root, runs_root
    from ach_hierarchical_grounding import execute_matrix, freeze_cases, read, sha256
    from diagnose_hierarchy_transfer import investment_choice_coverage, operations_summary
    from overnight_fixed_training import persist
    from prepare_quartermaster_leverage_panel import ACTIONS as INVESTMENT_ACTIONS
    from prepare_squad_grounding_panel import map_geometry_sha256
    from resilient_training_process import OwnedProcess
    from resilient_training_state import OutputLock


ROOT = Path(__file__).resolve().parents[1]
MIN_DISK_BYTES = 40 * 1024 ** 3
SCHEMAS = {"operations": "ach-operations-policy-v1", "quartermaster": "ach-opening-investment-v1"}


def checked_file(root, path, expected):
    relative = Path(path)
    file = (root / relative).resolve(strict=True)
    if relative.is_absolute() or not file.is_relative_to(root) or sha256(file) != expected:
        raise ValueError(f"diagnostic input changed or escaped the package: {path}")
    return file


def load_package(path):
    panel = read(path)
    root = path.parent.resolve()
    layer = next((name for name in SCHEMAS if panel["schema"] == f"ach-{name}-leverage-panel-v1"), None)
    if (layer is None or panel["diagnostic_only"] is not True
            or panel["max_native_calls"] != 8 or len(panel["cases"]) != 4):
        raise ValueError("expected a four-case, eight-call hierarchy diagnostic package")
    actors = {name: read(checked_file(root, panel["actors"][name]["path"],
                                      panel["actors"][name]["sha256"]))
              for name in ("identity", "preference")}
    if any(actor["feature_schema"] != SCHEMAS[layer] for actor in actors.values()):
        raise ValueError(f"diagnostic requires ordinary {layer} policy actors")
    for case in panel["cases"]:
        for key in ("map", "scenario", "catalog"):
            asset = checked_file(root, case[key], case[f"{key}_sha256"])
            if key == "map" and map_geometry_sha256(read(asset)) != case["map_geometry_sha256"]:
                raise ValueError(f"diagnostic terrain digest differs: {asset}")
    return panel, actors, layer


def assess_leverage(out, results, layer="operations"):
    cases = {}
    for name, pair in results.items():
        left, right = [pair[arm] for arm in ("identity", "preference")]
        trace = lambda arm: read(out / name / arm / "delivery-source-trace.json")
        baseline, candidate = trace("identity"), trace("preference")
        comparison = operations_summary(baseline, candidate, (left, right))
        if layer == "operations":
            reference = [event["fact"] for event in baseline["events"] if event["kind"] == "policy"]
            comparison["executed_different_work"] = any(
                not comparison["delivery_stages"][stage]["identical"]
                for stage in ("mission", "admission")
            )
        else:
            reference, trials = [read(Path(result["result"]))["sides"][0]["investment_decisions"]
                                 for result in (left, right)]
            coverage = {arm: investment_choice_coverage(INVESTMENT_ACTIONS, rows)
                        for arm, rows in (("identity", reference), ("preference", trials))}
            comparison.update(decisions=coverage["preference"]["decisions"],
                              free_decisions=coverage["preference"]["free_decisions"],
                              investment_choice_coverage=coverage)
            comparison["overrides"] = [dict(
                {key: row[key] for key in ("tick", "action", "teacher_action", "mask")},
                job=row.get("job"),
            ) for row in trials if row["action"] != row["teacher_action"]]
            committed = [[(row["tick"], row["action"], row["job"]) for row in rows if row.get("job") is not None]
                         for rows in (reference, trials)]
            comparison["executed_different_work"] = committed[0] != committed[1]
        if any(row["action"] != row["teacher_action"] for row in reference):
            raise ValueError(f"identity changed the teacher decision in {name}")
        comparison["casualty_metal_delta"] = right["casualty_metal"] - left["casualty_metal"]
        comparison["valid"] = all(
            result["audit"]["disposition"] == "verified"
            and not result["resource_violations"] and not result["unresolved_objective_targets"]
            for result in (left, right)
        )
        cases[name] = comparison
    gain = math.fsum(case["score_delta"] for case in cases.values()) / len(cases)
    causal_gain = any(row["overrides"] and row["executed_different_work"] and row["score_delta"] > 0
                      for row in cases.values())
    eligible = (gain > 0.03 and causal_gain
                and all(case["valid"] and not case["lost_objectives"] for case in cases.values())
                and math.fsum(case["casualty_metal_delta"] for case in cases.values()) <= 0)
    return {"mean_gain": gain, "causal_gain": causal_gain, "eligible": eligible, "cases": cases}


def diagnose(opening, manifest, out, deadline, data):
    reserve = lambda: shutil.disk_usage(data).free
    before = reserve()
    if before < MIN_DISK_BYTES:
        raise ValueError("insufficient ACH disk reserve")
    pin = sha256(manifest)
    panel, models, layer = load_package(manifest)
    out.mkdir()
    options = {"investment_opportunities": {}} if layer == "quartermaster" else {}
    frozen = freeze_cases(manifest.parent, out / "inputs", **options)
    pinned_cases = {case["case_id"]: case for case in panel["cases"]}
    if set(frozen) != set(pinned_cases):
        raise ValueError("Operations diagnostic frozen cases differ from the declared panel")
    for name, (config, hashes) in frozen.items():
        declared = pinned_cases[name]
        if (config["seed"] != declared["seed"] or hashes != {
                "scenario": declared["scenario_sha256"], "map_path": declared["map_sha256"],
                "catalog_path": declared["catalog_sha256"]}):
            raise ValueError(f"frozen Operations diagnostic input changed: {name}")
    history = data / "models/hierarchical/active.grounding-panels.json"

    def charge():
        maps = {case["map_sha256"] for case in panel["cases"]}
        geometry = {case["map_geometry_sha256"] for case in panel["cases"]}
        seeds = {case["seed"] for case in panel["cases"]}
        if len(geometry) != 2 or len(seeds) != 4 or sha256(manifest) != pin:
            raise ValueError("Operations diagnostic requires two distinct terrains and four fresh seeds")
        with OutputLock(history.with_suffix(".lock")):
            if sha256(history) != panel["exposure_ledger_sha256"]:
                raise ValueError("exposure ledger changed after Operations diagnostic authoring")
            previous = read(history)
            if any(maps.intersection(row["maps"]) or seeds.intersection(row["seeds"])
                   or geometry.intersection(row.get("geometries", [])) for row in previous):
                raise ValueError("Operations diagnostic uses an exposed map or seed")
            record = dict(campaign=str(out), diagnostic_only=True, panel_sha256=pin,
                          maps=sorted(maps), geometries=sorted(geometry), seeds=sorted(seeds))
            persist(history, [*previous, record])
        persist(out / "reservation.json", record)

    scratch = out / "tmp"
    scratch.mkdir()
    env = dict(os.environ, TMP=str(scratch), TEMP=str(scratch), TEMPDIR=str(scratch))

    def command(args, logs):
        if reserve() < MIN_DISK_BYTES or time.time() >= deadline:
            raise TimeoutError("Operations diagnostic time or disk cutoff")
        process = OwnedProcess(args, ROOT, logs, env, deadline=deadline)
        try:
            while (code := process.poll()) is None:
                if reserve() < MIN_DISK_BYTES or time.time() >= deadline:
                    raise TimeoutError("Operations diagnostic time or disk cutoff")
                time.sleep(0.25)
            if code:
                raise RuntimeError(f"{layer} diagnostic command failed, see {logs}")
        finally:
            process.stop()

    matrix = out / "native"
    actors = {key: (actor, None) if layer == "operations" else (None, actor)
              for key, actor in models.items()}
    try:
        results, receipt = execute_matrix(opening, matrix, frozen, actors, command,
                                          [f"compare one predeclared legal {layer} counterfactual"],
                                          before_execution=charge)
        report = assess_leverage(matrix, results, layer)
        persist(out / "report.json", dict(schema=f"ach-{layer}-native-leverage-v1", diagnostic_only=True,
                                         panel_sha256=pin, before=before, after=reserve(),
                                         **receipt, **report))
    except (OSError, RuntimeError, ValueError, KeyError) as error:
        ledger, progress = (matrix / name for name in ("qualification.ledger.jsonl", "progress.json"))
        persist(out / "failure.json", {
            "error": str(error), "eligible": False, "panel_sha256": pin,
            "registered_calls": len(ledger.read_bytes().splitlines()) if ledger.exists() else 0,
            "completed_calls": sum(map(len, read(progress).values())) if progress.exists() else 0,
            "before": before, "after": reserve(),
        })
        raise
    finally:
        if not any(scratch.iterdir()):
            scratch.rmdir()
    return report


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("opening", "manifest", "out"):
        parser.add_argument(f"--{name}", type=Path, required=True)
    parser.add_argument("--seconds", type=int, default=1200)
    args = parser.parse_args()
    output = args.out.resolve()
    if args.seconds <= 0 or not output.is_relative_to(runs_root(ROOT).resolve()):
        parser.error("require positive seconds and an output inside ACH runs")
    try:
        report = diagnose(args.opening.resolve(), args.manifest.resolve(), output,
                          time.time() + args.seconds, data_root(ROOT))
        print(f"Mean native gain {report['mean_gain']:+.6f}, eligible {report['eligible']}")
    except (OSError, RuntimeError, KeyError, ValueError) as error:
        print(error, file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
