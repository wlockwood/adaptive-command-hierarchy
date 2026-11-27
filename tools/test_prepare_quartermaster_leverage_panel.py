import json
import math
import re
import unittest

from tools import prepare_quartermaster_leverage_panel as panel
from tools.test_prepare_operations_leverage_panel import actor_logits


class QuartermasterLeveragePanelTests(unittest.TestCase):
    def test_actor_uses_native_schema_and_only_defers_under_declared_conditions(self):
        native = (panel.ROOT / 'crates/ach-core/src/opening_investment.rs').read_text()
        identity, preference = panel.actors()
        for field, symbol in [('input_names', 'INPUT_NAMES'), ('action_names', 'ACTION_NAMES')]:
            array = re.search(rf'pub const {symbol}:.*?= \[(.*?)\];', native, re.S)[1]
            self.assertEqual(identity[field], re.findall(r'"([a-z_]+)"', array))
            self.assertEqual(preference[field], identity[field])
        indices = {name: index for index, name in enumerate(identity['input_names'])}
        for tick in (panel.WINDOW_FIRST - 1, panel.WINDOW_FIRST, panel.WINDOW_LAST, panel.WINDOW_LAST + 1):
            for tower_count in (0, 1):
                for contacts in (0, 1, 2, 3):
                    for teacher in identity['action_names']:
                        inputs = [0.0] * len(indices)
                        inputs[indices['tick_fraction']] = tick / panel.HORIZON
                        inputs[indices['llt_count_scale']] = tower_count / (8 + tower_count)
                        inputs[indices['contacts_near_assets_scale']] = contacts / (8 + contacts)
                        inputs[indices['baseline_' + teacher]] = 1.0
                        teacher_index = identity['action_names'].index(teacher)
                        legal = (0,) if teacher_index == 0 else (0, teacher_index)
                        changed = (teacher == 'llt' and tower_count > 0 and 1 <= contacts <= 2
                                   and panel.WINDOW_FIRST <= tick <= panel.WINDOW_LAST)
                        with self.subTest(tick=tick, towers=tower_count, contacts=contacts, teacher=teacher):
                            self.assertEqual(max(legal, key=actor_logits(identity, inputs).__getitem__), teacher_index)
                            self.assertEqual(max(legal, key=actor_logits(preference, inputs).__getitem__),
                                             0 if changed else teacher_index)

    def test_two_layouts_pin_jobs_that_can_legally_yield_a_second_llt(self):
        payloads = panel.build_payloads(panel.CATALOG.read_bytes(), b'[]')
        manifest = json.loads(payloads['manifest.json'])
        self.assertEqual(manifest['schema'], 'ach-quartermaster-leverage-panel-v1')
        self.assertIs(manifest['diagnostic_only'], True)
        self.assertEqual(manifest['max_native_calls'], 8)
        cases = manifest['cases']
        self.assertEqual(len(cases), 4)
        self.assertEqual(len({case['seed'] for case in cases}), 4)
        self.assertEqual(len({case['map_geometry_sha256'] for case in cases}), 2)
        for case in cases:
            for asset in ('scenario', 'map', 'catalog'):
                self.assertEqual(panel.sha256(payloads[case[asset]]), case[f'{asset}_sha256'])
            scenario = json.loads(payloads[case['scenario']])
            world = json.loads(payloads[case['map']])
            self.assertEqual(panel.map_geometry_sha256(world), case['map_geometry_sha256'])
            self.assertEqual(scenario['seed'], case['seed'])
            self.assertEqual(scenario['adaptive_economy_per_side'][0]['max_defenses'], 2)
            self.assertTrue(scenario['preserve_authored_extractors'])
            self.assertNotIn('investment_policy_per_side', scenario)
            own = scenario['plans'][0]
            self.assertEqual(own[2]['definition'], 'armllt')
            self.assertEqual(own[2]['after'], [1])
            self.assertEqual(own[3]['after'], [2])
            positions = [step['position'] for step in own if step['definition'] in ('armmex', 'armlab')]
            tower = own[2]['position']
            distances = [math.hypot(p['x'] - tower['x'], p['z'] - tower['z']) for p in positions]
            self.assertTrue(all(distance < 430 for distance in distances))
            self.assertTrue(any(300 < distance < 430 for distance in distances))
            for i, job in enumerate(own):
                self.assertTrue(all(dependency < i for dependency in job['after']))
            self.assertTrue(all(all(layer['passable']) for layer in world['passability']))
        self.assertNotEqual(manifest['layouts'][cases[0]['layout']]['early_enemy_roles'],
                            manifest['layouts'][cases[2]['layout']]['early_enemy_roles'])

    def test_refuses_any_prior_seed_or_geometry(self):
        catalog = panel.CATALOG.read_bytes()
        first = json.loads(panel.build_payloads(catalog, b'[]')['manifest.json'])['cases'][0]
        for column, pin in (('seeds', 'seed'), ('maps', 'map_sha256'), ('geometries', 'map_geometry_sha256')):
            history = dict(maps=[], seeds=[], geometries=[])
            history[column].append(first[pin])
            with self.subTest(column=column), self.assertRaisesRegex(ValueError, 'already exposed'):
                panel.build_payloads(catalog, json.dumps([history]).encode())


if __name__ == '__main__':
    unittest.main()
