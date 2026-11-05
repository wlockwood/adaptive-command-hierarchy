"""Create fresh source-backed terrain routing fixtures without running native code.

Eight default constructions cover four families and two topology ancestry splits.
No generated case is a teaching label or a claim of navigation/combat success.
"""
from __future__ import annotations
import argparse
from collections import Counter
import importlib.util
import math
from pathlib import Path
import random
import sys

ROOT=Path(__file__).resolve().parents[1]
CATALOG=ROOT/'runs/ach-1059/export-qualified/catalog.json'
POOLS=ROOT/'tools/fixtures/faction-pools-v1.json'
PROFILES=ROOT/'tools/fixtures/bar-ground-movement-v1.json'
FAMILIES=('threatened_choke','own_structure','rough_approach','flat_control')
_spec=importlib.util.spec_from_file_location('routing_procedural',ROOT/'tools/prepare-procedural-battles.py')
base=importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(base)


def topology(size,classes,family,partition,rng,barrier_x,center_z):
    """Different graph ancestry: single separator vs two staggered separators.

    Heights are authored; movement class limits come only from the pinned helper.
    The published waypoints describe construction intent, not a verified route.
    """
    step=128; cols=size['x']//step; rows=size['z']//step
    development=partition=='development'
    barriers=[(barrier_x,center_z)]
    if development:barriers=[(barrier_x-256,center_z-256),(barrier_x+256,center_z+256)]
    bypass_z=512 if development else size['z']-512
    relief=110 if family=='rough_approach' else rng.choice([512,640,768])
    def height(x,z):
        if family in ('own_structure','flat_control'):return 0
        for bx,gap_z in barriers:
            in_wall=abs(x-bx)<=128
            in_bypass=z<768 if development else z>size['z']-768
            in_choke=abs(z-gap_z)<=256
            if in_wall and not in_bypass and (family=='rough_approach' or not in_choke):return relief
        return 0
    heights={'cols':cols+1,'rows':rows+1,'origin_x':0,'origin_z':0,'step_x':step,'step_z':step,
             'values':[height(x*step,z*step) for z in range(rows+1) for x in range(cols+1)]}
    terrain={'source_version':1,'map_name':f'ACH routing {partition} {family}',
        'width':size['x'],'depth':size['z'],'heights':heights,
        'passability':base.movement.passability_from_height(heights,classes),
        'water_level':0,'static_blockers':[],'metal_nodes':[],'continuous_metal':None,
        'geothermal_nodes':[],'wind_min':0,'wind_max':0,'tidal':0}
    terrain['content_hash']='authored-sha256:'+base.digest(base.raw(terrain))
    return terrain,{'separators':[{'x':x,'opening_z':z} for x,z in barriers] if family not in ('flat_control','own_structure') else [],
        'bypass_waypoints':[{'x':barriers[0][0]-384,'z':bypass_z},{'x':barriers[-1][0]+384,'z':bypass_z}]
            if family not in ('flat_control','own_structure') else [],
        'cell_step':step,'relief':relief if family not in ('flat_control','own_structure') else 0}


