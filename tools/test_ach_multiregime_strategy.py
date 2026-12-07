import unittest

from tools import ach_multiregime_strategy as panel


class StatisticalPanelTests(unittest.TestCase):
    def test_v3_policy_validation_is_five_action_and_exact_schema(self):
        from tools import strategy_v3_fit_primitives as v3
        policy = v3.export(v3.initialize(0, 3))
        self.assertTrue(panel.valid_policy(policy))
        policy['parameters'][18] = 0.1
        self.assertFalse(panel.valid_policy(policy))
        policy['parameters'][18] = 0.0
        policy['action_names'][3] = 'apply_pressure'
        self.assertFalse(panel.valid_policy(policy))

    def test_v3_same_baseline_doctrine_counts_as_override(self):
        from unittest.mock import patch
        row = {'action': 3, 'baseline': 3, 'applies_doctrine': True, 'inputs_v3': [0.] * 37,
               'mask': [True] * 5}
        result = {'sides': [{'side': 0, 'units': [], 'macro_strategy': {'decisions': [{'policy': row}]}}]}
        summary = {'score': 2., 'successful_objectives': [], 'casualty_metal': 0.,
                   'audit': {'disposition': 'verified'}}
        with patch.object(panel, 'integrity', return_value=True):
            arm = panel.native_arm(result, summary)
        self.assertEqual(arm['overrides'], 1)
        self.assertIsNone(arm['posture'])
        row['baseline'] = 0
        with patch.object(panel, 'integrity', return_value=True):
            arm = panel.native_arm(result, summary)
        self.assertEqual(arm['posture'], 'siege_push')
        row['mask'] = [False, False, False, True, False]
        with patch.object(panel, 'integrity', return_value=True):
            arm = panel.native_arm(result, summary)
        self.assertEqual(arm['overrides'], 1)
        self.assertIsNone(arm['posture'])

    def test_integrity_requires_native_evidence_and_legal_strategy_inputs(self):
        row = {"tick": 7000, "inputs": [0.0] * 25, "mask": [True, True, False, False], "action": 1}
        result = {"schema_version": 2, "ticks": 18000, "rejected_actions": 0,
                  "referee": {"unattributed_casualties": []},
                  "sides": [{"side": 0, "operations_polls_truncated": False,
                             "macro_strategy": {"records_truncated": False, "decisions": [{"policy": row}]},
                             "capability_supply": {"records_truncated": False, "observed_delivery": {
                                 "truncated": False, "native_launches_truncated": False, "native_launch_capture_available": True,
                                 "source_trace": {"schema": "operations-delivery-v2", "last_tick": 17999, "overflow": False,
                                                  "evidence_class": "opening_host_source", "events": []}}}}]}
        summary = {"audit": {"disposition": "incomplete"}, "resource_violations": [], "unresolved_objective_targets": []}
        policy = {"schema_version": 1, "hidden": 0, "parameters": [0.0] * 104,
                  "feature_schema": "ach-strategy-policy-v1", "input_names": panel.STRATEGY_INPUTS,
                  "action_names": panel.STRATEGY_ACTIONS}
        self.assertFalse(panel.integrity(result, summary))
        self.assertTrue(panel.integrity(result, summary, policy=policy))
        self.assertFalse(panel.integrity(result, summary, policy=policy, require_verified=True))
        v2 = {'schema_version': 1, 'hidden': 0, 'parameters': [0.0] * 132,
              'feature_schema': 'ach-strategy-policy-v2', 'input_names': panel.STRATEGY_INPUTS_V2,
              'action_names': panel.STRATEGY_ACTIONS}
        row['inputs_v2'] = row['inputs'] + [0.0] * 7
        self.assertTrue(panel.integrity(result, summary, policy=v2))
        row['inputs_v2'][25] = float('nan')
        self.assertFalse(panel.integrity(result, summary, policy=v2))
        del row['inputs_v2']
        trace = result['sides'][0]['capability_supply']['observed_delivery']['source_trace']
        trace['events'].append({'tick': 1, 'kind': 'unknown', 'fact': {}})
        self.assertFalse(panel.integrity(result, summary, policy=policy))
        trace['events'].clear()
        for key, value in [('schema_version', 2), ('parameters', [0.0]), ('hidden', -1)]:
            original = policy[key]
            policy[key] = value
            self.assertFalse(panel.integrity(result, summary, policy=policy))
            policy[key] = original
        summary['audit'] = None
        self.assertFalse(panel.integrity(result, summary, policy=policy))
        summary['audit'] = {'disposition': 'incomplete'}
        summary['audit']['disposition'] = 'incomplete'
        self.assertTrue(panel.integrity(result, summary, policy=policy))
        summary['audit']['source_audit'] = {'disposition': 'invalid'}
        self.assertFalse(panel.integrity(result, summary, policy=policy))
        del summary['audit']['source_audit']
        result['sides'][0]['capability_supply']['observed_delivery']['native_launch_capture_available'] = False
        self.assertFalse(panel.integrity(result, summary, policy=policy))
        result['sides'][0]['capability_supply']['observed_delivery']['native_launch_capture_available'] = True
        summary['audit']['disposition'] = 'invalid'
        self.assertFalse(panel.integrity(result, summary, policy=policy))
        summary['audit']['disposition'] = 'incomplete'
        row["action"] = 2
        self.assertFalse(panel.integrity(result, summary, policy=policy))
        row["action"] = 1
        result["rejected_actions"] = 1
        self.assertFalse(panel.integrity(result, summary, policy=policy))

    def cases(self):
        rows = []
        for regime in panel.REGIMES:
            for seed in range(4):
                baseline = {"score": 1.0, "objectives": 3, "factory_survived": True, "casualty_metal": 100,
                            "integrity": True, "posture": "reinforce_defense", "overrides": 0}
                learned = dict(baseline, score=1.5, overrides=1,
                               posture="apply_pressure" if regime == "greedy_eco" else "reinforce_defense")
                rows.append({"case_id": f"{regime}-{seed}", "geometry": f"{regime}-{seed}",
                             "seed": len(rows), "regime": regime, "baseline": baseline, "learned": learned})
        return rows

    def test_balanced_adaptive_positive_panel_passes(self):
        result = panel.evaluate(self.cases(), bootstrap_samples=1000)
        self.assertTrue(result["passed"])
        self.assertEqual(result["paired_mean"], 0.5)
        self.assertGreater(result["bootstrap_95_low"], 0)

    def test_development_requires_half_point_and_reports_delivery_witnesses(self):
        rows = self.cases()
        for row in rows:
            row['baseline']['delivery_disposition'] = 'verified'
            row['learned']['delivery_disposition'] = 'incomplete'
            row['learned']['score'] = 1.4
        result = panel.evaluate(rows, bootstrap_samples=100)
        self.assertFalse(result['passed'])
        self.assertEqual(result['delivery_witness']['baseline']['verified_delivery_games'], 16)
        self.assertEqual(result['delivery_witness']['learned']['incomplete_delivery_games'], 16)

    def test_integrity_factory_and_constant_posture_block(self):
        for change in (lambda row: row["learned"].update(integrity=False),
                       lambda row: row["learned"].update(factory_survived=False)):
            rows = self.cases()
            change(rows[0])
            self.assertFalse(panel.evaluate(rows, bootstrap_samples=100)["passed"])
        rows = self.cases()
        for row in rows:
            row["learned"]["posture"] = "reinforce_defense"
        self.assertFalse(panel.evaluate(rows, bootstrap_samples=100)["passed"])

    def test_dominant_postures_use_all_override_decisions(self):
        rows = self.cases()
        for row in rows:
            row['learned']['posture_counts'] = {'reinforce_defense': 100}
        for row in rows:
            if row['regime'] == 'greedy_eco':
                row['learned']['posture'] = 'apply_pressure'
                row['learned']['posture_counts'] = {'reinforce_defense': 100, 'apply_pressure': 1}
        self.assertFalse(panel.evaluate(rows, bootstrap_samples=100)['adaptive'])

    def test_duplicate_geometry_and_seed_rejected(self):
        rows = self.cases()
        rows[1]["geometry"] = rows[0]["geometry"]
        with self.assertRaises(ValueError):
            panel.evaluate(rows)

    def test_regime_probe_uses_leave_one_geometry_out(self):
        features = []
        for regime_index, regime in enumerate(panel.REGIMES):
            for index in range(4):
                vector = [0.0] * 50
                vector[regime_index] = 1.0
                features.append({"regime": regime, "geometry": f"{regime}-{index}", "inputs": vector})
        result = panel.regime_separability(features)
        self.assertEqual(result["accuracy"], 1.0)
        self.assertEqual(result["chance"], 0.25)
        for row in features:
            row["inputs"] = [0.0] * 50
        self.assertLessEqual(panel.regime_separability(features)["accuracy"], 0.25)

    def test_v2_trajectory_probe_accepts_two_32_feature_windows(self):
        rows = []
        for index, regime in enumerate(panel.REGIMES):
            for seed in range(2):
                vector = [0.0] * 64
                vector[index] = 1.0
                rows.append({'regime': regime, 'geometry': f'{regime}-{seed}', 'inputs': vector})
        self.assertEqual(panel.regime_separability(rows)['accuracy'], 1.0)

    def test_single_common_window_includes_every_case(self):
        rows = []
        for index, regime in enumerate(panel.REGIMES):
            for seed in range(2):
                vector = [0.0] * 32; vector[index] = 1.0
                rows.append({'regime': regime, 'geometry': f'{regime}-{seed}', 'inputs': vector})
        self.assertEqual(panel.regime_separability(rows)['accuracy'], 1.0)
        polls = [{'tick': 4000, 'inputs': [1.0] * 32, 'mask': [True, True, False, False]}]
        self.assertEqual(panel.trajectory_summary(polls, feature_count=32, windows=((3000, 7000),)), [1.0] * 32)

    def test_trajectory_requires_both_windows_and_only_free_policy_polls(self):
        def poll(tick, value, mask):
            return {"tick": tick, "inputs": [value] * 25, "mask": mask}
        rows = [poll(3000, 2.0, [True, True, False, False]),
                poll(6999, 4.0, [True, True, False, False]),
                poll(7000, 6.0, [True, True, False, False]),
                poll(12000, 100.0, [True, False, False, False])]
        self.assertEqual(panel.trajectory_summary(rows), [3.0] * 25 + [6.0] * 25)
        with self.assertRaises(ValueError):
            panel.trajectory_summary(rows[:2])

    def test_separability_binary_labels_are_cross_validated_by_geometry(self):
        rows = []
        labels = {name: (name == "greedy_eco") for name in panel.REGIMES}
        for regime in panel.REGIMES:
            for index in range(2):
                rows.append({"regime": regime, "geometry": f"{regime}-{index}",
                             "inputs": [float(labels[regime])] * 50})
        result = panel.regime_separability(rows, binary_labels=labels)
        self.assertEqual(result["binary_accuracy"], 1.0)

    def test_oracle_identity_fallback_and_non_suicidal_integrity(self):
        baseline = {"score": 10.0, "objectives": 3, "integrity": True}
        options = {name: dict(baseline, score=9.0) for name in panel.STRATEGY_ACTIONS}
        options["recover_energy"]["integrity"] = False
        rows = [{"regime": regime, "baseline": baseline, "arms": options}
                for regime in panel.REGIMES for _ in range(2)]
        result = panel.fixed_posture_oracle(rows)
        self.assertEqual(result["mean_gain"], 0.0)
        self.assertEqual(set(result["winners"].values()), {"identity"})
        self.assertTrue(result["integrity"])
        rows[0] = dict(rows[0], arms=dict(options, expand_economy=dict(options["expand_economy"], integrity=False)))
        self.assertFalse(panel.fixed_posture_oracle(rows)["integrity"])

    def test_five_percent_casualty_allowance_requires_one_point_gain(self):
        rows = self.cases()
        for row in rows:
            row["learned"]["casualty_metal"] = 104
        self.assertFalse(panel.evaluate(rows, bootstrap_samples=100)["passed"])
        for row in rows:
            row["learned"]["score"] = 2.1
        self.assertTrue(panel.evaluate(rows, bootstrap_samples=100)["passed"])

    def test_qualification_requires_regime_coverage_even_with_positive_bootstrap(self):
        rows = self.cases()
        for row in rows:
            if row["regime"] in ("early_rush", "delayed_heavy"):
                row["learned"]["score"] = 1.0
            else:
                row["learned"]["score"] = 2.0
        self.assertTrue(panel.evaluate(rows, bootstrap_samples=1000)["passed"])
        self.assertFalse(panel.evaluate(rows, bootstrap_samples=1000, phase="qualification")["passed"])


if __name__ == "__main__":
    unittest.main()
