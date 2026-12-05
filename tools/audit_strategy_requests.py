"""Explain outstanding request counts in the recorded Strategy alternatives."""
import argparse
from collections import Counter, defaultdict
import json
from pathlib import Path

from tools import ach_multiwave_census as census
from tools.audit_strategy_decision import read_pinned


def request_audit(raw, anchor):
    side = next(row for row in raw["sides"] if row["side"] == 0)
    supply = side["capability_supply"]
    observed = supply["observed_delivery"]
    trace = observed["source_trace"]
    if supply["records_truncated"] or observed["truncated"] or trace["overflow"]:
        raise ValueError("request audit requires complete captured evidence")

    def mission_key(mission):
        return mission["id"], mission["revision"]

    def request_key(request):
        return request["request"], request["revision"]

    missions = {mission_key(e["fact"]["order"]): e["fact"]["order"]
                for e in trace["events"] if e["kind"] == "mission"}
    outcomes = {mission_key(row["mission"]): row for row in side["objectives"]}
    published, admitted, advice, observed_deliveries = (defaultdict(list) for _ in range(4))
    for event in trace["events"]:
        if event["kind"] in ("request", "admission"):
            key = request_key(event["fact"]["binding"])
            (published if event["kind"] == "request" else admitted)[key].append(event)
    for row in supply["records"]:
        if row["phase"] == "advice" and row["reasons"]:
            advice[request_key(row)].append(row)
    for row in observed["deliveries"]:
        observed_deliveries[request_key(row["binding"])].append(row)
    ready = {key: min(row["observed_at"] for row in rows if row["ready_for_request"])
             for key, rows in observed_deliveries.items() if any(row["ready_for_request"] for row in rows)}

    revisions = []
    for key in sorted(advice.keys() - ready.keys()):
        rows = advice[key]
        mission = mission_key(rows[0]["mission"])
        objective = outcomes.get(mission)
        later = [tick for (request, revision), tick in ready.items()
                 if request == key[0] and revision > key[1]]
        revisions.append({
            "request": key[0], "revision": key[1], "mission": mission,
            "kind": missions[mission]["kind"], "target": missions[mission]["target"],
            "first_advice": rows[0]["tick"], "last_advice": rows[-1]["tick"],
            "reasons": dict(Counter(reason for row in rows for reason in row["reasons"])),
            "admissions": admitted[key], "delivery_dispositions": sorted({
                row["disposition"] for row in observed_deliveries[key]}),
            "later_revision_ready_tick": min(later, default=None),
            "actor_status": objective["actor_status"] if objective else None,
            "actor_reason": objective["actor_reason"] if objective else None,
            "physical_success": objective["physical_success"] if objective else None,
        })
    existing = {request for (request, _), events in published.items()
                if any(event["tick"] < anchor for event in events)}
    preexisting = {}
    for request in sorted(existing):
        keys = sorted(key for key in published if key[0] == request)
        preexisting[str(request)] = {
            "published_revisions": [event for key in keys for event in published[key]],
            "admissions": [event for key in keys for event in admitted[key]],
            "delivery_trace": [row for key in keys for row in observed_deliveries[key]],
            "first_ready_tick": min((ready[key] for key in keys if key in ready), default=None),
        }
    return {
        "unserved_revision_count": len(revisions),
        "request_ids_with_any_unserved_revision": len({row["request"] for row in revisions}),
        "unserved_request_ids": len({request for (request, _), rows in advice.items()
                                     if any((row.get("raw_ready_shortfall") or 0) > 0 for row in rows)}
                                    - {request for request, _ in ready}),
        "unserved_revisions_later_served": sum(row["later_revision_ready_tick"] is not None for row in revisions),
        "revision_outcomes": revisions, "preexisting_requests": preexisting,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("receipt", type=Path)
    args = parser.parse_args()
    receipt = census.read(args.receipt)
    report = {"receipt_sha256": census.sha256(args.receipt), "cases": {}}
    for name, case in receipt["cases"].items():
        findings = {}
        branches = case["alternatives"]
        anchor = next(iter(branches.values()))["trace"]["anchor"]
        identity = case["controls"]["identity"]
        path = Path(identity["result"])
        digest = census.sha256(path)
        report_case = {"anchor": anchor, "identity_raw_sha256": digest,
                       "identity": request_audit(read_pinned(path, digest), anchor)}
        if report_case["identity"]["unserved_revision_count"] != identity["unserved_requests"]:
            raise ValueError("identity audit count differs from the recorded summary")
        for arm, finding in branches.items():
            summary = finding["summary"]
            findings[arm] = request_audit(read_pinned(Path(summary["result"]), finding["result_sha256"]), anchor)
            if findings[arm]["unserved_revision_count"] != summary["unserved_requests"]:
                raise ValueError(f"{arm} audit count differs from the recorded summary")
        report["cases"][name] = dict(report_case, alternatives=findings)
    print(json.dumps(report, indent=2, allow_nan=False))


if __name__ == "__main__":
    main()
