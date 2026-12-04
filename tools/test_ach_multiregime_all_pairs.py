import unittest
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
        data = self.data(); data['mask'][0, 0] = False
        with self.assertRaises(ValueError): fit.loss(fit.initialize(0, 1), data)


if __name__ == '__main__':
    unittest.main()
