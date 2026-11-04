"""Ground masks depend on local geometry and the pinned BAR MoveDef contract."""
import copy
import json
import math
from pathlib import Path
import tempfile
import unittest

import movement_terrain as terrain


def grid(values, cols=2, rows=2, step_x=1, step_z=1):
    return dict(cols=cols, rows=rows, origin_x=0, origin_z=0,
                step_x=step_x, step_z=step_z, values=values)


def ramp(degrees):
    rise = math.tan(math.radians(degrees))
    return grid([0, rise, 0, rise])


def masks(heights, classes=('TANK3', 'BOT2', 'TBOT3')):
    return {layer['movement_class']: layer['passable']
            for layer in terrain.passability_from_height(heights, classes)}


class MovementTerrainTests(unittest.TestCase):
    def test_altitude_translation_does_not_change_masks(self):
        low = grid([0, 1, 2, 3, 4, 5], cols=3)
        high = dict(low, values=[v + 10000 for v in low['values']])
        self.assertEqual(masks(low), masks(high))

    def test_plateau_interior_is_open_but_cliff_edge_is_class_specific(self):
        # Two flat plateau cells surround a steep 85-degree edge.
        rise = math.tan(math.radians(85))
        h = grid([0, 0, rise, rise] * 2, cols=4)
        result = masks(h)
        self.assertEqual(result['TANK3'], [True, False, True])
        self.assertEqual(result['BOT2'], [True, False, True])
        self.assertEqual(result['TBOT3'], [True, True, True])

    def test_gentle_slope_is_open_for_all_classes(self):
        self.assertEqual(masks(ramp(20)),
                         {'TANK3': [True], 'BOT2': [True], 'TBOT3': [True]})

    def test_40_degree_slope_blocks_tanks_but_not_bots(self):
        self.assertEqual(masks(ramp(40)),
                         {'TANK3': [False], 'BOT2': [True], 'TBOT3': [True]})

    def test_60_degree_slope_blocks_ordinary_bots_but_not_allterrain(self):
        self.assertEqual(masks(ramp(60)),
                         {'TANK3': [False], 'BOT2': [False], 'TBOT3': [True]})

    def test_max_corner_gradient_catches_a_single_steep_corner(self):
        h = grid([0, 0, 0, 2])
        self.assertEqual(masks(h)['BOT2'], [False])

    def test_physical_grid_spacing_is_used_on_both_axes(self):
        h = grid([0, 0, 2, 2], step_z=10)
        self.assertEqual(masks(h)['TANK3'], [True])

    def test_case_insensitive_lookup_preserves_labels_and_output_geometry(self):
        layer = terrain.passability_from_height(ramp(40), ['bOt2'])[0]
        self.assertEqual(layer, dict(movement_class='bOt2', cols=1, rows=1,
                                    cell_size_x=1, cell_size_z=1, passable=[True]))

    def test_bot_is_explicit_alias_and_unknown_prefixes_fail(self):
        self.assertEqual(masks(ramp(40), ['BOT', 'BOT2'])['BOT'], [True])
        for name in ['TANK999', 'TBOT999', '', 'boat3']:
            with self.subTest(name=name), self.assertRaises(ValueError):
                terrain.passability_from_height(ramp(0), [name])

    def test_output_class_order_is_stable_for_sets_and_reversed_sequences(self):
        classes=['TBOT3','TANK3','BOT2']
        expected=terrain.passability_from_height(ramp(40),sorted(classes))
        self.assertEqual(terrain.passability_from_height(ramp(40),classes),expected)
        self.assertEqual(terrain.passability_from_height(ramp(40),set(classes)),expected)

    def test_invalid_grids_fail_instead_of_emitting_misleading_masks(self):
        examples = [dict(ramp(0), cols=1), dict(ramp(0), rows=0),
                    dict(ramp(0), cols=2.5), dict(ramp(0), step_x=0),
                    dict(ramp(0), step_z=-1), dict(ramp(0), origin_x=1),
                    dict(ramp(0), values=[0, 0, 0]),
                    dict(ramp(0), values=[0, float('nan'), 0, 0]),
                    dict(ramp(0), values=[0, float('inf'), 0, 0]),
                    dict(ramp(0), step_z=float('inf'))]
        for h in examples:
            with self.subTest(grid=h), self.assertRaises(ValueError):
                terrain.passability_from_height(h, ['BOT2'])

    def test_profiles_are_portable_and_account_for_lua_preprocessing(self):
        profiles = terrain.load_profiles()
        expected = {'TANK2', 'TANK3', 'MTANK3', 'HTANK4', 'SBOT2',
                    'BOT2', 'BOT3', 'HBOT4', 'TBOT3', 'BOT'}
        self.assertEqual(set(profiles), expected)
        self.assertEqual(profiles['TANK3']['raw_maxslope_degrees'], 18)
        self.assertEqual(profiles['BOT2']['effective_maxslope_degrees'], 54)
        self.assertEqual(profiles['TBOT3']['raw_maxslope_degrees'], 60)
        self.assertEqual(profiles['BOT2']['slope_mod'], 4)
        self.assertEqual(profiles['BOT']['alias_of'], 'BOT2')
        path = Path(terrain.__file__).parent / 'fixtures' / 'bar-ground-movement-v1.json'
        with tempfile.TemporaryDirectory() as temporary:
            portable = Path(temporary) / 'portable.json'
            portable.write_bytes(path.read_bytes())
            self.assertEqual(terrain.load_profiles(portable), profiles)

    def test_unit_max_slope_does_not_override_movement_class(self):
        # A unit-specific value such as legsrail's 17 is irrelevant here.
        profiles = copy.deepcopy(terrain.load_profiles())
        profiles['TBOT3']['unit_max_slope'] = 17
        self.assertEqual(terrain.passability_from_height(ramp(85), ['TBOT3'], profiles)[0]['passable'], [True])

    def test_corrupt_profile_scalar_is_rejected(self):
        profiles = copy.deepcopy(terrain.load_profiles())
        profiles['BOT2']['maxslope_scalar'] = float('nan')
        with self.assertRaises(ValueError):
            terrain.passability_from_height(ramp(0), ['BOT2'], profiles)


if __name__ == '__main__':
    unittest.main()
