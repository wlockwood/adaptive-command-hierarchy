"""Audit and collect exposed schema 2 MiniBAR diagnostics."""

from __future__ import annotations

import argparse
from collections import Counter, defaultdict
from concurrent.futures import ThreadPoolExecutor, as_completed
from itertools import combinations
import math
import os
from pathlib import Path
import struct
import sys
import time

if __package__:
    from .ach_hierarchical_campaign import run_command
    from .ach_hierarchical_grounding import (execute_matrix, physical_objective_evidence, prepared_objective_jobs, read,
                                             resource_violations, sha256, summarize)
    from .audit_operations_delivery import MULTIWAVE_SOURCE_SCHEMA, audit_source_trace
    from .overnight_fixed_training import persist, raw
    from .prepare_squad_grounding_panel import map_geometry_sha256
else:
    from ach_hierarchical_campaign import run_command
    from ach_hierarchical_grounding import (execute_matrix, physical_objective_evidence, prepared_objective_jobs, read,
                                            resource_violations, sha256, summarize)
    from audit_operations_delivery import MULTIWAVE_SOURCE_SCHEMA, audit_source_trace
    from overnight_fixed_training import persist, raw
    from prepare_squad_grounding_panel import map_geometry_sha256


ROOT = Path(__file__).resolve().parents[1]
RUNS = Path("E:/ach/runs")
HORIZON = 18_000
BASELINE_SCHEMA = "ach-multiwave-baselines-v2"
PROBE_PLAN_SCHEMA = "ach-multiwave-probes-v3"
WAVES = {"wave1": (0, 6000), "wave2": (6000, 12000),
         "wave3": (12000, 16500), "settlement": (16500, HORIZON)}
PROBE_WAVES = ("wave2", "wave3")
ACTIONS = {
    "quartermaster": ("defer", "mex", "power", "llt"),
    "operations": ("defer", "defend_urgent", "defend_secondary", "raid_primary", "recon"),
    "strategy": ("expand_economy", "reinforce_defense", "apply_pressure", "recover_energy"),
}
STRATEGY_DEMAND = ((1.0, 0.5), (1.5, 0.5), (1.0, 1.5), (1.0, 0.25))
FAMILIES = {"open", "corridor", "split-lane", "contested-resource"}
EPSILON = 1e-6
GEOMETRY_HEADROOM_BAR = 0.08
OPERATIONS_HOLD_TICKS = 600


def require(condition, message):
    if not condition:
        raise ValueError(message)


def wave(tick):
    for name, (start, stop) in WAVES.items():
        if type(tick) is int and start <= tick < stop:
            return name
    raise ValueError(f"tick outside the schema 2 horizon: {tick}")


def wave_evidence(jobs):
    report = {name: {"admitted_jobs": [], "consumed_jobs": [], "same_wave_jobs": []}
              for name in WAVES}
    for row in jobs:
        admitted = wave(row["admitted_tick"])
        consumed = wave(row["consumed_tick"])
        job = row["job"]
        report[admitted]["admitted_jobs"].append(job)
        report[consumed]["consumed_jobs"].append(job)
        if admitted == consumed:
            report[consumed]["same_wave_jobs"].append(job)
    return report


def progression_witness(jobs):
    """Find a distinct early delivery and a later paid commitment or effect."""
    ordered = sorted(jobs, key=lambda row: (row["consumed_tick"], row["job"]))
    for early in ordered:
        first = early["consumed_tick"]
        if first >= 7500:
            break
        for later in ordered:
            second = later["consumed_tick"]
            if (early["job"] != later["job"] and first < second < WAVES["settlement"][0]
                    and (later["admitted_tick"] >= WAVES["wave2"][0]
                         or (second > 8000 and second - first >= 2000))):
                return {"early": early, "later": later}
    return None


def paid_consumptions(trace, delivered_jobs):
    """Recover consumption ticks from a source trace already verified by the auditor."""
    ids = set(delivered_jobs)
    jobs, reports, consumed, missions = {}, {}, {}, {}
    for event in trace["events"]:
        kind, tick, fact = (event[field] for field in ("kind", "tick", "fact"))
        if kind == "mission":
            order = fact["order"]
            missions[order["id"], order["revision"]] = fact
        elif kind in ("admission", "payment", "effect") and fact["job"] in ids:
            row = jobs.setdefault(fact["job"], {"job": fact["job"]})
            field = {"admission": "admitted_tick", "payment": "paid_tick", "effect": "effect_tick"}[kind]
            row.setdefault(field, tick)
            if kind == "admission":
                row["binding"] = fact["binding"]
                row["definition"] = fact.get("definition")
                mission = fact["binding"]["mission"]
                registered = missions.get((mission["id"], mission["revision"]))
                if registered:
                    row["mission_objective"] = registered["objective"]
                    row["mission_kind"] = registered["order"]["kind"]
                    row["mission_target"] = registered["order"]["target"]
        elif kind == "report":
            report, source = fact["report"], fact["source"]
            if source and source["observed_at"] == report["observed_at"] and source["sequence"] == report["sequence"]:
                mission = report["report"]["mission"]
                reports[fact["platoon"], mission["id"], mission["revision"], report["sequence"]] = report, source
        elif kind == "decision":
            decision = fact["decision"]
            delivery, source = decision["delivery"], decision["report_source"]
            if (not delivery or delivery["outcome"] != "Arrived" or not source
                    or decision["report_rejected"] or decision["delivery_rejected"]):
                continue
            job = delivery["product"]["job"]
            if job not in ids or job in consumed or job not in jobs:
                continue
            mission = source["scope"]["mission"]
            key = fact["platoon"], mission["id"], mission["revision"], source["sequence"]
            row = jobs[job]
            if ("effect_tick" in row and "paid_tick" in row
                    and row["effect_tick"] < source["observed_at"] <= tick
                    and reports.get(key) == (decision["sequenced_report"], source)
                    and delivery["binding"]["mission"] == row["binding"]["mission"]):
                consumed[job] = dict(row, consumed_tick=tick)
    require(consumed.keys() == ids, "verified paid deliveries lack matching consumption ticks")
    return sorted(consumed.values(), key=lambda row: (row["consumed_tick"], row["job"]))


def poll_summary(layer, polls, *, include_defer=False):
    labels = ACTIONS[layer]
    first_action = int(layer == "quartermaster" and not include_defer)
    comparisons = list(combinations(range(first_action, 4), 2))
    report = {name: {"polls": 0, "free": 0, "overrides": 0, "multiobjective": 0, "colegal_polls": 0,
                     "colegal": {f"{labels[a]}+{labels[b]}": 0 for a, b in comparisons}}
              for name in WAVES}
    for poll in polls:
        row = report[wave(poll["tick"])]
        mask, baseline, action = (poll[field] for field in ("mask", "baseline", "action"))
        require(len(mask) == len(labels) and all(type(x) is bool for x in mask)
                and all(type(a) is int and 0 <= a < len(mask) and mask[a]
                        for a in (baseline, action)), f"invalid {layer} poll: {poll}")
        row["polls"] += 1
        row["free"] += sum(mask) > 1
        row["colegal_polls"] += sum(mask[first_action:4]) > 1
        row["overrides"] += action != baseline
        if layer == "operations":
            row["multiobjective"] += sum(mask[1:4]) >= 2
        for first, second in comparisons:
            row["colegal"][f"{labels[first]}+{labels[second]}"] += mask[first] and mask[second]
    return report


