#!/usr/bin/env python3
"""Offline pressure-v3 preregistration and calibration derivation. Never launches a subprocess or World.

prepare --out NEW freezes the rule/criteria/calibration/input closure BEFORE calibration.
derive --prepared DIR --calibration RUN --out NEW freezes all four pressure cases from that one calibration.
check --bundle DIR verifies immutable bytes/relations. check-preview reads a root-produced pure preview; it runs nothing.
No pressure outcome is accepted as an input. Failed calibration/pressure calls are never retuned or retried here.
"""
import argparse
import copy
import hashlib
import importlib.util
import json
import math
import os
from pathlib import Path
import shutil
import tempfile

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
V2_PATH = HERE.parent / "pressure-v2/pressure_v2.py"
_spec = importlib.util.spec_from_file_location("pressure_v3_source_v2", V2_PATH)
v2 = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(v2)
SEED, REPEAT_SEED, HORIZON = 1200, 1201, 6000
STEP_KEYS = {"after", "deadline_ticks", "definition", "facing", "kind", "position", "producer_definition"}
RULE = {"format": "pressure-v3-release-rule", "schema_version": 1, "offset_ticks": 90,
        "formula": "first_actual_forward_Progress_gt_zero_tick + 90",
        "source": "calibration.result.construction_trace.events only",
        "side": 0, "definition": "armmex", "builder_definition": "armck",
        "position": {"x": 1920, "z": 768},
        "calibration_acceptance": ["exact preregistered scenario/consumed config and map/catalog/wind bytes",
            "registered name/seed/full horizon, zero rejected actions and zero recorded combat damage",
            "complete untruncated passive trace, exactly one forward extractor built by armck",
            "matched actual placed project/frame followed by finite Progress>0"],
        "release_applies_to": "side1 first armflea Produce after factory and both mandatory later power builds",
        "travel_calibration": "none; no travel estimate or pressure outcome enters derivation",
        "failure": "missing/invalid/truncated/failed calibration refuses; no retry or substitute source"}
PROPOSAL = {"native_calls": 5, "captures": 3, "max_ticks_per_call": HORIZON,
            "max_parallel": 1, "retries": 0, "optimizer_calls": 0,
            "stages": ["one no-opponent-production calibration", "one captured risk-off/on pair",
                       "one compact repeat risk-off/on pair at fixed second seed, only if both first-pair pressure conditions exist"],
            "authority": "proposal only; root registers a new finite contract before any call"}
CASES = [("pressure-off", False, SEED, True), ("pressure-on", True, SEED, True),
         ("pressure-off-repeat", False, REPEAT_SEED, False), ("pressure-on-repeat", True, REPEAT_SEED, False)]


class Refused(ValueError):
    pass


def need(ok, message):
    if not ok:
        raise Refused(message)


def canonical(value):
    return (json.dumps(value, sort_keys=True, indent=2, allow_nan=False) + "\n").encode("utf-8")


def digest(data):
    return hashlib.sha256(data).hexdigest()


def sha(path):
    return digest(Path(path).read_bytes())


def _unique(pairs):
    result = {}
    for key, value in pairs:
        need(key not in result, "duplicate JSON key: " + key)
        result[key] = value
    return result


def load(path):
    return decode(Path(path).read_bytes())


def decode(data):
    return json.loads(data.decode("utf-8-sig"), object_pairs_hook=_unique,
                      parse_constant=lambda token: (_ for _ in ()).throw(Refused("nonfinite JSON: " + token)))


def integer(value, low=0, high=2**64 - 1):
    return type(value) is int and low <= value <= high


def number(value):
    return type(value) in (int, float) and math.isfinite(value)


def _identity(path):
    text = str(path)
    if text.startswith("\\\\?\\"):
        text = text[4:]
    return os.path.normcase(str(Path(text).resolve()))


def source_pins():
    paths = [Path(__file__), V2_PATH, v2.BASE, v2.MAP, v2.CATALOG, v2.WIND]
    return [{"path": str(path.resolve()), "sha256": sha(path)} for path in paths]


def _sources_unchanged(pins):
    need(all(Path(pin["path"]).is_file() and sha(pin["path"]) == pin["sha256"] for pin in pins),
         "preregistered source/generator/input changed; a new registration is required")


