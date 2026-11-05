#!/usr/bin/env python3
"""Prospective normal-source static construction pressure. No World/subprocess.

An enemy commander builds one LLT after calibrated forward-project progress.
The ordinary difference between turret range and own sight is an explicitly
registered hypothesis, never a promise of hiddenness, hits or policy benefit.
"""
import argparse
import copy
import importlib.util
import math
from pathlib import Path
import shutil
import tempfile

HERE = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("pressure_v8_source_v7", HERE.parent / "pressure-v7/pressure_v7.py")
v7 = importlib.util.module_from_spec(spec)
spec.loader.exec_module(v7)
v2 = v7.v2
canonical, sha, read, need, point = v7.canonical, v7.sha, v7.read, v7.need, v7.point
SEED, HORIZON = 11680, 6000
FORWARD, TURRET = (1920, 768), (2336, 768)
RULE = dict(offset_ticks=30, formula="first_actual_forward_Progress_gt_zero_tick + 30",
            target=dict(side=0, definition="armmex", builder_definition="armck", position=point(FORWARD)),
            release_applies_to="one side1 armcom Build armllt after its mandatory economy",
            failure="refuse invalid calibration or impossible nominal window; no retry or retuning")
PROPOSAL = dict(world_calls=3, captures=3, max_ticks=HORIZON, parallelism=1, retries=0,
                optimizer_updates=0, status="PROPOSED_NOT_REGISTERED",
                stages=["zero-damage calibration", "strict-fire control", "sole-risk-flag treatment if control qualifies"])


def opponent_plan(release):
    s = v2.step
    plan = [s([], "armmex", "build", "armcom", *v7.ENEMY_MEX, "west"),
            s([0], "armsolar", "build", "armcom", 2464, 1376, "west"),
            s([1], "armsolar", "build", "armcom", 2768, 1376, "west"),
            s([2], "armlab", "build", "armcom", *v7.ENEMY_FACTORY, "west"),
            s([3], "armsolar", "build", "armcom", 2464, 1024, "west"),
            s([4], "armsolar", "build", "armcom", 2768, 1024, "west")]
    if release is not None:
        tower = s([5], "armllt", "build", "armcom", *TURRET, "west")
        tower["not_before_tick"] = release
        plan.append(tower)
    return plan


def case_config(release, risk):
    config = v7.case_config(None, False)
    config.update(name="ACH-1168 pressure-v8 " + ("calibration" if release is None else "risk-on" if risk else "risk-off"),
                  seed=SEED, max_ticks=HORIZON)
    # The global adaptive-energy preparation deliberately relocates ALL LLTs
    # into its home compact template. This new fixed-solar family preserves the
    # authored opponent tower instead of pretending the declared site is used.
    config.pop("adaptive_energy", None)
    config["plans"][1] = opponent_plan(release)
    policy = config["adaptive_economy_per_side"][0]
    policy.pop("risk_priced_continuation", None)
    if risk:
        policy["risk_priced_continuation"] = True
    return config


def source_admission():
    catalog = v2.catalog()
    tower, frame, builder, commander = (catalog[n] for n in ("armllt", "armmex", "armck", "armcom"))
    weapon = tower["simulation"]["weapons"]
    need(len(weapon) == 1 and tower["is_building"] and not tower["is_mobile"]
         and tower["simulation"]["max_speed"] == 0 and weapon[0]["hitscan"], "static source shooter changed")
    distance = math.dist(TURRET, FORWARD)
    need(frame["sight_distance"] < distance < weapon[0]["range"] and tower["sight_distance"] > distance,
         "source range/sight hypothesis no longer available")
    need("armllt" in commander["build_options"] and commander["build_speed"] > 0,
         "normal source commander cannot build LLT")
    return dict(turret_metal=tower["metal_cost"], turret_energy=tower["energy_cost"],
                turret_build_work=tower["build_time"], turret_build_ticks=tower["build_time"] / commander["build_speed"] * 30,
                turret_to_project=distance, native_nominal_range=weapon[0]["range"],
                frame_sight=frame["sight_distance"], constructor_sight=builder["sight_distance"],
                turret_sight=tower["sight_distance"], physical_pressure_proven=False,
                energy_policy="four authored normal source solars per side; adaptive_energy absent; wind contract not consumed",
                assumptions="flat public geometry; actual aim, energy, LOS, activation and frame hits require capture")


