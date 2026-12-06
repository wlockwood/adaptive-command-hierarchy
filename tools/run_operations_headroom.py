"""Execute the preregistered exposed Operations counterfactual protocol."""
import argparse
from copy import deepcopy
import json
import os
from pathlib import Path
import time

from tools import ach_multiwave_census as census
from tools.run_strategy_decision_diagnostic import parity_runs


def first_anchor(polls):
    return min((p for p in polls if p["tick"] < 16500 and p.get("budget_available") is True
                and p.get("producer_free") is True and sum(p["mask"][1:4]) >= 2),
               key=lambda p: p["tick"], default=None)


def physical_projection(raw):
    """Retain physical outcomes and delivery evidence, excluding probe telemetry."""
    result = {key: deepcopy(raw.get(key)) for key in
              ("seed", "ticks", "issued_actions", "rejected_actions", "samples", "referee", "release_trace")}
    result["sides"] = []
    for side in raw["sides"]:
        value = deepcopy(side)
        value.pop("macro_strategy", None)
        trace = ((value.get("capability_supply") or {}).get("observed_delivery") or {}).get("source_trace")
        if trace:
            trace["events"] = [event for event in trace["events"] if event["kind"] != "policy"]
        result["sides"].append(value)
    return result


def lens(base, changed, baseline_factories, changed_factories):
    before = {json.dumps(x, sort_keys=True) for x in base["successful_objectives"]}
    after = {json.dumps(x, sort_keys=True) for x in changed["successful_objectives"]}
    lost, gained = sorted(before - after), sorted(after - before)
    casualty = changed["casualty_metal"] - base["casualty_metal"]
    gain = changed["score"] - base["score"]
    intact = bool(baseline_factories) and baseline_factories.issubset(changed_factories)
    return {"score_delta": gain, "casualty_metal_delta": casualty,
            "lost_objectives": [json.loads(x) for x in lost], "gained_objectives": [json.loads(x) for x in gained],
            "net_objective_delta": len(gained) - len(lost), "friendly_factories_survive": intact,
            "strict_pareto": intact and not lost and casualty <= 0,
            "tradeoff_positive": intact and len(gained) > len(lost) and gain > 0}


def factories(raw):
    side = next(row for row in raw["sides"] if row["side"] == 0)
    return {unit["id"] if "id" in unit else unit["unit"] for unit in side["units"]
            if unit["role"] == "factory" and unit["active"] and unit["health"] > 0}


def paid_after(raw, tick):
    side = next(row for row in raw["sides"] if row["side"] == 0)
    events = side["capability_supply"]["observed_delivery"]["source_trace"]["events"]
    paid = {e["fact"]["job"]: e["tick"] for e in events if e["kind"] == "payment"}
    return [{"tick": e["tick"], "payment_tick": paid[e["fact"]["job"]], **e["fact"]}
            for e in events if e["kind"] == "admission" and e["tick"] >= tick and e["fact"]["job"] in paid]


def signature(row):
    if row is None:
        return None
    return (row["producer"], row["definition"], row["platoon"],
            row["binding"]["mission"]["id"], row["binding"]["mission"]["revision"])


