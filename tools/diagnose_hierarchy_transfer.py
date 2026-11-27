"""Compare archived native selector decisions with sandbox observations and outcomes."""

from __future__ import annotations

import argparse
from collections import Counter
from itertools import combinations
import math
from pathlib import Path
from statistics import median
import struct

if __package__:
    from .ach_hierarchical_grounding import read, sha256
    from .overnight_fixed_training import persist
else:
    from ach_hierarchical_grounding import read, sha256
    from overnight_fixed_training import persist


DELIVERY_STAGES = ("mission", "admission", "payment", "production", "release", "join",
                   "arrival", "effect")


def f32(value):
    return struct.unpack("<f", struct.pack("<f", value))[0]


def legal_margins(actor, decision):
    inputs, mask = decision["inputs"], decision["mask"]
    width = len(actor["input_names"]) + 1
    actions = actor["action_names"]
    if (actor["hidden"] != 0 or len(inputs) + 1 != width or len(mask) != len(actions)
            or len(actor["parameters"]) != width * len(actions) or not mask[0]):
        raise ValueError("unsupported linear selector or malformed observation")
    values = [1.0, *(f32(value) for value in inputs)]
    params = list(map(f32, actor["parameters"]))
    logits = [math.fsum(x * weight for x, weight in zip(values, params[i:i + width]))
              for i in range(0, len(params), width)]
    return {action: logits[index] - logits[0] for index, action in enumerate(actions)
            if mask[index] and index != 0}


def feature_distribution(names, rows):
    if not rows:
        return None
    if any(len(row["inputs"]) != len(names) for row in rows):
        raise ValueError("selector observation width changed")
    return {name: [min(column), median(column), max(column)]
            for name, column in zip(names, zip(*(row["inputs"] for row in rows)))}


def investment_choice_coverage(actions, rows):
    legal = Counter()
    pairs = Counter()
    free = 0
    colegal = 0
    for row in rows:
        mask = row["mask"]
        if len(mask) != len(actions) or not mask[0]:
            raise ValueError("invalid Quartermaster action mask")
        available = [action for action, allowed in zip(actions[1:], mask[1:]) if allowed]
        free += bool(available)
        colegal += len(available) > 1
        legal.update(available)
        pairs.update("+".join(pair) for pair in combinations(available, 2))
    return {"decisions": len(rows), "free_decisions": free, "colegal_decisions": colegal,
            "legal_offers_by_class": dict(legal), "colegal_pairs": dict(pairs)}


def quartermaster_summary(actor, rows, cases):
    names = actor["input_names"]
    if len(names) != 51:
        raise ValueError("expected 51 Quartermaster features")
    actions = actor["action_names"]
    turret = actions.index("llt")
    free = [row for row in rows if sum(row["mask"]) > 1]
    turret_rows = [row for row in free if row["mask"][turret]]
    margins = [legal_margins(actor, row) for row in free]
    return {
        **investment_choice_coverage(actions, rows),
        "menu_sizes": dict(Counter(sum(row["mask"]) for row in rows)),
        "teacher_disagreements": sum(row["action"] != row["teacher_action"] for row in rows),
        "legal_turret_offers": len(turret_rows),
        "deferred_turret_offers": sum(row["action"] == 0 for row in turret_rows),
        "first_legal_turrets": cases,
        "free_feature_min_median_max": feature_distribution(names, free),
        "turret_feature_min_median_max": feature_distribution(names, turret_rows),
        "legal_logit_margin_min_median_max": {
            action: [min(values), median(values), max(values)]
            for action in actions[1:]
            if (values := [row[action] for row in margins if action in row])
        },
    }


def operations_summary(baseline, learned, case_scores):
    base_events, learned_events = baseline["events"], learned["events"]
    if any(trace.get("overflow") for trace in (baseline, learned)):
        raise ValueError("Operations trace overflowed")

    def by_type(events, kind):
        return [event for event in events if event["kind"] == kind]

    policies = [row["fact"] for row in by_type(learned_events, "policy")]
    overrides = [row for row in policies if row["action"] != row["teacher_action"]]
    before_objectives, after_objectives = [
        Counter(map(tuple, score["successful_objectives"])) for score in case_scores
    ]
    return {
        "decisions": len(policies),
        "free_decisions": sum(sum(row["mask"]) > 1 for row in policies),
        "overrides": [{key: row[key] for key in ("tick", "action", "teacher_action", "mask",
                                                  "selected_objective", "applies_override")}
                      for row in overrides],
        "delivery_stages": {
            stage: {"baseline": len(before), "learned": len(after), "identical": before == after}
            for stage in DELIVERY_STAGES
            for before, after in [(by_type(base_events, stage), by_type(learned_events, stage))]
        },
        "score_delta": case_scores[1]["score"] - case_scores[0]["score"],
        "objective_delta": sum(after_objectives.values()) - sum(before_objectives.values()),
        "lost_objectives": list((before_objectives - after_objectives).elements()),
        "gained_objectives": list((after_objectives - before_objectives).elements()),
    }


