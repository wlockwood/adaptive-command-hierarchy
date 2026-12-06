"""Read-only accounting of captured Operations polls in exposed identity runs."""
import argparse
from bisect import bisect_left
from collections import Counter
import hashlib
import json
from pathlib import Path


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def read_pinned(path, expected):
    if sha(path) != expected:
        raise ValueError(f"SHA-256 mismatch: {path}")
    return json.loads(path.read_bytes())


def summarize(raw):
    side = next(x for x in raw["sides"] if x["side"] == 0)
    supply = side["capability_supply"]
    trace = supply["observed_delivery"]["source_trace"]
    polls = side["macro_strategy"]["multiwave_operations_polls"]
    if trace["overflow"] or supply["records_truncated"]:
        raise ValueError("incomplete source evidence")
    admissions = {e["tick"] for e in trace["events"] if e["kind"] == "admission"}
    payments = {e["fact"]["job"]: e["tick"] for e in trace["events"] if e["kind"] == "payment"}
    releases = {e["fact"]["job"]: e["tick"] for e in trace["events"] if e["kind"] == "release"}
    advice = {}
    for row in supply["records"]:
        if row["phase"] == "advice":
            advice.setdefault(row["tick"], set()).update(row["reasons"])
    free = sorted(p["tick"] for p in polls if p.get("producer_free") is True
                  and p.get("budget_available") is True)
    counts = Counter()
    audited = []
    for p in polls:
        if p.get("budget_available") is not True:
            continue
        tick, features, mask = p["tick"], p["inputs"], p["mask"]
        if len(features) != 48 or len(mask) != 5:
            raise ValueError("unexpected Operations poll schema")
        legal = sum(bool(x) for x in mask[1:4])
        if legal >= 2:
            counts["at_least_two_legal"] += 1
        else:
            counts["fewer_than_two_legal"] += 1
            counts[f"legal_count_{legal}"] += 1
            active_raid = features[5] == 1.0
            priority_gate = active_raid and features[2] > features[3]
            raid_absent = not bool(features[32])
            if priority_gate and raid_absent:
                counts["priority_gate_possible_raid_slot_absent"] += 1
            if not features[16] and not features[24] and not features[32]:
                counts["no_retained_combat_slots"] += 1
            audited.append({"tick": tick, "legal_objectives": legal,
                            "retained_defend_slots": int(bool(features[16])) + int(bool(features[24])),
                            "retained_raid_slot": bool(features[32]),
                            "active_raid": active_raid, "defense_priority_gt_raid": features[2] > features[3],
                            "priority_gate_possible": priority_gate and raid_absent,
                            "guard": None, "pre_filter_candidate_count": None,
                            "force_filter": None, "feasibility_or_eta_filter": None})
    overlaps = []
    for p in polls:
        if p.get("budget_available") is not True or sum(bool(x) for x in p["mask"][1:4]) < 2:
            continue
        index = bisect_left(free, p["tick"])
        next_tick = free[index] if index < len(free) else None
        reasons = advice.get(next_tick, set())
        liquidity = ("admission_observed" if next_tick in admissions else
                     "stream_refusal_observed" if {"StreamEnergy", "StreamMetal"} & reasons else
                     "unknown")
        overlaps.append({"tick": p["tick"], "producer_free": p.get("producer_free"),
                         "next_sampled_funded_free_poll": next_tick,
                         "ticks_to_next_sampled_poll": None if next_tick is None else next_tick - p["tick"],
                         "streaming_cash_evidence_at_next_poll": liquidity,
                         "candidate_still_legal_at_next_poll": "not_established"})
    qualifying = [p for p in polls if p.get("budget_available") is True
                  and p.get("producer_free") is True and sum(bool(x) for x in p["mask"][1:4]) >= 2]
    preceding = []
    for event in trace["events"]:
        if event["kind"] != "admission":
            continue
        tick, job = event["tick"], event["fact"]["job"]
        previous = next((p for p in reversed(qualifying) if p["tick"] <= tick), None)
        if previous and tick - previous["tick"] <= 30:
            preceding.append({"poll_tick": previous["tick"], "admission_tick": tick, "job": job,
                              "payment_tick": payments.get(job), "release_tick": releases.get(job),
                              "note": "paid admission observed" if job in payments else "admission alone is not payment"})
    checkpoint = raw.get("strategy_diagnostic")
    checkpoint_raids = None
    if checkpoint and not checkpoint.get("contact_overflow", True):
        contacts = {entry["id"]: entry for entry in checkpoint["actor_contacts"]}
        host = next(entry for entry in checkpoint["host_state"] if entry["side"] == 0)
        checkpoint_raids = [{"platoon": entry[0], "mission": entry[1], "status": entry[2],
                             "target_contact": contacts.get(entry[1].get("target"))}
                            for entry in host["missions"] if entry[1]["kind"] == "raid"]
    return {"total_polls": len(polls), "budget_true_polls": sum(p.get("budget_available") is True for p in polls),
            "counts": dict(counts), "underpopulated_polls": audited, "overlaps": overlaps,
            "admissions_after_qualifying_polls": preceding,
            "checkpoint_raid_contacts": checkpoint_raids,
            "limits": ["candidate and guard filters were not captured before masking",
                       "priority_gate_possible is necessary but not sufficient for a suppressed legal raid",
                       "producer availability is sampled at polls, not every tick",
                       "streaming cash is unknown unless a same-tick admission or stream refusal was recorded"]}


