#!/usr/bin/env python3
"""Final bounded diagnostic with the unchanged V6 physical family.

Only side0 receives the construction-risk economy candidate. Side1 follows its
fixed script. No native execution or training is performed by preparation.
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
    "pressure_v7_source_v6", HERE.parent / "pressure-v6/pressure_v6.py")
v6 = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(v6)
v2 = v6.v2

SEED, HORIZON = v6.SEED, v6.HORIZON
FORWARD, ENEMY_MEX = v6.FORWARD, v6.ENEMY_MEX
ENEMY_FACTORY, ENEMY_START = (2432, 1120), (2560, 1280)
RULE, PROPOSAL = copy.deepcopy(v6.RULE), copy.deepcopy(v6.PROPOSAL)
need, point, distance = v6.need, v6.point, v6.distance
canonical, sha, read = v6.canonical, v6.sha, v6.read
map_config, inventory = v6.map_config, v6.inventory
completion_witness = v6.completion_witness


def opponent_plan(release):
    plan = v6.opponent_plan(release)
    for step in plan:
        if step["definition"] == "armlab" or step["kind"] == "produce":
            step["position"] = point(ENEMY_FACTORY)
    return plan


def builder_plan():
    return v6.builder_plan()


def case_config(release, risk):
    config = v6.case_config(release, risk)
    config["name"] = config["name"].replace("pressure-v6 ", "pressure-v7 scoped-diagnostic ", 1)
    config["adaptive_economy_per_side"] = [config.pop("adaptive_economy"), None]
    return config


def validate(config, *, pressure):
    need("adaptive_economy" not in config, "legacy economy field must be absent")
    scoped = config.get("adaptive_economy_per_side")
    need(isinstance(scoped, list) and len(scoped) == 2 and isinstance(scoped[0], dict)
         and scoped[1] is None, "candidate economy belongs only to side0")
    need(config.get("builder_work") is True and config.get("operations") is True,
         "scoped candidate requires builder work and Operations")
    need(config.get("investment_policy") is None
         and config.get("builder_scheduling", {}).get("incremental_extractors") is None,
         "unsupported scoped investment/incremental combination")
    projected = copy.deepcopy(config)
    projected["adaptive_economy"] = projected.pop("adaptive_economy_per_side")[0]
    v6.validate(projected, pressure=pressure)


def fixture_delta():
    return {"from_family": "pressure-v6", "to_family": "pressure-v7 scoped-diagnostic",
            "only_policy_change": "adaptive_economy_per_side=[exact V6 candidate policy,null]; legacy field absent",
            "side0_candidate": True, "side1_candidate": False,
            "geometry_units_resources_delays_and_rule_unchanged": True,
            "scope": "final bounded construction-risk diagnostic; opponent uses its fixed script",
            "not_tactical_benefit_or_promotion": True, "physical_outcomes_observed": False}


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
        criteria = {"version": 7, "frozen_before_observation": True, "target": RULE["target"],
                    "pressure_required": ["exact live progressing constructor-built forward frame",
                         "enemy local threat after first progress and before completion",
                         "recorded fire or HP loss on that exact unfinished frame or its builder"],
                    "failed_availability": "not_created, unsuitable for benefit/teaching; no repeat",
                    "benefit": "report both arms, completed/canceled/lost/censored and resource/time evidence; no promotion",
                    "source_geometry_only": "nearby defense and nominal travel are hypotheses, not actual pressure"}
        (stage / "criteria.json").write_bytes(canonical(criteria))
        manifest = {"format": "pressure-v7-registration", "schema_version": 1,
                    "rule": RULE, "proposal": PROPOSAL, "fixture_delta": fixture_delta(),
                    "files": inventory(stage), "source_pins": [
                        {"path": str(path.resolve()), "sha256": sha(path)} for path in
                        [Path(__file__), Path(v6.__file__), Path(v6.v5.__file__), Path(v6.v5.v4.__file__), Path(v2.__file__),
                         v2.BASE, v2.MAP, v2.CATALOG, v2.WIND]]}
        (stage / "registration.json").write_bytes(canonical(manifest))
        need(check(stage) == [], "prepared validation failed")
        stage.rename(out)
    return manifest


def check(bundle):
    try:
        out = Path(bundle).resolve()
        manifest = read(out / "registration.json")
        need(manifest["format"] == "pressure-v7-registration"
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
    need(result["name"] == case_config(None, False)["name"], "wrong scoped diagnostic calibration identity")
    projected = dict(result)
    projected["name"] = v6.case_config(None, False)["name"]
    return v6.release_from_result(projected)


def timing_preflight(result, release, effective_plan):
    """Keep v6's actual effective-bootstrap and completion witnesses unchanged.

    The travel hypothesis starts at the unchanged factory, not the newly offset
    commander. Passing this remains nonphysical experiment admission only.
    """
    need(v6.ENEMY_FACTORY == ENEMY_FACTORY, "inherited timing origin no longer matches factory")
    return v6.timing_preflight(result, release, effective_plan)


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
        derived = {"format": "pressure-v7-derived", "release_tick": release, "rule": RULE,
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
