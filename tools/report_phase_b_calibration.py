"""Audit and summarize the already-spent Phase B calibration calls."""
import hashlib
import json
import math
import statistics
from collections import defaultdict
from pathlib import Path

import analyze_delivery_forecasts as forecasts
import defense_templates as defense
import phase_b_calibration as plan


def stats(values):
    values = sorted(values)
    if not values:
        return None
    def percentile(fraction):
        position = fraction * (len(values) - 1)
        low = math.floor(position)
        high = math.ceil(position)
        return values[low] + (values[high] - values[low]) * (position - low)
    return dict(n=len(values), median=statistics.median(values), minimum=values[0], maximum=values[-1],
                p10=percentile(.1), p90=percentile(.9))


def wilson(successes, count):
    if not count:
        return None
    z = 1.959963984540054
    p = successes / count
    center = (p + z*z/(2*count)) / (1 + z*z/count)
    radius = z * math.sqrt(p*(1-p)/count + z*z/(4*count*count)) / (1 + z*z/count)
    return [max(0., center-radius), min(1., center+radius)]


def combat_result(root, index, row):
    path = root / "combat" / f"combat-{index:02}.result.json"
    evaluation = json.loads((root / "combat" / f"combat-{index:02}.evaluation.json").read_text())
    if evaluation["status"] != "ok" or evaluation["result_sha256"] != defense.sha256(path):
        raise ValueError(f"invalid combat receipt {index}")
    raw = json.loads(path.read_text())
    frames = raw["frames"]
    if len(frames) != raw["ticks"] + 1 or raw["actions_rejected"]:
        raise ValueError(f"incomplete or rejected combat {index}")
    def counts(frame):
        return [sum(unit["side"] == side for unit in frame["units"]) for side in (1, 0)]
    final = counts(frames[-1])
    clearance = next((frame["tick"] for frame in frames if counts(frame)[1] == 0), None)
    resolved = not (final[0] > 0 and final[1] > 0)
    win = int(final[0] > 0 and final[1] == 0)
    return {**row, "result_sha256": defense.sha256(path), "outcome": plan.outcome(final),
            "clearance_tick": clearance, "attacker_survivors": final[0], "defender_survivors": final[1],
            "attacker_casualty_metal": raw["attacker_losses"]["metal"],
            "defender_casualty_metal": raw["defense_losses"]["metal"],
            "attacker_win_fraction": win if resolved else None,
            "attacker_win_wilson_95": wilson(win, int(resolved)),
            "clearance_ticks_summary": stats([] if clearance is None else [clearance]),
            "attacker_casualty_metal_summary": stats([raw["attacker_losses"]["metal"]]),
            "defender_casualty_metal_summary": stats([raw["defense_losses"]["metal"]])}


