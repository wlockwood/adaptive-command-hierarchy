import unittest

from tools import strategy_v3_scout_gate as gate


class V3ScoutGateTests(unittest.TestCase):
    def cases(self):
        winners = ('raider_pressure', 'siege_push', 'fortify_defense', 'energy_stabilize')
        rows = []
        for regime, winner in zip(gate.REGIMES, winners):
            for family in gate.FAMILIES:
                scores = {name: 0.0 for name in gate.ARMS}
                scores[winner] = 12.0
                if winner != 'raider_pressure':
                    scores['raider_pressure'] = -2.0
                rows.append({'case_id': regime + family, 'regime': regime, 'family': family,
                             'identity_parity': True,
                             'arms': {name: {'score': score, 'objectives': 2, 'integrity': True}
                                      for name, score in scores.items()}})
        return rows

    def test_diverse_oracle_with_integrity_passes(self):
        result = gate.oracle_gate(self.cases())
        self.assertTrue(result['passed'])
        self.assertEqual(result['oracle_vs_baseline'], 12.0)
        self.assertEqual(result['oracle_vs_best_fixed'], 9.0)

    def test_two_doctrines_cannot_pass_using_baseline_as_third_winner(self):
        rows = self.cases()
        for row in rows:
            if row['regime'] == 'early_rush':
                row['arms']['fortify_defense']['score'] = 0.0
                row['arms']['baseline']['score'] = 12.0
            if row['regime'] == 'energy_crunch':
                row['arms']['energy_stabilize']['score'] = 0.0
                row['arms']['siege_push']['score'] = 12.0
        self.assertFalse(gate.oracle_gate(rows)['passed'])

    def test_each_regime_requires_both_terrain_families(self):
        rows = self.cases()
        rows[0]['family'] = rows[1]['family']
        with self.assertRaises(ValueError):
            gate.oracle_gate(rows)

    def test_any_failed_arm_or_identity_parity_blocks_gate(self):
        rows = self.cases()
        rows[0]['arms']['siege_push']['integrity'] = False
        self.assertFalse(gate.oracle_gate(rows)['passed'])
        rows = self.cases()
        rows[1]['identity_parity'] = False
        self.assertFalse(gate.oracle_gate(rows)['passed'])

    def test_missing_arm_or_nonfinite_score_is_rejected(self):
        rows = self.cases()
        del rows[0]['arms']['identity']
        with self.assertRaises(ValueError):
            gate.oracle_gate(rows)
        rows = self.cases()
        rows[0]['arms']['baseline']['score'] = float('nan')
        with self.assertRaises(ValueError):
            gate.oracle_gate(rows)


if __name__ == '__main__':
    unittest.main()
