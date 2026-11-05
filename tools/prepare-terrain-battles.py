#!/usr/bin/env python3
"""ACH-1049 new exposed terrain fixtures. Constructs inputs; runs no simulator."""
from __future__ import annotations
import argparse
from collections import deque
import copy
import hashlib
import importlib.util
import json
import math
from pathlib import Path

ROOT=Path(__file__).resolve().parent.parent
OLD_CATALOG=ROOT/'examples/bar-scale-battles/inputs/catalog.json'
ADDITIONS_FIXTURE=ROOT/'tools/fixtures/terrain-catalog-additions-v1.json'
ADDITIONS_SHA256='0a1b72b0dc6d391083322731b59a392360aeffb023edd5623c703933ce3ba9f5'
ADDED=('armmex','armck','armsolar')
WIDTH,DEPTH,CELL=6144,3072,64
COLS,ROWS=WIDTH//CELL,DEPTH//CELL
SEEDS={'a':751,'b':757}
TARGET_MEX_METAL_PER_SECOND=2.0
FAMILIES=('high-ground-raid','choke-exit-defend','supported-bypass-withdraw','mex-outpost-defend')
_spec=importlib.util.spec_from_file_location('scale_battle_helpers',ROOT/'tools/prepare-scale-battles.py')
scale=importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(scale)
read,sha,write,point,distance=scale.read,scale.sha,scale.write,scale.point,scale.distance
_movement_spec=importlib.util.spec_from_file_location('terrain_movement',Path(__file__).resolve().with_name('movement_terrain.py'))
movement_terrain=importlib.util.module_from_spec(_movement_spec)
_movement_spec.loader.exec_module(movement_terrain)


def catalog_with_additions():
    if sha(OLD_CATALOG)!=scale.PINNED_CATALOG_SHA256:
        raise ValueError('frozen scale catalog changed')
    old=read(OLD_CATALOG)
    if sha(ADDITIONS_FIXTURE)!=ADDITIONS_SHA256:
        raise ValueError('pinned added-definition fixture changed')
    fixture=read(ADDITIONS_FIXTURE)
    provenance=fixture['export_manifest']
    if provenance['rejected'] or set(fixture['added_definitions'])!=set(ADDED):
        raise ValueError('invalid source-export definition fixture')
    result=copy.deepcopy(old)
    for name in ADDED:
        if name not in provenance['units']:
            raise ValueError(f'missing source evidence: {name}')
        result['unit_catalog'][name]=fixture['added_definitions'][name]
    return result


def validate_mex_reservations(spawns,source,catalog):
    """Mirror native initial placement: snap, find FIRST eligible, reject reuse.

    This is an offline reservation guard, not native spawn or Builder Build
    qualification. Current source extractors have square footprints, so facing
    does not change the native 16-unit footprint-parity snapping rule.
    """
    reserved={}
    checks=[]
    for spawn in spawns:
        unit=catalog['unit_catalog'][spawn['definition']]
        if unit.get('extracts_metal',0)<=0:
            continue
        footprint=unit['footprint']
        if footprint[0]!=footprint[1]:
            raise ValueError('reservation guard requires explicit facing for a non-square extractor')
        def snap(value,size):
            return math.floor(value/16)*16+8 if size%2 else math.floor((value+8)/16)*16
        position=point(snap(spawn['position']['x'],footprint[0]),snap(spawn['position']['z'],footprint[1]))
        eligible=[i for i,node in enumerate(source['metal_nodes'])
                  if distance(position,node)<=unit['extract_range']]
        if not eligible:
            raise ValueError(f"extractor {spawn['name']} has no eligible discrete node")
        first=eligible[0]
        if first in reserved:
            raise ValueError(f"FIRST node {first} already reserved by {reserved[first]} for extractor {spawn['name']}")
        reserved[first]=spawn['name']
        checks.append({'extractor':spawn['name'],'snapped_position':position,'eligible_node_indices':eligible,
                       'first_node_index':first,'first_node_was_unreserved':True})
    return checks


def movement_classes(catalog):
    profiles=movement_terrain.load_profiles()
    classes={'BOT'}
    for unit in catalog['unit_catalog'].values():
        name=unit.get('movement_class')
        if name:
            classes.add(name)
    unknown=[name for name in classes if name.upper() not in profiles]
    if unknown:
        raise ValueError(f'unknown ground movement classes: {sorted(unknown)}')
    return {name:profiles[name.upper()]['effective_maxslope_degrees'] for name in sorted(classes)}


