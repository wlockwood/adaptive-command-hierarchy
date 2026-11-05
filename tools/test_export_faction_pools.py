"""Source and contract checks for reproducible faction-pool export."""
import copy
import importlib.util
import json
from pathlib import Path
import unittest

ROOT = Path(__file__).resolve().parents[1]
spec = importlib.util.spec_from_file_location('faction_export', ROOT / 'tools/export-faction-pools.py')
exporter = importlib.util.module_from_spec(spec)
spec.loader.exec_module(exporter)


class FactionPools(unittest.TestCase):
    def setUp(self):
        self.pool = json.loads((ROOT / 'tools/fixtures/faction-pools-v1.json').read_text())
        self.db = json.loads((ROOT.parent / 'minibar/data/units/bar_units.json').read_text())['units']

    def test_curated_pools_are_ground_and_faction_consistent(self):
        exporter.validate_pools(self.pool, self.db)
        for faction in self.pool['factions'].values():
            self.assertGreaterEqual(len(faction['combat']), 10)
            self.assertTrue({1, 2}.issubset({self.db[n]['tech_level'] for n in faction['combat']}))

    def test_unknown_definition_is_rejected(self):
        self.pool['factions']['armada']['combat'][0] = 'inventedunit'
        with self.assertRaisesRegex(ValueError, 'unknown'):
            exporter.validate_pools(self.pool, self.db)

    def test_cross_faction_definition_is_rejected(self):
        self.pool['factions']['legion']['combat'][0] = 'armpw'
        with self.assertRaisesRegex(ValueError, 'faction'):
            exporter.validate_pools(self.pool, self.db)

    def test_air_and_builder_cannot_enter_combat_pool(self):
        for code in ['armfig', 'armck']:
            candidate = copy.deepcopy(self.pool)
            candidate['factions']['armada']['combat'][0] = code
            with self.assertRaises(ValueError):
                exporter.validate_pools(candidate, self.db)

    def test_facts_crosscheck_catches_fabricated_health(self):
        catalog = {'unit_catalog': {'armpw': {'health': 999}}}
        with self.assertRaisesRegex(ValueError, 'health'):
            exporter.validate_catalog(catalog, {'armpw': self.db['armpw']})

    def test_existing_export_is_never_overwritten(self):
        with self.assertRaisesRegex(ValueError, 'overwrite'):
            exporter.build(ROOT / 'tools/fixtures', Path('unused'), Path('unused'), self.pool)


if __name__ == '__main__':
    unittest.main()
