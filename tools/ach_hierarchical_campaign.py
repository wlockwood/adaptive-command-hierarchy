"""Train isolated ACH layers, evaluate a registered MiniBAR matrix and publish passing actors."""
from __future__ import annotations

import argparse
from datetime import datetime, timezone
import hashlib
import json
import math
import os
from pathlib import Path
import shutil
import subprocess
import sys
import time

if __package__:
    from .ach_data_paths import cargo_target_root, data_root, runs_root
    from .ach_hierarchical_grounding import (
        ARMS, LAYERS, MIN_PROMOTION_CASES, evaluate, freeze_cases, read, score_panel, sha256,
    )
    from .overnight_fixed_training import persist
    from .prepare_squad_grounding_panel import map_geometry_sha256
    from .resilient_training_process import OwnedProcess
    from .resilient_training_state import OutputLock
else:
    from ach_data_paths import cargo_target_root, data_root, runs_root
    from ach_hierarchical_grounding import (
        ARMS, LAYERS, MIN_PROMOTION_CASES, evaluate, freeze_cases, read, score_panel, sha256,
    )
    from overnight_fixed_training import persist
    from prepare_squad_grounding_panel import map_geometry_sha256
    from resilient_training_process import OwnedProcess
    from resilient_training_state import OutputLock


ROOT = Path(__file__).resolve().parents[1]
BUNDLE_SCHEMA = "ach-hierarchical-active-bundle-v1"
RUN_SCHEMA = "ach-hierarchical-campaign-v1"
TRAINERS = {
    "operations": "ach-operations-ppo",
    "quartermaster": "ach-quartermaster-sandbox",
    "strategy": "ach-strategy-ppo",
}
ACTOR_SCHEMAS = {
    "operations": "ach-operations-policy-v1",
    "quartermaster": "ach-opening-investment-v1",
    "strategy": "ach-strategy-policy-v1",
}
CHECKPOINT_SCHEMAS = {
    "operations": "ach-operations-ppo-v1",
    "quartermaster": "ach-opening-ppo-v1",
    "strategy": "ach-strategy-ppo-v1",
}
BINARIES = (*TRAINERS.values(), "ach-opening")


def binary_name(name):
    return name + (".exe" if os.name == "nt" else "")


def utc(epoch=None):
    return datetime.fromtimestamp(time.time() if epoch is None else epoch, timezone.utc).isoformat()


def current_bundle(path):
    try:
        return path.read_bytes()
    except FileNotFoundError:
        return None


def publish_bundle(path, expected, bundle):
    path.parent.mkdir(parents=True, exist_ok=True)
    with OutputLock(path.with_suffix(".publication.lock")):
        if current_bundle(path) != expected:
            raise ValueError(f"active bundle changed during the campaign: {path}")
        persist(path, bundle)


def reserve_panel(bundle_path, output, cases, *, exposure_ledger_sha256=None):
    """Precharge map/seed identities before native work, including interrupted runs."""
    history = bundle_path.with_suffix(".grounding-panels.json")
    history.parent.mkdir(parents=True, exist_ok=True)
    with OutputLock(history.with_suffix(".lock")):
        if exposure_ledger_sha256 is not None and sha256(history) != exposure_ledger_sha256:
            raise ValueError("exposure ledger changed after qualification panel authoring")
        previous = read(history) if history.exists() else []
        maps = {inputs["map_path"] for _, inputs in cases.values()}
        geometries = {map_geometry_sha256(read(Path(config["map_path"])))
                      for config, _ in cases.values() if "map_path" in config}
        seeds = {config["seed"] for config, _ in cases.values()}
        fresh = not any(maps.intersection(row["maps"]) or seeds.intersection(row["seeds"])
                        or geometries.intersection(row.get("geometries", [])) for row in previous)
        previous.append(dict(campaign=str(output), maps=sorted(maps), seeds=sorted(seeds),
                             geometries=sorted(geometries)))
        persist(history, previous)
        return fresh


