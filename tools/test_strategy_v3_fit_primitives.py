import unittest

import numpy as np
from tools import strategy_v3_fit_primitives as v3


class V3FitTests(unittest.TestCase):
    def test_initialized_models_reproduce_all_five_teachers(self):
        x = np.zeros((5, 37))
        x[np.arange(5), [21, 22, 23, 36, 24]] = 1
        for hidden in (0, 16, 32):
            model = v3.initialize(hidden, 7)
            np.testing.assert_array_equal(v3.logits(model, x).argmax(axis=1), np.arange(5))
            self.assertTrue(np.all(model[v3.current_indices(hidden)] == 0))
            checkpoint = v3.export(model)
            self.assertEqual(checkpoint['feature_schema'], 'ach-strategy-policy-v3')
            self.assertEqual(checkpoint['hidden'], hidden)
            self.assertEqual(len(checkpoint['input_names']), 37)
            self.assertEqual(len(checkpoint['action_names']), 5)

    def test_six_arm_pairs_use_baseline_anchor_and_all_five_doctrines(self):
        x = np.zeros((1, 37)); x[0, 36] = 1
        data = {'x': x, 'mask': np.ones((1, 5), dtype=bool),
                'scores': np.array([[0., 1., 2., 3., 4., 5.]]), 'weight': np.ones(1)}
        rows, left, right, _ = v3.pairs(data)
        self.assertEqual(len(rows), 14)
        self.assertIn((3, 4), set(zip(left, right)))
        data['mask'][0, 3] = False
        with self.assertRaises(ValueError):
            v3.pairs(data)

    def test_gradient_matches_finite_difference_and_freezes_current_inputs(self):
        x = np.zeros((1, 37)); x[0, 21] = 1; x[0, 32] = .3
        data = {'x': x, 'mask': np.ones((1, 5), dtype=bool),
                'scores': np.array([[0., 0., 2., 4., 6., 8.]]), 'weight': np.ones(1)}
        for hidden in (0, 16, 32):
            model = v3.initialize(hidden, 11)
            loss, grad = v3.loss_gradient(model, data)
            index = 0
            plus = model.copy(); plus[index] += 1e-5
            minus = model.copy(); minus[index] -= 1e-5
            self.assertAlmostEqual((v3.loss_gradient(plus, data)[0] - v3.loss_gradient(minus, data)[0]) / 2e-5,
                                   grad[index], places=5)
            self.assertTrue(np.all(v3.gradient(model, model, data, .01)[v3.current_indices(hidden)] == 0))

    def test_grouped_cv_keeps_geometry_separate_and_bounds_architecture(self):
        rows = []
        regimes = ('greedy_eco', 'fortified_front', 'early_rush', 'energy_crunch')
        for regime_index, regime in enumerate(regimes):
            for variant in range(4):
                n = regime_index * 4 + variant
                x = [0.] * 37; x[21] = 1.; x[32] = regime_index / 4
                rows.append(({'case_id': str(n), 'geometry': str(n), 'seed': n,
                              'split': 'training', 'regime': regime},
                             [(x, [True] * 5, [0., 0., 1., 2., 3., 4.])]))
        result = v3.cross_validate(rows, 0, 3, max_epochs=2, patience=2, interval=1,
                                   l2_values=(.01,), learning_rates=(.01,))
        self.assertEqual(len(result['fold_geometries']), 4)
        self.assertEqual(len(set().union(*map(set, result['fold_geometries']))), 16)
        self.assertEqual(len(result['grid']), 1)
        with self.assertRaises(ValueError):
            v3.cross_validate(rows, 8, 3, max_epochs=2, patience=2, interval=1,
                              l2_values=(.01,), learning_rates=(.01,))
        selected = v3.select_architecture(rows, 3, max_epochs=2, patience=2, interval=1,
                                          l2_values=(.01,), learning_rates=(.01,))
        self.assertEqual(set(selected['architectures']), {0, 16, 32})
        self.assertEqual(selected['selected_hidden'], min(
            selected['architectures'], key=lambda h: selected['architectures'][h]['selected']['best_loss']))
        checkpoint = v3.fit_selected(rows, selected, seed=3)
        self.assertEqual(checkpoint['hidden'], selected['selected_hidden'])
        self.assertTrue(np.all(np.asarray(checkpoint['parameters'])[v3.current_indices(checkpoint['hidden'])] == 0))

    def test_dataset_refuses_case_without_a_comparable_pair(self):
        x = [0.] * 37; x[21] = 1.
        cases = [({'case_id': 'good'}, [(x, [True] * 5, [0., 0., 1., 2., 3., 4.])]),
                 ({'case_id': 'bad'}, [(x, [True, False, False, False, False], [0., 0., 1., 2., 3., 4.])])]
        with self.assertRaises(ValueError):
            v3.dataset(cases)


if __name__ == '__main__':
    unittest.main()
