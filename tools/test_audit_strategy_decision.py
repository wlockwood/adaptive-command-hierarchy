import unittest

from tools.audit_strategy_decision import paid_chain_effects
from tools.run_strategy_decision_diagnostic import causal_scope_verified


class DecisionAttributionTests(unittest.TestCase):
    def test_lease_and_request_changes_do_not_count_as_paid_effect(self):
        self.assertEqual(paid_chain_effects([], [], 20), {"gained": [], "lost": []})

    def test_work_admitted_before_anchor_is_reported_separately(self):
        earlier = {"admitted_tick": 10, "paid_tick": 21, "effect_tick": 23, "consumed_tick": 24}
        later = dict(earlier, admitted_tick=20)
        self.assertEqual(paid_chain_effects([], [earlier, later], 20), {"gained": [later], "lost": []})

    def test_distinct_verified_job_counts_with_a_matching_control(self):
        same = {"admitted_tick": 20, "paid_tick": 21, "effect_tick": 23, "consumed_tick": 24}
        other = dict(same, definition="armpw")
        self.assertEqual(paid_chain_effects([same], [same, other], 20), {"gained": [other], "lost": []})

    def test_new_request_revision_does_not_count_as_a_physical_change(self):
        before = {"admitted_tick": 20, "paid_tick": 21, "effect_tick": 23, "consumed_tick": 24,
                  "definition": "armpw", "mission_kind": "defend", "mission_target": 404,
                  "binding": {"revision": 1}}
        after = dict(before, binding={"revision": 2})
        self.assertEqual(paid_chain_effects([before], [after], 20, physical=True),
                         {"gained": [], "lost": []})

    def test_mismatched_prefix_prevents_causal_scope_claim(self):
        trace = {"same_actor_observation": True, "same_recorded_prefix": True,
                 "pre_poll_checkpoint_matches": True,
                 "branch_poll": {"policy": {"action": 2, "mask": [True] * 4}}}
        result = {"trace": trace, "hard_integrity": True, "only_registered_override": True}
        self.assertTrue(causal_scope_verified(result, "apply_pressure"))
        trace["same_recorded_prefix"] = False
        self.assertFalse(causal_scope_verified(result, "apply_pressure"))