def observation_key(poll):
    inputs = poll["inputs"]
    require(bool(inputs) and all(type(x) in (int, float) and math.isfinite(x)
                                 for x in inputs), "missing actor observation")
    return (wave(poll["tick"]), struct.pack(f"<{len(inputs)}f", *inputs),
            bytes(poll["mask"]), poll["baseline"])


def headroom(cases, choices):
    """Use identity as the fallback for unmeasured or ineligible choices."""
    cases = {(case["geometry"], case["seed"]) for case in cases}
    siblings = defaultdict(set)
    for geometry, seed in cases:
        siblings[geometry].add(seed)
    best = dict.fromkeys(cases, 0.0)
    action_groups = defaultdict(dict)
    for choice in choices:
        geometry, seed, action = (choice[key] for key in ("geometry", "seed", "action"))
        require((geometry, seed) in best, "probe seed is outside the fixed corpus")
        key = geometry, observation_key(choice["decision"]), action
        matches = action_groups[key]
        if not choice["eligible"]:
            matches[seed] = None
            continue
        gain = choice["gain"]
        require(math.isfinite(gain) and choice["audit_verified"], "unverified eligible probe")
        best[geometry, seed] = max(best[geometry, seed], gain)
        # Several exact equal observations can occur in one run. Use the worst
        # measured return for that seed rather than select the best occurrence.
        if matches.get(seed, gain) is not None:
            matches[seed] = min(matches.get(seed, gain), gain)
    evidence = {geometry: {"sibling_seeds": sorted(seeds), "observed_groups": 0,
                           "fully_measured_groups": 0, "eligible_replicated_groups": 0,
                           "best_eligible_floor": None}
                for geometry, seeds in sorted(siblings.items())}
    for (geometry, _, _), matches in action_groups.items():
        support = evidence[geometry]
        support["observed_groups"] += 1
        seeds = siblings[geometry]
        if len(seeds) < 3 or matches.keys() != seeds:
            continue
        support["fully_measured_groups"] += 1
        if None not in matches.values():
            support["eligible_replicated_groups"] += 1
            floor = min(matches.values())
            prior = support["best_eligible_floor"]
            support["best_eligible_floor"] = floor if prior is None else max(prior, floor)
    robust = [max(0.0, support["best_eligible_floor"] or 0.0) for support in evidence.values()]
    return {
        "cases": len(cases), "geometries": len(siblings), "probes": len(choices),
        "per_case_ceiling": math.fsum(best.values()) / len(cases) if cases else 0.0,
        "worst_seed_consistent_ceiling": math.fsum(robust) / len(robust) if robust else 0.0,
        "positive_geometries": len({geom for (geom, _), value in best.items() if value > EPSILON}),
        "positive_replicated_geometries": sum(value > EPSILON for value in robust),
        "geometries_at_0_08": sum(value >= GEOMETRY_HEADROOM_BAR for value in robust),
        "replicated_geometries_with_eligible_support": sum(
            support["eligible_replicated_groups"] > 0 for support in evidence.values()),
        "replicated_geometries_without_measured_support": sum(
            support["fully_measured_groups"] == 0 for support in evidence.values()),
        "geometry_headroom": evidence,
        "audit_verified": sum(choice["audit_verified"] for choice in choices),
        "eligible_probes": sum(choice["eligible"] for choice in choices),
    }


def native_polls(side):
    macro = side.get("macro_strategy") or {}
    investment = [dict(row, baseline=row["teacher_action"]) for row in side.get("investment_decisions", [])]
    return {"quartermaster": investment, "operations": macro.get("multiwave_operations_polls") or [],
            "strategy": [dict(row["policy"], intent=row.get("intent"), multiwave_demand=row.get("multiwave_demand"))
                         for row in macro.get("decisions", []) if row.get("policy")]}


def constructor_release(result, catalog, side):
    trace = result.get("release_trace")
    if not trace:
        return {"observed": False, "releases": [], "unreleased": []}
    jobs = {job["job"]: job["definition"] for job in side["jobs"]}
    releases, unreleased = [], []
    for record in trace["products"]:
        key = record["key"]
        if key["side"] != side["side"]:
            continue
        definition = jobs.get(key["job"])
        kind = catalog["unit_catalog"].get(definition, {})
        if kind.get("is_builder") and kind.get("is_mobile"):
            tick, full = record["engine_factory_released_tick"], record.get("full_progress_tick")
            row = {"job": key["job"], "definition": definition, "placed_tick": record.get("placed_tick"),
                   "full_progress_tick": full, "tick": tick,
                   "wave": wave(tick) if tick is not None and tick < HORIZON else None,
                   "release_delay_ticks": tick - full if tick is not None and full is not None else None}
            (releases if tick is not None else unreleased).append(row)
    return {"observed": not trace["products_dropped"], "releases": sorted(releases, key=lambda row: row["tick"]),
            "unreleased": unreleased}


def fast_constructor_release(report, scenario, catalog, prepared_jobs):
    if not report["observed"] or prepared_jobs is None:
        return False
    continuations = (scenario.get("multiwave") or {}).get("continuations") or []
    authored = continuations[0] if continuations else []
    queue = prepared_jobs[0]
    if not authored or len(queue) < len(authored):
        return False
    first_job = len(queue) - len(authored) + 1
    products = {row["job"]: row for row in report["releases"]}
    definitions = catalog["unit_catalog"]
    found = False
    for job, step in enumerate(authored, first_job):
        fields = ("kind", "definition", "not_before_tick")
        if any(queue[job - 1].get(field) != step.get(field) for field in fields):
            return False
        definition = definitions[step["definition"]]
        if step["kind"] != "produce" or not (definition.get("is_builder") and definition.get("is_mobile")):
            continue
        found = True
        product = products.get(job, {})
        delay, placed = product.get("release_delay_ticks"), product.get("placed_tick")
        if (product.get("definition") != step["definition"] or type(delay) is not int or not 0 <= delay < 120
                or type(placed) is not int or not step["not_before_tick"] <= placed < WAVES["wave2"][1]):
            return False
    return found


def factory_liveness(side, casualties, catalog):
    """Join a paid construction frame to terminal liveness or its native casualty."""
    boundary = WAVES["wave3"][0]
    definitions = catalog.get("unit_catalog", {})
    live = {(unit["unit"], unit["definition"]) for unit in side.get("units", [])
            if unit["active"] and unit["health"] > 0}
    deaths = {(row["unit"], row["definition"]): row["tick"] for row in casualties
              if row["side"] == side["side"] and row["was_active"]}
    for job in side["jobs"]:
        definition, frame, completed = (job.get(field) for field in ("definition", "frame", "completed_tick"))
        if (not definitions.get(definition, {}).get("is_factory") or frame is None
                or not job["activated"] or completed is None or completed > boundary
                or not any(job["spent"].values())):
            continue
        key = (frame, definition)
        lost = deaths.get(key)
        if (lost is not None and lost > boundary) or (lost is None and key in live):
            return {"completed_tick": completed, "unit": frame, "lost_tick": lost}
    return None


def unserved_work(supply):
    refused = {(row["request"], row["revision"]) for row in supply.get("records", [])
               if row["phase"] == "advice" and row["reasons"]}
    delivered = {(row["binding"]["request"], row["binding"]["revision"])
                 for row in (supply.get("observed_delivery") or {}).get("deliveries", [])
                 if row["ready_for_request"]}
    positive_requests = {row["request"] for row in supply.get("records", [])
                         if row["phase"] == "advice" and row["reasons"]
                         and (row.get("raw_ready_shortfall") or 0) > 0}
    return {"unserved_request_ids": len(positive_requests - {request for request, _ in delivered}),
            "unserved_revisions": len(refused - delivered)}


