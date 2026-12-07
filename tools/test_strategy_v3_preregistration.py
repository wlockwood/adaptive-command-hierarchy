import unittest
import json
import tempfile
import hashlib
from pathlib import Path

from tools import strategy_v3_preregistration as prereg


class PreregistrationTests(unittest.TestCase):
    def test_geometry_identity_ignores_wind_and_node_yield_but_keeps_positions(self):
        first = {'map_name': 'first', 'content_hash': 'a', 'width': 100, 'depth': 100,
                 'wind_min': 1, 'wind_max': 3, 'metal_nodes': [{'x': 10, 'y': 0, 'z': 20, 'yield_value': 100}]}
        second = {'map_name': 'second', 'content_hash': 'b', 'width': 100, 'depth': 100,
                  'wind_min': 0, 'wind_max': 0, 'metal_nodes': [{'x': 10, 'y': 0, 'z': 20, 'yield_value': 117}]}
        self.assertEqual(prereg.geometry_identity(first), prereg.geometry_identity(second))
        first['source_version'] = 1
        second['source_version'] = 2
        first['ach_provenance'] = {'origin': 'old'}
        second['ach_provenance'] = {'origin': 'new'}
        first['extractor_radius'] = 20
        second['extractor_radius'] = 30
        self.assertEqual(prereg.geometry_identity(first), prereg.geometry_identity(second))
        second['width'] = 100.0
        second['metal_nodes'][0]['x'] = 10.0
        self.assertEqual(prereg.geometry_identity(first), prereg.geometry_identity(second))
        second['metal_nodes'][0]['x'] = 11
        self.assertNotEqual(prereg.geometry_identity(first), prereg.geometry_identity(second))

    def test_geometry_identity_ignores_order_of_static_site_lists(self):
        first = {'width': 100, 'depth': 100, 'metal_nodes': [],
                 'geothermal_nodes': [{'x': 1, 'z': 2}, {'x': 3, 'z': 4}],
                 'static_blockers': [{'x': 5, 'z': 6}, {'x': 7, 'z': 8}]}
        second = dict(first, geothermal_nodes=list(reversed(first['geothermal_nodes'])),
                      static_blockers=list(reversed(first['static_blockers'])))
        self.assertEqual(prereg.geometry_identity(first), prereg.geometry_identity(second))

    def test_geometry_identity_ignores_non_geometric_blocker_metadata(self):
        first = {'width': 100, 'depth': 100, 'metal_nodes': [], 'static_blockers': [
            {'x': 5, 'z': 6, 'min_x': 4, 'max_x': 6, 'feature_id': 1, 'metal': 10}]}
        second = {'width': 100, 'depth': 100, 'metal_nodes': [], 'geothermal_nodes': [],
                  'static_blockers': [{'x': 5, 'z': 6, 'min_x': 4, 'max_x': 6,
                                       'feature_id': 2, 'metal': 20}]}
        self.assertEqual(prereg.geometry_identity(first), prereg.geometry_identity(second))

    def test_registry_map_hashes_must_resolve_to_pinned_physical_maps(self):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / 'map.json'
            world = {'width': 100, 'depth': 100, 'metal_nodes': []}
            path.write_text(json.dumps(world))
            digest = hashlib.sha256(path.read_bytes()).hexdigest()
            result = prereg.registry_structural_geometries([{'maps': [digest]}], {str(path): digest})
            self.assertEqual(result, {prereg.geometry_identity(world)})
            with self.assertRaises(ValueError):
                prereg.registry_structural_geometries([{'maps': ['0' * 64]}], {str(path): digest})
            path.write_text('{}')
            with self.assertRaises(ValueError):
                prereg.registry_structural_geometries([{'maps': [digest]}], {str(path): digest})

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
                                      'map_geometry_sha256': format(seed, '064x'),
                                      'structural_geometry_sha256': format(seed + 1000, '064x')})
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
        for field in ('seed', 'map_geometry_sha256', 'structural_geometry_sha256'):
            panels = self.panels()
            panels['qualification']['cases'][0][field] = panels['training']['cases'][0][field]
            with self.assertRaises(ValueError):
                prereg.check_panels(panels, [], [])

    def test_panels_reject_structural_overlap_with_prior_exposure(self):
        panels = self.panels()
        geometry = panels['development']['cases'][0]['structural_geometry_sha256']
        with self.assertRaises(ValueError):
            prereg.check_panels(panels, [], [], prior_structural_geometries={geometry})
        prior = {'cases': [{'seed': 999, 'map_geometry_sha256': 'f' * 64,
                            'structural_geometry_sha256': geometry}]}
        with self.assertRaises(ValueError):
            prereg.check_panels(panels, [], [prior])

    def test_scout_checks_both_legacy_hash_and_normalized_geometry(self):
        rows = []
        for i, (regime, family) in enumerate((r, f) for r in prereg.REGIMES for f in prereg.FAMILIES):
            rows.append({'case_id': str(i), 'regime': regime, 'family': family, 'seed': i,
                         'map_geometry_sha256': format(i + 1, '064x'),
                         'structural_geometry_sha256': format(i + 101, '064x')})
        prereg.check_scout(rows, [], set(), set(), set())
        with self.assertRaises(ValueError):
            prereg.check_scout(rows, [], set(), set(), {rows[0]['structural_geometry_sha256']})
        with self.assertRaises(ValueError):
            prereg.check_scout(rows, [{'geometries': [rows[0]['map_geometry_sha256']]}], set(), set(), set())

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
            (root / 'development.json').write_text(json.dumps({'cases': [{'source_seed': 13, 'geometry': 'b' * 64}]}))
            (root / 'spent-panel.json').write_text(json.dumps({'cases': [{'seed': 14, 'map_geometry_sha256': 'c' * 64}]}))
            (root / 'frozen-inputs.json').write_text(json.dumps({'cases': [{'seed': 15, 'map_geometry_sha256': 'd' * 64}]}))
            (manifest.parent / 'scenario.json').write_text('not opened')
            inventory = prereg.inventory_manifests(root)
            self.assertIn(12, inventory['seeds'])
            self.assertIn('a' * 64, inventory['geometries'])
            self.assertIn(13, inventory['seeds'])
            self.assertIn('b' * 64, inventory['geometries'])
            self.assertIn(14, inventory['seeds'])
            self.assertIn('c' * 64, inventory['geometries'])
            self.assertIn(15, inventory['seeds'])
            self.assertIn('d' * 64, inventory['geometries'])
            prereg.verify_inventory(root, inventory)
            manifest.write_text('{}')
            with self.assertRaises(ValueError):
                prereg.verify_inventory(root, inventory)
            manifest.write_text(json.dumps({'cases': [{'seed': 12, 'map_geometry_sha256': 'a' * 64}]}))
            (root / 'training.json').write_text('{}')
            with self.assertRaises(ValueError):
                prereg.verify_inventory(root, inventory)

    def test_inventory_does_not_open_new_sealed_panel(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            sealed = root / 'new-run' / 'qualification.json'
            sealed.parent.mkdir()
            sealed.write_text('must never be opened')
            (root / 'manifest.json').write_text('{}')
            inventory = prereg.inventory_manifests(root, exclude=(sealed.parent,))
            self.assertEqual(len(inventory['pins']), 1)
            prereg.verify_inventory(root, inventory, exclude=(sealed.parent,))

    def test_prior_strategy_maps_are_hashed_and_checked_against_their_manifest(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            world = {'width': 100, 'depth': 100, 'metal_nodes': [{'x': 1, 'z': 2, 'yield_value': 3}]}
            raw = json.dumps(world).encode()
            (root / 'map.json').write_bytes(raw)
            manifest = {'schema': 'ach-multiwave-corpus-v1', 'cases': [
                {'seed': 1, 'map': 'map.json', 'map_sha256': hashlib.sha256(raw).hexdigest()}]}
            (root / 'manifest.json').write_text(json.dumps(manifest))
            inventory = prereg.inventory_manifests(root)
            geometry = prereg.prior_strategy_geometries(inventory)
            self.assertIn(prereg.geometry_identity(world), geometry['geometries'])
            (root / 'map.json').write_bytes(b'{}')
            with self.assertRaises(ValueError):
                prereg.prior_strategy_geometries(inventory)

    def test_prior_case_maps_follow_the_case_path_and_require_matching_seed(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            (root / 'fresh' / 'train').mkdir(parents=True)
            (root / 'fresh' / 'inputs').mkdir()
            world = {'width': 100, 'depth': 100, 'metal_nodes': []}
            (root / 'fresh' / 'inputs' / 'map.json').write_text(json.dumps(world))
            case = {'seed': 7, 'map_path': '../inputs/map.json'}
            (root / 'fresh' / 'train' / 'case.json').write_text(json.dumps(case))
            manifest = {'schema_version': 1, 'cases': [{'file': 'train/case.json', 'map_file': 'map.json', 'seed': 7}]}
            (root / 'manifest.json').write_text(json.dumps(manifest))
            inventory = prereg.inventory_manifests(root)
            result = prereg.prior_case_geometries(inventory)
            self.assertIn(prereg.geometry_identity(world), result['geometries'])
            prereg.verify_prior_assets(result)
            case['seed'] = 8
            (root / 'fresh' / 'train' / 'case.json').write_text(json.dumps(case))
            with self.assertRaises(ValueError):
                prereg.verify_prior_assets(result)
            with self.assertRaises(ValueError):
                prereg.prior_case_geometries(inventory)

    def test_missing_direct_map_requires_pinned_receipt_for_external_catalog(self):
        with tempfile.TemporaryDirectory() as folder:
            base = Path(folder); root = base / 'runs'; external = base / 'catalog'
            (root / 'run' / 'inputs').mkdir(parents=True); external.mkdir()
            world = {'width': 100, 'depth': 100, 'metal_nodes': []}
            data = json.dumps(world).encode(); (external / 'terrain.json').write_bytes(data)
            manifest = root / 'run' / 'inputs' / 'manifest.json'
            manifest.write_text(json.dumps({'cases': [{'map': 'terrain.json'}]}))
            receipt = {'manifest_sha256': hashlib.sha256(manifest.read_bytes()).hexdigest(),
                       'map_sha256': {'terrain.json': hashlib.sha256(data).hexdigest()}}
            (root / 'run' / 'receipt.json').write_text(json.dumps(receipt))
            inventory = prereg.inventory_manifests(root)
            with self.assertRaises(ValueError):
                prereg.prior_case_geometries(inventory, mode='direct')
            found = prereg.prior_case_geometries(inventory, mode='direct', external_roots=[external])
            self.assertIn(prereg.geometry_identity(world), found['geometries'])
            (external / 'terrain.json').write_text('{}')
            with self.assertRaises(ValueError):
                prereg.prior_case_geometries(inventory, mode='direct', external_roots=[external])

    def test_legacy_synthetic_map_reconstruction_must_match_receipt_hash(self):
        current = {'width': 100, 'depth': 100, 'metal_nodes': [],
                   'ach_provenance': {'kind': 'synthetic_controlled', 'family': 'flat'},
                   'content_hash': 'synthetic:defense:new'}
        raw = prereg._legacy_synthetic_map_bytes(json.dumps(current).encode())
        old = json.loads(raw)
        self.assertNotIn('ach_provenance', old)
        self.assertEqual(old['provenance']['format'], 'ach.synthetic.defense')
        self.assertEqual(prereg.geometry_identity(current), prereg.geometry_identity(old))
        self.assertIsNone(prereg._legacy_synthetic_map_bytes(b'{"width": 100}'))

    def test_prior_direct_map_names_resolve_from_the_manifest_maps_directory(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            (root / 'maps').mkdir()
            world = {'width': 100, 'depth': 100, 'metal_nodes': []}
            (root / 'maps' / 'terrain.json').write_text(json.dumps(world))
            (root / 'manifest.json').write_text(json.dumps({'schema_version': 1, 'cases': [
                {'map': 'terrain.json', 'seeds': [4, 5]}]}))
            result = prereg.prior_case_geometries(prereg.inventory_manifests(root))
            self.assertIn(prereg.geometry_identity(world), result['geometries'])
            result = prereg.prior_case_geometries(prereg.inventory_manifests(root), mode='direct')
            self.assertEqual(result['references_checked'], 1)


if __name__ == '__main__':
    unittest.main()
