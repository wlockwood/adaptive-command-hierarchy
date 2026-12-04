import unittest
from unittest.mock import patch
from copy import deepcopy
import numpy as np

from tools import ach_multiregime_all_pairs as fit


class AllPairsTests(unittest.TestCase):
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