def request_retention(summary):
    if "unserved_request_ids" in summary:
        return summary
    # Older exposed schema 2 receipts carry the result, but only the legacy revision count.
    result = read(Path(summary["result"]))
    side = next(row for row in result["sides"] if row["side"] == 0)
    return unserved_work(side.get("capability_supply") or {})


def layer_validity(report):
    common = (report["run_valid"] and report["progression"] is not None
              and report["factory_liveness"] is not None and report.get("constructor_release_fast") is True)
    late = report["late_polls"]
    producer_free = any(row.get("producer_free") is True and sum(row["mask"][1:4]) >= 2
                        and wave(row["tick"]) in PROBE_WAVES for row in report["polls"]["operations"])
    return {"strategy": bool(common and late["strategy_free"] >= 10),
            "quartermaster": bool(common and late["quartermaster_colegal"] >= 1),
            "operations": bool(common and late["operations_multiobjective"] >= 10 and producer_free)}


def audit_run(result, summary, catalog, *, a3_baseline=False):
    """Validate the complete run and count independently witnessed wave leverage."""
    require(result["schema_version"] == 2 and result["ticks"] == HORIZON,
            "result must be a full schema 2 opening")
    side = next(row for row in result["sides"] if row["side"] == 0)
    supply = side.get("capability_supply") or {}
    observed = supply.get("observed_delivery") or {}
    trace = observed.get("source_trace") or {}
    audit = summary["audit"]
    failures = []
    delivery_verified = audit["disposition"] == "verified"
    trace_complete = (trace.get("schema") == MULTIWAVE_SOURCE_SCHEMA
                      and trace.get("last_tick") in (HORIZON - 1, HORIZON) and not trace.get("overflow"))
    if not delivery_verified:
        failures.append(f"delivery audit: {audit.get('reason', audit['disposition'])}")
    if (not trace_complete or observed.get("native_launches_truncated")
            or side.get("operations_polls_truncated") or summary["strategy_records_truncated"]):
        failures.append("incomplete full-run telemetry")
    if summary["resource_violations"]:
        failures.append("resource conservation failed")
    if summary["unresolved_objective_targets"]:
        failures.append("physical objective identity unresolved")
    run_valid = not failures
    jobs = paid_consumptions(trace, audit["delivered_jobs"]) if delivery_verified and trace_complete else []
    waves = wave_evidence([row for row in jobs if row["consumed_tick"] < HORIZON])
    progression = progression_witness(jobs)
    if progression is None:
        failures.append("missing verified distinct early and later paid military deliveries")
    factory = factory_liveness(side, result.get("referee", {}).get("casualties", []), catalog)
    if factory is None:
        failures.append("no friendly factory verified live after tick 12000")
    polls = native_polls(side)
    decisions = {layer: poll_summary(layer, rows, include_defer=a3_baseline) for layer, rows in polls.items()}
    late = {"operations_multiobjective": sum(decisions["operations"][name]["multiobjective"] for name in PROBE_WAVES),
            "strategy_free": sum(decisions["strategy"][name]["free"] for name in PROBE_WAVES),
            "quartermaster_colegal": sum(decisions["quartermaster"][name]["colegal_polls"] for name in PROBE_WAVES)}
    if late["operations_multiobjective"] < 10:
        failures.append("Operations has fewer than 10 multi-objective polls in Wave 2 and Wave 3")
    if late["strategy_free"] < 10:
        failures.append("Strategy has fewer than 10 free polls in Wave 2 and Wave 3")
    paid_jobs = [job for job in side["jobs"] if any(job["spent"].values())]
    paid_investments = [job["job"] for job in paid_jobs]
    paid_signature = [(job["definition"], job["spent"].get("metal", 0), job["spent"].get("energy", 0))
                      for job in paid_jobs]
    return {"layout_valid": not failures, "run_valid": run_valid, "failures": failures,
            "paid_consumptions": jobs, "paid_investments": paid_investments, "paid_investment_signature": paid_signature,
            "waves": waves, "progression": progression, "factory_liveness": factory,
            "late_polls": late, "poll_counts": decisions, "polls": polls,
            "constructor_release": constructor_release(result, catalog, side),
            "operations_probe_hold_end": (side.get("macro_strategy") or {}).get("multiwave_operations_hold_end"),
            "summary": dict(summary, **unserved_work(supply))}


def unscored_summary(result, scenario, result_path):
    require((result["name"], result["seed"], result["ticks"]) ==
            (scenario["name"], scenario["seed"], scenario["max_ticks"]), "result and consumed scenario differ")
    sides = sorted(result["sides"], key=lambda side: side["side"])
    referee = result["referee"]
    require([side["side"] for side in sides] == [0, 1] and referee["native_combat_enabled"],
            "expected two native combat sides")
    side = sides[0]
    supply = side.get("capability_supply") or {}
    observed = supply.get("observed_delivery") or {}
    trace = observed.get("source_trace")
    audit = audit_source_trace(raw(trace)) if trace else {"disposition": "incomplete", "reason": "missing source trace"}
    if trace and not observed["native_launch_capture_available"]:
        audit = {"disposition": "incomplete", "reason": "native launch capture unavailable", "source_audit": audit}
    if supply.get("records_truncated") or observed.get("truncated") or referee["unattributed_casualties"]:
        audit = {"disposition": "incomplete", "reason": "truncated delivery records or unattributed casualties",
                 "source_audit": audit}
    goals, unresolved = physical_objective_evidence(sides, side["objectives"], scenario=scenario,
                                                    casualties=referee["casualties"],
                                                    destructions=referee.get("destructions", ()),
                                                    prepared_jobs=prepared_objective_jobs(result_path, scenario))
    return {"audit": audit, "successful_objectives": goals, "unresolved_objective_targets": unresolved,
            "resource_violations": resource_violations(sides), "score": None, "result": str(result_path),
            "strategy_records_truncated": (side.get("macro_strategy") or {}).get("records_truncated", False)}


def scan_result(result_path, scenario, catalog, output, summary=None, *, a3_baseline=False):
    result = read(result_path)
    if summary is None:
        side = next(row for row in result["sides"] if row["side"] == 0)
        summary = (unscored_summary(result, scenario, result_path) if side["temporal_score"] is None
                   else summarize(result_path, scenario, output))
    return audit_run(result, summary, catalog, a3_baseline=a3_baseline)


def safe_asset(parent, rel, digest):
    path = (parent / rel).resolve(strict=True)
    require(not Path(rel).is_absolute() and path.is_relative_to(parent), f"case input escapes corpus: {rel}")
    require(sha256(path) == digest, f"case input changed: {path}")
    return path