def opponent_plan(pressure, release=None):
    # The two mandatory later power builds follow the factory and PRECEDE production.
    plan = v2.opponent_plan(False)
    if pressure:
        first = v2.step([3, 5], "armflea", "produce", "armlab", 2968, 3352, "west")
        first["not_before_tick"] = release
        plan += [first, v2.step([6], "armpw", "produce", "armlab", 2976, 3360, "west"),
                 v2.step([7], "armpw", "produce", "armlab", 2976, 3360, "west")]
    return plan


def _from_calibration(calibration, *, pressure, risk, seed, capture, release=None, name=None):
    config = copy.deepcopy(calibration)
    config.update(name=name or "ACH-1200 pressure-v3 " + ("pressure-on" if risk else "pressure-off"),
                  seed=seed, capture_replay=capture, full_rate_replay=capture, capture_construction_trace=True)
    config["plans"][1] = opponent_plan(pressure, release)
    if risk:
        config["adaptive_economy"]["risk_priced_continuation"] = True
    else:
        config["adaptive_economy"].pop("risk_priced_continuation", None)
    return config


def case_config(*, pressure, risk, seed, capture, release=None):
    row = dict(pressure=False, risk=True, seed=SEED, capture=True, id="calibration")
    base = v2.build_case(v2.load(v2.BASE), row)
    base.update(catalog_path="inputs/catalog.json", map_path="inputs/map.json", max_ticks=HORIZON)
    base["adaptive_energy"]["wind_contract_path"] = "inputs/wind-contract.json"
    config = _from_calibration(base, pressure=pressure, risk=risk, seed=seed, capture=capture, release=release,
                               name="ACH-1200 pressure-v3 calibration" if not pressure else None)
    return config


def validate_plan(plan, catalog, horizon, *, parsed=False):
    need(isinstance(plan, list) and plan, "plan must be nonempty")
    for index, step in enumerate(plan):
        optional = {"not_before_tick"} | ({"require_previous_productive", "siting"} if parsed else set())
        need(isinstance(step, dict) and STEP_KEYS <= set(step) and not set(step) - STEP_KEYS - optional,
             "unknown/missing opening step fields")
        need(isinstance(step["after"], list) and all(integer(i, 0, index - 1) for i in step["after"]), "nonbackward dependency")
        need(integer(step["deadline_ticks"], 1, 9000), "invalid relative deadline")
        need(step["kind"] in ("build", "produce") and step["facing"] in ("east", "west", "north", "south"), "invalid kind/facing")
        need(isinstance(step["position"], dict) and set(step["position"]) == {"x", "z"}
             and all(number(n) and 0 <= n <= 4096 for n in step["position"].values()), "invalid step position")
        need(step["producer_definition"] in catalog and step["definition"] in catalog[step["producer_definition"]]["build_options"],
             "producer cannot build definition")
        if "not_before_tick" in step:
            need(integer(step["not_before_tick"], 1, horizon - 1), "invalid optional absolute release gate")
        if parsed:
            need(type(step.get("require_previous_productive", False)) is bool and step.get("siting") in (None, "coverage", "approach"),
                 "invalid parsed step metadata")


def validate_config(config, *, pressure):
    catalog = v2.catalog()
    need(config.get("schema_version") == 1 and config.get("max_ticks") == HORIZON, "wrong config schema/horizon")
    need(type(config.get("capture_replay")) is bool and config.get("full_rate_replay") == config["capture_replay"]
         and config.get("capture_construction_trace") is True, "capture capabilities must be explicit and consistent")
    need(config.get("plans", [None]) and len(config["plans"]) == 2, "need both sides")
    need(config["plans"][0] == v2.builder_plan(), "builder side must retain exact v2 source plan")
    for plan in config["plans"]:
        validate_plan(plan, catalog, HORIZON)
        need(plan[0]["definition"] == "armmex" and sum(s["definition"] == "armmex" for s in plan) == 1,
             "only the scripted home extractor is permitted")
        need(not any(s["definition"] in v2.DEFENSES for s in plan), "scripted defense is forbidden")
    opponent = config["plans"][1]
    need(opponent[:6] == v2.opponent_plan(False), "mandatory post-factory power/economy changed")
    expected = ["armflea", "armpw", "armpw"] if pressure else []
    need([s["definition"] for s in opponent if s["kind"] == "produce"] == expected, "wrong opponent production census")
    gates = [(side, i) for side, plan in enumerate(config["plans"]) for i, s in enumerate(plan) if "not_before_tick" in s]
    need(gates == ([(1, 6)] if pressure else []), "only designated harasser production may carry a release gate")
    if pressure:
        need(opponent[6]["after"] == [3, 5] and opponent[7]["after"] == [6] and opponent[8]["after"] == [7],
             "harasser must follow factory and both later power builds")
    need(config["investment_limit"]["metal"] == v2.INVESTMENT_METAL, "continued-production bound changed")
    need(config["adaptive_economy"]["max_expansions"] == 1 and config["adaptive_economy"]["max_defenses"] == 0
         and config["adaptive_economy"]["max_power_topups"] == 0, "wrong adaptive construction bounds")