def load_artifact(layer, entry, parent):
    files = {}
    for name in ("actor", "checkpoint", "report"):
        if name == "report" and name not in entry:
            continue
        path = (parent / entry[name]).resolve(strict=True)
        if sha256(path) != entry[f"{name}_sha256"]:
            raise ValueError(f"{layer} {name} hash mismatch: {path}")
        files[name] = path
    actor, checkpoint = read(files["actor"]), read(files["checkpoint"])
    if (actor["feature_schema"] != ACTOR_SCHEMAS[layer]
            or checkpoint["schema"] != CHECKPOINT_SCHEMAS[layer] or checkpoint["actor"] != actor):
        raise ValueError(f"{layer} actor schema or checkpoint mismatch: {files['actor']}")
    return actor


def freeze_campaign_panel(fixtures, destination):
    manifest = fixtures / "manifest.json"
    if not manifest.exists():
        return freeze_cases(fixtures, destination), None
    panel = read(manifest)
    if panel.get("diagnostic_only") is True:
        raise ValueError("a diagnostic panel cannot be used for a training campaign")
    if panel.get("schema") != "ach-quartermaster-qualification-panel-v1":
        return freeze_cases(fixtures, destination), None
    if panel["diagnostic_only"] is not False or panel["max_native_calls"] != 16:
        raise ValueError("expected a sealed 16-call Quartermaster qualification panel")
    frozen = freeze_cases(fixtures, destination, investment_opportunities={})
    declared = {case["case_id"]: case for case in panel["cases"]}
    if len(frozen) != 4 or set(frozen) != set(declared):
        raise ValueError("the frozen cases differ from the declared Quartermaster panel")
    geometries = set()
    for name, (config, pins) in frozen.items():
        case = declared[name]
        geometry = map_geometry_sha256(read(Path(config["map_path"])))
        if (config["seed"] != case["seed"] or pins != {
                "scenario": case["scenario_sha256"], "map_path": case["map_sha256"],
                "catalog_path": case["catalog_sha256"]} or geometry != case["map_geometry_sha256"]):
            raise ValueError(f"Quartermaster qualification pins changed: {name}")
        geometries.add(geometry)
    if len(geometries) != len(frozen):
        raise ValueError("Quartermaster qualification requires physically distinct terrains")
    return frozen, {"sha256": sha256(manifest), "ledger_sha256": panel["exposure_ledger_sha256"]}


def load_bundle(path, snapshot):
    if snapshot is None:
        return {"schema": BUNDLE_SCHEMA, "layers": {}}, dict.fromkeys(LAYERS)
    bundle = json.loads(snapshot)
    if bundle["schema"] != BUNDLE_SCHEMA or not set(bundle["layers"]) <= set(LAYERS):
        raise ValueError(f"unsupported active bundle: {path}")
    return bundle, {
        layer: load_artifact(layer, bundle["layers"][layer], path.parent) if layer in bundle["layers"] else None
        for layer in LAYERS
    }


def training_artifacts(layer, output):
    report_path = output / "report.json"
    report = read(report_path)
    entry = {"report": str(report_path), "report_sha256": sha256(report_path)}
    for name in ("actor", "checkpoint"):
        entry[name] = str(output / f"{name}.json")
        entry[f"{name}_sha256"] = report[f"{name}_sha256"]
    return entry, load_artifact(layer, entry, output), report


def run_command(argv, logs, deadline, *, cwd=ROOT, env=None):
    if time.time() >= deadline:
        raise TimeoutError("campaign cutoff reached")
    process = OwnedProcess(argv, cwd, logs, env=env, deadline=deadline)
    try:
        while (code := process.poll()) is None:
            remaining = deadline - time.time()
            if remaining <= 0:
                raise TimeoutError(f"campaign cutoff reached while running {argv[0]}")
            time.sleep(min(remaining, 0.25))
        if code:
            raise RuntimeError(f"{argv[0]} exited {code}. See {logs / 'stderr.log'}")
    finally:
        process.stop()


