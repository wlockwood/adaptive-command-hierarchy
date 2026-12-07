import unittest
import json
import tempfile
from pathlib import Path

from tools import strategy_v3_preregistration as prereg


class PreregistrationTests(unittest.TestCase):
    def panels(self):
        panels = {}
        seed = 100
        for split in ('training', 'development', 'qualification'):
            cases = []
            for regime in prereg.REGIMES:
                for family in prereg.FAMILIES:
                    for _ in range(2):
                        cases.append({'case_id': str(seed), 'split': split, 'seed': seed,
                                      'regime': regime, 'family': family,
                                      'map_geometry_sha256': format(seed, '064x')})
                        seed += 1
            panels[split] = {'cases': cases}
        return panels

    def test_accepts_balanced_disjoint_panels(self):
        result = prereg.check_panels(self.panels(), [], [])
        self.assertEqual(result['case_counts'], {'training': 16, 'development': 16, 'qualification': 16})

    def test_rejects_overlap_with_registry_and_prior_manifests(self):
        panels = self.panels()
        first = panels['training']['cases'][0]
        with self.assertRaises(ValueError):
            prereg.check_panels(panels, [{'seeds': [first['seed']]}], [])
        with self.assertRaises(ValueError):
            prereg.check_panels(panels, [], [{'cases': [dict(first)]}])
        with self.assertRaises(ValueError):
            prereg.check_panels(panels, [{'geometries': [first['map_geometry_sha256']]}], [])

    def test_rejects_cross_panel_geometry_and_seed_reuse(self):
        for field in ('seed', 'map_geometry_sha256'):
            panels = self.panels()
            panels['qualification']['cases'][0][field] = panels['training']['cases'][0][field]
            with self.assertRaises(ValueError):
                prereg.check_panels(panels, [], [])

    def test_rejects_missing_regime_family_and_invalid_seed(self):
        panels = self.panels()
        panels['training']['cases'][0]['family'] = 'contested-resource'
        with self.assertRaises(ValueError):
            prereg.check_panels(panels, [], [])
        panels = self.panels()
        panels['training']['cases'][0]['seed'] = True
        with self.assertRaises(ValueError):
            prereg.check_panels(panels, [], [])

    def test_inventory_pins_metadata_and_detects_additions_and_mutations(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            manifest = root / 'old' / 'manifest.json'
            manifest.parent.mkdir()
            manifest.write_text(json.dumps({'cases': [{'seed': 12, 'map_geometry_sha256': 'a' * 64}]}))
            (manifest.parent / 'scenario.json').write_text('not opened')
            inventory = prereg.inventory_manifests(root)
            self.assertIn(12, inventory['seeds'])
            self.assertIn('a' * 64, inventory['geometries'])
            prereg.verify_inventory(root, inventory)
            manifest.write_text('{}')
            with self.assertRaises(ValueError):
                prereg.verify_inventory(root, inventory)
            manifest.write_text(json.dumps({'cases': [{'seed': 12, 'map_geometry_sha256': 'a' * 64}]}))
            (root / 'training.json').write_text('{}')
            with self.assertRaises(ValueError):
                prereg.verify_inventory(root, inventory)


if __name__ == '__main__':
    unittest.main()
