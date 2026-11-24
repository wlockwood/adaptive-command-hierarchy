"""Behavioral checks for sampled faction/value/size encounter construction."""
import importlib.util
import json
import math
from pathlib import Path
import random
import tempfile
import unittest

SPEC = importlib.util.spec_from_file_location('procedural', Path(__file__).with_name('prepare-procedural-battles.py'))
gen = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(gen)


def fixtures(folder):
    units, factions = {}, {}
    for faction, prefix in [('armada','arm'),('cortex','cor'),('legion','leg')]:
        names = []
        for role, metal, energy in [('light',50,300),('medium',200,600),('heavy',800,1200),('scout',30,60),('radar',60,600),('asset',500,900)]:
            name = prefix+role
            mobile = role not in ('radar','asset')
            units[name] = {'metal_cost':metal,'energy_cost':energy,'is_mobile':mobile,
                'health':metal*3,'movement_class':'BOT' if mobile else None,
                'radar_radius':3500 if role=='radar' else 0,
                'simulation':{'radius':18 if mobile else 40,'max_speed':60 if mobile else 0,
                    'weapons':[{'range':300,'damage':20,'reload':1}] if mobile else []}}
            if role in ('light','medium','heavy'):names.append(name)
        factions[faction]={'combat':names,'scouts':[prefix+'scout'],'radar':prefix+'radar','asset':prefix+'asset','product':prefix+'light'}
    catalog=folder/'catalog.json'; pools=folder/'pools.json'
    catalog.write_text(json.dumps({'unit_catalog':units}));pools.write_text(json.dumps({'schema_version':1,'factions':factions}))
    return catalog,pools,units,factions


