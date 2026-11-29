"""Reserve fresh Squad panels and publish qualifying native checkpoints."""

from __future__ import annotations

import argparse
import hashlib
import json
from math import dist
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import time

if __package__:
    from .ach_data_paths import data_root, runs_root
    from .ach_hierarchical_grounding import read, sha256
    from .overnight_fixed_training import persist
    from .prepare_squad_grounding_panel import map_geometry_sha256
    from .resilient_training_process import OwnedProcess
    from .resilient_training_state import OutputLock
else:
    from ach_data_paths import data_root, runs_root
    from ach_hierarchical_grounding import read, sha256
    from overnight_fixed_training import persist
    from prepare_squad_grounding_panel import map_geometry_sha256
    from resilient_training_process import OwnedProcess
    from resilient_training_state import OutputLock


ROOT = Path(__file__).resolve().parents[1]
MIN_DISK_BYTES = 40 * 1024 ** 3
COMPOSED_FIT_SCHEMA = "ach-squad-composed-fit-v1"
OPENING_ACTOR_SCHEMA = "ach-squad-policy-v3"
POST_CONTACT_ACTOR_SCHEMA = "ach-squad-policy-v5"
SCOPED_ACTOR_SCHEMAS = {OPENING_ACTOR_SCHEMA, "ach-squad-policy-v4", POST_CONTACT_ACTOR_SCHEMA}
ROLE_ACTOR_SCHEMAS = {"ach-squad-policy-v2", *SCOPED_ACTOR_SCHEMAS}


def verify_panel(manifest, panel, parent):
    root = manifest.parent.resolve()
    if ((root / panel["platoon_actor"]).resolve() != parent
            or sha256(parent) != panel["platoon_actor_sha256"]):
        raise ValueError("Squad panel requires the declared parent checkpoint")
    if (panel["schema"] != "ach-squad-grounding-panel-v1"
            or {case["mission"] for case in panel["cases"]} != {"raid", "defend", "hold", "delay"}):
        raise ValueError("Squad panel must declare all four missions")
    for case in panel["cases"]:
        for name in ("scenario", "map", "catalog"):
            relative = Path(case[name])
            asset = (root / relative).resolve(strict=True)
            if relative.is_absolute() or not asset.is_relative_to(root) or sha256(asset) != case[f"{name}_sha256"]:
                raise ValueError(f"Squad panel changed or escapes the package: {relative}")
            if name == "map" and map_geometry_sha256(read(asset)) != case["map_geometry_sha256"]:
                raise ValueError(f"Squad panel geometry digest changed: {relative}")


def reserve_panel(ledger, manifest, panel, output):
    """Charge every declared map and seed before first native exposure."""
    snapshot = manifest.read_bytes()
    if json.loads(snapshot) != panel:
        raise ValueError("panel manifest changed after reading")
    maps = {case["map_sha256"] for case in panel["cases"]}
    geometries = {case["map_geometry_sha256"] for case in panel["cases"]}
    seeds = {seed for case in panel["cases"] for seed in case["seeds"]}
    with OutputLock(ledger.with_suffix(".lock")):
        if sha256(ledger) != panel["exposure_ledger_sha256"]:
            raise ValueError("exposure ledger changed after authoring")
        previous = read(ledger)
        if any(maps.intersection(row["maps"]) or seeds.intersection(row["seeds"])
               or geometries.intersection(row.get("geometries", [])) for row in previous):
            raise ValueError("Squad panel uses previously exposed geometry or seeds")
        reservation = {
            "campaign": str(output.resolve()),
            "panel_sha256": hashlib.sha256(snapshot).hexdigest(),
            "maps": sorted(maps),
            "geometries": sorted(geometries),
            "seeds": sorted(seeds),
        }
        persist(ledger, [*previous, reservation])
    return reservation


def improves_without_regressions(pairs):
    return (bool(pairs)
            and not any((base["success"] and not learned["success"])
                        or (base["actor_completed"] and not learned["actor_completed"])
                        for base, learned in pairs)
            and sum(learned["losses"] - base["losses"] for base, learned in pairs) <= 0
            and sum(learned["reward"] - base["reward"] for base, learned in pairs) > 1e-6 * len(pairs))


def verify_role_assessment(training):
    message = "role-aware Squad qualification requires both parent assessments to pass"
    parents = []
    for name in ("assessment", "scripted_assessment"):
        assessment = training.get(name) or {}
        cases = assessment.get("cases", [])
        if assessment.get("passed") is not True or not cases:
            raise ValueError(message)
        keys = {(row["scenario"], row["seed"]) for row in cases}
        if len(keys) != len(cases):
            raise ValueError(message)
        parents.append(keys)
        pairs = [(row["identity"], row["learned"]) for row in cases]
        if not improves_without_regressions(pairs):
            raise ValueError(message)
    if parents[0] != parents[1]:
        raise ValueError(message)