def load_corpus(path):
    manifest = read(path)
    require(manifest["schema"] == "ach-multiwave-corpus-v1" and manifest["opening_schema"] == 2
            and manifest["max_ticks"] == HORIZON and manifest["diagnostic_only"] is True,
            "expected a diagnostic-only schema 2 corpus")
    cases, pins, seeds = {}, {path: sha256(path)}, set()
    geometry_splits = {}
    for row in manifest["cases"]:
        name = row["case_id"]
        require(name and name not in cases and name.replace("-", "").replace("_", "").isalnum(),
                "invalid or repeated case identifier")
        require(row["family"] in FAMILIES and row["split"] in ("scout", "training", "development"),
                "invalid diagnostic family or split")
        assets = {key: safe_asset(path.parent, row[key], row[f"{key}_sha256"])
                  for key in ("scenario", "map", "catalog")}
        geometry = map_geometry_sha256(read(assets["map"]))
        require(geometry == row["map_geometry_sha256"], f"case geometry differs: {name}")
        require(geometry_splits.setdefault(geometry, row["split"]) == row["split"], "corpus geometry crosses data splits")
        require(type(row["seed"]) is int and row["seed"] not in seeds, "corpus seeds repeat")
        seeds.add(row["seed"])
        scenario = read(assets["scenario"])
        opts = scenario.get("multiwave") or {}
        require(scenario["schema_version"] == 2 and scenario["max_ticks"] == HORIZON
                and scenario["seed"] == row["seed"] and scenario["observed_capability_delivery"] is True
                and not scenario["capture_replay"] and not any(opts.get("probes", [])),
                f"invalid schema 2 baseline scenario: {name}")
        for key in ("map", "catalog"):
            require((assets["scenario"].parent / scenario[f"{key}_path"]).resolve() == assets[key],
                    f"scenario {key} path differs: {name}")
            scenario[f"{key}_path"] = str(assets[key])
        cases[name] = {"meta": row, "geometry": geometry, "scenario": scenario, "assets": assets}
        pins.update((asset, row[f"{key}_sha256"]) for key, asset in assets.items())
    require(bool(cases), "empty diagnostic corpus")
    return cases, pins


def diagnostics_path(path):
    path = path.resolve()
    require(path.is_relative_to(RUNS.resolve()) and path != RUNS.resolve(),
            f"diagnostic artifacts must stay under {RUNS}")
    relative = path.relative_to(RUNS.resolve())
    require(not any("sealed" in part.lower() or "qualification" in part.lower() for part in relative.parts),
            f"expected an exposed diagnostic artifact: {path}")
    return path


def verify_pins(pins):
    for path, expected in pins.items():
        require(sha256(path) == expected, f"pinned diagnostic input changed: {path}")


def strategy_effect(before, after):
    prior, actual = before.get("intent"), after.get("intent")
    override = after.get("multiwave_demand")
    stop = WAVES[wave(before["tick"])][1]
    if not (prior and prior == actual and override and override["expires"] == stop):
        return False
    applied = (override["defense_multiplier"], override["raid_multiplier"])
    original = (prior["defense_demand_multiplier"], prior["raid_demand_multiplier"])
    return applied == STRATEGY_DEMAND[after["action"]] and applied != original


def operations_effect(tick, stop, after, identity_jobs, probe_jobs):
    if not after.get("probe_applied") or not after.get("overrides_script"):
        return False

    def paid(jobs):
        return Counter((row["mission_kind"], row["mission_target"], row["definition"], str(row["mission_objective"]))
                       for row in jobs if tick <= row["admitted_tick"] < stop)

    baseline, candidate = paid(identity_jobs), paid(probe_jobs)
    if after["action"] == 0:
        return bool(baseline - candidate)
    return any(key[3] == str(after["selected_objective"]) for key in candidate - baseline)


def source_prefix(path, tick):
    side = next(row for row in read(Path(path))["sides"] if row["side"] == 0)
    trace = side["capability_supply"]["observed_delivery"]["source_trace"]
    return [event for event in trace["events"] if event["tick"] < tick]


def operations_hold_scope(probe, request, overrides):
    tick, action, duration = (request[key] for key in ("tick", "action", "hold_ticks"))
    end = probe.get("operations_probe_hold_end")
    if type(end) is not int or not tick < end <= min(tick + duration, WAVES[wave(tick)][1]):
        return False, end
    rows = probe["polls"]["operations"]
    within = [row for row in rows if tick <= row["tick"] < end]
    applied = [row for row in rows if row.get("probe_applied")]
    valid = (bool(within) and applied == within
             and all(row.get("probe_action") == action and row["action"] == action and row["mask"][action]
                     for row in within)
             and all(layer == "operations" and tick <= when < end and chosen == action
                     for layer, when, chosen in overrides))
    return valid, end


def paid_investment_signature(report):
    if "paid_investment_signature" in report:
        return [tuple(row) for row in report["paid_investment_signature"]]
    side = next(row for row in read(Path(report["summary"]["result"]))["sides"] if row["side"] == 0)
    return [(job["definition"], job["spent"].get("metal", 0), job["spent"].get("energy", 0))
            for job in side["jobs"] if any(job["spent"].values())]


def quartermaster_defer_effect(before, after, identity, probe):
    return (before.get("job") is not None and "job" not in after
            and paid_investment_signature(identity) != paid_investment_signature(probe))


def multiwave_objectives_retained(control, altered):
    original, candidate = list(map(tuple, control)), list(map(tuple, altered))
    protected = lambda goal: len(goal) >= 3 and goal[0] == "protect_until" and goal[1] == 0
    factories = {goal for goal in original if protected(goal) and goal[2] == "armlab"}
    return (factories.issubset(candidate) and len(candidate) >= len(original)
            and sum(map(protected, candidate)) >= sum(map(protected, original)))


def compare_probe(identity, probe, request, before):
    layer, tick, action = (request[key] for key in ("layer", "tick", "action"))
    matches = [record for record in probe["polls"][layer] if record["tick"] == tick
               and observation_key(record) == observation_key(before) and record["action"] == action]
    exact = len(matches) == 1 and action != before["baseline"]
    control, altered = (record["summary"] for record in (identity, probe))
    audit_verified = altered["audit"]["disposition"] == "verified"
    prefix = (exact and audit_verified
              and all([row for row in identity["polls"][name] if row["tick"] < tick]
                      == [row for row in probe["polls"][name] if row["tick"] < tick] for name in ACTIONS)
              and source_prefix(control["result"], tick) == source_prefix(altered["result"], tick))
    overrides = [(name, row["tick"], row["action"]) for name, rows in probe["polls"].items()
                 for row in rows if row["action"] != row["baseline"]]
    single_override = overrides == [(layer, tick, action)]
    scope_verified, hold_end = single_override, None
    if layer == "operations" and request.get("hold_ticks") is not None:
        scope_verified, hold_end = operations_hold_scope(probe, request, overrides)
    effective = False
    if prefix and scope_verified and probe["run_valid"]:
        after = matches[0]
        if layer == "strategy":
            effective = strategy_effect(before, after)
        elif layer == "operations":
            if hold_end is None:
                hold_end = min((row["tick"] for arm in (identity, probe) for row in arm["polls"][layer]
                                if row["tick"] > tick), default=tick)
            effective = operations_effect(tick, hold_end, after, identity["paid_consumptions"], probe["paid_consumptions"])
        elif action == 0:
            effective = quartermaster_defer_effect(before, after, identity, probe)
        else:
            effective = after.get("job") in probe["paid_investments"]
    exact_objectives_retained = set(map(tuple, control["successful_objectives"])).issubset(
        map(tuple, altered["successful_objectives"]))
    objectives_retained = multiwave_objectives_retained(control["successful_objectives"], altered["successful_objectives"])
    casualty_delta = altered["casualties"] - control["casualties"]
    control_supply, altered_supply = map(request_retention, (control, altered))
    unserved_request_ids_delta = altered_supply["unserved_request_ids"] - control_supply["unserved_request_ids"]
    unserved_revisions_delta = altered_supply["unserved_revisions"] - control_supply["unserved_revisions"]
    return {"layer": layer, "tick": tick, "action": action, "decision": before, "seed": identity["seed"],
            "geometry": identity["geometry"], "split": identity["split"], "case_id": identity["case_id"],
            "exact": exact, "prefix_matches": prefix, "single_override": single_override,
            "probe_scope_verified": scope_verified, "hold_end": hold_end,
            "effective": effective, "audit_verified": audit_verified,
            "gain": altered["score"] - control["score"], "casualty_delta": casualty_delta,
            "unserved_request_ids_delta": unserved_request_ids_delta,
            "unserved_revisions_delta": unserved_revisions_delta, "objectives_retained": objectives_retained,
            "exact_objectives_retained": exact_objectives_retained,
            "eligible": (effective and audit_verified and objectives_retained and casualty_delta <= 0
                         and unserved_request_ids_delta <= 0)}