def sources(stage_receipt, contract_receipt, scout_receipt, contract_manifest):
    stage = json.loads(stage_receipt.read_bytes())
    for name, item in stage["cases"].items():
        report = read_pinned(Path(item["report"]), item["report_sha256"])
        yield "stage1b/" + name, Path(report["summary"]["result"]), report["result_sha256"]
    manifest = dict(line.split("  ", 1)[::-1] for line in contract_manifest.read_text(encoding="utf-8").splitlines())
    contract = json.loads(contract_receipt.read_bytes())
    root = contract_receipt.parent
    for name, item in contract["cases"].items():
        path = Path(item["controls"]["identity"]["result"])
        yield "contract/" + name, path, manifest[path.relative_to(root).as_posix()]
    scout = json.loads(scout_receipt.read_bytes())
    for name, expected in scout["artifacts"].items():
        path = Path(name)
        if path.name == "result.json" and path.parent.name == "native" and path.parent.parent.name == "identity":
            yield "scout1/" + path.parent.parent.parent.name, path, expected


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    root = Path("E:/ach/runs")
    stage = root / "hierarchical-multiwave-stage1b-20261130/baselines/census-baselines.json"
    contract = root / "hierarchical-strategy-contract-20261205/receipt.json"
    manifest = contract.parent / "SHA256SUMS.txt"
    scout = root / "hierarchical-strategy-multiregime-20261204/scout-iteration-1/receipt.json"
    cases = {}
    for name, path, expected in sources(stage, contract, scout, manifest):
        if name in cases:
            raise ValueError(f"duplicate case: {name}")
        cases[name] = {"result": str(path), "result_sha256": expected, **summarize(read_pinned(path, expected))}
    if len(cases) != 13:
        raise ValueError(f"expected 13 exposed identity runs, got {len(cases)}")
    report = {"schema": "ach-operations-mask-forensics-v1", "native_calls": 0, "sealed_calls": 0,
              "input_receipts": {str(p): sha(p) for p in (stage, contract, manifest, scout)}, "cases": cases}
    args.output.write_text(json.dumps(report, indent=2, sort_keys=True) + "\n", encoding="utf-8")
    print(f"audited {len(cases)} pinned exposed identity runs; native calls: 0")


if __name__ == "__main__":
    main()
