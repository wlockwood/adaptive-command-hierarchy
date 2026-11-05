"""Offline construction contracts; these tests do not qualify native tactics."""
import importlib.util
from collections import deque
import json
import math
from pathlib import Path
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[1]
SPEC = importlib.util.spec_from_file_location('routing', ROOT/'tools/prepare-terrain-routing.py')
gen = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(gen)


class TerrainRouting(unittest.TestCase):
    def test_reproducible_frozen_sources_and_disjoint_ancestry(self):
        with tempfile.TemporaryDirectory() as tmp:
            a, b = Path(tmp)/'a', Path(tmp)/'b'
            first = gen.build(a)
            self.assertEqual(first, gen.build(b))
            self.assertEqual((a/'inputs/catalog.json').read_bytes(), gen.CATALOG.read_bytes())
            self.assertEqual((a/'inputs/movement-profiles.json').read_bytes(), gen.PROFILES.read_bytes())
            self.assertEqual(len(first['cases']), 8)
            train = {c['topology_ancestry'] for c in first['cases'] if c['partition']=='train'}
            dev = {c['topology_ancestry'] for c in first['cases'] if c['partition']=='development'}
            self.assertTrue(train.isdisjoint(dev))
            self.assertEqual({c['family'] for c in first['cases']}, set(gen.FAMILIES))
            self.assertTrue(first['acceptance']['declared_before_native_runs'])
            for c in first['cases']:
                self.assertFalse(c['positive_teaching_label'])
                s=json.loads((a/c['file']).read_text())
                self.assertEqual(s['mission_targets'], ['protected-asset']*2)
                self.assertEqual([v['mission'] for v in s['bots']], ['raid','defend'])
                self.assertTrue(all('terrain_navigation' not in v for v in s['bots']))
                self.assertTrue(all(v['sight']==v['radar']==0 for v in s['sensors']))
                self.assertGreaterEqual(s['starting_resources']['energy'], max(c['weapon_energy_allowance']))
                self.assertEqual(s['starting_resources']['energy'], s['base_storage']['energy'])

    def test_large_singleton_sizes_and_geometry(self):
        units=gen.base.read(gen.CATALOG)['unit_catalog']
        for count in (1, 128, 512):
            with tempfile.TemporaryDirectory() as tmp:
                folder=Path(tmp)/'cases'
                manifest=gen.build(folder, min_units=count, max_units=count)
                for c in manifest['cases']:
                    self.assertEqual(c['mobile_counts'], [count,count])
                    s=gen.base.read(folder/c['file'])
                    gen.base.validate_layout(s['spawns'], units, s['map_size'])
                    terrain=gen.base.read(folder/'inputs'/c['map_file'])
                    for spawn in s['spawns']:
                        u=units[spawn['definition']]
                        if u.get('movement_class'):
                            layer=next(v for v in terrain['passability'] if v['movement_class']==u['movement_class'])
                            x=int(spawn['position']['x']/128); z=int(spawn['position']['z']/128)
                            self.assertTrue(layer['passable'][z*layer['cols']+x])
                    asset=next(v for v in s['spawns'] if v['name']=='protected-asset')
                    radar=next(v for v in s['spawns'] if v['name']=='radar-0')
                    self.assertLessEqual(math.dist(list(asset['position'].values()),list(radar['position'].values())),units[radar['definition']]['radar_radius'])

    def test_rough_access_and_threat_declaration(self):
        with tempfile.TemporaryDirectory() as tmp:
            folder=Path(tmp)/'cases'; manifest=gen.build(folder)
            for case in manifest['cases']:
                terrain=gen.base.read(folder/'inputs'/case['map_file'])
                if case['family']=='rough_approach':
                    masks={v['movement_class'].upper():v['passable'] for v in terrain['passability']}
                    self.assertTrue(any(a and not b for a,b in zip(masks['TBOT3'],masks['TANK3'])))
                if case['family']=='threatened_choke':
                    self.assertTrue(case['geometry']['bypass_waypoints'])
                    self.assertTrue(case['geometry']['threat_deployment'])
                    s=gen.base.read(folder/case['file'])
                    observer=next(v for v in s['spawns'] if v['name']=='choke-observer-0')
                    defender=next(v for v in s['spawns'] if v['name']=='mobile-1-0')
                    units=gen.base.read(gen.CATALOG)['unit_catalog']
                    self.assertLessEqual(math.dist(list(observer['position'].values()),list(defender['position'].values())),units[observer['definition']]['sight_distance'])

    def test_body_clear_grid_routes_to_fire_approach_and_safer_only_changes_mode(self):
        """Conservative grid diagnostic; the runtime still owns actual route safety."""
        units=gen.base.read(gen.CATALOG)['unit_catalog']
        with tempfile.TemporaryDirectory() as tmp:
            folder=Path(tmp)/'cases'; safer=Path(tmp)/'safer'
            manifest=gen.build(folder,min_units=16,max_units=16)
            gen.build(safer,min_units=16,max_units=16,navigation='safer')
            for case in manifest['cases']:
                s=gen.base.read(folder/case['file']); mode=gen.base.read(safer/case['file'])
                self.assertEqual(mode['bots'][0].pop('terrain_navigation'),'safer')
                self.assertEqual(s,mode)
                terrain=gen.base.read(folder/'inputs'/case['map_file'])
                asset=next(v for v in s['spawns'] if v['name']=='protected-asset')['position']
                for layer in terrain['passability']:
                    own=[v for v in s['spawns'] if v['side']==0 and units[v['definition']].get('movement_class')==layer['movement_class']]
                    if not own:continue
                    radius=max(units[v['definition']]['simulation']['radius'] for v in own)
                    cols,rows=layer['cols'],layer['rows']; masks=layer['passable']
                    obstacles=[v for v in s['spawns'] if v['side']==0 and not units[v['definition']]['is_mobile']]
                    def clear(x,z):
                        px,pz=(x+.5)*128,(z+.5)*128
                        if not masks[z*cols+x]:return False
                        for nz in range(max(0,z-1),min(rows,z+2)):
                            for nx in range(max(0,x-1),min(cols,x+2)):
                                if not masks[nz*cols+nx]:
                                    dx=max(nx*128-px,0,px-(nx+1)*128)
                                    dz=max(nz*128-pz,0,pz-(nz+1)*128)
                                    if math.hypot(dx,dz)<=radius:return False
                        return all(math.hypot(px-v['position']['x'],pz-v['position']['z'])>radius+units[v['definition']]['simulation']['radius'] for v in obstacles)
                    start=(int(own[0]['position']['x']//128),int(own[0]['position']['z']//128))
                    goal=(int((asset['x']-256)//128),int(asset['z']//128))
                    seen={start};queue=deque([start])
                    while queue:
                        x,z=queue.popleft()
                        for nx,nz in ((x-1,z),(x+1,z),(x,z-1),(x,z+1)):
                            p=nx,nz
                            if 0<=nx<cols and 0<=nz<rows and p not in seen and clear(nx,nz):seen.add(p);queue.append(p)
                    self.assertIn(goal,seen,(case['file'],layer['movement_class']))

    def test_every_family_crosses_all_size_bands_in_both_partitions(self):
        with tempfile.TemporaryDirectory() as tmp:
            manifest=gen.build(Path(tmp)/'cross',cases=32,min_units=2,max_units=128)
            for partition in ('train','development'):
                for family in gen.FAMILIES:
                    counts=[c['mobile_counts'][0] for c in manifest['cases'] if c['partition']==partition and c['family']==family]
                    self.assertEqual(len(counts),4)
                    bands=[0 if n<=4 else 1 if n<=16 else 2 if n<=64 else 3 for n in counts]
                    self.assertEqual(sorted(bands),[0,1,2,3],(partition,family,counts))

    def test_invalid_settings_and_no_overwrite(self):
        with tempfile.TemporaryDirectory() as tmp:
            for options in ({'min_units':0},{'max_units':513},{'families':['unknown']},{'navigation':'magic'},{'cases':1}):
                with self.assertRaises(ValueError):gen.build(Path(tmp)/'out',**options)
            out=Path(tmp)/'out';gen.build(out)
            with self.assertRaises(ValueError):gen.build(out)


if __name__=='__main__':unittest.main()