def sandbox_comparison(path, report, actor, *, calibrated):
    capture = read(path)
    if (capture["schema"] != "ach-quartermaster-sandbox-observations-v1"
            or capture["native_calls"] != 0
            or capture["input_names"] != actor["input_names"]
            or capture["action_names"] != actor["action_names"]
            or any(capture[key] != report[key] for key in (
                "actor_sha256", "armada_catalog_sha256", "fixture_manifest_sha256"))
            or capture["holdout_seed"] != report["holdout"]["seed"]
            or capture["training_seed"] != report["training"]["seed"]):
        raise ValueError(f"sandbox capture differs from the archived fit: {path}")
    expected = report["reward_contract"] + ("-native-llt" if calibrated else "")
    if (capture["reward_contract"] != expected
            or not calibrated and capture["candidate"] != report["holdout"]["candidate"]):
        raise ValueError(f"sandbox capture did not reproduce the declared contract: {path}")
    return {"path": str(path), "sha256": sha256(path), "candidate": capture["candidate"],
            "reward_contract": expected,
            **quartermaster_summary(actor, capture["observations"], [])}


def analyze_attempt(attempt, sandbox_path=None, calibrated_path=None):
    qm_path = attempt / "sandbox/quartermaster/actor.json"
    actor = read(qm_path)
    report = read(attempt / "sandbox/quartermaster/report.json")
    if sha256(qm_path) != report["actor_sha256"]:
        raise ValueError(f"Quartermaster actor pin mismatch: {attempt}")
    matrix = read(attempt / "grounding/report.json")["cases"]
    quartermaster = {}
    operations = {}
    for arm in ("baseline", "quartermaster", "both"):
        observations = []
        first_offers = []
        turret = actor["action_names"].index("llt")
        for case in sorted(matrix):
            side = read(attempt / "grounding" / case / arm / "native/result.json")["sides"][0]
            rows = side["investment_decisions"]
            observations.extend(rows)
            first = next((row for row in rows if row["mask"][turret]), None)
            if first is not None:
                first_offers.append({"case": case, "tick": first["tick"], "action": first["action"],
                                     "mask": first["mask"], "job": first.get("job"),
                                     "candidate_logit_minus_defer": legal_margins(actor, first)["llt"]})
        quartermaster[arm] = quartermaster_summary(actor, observations, first_offers)
    for case, scores in sorted(matrix.items()):
        case_path = attempt / "grounding" / case
        baseline = read(case_path / "baseline/delivery-source-trace.json")
        operations[case] = {
            arm: operations_summary(baseline, read(case_path / arm / "delivery-source-trace.json"),
                                    (scores["baseline"], scores[arm]))
            for arm in ("operations", "both")
        }
    return {
        "quartermaster_actor_sha256": report["actor_sha256"],
        "quartermaster_training_seed": report["training"]["seed"],
        "quartermaster_native": quartermaster,
        "quartermaster_sandbox": (sandbox_comparison(sandbox_path, report, actor, calibrated=False)
                                  if sandbox_path is not None else None),
        "quartermaster_calibrated_sandbox": (
            sandbox_comparison(calibrated_path, report, actor, calibrated=True)
            if calibrated_path is not None else None),
        "quartermaster_sandbox_holdout": {name: report["holdout"][name]
                                           for name in ("candidate", "teacher")},
        "operations_native": operations,
    }


