import copy
import hashlib
import json
import unittest
from pathlib import Path

from tools.audit_operations_delivery import audit_case, matched_deltas


FIXTURE = Path(__file__).parent / "operations_delivery_fixtures"


def encode(obj):
    return json.dumps(obj, separators=(",", ":")).encode()


def digest(data):
    return hashlib.sha256(data).hexdigest()


def load_fixture():
    return tuple(json.loads((FIXTURE / name).read_bytes())
                 for name in ("case.json", "trace.json", "receipt.json"))


def evaluate(case, trace, receipt):
    case_bytes, trace_bytes = encode(case), encode(trace) if trace else None
    receipt.update(case_sha256=digest(case_bytes),
                   trace_sha256=digest(trace_bytes) if trace_bytes else None)
    return audit_case(case_bytes, trace_bytes, encode(receipt))


class OperationsDeliveryAuditTests(unittest.TestCase):
    def setUp(self):
        self.case, self.trace, self.receipt = load_fixture()

    def record(self, event_id):
        return next(row for row in self.trace["events"] if row["id"] == event_id)

    def audit(self):
        return evaluate(self.case, self.trace, self.receipt)

    def test_positive_and_matched_deltas(self):
        candidate = self.audit()
        self.assertEqual(candidate["disposition"], "verified")
        self.assertEqual(candidate["delivery"]["effect_tick"], 28)
        baseline_case = {**self.case, "case_id": "portable-baseline",
                         "arm": "baseline", "requirement": "comparison"}
        baseline_trace = copy.deepcopy(self.trace)
        baseline_trace["case_id"] = baseline_case["case_id"]
        baseline_trace["metrics"]["losses"] += 2
        baseline = evaluate(baseline_case, baseline_trace, self.receipt)
        self.assertEqual(matched_deltas(baseline, candidate)["losses"], -2)
        with self.assertRaises(ValueError):
            matched_deltas({**baseline, "match": "different"}, candidate)

    def test_unlaunched_and_failed_have_distinct_dispositions(self):
        for status in ("unlaunched", "failed", "blocked"):
            with self.subTest(status=status):
                result = evaluate(self.case, None, {**self.receipt, "status": status})
                self.assertEqual(result["disposition"], status)
                self.assertIsNone(result["metrics"])

    def test_negative_control_requires_actual_response(self):
        self.case["requirement"] = "blocked_response"
        self.trace["events"] = [
            self.record("candidate"), self.record("mission"), self.record("request"),
            {"id": "refused", "kind": "refusal", "tick": 15, "request": "request",
             "reason": "unaffordable"},
            {"id": "report", "kind": "report", "tick": 16, "cause": "refused",
             "mission": [1, 2], "reporter": "mission-1", "reporter_epoch": 10, "sequence": 3},
            {"id": "decision", "kind": "decision", "tick": 17, "report": "report",
             "mission": [1, 2], "owner": "ops", "action": "defer", "applied": True},
        ]
        self.trace["metrics"].update(spend={"metal": 0, "energy": 0}, first_effect_tick=None)
        self.receipt["event_count"] = len(self.trace["events"])
        self.assertEqual(self.audit()["disposition"], "verified")
        self.record("decision")["action"] = "continue"
        self.assertEqual(self.audit()["disposition"], "incomplete")
        self.record("decision").update(action="defer", applied=False)
        self.assertEqual(self.audit()["disposition"], "incomplete")

    def test_radar_response_cannot_authorize_a_mission(self):
        self.case["requirement"] = "radar_response"
        contact = {**self.record("candidate"), "certainty": "radar_only", "target": None}
        decision = {"id": "radar_poll", "kind": "radar_decision", "tick": 11,
                    "owner": "ops", "candidate": "candidate", "action": "recon", "applied": True}
        mission = self.record("mission")
        self.trace["events"] = [contact, decision]
        self.trace["metrics"].update(spend={"metal": 0, "energy": 0}, first_effect_tick=None)
        self.receipt["event_count"] = 2
        self.assertEqual(self.audit()["disposition"], "verified")
        self.trace["events"].append(mission)
        self.receipt["event_count"] = 3
        self.assertEqual(self.audit()["disposition"], "invalid")

    def test_truthful_late_arrival_can_drive_an_applied_response(self):
        self.case["requirement"] = "blocked_response"
        self.record("request")["deadline"] = self.record("arrival")["tick"]
        self.record("arrival")["timing"] = "late"
        self.record("report")["cause"] = "arrival"
        self.record("decision")["action"] = "defer"
        self.assertEqual(self.audit()["disposition"], "verified")

    def test_disjoint_valid_participation_cannot_establish_concurrency(self):
        self.record("pressure2")["tick"] = 34
        self.record("effect2")["tick"] = 34
        self.record("participation2").update(start=34, tick=35)
        self.trace["events"].sort(key=lambda event: event["tick"])
        self.assertEqual(self.audit()["disposition"], "incomplete")

    def test_arrival_must_follow_reset(self):
        self.record("join")["tick"] = self.record("join")["reset_tick"]
        self.record("arrival")["tick"] = self.record("join")["reset_tick"]
        self.trace["events"].sort(key=lambda event: event["tick"])
        self.assertEqual(self.audit()["disposition"], "invalid")

    def test_effect_must_follow_arrival(self):
        self.record("arrival")["tick"] = self.record("effect")["tick"]
        self.record("participation")["start"] = self.record("arrival")["tick"]
        self.trace["events"].sort(key=lambda event: event["tick"])
        self.assertEqual(self.audit()["disposition"], "invalid")

    def add_before_arrival(self, event):
        self.trace["events"].insert(self.trace["events"].index(self.record("arrival")), event)
        self.receipt["event_count"] += 1

    def test_shortened_deadline_applies_at_expiry(self):
        self.add_before_arrival({"id": "shorten", "kind": "request_expiry", "tick": 25,
                                 "request": "request", "deadline": 27})
        self.record("arrival")["timing"] = "late"
        self.record("report")["cause"] = "arrival"
        self.record("decision")["action"] = "defer"
        self.case["requirement"] = "blocked_response"
        self.assertEqual(self.audit()["disposition"], "verified")
        self.record("arrival")["timing"] = "on_time"
        self.assertEqual(self.audit()["disposition"], "invalid")

    def test_expiry_shortened_between_arrival_and_effect(self):
        effect = self.record("effect")
        event = {"id": "shorten", "kind": "request_expiry", "tick": effect["tick"],
                 "request": "request", "deadline": self.record("arrival")["tick"]}
        self.trace["events"].insert(self.trace["events"].index(effect), event)
        self.receipt["event_count"] += 1
        self.assertEqual(self.audit()["disposition"], "incomplete")

    def test_successor_request_does_not_inherit_paid_binding(self):
        self.add_before_arrival({**self.record("request"), "id": "successor", "tick": 25,
                                 "request_key": [1, 1]})
        self.assertEqual(self.audit()["disposition"], "invalid")
        self.record("arrival")["request"] = "successor"
        self.assertEqual(self.audit()["disposition"], "invalid")
        self.record("arrival").update(request=None, timing=None)
        self.assertEqual(self.audit()["disposition"], "incomplete")

    def test_rejects_adversarial_positive_traces(self):
        mutations = [
            ("source mismatch", lambda: self.trace.__setitem__("source_sha256", "0" * 64)),
            ("manifest mismatch", lambda: self.trace.__setitem__("manifest_sha256", "0" * 64)),
            ("omitted final record", lambda: self.trace["events"].pop()),
            ("overflow", lambda: self.trace.__setitem__("overflow", True)),
            ("early capture end", lambda: self.trace.__setitem__("last_tick", 35)),
            ("pre-Join fire", lambda: self.record("effect").__setitem__("join", "release")),
            ("stale revision", lambda: self.record("mission").__setitem__("mission", [1, 1])),
            ("duplicate charge", self.duplicate_charge),
            ("late arrival", lambda: self.record("request").__setitem__("deadline", 26)),
            ("exclusive expiry", lambda: self.record("request").__setitem__("deadline", 27)),
            ("missing report citation", lambda: self.record("decision").pop("report")),
            ("wrong generation", lambda: self.record("effect").__setitem__("product", [7, 2])),
            ("wrong region", lambda: self.record("arrival").__setitem__("region", "wrong")),
            ("unrelated objective effect", lambda: self.record("effect").__setitem__("objective", "raid")),
            ("no overlapping participation", lambda: self.record("participation2").__setitem__("start", 31)),
        ]
        for name, mutate in mutations:
            with self.subTest(name=name):
                self.case, self.trace, self.receipt = load_fixture()
                mutate()
                self.assertIn(self.audit()["disposition"], ("invalid", "incomplete"))

    def duplicate_charge(self):
        event = {**self.record("payment"), "id": "duplicate"}
        self.trace["events"].insert(5, event)
        self.receipt["event_count"] += 1

    def test_receipt_binds_exact_bytes(self):
        case, trace = encode(self.case), encode(self.trace)
        receipt = {**self.receipt, "case_sha256": digest(case),
                   "trace_sha256": digest(trace)}
        self.assertEqual(audit_case(case, trace + b" ", encode(receipt))["disposition"], "invalid")

    def test_rejects_out_of_order_or_stale_report_citations(self):
        rows = self.trace["events"]
        report = self.record("report")
        # 1. Newer sequence inserted immediately before older sequence (non-monotonic).
        rows.insert(rows.index(report), {**report, "id": "newer-report", "sequence": 2})
        self.receipt["event_count"] = len(rows)
        self.assertEqual(self.audit()["disposition"], "invalid")

        # 2. Decision delayed until after a later monotonic report cites the older report.
        self.case, self.trace, self.receipt = load_fixture()
        rows = self.trace["events"]
        report = self.record("report")
        rows.insert(rows.index(report) + 1, {**report, "id": "newer-report", "tick": 32, "sequence": 2})
        self.receipt["event_count"] = len(rows)
        self.assertEqual(self.audit()["disposition"], "invalid")

    def test_rejects_unbound_join_controller_or_epoch(self):
        for row in self.trace["events"]:
            if row.get("controller") == "mission-1":
                row["controller"] = "unrelated-controller"
                row["epoch"] = 999
        self.assertEqual(self.audit()["disposition"], "invalid")

        self.case, self.trace, self.receipt = load_fixture()
        for row in self.trace["events"]:
            if row.get("controller") == "mission-1":
                row["epoch"] = 999
        self.assertEqual(self.audit()["disposition"], "invalid")


if __name__ == "__main__":
    unittest.main()