def criteria_templates():
    return {name: {"schema_version": 1, "id": "pressure-v3-" + name, "arm": "risk_on" if risk else "risk_off",
                   "pressured_side": 0, "horizon_ticks": HORIZON, "expected_name": "ACH-1200 pressure-v3 " + name,
                   "expected_seed": seed, "target": {"definition": "armmex", "builder_definition": "armck"},
                   "envelope_margin": 32, "max_frame_gap_ticks": 1, "require_hit_evidence": "hit",
                   "required_threat_identity": "any", "expected_outcome": "any_terminal",
                   "min_builder_health_fraction": 0.5, "require_replay": capture}
            for name, risk, seed, capture in CASES}


def _seal(body):
    return dict(body, integrity_sha256=digest(canonical(body)))


def _check_seal(body):
    need(isinstance(body, dict) and body.get("integrity_sha256") == digest(canonical({k: v for k, v in body.items() if k != "integrity_sha256"})),
         "bundle manifest integrity mismatch")


def _inventory(directory):
    return {p.relative_to(directory).as_posix(): sha(p) for p in sorted(directory.rglob("*")) if p.is_file()}


def _atomic(out, write):
    out = Path(out).resolve()
    if out.exists():
        raise FileExistsError(out)
    out.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix=out.name + ".partial-", dir=out.parent) as temp:
        stage = Path(temp)
        result = write(stage)
        need(not check(stage), "staged output failed immutable validation")
        if out.exists():
            raise FileExistsError(out)
        stage.rename(out)
        return result


def prepare(out):
    pins = source_pins()
    calibration = case_config(pressure=False, risk=True, seed=SEED, capture=True)
    validate_config(calibration, pressure=False)
    need(not v2.map_checks(load(v2.MAP), calibration), "source map must expose only the unshared forward node")
    def write(stage):
        (stage / "inputs").mkdir()
        for name, source in (("map.json", v2.MAP), ("catalog.json", v2.CATALOG), ("wind-contract.json", v2.WIND)):
            (stage / "inputs" / name).write_bytes(Path(source).read_bytes())
        (stage / "calibration.json").write_bytes(canonical(calibration))
        (stage / "criteria.json").write_bytes(canonical(criteria_templates()))
        body = {"format": "pressure-v3-registration", "schema_version": 1, "status": "unqualified-preregistration",
                "rule": RULE, "proposal": PROPOSAL, "seeds": [SEED, REPEAT_SEED], "sources": pins,
                "files": _inventory(stage), "not_claimed": "no preview/native qualification, calibration or pressure outcome exists"}
        registration = _seal(body)
        _sources_unchanged(pins)
        (stage / "registration.json").write_bytes(canonical(registration))
        return registration
    return _atomic(out, write)


def _normalize_config(config, parent):
    value = copy.deepcopy(config)
    for key in ("catalog_path", "map_path"):
        value[key] = _identity(Path(parent) / value[key])
    value["adaptive_energy"]["wind_contract_path"] = _identity(Path(parent) / value["adaptive_energy"]["wind_contract_path"])
    value.setdefault("investment_policy", None)
    value["adaptive_economy"].setdefault("observed_expansion_sites", False)
    value["adaptive_economy"].setdefault("risk_priced_continuation", False)
    value["builder_scheduling"].setdefault("reserve_ready_steps", False)
    value["builder_scheduling"].setdefault("incremental_extractors", None)
    for plan in value["plans"]:
        for step in plan:
            step.setdefault("require_previous_productive", False)
            step.setdefault("siting", None)
            step.setdefault("not_before_tick", None)
    return value