class ProceduralBattles(unittest.TestCase):
    def assert_passable_connected(self,mask):
        from collections import deque
        normal=mask['passable'];cols=mask['cols'];rows=mask['rows']
        first=normal.index(True);seen={first};queue=deque([first])
        while queue:
            i=queue.popleft();x,z=i%cols,i//cols
            for nx,nz in [(x-1,z),(x+1,z),(x,z-1),(x,z+1)]:
                j=nz*cols+nx
                if 0<=nx<cols and 0<=nz<rows and normal[j] and j not in seen:
                    seen.add(j);queue.append(j)
        self.assertEqual(len(seen),sum(normal))

    def test_flat_plateau_interior_is_locally_passable_to_all_ground_classes(self):
        terrain=gen.terrain_map({'x':5120,'z':3072},{'TANK3','BOT2','TBOT3'},'ridge',
            random.Random(17),512,differential_terrain=True,shelf_center={'x':2048,'z':1536})
        h=terrain['heights'];layers=terrain['passability'];flat_high=[]
        for row in range(h['rows']-1):
            for col in range(h['cols']-1):
                values=[h['values'][z*h['cols']+x] for x,z in
                    [(col,row),(col+1,row),(col,row+1),(col+1,row+1)]]
                if len(set(values))==1 and values[0]>0 and col*128<2304:
                    flat_high.append(row*(h['cols']-1)+col)
        self.assertTrue(flat_high)
        for layer in layers:
            self.assertTrue(all(layer['passable'][i] for i in flat_high),layer['movement_class'])

    def test_default_and_explicit_masks_are_reproducible_and_flat_is_unchanged(self):
        # Gentle ridge and flat terrain retain their old physics. Choke masks
        # intentionally change: cliff cells, rather than whole raised volumes.
        expected={'flat':'96a1d9621e592ec627afba3768879f93903e5fe1d4384be9e7f78d7f8cf43bc7',
            'ridge':'5c91fce17afa5fe656cea5d6741b1af63741608342639309e60d22ace4d30750'}
        for kind in ('flat','ridge','choke'):
            baseline=gen.terrain_map({'x':5120,'z':3072},{'BOT','tbot3'},kind,random.Random(17),512)
            if kind in expected:
                self.assertEqual(baseline['content_hash'],'authored-sha256:'+expected[kind])
            explicit=gen.terrain_map({'x':5120,'z':3072},{'BOT','tbot3'},kind,random.Random(17),512,differential_terrain=False)
            self.assertEqual(baseline,explicit)
            self.assertEqual(baseline['passability'],gen.movement.passability_from_height(baseline['heights'],{'BOT','tbot3'}))
            if kind=='flat':
                self.assertEqual(baseline,gen.terrain_map({'x':5120,'z':3072},{'BOT','tbot3'},kind,random.Random(17),512,differential_terrain=True))

    def test_slope_masks_order_classes_and_keep_a_lowland_bypass(self):
        from collections import deque
        for kind in ['ridge','choke']:
            size={'x':5120,'z':3072};classes={'BOT','tank3','tbot3','TBOT3'}
            base=gen.terrain_map(size,classes,kind,random.Random(17),512)
            authored=gen.terrain_map(size,classes,kind,random.Random(17),512,differential_terrain=True)
            masks={p['movement_class']:p for p in authored['passability']}
            bot=masks['BOT']['passable'];tank=masks['tank3']['passable'];special=masks['tbot3']['passable']
            self.assertEqual(special,masks['TBOT3']['passable'])
            self.assertTrue(all(not t or b for t,b in zip(tank,bot)))
            self.assertTrue(all(not b or a for b,a in zip(bot,special)))
            self.assertTrue(any(b and not t for b,t in zip(bot,tank)),kind)
            self.assertTrue(any(a and not b for a,b in zip(special,tank)))
            cols=masks['tank3']['cols'];rows=masks['tank3']['rows']
            # Isolated flat tops may be valid stations. Require the exterior
            # ground route around the obstacle, not global connectivity of tops.
            first=cols+1;goal=(rows-2)*cols+cols-2
            seen={first};queue=deque([first])
            while queue:
                i=queue.popleft();x,z=i%cols,i//cols
                for nx,nz in [(x-1,z),(x+1,z),(x,z-1),(x,z+1)]:
                    j=nz*cols+nx
                    if 0<=nx<cols and 0<=nz<rows and tank[j] and j not in seen:
                        seen.add(j);queue.append(j)
            self.assertIn(goal,seen)
            self.assertEqual(authored['water_level'],base['water_level'])
            self.assertEqual(authored['static_blockers'],base['static_blockers'])

    def test_differential_terrain_setting_is_explicit_reproducible_and_boolean(self):
        with tempfile.TemporaryDirectory() as tmp:
            base=Path(tmp);catalog,pools,_,_=fixtures(base)
            a=gen.build(base/'a',catalog,pools,seed=917,cases=8,differential_terrain=True)
            b=gen.build(base/'b',catalog,pools,seed=917,cases=8,differential_terrain=True)
            self.assertEqual(a,b)
            self.assertTrue(a['settings']['differential_terrain'])
            self.assertTrue(all(c['differential_terrain'] for c in a['cases']))
            for case in a['cases']:
                scenario=json.loads((base/'a'/case['file']).read_text())
                self.assertEqual(scenario['bots'][0]['terrain_positioning'],'tactical_high_ground')
                self.assertNotIn('terrain_positioning',scenario['bots'][1])
                asset_pos=next(s['position'] for s in scenario['spawns'] if s['name']=='protected-asset')
                if scenario['bots'][0]['mission']=='raid':
                    self.assertEqual(scenario['bots'][0]['raid_plan_mask'],'assault_only')
                    self.assertNotEqual(scenario['bots'][0]['rally'],asset_pos)
                if case['terrain']!='flat':
                    self.assertEqual(scenario['bots'][0]['terrain_navigation'],'shortest')
                    self.assertNotIn('terrain_navigation',scenario['bots'][1])
                terrain=json.loads((base/'a/inputs'/case['map_file']).read_text())
                mask=terrain['passability'][0]
                for spawn in scenario['spawns']:
                    x=int(spawn['position']['x']//128);z=int(spawn['position']['z']//128)
                    self.assertTrue(mask['passable'][z*mask['cols']+x])
                if case['terrain']!='flat':
                    center=case['shelf_center']
                    mobiles=[[s for s in scenario['spawns'] if s['name'].startswith(f'mobile-{side}-')] for side in (0,1)]
                    self.assertGreater(center['x']-128,max(s['position']['x']+18 for s in mobiles[0]))
                    self.assertLess(center['x']+128,min(s['position']['x']-18 for s in mobiles[1]))
                    self.assertEqual(center['z'],scenario['map_size']['z']/2)
            with self.assertRaises(ValueError):gen.build(base/'bad',catalog,pools,differential_terrain='yes')
            self.assertFalse((base/'bad').exists())

    def test_explicit_shelf_masks_change_only_where_height_gradients_change(self):
        size={'x':5120,'z':3072};classes={'BOT','TANK3','TBOT3'}
        base=gen.terrain_map(size,classes,'choke',random.Random(17),512)
        terrain=gen.terrain_map(size,classes,'choke',random.Random(17),512,
            differential_terrain=True,shelf_center={'x':2560,'z':1536})
        grid=terrain['heights'];old=base['heights'];changes=0
        for before,after in zip(base['passability'],terrain['passability']):
            self.assertEqual(before['movement_class'],after['movement_class'])
            for i,(a,b) in enumerate(zip(before['passable'],after['passable'])):
                if a==b:continue
                changes+=1;col,row=i%after['cols'],i//after['cols']
                nodes=[z*grid['cols']+x for x,z in [(col,row),(col+1,row),(col,row+1),(col+1,row+1)]]
                self.assertTrue(any(grid['values'][j]!=old['values'][j] for j in nodes))
        self.assertGreater(changes,0)

    def test_weapon_energy_allowance_scales_with_force_and_horizon(self):
        # Synthetic funding arithmetic: burst shots consume, projectiles do not.
        units={'rail':{'simulation':{'weapons':[{'energy_cost':400,'reload':7,'burst':1,'projectiles':3}]}},
               'burst':{'simulation':{'weapons':[{'energy_cost':5,'reload':.01,'burst':3}]}}}
        spawns=[{'side':0,'definition':'rail'} for _ in range(100)]+[{'side':1,'definition':'burst'}]
        allowance=gen.weapon_energy_allowance(spawns,units,2100)
        self.assertEqual(allowance,[84080000,10510])
        self.assertGreater(gen.weapon_energy_allowance(spawns,units,4200)[0],allowance[0])

    def test_every_integer_count_can_be_sampled_and_bands_cover_singletons_and_hundreds(self):
        rng=random.Random(71)
        counts={gen.sample_size(rng,1,320,i) for i in range(12000)}
        self.assertEqual(counts,set(range(1,321)))
        self.assertEqual(gen.sample_size(rng,17,17,4),17)

    def test_parity_uses_cost_and_allows_unequal_counts_without_cross_faction_units(self):
        with tempfile.TemporaryDirectory() as tmp:
            _,_,units,pools=fixtures(Path(tmp))
            for seed in range(20):
                result=gen.sample_match(units,pools,random.Random(seed),own_count=7,
                    own_faction='armada',enemy_faction='cortex',max_units=128,
                    regime='parity',outnumbered=True,energy_per_metal=60,tolerance=.15)
                self.assertEqual(len(result['own']),7)
                self.assertGreater(len(result['enemy']),7)
                self.assertTrue(all(x.startswith('arm') for x in result['own']))
                self.assertTrue(all(x.startswith('cor') for x in result['enemy']))
                ratio=result['enemy_value']/result['own_value']
                self.assertLessEqual(abs(ratio-1),.15+1e-8)
                self.assertAlmostEqual(result['own_value'],sum(units[x]['metal_cost']+units[x]['energy_cost']/60 for x in result['own']))

    def test_disadvantage_is_explicit_and_impossible_parity_is_rejected(self):
        with tempfile.TemporaryDirectory() as tmp:
            _,_,units,pools=fixtures(Path(tmp))
            result=gen.sample_match(units,pools,random.Random(22),own_count=12,
                own_faction='legion',enemy_faction='cortex',max_units=256,
                regime='disadvantage',outnumbered=True,energy_per_metal=60,tolerance=.15)
            self.assertGreater(result['target_enemy_own_ratio'],1.2)
            self.assertGreater(result['enemy_value']/result['own_value'],1)
            with self.assertRaisesRegex(ValueError,'feasible|match|budget'):
                gen.sample_match(units,pools,random.Random(4),own_count=1,
                    own_faction='armada',enemy_faction='cortex',max_units=1,
                    regime='parity',outnumbered=True,energy_per_metal=60,tolerance=.15)

    def test_bundle_is_reproducible_partitioned_mixed_and_physically_clear(self):
        with tempfile.TemporaryDirectory() as tmp:
            base=Path(tmp);catalog,pools,units,factions=fixtures(base)
            a,b,c=[base/name for name in ('a','b','c')]
            manifests=[gen.build(path,catalog,pools,seed=seed,cases=16,max_units=300) for path,seed in [(a,917),(b,917),(c,919)]]
            self.assertEqual(manifests[0],manifests[1])
            self.assertNotEqual(manifests[0]['cases'],manifests[2]['cases'])
            for relative in manifests[0]['outputs']:
                self.assertEqual((a/relative).read_bytes(),(b/relative).read_bytes())
            rows=manifests[0]['cases']
            self.assertTrue(any(row['mobile_counts'][0]==1 for row in rows))
            self.assertTrue(any(row['mobile_counts'][0]>=100 for row in rows))
            self.assertEqual(len({row['generation_seed'] for row in rows}),16)
            self.assertEqual({row['partition'] for row in rows},{'train','development'})
            for row in rows:
                scenario=json.loads((a/row['file']).read_text())
                self.assertGreaterEqual(scenario['starting_resources']['energy'],100000)
                self.assertGreaterEqual(scenario['base_storage']['energy'],scenario['starting_resources']['energy'])
                self.assertIn(scenario['bots'][0]['mission'],('raid','defend'))
                self.assertEqual({bot['mission'] for bot in scenario['bots']},{'raid','defend'})
                asset_pos=next(s['position'] for s in scenario['spawns'] if s['name']=='protected-asset')
                for bot in scenario['bots']:
                    if bot['mission']=='defend':self.assertEqual(bot['rally'],asset_pos)
                    else:self.assertNotEqual(bot['rally'],asset_pos)
                self.assertEqual(row['positive_teaching_label'],False)
                gen.validate_layout(scenario['spawns'],units,scenario['map_size'])
                for side in (0,1):
                    faction=factions[row['factions'][side]]
                    roster=[s for s in scenario['spawns'] if s['side']==side and units[s['definition']]['is_mobile']]
                    self.assertEqual(len(roster),row['mobile_counts'][side])
                    self.assertTrue(all(s['definition'] in faction['combat']+faction['scouts'] for s in roster))
                    scouts=[s for s in roster if s['definition'] in faction['scouts']]
                    self.assertLessEqual(len(scouts),len(roster)//10)
                    if scouts:
                        self.assertEqual(scenario['bots'][side]['scouting']['policy'],'evasive')
                        self.assertEqual({j['name'] for j in scenario['scout_assignments'][side]}, {s['name'] for s in scouts})
                        self.assertTrue(all(j['job']=='reconnaissance' for j in scenario['scout_assignments'][side]))
                    if len(roster)>=3:
                        self.assertGreaterEqual(len({s['definition'] for s in roster if s['definition'] in faction['combat']}),2)
                    self.assertGreaterEqual(scenario['bots'][side]['initial_squad_size'],1)
                    self.assertLessEqual(scenario['bots'][side]['initial_squad_size'],len(roster))
                desired=row['target_enemy_own_ratio']
                actual=row['enemy_own_value_ratio']
                self.assertLessEqual(abs(actual/desired-1),.15+1e-8)
                if row['outnumbered_required']:self.assertGreater(row['mobile_counts'][1],row['mobile_counts'][0])
                terrain=json.loads((a/'inputs'/row['map_file']).read_text())
                self.assertEqual(terrain['width'],scenario['map_size']['x'])
                self.assertEqual(terrain['depth'],scenario['map_size']['z'])

    def test_partition_generation_does_not_reuse_training_seed_domain(self):
        self.assertNotEqual(gen.case_seed(44,'train',0),gen.case_seed(44,'development',0))
        self.assertEqual(gen.case_seed(44,'train',0),gen.case_seed(44,'train',0))

    def test_minimum_size_bounds_apply_to_both_forces(self):
        with tempfile.TemporaryDirectory() as tmp:
            base=Path(tmp);catalog,pools,_,_=fixtures(base)
            manifest=gen.build(base/'bounded',catalog,pools,seed=29,cases=12,
                min_units=17,max_units=40,parity_fraction=0,outnumbered_fraction=0)
            for case in manifest['cases']:
                for count in case['mobile_counts']:
                    self.assertGreaterEqual(count,17)
                    self.assertLessEqual(count,40)

    def test_unknown_unit_invalid_settings_and_existing_output_fail_before_mutation(self):
        with tempfile.TemporaryDirectory() as tmp:
            base=Path(tmp);catalog,pools,_,_=fixtures(base)
            for kwargs in [{'min_units':0},{'max_units':513},{'energy_per_metal':0},{'tolerance':float('nan')}]:
                with self.assertRaises(ValueError):gen.build(base/'invalid',catalog,pools,**kwargs)
                self.assertFalse((base/'invalid').exists())
            with self.assertRaisesRegex(ValueError,'exist|overwrite'):gen.build(base,catalog,pools)
            d=json.loads(pools.read_text());d['factions']['armada']['combat'].append('corlight');pools.write_text(json.dumps(d))
            with self.assertRaisesRegex(ValueError,'faction'):gen.build(base/'wrong',catalog,pools)
            self.assertFalse((base/'wrong').exists())


if __name__=='__main__':unittest.main()