def verify_role_fit(training, actor_sha256):
    bank = training.get("projection_bank_sha256")
    if (training.get("assessed_actor_sha256") != actor_sha256 or not bank
            or any((training.get(name) or {}).get("parent") != parent
                   or (training.get(name) or {}).get("bank_sha256") != bank
                   for name, parent in (("assessment", "frozen"), ("scripted_assessment", "scripted")))):
        raise ValueError("role-aware Squad fit lacks matching actor and parent provenance")
    verify_role_assessment(training)
    reference = training.get("initial_development_cases", [])
    updates = [row["development_cases"] for row in training.get("updates", [])
               if row["update"] == training.get("selected_update")]
    split = training.get("development_scripted_start")
    message = "role-aware Squad fit did not clear both parents' selected development checks"
    if type(split) is not int or split <= 0 or len(updates) != 1 or len(reference) != 2 * split:
        raise ValueError(message)
    frozen = {(name, seed) for name, seed, _ in reference[:split]}
    scripted = {(name, seed) for name, seed, _ in reference[split:]}
    if len(frozen) != split or scripted != {(f"{name}-scripted-platoon", seed) for name, seed in frozen}:
        raise ValueError(message)
    chosen = updates[0]
    if len(chosen) != len(reference) or any(a[:2] != b[:2] for a, b in zip(reference, chosen)):
        raise ValueError(message)
    pairs = [(a[2], b[2]) for a, b in zip(reference, chosen)]
    if not improves_without_regressions(pairs[:split]) or not improves_without_regressions(pairs[split:]):
        raise ValueError(message)


def verify_role_qualification_fit(training, actor_sha256, actor_schema="ach-squad-policy-v2"):
    if training.get("schema") != COMPOSED_FIT_SCHEMA:
        if actor_schema in SCOPED_ACTOR_SCHEMAS:
            raise ValueError("scoped Squad actor requires a composed fit")
        verify_role_fit(training, actor_sha256)
        return
    assessment_bank = training.get("projection_bank_sha256")
    development_bank = training.get("development_bank_sha256")
    if (training.get("assessed_actor_sha256") != actor_sha256 or not assessment_bank
            or not development_bank or development_bank == assessment_bank):
        raise ValueError("composed Squad fit lacks matching actor and bank provenance")
    splits = [("development", development_bank, 48), ("assessment", assessment_bank, 24)]
    post_contact = actor_schema == POST_CONTACT_ACTOR_SCHEMA
    if post_contact:
        transfer_bank = training.get("transfer_bank_sha256")
        if not transfer_bank or transfer_bank in (development_bank, assessment_bank):
            raise ValueError("post-contact Squad qualification requires disjoint seed-transfer evidence")
        splits.append(("transfer", transfer_bank, 16))
    scenarios, seeds = set(), set()
    for split, bank, count in splits:
        reports = training.get(split) or {}
        for parent in ("frozen", "scripted"):
            arm = reports.get(parent) or {}
            if arm.get("parent") != parent or arm.get("bank_sha256") != bank:
                raise ValueError("composed Squad fit lacks matching actor and bank provenance")
            if len(arm.get("cases", [])) != count:
                raise ValueError(f"composed Squad {split} requires {count} matched cases per parent")
        verify_role_assessment(dict(assessment=reports["frozen"], scripted_assessment=reports["scripted"]))
        if post_contact and split != "assessment":
            frozen, scripted = (sum(row["learned"]["reward"] - row["identity"]["reward"]
                                    for row in reports[parent]["cases"]) / count
                                for parent in ("frozen", "scripted"))
            if min(frozen, scripted) < 0.02 - 1e-6 or frozen - scripted < -1e-6:
                raise ValueError(f"post-contact Squad {split} requires meaningful gain and interaction")
        cases = reports["frozen"]["cases"]
        split_scenarios = {row["scenario"] for row in cases}
        split_seeds = {row["seed"] for row in cases}
        if len(split_seeds) != count or scenarios & split_scenarios or seeds & split_seeds:
            raise ValueError("composed Squad splits require different scenarios and seeds")
        scenarios.update(split_scenarios)
        seeds.update(split_seeds)
    if post_contact:
        verify_post_contact_banks(training, splits)