def alternative_actions(layer, record, *, exhaustive_quartermaster=False):
    mask = record["mask"]
    requires_two_paid = layer == "operations" or (layer == "quartermaster" and not exhaustive_quartermaster)
    if requires_two_paid and sum(mask[1:4]) < 2:
        return []
    return [action for action, legal in enumerate(mask[:4]) if legal and action != record["baseline"]]


def earliest_anchors(records):
    by_observation = defaultdict(dict)
    for name, rows in records.items():
        for row in rows:
            by_observation[observation_key(row)].setdefault(name, row)
    names = sorted(records)
    common = [group for group in by_observation.values() if group.keys() == records.keys()]
    if len(names) >= 3 and common:
        return min(common, key=lambda group: tuple(group[name]["tick"] for name in names)), True
    return {name: rows[0] for name, rows in records.items() if rows}, False


def probe_schedule(reports, *, exhaustive_quartermaster=False, bounded_operations=True, funded_operations=False):
    """Keep exact sibling anchors where possible and sample open production windows."""
    layouts = defaultdict(list)
    for report in reports:
        layouts[report["geometry"]].append(report)
    schedule = []
    for geometry, members in sorted(layouts.items()):
        for layer in ACTIONS:
            def alternatives(row):
                return alternative_actions(layer, row, exhaustive_quartermaster=exhaustive_quartermaster)

            for current_wave in PROBE_WAVES:
                records = {member["case_id"]: sorted(
                    (row for row in member["polls"][layer]
                     if wave(row["tick"]) == current_wave and alternatives(row)
                     and (layer != "operations" or not funded_operations
                          or (row.get("producer_free") is True and row.get("budget_available") is True))),
                    key=lambda row: row["tick"]) for member in members}
                if layer == "quartermaster" and exhaustive_quartermaster:
                    by_case = [{observation_key(row) for row in rows} for rows in records.values()]
                    common = set.intersection(*by_case) if len(by_case) >= 3 else set()
                    for name, rows in sorted(records.items()):
                        for row in rows:
                            for action in alternatives(row):
                                schedule.append({"case_id": name, "layer": layer, "tick": row["tick"], "action": action,
                                                 "geometry": geometry, "wave": current_wave,
                                                 "common_observation": observation_key(row) in common})
                    continue
                groups = [("earliest", *earliest_anchors(records))]
                bounded = layer == "operations" and bounded_operations
                if bounded:
                    available = {name: [row for row in rows if row.get("producer_free") is True]
                                 for name, rows in records.items()}
                    groups.insert(0, ("producer_free", *earliest_anchors(available)))
                choices = {}
                for anchor, selected, shared in groups:
                    for name, record in sorted(selected.items()):
                        tick = record["tick"]
                        for action in alternatives(record):
                            row = choices.setdefault((name, tick, action), {
                                "case_id": name, "layer": layer, "tick": tick, "action": action,
                                "geometry": geometry, "wave": current_wave, "common_observation": False})
                            row["common_observation"] |= shared
                            if bounded:
                                row["hold_ticks"] = OPERATIONS_HOLD_TICKS
                                row["producer_free"] = record.get("producer_free")
                                row.setdefault("anchors", []).append(anchor)
                schedule.extend(choices.values())
    return schedule


def matrix_arm(scenario, arm, probe):
    options = dict(scenario.get("multiwave") or {}, probes=[probe, None])
    return dict(scenario, name=f"{scenario['name']} [{arm}]", multiwave=options)


def run_native_arms(binary, name, case, actors, folder, pins, deadline, expectation):
    folder.mkdir()
    temp = folder / "tmp"
    temp.mkdir()
    env = dict(os.environ, ACH_DATA_ROOT="E:/ach", TMP=str(temp), TEMP=str(temp),
               TMPDIR=str(temp), TEMPDIR=str(temp))

    def launch(argv, logs):
        run_command(argv, logs, deadline, cwd=ROOT, env=env)

    assets = case["assets"]
    expected_inputs = {f"{key}_path": pins[assets[key]] for key in ("map", "catalog")}
    return execute_matrix(
        binary, folder / "matrix", {name: (case["scenario"], expected_inputs)}, actors, launch, [expectation],
        before_execution=lambda: verify_pins({path: pins[path] for path in (binary, *assets.values())}),
        scenario_for_arm=matrix_arm,
    )


def result_record(name, case, summary, scenario, output, *, a3_baseline=False):
    result_path = Path(summary["result"])
    catalog = read(case["assets"]["catalog"])
    report = scan_result(result_path, scenario, catalog, output, summary=summary, a3_baseline=a3_baseline)
    report.update(case_id=name, result_sha256=sha256(result_path), geometry=case["geometry"],
                  seed=case["meta"]["seed"], split=case["meta"]["split"], family=case["meta"]["family"])
    if a3_baseline:
        queue = prepared_objective_jobs(result_path, scenario)
        report["constructor_release_fast"] = fast_constructor_release(report["constructor_release"], scenario, catalog, queue)
        report["layer_valid"] = layer_validity(report)
        if not report["constructor_release_fast"]:
            report["failures"].append("no verified Wave 2 constructor release within 120 ticks of full progress")
            report["layout_valid"] = False
    return report


