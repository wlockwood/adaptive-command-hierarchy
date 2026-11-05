"""Offline ACH-1049 terrain contracts; no native simulation."""
import importlib.util
import copy
import json
from pathlib import Path
import tempfile
import unittest

HERE=Path(__file__).resolve().parent
SPEC=importlib.util.spec_from_file_location('terrain_battles',HERE/'prepare-terrain-battles.py')
terrain=importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(terrain)


class TerrainBattles(unittest.TestCase):
    def test_unit_slope_fields_do_not_control_movement_masks(self):
        catalog=terrain.catalog_with_additions()
        altered=copy.deepcopy(catalog)
        for unit in altered['unit_catalog'].values():
            unit.pop('max_slope',None)
        for kind in ('high-ground','choke'):
            self.assertEqual(terrain.make_map(kind,catalog)['passability'],
                             terrain.make_map(kind,altered)['passability'])
        self.assertEqual(terrain.movement_classes(altered)['tank2'],27)
        self.assertEqual(terrain.movement_classes(altered)['bot3'],54)
        self.assertEqual(terrain.movement_classes(altered)['BOT'],54)

    def test_choke_plateau_tops_open_and_steep_edges_block_ground_classes(self):
        catalog=terrain.catalog_with_additions()
        # Include the qualified all-terrain class even though older fixtures
        # contain ordinary combat units only; its unit-level slope is irrelevant.
        catalog['unit_catalog']['test-allterrain']={'movement_class':'TBOT3','max_slope':17}
        source=terrain.make_map('choke',catalog)
        masks={m['movement_class']:m['passable'] for m in source['passability']}
        def cell(x,z):
            return int(z//64)*terrain.COLS+int(x//64)
        for movement in ('tank2','bot3','BOT','TBOT3'):
            self.assertTrue(masks[movement][cell(3008,1024)],movement)
        self.assertFalse(masks['tank2'][cell(2784,1024)])
        self.assertFalse(masks['bot3'][cell(2784,1024)])
        self.assertTrue(masks['TBOT3'][cell(2784,1024)])

    def test_ridge_has_real_height_and_class_specific_slope_masks(self):
        catalog=terrain.catalog_with_additions()
        source=terrain.make_map('high-ground',catalog)
        self.assertGreaterEqual(terrain.height(source,4700,1536)-terrain.height(source,1900,1536),150)
        masks={m['movement_class']:m['passable'] for m in source['passability']}
        self.assertIn('BOT',masks)
        self.assertNotEqual(masks['tank2'],masks['bot3'])
        for movement in masks:
            path=terrain.route(source,movement,{'x':1900,'z':1536},{'x':4700,'z':1536},17.5)
            self.assertGreater(len(path),2)
            self.assertTrue(all(terrain.point_legal(source,movement,p,17.5) for p in path))

    def test_corner_cutting_is_never_a_route(self):
        catalog=terrain.catalog_with_additions()
        source=terrain.make_map('choke',catalog)
        for m in source['passability']:
            m.update(cols=2,rows=2,cell_size_x=3072,cell_size_z=1536,passable=[True,False,False,True])
        with self.assertRaisesRegex(ValueError,'route'):
            terrain.route(source,'BOT',{'x':100,'z':100},{'x':4000,'z':2000},17.5)

    def test_bypass_stays_connected_when_the_choke_is_closed(self):
        catalog=terrain.catalog_with_additions()
        source=terrain.make_map('choke',catalog)
        for m in source['passability']:
            for row in range(m['rows']):
                for col in range(m['cols']):
                    x,z=(col+.5)*64,(row+.5)*64
                    if 2752<=x<=3392 and 1344<=z<=1728:
                        m['passable'][row*m['cols']+col]=False
        for movement in terrain.movement_classes(catalog):
            via={'x':3072,'z':2816}
            path=(terrain.route(source,movement,{'x':4000,'z':1536},via,17.5)
                  +terrain.route(source,movement,via,{'x':1200,'z':1536},17.5)[1:])
            self.assertTrue(any(p['z']>=2560 for p in path), (movement,min(p['z'] for p in path),max(p['z'] for p in path)))

    def test_new_bundle_keeps_old_entries_counts_targets_routes_and_real_mex(self):
        with tempfile.TemporaryDirectory() as tmp:
            out=Path(tmp)/'bundle'
            manifest=terrain.build(out)
            self.assertEqual(len(manifest['cases']),8)
            catalog=terrain.read(out/'inputs/catalog.json')
            old=terrain.read(terrain.OLD_CATALOG)
            for name,value in old['unit_catalog'].items():
                self.assertEqual(catalog['unit_catalog'][name],value)
            self.assertEqual(set(manifest['added_definitions']),{'armmex','armck','armsolar'})
            for case in manifest['cases']:
                scenario=terrain.read(out/case['file'])
                source=terrain.read(out/case['map_file'])
                counts=[sum(s['side']==side and catalog['unit_catalog'][s['definition']]['is_mobile'] for s in scenario['spawns']) for side in (0,1)]
                self.assertEqual(counts,case['mobile_counts'])
                for spawn in scenario['spawns']:
                    unit=catalog['unit_catalog'][spawn['definition']]
                    if unit['is_mobile']:
                        self.assertTrue(terrain.point_legal(source,unit['movement_class'],spawn['position'],unit['simulation']['radius']))
                for route in case['candidate_routes']:
                    points=route['points']
                    for a,b in zip(points,points[1:]):
                        self.assertTrue(a['x']==b['x'] or a['z']==b['z'])
                        self.assertLessEqual(terrain.distance(a,b),64.001)
                if case['family']=='mex-outpost-defend':
                    named=next(s for s in scenario['spawns'] if s['name']=='protected-mex')
                    self.assertEqual(named['definition'],'armmex')
                    self.assertGreater(catalog['unit_catalog']['armmex']['extracts_metal'],0)
                    self.assertTrue(any(n['x']==named['position']['x'] and n['z']==named['position']['z'] for n in source['metal_nodes']))
            for relative,digest in manifest['outputs'].items():
                self.assertEqual(terrain.sha(out/relative),digest)


    def test_mex_nodes_target_two_metal_per_second_using_native_max_rule(self):
        with tempfile.TemporaryDirectory() as tmp:
            bundle=Path(tmp)/'economics'
            manifest=terrain.build(bundle)
            catalog=terrain.read(bundle/'inputs/catalog.json')['unit_catalog']
            mex=catalog['armmex']
            self.assertEqual(mex['extracts_metal'],0.001)
            self.assertEqual(mex['extract_range'],500.0)
            for case in manifest['cases']:
                if case['family']!='mex-outpost-defend':
                    self.assertIsNone(case['economics'])
                    continue
                scenario=terrain.read(bundle/case['file'])
                source=terrain.read(bundle/case['map_file'])
                economics=case['economics']
                self.assertEqual(economics['target_nominal_metal_per_second'],2.0)
                self.assertFalse(economics['construction_sites_independently_qualified'])
                self.assertEqual(economics['exported_extract_range'],500.0)
                self.assertIn('fallback 500',economics['extract_range_provenance'])
                self.assertIn('FIRST',economics['placement_rule'])
                self.assertEqual(set(economics['required_states']),{'active','enabled','powered','player-owned'})
                incomes=[]
                first_eligible_sites=[]
                for spawn in [s for s in scenario['spawns'] if s['definition']=='armmex']:
                    eligible=[node['yield_value'] for node in source['metal_nodes']
                              if terrain.distance(spawn['position'],node)<=mex['extract_range']]
                    self.assertEqual(len(eligible),1,'authored mex sites must have distinct non-overlapping eligible nodes')
                    first_eligible_sites.append(next(i for i,node in enumerate(source['metal_nodes'])
                        if terrain.distance(spawn['position'],node)<=mex['extract_range']))
                    income=mex['extracts_metal']*max(eligible,default=0.0)
                    self.assertAlmostEqual(income,2.0)
                    self.assertAlmostEqual(mex['extracts_metal']*sum(eligible),income)
                    incomes.append(income)
                self.assertEqual(len(set(first_eligible_sites)),3)
                self.assertTrue(economics['site_geometry_and_ordered_reservations_valid'])
                self.assertFalse(economics['native_initial_construction_qualified'])
                self.assertFalse(economics['builder_build_qualified'])
                self.assertEqual([r['first_node_index'] for r in economics['ordered_first_node_reservations']],[0,1,2])
                self.assertAlmostEqual(sum(incomes),6.0)
                self.assertEqual(economics['nominal_cluster_metal_per_second'],6.0)
                outside=[n['yield_value'] for n in source['metal_nodes']
                         if terrain.distance({'x':0,'z':0},n)<=mex['extract_range']]
                self.assertEqual(mex['extracts_metal']*max(outside,default=0.0),0.0)
                self.assertTrue(any('unpowered' in note for note in economics['caveats']))
                self.assertTrue(any('overflow' in note for note in economics['caveats']))



    def test_reservation_guard_rejects_a_reserved_first_node_even_with_an_alternative(self):
        catalog=terrain.catalog_with_additions()
        source={'metal_nodes':[{'x':100,'z':100,'yield_value':2000},
                               {'x':300,'z':100,'yield_value':2000}]}
        spawns=[{'name':'first','definition':'armmex','side':0,'position':{'x':100,'z':100}},
                {'name':'second','definition':'armmex','side':0,'position':{'x':300,'z':100}}]
        with self.assertRaisesRegex(ValueError,'FIRST.*reserved'):
            terrain.validate_mex_reservations(spawns,source,catalog)

    def test_synthetic_overlapping_income_uses_max_not_sum(self):
        mex=terrain.catalog_with_additions()['unit_catalog']['armmex']
        position={'x':0,'z':0}
        nodes=[{'x':0,'z':0,'yield_value':2000},{'x':384,'z':0,'yield_value':700},
               {'x':700,'z':0,'yield_value':9000}]
        eligible=[n['yield_value'] for n in nodes if terrain.distance(position,n)<=mex['extract_range']]
        self.assertEqual(len(eligible),2)
        self.assertAlmostEqual(mex['extracts_metal']*max(eligible),2.0)
        self.assertAlmostEqual(mex['extracts_metal']*sum(eligible),2.7)


if __name__=='__main__':
    unittest.main()
