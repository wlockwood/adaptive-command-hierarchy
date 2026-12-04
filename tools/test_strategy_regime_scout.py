import unittest

from tools import strategy_regime_scout as scout


class ScoutGateTests(unittest.TestCase):
    def test_energy_evidence_requires_observed_deficit_by_3500(self):
        poll = {'tick': 3000, 'inputs': [0.0] * 25, 'inputs_v2': [0.0] * 32,
                'mask': [True, True, False, False]}
        poll['inputs'][2] = 0.3
        poll['inputs'][3] = -0.1
        self.assertTrue(scout.early_regime_evidence('energy_crunch', [poll], {}))
        poll['inputs'][3] = 0.1
        self.assertFalse(scout.early_regime_evidence('energy_crunch', [poll], {}))
        poll['inputs'][3] = -0.1; poll['tick'] = 4000
        self.assertFalse(scout.early_regime_evidence('energy_crunch', [poll], {}))

    def test_early_enemy_evidence_is_required_for_each_regime(self):
        poll = {'tick': 4000, 'inputs': [0.0] * 25, 'inputs_v2': [0.0] * 32,
                'mask': [True, True, False, False]}
        raw = {'sides': [{'side': 1, 'jobs': [{'definition': 'armllt', 'completed_tick': 3000}]}]}
        self.assertFalse(scout.early_regime_evidence('fortified_front', [poll], raw))
        poll['inputs_v2'][28] = 0.1
        self.assertFalse(scout.early_regime_evidence('fortified_front', [poll], raw))
        self.assertFalse(scout.early_regime_evidence('early_rush', [poll], raw))
        self.assertFalse(scout.early_regime_evidence('greedy_eco', [poll], raw))
        poll['inputs_v2'][29] = 0.1
        self.assertTrue(scout.early_regime_evidence('greedy_eco', [poll], raw))

    def test_energy_crunch_keeps_required_start_and_adds_paid_factory_work(self):
        scenario = {'seed': 1, 'starting_resources': {'metal': 1000, 'energy': 1000},
                    'starts': [{'position': {'x': 100, 'z': 100}}, {'position': {'x': 900, 'z': 900}}],
                    'plans': [[{'definition': 'armlab', 'position': {'x': 300, 'z': 300}, 'facing': 'east'}],
                              [{'kind': 'produce', 'definition': 'armpw', 'not_before_tick': 3200}]]}
        world = {'width': 1024, 'depth': 1024, 'metal_nodes': [{'x': 150, 'z': 150, 'y': 1, 'yield_value': 2000}]}
        modified, _ = scout.craft_case(scenario, world, 'energy_crunch', 'open', 2)
        self.assertEqual(modified['starting_resources'], {'metal': 1000, 'energy': 1000})
        self.assertEqual(modified['plans'][0][-1]['definition'], 'armwar')
        self.assertEqual(scenario['seed'], 1)

    def test_second_iteration_delays_solar_and_preserves_valid_start(self):
        scenario = {'seed': 1, 'starting_resources': {'metal': 1000, 'energy': 1000},
                    'starts': [{'position': {'x': 100, 'z': 100}}, {'position': {'x': 900, 'z': 900}}],
                    'plans': [[{'kind': 'build', 'definition': 'armlab', 'position': {'x': 300, 'z': 300}, 'facing': 'east'},
                               {'kind': 'build', 'definition': 'armsolar'}],
                              [{'kind': 'produce', 'definition': 'armpw'}]]}
        world = {'width': 1024, 'depth': 1024, 'metal_nodes': [{'x': 150, 'z': 150, 'y': 1, 'yield_value': 2000}]}
        revised, _ = scout.craft_case(scenario, world, 'energy_crunch', 'open', 2, iteration=2)
        self.assertEqual(revised['plans'][0][1]['not_before_tick'], 6000)
        self.assertEqual(revised['starting_resources']['energy'], 1000)

    def cases(self):
        result = []
        for regime, winner in zip(scout.REGIMES, ('apply_pressure', 'expand_economy',
                                                   'reinforce_defense', 'recover_energy')):
            for index in range(2):
                scores = {arm: 0.0 for arm in scout.ARMS}
                scores[winner] = 12.0
                if winner != 'apply_pressure':
                    scores['apply_pressure'] = -4.0
                result.append({'case_id': f'{regime}-{index}', 'regime': regime,
                               'family': ('open', 'split_lane')[index],
                               'arms': {arm: {'score': score, 'objectives': 2, 'integrity': True}
                                        for arm, score in scores.items()}, 'identity_parity': True})
        return result

    def test_passes_only_with_real_oracle_advantage(self):
        result = scout.oracle_gate(self.cases())
        self.assertTrue(result['passed'])
        self.assertGreaterEqual(result['oracle_vs_best_fixed'], 4)

    def test_missing_case_or_bad_integrity_fails_closed(self):
        cases = self.cases()
        with self.assertRaises(ValueError):
            scout.oracle_gate(cases[:-1])
        cases[0]['arms']['identity']['integrity'] = False
        self.assertFalse(scout.oracle_gate(cases)['passed'])

    def test_blind_pressure_must_lose_in_two_regimes(self):
        cases = self.cases()
        for case in cases:
            if case['regime'] != 'fortified_front':
                case['arms']['apply_pressure']['score'] = 0
        self.assertFalse(scout.oracle_gate(cases)['passed'])


if __name__ == '__main__':
    unittest.main()
