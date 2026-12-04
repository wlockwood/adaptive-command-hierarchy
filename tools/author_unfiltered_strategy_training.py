"""Author a fresh preregistered 16-case Strategy training corpus."""
from copy import deepcopy
from pathlib import Path
import hashlib
import json
import subprocess
import sys

repo = Path('D:/code/BAR/adaptive-command-hierarchy')
runs = Path('E:/ach/runs')
root = runs/'hierarchical-multiregime-unfiltered-training-20261204'
sys.path.insert(0,str(repo))
from tools.prepare_squad_grounding_panel import map_geometry_sha256, retained_exposures
from tools.ach_multiwave_census import load_corpus

def sha(data): return hashlib.sha256(data).hexdigest()
def encode(obj): return (json.dumps(obj,sort_keys=True,separators=(',',':'),allow_nan=False)+'\n').encode()
def read(path): return json.loads(path.read_bytes())

ledger=repo/'models/hierarchical/active.grounding-panels.json'
ledger_bytes=ledger.read_bytes()
registry=json.loads(ledger_bytes)
retained={'exposed_geometry':set(),'exposed_seeds':set()}
geometries=set(retained['exposed_geometry'])
seeds=set(retained['exposed_seeds'])
for row in registry:
 geometries.update(row.get('geometries',[]))
 seeds.update(row.get('seeds',[]))
# Prior generated but unopened qualification assets remain reserved too.
prior_paths=list((runs/'hierarchical-multiregime-20261130').glob('inputs-v*/qualification.json'))
prior_paths += list((runs/'hierarchical-multiregime-20261130').glob('inputs-v*/development-training.json'))
prior_paths += list((runs/'hierarchical-multiregime-20261130').glob('energy-repair-inputs/manifest.json'))
prior_paths += [runs/'hierarchical-multiregime-v2-20261130/inputs/development-training.json', runs/'hierarchical-multiregime-v2-20261130/inputs/qualification.json', runs/'hierarchical-multiregime-v2-20261130/repair-inputs/manifest.json']
prior_paths += [runs/'hierarchical-multiregime-fresh-dev-20261201/inputs/development.json',runs/'hierarchical-multiregime-training-replacement-20261201/inputs/training.json']
prior_paths += [runs/'hierarchical-multiregime-corrected-panels-b-20261201/inputs/development.json', runs/'hierarchical-multiregime-corrected-panels-b-20261201/inputs/qualification.json', runs/'hierarchical-multiregime-early-training-b-20261201/inputs/training.json', runs/'hierarchical-multiregime-final-training-20261201/inputs/manifest.json']
for path in prior_paths:
 for row in read(path).get('cases',[]):
  geometries.add(row['map_geometry_sha256']);seeds.add(row['seed'])
prior_pins={str(path):sha(path.read_bytes()) for path in prior_paths}
sources=[runs/'hierarchical-phase4-20261127'/name for name in
 ('author-strategy-post-bootstrap.py','author-strategy-phase-local-balanced.py','author-strategy-phase-local-balanced-v2.py')]
makers=[]
for source in sources:
 text=source.read_text(encoding='utf8').split('assert shutil.disk_usage(DATA).free>=',1)[0]
 text=text.replace("retained=retained_exposures(DATA/'runs')","retained={'exposed_maps':set(),'exposed_geometry':set(),'exposed_seeds':set()}")
 context={'__name__':'regime_recipe'}
 exec(compile(text,str(source),'exec'),context)
 # Four regime families use different terrain and sight-line geometries. Shifts
 # alter the authored complete layout while retaining the audited site checks.
 context['layout_offsets']={key:tuple((x+350,z-180) for x,z in positions)
                            for key,positions in context['layout_offsets'].items()}
 makers.append(context)
# Validate all authored sites and geometry uniqueness before creating the panel.
preview_geometries=set(geometries)
for regime_index,regime in enumerate(('early_rush','greedy_eco','energy_crunch','delayed_heavy')):
 recipe_regime='two_front' if regime=='energy_crunch' else regime
 for variant in range(4):
  seed=20271204000000+regime_index*100+variant
  if seed in seeds: raise ValueError(f'exposed seed {seed}')
  _,world=makers[0]['craft'](recipe_regime,variant,seed)
  geometry=map_geometry_sha256(world)
  if geometry in preview_geometries: raise ValueError(f'exposed terrain geometry {regime} {variant}')
  preview_geometries.add(geometry)
