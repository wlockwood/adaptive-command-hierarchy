"""Unit tests for tools/prepare_terrain_library_panels.py."""
from __future__ import annotations

from collections import Counter
import json
from pathlib import Path
import shutil
import sys
import tempfile
import unittest

TOOLS = Path(__file__).resolve().parent
ROOT = TOOLS.parent
if str(TOOLS) not in sys.path:
    sys.path.insert(0, str(TOOLS))

import prepare_terrain_library_panels as panels


class TerrainLibraryPanelsTest(unittest.TestCase):
    def setUp(self):
        self.temp = Path(tempfile.mkdtemp(prefix='ach-terrain-lib-panels-'))
        self.catalog = ROOT / '.review' / 'overnight-20261121' / 'broad-panels' / 'catalog.json'
        if not self.catalog.is_file():
            self.catalog = ROOT / 'examples' / 'bar-terrain-battles' / 'inputs' / 'catalog.json'
        self.pools = TOOLS / 'fixtures' / 'faction-pools-v1.json'
        self.maps_dir = ROOT / 'terrain-map-library' / 'maps'

    def tearDown(self):
        shutil.rmtree(self.temp, ignore_errors=True)

    def test_generates_all_16_strata_disjoint_partitions_and_refuses_overwrite(self):
        out = self.temp / 'bundle'
        manifest = panels.build_panel(
            out,
            catalog_path=self.catalog,
            pools_path=self.pools,
            maps_dir=self.maps_dir,
            train_cases=16,
            development_cases=16,
            final_cases=16,
            seed=42,
            workers=8,
            iterations=10,
        )
        self.assertEqual(len(manifest['cases']), 48)
        self.assertEqual(json.loads((out / 'training-config.json').read_text())['reward_profile'], 'resource_value_v3')
        seeds = [row['generation_seed'] for row in manifest['cases']]
        self.assertEqual(len(seeds), len(set(seeds)))

        for partition in ('train', 'development', 'final'):
            strata = Counter(
                (row['terrain'], row['mission'])
                for row in manifest['cases']
                if row['partition'] == partition
            )
            self.assertEqual(set(strata.keys()), set(panels.STRATA))
            self.assertTrue(all(v == 1 for v in strata.values()))

        units = json.loads(self.catalog.read_text(encoding='utf-8-sig'))['unit_catalog']
        loaded_maps = {}
        for map_name in panels.MAP_NAMES:
            map_file = out / 'inputs' / f'map-{map_name}.json'
            self.assertTrue(map_file.is_file())
            loaded_maps[map_name] = json.loads(map_file.read_text(encoding='utf-8'))

        for row in manifest['cases']:
            sc_path = out / row['file']
            self.assertTrue(sc_path.is_file())
            sc = json.loads(sc_path.read_text(encoding='utf-8'))
            self.assertEqual(sc['catalog_path'], 'inputs/catalog.json')
            self.assertEqual(sc['map_path'], f"inputs/map-{row['terrain']}.json")
            panels.validate_library_case(sc, loaded_maps[row['terrain']], units)

        cfg = json.loads((out / 'training-config.json').read_text(encoding='utf-8'))
        self.assertEqual(cfg['algorithm'], 'ppo')
        self.assertEqual(cfg['feature_schema'], 'v4')
        self.assertEqual(cfg['hidden'], 64)
        self.assertEqual(cfg['policy_decision_interval'], 120)
        self.assertEqual(cfg['step_reward_mode'], 'combat_shaped_v1')
        self.assertTrue(cfg['episode_weighted_loss'])
        self.assertEqual(cfg['actor_advantage_baseline'], 'group_relative')
        self.assertEqual(cfg['rollouts_per_case'], 4)
        self.assertEqual(cfg['selection_window'], 3)
        self.assertEqual(cfg['learning_rate'], 0.003)
        self.assertEqual(cfg['learning_rate_final'], 0.0005)
        self.assertEqual(cfg['learning_rate_decay_iterations'], 10)
        self.assertEqual(cfg['workers'], 8)
        self.assertEqual(len(cfg['train']), 16)
        self.assertEqual(len(cfg['development']), 16)

        with self.assertRaises(ValueError):
            panels.build_panel(
                out,
                catalog_path=self.catalog,
                pools_path=self.pools,
                maps_dir=self.maps_dir,
                train_cases=16,
                development_cases=16,
                final_cases=16,
            )


if __name__ == '__main__':
    unittest.main()
