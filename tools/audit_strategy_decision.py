"""Compare two pinned opening results at a Strategy decision boundary."""
import argparse
from collections import Counter
from itertools import zip_longest
import json
from pathlib import Path

from tools import ach_multiwave_census as census
from tools.audit_operations_delivery import audit_source_trace


def paid_chain_effects(control, branch, anchor, *, physical=False):
    def signature(row):
        if physical:
            return tuple(row[key] for key in (
                "definition", "admitted_tick", "paid_tick", "effect_tick", "consumed_tick",
                "mission_kind", "mission_target",
            ))
        return json.dumps(row, sort_keys=True)

    def unmatched(rows, reference):
        counts = Counter(signature(r) for r in reference if r["admitted_tick"] >= anchor)
        differences = []
        for row in rows:
            if row["admitted_tick"] < anchor:
                continue
            key = signature(row)
            if counts[key]:
                counts[key] -= 1
            else:
                differences.append(row)
        return differences

    return {"gained": unmatched(branch, control), "lost": unmatched(control, branch)}


def first_difference(left, right):
    for baseline, branch in zip_longest(left, right):
        if baseline != branch:
            return {"control": baseline, "branch": branch}
    return None


def read_pinned(path, digest):
    if census.sha256(path) != digest:
        raise ValueError(f"result SHA-256 differs from pin: {path}")
    return census.read(path)


def compare(control, branch, *, side, anchor):
    def extract(raw):
        record = next(row for row in raw["sides"] if row["side"] == side)
        macro = record["macro_strategy"]
        trace = record["capability_supply"]["observed_delivery"]["source_trace"]
        audit = audit_source_trace(json.dumps(trace, allow_nan=False).encode("utf-8"))
        paid = census.paid_consumptions(trace, audit["delivered_jobs"]) if audit["disposition"] == "verified" else []
        decisions = macro["decisions"]
        poll = [row for row in decisions if row["tick"] == anchor and row.get("policy")]
        if len(poll) != 1:
            raise ValueError("each result needs exactly one Strategy policy poll at the anchor")
        return record, macro, trace["events"], audit, paid, poll[0]

    cside, cmacro, cevents, caudit, cpaid, cpoll = extract(control)
    bside, bmacro, bevents, baudit, bpaid, bpoll = extract(branch)
    cpolicy, bpolicy = cpoll["policy"], bpoll["policy"]
    same_observation = all(cpolicy.get(key) == bpolicy.get(key)
                           for key in ("inputs", "inputs_v2", "mask", "baseline"))
    same_prefix = ([x for x in cevents if x["tick"] < anchor] == [x for x in bevents if x["tick"] < anchor]
                   and [x for x in cmacro["decisions"] if x["tick"] < anchor]
                   == [x for x in bmacro["decisions"] if x["tick"] < anchor])
    ccheck, bcheck = control.get("strategy_diagnostic"), branch.get("strategy_diagnostic")
    checkpoint_matches = None
    # The opening diagnostic currently captures the legal contacts of side 0.
    if side == 0 and ccheck is not None and bcheck is not None:
        checkpoint_matches = (
            ccheck["contact_overflow"] is False and bcheck["contact_overflow"] is False
            and all(ccheck[key] == bcheck[key] for key in
                    ("tick", "world_state_hash", "host_state", "actor_contacts")))
    def subsequent(events, kinds):
        return [x for x in events if x["tick"] >= anchor and x["kind"] in kinds]

    stages = {kind: first_difference(subsequent(cevents, {kind}), subsequent(bevents, {kind}))
              for kind in ("mission", "request", "admission", "payment", "production", "release", "join", "arrival", "effect")}
    stages["operations_poll"] = first_difference(
        [p for p in cmacro.get("multiwave_operations_polls", []) if p["tick"] >= anchor],
        [p for p in bmacro.get("multiwave_operations_polls", []) if p["tick"] >= anchor])
    if caudit["disposition"] == baudit["disposition"] == "verified":
        effects = paid_chain_effects(cpaid, bpaid, anchor)
        physical = paid_chain_effects(cpaid, bpaid, anchor, physical=True)
    else:
        effects = None
        physical = None
    return {
        "side": side, "anchor": anchor, "same_actor_observation": same_observation,
        "same_recorded_prefix": same_prefix, "pre_poll_checkpoint_matches": checkpoint_matches,
        "control_poll": cpoll, "branch_poll": bpoll,
        "changed_demand_lease": cpoll.get("multiwave_demand") != bpoll.get("multiwave_demand"),
        "changed_intent": cpoll["intent"] != bpoll["intent"],
        "first_differences": stages, "verified_post_anchor_paid_chain_differences": effects,
        "verified_physical_paid_chain_differences": physical,
        "control_delivery_disposition": caudit["disposition"],
        "branch_delivery_disposition": baudit["disposition"],
        "temporal_scores": {"control": cside["temporal_score"], "branch": bside["temporal_score"]},
        "rejected_actions": {"control": control["rejected_actions"], "branch": branch["rejected_actions"]},
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("control", type=Path)
    parser.add_argument("branch", type=Path)
    parser.add_argument("--control-sha256", required=True)
    parser.add_argument("--branch-sha256", required=True)
    parser.add_argument("--anchor", type=int, required=True)
    parser.add_argument("--side", type=int, choices=(0, 1), default=0)
    args = parser.parse_args()
    control = read_pinned(args.control, args.control_sha256)
    branch = read_pinned(args.branch, args.branch_sha256)
    result = compare(control, branch, side=args.side, anchor=args.anchor)
    result["input_sha256"] = {str(args.control): args.control_sha256, str(args.branch): args.branch_sha256}
    print(json.dumps(result, indent=2, allow_nan=False))


if __name__ == "__main__":
    main()