def launch_capture_sources(output):
    """Build from the current sources with the existing passive launch patch."""
    build_root = output / "build-source"
    ach = build_root / "ach"
    minibar = build_root / "minibar"
    ach.mkdir(parents=True)
    minibar.mkdir()
    for source, destination, trees in (
            (ROOT, ach, ("crates", "patches")),
            (ROOT.parent / "minibar", minibar, ("src", "viewer"))):
        for file in ("Cargo.toml", "Cargo.lock"):
            shutil.copyfile(source / file, destination / file)
        for tree in trees:
            shutil.copytree(source / tree, destination / tree)
    catalog = Path("examples/bar-opening/strategic-v1/inputs/catalog.json")
    (ach / catalog).parent.mkdir(parents=True)
    shutil.copyfile(ROOT / catalog, ach / catalog)
    patch = ach / "patches/minibar-weapon-launch-capture.patch"
    result = subprocess.run(["git", "apply", "--reverse", "--check", str(patch)],
                            cwd=minibar, capture_output=True, timeout=15)
    if result.returncode:
        result = subprocess.run(["git", "apply", str(patch)], cwd=minibar,
                                capture_output=True, text=True, timeout=15)
        if result.returncode:
            raise ValueError(f"isolated MiniBAR launch-capture patch failed: {result.stderr.strip()}")
    return ach


def freeze_binaries(output, bin_dir, command):
    if bin_dir is None:
        run_key = hashlib.sha256(os.fsencode(output)).hexdigest()[:16]
        target = cargo_target_root(ROOT).parent / f"hierarchical-{run_key}"
        sources = launch_capture_sources(output)
        env = dict(os.environ)
        if "CARGO_ENCODED_RUSTFLAGS" in env:
            flags = env["CARGO_ENCODED_RUSTFLAGS"]
            env["CARGO_ENCODED_RUSTFLAGS"] = "\x1f".join(
                [argument for argument in (flags, "--cfg", "ach_minibar_weapon_launch_capture") if argument])
        else:
            env["RUSTFLAGS"] = f"{env.get('RUSTFLAGS', '')} --cfg ach_minibar_weapon_launch_capture".strip()
        command(["cargo", "build", "--release", "--locked", "--offline", "--target-dir", target,
                 "-p", "ach-train", "-p", "ach-runner",
                 *(arg for name in BINARIES for arg in ("--bin", name))], output / "build-process",
                cwd=sources, env=env)
        bin_dir = target / "release"
    frozen = output / "bin"
    frozen.mkdir()
    paths = {}
    for name in BINARIES:
        source = bin_dir / binary_name(name)
        path = frozen / source.name
        shutil.copy2(source, path)
        paths[name] = path
    return paths