def verify_post_contact_banks(training, splits):
    """Bind retrospective scores to replicated, physically distinct native cases."""
    paths = training.get("bank_paths", {})
    geometries = set()
    has_close = has_other = False
    for split, digest, _ in splits:
        if split not in paths:
            raise ValueError("post-contact Squad fit requires pinned native bank paths")
        bank = Path(paths[split]).resolve()
        if not bank.is_file() or sha256(bank) != digest:
            raise ValueError(f"post-contact Squad {split} bank changed")
        expected = {(row["scenario"], row["seed"]) for row in training[split]["frozen"]["cases"]}
        actual = set()
        for case in read(bank)["cases"]:
            if case["split"] != "assessment":
                continue
            scenario = bank.parent / case["path"]
            cfg = read(scenario)
            terrain = scenario.parent / cfg["map_path"]
            catalog = scenario.parent / cfg["catalog_path"]
            if any(sha256(path) != case[key] for path, key in (
                    (scenario, "sha256"), (terrain, "map_sha256"), (catalog, "catalog_sha256"))):
                raise ValueError(f"post-contact Squad {split} fixture changed")
            geometry = map_geometry_sha256(read(terrain))
            if geometry in geometries or len(set(case["seeds"])) != 2:
                raise ValueError("post-contact Squad banks require disjoint geometry and replicated seeds")
            geometries.add(geometry)
            actual.update((f'{cfg["name"]}-full-duration', seed) for seed in case["seeds"])
            if split == "transfer":
                units = read(catalog)["unit_catalog"]
                sides = ([], [])
                for spawn in cfg["spawns"]:
                    unit = units[spawn["definition"]]
                    if unit["is_mobile"] and not unit["is_builder"] and unit["simulation"]["weapons"]:
                        p = spawn["position"]
                        sides[spawn["side"]].append((p["x"], p["z"]))
                close = all(len(side) == 4 for side in sides) and min(
                    dist(a, b) for a in sides[0] for b in sides[1]) <= 200.
                has_close |= close
                has_other |= not close
        if actual != expected:
            raise ValueError(f"post-contact Squad {split} scores do not match the pinned scenarios and seeds")
    if not has_close or not has_other:
        raise ValueError("post-contact Squad transfer requires close-contact 4v4 and other layouts")


def publish_first(pointer, manifest, reservation, actor, parent, fit, report_path, binary_sha256):
    report = read(report_path)
    model_bytes = actor.read_bytes()
    model_sha256 = hashlib.sha256(model_bytes).hexdigest()
    parent_sha256 = sha256(parent)
    panel_sha256 = sha256(manifest)
    grounding = report["grounding"]
    if (report["panel_sha256"] != panel_sha256
            or reservation["panel_sha256"] != panel_sha256
            or report["squad_sha256"] != model_sha256
            or report["platoon_sha256"] != parent_sha256
            or grounding["schema"] != "ach-squad-native-grounding-v1"
            or grounding["passed"] is not True):
        raise ValueError("Squad publication requires matching passing native evidence")
    schema = json.loads(model_bytes)["feature_schema"]
    if schema in ROLE_ACTOR_SCHEMAS:
        training = read(fit)
        panel = read(manifest)
        if training.get("frozen_platoon_sha256") != parent_sha256:
            raise ValueError("role-aware Squad fit used a different frozen Platoon")
        if training.get("interval") != panel["squad_selection_interval"]:
            raise ValueError("role-aware Squad fit used a different selection interval")
        if len(panel["cases"]) != 4 or len(grounding["cases"]) != 8:
            raise ValueError("role-aware Squad publication requires exactly 32 games")
        verify_role_qualification_fit(training, model_sha256, schema)
    elif schema != "ach-squad-policy-v1":
        raise ValueError("unsupported Squad actor schema")
    with OutputLock(pointer.with_suffix(".publication.lock")):
        if pointer.exists():
            raise ValueError("a Squad checkpoint was published during qualification")
        artifact = pointer.parent / "squad" / f"{model_sha256}.json"
        artifact.parent.mkdir(exist_ok=True)
        if not artifact.exists():
            candidate = None
            try:
                with tempfile.NamedTemporaryFile(dir=artifact.parent, delete=False) as temporary:
                    candidate = Path(temporary.name)
                    temporary.write(model_bytes)
                    temporary.flush()
                    os.fsync(temporary.fileno())
                os.replace(candidate, artifact)
            finally:
                if candidate is not None:
                    candidate.unlink(missing_ok=True)
        if sha256(artifact) != model_sha256:
            raise ValueError("published Squad actor bytes differ from the evaluated actor")
        persist(pointer, {
            "schema": "ach-squad-active-v1",
            "actor": str(artifact.relative_to(pointer.parent)), "actor_sha256": model_sha256,
            "platoon_checkpoint": str(parent), "platoon_sha256": parent_sha256,
            "panel": str(manifest), "panel_sha256": panel_sha256,
            "training": str(fit), "training_sha256": sha256(fit),
            "grounding": str(report_path), "grounding_sha256": sha256(report_path),
            "grounding_binary_sha256": binary_sha256,
        })


