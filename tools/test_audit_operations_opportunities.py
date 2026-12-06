import unittest

from tools.audit_operations_opportunities import summarize


def poll(tick, mask, free, active_raid=False):
    inputs = [0.] * 48
    inputs[2], inputs[3], inputs[5], inputs[16] = 0.9, 0.4, float(active_raid), 1.
    return {"tick": tick, "inputs": inputs, "mask": mask,
            "producer_free": free, "budget_available": True}


class OperationsOpportunityAuditTests(unittest.TestCase):
    def test_sampled_availability_is_not_claimed_to_preserve_legal_choices(self):
        rows = [poll(30, [True, True, False, True, False], False),
                poll(60, [True, True, False, False, False], True, True)]
        raw = {"sides": [{"side": 0, "macro_strategy": {"multiwave_operations_polls": rows},
                          "capability_supply": {"records_truncated": False, "records": [],
                            "observed_delivery": {"source_trace": {"overflow": False, "events": []}}}}]}
        report = summarize(raw)
        self.assertEqual(report["counts"]["priority_gate_possible_raid_slot_absent"], 1)
        self.assertIsNone(report["underpopulated_polls"][0]["guard"])
        self.assertEqual(report["overlaps"][0]["ticks_to_next_sampled_poll"], 30)
        self.assertEqual(report["overlaps"][0]["streaming_cash_evidence_at_next_poll"], "unknown")
        self.assertEqual(report["overlaps"][0]["candidate_still_legal_at_next_poll"], "not_established")

    def test_admission_is_not_claimed_as_payment(self):
        rows = [poll(30, [True, True, False, True, False], True)]
        events = [{"tick": 45, "kind": "admission", "fact": {"job": 4}},
                  {"tick": 46, "kind": "admission", "fact": {"job": 5}},
                  {"tick": 80, "kind": "payment", "fact": {"job": 5}}]
        raw = {"sides": [{"side": 0, "macro_strategy": {"multiwave_operations_polls": rows},
                          "capability_supply": {"records_truncated": False, "records": [],
                            "observed_delivery": {"source_trace": {"overflow": False, "events": events}}}}]}
        result = summarize(raw)["admissions_after_qualifying_polls"]
        self.assertEqual(result[0]["note"], "admission alone is not payment")
        self.assertIsNone(result[0]["payment_tick"])
        self.assertEqual(result[1]["payment_tick"], 80)


if __name__ == "__main__":
    unittest.main()