def finish_grounding(output, bundle_path, expected, artifact_entries, training_reports,
                     grounding, new_to_bundle, analysis_only, deadline):
    # A sandbox holdout decline independently disqualifies a trained actor.
    held_out = {}
    if "operations" in training_reports:
        ops = training_reports["operations"]["holdout"]
        held_out["operations"] = ops["candidate_score"] - ops["baseline_score"]
    if "quartermaster" in training_reports:
        qm = training_reports["quartermaster"]["holdout"]
        held_out["quartermaster"] = qm["candidate"]["mean_score"] - qm["teacher"]["mean_score"]
    qm_fit = training_reports.get("quartermaster", {})
    qm_warm_start_only = bool(qm_fit.get("warm_start_sha256") and (
        (qm_fit.get("native_retention") or {}).get("selected_update", 0) <= 0
        or qm_fit.get("selected_actor_changed") is not True
    ))
    ops_fit = training_reports.get("operations", {})
    ops_warm_start_only = bool(ops_fit.get("warm_start_sha256") and ops_fit.get("selected_update", 0) <= 0)
    untrained = {layer for layer, unchanged in (("operations", ops_warm_start_only),
                                                ("quartermaster", qm_warm_start_only)) if unchanged}
    eligible = [layer for layer in grounding["promote"] if held_out.get(layer, 0.0) > 0
                and layer not in untrained]
    winners = eligible if new_to_bundle and not analysis_only else []
    report_path = output / "grounding/report.json"
    decision = dict(eligible=eligible, sandbox_holdout_deltas=held_out,
                    grounding_report=str(report_path), strategy="sandbox_only",
                    new_to_bundle=new_to_bundle, analysis_only=analysis_only)
    if qm_fit.get("warm_start_sha256"):
        decision["quartermaster_updated_from_warm_start"] = not qm_warm_start_only
    if ops_fit.get("warm_start_sha256"):
        decision["operations_updated_from_warm_start"] = not ops_warm_start_only
    if winners:
        if time.time() >= deadline:
            raise TimeoutError("campaign cutoff reached before promotion")
        bundle, _ = load_bundle(bundle_path, expected)
        # Recheck the artifact pairs immediately before updating the live pointer.
        for layer in winners:
            load_artifact(layer, artifact_entries[layer], output)
        layers = dict(bundle["layers"])
        for layer in winners:
            layers[layer] = artifact_entries[layer]
        publish_bundle(bundle_path, expected, dict(bundle, layers=layers, last_promotion={
            "campaign": str(output), "grounding_report": str(report_path),
            "grounding_sha256": sha256(report_path), "utc": utc(),
        }))
    decision["promoted"] = winners
    persist(output / "decision.json", decision)
    state = "promoted" if winners else "diagnostic" if analysis_only or not new_to_bundle else "rejected"
    return state, decision