def validate(config, *, pressure):
    release = config["plans"][1][-1].get("not_before_tick") if pressure else None
    need(not pressure or type(release) is int and 0 < release < HORIZON, "invalid tower build release")
    risk = config.get("adaptive_economy_per_side", [{}, None])[0].get("risk_priced_continuation", False)
    need(type(risk) is bool and config == case_config(release, risk), "fixture contains an unregistered change")
    catalog = v2.catalog()
    for plan in config["plans"]:
        for index, step in enumerate(plan):
            need(step["definition"] in catalog[step["producer_definition"]]["build_options"], "illegal source producer")
            need(all(type(n) is int and 0 <= n < index for n in step["after"]), "nonbackward dependency")
    source_admission()


def criteria():
    return dict(schema_version=1, original_strict_N3_unchanged=True, target=RULE["target"],
                gates=["exact native constructor-built live unfinished forward frame with Progress>0",
                       "exact target combat HP reduction after first progress and before completion/cancellation/loss",
                       "normal source enemy turret actually built and activated; full-rate own shot counters separate from target attribution",
                       "actor-only builder/guard response, exact proposal/ACK and frame/constructor outcome",
                       "sole risk flag control/treatment, unchanged source/catalog/map/wind, full cost/time accounting"],
                unknowns="No contact is not no pressure; missing selected-threat attribution stays unknown; no generic shot counter is target attribution",
                completion="positive or negative comparison, with honest fire qualification; no positive teacher/promotion from a negative",
                failed_pressure="not_created, retain failure, retire dependent treatment; no repeats or outcome-driven edit",
                censoring="unfinished at horizon stays censored WIP, never completed, activated or first income")


def source_pins():
    paths = [Path(__file__), Path(v7.__file__), Path(v7.v6.__file__), Path(v7.v6.v5.__file__),
             Path(v7.v6.v5.v4.__file__), Path(v2.__file__), v2.BASE, v2.MAP, v2.CATALOG, v2.WIND]
    return [dict(path=str(p.resolve()), sha256=sha(p)) for p in paths]


def validate_effective(effective, *, pressure, release=None):
    """Check the prepared jobs actually consumed, including energy rewriting."""
    need(effective.get("schema_version") == 1 and len(effective["sides"]) == 2,
         "effective preparation schema/sides unavailable")
    catalog = v2.catalog()
    for side_index, side in enumerate(effective["sides"]):
        need(side["side"] == side_index and side["host_jobs"] == side["bootstrap_jobs"],
             "effective side mismatch or appended production")
        jobs = side["bootstrap_jobs"]
        need(jobs and jobs[0]["definition"] == "armmex"
             and jobs[0]["position"] == point(v2.FIRST_MEX[0] if side_index == 0 else v7.ENEMY_MEX),
             "wrong effective first extractor")
        need(sum(j["definition"] == "armmex" for j in jobs) == 1, "scripted extra forward extractor")
        produced = [j["definition"] for j in jobs if j["kind"] == "produce"]
        need(produced == (["armck"] if side_index == 0 else []), "effective appended or changed army")
        towers = [(index, j) for index, j in enumerate(jobs) if j["definition"] == "armllt"]
        need(len(towers) == (1 if pressure and side_index == 1 else 0), "effective LLT census differs")
        for index, job in enumerate(jobs):
            need(job["definition"] in catalog[job["producer_definition"]]["build_options"], "effective illegal producer")
            need(all(type(n) is int and 0 <= n < index for n in job["after"]), "effective forward/cyclic dependency")
        if towers:
            index, tower = towers[0]
            need(tower["kind"] == "build" and tower["producer_definition"] == "armcom"
                 and tower["position"] == point(TURRET) and tower.get("not_before_tick") == release,
                 "effective tower identity/release differs")
            need(v2.ancestry(jobs, index) == set(range(index)), "tower lacks complete mandatory economy ancestry")
        if side_index == 1:
            need(sum(j["definition"] == "armlab" for j in jobs) == 1
                 and all(j["definition"] in ("armmex", "armwin", "armsolar", "armlab", "armllt") for j in jobs),
                 "unexpected opponent prepared structure")
    return True