root.mkdir(exist_ok=False)
old=runs/'hierarchical-multiwave-stage1b-20261130'
source_manifest=old/'inputs/manifest.json'
old_manifest=read(source_manifest)
base=read(source_manifest.parent/old_manifest['cases'][0]['scenario'])
identity=old_manifest['cases'][0]['identity_sha256']
binary=Path(read(old/'selected-build.json')['binary']).resolve(strict=True)
dest=root/'inputs'
dest.mkdir(exist_ok=False)
regimes=('early_rush','greedy_eco','energy_crunch','delayed_heavy')
splits=('training',)
records=[];previews={}
original_geometry_count=len(geometries)
for split_index,split in enumerate(splits):
 for regime_index,regime in enumerate(regimes):
  maker=makers[split_index]
  recipe_regime='two_front' if regime=='energy_crunch' else regime
  for variant in range(4):
   seed=20271204000000+split_index*10000+regime_index*100+variant
   if seed in seeds: raise ValueError(f'exposed seed {seed}')
   scenario,world=maker['craft'](recipe_regime,variant,seed)
   geometry=map_geometry_sha256(world)
   if geometry in geometries: raise ValueError(f'exposed terrain geometry {regime} {split} {variant}')
   geometries.add(geometry);seeds.add(seed)
   name=f'{split}-{regime}-{variant+1:02}'
   scenario.update(name=name,seed=seed,max_ticks=18000,schema_version=2,
                   investment_limit={'metal':8000,'energy':70000},
                   capture_capability_supply_records=8192,capture_replay=False,
                   observed_capability_delivery=True,catalog_path='catalog.json',map_path='map.json',
                   qualification_stage='C',temporal_scoring=deepcopy(base['temporal_scoring']))
   opponent=[step for step in scenario['plans'][1] if step['kind']=='produce']
   if regime=='early_rush':
    # Use the rush's existing mobile production graph, but remove artificial
    # waits from its first combat group. Production and travel remain physical.
    earliest=min(step.get('not_before_tick',0) for step in opponent)
    for step in opponent:step['not_before_tick']=step.get('not_before_tick',0)+max(0,3200-earliest)
   elif regime=='greedy_eco':
    # Opponent's pre-existing two additional extractors stay scheduled early;
    # its mobile graph waits until the late opening.
    earliest=min(step.get('not_before_tick',0) for step in opponent)
    for step in opponent:step['not_before_tick']=step.get('not_before_tick',0)+max(0,9000-earliest)
   elif regime=='energy_crunch':
    # Preserve the viable light bootstrap observed in the repair study,
    # move energy-heavy production into Wave 2, and delay initial enemy combat.
    for step in opponent:step['not_before_tick']=step.get('not_before_tick',0)+2000
   elif regime=='delayed_heavy':
    earliest=min(step.get('not_before_tick',0) for step in opponent)
    for step in opponent:step['not_before_tick']=step.get('not_before_tick',0)+max(0,7000-earliest)
   continuation=[]
   for side in range(2):
    lab=next(x for x in scenario['plans'][side] if x['definition']=='armlab')
    continuation.append([dict(kind='produce',definition='armck' if side==0 else 'armrock',
       position=deepcopy(lab['position']),facing=lab['facing'],producer_definition='armlab',
       not_before_tick=6000 if side==0 else 7000,deadline_ticks=6000,after=[])])
   if regime=='energy_crunch':
    lab=next(x for x in scenario['plans'][0] if x['definition']=='armlab')
    continuation[0].append(dict(kind='produce',definition='armwar',position=deepcopy(lab['position']),
        facing=lab['facing'],producer_definition='armlab',not_before_tick=6300,deadline_ticks=6000,after=[]))
   scenario['multiwave']=dict(strategy_demand_only=False,continuations=continuation,probes=[None,None],
       wave2_investment_limits=[dict(max_defenses=3,max_expansions=5,max_power_topups=3),None])
   for macro in scenario['macro_strategy_per_side']:
    if macro is not None:macro['max_records']=4096
   world.update(map_name=name,content_hash='authored-sha256:'+geometry)
   assert map_geometry_sha256(world)==geometry
   folder=dest/name;folder.mkdir()
   payload={'scenario':encode(scenario),'map':encode(world),'catalog':maker['catalog']}
   paths={kind:f'{name}/{kind}.json' for kind in payload}
   for kind,data in payload.items():(dest/paths[kind]).write_bytes(data)
   row={'case_id':name,'regime':regime,'family':'open','split':split,'seed':seed,
        'map_geometry_sha256':geometry,'identity_sha256':identity,**paths,
        **{kind+'_sha256':sha(data) for kind,data in payload.items()},
        'source_script':str(sources[split_index])}
   records.append(row)
   if split!='qualification':
    result=subprocess.run([str(binary),'--preview',str(dest/paths['scenario'])],capture_output=True,timeout=30)
    if result.returncode:raise ValueError(f'preview failed {name}: {result.stderr.decode(errors="replace")[:800]}')
    previews[name]=sha(result.stdout)
diagnostic={'schema':'ach-multiwave-corpus-v1','opening_schema':2,'max_ticks':18000,
            'diagnostic_only':True,'cases':[row for row in records if row['split']!='qualification']}
manifest=dest/'training.json';manifest.write_bytes(encode(diagnostic))
cases,pins=load_corpus(manifest);assert len(cases)==16
assert len(previews)==16
proof={'manifest_sha256':sha(manifest.read_bytes()),'registry_sha256':sha(ledger_bytes),'reserved_manifest_hashes':prior_pins,
       'source_scripts':{str(p):sha(p.read_bytes()) for p in sources},
       'recipe_sha256':sha(Path(__file__).read_bytes()),'preview_binary_sha256':sha(binary.read_bytes()),'preview_sha256':previews,
       'prior_exposed_and_reserved_geometries':original_geometry_count,'generated_geometries':16,'generated_seeds':16,'early_rush_first_production_tick':3200,
       'native_games':0,'sealed_previews':0,'sealed_games':0,
       'limitations':'Distinct hashes and seeds do not establish independent map families or prove transfer; cases are shifted variants of the repaired v2 regime recipe. Qualification scenario files were not opened.'}
(root/'receipt.json').write_bytes(encode(proof))
assert sha(ledger.read_bytes())==sha(ledger_bytes)
for path,h in prior_pins.items():assert sha(Path(path).read_bytes())==h
print('Prepared 16 unfiltered training cases; zero native games and zero sealed previews.')