def _calibration(prepared, run, expected_source_dir=None):
    config = load(prepared / "calibration.json")
    paths = ["scenario.json", "manifest.json", "result.json", "inputs/map.json", "inputs/catalog.json", "inputs/wind-contract.json"]
    data = {name: (run / name).read_bytes() for name in paths}
    need(data["scenario.json"] == (prepared / "calibration.json").read_bytes(), "calibration scenario is not the preregistered bytes")
    for name in paths[3:]:
        need(data[name] == (prepared / name).read_bytes(), "calibration retained input changed: " + name)
    result, manifest = decode(data["result.json"]), decode(data["manifest.json"])
    expected_source_dir = expected_source_dir or prepared
    need(_normalize_config(manifest["resolved_config"], expected_source_dir) == _normalize_config(config, expected_source_dir), "calibration consumed config differs")
    inputs = manifest["effective_plan"]["inputs"]
    for key, name in (("map_sha256", "map"), ("catalog_sha256", "catalog"), ("wind_contract_sha256", "wind-contract")):
        need(inputs.get(key) == digest(data["inputs/" + name + ".json"]), "calibration consumed input receipt differs: " + key)
    need(integer(result.get("schema_version"), 1, 1) and result.get("name") == config["name"] and result.get("seed") == SEED
         and result.get("ticks") == HORIZON and type(result.get("rejected_actions")) is int and result["rejected_actions"] == 0,
         "calibration failed or result identity/horizon differs")
    need(integer(result.get("referee", {}).get("damage_events"), 0, 0), "calibration had combat damage; it is not an unpressured calibration")
    trace = result.get("construction_trace")
    need(isinstance(trace, dict) and set(trace) == {"events", "damage", "truncated"}
         and trace["truncated"] is False and isinstance(trace["events"], list) and trace["damage"] == []
         and len(trace["events"]) <= 250000, "calibration requires complete passive construction evidence")
    sides = result.get("sides")
    need(isinstance(sides, list) and len(sides) == 2 and {s.get("side") for s in sides} == {0, 1}, "invalid calibration side identity")
    side = next(s for s in sides if s["side"] == 0)
    jobs = [j for j in side["jobs"] if j.get("definition") == "armmex" and j.get("requested_position") == RULE["position"]]
    need(len(jobs) == 1, "calibration did not create exactly one actual forward extractor")
    job = jobs[0]
    need(all(integer(job.get(k), 1) for k in ("job", "project", "frame", "builder")), "calibration forward identities are missing")
    own = {u["unit"]: u["definition"] for u in side.get("units", [])}
    need(own.get(job["builder"]) == "armck", "calibration forward builder is not the declared constructor")
    placed, progress, last_tick = [], [], {}
    for index, wrapper in enumerate(trace["events"]):
        need(isinstance(wrapper, dict) and set(wrapper) == {"side", "event"} and integer(wrapper["side"], 0, 1), "bad calibration event wrapper")
        event = wrapper["event"]
        need(isinstance(event, dict) and set(event) == {"job", "tick", "kind"}
             and integer(event["job"], 1) and integer(event["tick"], 0, HORIZON), "bad calibration event")
        scope = (wrapper["side"], event["job"])
        need(event["tick"] >= last_tick.get(scope, 0), "calibration event ticks regress for a job")
        last_tick[scope] = event["tick"]
        kind = event["kind"]
        need(isinstance(kind, str) and kind in ("dispatched", "accepted", "rejected", "unresolved")
             or isinstance(kind, dict) and len(kind) == 1 and next(iter(kind)) in
             ("ordered", "placed", "progress", "completed", "activated", "income", "canceled", "lost"),
             "unsupported calibration event kind")
        if wrapper["side"] != 0 or event["job"] != job["job"]:
            continue
        if isinstance(kind, dict) and "placed" in kind:
            body = kind["placed"]
            need(body.get("project") == job["project"] and body.get("frame") == job["frame"], "calibration placement identity differs")
            placed.append(event["tick"])
        if isinstance(kind, dict) and "progress" in kind:
            body = kind["progress"]
            need(set(body) == {"project", "progress", "spent"} and body.get("project") == job["project"]
                 and number(body.get("progress")) and 0 <= body["progress"] <= 1
                 and isinstance(body["spent"], dict) and set(body["spent"]) == {"metal", "energy"}
                 and all(number(x) and x >= 0 for x in body["spent"].values()),
                 "calibration progress identity/value differs")
            if body["progress"] > 0:
                progress.append((event["tick"], index))
    need(len(placed) == 1 and progress, "calibration failed: no actual placed forward Progress>0")
    first, index = min(progress)
    need(first >= placed[0] and first + 90 < HORIZON, "calibration progress/release is outside the registered window")
    return config, first, index, data