def prepare(out):
    out = Path(out).resolve()
    if out.exists():
        raise FileExistsError(out)
    out.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=out.parent, prefix=out.name + ".partial-") as tmp:
        stage = Path(tmp)
        (stage / "inputs").mkdir()
        (stage / "inputs/map.json").write_bytes(canonical(v7.map_config()))
        for name, source in (("catalog.json", v2.CATALOG), ("wind-contract.json", v2.WIND)):
            shutil.copyfile(source, stage / "inputs" / name)
        calibration = case_config(None, False)
        validate(calibration, pressure=False)
        (stage / "calibration.json").write_bytes(canonical(calibration))
        (stage / "criteria.json").write_bytes(canonical(criteria()))
        manifest = dict(format="pressure-v8-registration", rule=RULE, proposal=PROPOSAL,
                        source_admission=source_admission(), files=v7.inventory(stage), source_pins=source_pins())
        (stage / "registration.json").write_bytes(canonical(manifest))
        need(check(stage) == [], "prepared fixture did not validate")
        stage.rename(out)
    return manifest


def check(bundle):
    try:
        out = Path(bundle).resolve()
        manifest = read(out / "registration.json")
        need(manifest["format"] == "pressure-v8-registration" and manifest["rule"] == RULE
             and manifest["proposal"] == PROPOSAL and manifest["source_admission"] == source_admission(), "registration drift")
        for relative, digest in manifest["files"].items():
            path = (out / relative).resolve()
            need(path.is_relative_to(out) and sha(path) == digest, "prepared input drift: " + relative)
        need(manifest["source_pins"] == source_pins(), "source closure drift")
        need(read(out / "calibration.json") == case_config(None, False), "wrong calibration")
        need(read(out / "criteria.json") == criteria(), "criteria drift")
        return []
    except (OSError, ValueError, KeyError, TypeError) as error:
        return [str(error)]


def release_from_result(result):
    need(result["name"] == case_config(None, False)["name"] and result["seed"] == SEED
         and result["ticks"] == HORIZON and result["rejected_actions"] == 0, "bad calibration identity/rejections")
    trace = result["construction_trace"]
    need(trace["truncated"] is False and not trace["damage"] and result["referee"]["damage_events"] == 0,
         "calibration was damaged or truncated")
    side = next(s for s in result["sides"] if s["side"] == 0)
    jobs = [j for j in side["jobs"] if j["definition"] == "armmex" and j["requested_position"] == point(FORWARD)]
    need(len(jobs) == 1, "nonunique calibrated forward frame")
    job = jobs[0]
    need(job["state"] == "completed" and job["activated"] and job["progress"] == 1
         and v7.completion_witness(result, 0, job), "calibration forward project did not complete")
    need(any(u["unit"] == job["builder"] and u["definition"] == "armck" for u in side["units"]), "wrong calibrated constructor")
    progress = [w["event"]["tick"] for w in trace["events"] if w["side"] == 0 and w["event"]["job"] == job["job"]
                and isinstance(w["event"]["kind"], dict)
                and w["event"]["kind"].get("progress", {}).get("project") == job["project"]
                and w["event"]["kind"].get("progress", {}).get("progress", 0) > 0]
    need(progress, "missing native positive forward progress")
    release = min(progress) + RULE["offset_ticks"]
    need(0 < release < job["completed_tick"] < HORIZON, "release outside actual unfinished window")
    return release