def collect_command(args):
    manifest = diagnostics_path(args.manifest)
    cases, pins = load_corpus(manifest)
    names = sorted(set(args.case or cases))
    require(all(name in cases for name in names), "case is outside the diagnostic corpus")
    require(all(cases[name]["scenario"].get("temporal_scoring") is not None for name in names),
            "author explicit temporal_scoring before collecting paired score evidence")
    require(len(names) <= args.max_calls and args.seconds > 0 and 1 <= args.workers <= 4,
            "collection exceeds its declared time, call, or concurrency bound")
    binary = args.binary.resolve(strict=True)
    pins[binary] = sha256(binary)
    output = diagnostics_path(args.out)
    output.mkdir()
    deadline = time.time() + args.seconds
    reservation = output / "reservation.json"
    persist(reservation, {"schema": "ach-multiwave-baseline-reservation-v1", "diagnostic_calls": len(names),
                          "qualification_calls": 0, "case_ids": names, "a3": args.a3,
                          "pins": {str(path): digest for path, digest in pins.items()}})

    def collect(name):
        case = cases[name]
        folder = output / name
        scenario = case["scenario"]
        result, receipt = run_native_arms(binary, name, case, {"identity": None}, folder, pins, deadline,
                                          "Exposed schema 2 native census identity baseline")
        report = result_record(name, case, result[name]["identity"], matrix_arm(scenario, "identity", None), folder,
                               a3_baseline=args.a3)
        identity = all(not count["overrides"] for per_layer in report["poll_counts"].values()
                       for count in per_layer.values())
        if not identity:
            report["failures"].append("identity baseline recorded policy overrides")
            report["layout_valid"] = False
        report["native_receipt"] = receipt
        persist(folder / "audit.json", report)
        return {"status": "completed", "report": str(folder / "audit.json"),
                "report_sha256": sha256(folder / "audit.json"), "layout_valid": report["layout_valid"]}

    progress = {}
    with ThreadPoolExecutor(max_workers=args.workers) as pool:
        jobs = {pool.submit(collect, name): name for name in names}
        for future in as_completed(jobs):
            name = jobs[future]
            try:
                progress[name] = future.result()
            except (KeyError, OSError, RuntimeError, ValueError) as error:
                progress[name] = {"status": "incomplete", "reason": str(error)}
            print(f"{name}: {progress[name]}", flush=True)
            persist(output / "progress.json", progress)
    verify_pins(pins)
    ledgers = sorted(output.glob("*/matrix/qualification*.ledger.jsonl"))
    calls = sum(len(path.read_bytes().splitlines()) for path in ledgers)
    require(calls <= len(names), "baseline registration count exceeds the frozen reservation")
    persist(output / "census-baselines.json", {"schema": BASELINE_SCHEMA, "cases": progress,
                "manifest_sha256": pins[manifest], "binary_sha256": pins[binary],
                "reservation_sha256": sha256(reservation), "diagnostic_calls": calls,
                "qualification_calls": 0, "a3": args.a3,
                "native_ledgers": {str(path): sha256(path) for path in ledgers}})
    return 0 if all(case.get("layout_valid") for case in progress.values()) else 1


def load_baselines(path, manifest_sha256, cases, *, layer=None):
    baseline = read(path)
    require(baseline["schema"] == BASELINE_SCHEMA and baseline["manifest_sha256"] == manifest_sha256
            and baseline["qualification_calls"] == 0, "baseline receipt does not match this exposed corpus")
    reports, pins = {}, {path: sha256(path)}
    for name, record in baseline["cases"].items():
        case = cases[name]
        if record["status"] == "completed" and (record["layout_valid"] or layer is not None):
            report = diagnostics_path(Path(record["report"]))
            require(sha256(report) == record["report_sha256"], f"baseline report changed: {name}")
            audit = read(report)
            require(audit["layout_valid"] == record["layout_valid"] and audit["case_id"] == name
                    and audit["geometry"] == case["geometry"]
                    and all(audit[key] == case["meta"][key] for key in ("family", "seed", "split")),
                    f"baseline metadata differs: {name}")
            if not audit["run_valid"]:
                require(layer is not None, f"baseline telemetry is invalid: {name}")
                continue
            if layer is None:
                require(not baseline.get("a3") or audit.get("constructor_release_fast") is True,
                        f"A3 case lacks a fast Wave 2 constructor release: {name}")
            elif not layer_validity(audit)[layer]:
                continue
            score = audit["summary"]["score"]
            require(type(score) in (int, float) and math.isfinite(score),
                    f"baseline has no finite scorer result: {name}")
            native = diagnostics_path(Path(audit["summary"]["result"]))
            require(sha256(native) == audit["result_sha256"], f"baseline result changed: {name}")
            reports[name] = audit
            pins.update({report: record["report_sha256"], native: audit["result_sha256"]})
    return reports, baseline, pins


def a3_development_floor(pilot_results, blocked_family):
    require(blocked_family in FAMILIES, "unknown fallback terrain family")
    pilots = [row for row in pilot_results.values() if row["family"] == blocked_family]
    require(0 < len(pilots) <= 6 and all(row["status"] == "completed"
            and row["layout_valid"] is False and row["operations_multiobjective"] < 10 for row in pilots),
            "the fallback terrain family needs one to six completed pilots that all missed multi-objective overlap")
    return 2


def select_probe_cohort(cases, reports, splits, provisional, *, floor=3, a3=False):
    require(type(provisional) is bool and type(splits) is list and splits
            and all(type(split) is str for split in splits) and len(set(splits)) == len(splits),
            "probe plan requires explicit, unique split selections")
    if provisional:
        require(splits == ["scout"], "provisional probe plans are scout-only")
    else:
        require(set(splits) <= {"development", "training"},
                "scout probes require explicit provisional mode")

    layouts = defaultdict(list)
    for name, case in cases.items():
        if case["meta"]["split"] in splits:
            layouts[case["geometry"]].append(name)
    complete = defaultdict(lambda: defaultdict(list))
    for names in layouts.values():
        families = {cases[name]["meta"]["family"] for name in names}
        source_splits = {cases[name]["meta"]["split"] for name in names}
        seeds = {cases[name]["meta"]["seed"] for name in names}
        require(len(families) == len(source_splits) == 1 and len(seeds) == len(names),
                "each probe geometry must identify one family and split with independent sibling seeds")
        if len(names) >= (1 if provisional else 3) and all(name in reports for name in names):
            complete[next(iter(source_splits))][next(iter(families))].append(names)

    cohort = []
    for split in splits:
        families = complete[split]
        if split == "development":
            floor_label = {2: "two", 3: "three"}[floor]
            if a3 or floor == 2:
                minimum_geometries = 2 * floor
                require(len(families) >= floor and sum(map(len, families.values())) >= minimum_geometries,
                        f"A3 development probes require {minimum_geometries} complete geometries across "
                        f"at least {floor_label} terrain families")
            else:
                families = {family: layouts for family, layouts in families.items() if len(layouts) >= 2}
                require(len(families) >= floor,
                        f"development probes require {floor_label} terrain families with two complete geometries each")
        require(families, f"no complete {split} sibling cohorts have verified controls")
        cohort.extend(name for layouts in families.values() for siblings in layouts for name in siblings)
    return sorted(cohort)


def probe_plan_floor(cases, baseline, fallback_family):
    if fallback_family is None:
        return 3
    require(baseline.get("a3") is True, "fallback requires the post-fix A3 baseline corpus")
    pilot_results = {}
    for name, record in baseline["cases"].items():
        case = cases[name]["meta"]
        if case["family"] != fallback_family or case.get("a3_pilot") is not True:
            continue
        overlap = None
        if record["status"] == "completed":
            path = diagnostics_path(Path(record["report"]))
            require(sha256(path) == record["report_sha256"], f"pilot report changed: {name}")
            audit = read(path)
            require(audit["case_id"] == name and audit["family"] == fallback_family
                    and audit["seed"] == case["seed"] and audit["layout_valid"] == record["layout_valid"],
                    f"pilot report does not match the A3 corpus: {name}")
            overlap = audit["late_polls"]["operations_multiobjective"]
        pilot_results[name] = dict(record, family=case["family"], operations_multiobjective=overlap)
    return a3_development_floor(pilot_results, fallback_family)


def census_schedule(controls, a3):
    funded = any("budget_available" in row for control in controls for row in control["polls"]["operations"])
    return probe_schedule(controls, exhaustive_quartermaster=a3, bounded_operations=a3, funded_operations=funded)