def run_campaign(args, output, bundle_path, deadline):
    output.mkdir(parents=True, exist_ok=False)
    status_path = output / "status.json"
    status = dict(schema=RUN_SCHEMA, start_utc=utc(), cutoff_utc=utc(deadline), bundle=str(bundle_path),
                  seed=args.seed, state="initializing")
    persist(status_path, status)

    def stage(state, **details):
        status.update(state=state, updated_utc=utc(), **details)
        persist(status_path, status)
        print(f"{status['updated_utc']} {state}", flush=True)

    def command(argv, logs, **options):
        run_command(argv, logs, deadline, **options)

    try:
        expected = current_bundle(bundle_path)
        _, baseline = load_bundle(bundle_path, expected)
        if expected is not None:
            (output / "baseline-bundle.json").write_bytes(expected)
        stage("freezing_inputs")
        cases, sealed_panel = freeze_campaign_panel(args.fixtures, output / "held-out")
        if sealed_panel is not None and args.layers != "quartermaster":
            raise ValueError("the sealed Quartermaster panel requires --layers quartermaster")
        if not args.analysis_only and len(cases) < MIN_PROMOTION_CASES:
            raise ValueError("promotion requires at least four matched cases; use --analysis-only for smaller panels")
        qm_fixtures = output / "quartermaster-fixtures"
        shutil.copytree(ROOT / "examples/quartermaster-stress", qm_fixtures)
        operations_calibration = None
        if args.operations_calibration is not None:
            operations_calibration = output / "operations-delivery-calibration.json"
            shutil.copyfile(args.operations_calibration, operations_calibration)
        pressure_onsets = None
        if args.quartermaster_pressure_onsets is not None:
            pressure_onsets = output / "quartermaster-pressure-onsets.json"
            shutil.copyfile(args.quartermaster_pressure_onsets, pressure_onsets)
        pressure_pin = sha256(pressure_onsets) if pressure_onsets else None
        warm_starts = {}
        for layer in LAYERS:
            source = getattr(args, f"{layer}_warm_start")
            if source is not None:
                actor = output / f"{layer}-initial-actor.json"
                shutil.copyfile(source, actor)
                warm_starts[layer] = (actor, sha256(actor))
        retention = {}
        for layer in LAYERS:
            source = getattr(args, f"{layer}_retention")
            if source is not None:
                frozen = output / f"{layer}-native-retention.json"
                shutil.copyfile(source, frozen)
                retention[layer] = (frozen, sha256(frozen))
        executables = freeze_binaries(output, args.bin_dir, command)
        persist(output / "inputs.json", {
            "executables": {name: {"path": str(path), "sha256": sha256(path)}
                            for name, path in executables.items()},
            "launch_patch_sha256": sha256(output / "build-source/ach/patches/minibar-weapon-launch-capture.patch")
            if args.bin_dir is None else None,
            "quartermaster_fixtures": {path.relative_to(qm_fixtures).as_posix(): sha256(path)
                                       for path in sorted(qm_fixtures.rglob("*")) if path.is_file()},
            "qualification_panel": sealed_panel,
            "calibration": {
                "operations_delivery_sha256": sha256(operations_calibration) if operations_calibration else None,
                "operations_warm_start_sha256": warm_starts.get("operations", (None, None))[1],
                "quartermaster_warm_start_sha256": warm_starts.get("quartermaster", (None, None))[1],
                "quartermaster_assembly_seconds": args.quartermaster_assembly_seconds,
                "quartermaster_decision_seconds": args.quartermaster_decision_seconds,
                "quartermaster_offer_calibration": args.quartermaster_offer_calibration,
                "quartermaster_power_buffer_seconds": args.quartermaster_power_buffer_seconds,
                "quartermaster_constructor_start_seconds": args.quartermaster_constructor_start_seconds,
                "quartermaster_pressure_onsets_sha256": pressure_pin,
                "native_retention_sha256": {layer: pin for layer, (_, pin) in retention.items()},
            },
            "fixed_policies": {"strategy": "scripted per scenario", "platoon": "scripted",
                               "squad": "scripted", "opponent": "scripted per scenario"},
        })
        strategy_config = output / "strategy-config.json"
        persist(strategy_config, dict(updates=64, episodes_per_update=32, validation_episodes=48,
                                      assessment_episodes=128, seed=args.seed))
        train_output = output / "sandbox"
        train_output.mkdir()
        artifact_entries, actors, training_reports = {}, dict(baseline), {}
        operations_flags = [train_output / "operations", str(args.seed)]
        if operations_calibration is not None:
            operations_flags.extend(("60", operations_calibration))
        if "operations" in retention:
            operations_flags.append(retention["operations"][0])
        if "operations" in warm_starts:
            operations_flags.append(warm_starts["operations"][0])
        quartermaster_flags = ["--out", train_output / "quartermaster", "--fixtures", qm_fixtures,
                               "--seed", str(args.seed)]
        if args.quartermaster_assembly_seconds is not None:
            quartermaster_flags.extend(("--assembly-seconds", str(args.quartermaster_assembly_seconds)))
        if args.quartermaster_decision_seconds is not None:
            quartermaster_flags.extend(("--decision-seconds", str(args.quartermaster_decision_seconds)))
        if args.quartermaster_offer_calibration is not None:
            quartermaster_flags.extend(("--offer-calibration", args.quartermaster_offer_calibration))
        if args.quartermaster_power_buffer_seconds is not None:
            quartermaster_flags.extend(("--power-buffer-seconds", str(args.quartermaster_power_buffer_seconds)))
        if args.quartermaster_constructor_start_seconds is not None:
            quartermaster_flags.extend(("--constructor-start-seconds", str(args.quartermaster_constructor_start_seconds)))
        if pressure_onsets is not None:
            quartermaster_flags.extend(("--pressure-onsets", pressure_onsets))
        if "quartermaster" in retention:
            quartermaster_flags.extend(("--native-retention", retention["quartermaster"][0]))
        if "quartermaster" in warm_starts:
            quartermaster_flags.extend(("--initial-actor", warm_starts["quartermaster"][0]))
        for layer, flags in (
                ("operations", operations_flags),
                ("quartermaster", quartermaster_flags),
                ("strategy", [train_output / "strategy", strategy_config])):
            if args.layers != "both" and layer != args.layers:
                continue
            stage(f"training_{layer}")
            command([executables[TRAINERS[layer]], *flags], output / f"{layer}-process")
            artifact_entries[layer], actors[layer], training_reports[layer] = training_artifacts(
                layer, train_output / layer)
            if layer in retention:
                _, pin = retention[layer]
                applied = training_reports[layer].get("native_retention") or {}
                if (applied.get("sha256") != pin or applied.get("selected_matches_witnesses") is not True
                        or sha256(train_output / layer / "native-retention.json") != pin):
                    raise ValueError(f"{layer} did not apply the frozen retention witnesses")
        if args.quartermaster_offer_calibration and "quartermaster" in training_reports:
            if f"-{args.quartermaster_offer_calibration}" not in training_reports["quartermaster"]["reward_contract"]:
                raise ValueError("Quartermaster did not use the declared native offer calibration")
        if args.quartermaster_power_buffer_seconds is not None and "quartermaster" in training_reports:
            if training_reports["quartermaster"].get("power_buffer_seconds") != args.quartermaster_power_buffer_seconds:
                raise ValueError("Quartermaster did not use the declared power buffer")
        if args.quartermaster_constructor_start_seconds is not None and "quartermaster" in training_reports:
            if training_reports["quartermaster"].get("constructor_start_seconds") != args.quartermaster_constructor_start_seconds:
                raise ValueError("Quartermaster did not use the declared constructor start")
        if pressure_pin and "quartermaster" in training_reports:
            if training_reports["quartermaster"].get("pressure_onsets_sha256") != pressure_pin:
                raise ValueError("Quartermaster did not use the frozen asset-pressure onset profile")
        for layer, (_, pin) in warm_starts.items():
            if layer in training_reports and (
                    training_reports[layer].get("warm_start_sha256") != pin
                    or sha256(train_output / layer / "initial-actor.json") != pin):
                raise ValueError(f"{layer} did not use the frozen warm-start actor")
        persist(output / "sandbox-artifacts.json", artifact_entries)
        new_to_bundle = reserve_panel(bundle_path, output, cases,
                                      exposure_ledger_sha256=(sealed_panel or {}).get("ledger_sha256"))
        promotion_panel = new_to_bundle and not args.analysis_only
        stage("grounding", new_to_bundle=new_to_bundle, analysis_only=args.analysis_only)
        grounding = evaluate(executables["ach-opening"], output / "grounding", cases,
                             baseline, actors, command, bounded_losses=promotion_panel,
                             candidate_layers=(args.layers,) if args.layers != "both" else LAYERS)
        state, decision = finish_grounding(
            output, bundle_path, expected, artifact_entries, training_reports, grounding,
            new_to_bundle, args.analysis_only, deadline,
        )
        stage(state, **decision)
        return 0
    except TimeoutError as error:
        stage("cutoff", error=str(error))
        return 124
    except (OSError, ValueError, RuntimeError, KeyError, TypeError, subprocess.TimeoutExpired) as error:
        stage("failed", error=str(error))
        print(error, file=sys.stderr)
        return 1


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("command", nargs="?", choices=["run"], default="run")
    parser.add_argument("--out", type=Path, help="new campaign output directory")
    parser.add_argument("--bundle", type=Path, help="active Operations/Quartermaster bundle pointer")
    parser.add_argument("--bin-dir", type=Path, help="use built binaries from this directory")
    parser.add_argument("--fixtures", type=Path, default=ROOT / "examples/bar-operations-delivery",
                        help="panel root containing transfer/<case>/scenario.json and its map and catalog")
    parser.add_argument("--analysis-only", action="store_true", help="run the comparison without publishing")
    parser.add_argument("--layers", choices=("both", *LAYERS), default="both",
                        help="train both policy layers or retain the other layer's current actor")
    parser.add_argument("--seed", type=int, default=20261123, help="positive sandbox training seed")
    parser.add_argument("--operations-calibration", type=Path,
                        help="frozen Operations delivery calibration JSON")
    parser.add_argument("--quartermaster-assembly-seconds", type=int,
                        help="calibrated factory-release-to-assembly delay in the Quartermaster sandbox")
    parser.add_argument("--quartermaster-decision-seconds", type=int,
                        help="investment cadence in the Quartermaster sandbox")
    parser.add_argument("--quartermaster-offer-calibration", choices=("native-llt", "native-economy"),
                        help="match native pressure and productive return for turrets or all offers")
    parser.add_argument("--quartermaster-power-buffer-seconds", type=float,
                        help="standard native power forecast window over existing energy commitments")
    parser.add_argument("--quartermaster-constructor-start-seconds", type=int,
                        help="earliest time for a paid constructor order in the Quartermaster sandbox")
    parser.add_argument("--quartermaster-pressure-onsets", type=Path,
                        help="pinned actor-visible pressure times from verified native openings")
    parser.add_argument("--operations-retention", type=Path,
                        help="historical Operations observations for checkpoint selection")
    parser.add_argument("--operations-warm-start", type=Path,
                        help="previously trained Operations actor with the same feature schema")
    parser.add_argument("--quartermaster-retention", type=Path,
                        help="historical Quartermaster observations for checkpoint selection")
    parser.add_argument("--quartermaster-warm-start", type=Path,
                        help="pinned Quartermaster actor that reproduces the native retention observations")
    duration = parser.add_mutually_exclusive_group()
    duration.add_argument("--hours", type=float, help="wall-clock limit, default 1 hour")
    duration.add_argument("--until", help="absolute cutoff as an ISO 8601 date/time with UTC offset")
    args = parser.parse_args(argv)
    if not 1 <= args.seed < 2**64:
        parser.error("--seed must be a positive unsigned 64-bit integer")
    if args.operations_warm_start is not None and (
            args.operations_calibration is None or args.operations_retention is None):
        parser.error("--operations-warm-start requires --operations-calibration and --operations-retention")
    if args.operations_retention is not None and args.operations_calibration is None:
        parser.error("--operations-retention requires --operations-calibration")
    if args.quartermaster_warm_start is not None and args.quartermaster_retention is None:
        parser.error("--quartermaster-warm-start requires --quartermaster-retention")
    if args.quartermaster_assembly_seconds is not None and not 0 <= args.quartermaster_assembly_seconds <= 120:
        parser.error("--quartermaster-assembly-seconds must be between 0 and 120")
    if args.quartermaster_decision_seconds is not None and not 1 <= args.quartermaster_decision_seconds <= 30:
        parser.error("--quartermaster-decision-seconds must be between 1 and 30")
    buffer = args.quartermaster_power_buffer_seconds
    if buffer is not None and (not math.isfinite(buffer) or buffer < 0):
        parser.error("--quartermaster-power-buffer-seconds must be finite and nonnegative")
    constructor = args.quartermaster_constructor_start_seconds
    if constructor is not None and not 0 <= constructor < 300:
        parser.error("--quartermaster-constructor-start-seconds must be between 0 and 299")
    start = time.time()
    if args.until is not None:
        try:
            limit = datetime.fromisoformat(args.until.replace("Z", "+00:00"))
            if limit.tzinfo is None or limit.timestamp() <= start:
                raise ValueError()
            deadline = limit.timestamp()
        except (ValueError, OverflowError):
            parser.error("--until must be a future ISO 8601 time with UTC offset")
    else:
        hours = 1.0 if args.hours is None else args.hours
        if not math.isfinite(hours) or not 0 < hours <= 72:
            parser.error("--hours must be greater than 0 and at most 72")
        deadline = start + hours * 3600
    suffix = datetime.fromtimestamp(start, timezone.utc).strftime("%Y%m%dT%H%M%S%fZ")
    output = (args.out or runs_root(ROOT) / f"hierarchical-{suffix}").resolve()
    bundle = (args.bundle or data_root(ROOT) / "models/hierarchical/active.json").resolve()
    if args.bin_dir:
        args.bin_dir = args.bin_dir.resolve()
    args.fixtures = args.fixtures.resolve()
    try:
        return run_campaign(args, output, bundle, deadline)
    except OSError as error:
        print(error, file=sys.stderr)
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