def admission_schedule(trace, horizon, forecast, step_ticks=150, *, observed_effects=False):
    """Map paid admissions to tabletop polls, bound arrivals and optional scoped effects."""
    events = trace["events"]
    if trace.get("overflow"):
        raise ValueError("cannot calibrate from truncated delivery events")
    defended = {}
    missions = {}
    for event in events:
        if event["kind"] != "mission":
            continue
        fact = event["fact"]
        order = fact["order"]
        if order["kind"] == "defend":
            objective = fact["objective"]
            if objective not in defended and len(defended) < 2:
                defended[objective] = ("defend_primary", "defend_secondary")[len(defended)]
            slot = defended.get(objective)
        else:
            slot = "raid" if order["kind"] == "raid" else None
        missions[order["id"], order["revision"]] = slot
    paid = {event["fact"]["job"] for event in events if event["kind"] == "payment"}
    arrivals = {}
    effects = {}
    for event in events:
        if event["kind"] == "arrival" and event["fact"]["ready_for_request"]:
            arrivals.setdefault(event["fact"]["job"], []).append(event)
        if observed_effects and event["kind"] == "effect":
            effects.setdefault(event["fact"]["job"], []).append(event)

    def delay(admitted_at, observed_at):
        return (observed_at - admitted_at + step_ticks - 1) // step_ticks

    schedule = {}
    for event in events:
        if event["kind"] != "admission" or event["fact"]["job"] not in paid:
            continue
        fact = event["fact"]
        binding = fact["binding"]
        key = binding["mission"]
        slot = missions.get((key["id"], key["revision"]))
        step = (event["tick"] + step_ticks - 1) // step_ticks
        if slot is None or step + forecast >= horizon:
            continue
        ready = next((row for row in arrivals.get(fact["job"], [])
                      if row["fact"]["binding"] == binding
                      and event["tick"] < row["tick"] < binding["expires"]), None)
        outcome = "no_ready_assembly"
        if ready is not None:
            ready_after = delay(event["tick"], ready["tick"])
            outcome = {"ready_after": ready_after}
            if observed_effects:
                assembly = ready["fact"]["assembly"]
                effect_after = None
                for effect in effects.get(fact["job"], []):
                    native = effect["fact"]["contribution"]["native"]
                    if (native["source"] == assembly["scope"]["unit"]
                            and assembly["tick"] < native["tick"] < binding["expires"]
                            and ready["tick"] <= effect["tick"]):
                        effect_after = delay(event["tick"], effect["tick"])
                        break
                outcome = {"ready_then_effect": {"ready_after": ready_after, "effect_after": effect_after}}
        schedule.setdefault(step, {}).setdefault(slot, {
            "objective": slot, "forecast_steps": forecast, "outcome": outcome,
        })
    return [{"step": step, "offers": list(offers.values())} for step, offers in sorted(schedule.items())]


def freeze_admission_calibration(attempts, original, out, *, observed_effects=False):
    calibration = read(original)
    schedules = []
    pins = {}
    for attempt in attempts:
        for name in sorted(read(attempt / "grounding/report.json")["cases"]):
            baseline = attempt / "grounding" / name / "baseline"
            audit = baseline / "delivery-audit.json"
            if read(audit)["disposition"] != "verified":
                raise ValueError(f"unverified archived delivery audit: {audit}")
            source = baseline / "delivery-source-trace.json"
            schedule = admission_schedule(read(source), calibration["horizon_steps"],
                                          calibration["forecast_steps"], observed_effects=observed_effects)
            if not schedule:
                raise ValueError(f"no proven funded admissions in {source}")
            pins[str(source)] = sha256(source)
            pins[str(audit)] = sha256(audit)
            schedules.append(schedule)
    calibration["admission_schedules"] = schedules
    persist(out, calibration)
    offers = [offer["outcome"] for schedule in schedules for step in schedule for offer in step["offers"]]
    observed = [outcome["ready_then_effect"] for outcome in offers
                if isinstance(outcome, dict) and "ready_then_effect" in outcome]
    persist(out.with_suffix(".receipt.json"), {
        "calibration_sha256": sha256(out), "forecast_base_sha256": sha256(original),
        "step_ticks": 150, "sources": pins, "schedules": len(schedules),
        "funded_offers": len(offers),
        "method": "verified baseline paid admissions with a forecast inside the horizon and matching bound arrival",
        **({"observed_assemblies": len(observed),
            "observed_scoped_effects": sum(o["effect_after"] is not None for o in observed)}
           if observed_effects else {}),
    })


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--attempt", type=Path, action="append", required=True)
    parser.add_argument("--sandbox-observations", type=Path, action="append")
    parser.add_argument("--calibrated-observations", type=Path, action="append")
    parser.add_argument("--forecast-base", type=Path)
    parser.add_argument("--freeze-admissions", type=Path)
    parser.add_argument("--observed-effects", action="store_true",
                        help="retain the first scoped native effect separately from ready assembly")
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    captures = args.sandbox_observations or [None] * len(args.attempt)
    calibrated = args.calibrated_observations or [None] * len(args.attempt)
    if len(captures) != len(args.attempt) or len(calibrated) != len(args.attempt):
        parser.error("provide one sandbox capture per archived attempt")
    if args.out.exists():
        parser.error("diagnostic report already exists")
    if bool(args.forecast_base) != bool(args.freeze_admissions):
        parser.error("provide both the prior forecast calibration and the new admission output")
    if args.observed_effects and not args.freeze_admissions:
        parser.error("--observed-effects requires --freeze-admissions")
    if args.freeze_admissions and (args.freeze_admissions.exists()
                                   or args.freeze_admissions.with_suffix(".receipt.json").exists()):
        parser.error("admission calibration output already exists")
    persist(args.out, {"schema": "ach-hierarchy-transfer-diagnostic-v1", "attempts": {
        path.name: analyze_attempt(path, capture, fixed)
        for path, capture, fixed in zip(args.attempt, captures, calibrated)
    }})
    if args.freeze_admissions:
        freeze_admission_calibration(args.attempt, args.forecast_base, args.freeze_admissions,
                                     observed_effects=args.observed_effects)


if __name__ == "__main__":
    main()