def derive(prepared, calibration, out):
    prepared, run = Path(prepared).resolve(), Path(calibration).resolve()
    need(not check(prepared), "prepared registration changed or is invalid")
    registration_bytes = (prepared / "registration.json").read_bytes()
    registration = load(prepared / "registration.json")
    need(registration["rule"] == RULE, "release rule differs from the preregistered constant")
    config, first, index, evidence = _calibration(prepared, run)
    release = first + RULE["offset_ticks"]
    def write(stage):
        shutil.copytree(prepared / "inputs", stage / "inputs")
        for name in ("registration.json", "calibration.json", "criteria.json"):
            (stage / name).write_bytes((prepared / name).read_bytes())
        rows = []
        for name, risk, seed, capture in CASES:
            case = _from_calibration(config, pressure=True, risk=risk, seed=seed, capture=capture, release=release,
                                     name="ACH-1200 pressure-v3 " + name)
            validate_config(case, pressure=True)
            path = stage / (name + ".json")
            path.write_bytes(canonical(case))
            rows.append({"id": name, "file": path.name, "sha256": sha(path), "seed": seed, "capture_replay": capture})
        evidence_dir = stage / "calibration-evidence"
        evidence_dir.mkdir()
        for name, raw in evidence.items():
            target = evidence_dir / name
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_bytes(raw)
        body = {"format": "pressure-v3-derived", "schema_version": 1, "status": "unqualified-frozen-pressure-inputs",
                "registration_sha256": digest(registration_bytes), "rule_sha256": digest(canonical(RULE)),
                "criteria_sha256": registration["files"]["criteria.json"], "first_progress_tick": first, "release_tick": release,
                "progress_evidence": "calibration-evidence/result.json#/construction_trace/events/%d" % index,
                "calibration_source": str(run), "prepared_source": str(prepared), "cases": rows, "proposal": PROPOSAL,
                "all_pressure_inputs_frozen_before_pressure_outcomes": True, "files": _inventory(stage)}
        manifest = _seal(body)
        need((prepared / "registration.json").read_bytes() == registration_bytes and not check(prepared), "registration changed during derivation")
        need(all((run / name).read_bytes() == raw for name, raw in evidence.items()), "calibration input changed during derivation")
        (stage / "derived-manifest.json").write_bytes(canonical(manifest))
        return manifest
    return _atomic(out, write)


