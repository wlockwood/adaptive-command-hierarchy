import unittest

from tools import analyze_strategy_v2_observations as probe


class ActiveWindowTests(unittest.TestCase):
    def test_v3_prefix_uses_only_finite_free_polls_before_cutoff(self):
        polls = [{'tick': t, 'inputs': [float(t)] * 37, 'mask': mask}
                 for t, mask in ((2100, [True, True, False, False, False]),
                                 (6800, [True, True, False, False, False]),
                                 (14000, [True, True, False, False, False]))]
        summary = probe.active_prefix_summary(polls, 37)
        self.assertEqual(summary[:37], [2100.0] * 37)
        self.assertEqual(summary[37:74], [6800.0] * 37)
        self.assertEqual(summary[74:], [4700.0] * 37)

    def test_short_game_uses_available_observations_without_dropping_case(self):
        polls = [{'tick': t, 'inputs': [float(t)] * 25, 'mask': [True, True, False, False]}
                 for t in (2100, 5000, 6800)]
        summary = probe.active_prefix_summary(polls, 25)
        self.assertEqual(len(summary), 75)
        self.assertEqual(summary[0], 3550.0)
        self.assertEqual(summary[25], 6800.0)
        self.assertEqual(summary[50], 4700.0)

    def test_missing_mid_window_falls_back_to_full_active_prefix(self):
        polls = [{'tick': t, 'inputs': [float(t)] * 32, 'mask': [True, True, False, False]}
                 for t in (2100, 4000)]
        summary = probe.active_prefix_summary(polls, 32)
        self.assertEqual(summary[:32], [3050.0] * 32)
        self.assertEqual(summary[32:64], [3050.0] * 32)
        self.assertEqual(summary[64:], [1900.0] * 32)

    def test_no_free_observations_is_explicit_failure(self):
        with self.assertRaises(ValueError):
            probe.active_prefix_summary([], 25)

    def test_post_prefix_polls_do_not_leak_into_delta(self):
        polls = [{'tick': t, 'inputs': [float(t)] * 25, 'mask': [True, True, False, False]}
                 for t in (2100, 6800, 14000)]
        self.assertEqual(probe.active_prefix_summary(polls, 25)[50:], [4700.0] * 25)

    def test_both_classifiers_hold_out_entire_geometry(self):
        rows = []
        for label in range(4):
            for geometry in range(2):
                rows.append({'regime': str(label), 'geometry': f'{label}-{geometry}',
                             'inputs': [float(i == label) for i in range(4)]})
        result = probe.classify_by_geometry(rows)
        self.assertEqual(result['centroid']['accuracy'], 1.0)
        self.assertEqual(result['logistic']['accuracy'], 1.0)
        self.assertEqual(len(result['logistic']['predictions']), 8)


if __name__ == '__main__':
    unittest.main()