def locked_probe_inputs(cases, reports, plan, baseline=None):
    baseline = baseline or {}
    a3 = baseline.get("a3", False)
    floor = probe_plan_floor(cases, baseline, plan.get("fallback_family"))
    names = select_probe_cohort(cases, reports, plan["splits"], plan["provisional"], floor=floor, a3=a3)
    require(plan["valid_case_ids"] == names, "probe plan differs from its locked cohort")
    controls = [reports[name] for name in names]
    schedule = census_schedule(controls, a3)
    if plan.get("layer"):
        schedule = [item for item in schedule if item["layer"] == plan["layer"]]
    require(plan["schedule"] == schedule, "probe schedule differs from its verified controls")
    return controls, schedule


def plan_command(args):
    manifest = diagnostics_path(args.manifest)
    cases, pins = load_corpus(manifest)
    baselines_path = diagnostics_path(args.baselines)
    reports, baseline, _ = load_baselines(baselines_path, pins[manifest], cases, layer=args.layer)
    require(args.fallback_family is None or "development" in args.split, "fallback requires development probes")
    floor = probe_plan_floor(cases, baseline, args.fallback_family)
    a3 = baseline.get("a3", False)
    complete = select_probe_cohort(cases, reports, args.split, args.provisional, floor=floor, a3=a3)
    schedule = census_schedule([reports[name] for name in complete], a3)
    if args.layer:
        schedule = [item for item in schedule if item["layer"] == args.layer]
    require(0 < len(schedule) <= args.max_calls, "no diagnostic probes, or plan exceeds its declared call bound")
    out = diagnostics_path(args.out)
    require(not out.exists(), f"diagnostic plan already exists: {out}")
    persist(out, {"schema": PROBE_PLAN_SCHEMA, "schedule": schedule,
                  "manifest_sha256": pins[manifest], "baselines_sha256": sha256(baselines_path),
                  "binary_sha256": baseline["binary_sha256"], "splits": args.split,
                  "provisional": args.provisional, "fallback_family": args.fallback_family, "layer": args.layer,
                  "valid_case_ids": complete, "diagnostic_calls": len(schedule), "qualification_calls": 0})
    print(f"planned {len(schedule)} calls on {len(complete)} verified baselines")
    return 0


def measured_headroom(cases, measured, planned):
    metrics = headroom(cases, measured)
    require(len(measured) <= len(planned), "measured probes exceed the locked schedule")
    metrics["planned_probes"] = len(planned)
    metrics["unmeasured_probes"] = len(planned) - len(measured)
    metrics["effective_probes"] = sum(row["effective"] for row in measured)
    metrics["probes_with_extra_unserved_request_ids"] = sum(row["unserved_request_ids_delta"] > 0 for row in measured)
    metrics["probes_with_extra_unserved_revisions"] = sum(row["unserved_revisions_delta"] > 0 for row in measured)
    metrics["planned_common_observation_geometries"] = len(
        {row["geometry"] for row in planned if row["common_observation"]})
    return metrics


def census_metrics(reports, rows, schedule):
    sections = {}
    for split in sorted({report["split"] for report in reports}):
        cases = [report for report in reports if report["split"] == split]
        case_ids = {report["case_id"] for report in cases}
        constructors = [report["constructor_release"] for report in cases
                        if report["constructor_release"]["observed"]]
        layers = {}
        for layer in ACTIONS:
            measured = [row for row in rows if row["layer"] == layer and row["split"] == split]
            planned = [row for row in schedule if row["layer"] == layer and row["case_id"] in case_ids]
            metrics = measured_headroom(cases, measured, planned)
            metrics["baseline_polls"] = {name: {field: sum(report["poll_counts"][layer][name][field]
                                                       for report in cases)
                                              for field in ("polls", "free", "multiobjective", "colegal_polls")}
                                         for name in WAVES}
            metrics["colegal"] = {name: dict(sum((Counter(report["poll_counts"][layer][name]["colegal"])
                                                   for report in cases), Counter())) for name in WAVES}
            metrics["by_wave"] = {
                name: measured_headroom(cases, [row for row in measured if wave(row["tick"]) == name],
                                        [row for row in planned if row["wave"] == name])
                for name in PROBE_WAVES
            }
            layers[layer] = metrics
        by_wave = {name: sum(any(release["wave"] == name for release in row["releases"]) for row in constructors)
                   for name in WAVES}
        sections[split] = {"layers": layers, "case_count": len(cases),
                           "release_trace_coverage": len(constructors),
                           "constructor_releases_observed": sum(bool(row["releases"]) for row in constructors),
                           "constructor_releases_by_wave": by_wave}
    return sections


def persist_census_table(path, sections, *, provisional=False):
    lines = ["# Schema 2 native headroom census", "",
             "The ceilings use measured, verified forced alternatives and fall back to identity where evidence is missing.", ""]
    if provisional:
        lines.extend(["Provisional scout evidence. Development cohort requirements apply separately.", ""])
    for split, section in sections.items():
        lines.extend([f"## {split.title()}", ""])
        for name in PROBE_WAVES:
            lines.extend([f"### {name.replace('wave', 'Wave ')}", "",
                          "| Layer | Free / total polls | Co-legal / total polls | Multi-objective polls | Effective probes | Delivery verified / planned | Unmeasured | Geometries with planned shared observations |",
                          "| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |"])
            for layer, data in section["layers"].items():
                wave_polls = data["baseline_polls"][name]
                measured = data["by_wave"][name]
                total = wave_polls["polls"]
                multiobjective = wave_polls["multiobjective"] if layer == "operations" else ""
                lines.append(f"| {layer.title()} | {wave_polls['free']}/{total} | "
                             f"{wave_polls['colegal_polls']}/{total} | {multiobjective} | {measured['effective_probes']} | "
                             f"{measured['audit_verified']}/{measured['planned_probes']} | "
                             f"{measured['unmeasured_probes']} | {measured['planned_common_observation_geometries']} |")
            lines.append("")
        lines.extend(["### Headroom across both late waves", "",
                      "| Layer | Per-case ceiling | Mean worst sibling seed | Positive replicated geometries | Geometries at ≥ +0.08 | Eligible shared support | No measured shared support | Extra unserved request IDs | Extra unserved revisions |",
                      "| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |"])
        for name, data in section["layers"].items():
            lines.append(f"| {name.title()} | {data['per_case_ceiling']:+.5f} | "
                         f"{data['worst_seed_consistent_ceiling']:+.5f} | "
                         f"{data['positive_replicated_geometries']} | {data['geometries_at_0_08']} | "
                         f"{data['replicated_geometries_with_eligible_support']} | "
                         f"{data['replicated_geometries_without_measured_support']} | "
                         f"{data['probes_with_extra_unserved_request_ids']} | "
                         f"{data['probes_with_extra_unserved_revisions']} |")
        lines.extend(["", "The last two columns count probes with increases over their matched identity runs."])
        releases = section["constructor_releases_by_wave"]
        lines.extend(["", f"Native constructor release observed in {section['constructor_releases_observed']} "
                      f"of {section['release_trace_coverage']} runs with complete release-product coverage "
                      f"across {section['case_count']} cases. Wave 2 had releases in {releases['wave2']} runs "
                      f"and Wave 3 had releases in {releases['wave3']} runs.", ""])
    path.write_text("\n".join(lines), encoding="utf-8")