def make_map(kind,catalog,mirrored=False):
    def elevation(x,z):
        if kind=='high-ground':
            ramp=max(0,min(1,(x-2304)/1280))
            shoulder=max(0,min(1,(z-640)/256,(2432-z)/256))
            return round(160*ramp*shoulder,4)
        if kind=='choke':
            return 320.0 if 2816<=x<=3328 and 0<=z<=2496 and not 1408<=z<=1664 else 0.0
        raise ValueError('unknown terrain kind')
    heights=[elevation(x*CELL,z*CELL) for z in range(ROWS+1) for x in range(COLS+1)]
    if mirrored:
        heights.reverse()
    height_grid={'cols':COLS+1,'rows':ROWS+1,'origin_x':0.0,'origin_z':0.0,
                 'step_x':CELL,'step_z':CELL,'values':heights}
    masks=movement_terrain.passability_from_height(height_grid,movement_classes(catalog))
    source={'source_version':1,'map_name':f'ACH-1049 authored {kind} '+('mirrored' if mirrored else 'original'),
            'content_hash':'','width':WIDTH,'depth':DEPTH,'water_level':0.0,
            'heights':height_grid,
            'passability':masks,'metal_nodes':[],'continuous_metal':None,'geothermal_nodes':[],'static_blockers':[],
            'wind_min':0.0,'wind_max':0.0,'tidal':0.0}
    return source


def height(source,x,z):
    grid=source['heights']
    fx=max(0,min(grid['cols']-1,(x-grid['origin_x'])/grid['step_x']))
    fz=max(0,min(grid['rows']-1,(z-grid['origin_z'])/grid['step_z']))
    ix,iz=min(int(fx),grid['cols']-2),min(int(fz),grid['rows']-2)
    tx,tz=fx-ix,fz-iz
    sample=lambda dx,dz:grid['values'][(iz+dz)*grid['cols']+ix+dx]
    return ((sample(0,0)*(1-tx)+sample(1,0)*tx)*(1-tz)+(sample(0,1)*(1-tx)+sample(1,1)*tx)*tz)