def strict_gate(result, replay):
    """Offline physical availability only; raw-file/launch pins belong to root.

    An exact target-native HP loss is sufficient for the original hit axis.
    Turret counters, actor contact availability, causal shooter attribution and
    the subsequent response remain separate observations.
    """
    need(result["seed"] == SEED and result["ticks"] == HORIZON
         and result["rejected_actions"] == 0, "wrong pressure result identity/rejections")
    trace = result["construction_trace"]
    need(trace["truncated"] is False, "truncated construction trace")
    frames = replay["frames"]
    need(replay["sample_stride"] == 1 and replay["final_tick"] == HORIZON
         and [f["tick"] for f in frames] == list(range(HORIZON + 1)), "full-rate complete physical frames required")
    side0 = next(s for s in result["sides"] if s["side"] == 0)
    side1 = next(s for s in result["sides"] if s["side"] == 1)
    jobs = [j for j in side0["jobs"] if j["definition"] == "armmex" and j["requested_position"] == point(FORWARD)]
    need(len(jobs) == 1, "exact unique forward project required")
    job = jobs[0]
    events = [w["event"] for w in trace["events"] if w["side"] == 0 and w["event"]["job"] == job["job"]]
    placed = [e["tick"] for e in events if isinstance(e["kind"], dict)
              and e["kind"].get("placed") == dict(project=job["project"], frame=job["frame"])]
    progress = [e["tick"] for e in events if isinstance(e["kind"], dict)
                and e["kind"].get("progress", {}).get("project") == job["project"]
                and e["kind"].get("progress", {}).get("progress", 0) > 0]
    need(len(placed) == 1 and progress and placed[0] <= min(progress), "actual placed progressing frame required")
    terminal = [(e["tick"], kind) for e in events if isinstance(e["kind"], dict)
                for kind in ("completed", "canceled", "lost") if kind in e["kind"]
                and e["kind"][kind].get("project") == job["project"]]
    end, terminal_kind = min(terminal, default=(HORIZON + 1, "censored"))

    def own_unit(tick, unit, side):
        actors = [a for a in frames[tick]["actors"] if a["side"] == side]
        need(len(actors) == 1, "missing or duplicate own side capture")
        matches = [u for u in actors[0]["units"] if int(u["id"]) == unit]
        need(len(matches) <= 1, "duplicate full own unit ID")
        return matches[0] if matches else None

    builder_at_placement = own_unit(placed[0], job["builder"], 0)
    need(builder_at_placement is not None and builder_at_placement["definition"] == "armck"
         and builder_at_placement["active"] is True and builder_at_placement["health"] > 0,
         "exact historically owned constructor identity required")
    hits = []
    for damage in trace["damage"]:
        tick = damage["tick"]
        if damage["target"] not in (job["frame"], job["builder"]) or not min(progress) <= tick <= min(end, HORIZON):
            continue
        if tick == end and terminal_kind != "lost":
            continue
        previous_frame = own_unit(max(0, tick - 1), job["frame"], 0)
        if previous_frame is None or previous_frame["active"] is not False or previous_frame["health"] <= 0:
            continue
        if not (type(damage["amount"]) in (int, float) and math.isfinite(damage["amount"]) and damage["amount"] > 0):
            continue
        hits.append(copy.deepcopy(damage))
    towers = [j for j in side1["jobs"] if j["definition"] == "armllt" and j["requested_position"] == point(TURRET)]
    tower_built = len(towers) == 1 and towers[0]["activated"] is True and v7.completion_witness(result, 1, towers[0])
    tower = towers[0] if len(towers) == 1 else None
    first_shot, previous_count = None, 0
    if tower is not None:
        for frame in frames:
            unit = own_unit(frame["tick"], tower["frame"], 1)
            if unit is None:
                continue
            count = sum(unit.get("shots_fired") or [])
            need(count >= previous_count, "same full turret ID shot counter regressed")
            if count > previous_count and first_shot is None:
                first_shot = frame["tick"]
            previous_count = count
    qualifying = bool(tower_built and hits and tower["completed_tick"] <= hits[0]["tick"]
                      and first_shot is not None and min(progress) <= first_shot <= hits[0]["tick"])
    observed = []
    if tower is not None:
        for frame in frames[min(progress):min(end + 1, HORIZON + 1)]:
            for actor in frame["actors"]:
                if actor["side"] == 0:
                    observed.extend(c for c in actor.get("contacts", []) if int(c["id"]) == tower["frame"])
    return dict(strict_N3_met=qualifying, original_strict_N3_unchanged=True,
                target=dict(job=job["job"], project=job["project"], frame=job["frame"], builder=job["builder"]),
                first_progress=min(progress), terminal_tick=end if terminal_kind != "censored" else None,
                terminal=terminal_kind, target_hits=hits, actual_turret_completed=tower_built,
                opponent_turret_first_shot_tick=first_shot, causal_shooter="unknown",
                actor_threat_identity="identified" if any(c.get("identity") == "armllt" for c in observed)
                else "anonymous" if observed else "unobserved",
                risk_records=[r for r in side0.get("construction_risk", []) if r["job"] == job["job"]],
                teaching_qualified=False, benefit="requires paired outcome and cost/time accounting")