def probe_command(args):
    manifest, baseline_path, plan_path = map(diagnostics_path, (args.manifest, args.baselines, args.plan))
    cases, pins = load_corpus(manifest)
    plan = read(plan_path)
    reports, baseline, baseline_pins = load_baselines(baseline_path, pins[manifest], cases, layer=plan.get("layer"))
    binary = args.binary.resolve(strict=True)
    binary_sha = sha256(binary)
    require(plan["schema"] == PROBE_PLAN_SCHEMA and plan["manifest_sha256"] == pins[manifest]
            and plan["baselines_sha256"] == baseline_pins[baseline_path]
            and plan["binary_sha256"] == baseline["binary_sha256"] == binary_sha
            and plan["qualification_calls"] == 0, "probe plan is outside the pinned diagnostic campaign")
    controls, schedule = locked_probe_inputs(cases, reports, plan, baseline)
    require(0 < len(schedule) == plan["diagnostic_calls"] <= args.max_calls
            and args.seconds > 0 and 1 <= args.workers <= 4, "probe collection exceeds its declared bounds")
    pins.update(baseline_pins)
    pins.update({plan_path: sha256(plan_path), binary: binary_sha})
    output = diagnostics_path(args.out)
    output.mkdir()
    deadline = time.time() + args.seconds
    reservation = output / "reservation.json"
    persist(reservation, {"schema": "ach-multiwave-probe-reservation-v1", "diagnostic_calls": len(schedule),
                          "qualification_calls": 0, "pins": {str(path): digest for path, digest in pins.items()}})

    def collect(index, item):
        name, layer, tick, action = (item[key] for key in ("case_id", "layer", "tick", "action"))
        case = cases[name]
        identity = reports[name]
        anchors = [record for record in identity["polls"][layer] if record["tick"] == tick
                   and action in alternative_actions(layer, record, exhaustive_quartermaster=baseline.get("a3", False))]
        require(len(anchors) == 1, "probe requires a unique control poll at the authored tick")
        folder = output / f"probe-{index:04d}"
        arm = f"{layer}-{tick}-{action}"
        probe = {"layer": layer, "tick": tick, "action": action}
        if "hold_ticks" in item:
            probe["hold_ticks"] = item["hold_ticks"]
        result, receipt = run_native_arms(binary, name, case, {arm: probe}, folder, pins, deadline,
                                         "Exposed schema 2 forced census alternative")
        report = result_record(name, case, result[name][arm], matrix_arm(case["scenario"], arm, probe), folder)
        comparison = compare_probe(identity, report, item, anchors[0])
        report.update(native_receipt=receipt, comparison=comparison)
        persist(folder / "audit.json", report)
        comparison.update(report=str(folder / "audit.json"), report_sha256=sha256(folder / "audit.json"))
        return comparison

    rows, failed = {}, {}
    with ThreadPoolExecutor(max_workers=args.workers) as pool:
        jobs = {pool.submit(collect, index, item): (index, item) for index, item in enumerate(schedule, 1)}
        for future in as_completed(jobs):
            index, item = jobs[future]
            try:
                rows[index] = future.result()
                disposition = f"eligible={rows[index]['eligible']} effective={rows[index]['effective']}"
            except (KeyError, OSError, RuntimeError, ValueError) as error:
                failed[index] = dict(item, reason=str(error))
                disposition = f"incomplete: {error}"
            print(f"probe {index}/{len(schedule)} {disposition}", flush=True)
            persist(output / "progress.json", {"completed": rows, "failed": failed})
    verify_pins(pins)
    ledgers = sorted(output.glob("*/matrix/qualification*.ledger.jsonl"))
    calls = sum(len(path.read_bytes().splitlines()) for path in ledgers)
    require(calls <= len(schedule), "probe registrations exceed the frozen reservation")
    sections = census_metrics(controls, list(rows.values()), schedule)
    persist(output / "census.json", {"schema": "ach-multiwave-native-census-v1", "metrics": sections,
                "provisional": plan["provisional"],
                "complete": not failed, "completed": rows, "failed": failed,
                "reservation_sha256": sha256(reservation), "diagnostic_calls": calls,
                "qualification_calls": 0, "native_ledgers": {str(path): sha256(path) for path in ledgers}})
    persist_census_table(output / "CENSUS.md", sections, provisional=plan["provisional"])
    return 1 if failed else 0


def audit_command(args):
    cases, _ = load_corpus(diagnostics_path(args.manifest))
    case = cases[args.case]
    result = diagnostics_path(args.result)
    output = diagnostics_path(args.out)
    scenario = read(diagnostics_path(args.scenario)) if args.scenario else case["scenario"]
    require(scenario["seed"] == case["meta"]["seed"], "result scenario seed does not match corpus")
    output.mkdir()
    report = scan_result(result, scenario, read(case["assets"]["catalog"]), output)
    report.update(case_id=args.case, result_sha256=sha256(result), geometry=case["geometry"],
                  seed=case["meta"]["seed"], split=case["meta"]["split"], family=case["meta"]["family"])
    persist(output / "audit.json", report)
    print(f"{args.case}: {'validated' if report['layout_valid'] else ', '.join(report['failures'])}")
    return 0 if report["layout_valid"] else 1


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    audit = commands.add_parser("audit", help="audit an existing full native diagnostic run")
    for flag in ("manifest", "result", "out"):
        audit.add_argument(f"--{flag}", required=True, type=Path)
    audit.add_argument("--case", required=True)
    audit.add_argument("--scenario", type=Path, help="scenario consumed by a diagnostic matrix arm")
    audit.set_defaults(func=audit_command)
    collect = commands.add_parser("collect", help="run pinned exposed identity controls")
    for flag in ("manifest", "binary", "out"):
        collect.add_argument(f"--{flag}", required=True, type=Path)
    collect.add_argument("--case", action="append", help="limit to one or more named diagnostic cases")
    collect.add_argument("--a3", action="store_true", help="require native Wave 2 constructor release within 120 ticks")
    collect.add_argument("--max-calls", type=int, required=True)
    collect.add_argument("--seconds", type=int, required=True)
    collect.add_argument("--workers", type=int, default=1)
    collect.set_defaults(func=collect_command)
    plan = commands.add_parser("plan", help="freeze bounded alternatives from verified baselines")
    for flag in ("manifest", "baselines", "out"):
        plan.add_argument(f"--{flag}", required=True, type=Path)
    plan.add_argument("--split", action="append", choices=("scout", "training", "development"), required=True)
    plan.add_argument("--provisional", action="store_true", help="permit a scout-only diagnostic plan")
    plan.add_argument("--layer", choices=sorted(ACTIONS), help="select controls and probes for one layer")
    plan.add_argument("--fallback-family", choices=sorted(FAMILIES),
                      help="use the two-family A3 floor with pinned overlap failures from this pilot family")
    plan.add_argument("--max-calls", type=int, required=True)
    plan.set_defaults(func=plan_command)
    probes = commands.add_parser("probe", help="run the frozen alternatives and write census metrics")
    for flag in ("manifest", "baselines", "plan", "binary", "out"):
        probes.add_argument(f"--{flag}", required=True, type=Path)
    probes.add_argument("--max-calls", type=int, required=True)
    probes.add_argument("--seconds", type=int, required=True)
    probes.add_argument("--workers", type=int, default=1)
    probes.set_defaults(func=probe_command)
    args = parser.parse_args(argv)
    try:
        return args.func(args)
    except (KeyError, OSError, RuntimeError, ValueError) as error:
        print(error, file=sys.stderr)
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
