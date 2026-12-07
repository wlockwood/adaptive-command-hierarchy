import unittest
from unittest.mock import patch
from copy import deepcopy
import numpy as np

from tools import ach_multiregime_all_pairs as fit


class AllPairsTests(unittest.TestCase):
    def test_v3_no_go_never_passes_the_training_gate(self):
        for oracle, observed in ((False, True), (True, False), (False, False)):
            with self.assertRaises(ValueError):
                fit.require_v3_scout_pass({'passed': oracle}, {'passed': observed})
        fit.require_v3_scout_pass({'passed': True}, {'passed': True})

    def test_v3_scout_audit_refuses_a_claim_without_fresh_audit_output(self):
        with self.assertRaises(ValueError):
            fit.audit_v3_scout_gate({'schema': 'ach-strategy-v3-scout-gate-v1',
                                     'oracle': {'passed': True},
                                     'observability': {'passed': True}}, None)

    def test_v3_fit_selects_one_actor_only_from_complete_balanced_training_rows(self):
        from tools.strategy_v3_scout_gate import REGIMES
        rows = []
        for regime_index, regime in enumerate(REGIMES):
            for variant in range(4):
                n = regime_index * 4 + variant
                features = [0.] * 37; features[21] = 1.; features[32] = regime_index / 4
                case = {'case_id': str(n), 'geometry': str(n), 'seed': n,
                        'split': 'training', 'regime': regime}
                rows.append((case, [(features, [True] * 5, [0., 0., 1., 2., 3., 4.])]))
        result, actor = fit.fit_v3_rows(rows, 3, 2, 2, interval=1,
                                        l2_values=(.01,), learning_rates=(.01,))
        self.assertEqual(actor['hidden'], result['selected_hidden'])
        self.assertEqual(set(result['architectures']), {0, 16, 32})
        with self.assertRaises(ValueError):
            fit.fit_v3_rows(rows[:-1], 3, 2, 2, interval=1)

    def test_v3_capture_actor_set_has_five_fixed_doctrines_and_identity(self):
        from tools.run_unfiltered_strategy_training import capture_actors
        actors = capture_actors('v3')
        self.assertEqual(set(actors), set(fit.ARM_NAMES_V3) | {'identity'})
        self.assertIsNone(actors['baseline'][0])
        self.assertEqual(actors['identity'][0]['feature_schema'], 'ach-strategy-policy-v3')
    def test_v2_wide_models_preserve_identity_and_frozen_current_weights(self):
        data = self.data()
        data['x'] = np.column_stack((data['x'], np.zeros((2, 7))))
        for hidden in (16, 32):
            model = fit.initialize(hidden, 9, schema='v2')
            np.testing.assert_allclose(fit.base.logits(model, data['x']), [[16, 0, 0, 0]] * 2, atol=1e-12)
            self.assertEqual(fit.base.export(model)['hidden'], hidden)
            index = hidden * 33 + 1
            delta = np.zeros_like(model); delta[index] = 1e-5
            numerical = (fit.loss(model + delta, data) - fit.loss(model - delta, data)) / 2e-5
            self.assertAlmostEqual(fit.gradient(model, model, data, 0.01)[index], numerical, places=6)
            trained = fit.fit(data, hidden, 9, epochs=2, l2=0.01, learning_rate=0.03, schema='v2')
            np.testing.assert_array_equal(trained[fit.current_indices(hidden, 32)], 0)

    def test_five_arm_pairs_supervise_recover_energy(self):
        data = self.data()
        data['scores'] = np.column_stack((data['scores'], np.full(2, 8.0)))
        model = fit.initialize(0, 9)
        original = fit.loss(model, data)
        changed = dict(data, scores=data['scores'].copy())
        changed['scores'][:, 4] = -8.0
        self.assertNotEqual(original, fit.loss(model, changed))

    def test_v2_training_capture_reserves_every_legal_action(self):
        from tools.run_unfiltered_strategy_training import capture_actors
        actors = capture_actors('v2')
        self.assertEqual(list(actors), list(fit.ARM_NAMES_V2) + ['identity'])
        self.assertEqual(actors['recover_energy'][0]['feature_schema'], 'ach-strategy-policy-v2')

    def test_new_registration_requires_recovery_in_every_case(self):
        cases = [f'case-{i}' for i in range(16)]
        reservation = {'schema': 'ach-strategy-unfiltered-reservation-v1', 'manifest_sha256': 'hash',
                       'cases': cases, 'arms': list(fit.ARM_NAMES_V2) + ['identity'], 'sealed_calls': 0}
        receipt = {'schema': 'ach-strategy-unfiltered-native-v1', 'manifest_sha256': 'hash',
                   'completed': {case: {} for case in cases}, 'failed': {}, 'scheduled': 96,
                   'registered': 96, 'sealed_calls': 0}
        fit.validate_registration(cases, 'hash', reservation, receipt)
        receipt['registered'] = 95
        with self.assertRaises(ValueError):
            fit.validate_registration(cases, 'hash', reservation, receipt)

    def test_folds_accept_new_four_regimes_without_crossing_geometry(self):
        regimes = ('greedy_eco', 'fortified_front', 'early_rush', 'energy_crunch')
        cases = [{'case_id': f'{r}-{i}', 'geometry': f'{r}-{i}', 'seed': j * 10 + i,
                  'regime': r, 'split': 'training'} for j, r in enumerate(regimes) for i in range(4)]
        folds = fit.base.grouped_folds(cases)
        self.assertEqual(len(folds), 4)
        self.assertEqual(len(set.union(*folds)), 16)

    def test_v2_cv_runs_each_requested_width_with_five_arm_cases(self):
        rows = []
        for regime in ('greedy_eco', 'fortified_front', 'early_rush', 'energy_crunch'):
            for i in range(4):
                x = [0.0] * 32; x[21] = 1.0
                case = {'case_id': f'{regime}-{i}', 'geometry': f'{regime}-{i}',
                        'seed': len(rows), 'regime': regime, 'split': 'training'}
                rows.append((case, [(x, [True] * 4, [0., 1., 2., 3., 4.])]))
        for hidden in (0, 16, 32):
            cv = fit.cross_validate(rows, hidden, 7, max_epochs=2, patience=1, interval=1,
                                    l2_values=(.01,), learning_rates=(.03,), schema='v2')
            self.assertEqual(len(cv['fold_geometries']), 4)
            self.assertTrue(np.isfinite(cv['selected']['best_loss']))

    def test_scout_gate_rejects_unpassed_oracle_before_training(self):
        gate = {'schema': 'ach-strategy-scout-gate-v1', 'oracle': {'passed': False},
                'observability_passed': True}
        with self.assertRaises(ValueError):
            fit.validate_scout_gate(gate)

    def data(self):
        x = np.zeros((2, 25)); x[:, 21] = 1; x[:, 17:21] = [[1, 0, 0, 0], [0, 1, 0, 0]]
        return {'x': x, 'mask': np.ones((2, 4), dtype=bool),
                'scores': np.tile([0., 0., 2., 4.], (2, 1)), 'weight': np.ones(2) / 2}

    def test_same_state_uses_all_distinct_legal_arm_pairs(self):
        data = self.data(); model = fit.initialize(0, 7)
        loss = fit.loss(model, data)
        changed = dict(data, scores=data['scores'].copy())
        changed['scores'][:, 3] = -4
        self.assertTrue(np.isfinite(loss) and loss >= 0)
        self.assertNotEqual(loss, fit.loss(model, changed))
        self.assertGreater(fit.pair_count(data), 0)

    def test_zero_current_weights_and_gradient_match(self):
        data = self.data()
        for hidden in (0, 8):
            model = fit.initialize(hidden, 9)
            np.testing.assert_allclose(fit.base.logits(model, data['x']), [[16, 0, 0, 0]] * 2, atol=1e-12)
            grad = fit.gradient(model, model, data, 0.01)
            indices = fit.current_indices(hidden)
            np.testing.assert_array_equal(model[indices], 0)
            np.testing.assert_array_equal(grad[indices], 0)
            index = 0 if hidden == 0 else 208
            delta = np.zeros_like(model); delta[index] = 1e-5
            numerical = (fit.loss(model + delta, data) - fit.loss(model - delta, data)) / 2e-5
            self.assertAlmostEqual(grad[index], numerical, places=6)
            trained = fit.fit(data, hidden, 9, epochs=20, l2=0.01, learning_rate=0.03)
            np.testing.assert_array_equal(trained[indices], 0)
            np.testing.assert_array_equal(trained, fit.fit(data, hidden, 9, epochs=20, l2=0.01, learning_rate=0.03))

    def test_v2_identity_and_current_posture_weights(self):
        data = self.data(); data['x'] = np.column_stack((data['x'], np.zeros((2, 7))))
        for hidden in (0, 8):
            model = fit.initialize(hidden, 9, schema='v2')
            np.testing.assert_allclose(fit.base.logits(model, data['x']), [[16, 0, 0, 0]] * 2, atol=1e-12)
            np.testing.assert_array_equal(model[fit.current_indices(hidden, 32)], 0)
            gradient = fit.gradient(model, model, data, 0.01)
            delta = np.zeros_like(model); index = 0 if hidden == 0 else 264; delta[index] = 1e-5
            self.assertAlmostEqual(gradient[index], (fit.loss(model + delta, data) - fit.loss(model - delta, data)) / 2e-5, places=6)
            trained = fit.fit(data, hidden, 9, epochs=5, l2=0.01, learning_rate=0.03, schema='v2')
            np.testing.assert_array_equal(trained[fit.current_indices(hidden, 32)], 0)
            self.assertEqual(fit.base.export(trained)['feature_schema'], 'ach-strategy-policy-v2')

    def test_rejects_no_comparable_pairs_and_nonfinite_scores(self):
        data = self.data(); data['mask'][:] = [True, False, False, False]
        with self.assertRaises(ValueError): fit.loss(fit.initialize(0, 1), data)

    def test_geometry_cv_uses_only_training_cases_and_finite_losses(self):
        rows = []
        for regime in fit.base.REGIMES:
            for i in range(4):
                case = {'case_id': regime + str(i), 'geometry': regime + str(i),
                        'seed': len(rows), 'regime': regime, 'split': 'training'}
                data = self.data()
                examples = [(x, mask, scores) for x, mask, scores in zip(data['x'], data['mask'], data['scores'])]
                rows.append((case, examples))
        cv = fit.cross_validate(rows, 0, 7, max_epochs=30, patience=20, interval=10,
                                l2_values=(0.01,), learning_rates=(0.03,))
        self.assertEqual(len(cv['fold_geometries']), 4)
        self.assertTrue(all(np.isfinite(point['mean_loss']) for point in cv['grid'][0]['curve']))

    def test_dataset_rejects_invalid_masks_and_cases_without_comparable_arms(self):
        x = [0.0] * 25; x[21] = 1.0
        scores = [0.0, 0.0, 1.0, 2.0]
        for mask in ([True, 2, False, False], [True, False, False, False]):
            with self.assertRaises(ValueError):
                fit.dataset([({'case_id': 'case'}, [(x, mask, scores)])])
        data = self.data(); data['scores'][0, 0] = np.nan
        with self.assertRaises(ValueError): fit.loss(fit.initialize(0, 1), data)

    def test_matched_examples_use_only_identity_polls_and_require_exact_parity(self):
        x = [0.0] * 25; x[21] = 1.0
        poll = {'inputs': x, 'mask': [True, True, True, False], 'action': 0, 'baseline': 0}
        raw = {'sides': [{'side': 0, 'macro_strategy': {'decisions': [{'policy': poll}]},
                          'capability_supply': {'observed_delivery': {'source_trace': {'events': []}}}}]}
        summary = {key: [] for key in fit.PARITY_FIELDS}
        summaries = {name: dict(summary, score=float(index)) for index, name in enumerate(fit.ARM_NAMES)}
        summaries['identity'] = dict(summaries['baseline'], strategy_overrides=0)
        raw_arms = {name: deepcopy(raw) for name in (*fit.ARM_NAMES, 'identity')}
        models = {'identity': fit.base.export(fit.base.initialize(0, 0))}
        models.update(fit.base.strategy_posture_preferences(models['identity']))
        with patch.object(fit, 'integrity', return_value=True):
            examples = fit.matched_examples(raw_arms, summaries, models)
            self.assertEqual(examples[0][0], x)
            self.assertEqual(examples[0][2], [0., 1., 2., 3.])
            raw_arms['identity']['sides'][0]['extra_native_state'] = 42
            with self.assertRaises(ValueError): fit.matched_examples(raw_arms, summaries, models)
            del raw_arms['identity']['sides'][0]['extra_native_state']
            summaries['identity']['strategy_overrides'] = 1
            with self.assertRaises(ValueError): fit.matched_examples(raw_arms, summaries, models)
            summaries['identity']['strategy_overrides'] = 0
            identity_v2 = fit.base.export(fit.base.initialize(0, 0, 'v2'))
            models = {'identity': identity_v2, **fit.base.strategy_posture_preferences(identity_v2)}
            raw_arms['identity']['sides'][0]['macro_strategy']['decisions'][0]['policy']['inputs_v2'] = x + [0.0] * 7
            self.assertEqual(len(fit.matched_examples(raw_arms, summaries, models)[0][0]), 32)
        data = self.data(); data['mask'][0, 0] = False
        with self.assertRaises(ValueError): fit.loss(fit.initialize(0, 1), data)

    def test_v3_matched_examples_include_all_six_scores_and_identity_polls(self):
        from tools import strategy_v3_fit_primitives as v3
        identity = v3.export(v3.initialize(0, 0))
        models = {'identity': identity, **v3.fixed_preferences(identity)}
        x = [0.] * 37; x[21] = 1.
        poll = {'inputs': x[:25], 'inputs_v3': x, 'mask': [True] * 5, 'action': 0, 'baseline': 0}
        raw = {'sides': [{'side': 0, 'macro_strategy': {'decisions': [{'policy': poll}]},
                          'capability_supply': {'observed_delivery': {'source_trace': {'events': []}}}}]}
        summaries = {name: {key: [] for key in fit.PARITY_FIELDS} for name in fit.ARM_NAMES_V3}
        for i, name in enumerate(fit.ARM_NAMES_V3): summaries[name]['score'] = float(i)
        summaries['identity'] = dict(summaries['baseline'], strategy_overrides=0)
        raw_arms = {name: deepcopy(raw) for name in (*fit.ARM_NAMES_V3, 'identity')}
        with patch.object(fit, 'integrity', return_value=True):
            examples = fit.matched_examples(raw_arms, summaries, models)
        self.assertEqual(examples[0][0], x)
        self.assertEqual(examples[0][2], [0., 1., 2., 3., 4., 5.])

    def test_arm_scenarios_are_bound_to_one_registered_case(self):
        source = {'name': 'case', 'seed': 9, 'map_path': 'map.json', 'catalog_path': 'catalog.json',
                  'macro_strategy_per_side': [{}, None]}
        scenarios = {}; raws = {}
        for name in (*fit.ARM_NAMES, 'identity'):
            scenario = deepcopy(source); scenario.update(name=f'case [{name}]', map_path='pinned-map',
                                                       catalog_path='pinned-catalog', operations_policy_per_side=[None, None])
            scenarios[name] = scenario; raws[name] = {'name': scenario['name'], 'seed': 9}
        fit.bind_scenarios(raws, scenarios, source, 'pinned-map', 'pinned-catalog')
        scenarios['apply_pressure']['seed'] = 10
        with self.assertRaises(ValueError):
            fit.bind_scenarios(raws, scenarios, source, 'pinned-map', 'pinned-catalog')

    def test_v3_scenarios_require_the_opt_in_flag_on_each_actor(self):
        from tools import strategy_v3_fit_primitives as v3
        source = {'name': 'case', 'seed': 9, 'map_path': 'map.json', 'catalog_path': 'catalog.json',
                  'macro_strategy_per_side': [{}, None]}
        identity = v3.export(v3.initialize(0, 0))
        actors = {'baseline': None, 'identity': identity, **v3.fixed_preferences(identity)}
        scenarios, raws = {}, {}
        for name in (*fit.ARM_NAMES_V3, 'identity'):
            scenario = deepcopy(source)
            scenario.update(name=f'case [{name}]', map_path='pinned-map', catalog_path='pinned-catalog',
                            operations_policy_per_side=[None, None])
            if actors[name] is not None:
                scenario['macro_strategy_per_side'][0].update(posture_policy=actors[name], doctrine_actuation=True)
            scenarios[name] = scenario; raws[name] = {'name': scenario['name'], 'seed': 9}
        fit.bind_scenarios(raws, scenarios, source, 'pinned-map', 'pinned-catalog', fit.ARM_NAMES_V3)
        scenarios['siege_push']['macro_strategy_per_side'][0]['doctrine_actuation'] = False
        with self.assertRaises(ValueError):
            fit.bind_scenarios(raws, scenarios, source, 'pinned-map', 'pinned-catalog', fit.ARM_NAMES_V3)

    def test_registration_requires_every_predeclared_arm_and_case(self):
        cases = [f'case-{i}' for i in range(16)]
        reservation = {'schema': 'ach-strategy-unfiltered-reservation-v1', 'manifest_sha256': 'hash',
                       'cases': cases, 'arms': list(fit.ARM_NAMES) + ['identity'], 'sealed_calls': 0}
        receipt = {'schema': 'ach-strategy-unfiltered-native-v1', 'manifest_sha256': 'hash',
                   'completed': {case: {} for case in cases}, 'failed': {}, 'scheduled': 80,
                   'registered': 80, 'sealed_calls': 0}
        fit.validate_registration(cases, 'hash', reservation, receipt)
        del receipt['completed'][cases[0]]
        with self.assertRaises(ValueError): fit.validate_registration(cases, 'hash', reservation, receipt)

    def test_v3_registration_requires_all_seven_arms_for_every_case(self):
        cases = [f'case-{i}' for i in range(16)]
        reservation = {'schema': 'ach-strategy-unfiltered-reservation-v1', 'manifest_sha256': 'hash',
                       'cases': cases, 'arms': list(fit.ARM_NAMES_V3) + ['identity'], 'sealed_calls': 0}
        receipt = {'schema': 'ach-strategy-unfiltered-native-v1', 'manifest_sha256': 'hash',
                   'completed': {case: {} for case in cases}, 'failed': {}, 'scheduled': 112,
                   'registered': 112, 'sealed_calls': 0}
        fit.validate_registration(cases, 'hash', reservation, receipt)
        receipt['registered'] -= 1
        with self.assertRaises(ValueError): fit.validate_registration(cases, 'hash', reservation, receipt)

    def test_loader_rejects_changed_reservation_before_reading_games(self):
        manifest = {'cases': [{'map_geometry_sha256': 'geometry'}]}
        receipt = {'reservation': 'reservation.json', 'reservation_sha256': 'expected'}
        with patch.object(fit.base, 'read', side_effect=[manifest, receipt]), \
             patch.object(fit.base, 'grouped_folds'), \
             patch.object(fit.base, 'sha', side_effect=['manifest-hash', 'different']):
            with self.assertRaisesRegex(ValueError, 'reservation hash mismatch'):
                fit.load_cases('manifest.json', 'receipt.json')

    def test_native_snapshot_rejects_swapped_consumed_scenario(self):
        with patch.object(fit.base, 'sha', side_effect=['bad', 'qual', 'map', 'catalog']):
            with self.assertRaisesRegex(ValueError, 'consumed native input'):
                fit.verify_native_snapshots('arm/native/result.json', 'scenario', 'qual', 'map', 'catalog')

    def test_canonical_summary_rejects_changed_score(self):
        with self.assertRaisesRegex(ValueError, 'summary differs'):
            fit.verify_summary({'score': 2.0}, {'score': 1.0})
        fit.verify_summary({'objectives': [[1, 2]]}, {'objectives': [(1, 2)]})

    def test_v2_probe_requires_improved_leave_geometry_out_separability(self):
        probe = {'schema': 'ach-strategy-v2-separability-v1', 'status': 'passed', 'manifest_sha256': 'm',
                 'receipt_sha256': 'r', 'v1_accuracy': 0.5, 'v2_accuracy': 0.75}
        fit.validate_v2_probe(probe, 'm', 'r')
        probe['v2_accuracy'] = 0.5
        with self.assertRaises(ValueError): fit.validate_v2_probe(probe, 'm', 'r')

    def test_v2_probe_protocol_rejects_changed_amendment_receipt(self):
        probe = {'reservation': 'reservation.json', 'reservation_sha256': 'expected',
                 'manifest_sha256': 'm', 'receipt_sha256': 'r', 'windows': [[3000, 7000]]}
        with patch.object(fit.base, 'sha', return_value='changed'):
            with self.assertRaises(ValueError): fit.validate_v2_probe_protocol(probe)

    def test_v2_capture_requires_both_schema1_parity_cases(self):
        from tools.run_unfiltered_strategy_training import validate_schema1_parity
        receipt = {'binary_sha256': 'hash', 'schema1_exposed_parity_calls': 2,
                   'sealed_qualification_calls': 0, 'legacy': [{'exact': True}, {'exact': True}]}
        validate_schema1_parity(receipt, 'hash')
        receipt['legacy'][1]['exact'] = False
        with self.assertRaises(ValueError): validate_schema1_parity(receipt, 'hash')


if __name__ == '__main__':
    unittest.main()
