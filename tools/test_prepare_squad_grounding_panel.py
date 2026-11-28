import hashlib
import json
from pathlib import Path, PurePosixPath
from posixpath import normpath
import math
import unittest

from tools.prepare_squad_grounding_panel import build_payloads, map_geometry_sha256


CATALOG = (Path(__file__).resolve().parents[1]
           / 'examples/bar-formation-curriculum/inputs/catalog.json').read_bytes()
PARENT = b'{"feature_schema":"ach-platoon-features-v4"}'


class SquadGroundingPanelTests(unittest.TestCase):
    def build(self, iteration=1, previous=b'[]', *, exposed_geometry=()):
        return build_payloads(CATALOG, 'pinned-parent.json', PARENT, previous, iteration,
                              exposed_geometry=exposed_geometry)

    def test_manifest_binds_every_native_input_and_all_four_missions(self):
        payloads = self.build()
        self.assertEqual(payloads, self.build())
        manifest = json.loads(payloads['manifest.json'])
        self.assertEqual(manifest['schema'], 'ach-squad-grounding-panel-v1')
        self.assertEqual(manifest['platoon_actor_sha256'], hashlib.sha256(PARENT).hexdigest())
        self.assertEqual(manifest['squad_selection_interval'], 15)
        self.assertEqual({case['mission'] for case in manifest['cases']},
                         {'raid', 'defend', 'hold', 'delay'})
        self.assertEqual({seed for case in manifest['cases'] for seed in case['seeds']},
                         set(range(20261127141001, 20261127141009)))
        for case in manifest['cases']:
            for name in ('scenario', 'map', 'catalog'):
                self.assertEqual(case[f'{name}_sha256'],
                                 hashlib.sha256(payloads[case[name]]).hexdigest())
            scenario = json.loads(payloads[case['scenario']])
            self.assertEqual(scenario['seed'], case['seeds'][0])
            self.assertEqual(scenario['bots'][0]['mission'], case['mission'])
            self.assertEqual(scenario['bots'][0]['cadences']['squad'], 15)
            self.assertLess(scenario['bots'][0]['deadline'], scenario['max_ticks'])
            source_dir = PurePosixPath(case['scenario']).parent
            self.assertEqual(str(source_dir / scenario['map_path']), case['map'])
            self.assertEqual(normpath(source_dir / scenario['catalog_path']), case['catalog'])
            world = json.loads(payloads[case['map']])
            for bot in scenario['bots']:
                center = bot['region']['center']
                for corner in ((0, 0), (0, world['depth']), (world['width'], 0),
                               (world['width'], world['depth'])):
                    self.assertLessEqual(math.dist((center['x'], center['z']), corner),
                                         bot['region']['radius'])
            self.assertEqual(case['map_geometry_sha256'], map_geometry_sha256(world))
            world['map_name'] = 'renamed'
            world['content_hash'] = 'renamed'
            self.assertEqual(case['map_geometry_sha256'], map_geometry_sha256(world))
            self.assertEqual((world['width'], world['depth']),
                             (scenario['map_size']['x'], scenario['map_size']['z']))
            heights = world['heights']['values']
            self.assertGreater(max(heights) - min(heights), 30.0)

    def test_iteration_variants_are_disjoint_without_relying_on_map_names(self):
        geometries = set()
        seeds = set()
        for iteration in range(1, 6):
            manifest = json.loads(self.build(iteration)['manifest.json'])
            for case in manifest['cases']:
                self.assertNotIn(case['map_geometry_sha256'], geometries)
                self.assertTrue(seeds.isdisjoint(case['seeds']))
                geometries.add(case['map_geometry_sha256'])
                seeds.update(case['seeds'])
        self.assertEqual(len(geometries), 20)
        self.assertEqual(len(seeds), 40)

    def test_rejects_spent_seed_map_bytes_and_equal_physical_geometry(self):
        case = json.loads(self.build()['manifest.json'])['cases'][0]
        occupied = (
            {'maps': [], 'seeds': [case['seeds'][1]]},
            {'maps': [case['map_sha256']], 'seeds': []},
            {'maps': [], 'seeds': [], 'geometries': [case['map_geometry_sha256']]},
        )
        for row in occupied:
            with self.subTest(row=row), self.assertRaisesRegex(ValueError, 'already exposed'):
                self.build(previous=json.dumps([row]).encode())
        with self.assertRaisesRegex(ValueError, 'already exposed'):
            self.build(exposed_geometry=[case['map_geometry_sha256']])


if __name__ == '__main__':
    unittest.main()
