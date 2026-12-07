import unittest

from tools import strategy_v3_scout_cases as cases
from tools.strategy_v3_preregistration import geometry_identity


class ScoutCaseTests(unittest.TestCase):
    def test_scout_seed_schedule_is_distinct_from_legacy_scouts(self):
        seeds = {cases.scout_seed(iteration, regime, family)
                 for iteration in (1, 2) for regime in cases.previous.REGIMES
                 for family in ('open', 'contested-resource')}
        self.assertEqual(len(seeds), 16)
        self.assertTrue(all(seed >= 20310107000000 for seed in seeds))
        with self.assertRaises(ValueError):
            cases.scout_seed(3, 'greedy_eco', 'open')

    def test_energy_crunch_never_delays_the_mandatory_solar_prefix(self):
        scenario = {'seed': 1, 'starting_resources': {'metal': 1000, 'energy': 1000},
                    'starts': [{'position': {'x': 100, 'z': 100}}, {'position': {'x': 1900, 'z': 1900}}],
                    'plans': [[{'kind': 'build', 'definition': 'armlab', 'position': {'x': 300, 'z': 300}, 'facing': 'east'},
                               {'kind': 'build', 'definition': 'armsolar', 'not_before_tick': 10}],
                              [{'kind': 'produce', 'definition': 'armpw'}]],
                    'multiwave': {'continuations': [[], []]}}
        world = {'width': 2048, 'depth': 2048, 'metal_nodes': [
            {'x': 150, 'z': 150, 'y': 1, 'yield_value': 2000},
            {'x': 500, 'z': 200, 'y': 1, 'yield_value': 2000}]}
        for iteration in (1, 2):
            revised, revised_world = cases.craft_case(scenario, world, 'energy_crunch', 'open', 2, iteration=iteration)
            self.assertNotEqual(geometry_identity(world), geometry_identity(revised_world))
            self.assertEqual(revised['plans'][0][1], scenario['plans'][0][1])
            self.assertEqual(revised['plans'][0], scenario['plans'][0])
            self.assertEqual(revised['multiwave']['continuations'][0][-1]['definition'], 'armwar')
            self.assertEqual(revised['multiwave']['continuations'][0][-1]['not_before_tick'], 6000)
            self.assertEqual(revised['starting_resources'], {'metal': 1000, 'energy': 1000})


if __name__ == '__main__':
    unittest.main()