def check(bundle):
    try:
        directory = Path(bundle).resolve()
        registration = load(directory / "registration.json")
        _check_seal(registration)
        need(registration.get("format") == "pressure-v3-registration" and registration.get("schema_version") == 1
             and registration["rule"] == RULE and registration["proposal"] == PROPOSAL, "registration rule/proposal/schema differs")
        _sources_unchanged(registration["sources"])
        manifest_path = directory / "derived-manifest.json"
        manifest = load(manifest_path) if manifest_path.exists() else registration
        _check_seal(manifest)
        for name, expected in manifest["files"].items():
            target = (directory / name).resolve()
            need(target.is_relative_to(directory) and target.is_file() and sha(target) == expected, "immutable file changed: " + name)
        calibration = load(directory / "calibration.json")
        validate_config(calibration, pressure=False)
        need(calibration == case_config(pressure=False, risk=True, seed=SEED, capture=True), "calibration differs from frozen source generation")
        for name, path in (("map.json", v2.MAP), ("catalog.json", v2.CATALOG), ("wind-contract.json", v2.WIND)):
            expected = next(pin["sha256"] for pin in registration["sources"] if _identity(pin["path"]) == _identity(path))
            need(sha(directory / "inputs" / name) == expected, "copied input differs from preregistered source: " + name)
        need(load(directory / "criteria.json") == criteria_templates(), "preregistered criteria changed")
        if manifest is not registration:
            need(manifest["registration_sha256"] == sha(directory / "registration.json")
                 and manifest["criteria_sha256"] == registration["files"]["criteria.json"]
                 and manifest["rule_sha256"] == digest(canonical(RULE)), "derived registration binding differs")
            need(manifest["release_tick"] == manifest["first_progress_tick"] + 90, "release formula differs")
            _, first, index, _ = _calibration(directory, directory / "calibration-evidence", Path(manifest["prepared_source"]))
            need(first == manifest["first_progress_tick"] and manifest["progress_evidence"] ==
                 "calibration-evidence/result.json#/construction_trace/events/%d" % index,
                 "derived timing does not match the actual retained calibration evidence")
            need(len(manifest["cases"]) == 4 and [c["id"] for c in manifest["cases"]] == [c[0] for c in CASES], "all four pressure cases must be frozen together")
            config = load(directory / "calibration.json")
            for row, (name, risk, seed, capture) in zip(manifest["cases"], CASES):
                expected = _from_calibration(config, pressure=True, risk=risk, seed=seed, capture=capture,
                                             release=manifest["release_tick"], name="ACH-1200 pressure-v3 " + name)
                need(load(directory / row["file"]) == expected and sha(directory / row["file"]) == row["sha256"], "derived case relation differs: " + name)
                validate_config(expected, pressure=True)
        return []
    except (OSError, ValueError, KeyError, TypeError, AttributeError) as error:
        return [str(error)]


def check_preview(bundle, case_id, preview):
    problems = check(bundle)
    if problems:
        return problems
    directory = Path(bundle)
    config = load(directory / (case_id + ".json"))
    manifest = load(directory / "derived-manifest.json")
    case = next(c for c in CASES if c[0] == case_id)
    try:
        files = {key: sha(directory / "inputs" / filename) for key, filename in
                 (("map", "map.json"), ("catalog", "catalog.json"), ("wind", "wind-contract.json"))}
        problems = v2.check_preview(preview, {"pressure": True}, files, v2.catalog())
        for side in preview["sides"]:
            for key in ("declared_jobs", "bootstrap_jobs", "host_jobs"):
                validate_plan(side[key], v2.catalog(), HORIZON, parsed=True)
                gates = [s.get("not_before_tick") for s in side[key] if s["definition"] == "armflea"]
                need(gates == ([manifest["release_tick"]] if side["side"] == 1 else []), "preview lost/changed designated release gate")
        return problems
    except (Refused, KeyError, TypeError, StopIteration) as error:
        return [str(error)]


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest="verb", required=True)
    p = sub.add_parser("prepare"); p.add_argument("--out", type=Path, required=True)
    p = sub.add_parser("derive")
    for field in ("prepared", "calibration", "out"):
        p.add_argument("--" + field, type=Path, required=True)
    p = sub.add_parser("check"); p.add_argument("--bundle", type=Path, required=True)
    p = sub.add_parser("check-preview")
    p.add_argument("--bundle", type=Path, required=True); p.add_argument("--case", choices=[c[0] for c in CASES], required=True)
    p.add_argument("--preview", type=Path, required=True)
    args = parser.parse_args(argv)
    try:
        if args.verb == "prepare":
            result = prepare(args.out)
        elif args.verb == "derive":
            result = derive(args.prepared, args.calibration, args.out)
        else:
            problems = check(args.bundle) if args.verb == "check" else check_preview(args.bundle, args.case, load(args.preview))
            result = {"valid": not problems, "problems": problems, "native_calls": 0}
            print(canonical(result).decode(), end="")
            return 0 if not problems else 2
        print(canonical(result).decode(), end="")
        return 0
    except (OSError, ValueError, KeyError, TypeError, AttributeError) as error:
        print(json.dumps({"refused": str(error), "native_calls": 0}))
        return 2


if __name__ == "__main__":
    raise SystemExit(main())