def delivery_result(root, index, row):
    path = root / "delivery" / f"case-{index:02}" / "result.json"
    raw = json.loads(path.read_text())
    if raw["ticks"] != 18000 or raw["rejected_actions"] != 0:
        raise ValueError(f"invalid delivery result {index}")
    side = raw["sides"][0]
    definitions = {job["job"]: job["definition"] for job in side["jobs"]}
    dispatches = {}
    curve_points = {}
    for entry in raw["construction_trace"]["events"]:
        if entry["side"] != 0:
            continue
        event = entry["event"]
        job, kind = event["job"], event["kind"]
        if kind == "dispatched":
            dispatches[job] = event["tick"]
        elif isinstance(kind, dict) and "progress" in kind and job in dispatches:
            progress = kind["progress"]
            for fraction in (.25, .5, .75, 1.0):
                key = (job, fraction)
                if progress["progress"] + 1e-7 >= fraction and key not in curve_points:
                    curve_points[key] = dict(definition=definitions.get(job, "unknown"), fraction=fraction,
                                             elapsed_ticks=event["tick"]-dispatches[job], **progress["spent"])
    cap = side["capability_supply"]
    delivery = cap["observed_delivery"]
    if cap["records_truncated"] or delivery["truncated"]:
        raise ValueError(f"truncated delivery evidence {index}")
    admissions = {}
    for event in delivery["source_trace"]["events"]:
        if event["kind"] == "admission":
            admissions.setdefault(event["fact"]["job"], event["tick"])
    work = {item["job"]: item for item in cap["work"]}
    releases = {item["key"]["job"]: item for item in raw["release_trace"]["products"]
                if item["key"]["side"] == 0 and item["engine_factory_released_tick"] is not None}
    arrivals = {}
    for event in delivery["deliveries"]:
        assembly = event.get("assembly")
        if assembly and event.get("release") and event.get("ready_for_request"):
            key = (event["job"], event["expected_product"])
            arrivals[key] = min(arrivals.get(key, assembly["tick"]), assembly["tick"])
    samples = []
    events = [{"event": "header", "schema": forecasts.EVENT_SCHEMA}]
    registered = set()
    for job, admitted in sorted(admissions.items()):
        item = work.get(job); release = releases.get(job)
        if not item:
            continue
        binding = item["binding"]; offer = item["offer"]
        request_id, revision = binding["request"], binding["revision"]
        key = (request_id, revision)
        if key not in registered:
            events.append(dict(event="request", tick=binding["issued"], request=request_id,
                               revision=revision, deadline=binding["expires"]))
            registered.add(key)
        events.append(dict(event="offer", tick=admitted, request=request_id, revision=revision,
                           offer=str(job), composition=[dict(definition=offer["key"]["definition"], count=1)],
                           cost=offer["cost"], build_eta=offer["nominal_completion"], release_eta=offer["release_at"],
                           assembled_eta=offer["assembled_at"], combat_ready_eta=offer["ready_at"],
                           delivered_eta=offer["delivered_at"], expires=offer["expires"]))
        events.append(dict(event="job_start", tick=admitted, job=job, request=request_id,
                           revision=revision, offer=str(job)))
        sample = dict(job=job, definition=offer["key"]["definition"], admitted_tick=admitted,
                      release_tick=None, assembly_tick=None)
        if release:
            unit = release["key"]["frame"]
            tick = release["engine_factory_released_tick"]
            sample["release_tick"] = tick
            if release.get("full_progress_tick") is not None:
                events.append(dict(event="build_complete", tick=release["full_progress_tick"], job=job))
            events.append(dict(event="release", tick=tick, job=job, unit=unit))
            arrival = arrivals.get((job, unit))
            if arrival is not None:
                sample["assembly_tick"] = arrival
                events.append(dict(event="assembled", tick=arrival, job=job, unit=unit))
        samples.append(sample)
    events.append(dict(event="capture_end", tick=raw["ticks"]))
    priorities = {"header": 0, "request": 1, "offer": 2, "job_start": 3, "build_complete": 4,
                  "release": 5, "assembled": 6, "capture_end": 7}
    events.sort(key=lambda event: (event.get("tick", -1), priorities[event["event"]]))
    capture = forecasts.capture_from_events(events)
    analysis, _ = forecasts.analyze_capture(capture)
    return dict(source_case=row["source_case"], seed=row["seed"], result=str(path),
                result_sha256=defense.sha256(path), rejected_actions=raw["rejected_actions"],
                construction_trace_truncated=raw["construction_trace"]["truncated"],
                release_trace_truncated=raw["release_trace"]["truncated"],
                operations_source_overflow=delivery["source_trace"]["overflow"], samples=samples,
                construction_curve_points=list(curve_points.values()),
                forecast_analysis=analysis)