def paid_within_hold(raw, anchor):
    if anchor is None:
        return None
    tick = anchor["tick"]
    end = min(tick + 600, 6000 if tick < 6000 else 12000 if tick < 12000 else 16500)
    return next((job for job in paid_after(raw, tick) if job["tick"] < end), None)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--root", type=Path, required=True)
    args = parser.parse_args()
    root = census.diagnostics_path(args.root)
    reservation_path = root / "reservation.json"
    reservation = census.read(reservation_path)
    corpus = root / "inputs/corpus.json"
    identity_path = root / "inputs/operations-identity.json"
    census.require(census.sha256(Path(__file__)) == reservation["launcher_sha256"] and
                   census.sha256(corpus) == reservation["corpus_sha256"] and
                   census.sha256(identity_path) == reservation["operations_identity_sha256"], "reservation inputs changed")
    cases, pins = census.load_corpus(corpus)
    binary_receipt = census.read(root / "build-receipt.json")
    binary = Path(binary_receipt["binary"])
    pins[binary] = binary_receipt["binary_sha256"]
    pins[reservation_path] = census.sha256(reservation_path)
    pins[identity_path] = census.sha256(identity_path)
    for path, value in binary_receipt["source_pins"].items():
        pins[Path(path)] = value
    protected = census.read(root / "protected-before.json")
    for path, value in protected["prior_paths"].items():
        pins[Path(path)] = value
    for path, value in protected["checkout_entries"].items():
        pins[Path(path)] = value
    identity = census.read(identity_path)
    deadline = time.time() + 7200
    env = dict(os.environ, ACH_DATA_ROOT="E:/ach", TMP=str(root / "tmp"), TEMP=str(root / "tmp"),
               TMPDIR=str(root / "tmp"), TEMPDIR=str(root / "tmp"))
    report = {"status": "started", "sealed_calls": 0, "cases": {}, "probes": []}

    def spent():
        return sum(len(path.read_bytes().splitlines()) for path in root.rglob("*.ledger.jsonl"))

    def run(case_name, arm, probe, use_identity=True):
        census.require(spent() < 24, "phase 3 call budget exhausted")
        census.verify_pins(pins)
        case = deepcopy(cases[case_name])
        case["scenario"]["operations_policy_per_side"] = [identity if use_identity else None, None]
        folder = root / "games" / case_name / arm
        folder.parent.mkdir(parents=True, exist_ok=True)
        result, native = census.run_native_arms(binary, case_name, case, {arm: probe}, folder, pins,
                                                deadline, "preregistered exposed Operations headroom")
        summary = result[case_name][arm]
        scenario = census.matrix_arm(case["scenario"], arm, probe)
        record = census.result_record(case_name, case, summary, scenario, folder)
        record["native_receipt"] = native
        census.persist(folder / "audit.json", record)
        raw = census.read(Path(summary["result"]))
        side = next(row for row in raw["sides"] if row["side"] == 0)
        supply = side["capability_supply"]
        census.require(record["run_valid"] and summary["audit"]["disposition"] == "verified"
                       and supply.get("factory_ready_wakes_omitted") == 0,
                       f"hard integrity, delivery audit, or wake capture failed: {case_name}/{arm}")
        print(case_name, arm, "completed; registered calls", spent(), flush=True)
        return record, raw

    try:
        census.verify_pins(pins)
        parity_runs(binary, root, env)
        census.require(spent() == 2, "schema 1 control ledger differs")
        identities, raw_identity = {}, {}
        for name in sorted(cases):
            record, raw = run(name, "identity", None)
            polls = record["polls"]["operations"]
            census.require(all(p["action"] == p["baseline"] for p in polls), "identity differs from teacher")
            anchor = first_anchor(polls)
            identities[name], raw_identity[name] = record, raw
            report["cases"][name] = {"identity": record, "anchor": anchor,
                                     "identity_paid_within_hold": paid_within_hold(raw, anchor),
                                     "identity_factory_survives": bool(factories(raw))}
        for name in reservation["scripted_parity_cases"]:
            record, raw = run(name, "scripted", None, use_identity=False)
            census.require(dict(raw_identity[name], name=raw["name"]) == raw,
                           f"explicit identity differs from scripted: {name}")
            report["cases"][name]["scripted"] = record
            report["cases"][name]["scripted_identity_exact"] = True
        census.persist(root / "preflight.json", report)
        missing = [name for name in cases if report["cases"][name]["anchor"] is None
                   or report["cases"][name]["identity_paid_within_hold"] is None
                   or not report["cases"][name]["identity_factory_survives"]]
        if missing:
            report.update(status="preflight_failed", reason="first qualifying anchor, paid work within its hold, or factory survival missing", missing_cases=missing)
            return
        plan = []
        for name in sorted(cases):
            anchor = report["cases"][name]["anchor"]
            for action, legal in enumerate(anchor["mask"][:4]):
                if legal and action != anchor["baseline"]:
                    plan.append({"case_id": name, "tick": anchor["tick"], "action": action,
                                 "layer": "operations", "hold_ticks": 600})
        census.require(len(plan) <= 12 and spent() + len(plan) + len(reservation["same_action_cases"]) <= 24,
                       "planned probes exceed phase 3 budget")
        census.persist(root / "probe-plan.json", {"items": plan, "same_action_cases": reservation["same_action_cases"],
                                                   "preflight_sha256": census.sha256(root / "preflight.json")})
        for name in reservation["same_action_cases"]:
            anchor = report["cases"][name]["anchor"]
            probe = {"layer": "operations", "tick": anchor["tick"], "action": anchor["baseline"]}
            record, raw = run(name, "same-action", probe)
            census.require(physical_projection(raw_identity[name]) == physical_projection(raw),
                           f"same-action physical parity failed: {name}")
            report["cases"][name]["same_action_physical_parity"] = True
        for item in plan:
            name = item["case_id"]
            anchor = report["cases"][name]["anchor"]
            probe = {key: item[key] for key in ("layer", "tick", "action", "hold_ticks")}
            record, raw = run(name, f"action-{item['action']}", probe)
            comparison = census.compare_probe(identities[name], record, item, anchor)
            base_paid = paid_after(raw_identity[name], item["tick"])
            branch_paid = paid_after(raw, item["tick"])
            changed = signature(base_paid[0] if base_paid else None) != signature(branch_paid[0] if branch_paid else None)
            hold_end = comparison.get("hold_end")
            paid_during_hold = ([row for row in branch_paid if row["tick"] < hold_end]
                                if hold_end is not None else [])
            metrics = lens(identities[name]["summary"], record["summary"],
                           factories(raw_identity[name]), factories(raw))
            report["probes"].append({"request": item, "comparison": comparison, "next_paid_job_changed": changed,
                                      "identity_next_paid": base_paid[:1], "probe_next_paid": branch_paid[:1],
                                      "paid_admissions_during_hold": paid_during_hold,
                                      "at_most_one_paid_during_hold": hold_end is not None and len(paid_during_hold) <= 1,
                                      "lenses": metrics, "record": record})
            census.persist(root / "progress.json", report)
        report["status"] = "measured"
    except Exception as error:
        report.update(status="stopped", reason=str(error))
        raise
    finally:
        report["registered_calls"] = spent()
        census.persist(root / "phase3-receipt.json", report)


if __name__ == "__main__":
    main()
