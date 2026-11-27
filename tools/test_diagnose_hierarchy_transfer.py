import unittest

from tools.diagnose_hierarchy_transfer import (
    admission_schedule, feature_distribution, legal_margins, operations_summary,
)


class HierarchyTransferDiagnosticTests(unittest.TestCase):
    def test_legal_margins_use_defer_and_exclude_masked_offers(self):
        actor = {
            "hidden": 0, "input_names": ["pressure"], "action_names": ["defer", "llt", "mex"],
            "parameters": [1.0, 2.0, 2.0, 4.0, 100.0, 0.0],
        }
        row = {"inputs": [0.5], "mask": [True, True, False]}
        self.assertEqual(legal_margins(actor, row), {"llt": 2.0})
        self.assertEqual(feature_distribution(["pressure"], [row, {"inputs": [1.5]}]),
                         {"pressure": [0.5, 1.0, 1.5]})
        with self.assertRaisesRegex(ValueError, "width"):
            feature_distribution(["pressure", "duration"], [row])

    def test_an_actor_override_can_leave_delivery_and_objectives_identical(self):
        admitted = {"kind": "admission", "tick": 101, "fact": {"job": 1, "platoon": 2}}
        override = {"kind": "policy", "tick": 100, "fact": {
            "tick": 100, "action": 3, "teacher_action": 0,
            "mask": [True, False, False, True, False], "selected_objective": 8,
            "applies_override": True,
        }}
        result = {"score": 1.25, "successful_objectives": [["destroy", 1, "armlab", 2504.0, 1584.0]]}
        summary = operations_summary({"events": [admitted]}, {"events": [override, admitted]},
                                     (result, result))
        self.assertEqual(len(summary["overrides"]), 1)
        self.assertTrue(summary["delivery_stages"]["admission"]["identical"])
        self.assertEqual(summary["objective_delta"], 0)

    def test_admission_schedule_requires_payment_and_preserves_bound_arrival(self):
        mission = {"id": 4, "revision": 2}
        binding = {"mission": mission, "expires": 900, "request": 8}
        event = lambda kind, tick, **fact: {"kind": kind, "tick": tick, "fact": fact}
        trace = {"events": [
            event("mission", 10, objective=1, order=dict(mission, kind="defend")),
            event("admission", 301, job=7, binding=binding),
            event("admission", 355, job=8, binding=binding),
            event("admission", 610, job=9, binding=binding),
            event("payment", 399, job=7),
            event("payment", 620, job=9),
            event("arrival", 410, job=7, binding=dict(binding, request=99), ready_for_request=True),
            event("arrival", 470, job=7, binding=binding, ready_for_request=True),
        ]}
        self.assertEqual(admission_schedule(trace, 7, 3), [{"step": 3, "offers": [
            {"objective": "defend_primary", "forecast_steps": 3, "outcome": {"ready_after": 2}},
        ]}])

    def test_admission_schedule_uses_only_same_job_scoped_effect_after_assembly(self):
        mission = {"id": 4, "revision": 2}
        binding = {"mission": mission, "expires": 1500, "request": 8}
        event = lambda kind, tick, **fact: {"kind": kind, "tick": tick, "fact": fact}
        effect = lambda tick, job, unit: event("effect", tick, job=job,
            contribution={"native": {"tick": tick, "source": unit}})
        trace = {"events": [
            event("mission", 10, objective=1, order=dict(mission, kind="defend")),
            event("admission", 301, job=7, binding=binding),
            event("payment", 399, job=7),
            effect(440, 7, 10),
            event("arrival", 470, job=7, binding=binding, ready_for_request=True,
                  assembly={"tick": 469, "scope": {"unit": 10}}),
            effect(490, 7, 11),
            effect(500, 8, 10),
            effect(775, 7, 10),
        ]}
        read_outcome = lambda: admission_schedule(trace, 9, 3, observed_effects=True)[0]["offers"][0]["outcome"]
        self.assertEqual(read_outcome(), {"ready_then_effect": {"ready_after": 2, "effect_after": 4}})
        trace["events"].pop()
        self.assertEqual(read_outcome(), {"ready_then_effect": {"ready_after": 2, "effect_after": None}})
