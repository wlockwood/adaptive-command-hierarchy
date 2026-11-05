#!/usr/bin/env python3
"""Create matched commander-start expansion cases, without reading outcomes."""
import argparse
import copy
import hashlib
import json
from pathlib import Path
from movement_terrain import passability_from_height, load_profiles

ROOT=Path(__file__).resolve().parents[1]
OUT=ROOT/'examples/bar-opening/expansion'
def encoded(value):
    return (json.dumps(value,indent=2,sort_keys=True,allow_nan=False)+'\n').encode('utf-8')
def read(path):
    return json.loads(path.read_text(encoding='utf-8-sig'))
def build():
    scenario=read(ROOT/'examples/bar-opening/scenarios/opening-adaptive-variable-wind.json')
    template=read(ROOT/'examples/bar-opening/wind-inputs/flat-map.json')
    catalog=read(ROOT/'examples/bar-opening/wind-inputs/catalog.json')
    classes=sorted({d['movement_class'] for d in catalog['unit_catalog'].values() if d['is_mobile']})
    profiles=load_profiles()
    # BAR movedefs.lua COMMANDERBOT (110-117) and BOT3 (303-309) both
    # use SLOPE.DIFFICULT=54 and the same BOT setMaxSlope transform (546-554).
    # This alias concerns dry slope eligibility only, not water/crushing rules.
    profiles['COMMANDERBOT']=copy.deepcopy(profiles['BOT3'])
    profiles['COMMANDERBOT']['movement_class']='COMMANDERBOT'
    result={'maps':{},'scenarios':[],'contract':{'normal_commander_starts':True,'supplied_army':False,'unchanged_starting_resources':True,'masks':'source pinned local slope profiles; not absolute elevation','purpose':'integration and economic pressure qualification; no learned champion claim'}}
    for layout in ['open','ridge']:
        world=copy.deepcopy(template);world['map_name']='ACH contestable expansion '+layout
        world['wind_min']=0;world['wind_max']=20 if layout=='open' else 0
        if layout=='ridge':
            world['heights']['values']=[10.+(256. if 1984<=x<=2112 and abs(z-2048)>320 else 0.)
                +(96. if 1536<=x<=1792 and 1216<=z<=1472 else 0.)
                for z in range(0,4097,64) for x in range(0,4097,64)]
        world['passability']=passability_from_height(world['heights'],classes,profiles)
        # Original nodes retain identities for the matched scripted baseline.
        for x,z,value in [(1152,768,2000),(768,1152,2000),(2944,3328,2000),(3328,2944,2000),(1792,1920,2500),(2304,2176,2500),(2048,2048,3000)]:
            world['metal_nodes'].append({'x':x,'y':10.,'z':z,'yield_value':value})
        world['content_hash']='synthetic:ach-protected-expansion:'+hashlib.sha256(encoded(world)).hexdigest()
        result['maps'][layout]=world
        for arm in ['baseline','rolling','protected']:
            config=copy.deepcopy(scenario);config['name']='ACH protected expansion '+layout+' '+arm
            config['catalog_path']='../wind-inputs/catalog.json';config['map_path']=layout+'-map.json'
            config['adaptive_energy']['wind_contract_path']='../wind-inputs/wind-contract.json'
            config['capture_replay']=(layout=='open') or arm=='protected'
            if arm!='baseline':
                config['builder_scheduling']={'record_diagnostics':True,'local_unidentified_bound':True,'trip_budget':{'max_one_way_seconds':15,'min_reclaim_metal_per_second':0.5,'min_reclaim_energy_per_second':2}}
                config['adaptive_economy']={'interval_ticks':90,'max_expansions':6,'max_defenses':3,'max_power_topups':4,'max_one_way_seconds':45,'min_productive_seconds':35,'target_metal_income':12,'energy_buffer_seconds':15,'temporary_priority':True,
                    'safety':{'home_radius':700,'escort_radius':320,'min_escort_value':70,'lost_site_cooldown_ticks':900,'require_forward_escort':arm=='protected'}}
            result['scenarios'].append({'layout':layout,'arm':arm,'config':config})
    return result
def main():
    parser=argparse.ArgumentParser(description=__doc__);parser.add_argument('--out',type=Path,default=OUT);parser.add_argument('--check',action='store_true');args=parser.parse_args()
    bundle=build();files={layout+'-map.json':encoded(m) for layout,m in bundle['maps'].items()}
    files.update({s['layout']+'-'+s['arm']+'.json':encoded(s['config']) for s in bundle['scenarios']})
    files['contract.json']=encoded(bundle['contract'])
    if args.check:
        stale=[p for p,b in files.items() if not(args.out/p).exists()or(args.out/p).read_bytes()!=b]
        print('up to date' if not stale else 'stale: '+', '.join(stale));return int(bool(stale))
    args.out.mkdir(parents=True,exist_ok=True)
    for p,b in files.items():(args.out/p).write_bytes(b)
    print('Wrote six matched expansion cases; no simulation or outcomes read.');return 0
if __name__=='__main__':raise SystemExit(main())
