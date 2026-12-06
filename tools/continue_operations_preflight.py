"""Finish the fixed identity preflight after preserving an incomplete prior run."""
import argparse
from copy import deepcopy
import json
import os
from pathlib import Path
import time

from tools import ach_multiwave_census as census
from tools.run_operations_headroom import factories, first_anchor, paid_within_hold
from tools.run_strategy_decision_diagnostic import PARITY


def classify(record, raw):
    side = next(row for row in raw["sides"] if row["side"] == 0)
    polls = record["polls"]["operations"]
    anchor = first_anchor(polls)
    paid = paid_within_hold(raw, anchor)
    checks = {"delivery_verified": record["summary"]["audit"]["disposition"] == "verified",
              "hard_integrity": record["run_valid"],
              "wake_capture_complete": side["capability_supply"].get("factory_ready_wakes_omitted") == 0,
              "identity_matches_teacher": all(p["action"] == p["baseline"] for p in polls),
              "qualifying_anchor": anchor is not None, "paid_work_within_hold": paid is not None,
              "factory_survives": bool(factories(raw))}
    return {"checks": checks, "eligible": all(checks.values()), "anchor": anchor,
            "identity_paid_within_hold": paid, "audit": record["summary"]["audit"]}


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--root", type=Path, required=True)
    args = parser.parse_args()
    root = census.diagnostics_path(args.root)
    continuation_path = root / "continuation-reservation.json"
    continuation = census.read(continuation_path)
    original = root / "reservation.json"
    prior_receipt = root / "phase3-receipt.json"
    census.require(census.sha256(Path(__file__)) == continuation["launcher_sha256"]
                   and census.sha256(original) == continuation["original_reservation_sha256"]
                   and census.sha256(prior_receipt) == continuation["prior_receipt_sha256"],
                   "continuation or original reservation differs")
    reservation = census.read(original)
    corpus = root / "inputs/corpus.json"
    identity_path = root / "inputs/operations-identity.json"
    census.require(census.sha256(corpus) == reservation["corpus_sha256"]
                   and census.sha256(identity_path) == reservation["operations_identity_sha256"],
                   "original fixed cases or identity differ")
    cases, pins = census.load_corpus(corpus)
    build = census.read(root / "build-receipt.json")
    binary = Path(build["binary"])
    pins[binary] = build["binary_sha256"]
    pins[original] = census.sha256(original)
    pins[prior_receipt] = census.sha256(prior_receipt)
    pins[continuation_path] = census.sha256(continuation_path)
    pins[identity_path] = census.sha256(identity_path)
    for path, digest in build["source_pins"].items():
        pins[Path(path)] = digest
    protected = census.read(root / "protected-before.json")
    for group in ("prior_paths", "checkout_entries"):
        for path, digest in protected[group].items():
            pins[Path(path)] = digest
    identity = census.read(identity_path)
    report = {"status": "started", "sealed_calls": 0, "cases": {}, "scripted_parity": {},
              "prior_receipt_sha256": census.sha256(prior_receipt)}

    def spent():
        return sum(len(path.read_bytes().splitlines()) for path in root.rglob("*.ledger.jsonl"))

    def load_prior():
        path = root / "games/op-contested-s1/identity/audit.json"
        census.require(census.sha256(path) == continuation["prior_identity_audit_sha256"], "prior audit changed")
        record = census.read(path)
        result = Path(record["summary"]["result"])
        census.require(census.sha256(result) == record["result_sha256"] == continuation["prior_identity_result_sha256"],
                       "prior identity result changed")
        matrix = path.parent / "matrix"
        native = record["native_receipt"]
        census.require(native["opening_sha256"] == pins[binary]
                       and census.sha256(matrix / "qualification.json") == native["qualification_sha256"]
                       and census.sha256(matrix / "qualification.ledger.jsonl") == native["native_ledger_sha256"],
                       "prior native contract or ledger differs")
        ledger = [json.loads(line) for line in (matrix / "qualification.ledger.jsonl").read_bytes().splitlines()]
        census.require(len(ledger) == 1 and ledger[0]["recorded_before_execution"] is True,
                       "prior identity registration differs")
        return record, census.read(result)

    def run(name, arm, use_identity):
        census.require(spent() < 24, "phase 3 call budget exhausted")
        census.verify_pins(pins)
        case = deepcopy(cases[name])
        case["scenario"]["operations_policy_per_side"] = [identity if use_identity else None, None]
        folder = root / "games" / name / arm
        folder.parent.mkdir(parents=True, exist_ok=True)
        result, native = census.run_native_arms(binary, name, case, {arm: None}, folder, pins,
                                                time.time() + 3600, "fixed exposed Operations identity preflight")
        summary = result[name][arm]
        record = census.result_record(name, case, summary, census.matrix_arm(case["scenario"], arm, None), folder)
        record["native_receipt"] = native
        census.persist(folder / "audit.json", record)
        raw = census.read(Path(summary["result"]))
        print(name, arm, "complete; audit", summary["audit"]["disposition"], "calls", spent(), flush=True)
        return record, raw

    try:
        census.verify_pins(pins)
        parity = census.read(root / "schema1-parity/receipt.json")
        census.require(census.sha256(root / "schema1-parity/receipt.json") == continuation["parity_receipt_sha256"]
                       and parity["passed"] and len(parity["matches"]) == 2, "legacy parity receipt incomplete")
        references = {row["case"]: row for row in census.read(PARITY / "receipt.json")["legacy"]}
        census.require({entry["case"] for entry in parity["matches"]} == references.keys(), "legacy cases differ")
        for entry in parity["matches"]:
            result = Path(entry["result"])
            reference = references[entry["case"]]
            frozen = Path(reference["reviewed"])
            contract = result.parent.parent / "contract.json"
            ledger = contract.with_suffix(".ledger.jsonl")
            census.require(entry["exact"] is True and census.sha256(result) == entry["result_sha256"]
                           and census.sha256(frozen) == reference["reviewed_sha256"] == entry["result_sha256"]
                           and result.read_bytes() == frozen.read_bytes()
                           and census.read(contract)["binary"] == pins[binary]
                           and census.sha256(ledger) == entry["ledger_sha256"],
                           "legacy parity result differs")
        census.require(spent() == 3, "unexpected prior call spend")
        records, raws = {}, {}
        records["op-contested-s1"], raws["op-contested-s1"] = load_prior()
        for name in sorted(cases):
            if name != "op-contested-s1":
                records[name], raws[name] = run(name, "identity", True)
            report["cases"][name] = {"record": records[name], **classify(records[name], raws[name])}
            census.persist(root / "continuation-progress.json", report)
        for name in reservation["scripted_parity_cases"]:
            record, raw = run(name, "scripted", False)
            exact = dict(raws[name], name=raw["name"]) == raw
            report["scripted_parity"][name] = {"exact": exact, "audit": record["summary"]["audit"],
                                                "result": record["summary"]["result"],
                                                "result_sha256": record["result_sha256"]}
        report["status"] = ("preflight_passed" if all(row["eligible"] for row in report["cases"].values())
                            and all(row["exact"] for row in report["scripted_parity"].values()) else "preflight_failed")
    except Exception as error:
        report.update(status="stopped", reason=str(error))
        raise
    finally:
        report["registered_calls"] = spent()
        census.persist(root / "continuation-receipt.json", report)


if __name__ == "__main__":
    main()