def construct(units,pools,seed,partition,index,family,count,navigation):
    rng=random.Random(seed)
    factions=[rng.choice(sorted(pools)),rng.choice(sorted(pools))]
    intervention=None
    if family=='rough_approach':
        factions[0]='legion'
        intervention='Legion selected intentionally to include source-pool legsrail/TBOT3; class-admission diagnostic, not sampled faction evidence.'
    rosters=[rng.choices(pools[f]['combat'],k=count) for f in factions]
    if family=='rough_approach':
        if 'legsrail' not in pools['legion']['combat'] or units['legsrail'].get('movement_class','').upper()!='TBOT3':
            raise ValueError('rough diagnostic requires the source-pool Legion TBOT3 definition')
        rosters[0][0]='legsrail'
    radius=max(units[n]['simulation']['radius'] for roster in rosters for n in roster)
    spacing=max(128,math.ceil((2*radius+40)/16)*16)
    columns=math.ceil(math.sqrt(count)); rows=math.ceil(count/columns)
    width=(columns-1)*spacing; depth=(rows-1)*spacing
    # All deployment bands have at least 512 physical units to the cliff cells.
    barrier_x=math.ceil((width+2048)/128)*128
    size={'x':math.ceil((barrier_x+width+3072)/128)*128,
          'z':math.ceil((2*depth+4096)/128)*128}
    center_z=math.floor(size['z']/256)*128
    asset={'x':barrier_x+1536,'z':center_z}
    spawns=[]
    for side,roster in enumerate(rosters):
        for i,name in enumerate(roster):
            # Defenders begin east of the choke, rather than starting on the goal.
            x=(768+(i%columns)*spacing) if side==0 else barrier_x+768+(i%columns)*spacing
            z=center_z-depth/2+(i//columns)*spacing
            # Keep rear defender columns away from the named asset body.
            if side==1:z=center_z+640+(i//columns)*spacing
            if family=='threatened_choke' and side==1 and i==0:
                x=barrier_x+(640 if partition=='development' else 320)
                z=center_z+(256 if partition=='development' else 0)
            spawns.append({'definition':name,'side':side,'name':f'mobile-{side}-{i}',
                           'position':{'x':x,'z':z}})
    spawns.append({'definition':pools[factions[1]]['asset'],'side':1,'name':'protected-asset','position':asset})
    for side in (0,1):
        spawns.append({'definition':pools[factions[side]]['radar'],'side':side,'name':f'radar-{side}',
                       'position':{'x':asset['x'],'z':center_z+(-320 if side==0 else 320)}})
    if family=='threatened_choke':
        # Physical friendly sight on the east side legally identifies the front
        # defender. Enemy definitions are never supplied to actor configuration.
        spawns.append({'definition':pools[factions[0]]['radar'],'side':0,'name':'choke-observer-0',
            'position':{'x':barrier_x+(960 if partition=='development' else 640),
                        'z':center_z+(-64 if partition=='development' else -320)}})
    obstruction_names=[]
    if family=='own_structure':
        # One body in train; two staggered bodies in development, all friendly.
        positions=[(barrier_x,center_z)] if partition=='train' else [(barrier_x-192,center_z-96),(barrier_x+192,center_z+96)]
        for i,(x,z) in enumerate(positions):
            name=f'own-obstruction-{i}'; obstruction_names.append(name)
            spawns.append({'definition':pools[factions[0]]['asset'],'side':0,'name':name,'position':{'x':x,'z':z}})
    base.validate_layout(spawns,units,size)
    radar=next(s for s in spawns if s['name']=='radar-0')
    if math.dist(list(radar['position'].values()),list(asset.values()))>units[radar['definition']]['radar_radius']:
        raise ValueError('attacking physical radar cannot disclose named target')
    classes={'BOT','TANK3','TBOT3'}|{units[n]['movement_class'] for r in rosters for n in r}
    terrain,geometry=topology(size,classes,family,partition,rng,barrier_x,center_z)
    slowest=min(units[n]['simulation']['max_speed'] for r in rosters for n in r)
    # Full map-perimeter travel plus 120 seconds of fighting, bounded finite bank.
    horizon=math.ceil(((2*(size['x']+size['z'])/slowest)+120)*30/300)*300
    allowance=base.weapon_energy_allowance(spawns,units,horizon)
    bank=max(100000,math.ceil(max(allowance)/1000)*1000)
    bots=[]
    for side in (0,1):
        bot={'mission':'raid' if side==0 else 'defend','rally':asset,
             'region':{'center':{'x':size['x']/2,'z':size['z']/2},'radius':math.hypot(size['x'],size['z'])/2+64},
             'deadline':horizon,'expires':horizon+30,'cadences':{'execution':15},
             'combat_execution':'coordinated','platoon_policy':'coordinated',
             'initial_squad_size':min(count,8),'request_reinforcement':False,
             'product':pools[factions[side]]['product'],'destruction_evidence':'witnessed',
             'station_recovery':'supported','surround_transit':'separated'}
        if side==0 and navigation!='off':bot['terrain_navigation']=navigation
        bots.append(bot)
    scenario={'schema_version':1,'name':f'terrain-routing-{partition}-{family}-{seed}','seed':seed,
              'map_size':size,'max_ticks':horizon,'catalog_path':'../inputs/catalog.json','map_path':None,
              'spawns':spawns,'mission_targets':['protected-asset']*2,'bots':bots,'scout_assignments':[[],[]],
              'starting_resources':{'metal':0,'energy':bank},'base_storage':{'metal':1000,'energy':bank},
              'sensors':[{'sight':0,'radar':0,'error':8} for _ in (0,1)]}
    geometry['own_obstruction_names']=obstruction_names
    geometry['threat_deployment']=[{'name':s['name'],'position':s['position'],
        'max_source_weapon_range':max((w.get('range',0) for w in units[s['definition']]['simulation'].get('weapons',[])),default=0)}
        for s in spawns if s['name'].startswith('mobile-1-')] if family=='threatened_choke' else []
    return scenario,terrain,{'factions':factions,'mobile_counts':[count,count],
        'mobile_definitions':[dict(sorted(Counter(r).items())) for r in rosters],
        'mobile_values':[sum(base.value(units[n],60) for n in r) for r in rosters],
        'weapon_energy_allowance':allowance,'starting_energy_per_side':bank,
        'geometry':geometry,'intervention':intervention,
        'evidence_kind':'class-admission diagnostic' if family=='rough_approach' else 'contested encounter construction',
        'fixed_assets_separate_from_mobile_budget':[{k:s[k] for k in ('name','definition','side','position')} for s in spawns if not s['name'].startswith('mobile-')]}


def build(out,catalog_path=CATALOG,pools_path=POOLS,*,seed=1082,cases=8,min_units=1,max_units=32,families=FAMILIES,navigation='off'):
    out=Path(out)
    if out.exists():raise ValueError('refusing to overwrite existing output')
    if type(seed)!=int or not 0<=seed<2**64:raise ValueError('seed must be an unsigned 64-bit integer')
    if type(cases)!=int or not 2<=cases<=512:raise ValueError('cases must be within 2..512')
    if type(min_units)!=int or type(max_units)!=int or not 1<=min_units<=max_units<=512:raise ValueError('unit bounds must be within 1..512')
    if not isinstance(families,(list,tuple)) or not families or len(set(families))!=len(families) or set(families)-set(FAMILIES):raise ValueError('unknown or duplicate families')
    if navigation not in ('off','safer'):raise ValueError('navigation must be off or safer')
    units=base.read(catalog_path)['unit_catalog']; pools=base.read(pools_path)['factions']
    base.validate_inputs(units,pools,60)
    files={'inputs/catalog.json':Path(catalog_path).read_bytes(),'inputs/faction-pools.json':Path(pools_path).read_bytes(),
           'inputs/movement-profiles.json':PROFILES.read_bytes()}
    records=[]; train_count=math.ceil(cases/2)
    for ordinal in range(cases):
        partition='train' if ordinal<train_count else 'development'
        index=ordinal if partition=='train' else ordinal-train_count
        family=families[index%len(families)]
        generated_seed=base.case_seed(seed,'terrain-routing-v2:'+partition,index)
        # Family and size cycles must be independent: index%4 for both
        # otherwise makes every choke tiny and every flat control large.
        size_band_index=index//len(families)
        count=base.sample_size(random.Random(generated_seed),min_units,max_units,size_band_index)
        scenario,terrain,details=construct(units,pools,generated_seed,partition,index,family,count,navigation)
        relative=f'{partition}/{index:04d}-{family}.json'; map_file=f'map-{partition}-{index:04d}.json'
        scenario['map_path']='../inputs/'+map_file
        files[relative]=base.raw(scenario);files['inputs/'+map_file]=base.raw(terrain)
        if sum(len(v) for v in files.values())>256*2**20:raise ValueError('bundle exceeds 256 MiB; use smaller batches')
        records.append({'file':relative,'map_file':map_file,'partition':partition,'family':family,
            'topology_ancestry':f'{partition}-'+('single-separator-v1' if partition=='train' else 'staggered-double-separator-v1'),
            'generation_seed':generated_seed,'size_band_index':size_band_index,'positive_teaching_label':False,**details})
    manifest={'schema_version':1,'generator_version':'ach-terrain-routing-v2-size-cross','generator_sha256':base.digest(Path(__file__).read_bytes()),
        'python_version':sys.version.split()[0],
        'settings':{'seed':seed,'cases':cases,'min_units':min_units,'max_units':max_units,'families':list(families),'navigation':navigation},
        'source_sha256':{'catalog':base.digest(Path(catalog_path).read_bytes()),'pools':base.digest(Path(pools_path).read_bytes()),
            'profiles':base.digest(PROFILES.read_bytes()),'movement_helper':base.digest(Path(base.movement.__file__).read_bytes()),
            'procedural_helper':base.digest(Path(base.__file__).read_bytes())},
        'acceptance':{'declared_before_native_runs':True,'status':'construction only; native qualification pending',
            'raid_success':'named protected-asset destroyed with witnessed evidence before deadline; surviving attackers or intermediate arrival are insufficient',
            'defend_success':'named protected-asset survives until deadline; report attack progress separately; never classify both sides sitting still as joint success',
            'comparison':['same case and source hashes with side0 off versus safer','real named goal result','resource-value losses','completion tick',
                'issued/rejected actions','candidate selected/reached/blocker facts','route geometry work and native wall time'],
            'flat_control':'off and omitted navigation must retain exact default final hash; safer differences reported separately',
            'failure_policy':'retain every failed/timeout/regressed case and full result; no automatic positive teaching labels or promotion'},
        'sensor_contract':'Physical source-backed forward radar discloses named asset. Threatened choke also has a physical friendly radar within source sight distance of the front defender on the same lowland side. Global sensor grant is zero; identification/range requires actual runtime LOS/contact evidence. Manifest threat deployment is analysis metadata and is never injected into bots.',
        'scope':'Fresh exposed train/development construction; no held-out E3, native runs, training, or historical fixture changes.',
        'limitations':['Authored map with pinned binary corner-slope approximation, not native BAR terrain parity.',
            'Equal mobile counts are sampled; source resource values are recorded, not balanced. Fixed source-backed assets are separate.',
            'Threatened choke/bypass is deployment intent; runtime contact identity, fire coverage, route body clearance, goal feasibility and safer benefit still require native qualification.',
            'Flat controls have trivial graph topology in both splits; ancestry separation applies to non-flat separator and obstruction constructions.',
            'Legion rough case intentionally includes TBOT3 and is diagnostic rather than faction-general teaching evidence.',
            'Finite horizon/storage funds captured weapon costs; no economic income, construction learning, elevation-fire or continuous slope-speed claim.'],
        'cases':records,'outputs':{k:base.digest(v) for k,v in sorted(files.items())}}
    out.mkdir(parents=True)
    for name,data in files.items():
        path=out/name;path.parent.mkdir(parents=True,exist_ok=True);path.write_bytes(data)
    (out/'manifest.json').write_bytes(base.raw(manifest))
    return manifest


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--out',type=Path,required=True)
    parser.add_argument('--catalog',type=Path,default=CATALOG)
    parser.add_argument('--pools',type=Path,default=POOLS)
    parser.add_argument('--config',type=Path)
    parser.add_argument('--navigation',choices=('off','safer'))
    parser.add_argument('--families',nargs='+',choices=FAMILIES)
    for name in ('seed','cases','min-units','max-units'):parser.add_argument('--'+name,type=int)
    args=vars(parser.parse_args())
    try:
        config=args.pop('config'); settings=base.read(config) if config else {}
        if not isinstance(settings,dict) or set(settings)-{'seed','cases','min_units','max_units','families','navigation'}:raise ValueError('unknown config fields')
        args['catalog_path']=args.pop('catalog');args['pools_path']=args.pop('pools')
        args={**settings,**{k:v for k,v in args.items() if v is not None}}
        result=build(**args)
        print(base.raw({'output':str(args['out']),'cases':len(result['cases']),'qualification':'construction only'}).decode(),end='')
    except (ValueError,OSError,KeyError) as error:parser.exit(1,f'prepare-terrain-routing: {error}\n')


if __name__=='__main__':main()