def report(root):
    root = Path(root)
    reg = json.loads((root / "preregistration.json").read_text())
    combat_ledger = [json.loads(line) for line in (root / "combat/ledger.jsonl").read_text().splitlines()]
    delivery_ledger = [json.loads(line) for line in (root / "delivery/qualification.ledger.jsonl").read_text().splitlines()]
    if len(combat_ledger) != 20 or len(delivery_ledger) != 4:
        raise ValueError("registered call count differs from 20 + 4")
    for index, (registered, ledger) in enumerate(zip(reg["combat"], combat_ledger), 1):
        if (ledger["call"] != index or not ledger["recorded_before_execution"]
                or ledger["input_sha256"] != registered["sha256"]):
            raise ValueError(f"combat ledger differs from preregistration at call {index}")
    for index, (registered, ledger) in enumerate(zip(reg["delivery"], delivery_ledger), 1):
        if (ledger["call"] != index or not ledger["recorded_before_execution"]
                or ledger["case"] != f"phase-b-delivery-{index:02}"):
            raise ValueError(f"delivery ledger differs from preregistration at call {index}")
        if defense.sha256(registered["request"]) != registered["sha256"]:
            raise ValueError(f"delivery request changed at call {index}")
    combat = [combat_result(root, i, row) for i, row in enumerate(reg["combat"], 1)]
    delivery = [delivery_result(root, i, row) for i, row in enumerate(reg["delivery"], 1)]
    summary = defaultdict(lambda: {"admission_to_release": [], "release_to_assembly": []})
    for case in delivery:
        for sample in case["samples"]:
            if sample["release_tick"] is not None:
                summary[sample["definition"]]["admission_to_release"].append(sample["release_tick"] - sample["admitted_tick"])
                if sample["assembly_tick"] is not None:
                    summary[sample["definition"]]["release_to_assembly"].append(sample["assembly_tick"] - sample["release_tick"])
    timings = {name: {kind: stats(values) for kind, values in groups.items()} for name, groups in summary.items()}
    curves = defaultdict(lambda: defaultdict(lambda: defaultdict(list)))
    for case in delivery:
        for point in case["construction_curve_points"]:
            for key in ("elapsed_ticks", "metal", "energy"):
                curves[point["definition"]][str(point["fraction"])][key].append(point[key])
    curves = {name: {fraction: {key: stats(values) for key, values in amounts.items()}
                     for fraction, amounts in levels.items()} for name, levels in curves.items()}
    result = dict(schema_version=1, preregistration_sha256=defense.sha256(root / "preregistration.json"),
                  native_calls=24, combat_calls=20, delivery_calls=4, sealed_calls=0,
                  combat=combat, delivery=delivery, delivery_timings=timings, construction_draw_curves=curves,
                  limitations=["One seed per matchup and terrain; Wilson intervals are very wide.",
                               "Mobile defenders remain stationary; synthetic terrain is not BAR map transfer.",
                               "Delivery timings exclude censored jobs; assembly requires a witnessed ready-for-request observation.",
                               "Some construction and release traces reached their capture limits; curves and timings are incomplete.",
                               "Final delivery stdout was lost during tool connection reset; result JSON and ledger were retained."])
    (root / "calibration-matrix.json").write_bytes(defense.canonical_bytes(result))
    lines = ["# Phase B physical calibration", "", "24 of 24 preregistered calls were spent (20 combat, four delivery); no sealed calls. "
             "Each combat row has one seed, so the 95% Wilson interval is very wide; unresolved rows are not called wins or losses. "
             "Each observed value is also its single-seed median, minimum and maximum; no cross-seed spread was measured. "
             "Defending mobile units hold position on synthetic terrain.", "",
             "| Terrain | Attacker | Defender | Seed | Outcome | Clearance tick | Attacker metal lost | Defender metal lost | Win 95% CI |",
             "| --- | --- | --- | ---: | --- | ---: | ---: | ---: | --- |"]
    for row in combat:
        ci = row['attacker_win_wilson_95']
        interval = 'censored' if ci is None else f"[{ci[0]:.3f}, {ci[1]:.3f}]"
        lines.append(f"| {row['terrain']} | {row['attacker']} | {row['defender']} | {row['seed']} | {row['outcome']} | "
                     f"{row['clearance_tick'] if row['clearance_tick'] is not None else 'censored'} | "
                     f"{row['attacker_casualty_metal']:.0f} | {row['defender_casualty_metal']:.0f} | {interval} |")
    lines += ["", "## Delivery timing", "", "Ticks; p10/p90 use linear interpolation across witnessed jobs. Missing assembly is censored, not zero.", "",
              "| Unit | Admission to release: n / median / p10 / p90 | Release to assembly: n / median / p10 / p90 |",
              "| --- | --- | --- |"]
    for name, groups in sorted(timings.items()):
        def display(value):
            return 'none observed' if not value else f"{value['n']} / {value['median']:.0f} / {value['p10']:.0f} / {value['p90']:.0f}"
        lines.append(f"| {name} | {display(groups['admission_to_release'])} | {display(groups['release_to_assembly'])} |")
    lines += ["", "Two construction traces and one release trace were truncated, so the timing and draw samples can omit jobs. "
              "These are descriptive samples, not confidence intervals across independent runs.", "", "## Construction draw curves", "",
              "Median cumulative metal and energy spent at observed progress thresholds, with sample count; partial traces can bias the samples.", "",
              "| Unit | Progress | n | Elapsed ticks | Metal | Energy |", "| --- | ---: | ---: | ---: | ---: | ---: |"]
    for name, levels in sorted(curves.items()):
        for fraction, amounts in sorted(levels.items(), key=lambda row: float(row[0])):
            lines.append(f"| {name} | {float(fraction):.0%} | {amounts['metal']['n']} | "
                         f"{amounts['elapsed_ticks']['median']:.0f} | {amounts['metal']['median']:.1f} | {amounts['energy']['median']:.1f} |")
    lines += ["", "`strategy_ppo.rs` uses fixed aggregate product costs and step durations; the native captures include continuous job progress and stalls. "
              "`operations_ppo.rs` assigns fixed 3-second travel estimates and scenario-level delivery steps; the observed release-to-assembly samples above vary by actual movement and observation. "
              "These differences identify model assumptions, not fitted replacement parameters.", "",
              "Construction progress captures are retained in each delivery result. The forecast join is generated from source budget admission, exact factory release and actor-observed assembly identities; "
              "it never credits an unobserved arrival. All raw hashes, per-job samples, and join diagnostics are in calibration-matrix.json."]
    (root / "CALIBRATION-REPORT.md").write_text("\n".join(lines) + "\n", encoding="utf-8")
    print(f"Reported {len(combat)} combat calls and {len(delivery)} delivery calls.")


if __name__ == "__main__":
    import sys
    report(sys.argv[1])
