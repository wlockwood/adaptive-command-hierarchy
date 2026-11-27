import json
import re
import unittest

from tools import prepare_operations_leverage_panel as panel


def actor_logits(actor, inputs):
    """Evaluate the same row-major tanh contract as ach-core."""
    import math

    weights = iter(actor['parameters'])

    def row(features):
        return next(weights) + sum(next(weights) * feature for feature in features)

    hidden = [math.tanh(row(inputs)) for _ in range(actor['hidden'])]
    return [row(hidden or inputs) for _ in actor['action_names']]


class OperationsLeveragePanelTests(unittest.TestCase):
    def test_actor_schema_matches_native_and_window_prefers_only_legal_raid(self):
        native = (panel.ROOT / 'crates/ach-core/src/operations_policy.rs').read_text()
        identity, preference = panel.actors()
        for field, constant in [('input_names', 'INPUT_NAMES'), ('action_names', 'ACTION_NAMES')]:
            array = re.search(rf'pub const {constant}:.*?= \[(.*?)\];', native, re.S)[1]
            self.assertEqual(identity[field], re.findall(r'"([a-z_]+)"', array))
            self.assertEqual(preference[field], identity[field])

        raid = identity['action_names'].index('raid_primary')
        # Include adjacent ticks and all possible masked-off alternatives.
        ticks = [0, panel.WINDOW_FIRST - 1, panel.WINDOW_FIRST,
                 panel.WINDOW_LAST, panel.WINDOW_LAST + 1, panel.HORIZON - 1]
        for tick in ticks:
            for teacher in range(len(identity['action_names'])):
                inputs = [0.0] * len(identity['input_names'])
                inputs[0] = tick / panel.HORIZON
                inputs[identity['input_names'].index('baseline_' + identity['action_names'][teacher])] = 1
                for mask in range(1 << len(identity['action_names'])):
                    if not (mask & 1 and mask & (1 << teacher)):
                        continue
                    legal = [i for i in range(len(identity['action_names'])) if mask & (1 << i)]
                    with self.subTest(tick=tick, teacher=teacher, legal=legal):
                        ordinary = actor_logits(identity, inputs)
                        alternate = actor_logits(preference, inputs)
                        expected = raid if panel.WINDOW_FIRST <= tick <= panel.WINDOW_LAST and raid in legal else teacher
                        self.assertEqual(max(legal, key=ordinary.__getitem__), teacher)
                        self.assertEqual(max(legal, key=alternate.__getitem__), expected)

    def test_sealed_cases_are_seed_pairs_on_independent_geometry(self):
        payload = panel.build_payloads(panel.CATALOG.read_bytes(), b'[]')
        manifest = json.loads(payload['manifest.json'])
        self.assertTrue(manifest['diagnostic_only'])
        self.assertEqual(manifest['max_native_calls'], 8)
        cases = manifest['cases']
        self.assertEqual(len(cases), 4)
        self.assertEqual(len({row['seed'] for row in cases}), 4)
        self.assertEqual(len({row['map_geometry_sha256'] for row in cases}), 2)
        for layout in {row['layout'] for row in cases}:
            a, b = [row for row in cases if row['layout'] == layout]
            self.assertEqual(a['map_sha256'], b['map_sha256'])
            aa, bb = [json.loads(payload[row['scenario']]) for row in (a, b)]
            for key in ('seed', 'name'):
                self.assertNotEqual(aa.pop(key), bb.pop(key))
            self.assertEqual(aa, bb)
        for row in cases:
            scenario = json.loads(payload[row['scenario']])
            self.assertTrue(row['scenario'].startswith('transfer/'))
            self.assertEqual(scenario['map_path'], 'map.json')
            self.assertEqual(scenario['catalog_path'], '../inputs/catalog.json')
            self.assertNotIn('operations_policy_per_side', scenario)
            self.assertEqual(panel.sha256(payload[row['scenario']]), row['scenario_sha256'])
            self.assertEqual(panel.sha256(payload[row['map']]), row['map_sha256'])
            self.assertEqual(panel.sha256(payload[row['catalog']]), row['catalog_sha256'])

    def test_rejects_seed_or_physical_layout_already_in_exposure_ledger(self):
        catalog = panel.CATALOG.read_bytes()
        first = json.loads(panel.build_payloads(catalog, b'[]')['manifest.json'])['cases'][0]
        for column, exposure in [('seeds', first['seed']), ('maps', first['map_sha256']),
                                 ('geometries', first['map_geometry_sha256'])]:
            row = dict(maps=[], seeds=[], geometries=[])
            row[column].append(exposure)
            with self.subTest(column=column), self.assertRaisesRegex(ValueError, 'already exposed'):
                panel.build_payloads(catalog, json.dumps([row]).encode())


if __name__ == '__main__':
    unittest.main()
