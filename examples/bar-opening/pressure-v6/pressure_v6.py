#!/usr/bin/env python3
"""Prospective unescorted constructor construction-risk isolation.

Before any supplemental physics, remove Blue's two scripted escort Pawns and
uniformly disable the forward-escort requirement. All v4/v5 artifacts remain
unchanged. Red's defended nearby economy and delayed Pawns, source units, map,
resources and release rule are preserved. No physical outcome is inferred.
"""
import argparse
import copy
import importlib.util
import json
from pathlib import Path
import shutil
import tempfile

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
SPEC = importlib.util.spec_from_file_location(
    "pressure_v6_source_v5", HERE.parent / "pressure-v5/pressure_v5.py")
v5 = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(v5)
v2 = v5.v2

SEED, HORIZON = v5.SEED, v5.HORIZON
FORWARD, ENEMY_MEX = v5.FORWARD, v5.ENEMY_MEX
ENEMY_FACTORY, ENEMY_START = (2432, 1120), (2560, 1280)
RULE, PROPOSAL = copy.deepcopy(v5.RULE), copy.deepcopy(v5.PROPOSAL)
need, point, distance = v5.need, v5.point, v5.distance
canonical, sha, read = v5.canonical, v5.sha, v5.read
map_config, inventory = v5.map_config, v5.inventory
completion_witness = v5.completion_witness


def opponent_plan(release):
    plan = v5.opponent_plan(release)
    for step in plan:
        if step["definition"] == "armlab" or step["kind"] == "produce":
            step["position"] = point(ENEMY_FACTORY)
    return plan


def builder_plan():
    previous = v5.v2.builder_plan()
    removed = [step for step in previous if step["kind"] == "produce" and step["definition"] == "armpw"]
    need(len(removed) == 2, "base no longer has exactly two scripted Blue escort Pawns")
    return [step for step in previous if step not in removed]


def case_config(release, risk):
    config = v5.case_config(release, risk)
    config["name"] = config["name"].replace("pressure-v5 ", "pressure-v6 ", 1)
    config["starts"][1]["position"] = point(ENEMY_START)
    config["plans"][1] = opponent_plan(release)
    config["plans"][0] = builder_plan()
    config["adaptive_economy"]["safety"]["require_forward_escort"] = False
    return config


def validate(config, *, pressure):
    need(config["starts"][1]["position"] == point(ENEMY_START), "enemy commander start differs")
    need(config["plans"][0] == builder_plan(), "unescorted constructor program differs")
    need(config["adaptive_economy"]["safety"]["require_forward_escort"] is False,
         "v6 deliberately requires unescorted construction in every arm")
    projected = copy.deepcopy(config)
    projected["starts"][1]["position"] = point(v5.ENEMY_START)
    projected["plans"][0] = v5.v2.builder_plan()
    projected["adaptive_economy"]["safety"]["require_forward_escort"] = True
    v5.validate(projected, pressure=pressure)
    release = config["plans"][1][6].get("not_before_tick") if pressure else None
    need(config["plans"][1] == opponent_plan(release), "enemy factory/program differs")


def fixture_delta():
    return {"from_family": "pressure-v5", "to_family": "pressure-v6",
            "side0_removed_scripted_production": {"definition": "armpw", "count": 2},
            "require_forward_escort_before": True, "require_forward_escort_after": False,
            "enemy_commander_start_unchanged": point(ENEMY_START),
            "enemy_factory_unchanged": point(ENEMY_FACTORY),
            "scope": "unescorted constructor construction-risk isolation; guard tactics remain ACH-1164",
            "basis": "before any supplemental physics: remove escort fire as a calibration confound; no outcome-derived tuning",
            "physical_outcomes_observed": False}


def prepare(out):
    out = Path(out).resolve()
    if out.exists():
        raise FileExistsError(out)
    out.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=out.parent, prefix=out.name + ".partial-") as tmp:
        stage = Path(tmp)
        (stage / "inputs").mkdir()
        (stage / "inputs/map.json").write_bytes(canonical(map_config()))
        for name, source in [("catalog.json", v2.CATALOG), ("wind-contract.json", v2.WIND)]:
            shutil.copyfile(source, stage / "inputs" / name)
        calibration = case_config(None, False)
        validate(calibration, pressure=False)
        (stage / "calibration.json").write_bytes(canonical(calibration))
        criteria = {"version": 6, "frozen_before_observation": True, "target": RULE["target"],
                    "pressure_required": ["exact live progressing constructor-built forward frame",
                         "enemy local threat after first progress and before completion",
                         "recorded fire or HP loss on that exact unfinished frame or its builder"],
                    "failed_availability": "not_created, unsuitable for benefit/teaching; no repeat",
                    "benefit": "report both arms, completed/canceled/lost/censored and resource/time evidence; no promotion",
                    "source_geometry_only": "nearby defense and nominal travel are hypotheses, not actual pressure"}
        (stage / "criteria.json").write_bytes(canonical(criteria))
        manifest = {"format": "pressure-v6-registration", "schema_version": 1,
                    "rule": RULE, "proposal": PROPOSAL, "fixture_delta": fixture_delta(),
                    "files": inventory(stage), "source_pins": [
                        {"path": str(path.resolve()), "sha256": sha(path)} for path in
                        [Path(__file__), Path(v5.__file__), Path(v5.v4.__file__), Path(v2.__file__),
                         v2.BASE, v2.MAP, v2.CATALOG, v2.WIND]]}
        (stage / "registration.json").write_bytes(canonical(manifest))
        need(check(stage) == [], "prepared validation failed")
        stage.rename(out)
    return manifest