def point_legal(source,movement,position,radius):
    mask=next((m for m in source['passability'] if m['movement_class']==movement),None)
    if mask is None or radius<0:
        return False
    x,z=position['x'],position['z']
    if x-radius<0 or z-radius<0 or x+radius>=source['width'] or z+radius>=source['depth']:
        return False
    sx,sz=mask['cell_size_x'],mask['cell_size_z']
    for row in range(max(0,int((z-radius)//sz)),min(mask['rows']-1,int((z+radius)//sz))+1):
        for col in range(max(0,int((x-radius)//sx)),min(mask['cols']-1,int((x+radius)//sx))+1):
            if not mask['passable'][row*mask['cols']+col]:
                dx=max(col*sx-x,0,x-(col+1)*sx)
                dz=max(row*sz-z,0,z-(row+1)*sz)
                if math.hypot(dx,dz)<radius+1e-6:
                    return False
    return True


def route(source,movement,start,goal,radius=17.5):
    mask=next(m for m in source['passability'] if m['movement_class']==movement)
    sx,sz=mask['cell_size_x'],mask['cell_size_z']
    cell=lambda p:(int(p['x']//sx),int(p['z']//sz))
    start_cell,goal_cell=cell(start),cell(goal)
    center=lambda c:point((c[0]+.5)*sx,(c[1]+.5)*sz)
    if not point_legal(source,movement,start,radius) or not point_legal(source,movement,goal,radius):
        raise ValueError(f'route endpoints blocked for {movement}')
    previous={start_cell:None}
    queue=deque([start_cell])
    while queue:
        current=queue.popleft()
        if current==goal_cell:
            result=[]
            while current is not None:
                result.append(center(current));current=previous[current]
            return result[::-1]
        for dx,dz in ((1,0),(-1,0),(0,1),(0,-1)):
            neighbor=(current[0]+dx,current[1]+dz)
            if (neighbor not in previous and 0<=neighbor[0]<mask['cols'] and 0<=neighbor[1]<mask['rows']
                and point_legal(source,movement,center(neighbor),radius)):
                previous[neighbor]=current;queue.append(neighbor)
    raise ValueError(f'no route for {movement}')


def reachable_cells(source,movement,goal,radius=17.5):
    mask=next(m for m in source['passability'] if m['movement_class']==movement)
    sx,sz=mask['cell_size_x'],mask['cell_size_z']
    start=(int(goal['x']//sx),int(goal['z']//sz))
    visited={start};queue=deque([start])
    while queue:
        col,row=queue.popleft()
        for dx,dz in ((1,0),(-1,0),(0,1),(0,-1)):
            candidate=(col+dx,row+dz)
            if (candidate not in visited and 0<=candidate[0]<mask['cols'] and 0<=candidate[1]<mask['rows']
                and point_legal(source,movement,point((candidate[0]+.5)*sx,(candidate[1]+.5)*sz),radius)):
                visited.add(candidate);queue.append(candidate)
    return visited


def mirror(p):
    return point(WIDTH-p['x'],DEPTH-p['z'])


def content_hash(source):
    source['content_hash']=''
    source['content_hash']='authored-sha256:'+hashlib.sha256(json.dumps(source,sort_keys=True,separators=(',',':')).encode()).hexdigest()


def acceptance():
    return [
        'Exact initial mobile counts: 20v20 for Raid/Defend, 10v40 for bypass Withdraw. Fixed guns, radar, mex and solar are separate.',
        'Before native runs, every movement class including BOT has a body-clearance route; cardinal adjacency forbids diagonal corner cutting. Static geometry capacity is not native reachability.',
        'High ground has a real 160-unit height contrast and a graded ramp; no invented damage bonus or claim of learned terrain use.',
        'Choke crossing width is 256 versus a 768-wide 20-unit grid; the independent 512-wide southern bypass remains connected when the choke is closed.',
        'Mex target is source-exported armmex over an authored public metal node. Prebuilt outpost fixtures do not demonstrate construction, build-order control, economy learning or strategic training.',
        'Require actual opposing mobile launches, route/terrain contact evidence and separately reported casualties, metal/energy, surviving HP, protected-target health, time and command churn. Quiet mission passes are not sufficient.',
        'Retain failures, source identity and zero-rejection/disagreement checks; do not widen arrival circles, remove terrain, tune unit stats or promote controllers after seeing results.',
    ]


def build(out):
    out=Path(out)
    if out.exists():
        raise ValueError('refusing to overwrite existing terrain bundle')
    catalog=catalog_with_additions();units=catalog['unit_catalog'];cases=[];pending=[];maps=[]
    helper_spec=importlib.util.spec_from_file_location('armed_support',ROOT/'tools/armed_support.py')
    helper=importlib.util.module_from_spec(helper_spec);helper_spec.loader.exec_module(helper)
    for family in FAMILIES:
        for variant,seed in SEEDS.items():
            withdrawal=family=='supported-bypass-withdraw'
            kind='choke' if family in ('choke-exit-defend','supported-bypass-withdraw') else 'high-ground'
            source=make_map(kind,catalog,variant=='b')
            mission='withdraw' if withdrawal else 'raid' if family=='high-ground-raid' else 'defend'
            own_center=point(4000 if withdrawal else 1900 if mission=='raid' else 3800 if family=='choke-exit-defend' else 3600,1536)
            enemy_center=point(5100 if withdrawal else 4000 if mission=='raid' else 1700 if family=='choke-exit-defend' else 1900,1536)
            ours=scale.army(10 if withdrawal else 20,0,own_center)
            theirs=scale.army(40 if withdrawal else 20,1,enemy_center)
            rally=point(1200,1536);assets=[];support=[];witness=None
            target_name='protected-mex' if family=='mex-outpost-defend' else 'protected-asset'
            radars=[{'definition':'armrad','name':'side0-radar','side':0,
                     'position':point(3300,1024) if mission=='raid' else point(own_center['x'],600)},
                    {'definition':'armrad','name':'side1-radar','side':1,
                     'position':point(4600,600) if withdrawal else point(3200,1536) if family=='choke-exit-defend'
                     else point(3300,1024) if family=='mex-outpost-defend' else point(4500,600)}]
            if withdrawal:
                witness=scale.assembly_witness(10,rally,17.5)
                support=[{'definition':'armhlt','name':'support-center','side':0,'position':dict(rally)}]
                support.extend({'definition':'armhlt','name':f'support-front-{i}','side':0,
                                'position':point(1880,1536+offset)} for i,offset in enumerate((-300,0,300)))
                support.extend({'definition':'armhlt','name':f'hostile-choke-gun-{i}','side':1,
                                'position':point(3500,z)} for i,z in enumerate((1152,1920)))
                radars.append({'definition':'armrad','name':'rally-radar','side':0,'position':point(1000,2500)})
                slowest=min(ours,key=lambda s:units[s['definition']]['simulation']['max_speed'])
                targets=[None,slowest['name']]
                goal=rally
            else:
                goal=point(4700 if family!='mex-outpost-defend' else 4300,1536)
                assets=[{'definition':'armmex' if family=='mex-outpost-defend' else 'armlab','name':target_name,
                         'side':1 if mission=='raid' else 0,'position':dict(goal)}]
                if family=='mex-outpost-defend':
                    assets.extend({'definition':'armmex','name':f'outpost-mex-{i}','side':0,
                                   'position':point(4300,z)} for i,z in enumerate((928,2144)))
                    assets.extend({'definition':'armsolar','name':f'outpost-solar-{i}','side':0,
                                   'position':point(4700,z)} for i,z in enumerate((1344,1728)))
                    support=[{'definition':'armhlt','name':f'outpost-defense-{i}','side':0,
                              'position':point(3900,z)} for i,z in enumerate((1000,2072))]
                targets=[target_name,target_name];rally=goal
            if variant=='b':
                for spawn in ours+theirs+assets+radars+support:
                    spawn['position']=mirror(spawn['position'])
                own_center,enemy_center,rally,goal=map(mirror,(own_center,enemy_center,rally,goal))
                if witness:
                    witness['center']=rally;witness['points']=[mirror(p) for p in witness['points']]
            spawns=ours+theirs+assets+radars+support
            scale.validate_layout(spawns,units)
            for spawn in spawns:
                unit=units[spawn['definition']]
                movement=unit['movement_class'] if unit['is_mobile'] else 'BOT'
                if not point_legal(source,movement,spawn['position'],unit['simulation']['radius']):
                    raise ValueError(f"{family}-{variant}: illegal terrain spawn {spawn['name']}")
            named={s['name']:s for s in spawns}
            enemy_mission='defend' if mission=='raid' else 'raid'
            for side,order in enumerate((mission,enemy_mission)):
                if order=='raid':
                    target=named[targets[side]]
                    if not any(r['side']==side and distance(r['position'],target['position'])<=units['armrad']['radar_radius'] for r in radars):
                        raise ValueError('named Raid target outside legal initial radar range')
            for spawn in assets:
                if spawn['definition']=='armmex':
                    p=spawn['position'];source['metal_nodes'].append({'x':p['x'],'y':height(source,p['x'],p['z']),
                                                                    'z':p['z'],'yield_value':TARGET_MEX_METAL_PER_SECOND/units['armmex']['extracts_metal']})
            reservation_checks=validate_mex_reservations(spawns,source,catalog)
            route_start=own_center if mission in ('raid','withdraw') else enemy_center
            route_goal=goal if withdrawal else point(goal['x']+(192 if variant=='b' else -192),goal['z'])
            candidates=[]
            for movement in sorted(movement_classes(catalog)):
                path=route(source,movement,route_start,route_goal,17.5)
                candidates.append({'kind':'shortest-public-terrain','movement_class':movement,'body_radius':17.5,
                                   'start':route_start,'goal':route_goal,'points':path,
                                   'distance':sum(distance(a,b) for a,b in zip(path,path[1:]))})
                if kind=='choke':
                    blocked=copy.deepcopy(source)
                    for mask in blocked['passability']:
                        for row in range(ROWS):
                            for col in range(COLS):
                                p=point((col+.5)*CELL,(row+.5)*CELL)
                                canonical=mirror(p) if variant=='b' else p
                                if 2752<=canonical['x']<=3392 and 1344<=canonical['z']<=1728:
                                    mask['passable'][row*COLS+col]=False
                    via=point(3072,2816)
                    if variant=='b':
                        via=mirror(via)
                    bypass=route(blocked,movement,route_start,via,17.5)+route(blocked,movement,via,route_goal,17.5)[1:]
                    candidates.append({'kind':'independent-bypass-with-choke-disabled','movement_class':movement,
                                       'body_radius':17.5,'start':route_start,'goal':route_goal,'points':bypass,
                                       'distance':sum(distance(a,b) for a,b in zip(bypass,bypass[1:]))})
            connectivity=[]
            for movement in sorted(movement_classes(catalog)):
                connected=reachable_cells(source,movement,route_goal,17.5)
                class_spawns=[s for s in ours+theirs if units[s['definition']]['movement_class']==movement]
                for spawn in class_spawns:
                    p=spawn['position'];cell=(int(p['x']//CELL),int(p['z']//CELL))
                    if cell not in connected:
                        raise ValueError(f"{family}-{variant}: disconnected spawn {spawn['name']}")
                connectivity.append({'movement_class':movement,'body_radius':17.5,
                                     'connected_cells_from_goal':len(connected),
                                     'verified_mobile_spawn_names':[s['name'] for s in class_spawns]})
            armed=None
            if witness:
                fixed=[s['position'] for s in support+radars if s['side']==0]
                witness['fixed_reservations']=fixed
                for p in witness['points']:
                    if any(distance(p,f)<192 for f in fixed):
                        raise ValueError('arrival witness overlaps fixed structure')
                    for movement in movement_classes(catalog):
                        if not point_legal(source,movement,p,17.5):
                            raise ValueError('arrival witness has illegal terrain')
                armed=helper.validate_armed_support(catalog,[s for s in support if s['side']==0],[s['name'] for s in ours],
                    rally,witness['radius'],approach=own_center,
                    assembly_stations=[{'id':f'station-{i}','position':p,'radius':17.5} for i,p in enumerate(witness['points'])])
                if not armed['stations_covered'] or not armed['entry_covered']:
                    raise ValueError('unsupported arrival')
            # Horizon includes the longer independent bypass, not only direct distance.
            travel=max(c['distance'] for c in candidates)+768
            horizon=math.ceil((travel/45*1.5+30)/10)*300
            scenario={'schema_version':1,'name':f'{family}-{variant}','seed':seed,
                      'catalog_path':'../inputs/catalog.json','map_path':f'../inputs/{family}-{variant}.map_source.json',
                      'map_size':{'x':WIDTH,'z':DEPTH},'max_ticks':horizon+30,
                      'starting_resources':{'metal':20000,'energy':100000},
                      'sensors':[{'sight':0,'radar':0,'error':8},{'sight':0,'radar':0,'error':8}],
                      'mission_targets':targets,'spawns':spawns,
                      'bots':[scale.bot(mission,rally,horizon,witness['radius'] if witness else None),
                              scale.bot(enemy_mission,enemy_center,horizon,opponent=True)]}
            content_hash(source)
            relative=f"{'train' if variant=='a' else 'development'}/{family}-{variant}.json"
            map_file=f'inputs/{family}-{variant}.map_source.json'
            pending.append((relative,scenario));maps.append((map_file,source))
            cases.append({'id':scenario['name'],'family':family,'variant':variant,'seed':seed,'mission':mission,
                          'file':relative,'map_file':map_file,'mobile_counts':[len(ours),len(theirs)],
                          'fixed_counts_by_side':{str(side):dict(__import__('collections').Counter(s['definition'] for s in assets+support+radars if s['side']==side)) for side in (0,1)},
                          'forces':{'own_mobile':scale.table(ours,units),'opponent_mobile':scale.table(theirs,units),
                                    'independent_support':scale.table(support,units),'assets':scale.table(assets,units),'radar':scale.table(radars,units)},
                           'candidate_routes':candidates,'spawn_connectivity':connectivity,'assembly_circle':witness,'armed_support':armed,
                          'economics': None if family!='mex-outpost-defend' else {
                              'target_nominal_metal_per_second':TARGET_MEX_METAL_PER_SECOND,
                              'extractor_definition':'armmex','source_extracts_metal':units['armmex']['extracts_metal'],
                              'exported_extract_range':units['armmex']['extract_range'],
                              'extract_range_provenance':'MiniBAR scripts/prepare_from_replays.py::unit_entry fallback 500; BAR armmex Lua has no extractrange field; this radius is a native approximation, not a BAR-verified extraction radius',
                              'authored_node_yield_value':TARGET_MEX_METAL_PER_SECOND/units['armmex']['extracts_metal'],
                              'native_formula':'extracts_metal * max(eligible discrete node yield_value); eligibility is distance <= extract_range; no continuous field authored',
                              'nominal_cluster_metal_per_second':3*TARGET_MEX_METAL_PER_SECOND,
                              'overlap_rule':'Each active extractor evaluates MAX, not SUM, across eligible nodes. Eligible neighboring nodes do not stack. Native incomes sum the outputs of separate extractors.',
                              'required_states':['active','enabled','powered','player-owned'],
                              'caveats':['Inactive, disabled, unpowered or neutral extractors do not contribute.',
                                         'No eligible node means zero extraction income.',
                                         'Nominal generated income precedes storage overflow and expenditure; stored balance is not generated income.',
                                         'Node yields are authored synthetic economic inputs, not native BAR metal density or altered unit statistics.'],
                              'construction_sites_independently_qualified':False,
                              'site_geometry_and_ordered_reservations_valid':True,
                              'ordered_first_node_reservations':reservation_checks,
                              'native_initial_construction_qualified':False,'builder_build_qualified':False,
                              'placement_rule':'Native discrete placement reserves the FIRST node within range, while income evaluates MAX eligible yield. The offline guard applies native 16-unit footprint snapping and FIRST-match reservation in spawn order, rejecting reuse even if later nodes are free. A passed guard does not prove native initial placement or Builder Build.',
                              'construction_qualification_gate':'Root must confirm native initial construction separately; later builder Build, site selection, access and ownership remain independent capability gates. The exported radius remains an approximation.',
                              'native_source_references':['MiniBAR src/world.rs::World::refresh_team_economies','MiniBAR src/map.rs::CompiledMap::metal_yield_at','MiniBAR src/placement.rs discrete_spot first-match reservation','MiniBAR scripts/prepare_from_replays.py::unit_entry extract_range fallback']},
                          'terrain':{'grid_order':'row-major; index=z*cols+x','height_grid':'sample vertices at 64 spacing',
                                     'passability_grid':'64-unit area cells from zero origin','height_contrast':160 if kind=='high-ground' else 320,
                                     'choke_width':256 if kind=='choke' else None,'bypass_width':512 if kind=='choke' else None,
                                     'twenty_unit_start_frontage':768,'twenty_unit_body_frontage':803,'choke_body_clear_width':221 if kind=='choke' else None,
                                     'class_maximum_slopes':movement_classes(catalog),
                                     'limitations':'synthetic local slope masks from pinned BAR MoveDef profiles after Lua preprocessing and engine conversion; not a captured Recoil terrain grid; unit max_slope unused; water, footprint and static constraints separate; route witnesses exclude dynamic units/structures'},
                          'deadline_derivation':{'longest_candidate_route_plus_formation_allowance':travel,'slowest_mobile_speed':45,
                                                 'transit_multiplier':1.5,'combat_allowance_seconds':30,'deadline':horizon},
                          'positive_training_label':False,'constructor_spawned':False,'actor_terrain_learning_claim':False})
    out.mkdir(parents=True)
    write(out/'inputs/catalog.json',catalog)
    additions=read(ADDITIONS_FIXTURE)
    provenance=additions['export_manifest']
    write(out/'inputs/added-unit-provenance.json',{'export_manifest':provenance,'existing_entries_preserved':list(read(OLD_CATALOG)['unit_catalog']),
          'existing_catalog_sha256':sha(OLD_CATALOG),'exporter_sha256':additions['exporter_sha256'],'added_source_fixture_sha256':sha(ADDITIONS_FIXTURE),
          'note':'Only armmex/armck/armsolar copied from export. Existing entries retained verbatim; re-exported armlab build options would change with new constructor selection and were discarded.'})
    for relative,value in pending+maps:
        write(out/relative,value)
    manifest={'schema_version':1,'task':'ACH-1049','status':'NEW exposed authored terrain fixtures; acceptance frozen before native runs',
              'added_definitions':list(ADDED),'existing_catalog_sha256':sha(OLD_CATALOG),'generator_sha256':sha(Path(__file__)),
              'added_source_fixture_sha256':sha(ADDITIONS_FIXTURE),
              'scale_helper_sha256':sha(ROOT/'tools/prepare-scale-battles.py'),'armed_support_helper_sha256':sha(ROOT/'tools/armed_support.py'),
              'movement_helper_sha256':sha(Path(movement_terrain.__file__)),
              'movement_profiles_sha256':sha(Path(movement_terrain.__file__).parent/'fixtures/bar-ground-movement-v1.json'),
              'catalog_provenance':'Authoritative BAR Lua + MiniBAR unit DB verified export; original 1046 entries unchanged; added constructor is catalog only',
              'acceptance_declared_before_execution':acceptance(),'cases':cases,
              'outputs':{p.relative_to(out).as_posix():sha(p) for p in sorted(out.rglob('*.json'))}}
    write(out/'manifest.json',manifest)
    return manifest


if __name__=='__main__':
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--out',type=Path,default=ROOT/'examples/bar-terrain-battles')
    result=build(parser.parse_args().out)
    print(f"Wrote {len(result['cases'])} terrain cells; no native simulation")
