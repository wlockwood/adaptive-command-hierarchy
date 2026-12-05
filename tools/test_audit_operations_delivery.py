import copy
import hashlib
import json
import unittest
from pathlib import Path

from tools.audit_operations_delivery import (
    MULTIWAVE_SOURCE_SCHEMA, SCHEMA, audit_case, audit_source_trace, matched_deltas,
)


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
    def test_source_trace_scripted_supply_passthrough(self):
        mission = {"id": 1, "revision": 1}
        binding = {"mission": mission, "request": 1, "revision": 1, "issued": 2, "expires": 9}
        poll = {"tick": 2, "action": 0, "mask": [True, False, False, False, False],
                "teacher_action": 0, "selected_objective": None}
        trace = {
            "schema": SCHEMA, "evidence_class": "opening_host_source", "overflow": False, "last_tick": 10,
            "events": [
                {"tick": 1, "kind": "candidate",
                 "fact": {"objective": "asset", "front": "defend", "target": 1, "evidence": "identified"}},
                {"tick": 1, "kind": "mission", "fact": {"objective": "asset", "platoon": 1,
                 "order": {**mission, "kind": "defend", "target": 1, "issued": 1, "deadline": 9, "expires": 9}}},
                {"tick": 2, "kind": "request", "fact": {"binding": binding, "platoon": 1, "shortfall": 1}},
                {"tick": 2, "kind": "policy", "fact": poll},
                {"tick": 3, "kind": "admission", "fact": {"binding": binding, "producer": 2,
                 "job": 1, "cost": {"metal": 25, "energy": 50}}},
            ],
        }
        report = audit_source_trace(encode(trace))
        self.assertEqual(report["reason"], "admission differs from selected Operations objective")
        poll["applies_override"] = False
        report = audit_source_trace(encode(trace))
        self.assertEqual(report["disposition"], "incomplete")
        self.assertEqual(report["reason"], "missing two actor-visible mission fronts")
        poll["mask"][1] = True
        poll["teacher_action"] = 1
        report = audit_source_trace(encode(trace))
        self.assertEqual(report["disposition"], "invalid")
        self.assertEqual(report["reason"], "Operations override does not match the teacher comparison")

    def test_source_trace_ignores_recon_hold_reports_but_requires_delivery_missions(self):
        key = {"id": 5, "revision": 1}
        scope = {"mission": key, "kind": "hold"}
        trace = {
            "schema": SCHEMA, "evidence_class": "opening_host_source", "overflow": False, "last_tick": 10,
            "events": [{"tick": 2, "kind": "report", "fact": {
                "platoon": 5, "scope": scope,
                "report": {"report": {"mission": key}, "observed_at": 2, "sequence": 2},
                "source": {"scope": {"mission": key, "owner": 10, "owner_epoch": 1},
                           "observed_at": 2, "sequence": 2},
            }}],
        }
        report = audit_source_trace(encode(trace))
        self.assertEqual(report["disposition"], "incomplete")
        self.assertEqual(report["reason"], "missing two actor-visible mission fronts")

        scope["kind"] = "defend"
        report = audit_source_trace(encode(trace))
        self.assertEqual(report["disposition"], "invalid")
        self.assertEqual(report["reason"], "delivery report lacks a registered mission")

    def test_multiwave_source_trace_reports_the_missing_paid_delivery_stage(self):
        def event(when, kind, **fact):
            return {"tick": when, "kind": kind, "fact": fact}

        mission = {"id": 1, "revision": 1}
        binding = {"mission": mission, "request": 1, "revision": 1, "issued": 2, "expires": 12,
                   "requester": 2, "epoch": 1, "authorization": 1}
        price = {"metal": 25, "energy": 50}
        scope = {"unit": 4, "platoon": 1, "owner": 10, "epoch": 2, "mission": mission}
        acks = []
        for proposal, command in enumerate(("cancel_orders", "set_fire_target"), start=1):
            acks.append({"proposal": {"id": proposal, "owner": 10, "epoch": 2, "mission": None,
                                      "command": {"kind": command, "unit": 4, "target": None}},
                         "result": {"proposal": proposal, "accepted": True}, "issued_at": 7, "observed_at": 8})
        fronts = []
        for ident, kind in enumerate(("defend", "raid"), start=1):
            fronts.append(event(1, "candidate", objective=kind, front=kind, target=ident, evidence="identified"))
            fronts.append(event(1, "mission", objective=kind, platoon=ident,
                                order={"id": ident, "revision": 1, "kind": kind, "target": ident,
                                       "issued": 1, "deadline": 12, "expires": 12}))
        events = fronts + [
            event(2, "request", binding=binding, platoon=1, shortfall=1),
            event(3, "admission", binding=binding, platoon=1, producer=3, job=1, definition="unit", cost=price),
            event(4, "payment", job=1, producer=3, spent=price),
            event(5, "production", job=1, producer=3, product=4, definition="unit"),
            event(6, "release", job=1, producer=3, product=4, tick=6),
            event(8, "join", job=1, binding=binding, owner_platoon=1, handoff=8, acks=acks,
                  membership={"scope": scope, "assigned_at": 7, "state": "assigned",
                              "reset_complete": True, "reset_proposals": [1, 2]}),
        ]
        origin = {"x": 1, "z": 1}
        region = {"center": origin, "radius": 3}
        arrival = event(9, "arrival", job=1, binding=binding, deadline=12, timing="on_time",
                        ready_for_request=True,
                        assembly={"scope": scope, "tick": 9, "region": region, "position": origin})
        effect = event(10, "effect", job=1, contribution={
            "native": {"tick": 10, "source": 4, "target": 8, "kind": "launch"},
            "pressure": {"id": 8, "identity": "unit", "visibility": "line_of_sight",
                         "age_seconds": 0, "position": origin},
            "objective": region,
        })
        late = copy.deepcopy(arrival)
        late["tick"] = late["fact"]["assembly"]["tick"] = 12
        late["fact"].update(timing="late", ready_for_request=False)

        def run(rows, schema=MULTIWAVE_SOURCE_SCHEMA):
            return audit_source_trace(encode({"schema": schema, "evidence_class": "opening_host_source",
                                             "overflow": False, "last_tick": 18000, "events": rows}))

        cases = (
            (events[:-4], "no verified military payment"),
            (events[:-3], "no native production matched a military payment"),
            (events[:-2], "no paid military product reached factory release"),
            (events[:-1], "no released military product completed an authorized handoff"),
            (events, "no paid military product assembled after handoff"),
            (events + [late], "no paid military product assembled on time"),
            (events + [arrival], "no scoped combat effect followed on-time paid assembly"),
            (events + [arrival, effect], "missing post-effect report and decision on a paid delivery"),
        )
        for rows, reason in cases:
            with self.subTest(reason=reason):
                self.assertEqual(run(rows)["disposition"], "incomplete")
                self.assertEqual(run(rows)["reason"], reason)
        live_arrival = copy.deepcopy(arrival)
        live_arrival["fact"]["deadline"] = 11
        live_arrival["fact"]["live_request"] = {
            "binding": dict(binding, revision=2, expires=11, authorization=999),
            "canceled": False, "shortfall": 1, "fulfilled": False,
        }
        self.assertEqual(run(events + [live_arrival, effect])["disposition"], "invalid")
        live_arrival["fact"]["live_request"]["binding"]["authorization"] = binding["authorization"]
        self.assertEqual(run(events + [live_arrival, effect])["reason"],
                         "missing post-effect report and decision on a paid delivery")
        live_arrival["fact"]["live_request"]["canceled"] = True
        self.assertEqual(run(events + [live_arrival, effect])["disposition"], "invalid")
        live_arrival["fact"]["live_request"].update(canceled=False, shortfall=0, fulfilled=True)
        self.assertEqual(run(events + [live_arrival, effect])["disposition"], "invalid")
        self.assertEqual(run(events, SCHEMA), {
            "disposition": "incomplete", "evidence_class": "opening_host_source",
            "reason": "missing post-effect report and decision on a paid delivery",
        })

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