def check(bundle):
    try:
        out = Path(bundle).resolve()
        manifest = read(out / "registration.json")
        need(manifest["format"] == "pressure-v6-registration"
             and manifest["rule"] == RULE and manifest["proposal"] == PROPOSAL
             and manifest["fixture_delta"] == fixture_delta(), "registration changed")
        for relative, digest in manifest["files"].items():
            path = (out / relative).resolve()
            need(path.is_relative_to(out) and sha(path) == digest, "input changed: " + relative)
        for pin in manifest["source_pins"]:
            need(sha(pin["path"]) == pin["sha256"], "source changed: " + pin["path"])
        need(read(out / "inputs/map.json") == map_config(), "map differs")
        need(read(out / "calibration.json") == case_config(None, False), "calibration differs")
        validate(read(out / "calibration.json"), pressure=False)
        return []
    except (OSError, ValueError, KeyError, TypeError) as error:
        return [str(error)]


def release_from_result(result):
    need(result["name"] == case_config(None, False)["name"], "wrong v6 calibration identity")
    projected = dict(result)
    projected["name"] = v5.case_config(None, False)["name"]
    return v5.release_from_result(projected)


def timing_preflight(result, release, effective_plan):
    """Keep v5's actual effective-bootstrap and completion witnesses unchanged.

    The travel hypothesis starts at the unchanged factory, not the newly offset
    commander. Passing this remains nonphysical experiment admission only.
    """
    need(v5.ENEMY_FACTORY == ENEMY_FACTORY, "inherited timing origin no longer matches factory")
    return v5.timing_preflight(result, release, effective_plan)


def derive(prepared, calibration, out):
    prepared, run, out = map(lambda path: Path(path).resolve(), [prepared, calibration, out])
    need(check(prepared) == [], "registration invalid")
    need((run / "scenario.json").read_bytes() == (prepared / "calibration.json").read_bytes(),
         "wrong consumed scenario")
    manifest = read(run / "manifest.json")
    for name, key in [("map", "map_sha256"), ("catalog", "catalog_sha256"),
                      ("wind-contract", "wind_contract_sha256")]:
        relative = "inputs/" + name + ".json"
        need(sha(run / relative) == sha(prepared / relative) == manifest["effective_plan"]["inputs"][key],
             "consumed input mismatch")
    result = read(run / "result.json")
    release = release_from_result(result)
    feasibility = timing_preflight(result, release, manifest["effective_plan"])
    if out.exists():
        raise FileExistsError(out)
    out.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=out.parent, prefix=out.name + ".partial-") as tmp:
        stage = Path(tmp)
        shutil.copytree(prepared / "inputs", stage / "inputs")
        for risk in [False, True]:
            config = case_config(release, risk)
            validate(config, pressure=True)
            (stage / ("pressure-on.json" if risk else "pressure-off.json")).write_bytes(canonical(config))
        shutil.copyfile(prepared / "criteria.json", stage / "criteria.json")
        derived = {"format": "pressure-v6-derived", "release_tick": release, "rule": RULE,
                   "fixture_delta": fixture_delta(), "calibration_feasibility": feasibility,
                   "registration_sha256": sha(prepared / "registration.json"),
                   "calibration_result_sha256": sha(run / "result.json"),
                   "calibration_manifest_sha256": sha(run / "manifest.json"),
                   "proposal": PROPOSAL, "files": inventory(stage), "status": "FROZEN_UNQUALIFIED"}
        (stage / "derived-manifest.json").write_bytes(canonical(derived))
        need(check(prepared) == [], "registration changed during derivation")
        stage.rename(out)
    return derived


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("operation", choices=["prepare", "check", "derive"])
    parser.add_argument("--out", type=Path)
    parser.add_argument("--prepared", type=Path)
    parser.add_argument("--calibration", type=Path)
    args = parser.parse_args()
    if args.operation == "prepare":
        output = prepare(args.out)
    elif args.operation == "derive":
        output = derive(args.prepared, args.calibration, args.out)
    else:
        output = check(args.prepared)
    print(json.dumps(output, indent=2))
    raise SystemExit(1 if args.operation == "check" and output else 0)
