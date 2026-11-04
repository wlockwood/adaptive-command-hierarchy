"""Budget preparation tests only: no native executable or simulations."""
import importlib.util
import itertools
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).parent))


class DefenseBudgetDesignTests(unittest.TestCase):
    def setUp(self):
        self.assertIsNotNone(importlib.util.find_spec('defense_budget_designs'),
                             'budget composition preparation is missing')
        import defense_budget_designs
        self.m = defense_budget_designs
        self.catalog = {'unit_catalog': {
            name: dict(metal_cost=metal, energy_cost=energy, build_time=work,
                       footprint=[2, 2])
            for name, metal, energy, work in [
                ('armllt', 85, 680, 2400), ('armbeamer', 190, 1500, 4800),
                ('armhlt', 440, 4700, 11300), ('armguard', 1250, 12500, 19300),
                ('armdrag', 8, 0, 255), ('armfort', 40, 500, 1000)]}}

    def test_strict_cap_is_five_native_hlts(self):
        self.assertEqual(self.m.budget_caps(self.catalog),
                         dict(metal=2200, energy=23500, build_work=56500))

    def test_energy_equivalent_caps_and_exhaustive_mixes_use_one_sixtieth(self):
        self.assertTrue(hasattr(self.m, 'enumerate_equivalent_compositions'))
        strict = self.m.equivalent_caps(self.catalog)
        self.assertAlmostEqual(strict['resource_value'], 2200 + 23500/60)
        self.assertEqual(strict['build_work'], 56500)
        designs = self.m.enumerate_equivalent_compositions(self.catalog, barrier_variants=((None, 0),))
        actual = {tuple(d['counts'][name] for name in self.m.GUN_UNITS) for d in designs}
        expected = set()
        for values in itertools.product(range(24), range(12), range(6), range(3)):
            resources = sum(values[i] * (self.catalog['unit_catalog'][name]['metal_cost'] * 60 +
                                        self.catalog['unit_catalog'][name]['energy_cost'])
                            for i, name in enumerate(self.m.GUN_UNITS))
            work = sum(values[i] * self.catalog['unit_catalog'][name]['build_time']
                       for i, name in enumerate(self.m.GUN_UNITS))
            if any(values) and resources <= 2200*60+23500 and work <= 56500:
                expected.add(values)
        self.assertEqual(actual, expected)
        expanded = self.m.equivalent_caps(self.catalog, include_exemplars=True)
        self.assertAlmostEqual(expanded['resource_value'], 2500 + 25000/60)
        pairs = self.m.enumerate_equivalent_compositions(self.catalog, caps=expanded,
                                                        barrier_variants=((None, 0),))
        pair = next(d for d in pairs if d['counts']['armguard'] == 2)
        self.assertTrue(pair['out_of_core'])
        self.assertEqual(pair['energy_per_metal'], 60)
        self.assertEqual(len(pair['match_group']), 2)

    def test_enumeration_covers_exact_feasible_integer_set(self):
        designs = self.m.enumerate_compositions(self.catalog, barrier_variants=((None, 0),))
        actual = {tuple(d['counts'][name] for name in self.m.GUN_UNITS) for d in designs}
        expected = set()
        for llt, mlt, hlt, mrpc in itertools.product(range(24), range(12), range(6), range(2)):
            if not llt + mlt + hlt + mrpc:
                continue
            if (llt*85 + mlt*190 + hlt*440 + mrpc*1250 <= 2200
                    and llt*680 + mlt*1500 + hlt*4700 + mrpc*12500 <= 23500
                    and llt*2400 + mlt*4800 + hlt*11300 + mrpc*19300 <= 56500):
                expected.add((llt, mlt, hlt, mrpc))
        self.assertEqual(actual, expected)
        self.assertEqual(len(designs), len(expected))
        self.assertIn((23, 0, 0, 0), actual)
        self.assertIn((0, 10, 0, 0), actual)
        self.assertIn((0, 0, 5, 0), actual)
        self.assertNotIn((0, 0, 0, 2), actual)
        self.assertEqual(designs, self.m.enumerate_compositions(
            self.catalog, barrier_variants=((None, 0),)))

    def test_explicit_exemplar_envelope_keeps_out_of_core_labels(self):
        envelope = self.m.exemplar_envelope(self.catalog)
        self.assertEqual(envelope, dict(metal=2500, energy=25000, build_work=56500))
        designs = self.m.enumerate_compositions(self.catalog, caps=envelope,
                                                barrier_variants=((None, 0),))
        pair = next(d for d in designs if d['counts'] == {
            'armllt': 0, 'armbeamer': 0, 'armhlt': 0, 'armguard': 2})
        self.assertTrue(pair['out_of_core'])
        self.assertEqual(pair['cost'], dict(metal=2500, energy=25000, build_work=38600))
        hlt = next(d for d in designs if d['counts'] == {
            'armllt': 0, 'armbeamer': 0, 'armhlt': 5, 'armguard': 0})
        self.assertFalse(hlt['out_of_core'])

    def test_barriers_consume_all_three_budgets_and_never_replace_guns(self):
        designs = self.m.enumerate_compositions(self.catalog)
        self.assertEqual(len({d['id'] for d in designs}), len(designs))
        self.assertEqual({(d['barrier_definition'], d['wall_count']) for d in designs},
                         {(None, 0), ('armdrag', 8), ('armdrag', 16),
                          ('armfort', 8), ('armfort', 16)})
        for d in designs:
            self.assertTrue(d['composition'])
            self.assertLessEqual(d['cost']['metal'], 2200)
            self.assertLessEqual(d['cost']['energy'], 23500)
            self.assertLessEqual(d['cost']['build_work'], 56500)
        single = next(d for d in designs if d['composition'] == ['armllt']
                      and d['barrier_definition'] == 'armfort' and d['wall_count'] == 8)
        self.assertEqual(single['cost'], dict(metal=405, energy=4680, build_work=10400))

    def test_bands_retain_separate_utilization_and_cost_distance(self):
        designs = self.m.enumerate_compositions(self.catalog, barrier_variants=((None, 0),))
        hlt = next(d for d in designs if d['composition'] == ['armhlt'])
        self.assertEqual(hlt['utilization'], dict(metal=.2, energy=.2, build_work=.2))
        self.assertEqual(hlt['match_group'], [2, 2, 2])
        self.assertAlmostEqual(hlt['cap_distance'], .8)
        self.assertEqual(self.m.normalized_cost_distance(hlt['cost'], hlt['cost'],
                                                       self.m.budget_caps(self.catalog)), 0)
        self.assertAlmostEqual(self.m.normalized_cost_distance(
            dict(metal=0, energy=0, build_work=0), hlt['cost'],
            self.m.budget_caps(self.catalog)), .2)

    def test_layouts_keep_every_design_and_are_placeable_with_explicit_variants(self):
        designs = self.m.enumerate_compositions(self.catalog, barrier_variants=((None, 0),))
        templates = self.m.enumerate_budget_templates(self.catalog, designs=designs)
        self.assertEqual({t['budget_design']['id'] for t in templates},
                         {d['id'] for d in designs})
        self.assertEqual(len({t['id'] for t in templates}), len(templates))
        # A singleton has no spacing to vary; multi-gun designs retain three gaps.
        singleton = [t for t in templates if t['composition'] == ['armhlt']]
        self.assertEqual(len(singleton), 1)
        pair = [t for t in templates if t['composition'] == ['armhlt', 'armhlt']]
        self.assertEqual({t['clear_gap'] for t in pair}, {0, 32, 96})
        from defense_templates import place_template
        placed = [place_template(t, dict(anchor=[1000, 1000]), self.catalog) for t in pair]
        self.assertEqual([abs(p[1]['position'][1] - p[0]['position'][1]) for p in placed],
                         [32, 64, 128])

    def test_zero_cost_gun_and_invalid_budget_inputs_are_refused(self):
        for key, value in [('metal_cost', -1), ('energy_cost', float('nan')),
                           ('build_time', True)]:
            with self.subTest(key=key):
                self.catalog['unit_catalog']['armllt'][key] = value
                with self.assertRaises(ValueError):
                    self.m.enumerate_compositions(self.catalog)
                self.setUp()
        self.catalog['unit_catalog']['armllt'].update(
            metal_cost=0, energy_cost=0, build_time=0)
        with self.assertRaises(ValueError):
            self.m.enumerate_compositions(self.catalog)
        for count in (0, -1, True, 1.5):
            with self.assertRaises(ValueError):
                self.m.budget_caps(self.catalog, reference_count=count)


if __name__ == '__main__':
    unittest.main()