def derive(prepared, calibration, out):
    prepared, run, out = map(lambda p: Path(p).resolve(), (prepared, calibration, out))
    need(check(prepared) == [], "prepared registration invalid")
    need((run / "scenario.json").read_bytes() == (prepared / "calibration.json").read_bytes(), "wrong consumed scenario")
    manifest, result = read(run / "manifest.json"), read(run / "result.json")
    validate_effective(manifest["effective_plan"], pressure=False)
    for name, key in (("map", "map_sha256"), ("catalog", "catalog_sha256")):
        relative = "inputs/" + name + ".json"
        need(sha(run / relative) == sha(prepared / relative) == manifest["effective_plan"]["inputs"][key], "consumed input drift")
    need(manifest["effective_plan"]["inputs"].get("wind_contract_sha256") is None,
         "fixed-solar fixture unexpectedly consumed a wind contract")
    release = release_from_result(result)
    for side_index in (0, 1):
        effective = manifest["effective_plan"]["sides"][side_index]
        need(effective["host_jobs"] == effective["bootstrap_jobs"], "appended production in actual prepared jobs")
    side1 = next(s for s in result["sides"] if s["side"] == 1)
    mandatory = manifest["effective_plan"]["sides"][1]["bootstrap_jobs"]
    need(len(mandatory) >= 4 and all(j["kind"] == "build" for j in mandatory)
         and mandatory[0]["definition"] == "armmex"
         and sum(j["definition"] == "armlab" for j in mandatory) == 1
         and all(j["definition"] in ("armsolar", "armwin", "armlab") for j in mandatory[1:]), "missing mandatory prepared economy")
    completed = []
    for index, step in enumerate(mandatory):
        candidates = [j for j in side1["jobs"] if j["job"] == 1000001 + index
                      and j["definition"] == step["definition"] and j["requested_position"] == step["position"]]
        need(len(candidates) == 1 and v7.completion_witness(result, 1, candidates[0]), "mandatory native dependency incomplete")
        completed.append(candidates[0]["completed_tick"])
    target = next(j for j in result["sides"][0]["jobs"] if j["definition"] == "armmex" and j["requested_position"] == point(FORWARD))
    nominal = max([release] + completed) + source_admission()["turret_build_ticks"]
    need(nominal < target["completed_tick"], "even zero-travel normal turret misses construction; no retuning")
    if out.exists():
        raise FileExistsError(out)
    out.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=out.parent, prefix=out.name + ".partial-") as tmp:
        stage = Path(tmp)
        shutil.copytree(prepared / "inputs", stage / "inputs")
        for risk in (False, True):
            config = case_config(release, risk)
            validate(config, pressure=True)
            (stage / ("pressure-on.json" if risk else "pressure-off.json")).write_bytes(canonical(config))
        shutil.copyfile(prepared / "criteria.json", stage / "criteria.json")
        derived = dict(format="pressure-v8-derived", release_tick=release, rule=RULE, proposal=PROPOSAL,
                       registration_sha256=sha(prepared / "registration.json"), calibration_result_sha256=sha(run / "result.json"),
                       calibration_manifest_sha256=sha(run / "manifest.json"), nominal_zero_travel_activation=nominal,
                       physical_pressure_proven=False, files=v7.inventory(stage))
        (stage / "derived-manifest.json").write_bytes(canonical(derived))
        need(check(prepared) == [], "source changed during derivation")
        stage.rename(out)
    return derived


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("operation", choices=("prepare", "check", "derive"))
    parser.add_argument("--out", type=Path)
    parser.add_argument("--prepared", type=Path)
    parser.add_argument("--calibration", type=Path)
    args = parser.parse_args()
    output = prepare(args.out) if args.operation == "prepare" else derive(args.prepared, args.calibration, args.out) if args.operation == "derive" else check(args.prepared)
    print(canonical(output).decode(), end="")
    raise SystemExit(bool(output) if args.operation == "check" else 0)
