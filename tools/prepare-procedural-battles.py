"""Seeded faction encounters, sampled sizes and explicit resource-value budgets.

Creates a NEW portable bundle without running MiniBAR or reading held-out data.
"""
from __future__ import annotations
import argparse
from collections import Counter
import hashlib
import importlib.util
import json
import math
from pathlib import Path
import random
import sys

ROOT = Path(__file__).resolve().parents[1]
PREFIXES = {'armada':'arm','cortex':'cor','legion':'leg'}
MOVEMENT_PROFILE = Path(__file__).with_name('fixtures')/'bar-ground-movement-v1.json'
_movement_spec = importlib.util.spec_from_file_location('procedural_movement',Path(__file__).with_name('movement_terrain.py'))
movement = importlib.util.module_from_spec(_movement_spec)
_movement_spec.loader.exec_module(movement)


def read(path):
    return json.loads(Path(path).read_text(encoding='utf-8-sig'))


def raw(value):
    return (json.dumps(value, sort_keys=True, indent=2, allow_nan=False)+'\n').encode()


def digest(data):
    return hashlib.sha256(data).hexdigest()


def case_seed(seed, partition, index):
    return int.from_bytes(hashlib.sha256(f'ach-procedural-v1:{seed}:{partition}:{index}'.encode()).digest()[:8], 'little')


def sample_size(rng, minimum, maximum, index):
    if minimum < 1 or maximum < minimum:
        raise ValueError('invalid size bounds')
    bands=[]
    lower, upper = 1, 1
    while lower <= maximum:
        if max(lower,minimum) <= min(upper,maximum):
            bands.append((max(lower,minimum),min(upper,maximum)))
        lower=upper+1
        upper=4 if upper==1 else upper*4
    lo,hi=bands[index % len(bands)]
    return rng.randint(lo,hi)


def value(unit, energy_per_metal):
    return float(unit['metal_cost']) + float(unit['energy_cost'])/energy_per_metal


def validate_inputs(units, pools, energy_per_metal):
    if set(pools) != set(PREFIXES):
        raise ValueError('pools must declare armada, cortex and legion factions')
    for faction,pool in pools.items():
        if not pool['combat']:
            raise ValueError('empty faction combat pool')
        names=pool['combat']+pool.get('scouts',[])
        if len(set(names))!=len(names):
            raise ValueError('duplicate faction pool definition')
        for name in names+[pool['radar'],pool['asset'],pool['product']]:
            if not name.startswith(PREFIXES[faction]) or name not in units:
                raise ValueError(f'unknown or wrong-faction definition: {faction}/{name}')
            unit=units[name]
            for field in ('metal_cost','energy_cost'):
                if not math.isfinite(unit[field]) or unit[field]<0:
                    raise ValueError('invalid resource cost')
            if not math.isfinite(value(unit,energy_per_metal)) or value(unit,energy_per_metal)<=0:
                raise ValueError('unit resource value must be positive')
        for name in names:
            u=units[name]
            if not u.get('is_mobile') or u['simulation']['max_speed']<=0 or u.get('is_builder') or u.get('is_factory') or u.get('flight'):
                raise ValueError(f'ineligible mobile ground unit: {name}')