def qualify(args):
    data = data_root(ROOT)
    reserve = lambda: shutil.disk_usage(data).free
    before = reserve()
    if before < MIN_DISK_BYTES:
        raise ValueError("insufficient ACH disk reserve for Squad qualification")
    models = data / "models/hierarchical"
    pointer = models / "squad-active.json"
    if pointer.exists():
        raise ValueError("a Squad checkpoint is already active")
    panel = read(args.manifest)
    fit = args.fit / "training.json"
    training = read(fit)
    actor = args.fit / "best-policy.json"
    parent = args.platoon
    verify_panel(args.manifest, panel, parent)
    pins = {path: sha256(path) for path in (args.binary, args.manifest, parent, fit, actor)}
    schema = read(actor)["feature_schema"]
    fitted = (training["schema"] == "ach-squad-ppo-v1" and training["selected_update"] > 0
              or training["schema"] == COMPOSED_FIT_SCHEMA and schema in ROLE_ACTOR_SCHEMAS)
    if (not fitted
            or training["frozen_platoon_sha256"] != pins[parent]
            or training["interval"] != panel["squad_selection_interval"]):
        raise ValueError("Squad fit did not select a learned update under the frozen Platoon")
    if schema in ROLE_ACTOR_SCHEMAS:
        if len(panel["cases"]) != 4:
            raise ValueError("role-aware Squad qualification requires exactly 32 games")
        verify_role_qualification_fit(training, pins[actor], schema)
    elif schema != "ach-squad-policy-v1":
        raise ValueError("unsupported Squad actor schema")
    out = args.out.resolve()
    if not out.is_relative_to(runs_root(ROOT).resolve()):
        raise ValueError("Squad qualification outputs must be under the ACH runs directory")
    out.mkdir()
    report = out / "grounding.json"
    deadline = time.time() + args.seconds
    temp = out / "tmp"
    temp.mkdir()
    env = dict(os.environ, TEMP=str(temp), TMP=str(temp), TEMPDIR=str(temp))
    preflight = subprocess.run([str(item) for item in (
        args.binary, "preflight-ground-panel", parent, args.manifest,
    )], cwd=ROOT, env=env, capture_output=True, text=True, timeout=min(30, args.seconds))
    persist(out / "preflight.json", {"returncode": preflight.returncode,
                                     "stdout": preflight.stdout, "stderr": preflight.stderr})
    if preflight.returncode:
        raise ValueError(preflight.stderr.strip() or "native Squad panel preflight failed")
    if time.time() >= deadline or reserve() < MIN_DISK_BYTES:
        raise ValueError("Squad preflight used the available time or disk reserve")
    if any(sha256(path) != pin for path, pin in pins.items()):
        raise ValueError("Squad qualification inputs changed during preflight")
    persist(out / "reservation.json", reserve_panel(
        models / "active.grounding-panels.json", args.manifest, panel, out,
    ))
    command = [str(p) for p in (args.binary, "ground-panel", parent, actor, args.manifest, report)]
    process = OwnedProcess(command, ROOT, out / "native-process", env, deadline=deadline)
    cutoff = None
    code = None
    try:
        while (code := process.poll()) is None:
            if time.time() >= deadline or reserve() < MIN_DISK_BYTES:
                cutoff = "time or disk reserve"
                break
            time.sleep(2)
    finally:
        process.stop()
        if not any(temp.iterdir()):
            temp.rmdir()
        persist(out / "receipt.json", {
            "returncode": code, "cutoff": cutoff, "before": before, "after": reserve(),
            "input_sha256": {str(path): pin for path, pin in pins.items()},
            "result_sha256": sha256(report) if report.is_file() else None,
        })
    if cutoff or code:
        return 124 if cutoff else code
    if any(sha256(path) != pin for path, pin in pins.items()):
        raise ValueError("Squad qualification inputs changed during native execution")
    publish_first(pointer, args.manifest, read(out / "reservation.json"), actor, parent, fit,
                  report, pins[args.binary])
    return 0


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("binary", "platoon", "fit", "manifest", "out"):
        parser.add_argument(f"--{name}", type=Path, required=True)
    parser.add_argument("--seconds", type=int, default=1800)
    args = parser.parse_args(argv)
    if args.seconds < 1:
        parser.error("--seconds must be positive")
    for name in ("binary", "platoon", "fit", "manifest", "out"):
        setattr(args, name, getattr(args, name).resolve())
    try:
        return qualify(args)
    except (OSError, KeyError, ValueError, subprocess.TimeoutExpired) as error:
        print(error, file=sys.stderr)
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
