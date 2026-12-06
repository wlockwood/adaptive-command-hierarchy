import unittest

from tools.run_operations_headroom import first_anchor, lens, paid_after, paid_within_hold
from tools.continue_operations_preflight import classify


class OperationsHeadroomTests(unittest.TestCase):
    def test_first_anchor_is_first_funded_free_two_objective_poll(self):
        def poll(tick, free=True, budget=True, mask=None):
            return {"tick": tick, "producer_free": free, "budget_available": budget,
                    "mask": mask or [True, True, True, False, False]}
        rows = [poll(90), poll(10, free=False), poll(60), poll(50, budget=False),
                poll(40, mask=[True, True, False, False, False])]
        self.assertEqual(first_anchor(rows)["tick"], 60)
        self.assertIsNone(first_anchor([poll(16500)]))

    def test_tradeoff_lens_never_calls_lost_objective_strict_pareto(self):
        base = {"successful_objectives": [["protect", 1]], "score": 10., "casualty_metal": 100.}
        changed = {"successful_objectives": [["destroy", 2], ["destroy", 3]],
                   "score": 12., "casualty_metal": 90.}
        result = lens(base, changed, {1}, {1})
        self.assertFalse(result["strict_pareto"])
        self.assertTrue(result["tradeoff_positive"])
        self.assertEqual(result["net_objective_delta"], 1)
        self.assertFalse(lens(base, changed, {1}, set())["tradeoff_positive"])

    def test_unpaid_admission_is_not_a_paid_job(self):
        events = [{"kind": "admission", "tick": 5, "fact": {"job": 1}},
                  {"kind": "admission", "tick": 6, "fact": {"job": 2}},
                  {"kind": "payment", "tick": 8, "fact": {"job": 2}}]
        raw = {"sides": [{"side": 0, "capability_supply": {"observed_delivery": {
            "source_trace": {"events": events}}}}]}
        self.assertEqual([r["job"] for r in paid_after(raw, 0)], [2])
        self.assertEqual(paid_within_hold(raw, {"tick": 5})["job"], 2)
        self.assertIsNone(paid_within_hold(raw, {"tick": 5999}))

    def test_incomplete_delivery_cannot_pass_preflight(self):
        events = [{"kind": "admission", "tick": 6, "fact": {"job": 2}},
                  {"kind": "payment", "tick": 8, "fact": {"job": 2}}]
        raw = {"sides": [{"side": 0, "units": [{"unit": 1, "role": "factory", "active": True, "health": 1.}],
                          "capability_supply": {"factory_ready_wakes_omitted": 0,
                              "observed_delivery": {"source_trace": {"events": events}}}}]}
        poll = {"tick": 5, "producer_free": True, "budget_available": True,
                "mask": [True, True, True, False, False], "action": 1, "baseline": 1}
        record = {"polls": {"operations": [poll]}, "run_valid": False,
                  "summary": {"audit": {"disposition": "incomplete"}}}
        result = classify(record, raw)
        self.assertFalse(result["eligible"])
        self.assertFalse(result["checks"]["delivery_verified"])


if __name__ == "__main__":
    unittest.main()