def budget_roster(units, names, count, target, rng, energy_per_metal, tolerance,scouts=()):
    costs=[value(units[n],energy_per_metal) for n in names]
    low, high=target*(1-tolerance),target*(1+tolerance)
    if count*min(costs)>high or count*max(costs)<low:
        return None
    biases=[rng.uniform(.15,1.5) for _ in names]
    roster=[];total=0;scout_names=set(scouts)
    for index in range(count):
        left=count-index-1
        combat_types=set(roster)-scout_names
        scout_count=sum(n in scout_names for n in roster)
        need_types=max(0,2-len(combat_types)) if count>=3 else 0
        allowed=[i for i,c in enumerate(costs) if total+c+left*min(costs)<=high and total+c+left*max(costs)>=low
            and (names[i] not in scout_names or scout_count<count//10)
            and (left+1>need_types or (names[i] not in scout_names and names[i] not in combat_types))]
        if not allowed:
            return None
        desired=max(min(costs),(target-total)/(left+1))
        weights=[biases[i]*math.exp(-abs(math.log(costs[i]/desired))/.8) for i in allowed]
        pick=rng.choices(allowed,weights=weights,k=1)[0]
        roster.append(names[pick]);total+=costs[pick]
    return roster if low<=total<=high and (count<3 or len(set(roster)-scout_names)>=2) else None


def sample_match(units,pools,rng,*,own_count,own_faction,enemy_faction,max_units,
                 regime,outnumbered,energy_per_metal,tolerance,min_units=1):
    own_names=pools[own_faction]['combat']
    own_scouts=pools[own_faction].get('scouts',[])
    enemy_names=pools[enemy_faction]['combat']+pools[enemy_faction].get('scouts',[])
    if own_count<1 or own_count>max_units or (outnumbered and own_count>=max_units):
        raise ValueError('no feasible count/budget match within requested bounds')
    target_ratio={'parity':1,'disadvantage':rng.uniform(1.25,2), 'advantage':rng.uniform(.5,.8)}.get(regime)
    if target_ratio is None:
        raise ValueError('unknown value regime')
    enemy_costs=[value(units[n],energy_per_metal) for n in enemy_names]
    for attempt in range(192):
        weights=[rng.uniform(.1,1.5) for _ in own_names]
        scout_count=rng.randint(0,own_count//10) if own_scouts else 0
        own=rng.choices(own_names,weights=weights,k=own_count-scout_count)
        if own_count>=3 and len(set(own))==1:
            own[-1]=rng.choice([n for n in own_names if n!=own[0]])
        own+=rng.choices(own_scouts,k=scout_count)
        rng.shuffle(own)
        own_value=sum(value(units[n],energy_per_metal) for n in own)
        target=own_value*target_ratio
        lo=max(min_units,math.ceil(target*(1-tolerance)/max(enemy_costs)))
        hi=min(max_units,math.floor(target*(1+tolerance)/min(enemy_costs)))
        if outnumbered:lo=max(lo,own_count+1)
        if lo>hi:continue
        count=max(lo,min(hi,round(math.exp(rng.uniform(math.log(lo),math.log(hi))))))
        enemy=budget_roster(units,enemy_names,count,target,rng,energy_per_metal,tolerance,pools[enemy_faction].get('scouts',[]))
        if enemy is not None:
            return {'own':own,'enemy':enemy,'own_value':own_value,
                    'enemy_value':sum(value(units[n],energy_per_metal) for n in enemy),
                    'target_enemy_own_ratio':target_ratio,'budget_attempts':attempt+1}
    raise ValueError('no feasible resource budget match after bounded attempts')


def validate_layout(spawns,units,map_size):
    for index,s in enumerate(spawns):
        r=units[s['definition']]['simulation']['radius'];p=s['position']
        if not all(r+16<=p[axis]<=map_size[axis]-r-16 for axis in ('x','z')):
            raise ValueError('spawn body outside map')
        for other in spawns[index+1:]:
            minimum=r+units[other['definition']]['simulation']['radius']+24
            if math.hypot(p['x']-other['position']['x'],p['z']-other['position']['z'])<minimum:
                raise ValueError('spawn body clearance violation')


def terrain_map(size,classes,kind,rng,opening,*,differential_terrain=False,shelf_center=None):
    step=128
    cols,rows=size['x']//step,size['z']//step
    mid=size['x']/2
    relief=rng.randint(80,240) if kind=='ridge' else rng.randint(260,400)
    gap=max(512,math.ceil(opening/step)*step)
    gap_center=size['z']*rng.uniform(.4,.6)
    wall=lambda x,z: abs(x-mid)<192 and abs(z-gap_center)>gap/2 and z<size['z']-1024
    # Direct callers retain the original opt-in fixture. Encounter callers
    # locate a narrower shelf inside their clear formation gap.
    def shelf(x,z):
        if not differential_terrain or kind not in ('ridge','choke'):return False
        if shelf_center is None:return mid-768<=x<=mid-384 and 256<=z<=640
        return abs(x-shelf_center['x'])<=128 and abs(z-shelf_center['z'])<=384
    heights=[]
    for z in range(rows+1):
        for x in range(cols+1):
            h=0
            if kind=='ridge':h=relief*max(0,min(1,(x*step-mid+512)/1024))
            elif kind=='choke':h=relief if wall(x*step,z*step) else 0
            if shelf(x*step,z*step):h=max(h,min(relief,160) if kind=='choke' else relief)
            heights.append(h)
    height_grid={'cols':cols+1,'rows':rows+1,'origin_x':0,'origin_z':0,'step_x':step,'step_z':step,'values':heights}
    result={'source_version':1,'map_name':f'ACH procedural {kind}','width':size['x'],'depth':size['z'],
        'heights':height_grid,
        'passability':movement.passability_from_height(height_grid,classes),
        'water_level':0,'static_blockers':[],'metal_nodes':[], 'continuous_metal':None,
        'geothermal_nodes':[],'wind_min':0,'wind_max':0,'tidal':0}
    result['content_hash']='authored-sha256:'+digest(raw(result))
    return result


def weapon_energy_allowance(spawns,units,horizon_ticks):
    """Conservative full-horizon shot allowance for the supported ground pool.

    Native launch energy is charged per burst shot, before projectile fanout.
    Each mount emits at most one such shot per native tick, including bursts.
    Use that ceiling rather than assuming ideal reload rounding. The qualified
    pool has no shield, stockpile, upkeep or metal-weapon costs. This is a
    deliberately generous finite isolated-combat bank, not economic income.
    """
    totals=[0.0,0.0]
    for spawn in spawns:
        for weapon in units[spawn['definition']]['simulation'].get('weapons',[]):
            cost=weapon.get('energy_cost',0)
            if not cost:continue
            totals[spawn['side']]+=(horizon_ticks+2)*cost
    return totals


def encounter(match,units,pools,factions,rng,index,seed,*,differential_terrain=False):
    rosters=[match['own'],match['enemy']]
    max_radius=max(units[n]['simulation']['radius'] for roster in rosters for n in roster)
    spacing=max(104,math.ceil((2*max_radius+40)/16)*16,rng.choice([112,144,176,192]))
    dims=[]
    for roster in rosters:
        columns=math.ceil(math.sqrt(len(roster)/2));rows=math.ceil(len(roster)/columns)
        dims.append(((columns-1)*spacing,(rows-1)*spacing,columns))
    gap=rng.randint(1024,1792)
    size={'x':math.ceil((dims[0][0]+dims[1][0]+gap+3200)/128)*128,
          'z':math.ceil((max(d[1] for d in dims)+2048)/128)*128}
    centers=[(1408+dims[0][0]/2,size['z']/2)]
    centers.append((centers[0][0]+dims[0][0]/2+gap+dims[1][0]/2,size['z']/2))
    spawns=[]
    for side,roster in enumerate(rosters):
        width,depth,columns=dims[side];cx,cz=centers[side]
        for i,name in enumerate(roster):
            spawns.append({'definition':name,'side':side,'name':f'mobile-{side}-{i}',
                'position':{'x':round(cx-width/2+(i%columns)*spacing,4),
                            'z':round(cz-depth/2+(i//columns)*spacing,4)}})
    raid=index%2==0
    owner=1 if raid else 0
    asset_x=centers[owner][0]+(dims[owner][0]/2+384)*(1 if owner else -1)
    asset={'x':round(asset_x/16)*16,'z':round(size['z']/32)*16}
    spawns.append({'definition':pools[factions[owner]]['asset'],'side':owner,'name':'protected-asset','position':asset})
    for side in (0,1):
        spawns.append({'definition':pools[factions[side]]['radar'],'side':side,'name':f'radar-{side}',
            'position':{'x':asset['x'],'z':asset['z']+(320 if side else -320)}})
    validate_layout(spawns,units,size)
    # The attacking side must obtain the named target through its physical radar.
    attacker=0 if raid else 1
    radar=next(s for s in spawns if s['name']==f'radar-{attacker}')
    if math.dist(tuple(radar['position'].values()),tuple(asset.values()))>units[radar['definition']].get('radar_radius',0):
        raise ValueError('named raid target lacks initial legal radar coverage')
    slowest=min(units[n]['simulation']['max_speed'] for roster in rosters for n in roster)
    distance=max(math.dist(tuple(s['position'].values()),tuple(asset.values())) for s in spawns if s['name'].startswith('mobile-'))
    horizon=math.ceil((1.8*distance/slowest+45)/10)*300
    energy_allowance=weapon_energy_allowance(spawns,units,horizon)
    energy_bank=max(100000,math.ceil(max(energy_allowance)/1000)*1000)
    bots=[];scout_assignments=[];attached_counts=[]
    for side in (0,1):
        scouts=[s for s in spawns if s['side']==side and s['definition'] in pools[factions[side]].get('scouts',[])]
        attached=len(rosters[side])-len(scouts);attached_counts.append(attached)
        scout_assignments.append([{'name':s['name'],'job':'reconnaissance','from':0,'until':horizon} for s in scouts])
        rally=asset if side==owner else {'x':round(centers[side][0]/16)*16,'z':round(centers[side][1]/16)*16}
        bots.append({'mission':'defend' if side==owner else 'raid','rally':rally,
            'region':{'center':{'x':size['x']/2,'z':size['z']/2},'radius':math.hypot(size['x'],size['z'])/2+64},
            'deadline':horizon,'expires':horizon+30,'cadences':{'execution':15},
            'combat_execution':'coordinated','platoon_policy':'coordinated' if side==0 else 'legacy',
            'initial_squad_size':rng.randint(1,min(attached,16)),
            'request_reinforcement':False,'product':pools[factions[side]]['product'],
            'destruction_evidence':'witnessed','station_recovery':'supported','surround_transit':'separated'})
        if scouts:bots[-1]['scouting']={'policy':'evasive','seed':seed}
    kind=rng.choice(['flat','ridge','choke'])
    # Keep every initial mobile body outside the authored central choke wall.
    # Terrain is placed at the map midpoint; use an opening wide enough for any
    # formation intersecting its band. It is still a tactical bottleneck later.
    opening=max(512,spacing*2)
    if kind=='choke' and any(abs(s['position']['x']-size['x']/2)<256 for s in spawns):
        kind='ridge'
    if kind!='flat':
        for bot in bots:
            if bot['platoon_policy']!='legacy':
                bot['terrain_navigation']='shortest'
    shelf_center=None
    if differential_terrain:
        bots[0]['terrain_positioning']='tactical_high_ground'
        if bots[0]['mission']=='raid':
            bots[0]['raid_plan_mask']='assault_only'
        if kind!='flat':
            left=centers[0][0]+dims[0][0]/2
            right=centers[1][0]-dims[1][0]/2
            center=(left+right)/2
            # Keep the shelf and its grid-cell edge margin clear of every
            # mobile body. Prefer either side of the absolute choke wall.
            low,high=left+max_radius+192,right-max_radius-192
            mid=size['x']/2
            if kind=='choke' and abs(center-mid)<320:
                candidates=[max(low,min(high,mid+offset)) for offset in (-384,384)]
                clear=[x for x in candidates if abs(x-mid)>=320]
                if clear:center=min(clear,key=lambda x:abs(x-center))
            shelf_center={'x':center,'z':size['z']/2}
    classes={'BOT'}|{units[n].get('movement_class') for roster in rosters for n in roster if units[n].get('movement_class')}
    terrain=terrain_map(size,classes,kind,rng,opening,differential_terrain=differential_terrain,shelf_center=shelf_center)
    scenario={'schema_version':1,'name':f'procedural-{seed}','seed':seed,'map_size':size,
        'max_ticks':horizon,'catalog_path':'../inputs/catalog.json','map_path':None,'spawns':spawns,
        'mission_targets':['protected-asset','protected-asset'],'bots':bots,'scout_assignments':scout_assignments,
        'starting_resources':{'metal':0,'energy':energy_bank},
        'base_storage':{'metal':1000,'energy':energy_bank},
        'sensors':[{'sight':0,'radar':0,'error':8}]*2}
    return scenario,terrain,{'terrain':kind,'differential_terrain':differential_terrain,'shelf_center':shelf_center,'spacing':spacing,'initial_squad_sizes':[b['initial_squad_size'] for b in bots],
        'initial_squad_counts':[math.ceil(n/b['initial_squad_size']) for n,b in zip(attached_counts,bots)],
        'reconnaissance_counts':[len(jobs) for jobs in scout_assignments],
        'weapon_energy_allowance':energy_allowance,'starting_energy_per_side':energy_bank}


def build(out,catalog_path,pools_path,*,seed=1061,cases=48,min_units=1,max_units=256,
          parity_fraction=.75,outnumbered_fraction=.25,energy_per_metal=60,tolerance=.15,differential_terrain=False):
    out=Path(out)
    if out.exists():raise ValueError('refusing to overwrite existing output')
    if type(differential_terrain)!=bool:raise ValueError('differential_terrain must be a boolean')
    if type(seed)!=int or not 0<=seed<2**64 or type(cases)!=int or not 4<=cases<=10000:
        raise ValueError('invalid generation seed/case count')
    if type(min_units)!=int or type(max_units)!=int or not 1<=min_units<=max_units<=512:
        raise ValueError('unit bounds must be within 1..512')
    if not math.isfinite(energy_per_metal) or energy_per_metal<=0 or not math.isfinite(tolerance) or not 0<tolerance<.3:
        raise ValueError('invalid valuation/tolerance')
    if any(not math.isfinite(v) or not 0<=v<=1 for v in (parity_fraction,outnumbered_fraction)):
        raise ValueError('invalid sampling probability')
    catalog=read(catalog_path); pool_doc=read(pools_path);units=catalog['unit_catalog'];pools=pool_doc['factions']
    validate_inputs(units,pools,energy_per_metal)
    files={'inputs/catalog.json':Path(catalog_path).read_bytes(),'inputs/faction-pools.json':Path(pools_path).read_bytes()}
    records=[]
    counts={'train':math.ceil(cases*.75),'development':cases-math.ceil(cases*.75)}
    for partition,count in counts.items():
        for i in range(count):
            generated_seed=case_seed(seed,partition,i);rng=random.Random(generated_seed)
            ours=sample_size(rng,min_units,max_units,i)
            factions=[rng.choice(sorted(pools)),rng.choice(sorted(pools))]
            regime='parity' if rng.random()<parity_fraction else rng.choice(['advantage','disadvantage'])
            outnumbered=rng.random()<outnumbered_fraction and ours<max_units
            match=sample_match(units,pools,rng,own_count=ours,own_faction=factions[0],enemy_faction=factions[1],
                max_units=max_units,regime=regime,outnumbered=outnumbered,energy_per_metal=energy_per_metal,tolerance=tolerance,min_units=min_units)
            scenario,terrain,geometry=encounter(match,units,pools,factions,rng,i,generated_seed,differential_terrain=differential_terrain)
            relative=f'{partition}/{i:04d}.json'; map_file=f'map-{partition}-{i:04d}.json'
            scenario['map_path']='../inputs/'+map_file
            files[relative]=raw(scenario);files['inputs/'+map_file]=raw(terrain)
            if sum(len(data) for data in files.values())>256*2**20:
                raise ValueError('generated bundle exceeds 256 MiB; use smaller independent batches')
            totals=[]
            for roster in [match['own'],match['enemy']]:
                totals.append({'units':len(roster),'metal':sum(units[n]['metal_cost'] for n in roster),
                    'energy':sum(units[n]['energy_cost'] for n in roster),'value':sum(value(units[n],energy_per_metal) for n in roster),
                    'definitions':dict(sorted(Counter(roster).items()))})
            records.append({'file':relative,'map_file':map_file,'partition':partition,'generation_seed':generated_seed,
                'factions':factions,'mobile_counts':[len(match['own']),len(match['enemy'])],'mobile_forces':totals,
                'regime':regime,'outnumbered_required':outnumbered,'numerically_outnumbered':len(match['enemy'])>len(match['own']),
                'target_enemy_own_ratio':match['target_enemy_own_ratio'],'enemy_own_value_ratio':match['enemy_value']/match['own_value'],
                'budget_attempts':match['budget_attempts'],'positive_teaching_label':False,**geometry,
                'fixed_assets_separate_from_mobile_budget':[{**{k:s[k] for k in ('side','definition','name')},
                    'metal':units[s['definition']]['metal_cost'],'energy':units[s['definition']]['energy_cost'],
                    'value':value(units[s['definition']],energy_per_metal)} for s in scenario['spawns'] if not s['name'].startswith('mobile-')]})
    manifest={'schema_version':1,'generator_version':'ach-procedural-ground-v3-slope',
        'generator_sha256':digest(Path(__file__).read_bytes()),'python_version':sys.version.split()[0],
        'settings':{'seed':seed,'cases':cases,'min_units':min_units,'max_units':max_units,'parity_fraction':parity_fraction,
            'outnumbered_fraction':outnumbered_fraction,'energy_per_metal':energy_per_metal,'tolerance':tolerance,
            'differential_terrain':differential_terrain},
        'source_sha256':{'catalog':digest(Path(catalog_path).read_bytes()),'pools':digest(Path(pools_path).read_bytes()),
            'movement_helper':digest(Path(movement.__file__).read_bytes()),'movement_profiles':digest(MOVEMENT_PROFILE.read_bytes())},
        'valuation':'mobile force metal + energy / energy_per_metal; fixed economic/sensor assets listed separately',
        'scope':'exposed sampled train/development optimization data; no E3 opened; not positive teaching labels',
        'roster_rules':'At least two combat definitions for each force of three or more; scouts at most floor(count/10); singleton/pair forces are combat only.',
        'scout_jobs':'Every selected scout receives an explicit evasive reconnaissance job, not a raid/chaff assignment.',
        'sensor_assumption':'Both sides have a physical radar 320 units from the protected asset, including a forward attacker radar. Its cost is recorded separately; sensing is not omniscient.',
        'terrain_mobility':'All fresh masks use corner gradients and pinned BAR movement-class slope limits. Flat tops remain locally passable; steep edges can prevent access. Opt-in shelves use tactical_high_ground, including current identified enemy route access. Flat is unchanged.',
        'limitations':['Ground subset only; source-backed pools are extensible, not all faction units.',
            'Binary cell-slope approximation; no Recoil terrain-resampling, continuous slope-speed, water-rule or footprint parity claim. Body clearance is checked separately.',
            'Existing v2 learned count slots saturate at16 units/8 squads; unchanged.',
            'The trainer selects its reward profile; this generator specifies encounter budgets only.',
            'Explicit storage and a finite captured-weapon energy allowance fund isolated combat; no economic income or construction learning.',
            'initial_squad_size changes initial grouping only; squad controllers remain heuristic.',
            'Construction and armed-refuge withdrawal are separate missing generators.'],
        'cases':records,'outputs':{name:digest(data) for name,data in sorted(files.items())}}
    out.mkdir(parents=True)
    for name,data in files.items():
        path=out/name;path.parent.mkdir(parents=True,exist_ok=True);path.write_bytes(data)
    (out/'manifest.json').write_bytes(raw(manifest))
    return manifest


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--catalog',type=Path,required=True)
    parser.add_argument('--pools',type=Path,default=ROOT/'tools/fixtures/faction-pools-v1.json')
    parser.add_argument('--out',type=Path,required=True)
    parser.add_argument('--config',type=Path,help='sampling settings JSON; explicit CLI options override it')
    parser.add_argument('--differential-terrain',action=argparse.BooleanOptionalAction,default=None,
        help='add elevated shelves with class-specific slope access and tactical high-ground positioning (default off)')
    for name,default,kind in [('seed',1061,int),('cases',48,int),('min-units',1,int),('max-units',256,int),
            ('parity-fraction',.75,float),('outnumbered-fraction',.25,float),('energy-per-metal',60,float),('tolerance',.15,float)]:
        parser.add_argument('--'+name,type=kind,default=None)
    args=vars(parser.parse_args());args['catalog_path']=args.pop('catalog');args['pools_path']=args.pop('pools')
    try:
        config_path=args.pop('config')
        settings=read(config_path) if config_path else {}
        allowed={'seed','cases','min_units','max_units','parity_fraction','outnumbered_fraction','energy_per_metal','tolerance','differential_terrain'}
        if not isinstance(settings,dict) or set(settings)-allowed:
            raise ValueError('unknown sampling configuration fields')
        args={**settings,**{name:v for name,v in args.items() if v is not None}}
        manifest=build(**args)
        print(json.dumps({'output':str(args['out']),'cases':len(manifest['cases']),
            'own_count_range':[min(c['mobile_counts'][0] for c in manifest['cases']),max(c['mobile_counts'][0] for c in manifest['cases'])]},indent=2))
    except (ValueError,OSError,KeyError) as error:parser.exit(1,f'prepare-procedural-battles: {error}\n')


if __name__=='__main__':main()
