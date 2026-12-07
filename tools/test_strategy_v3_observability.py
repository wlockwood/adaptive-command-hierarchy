import unittest

from tools import strategy_v3_observability as observability


class ObservabilityTests(unittest.TestCase):
    def cases(self):
        rows = []
        for label, regime in enumerate(observability.REGIMES):
            for family in ('open', 'contested-resource'):
                inputs = [0.] * 37
                inputs[label] = 1.
                inputs[21] = 1.
                if regime == 'fortified_front':
                    inputs[32] = .1
                if regime == 'early_rush':
                    inputs[33] = .1
                rows.append({'case_id': regime + family, 'regime': regime,
                             'geometry': regime + family,
                             'polls': [{'tick': 3000, 'inputs_v3': inputs,
                                        'mask': [True, True, False, False, False]}]})
        return rows

    def test_separable_actor_legal_inputs_pass(self):
        report = observability.evaluate(self.cases())
        self.assertTrue(report['passed'])
        self.assertEqual(report['missing_early_free_polls'], [])

    def test_commander_signal_does_not_substitute_for_turret_or_attacker(self):
        rows = self.cases()
        for row in rows:
            if row['regime'] in ('early_rush', 'fortified_front'):
                row['polls'][0]['inputs_v3'][32:35] = [0., 0., 1.]
        report = observability.evaluate(rows)
        self.assertFalse(report['passed'])
        self.assertEqual(len(report['missing_typed_evidence']), 4)

    def test_energy_free_poll_must_arrive_before_4500(self):
        rows = self.cases()
        next(row for row in rows if row['regime'] == 'energy_crunch')['polls'][0]['tick'] = 4500
        report = observability.evaluate(rows)
        self.assertFalse(report['passed'])
        self.assertEqual(len(report['missing_early_free_polls']), 1)


if __name__ == '__main__':
    unittest.main()
