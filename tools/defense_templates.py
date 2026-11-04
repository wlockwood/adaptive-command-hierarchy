"""Bounded completed-defense experiments. Standard library only; no hidden native calls.

Synthetic maps test mechanics, not BAR transfer. Build work is a separate budget,
never silently converted into metal. Scores charge the complete installed cost.
"""
from __future__ import annotations

import copy
import hashlib
import itertools
import json
import math
from pathlib import Path
import subprocess
import time

from movement_terrain import passability_from_height

ROOT = Path(__file__).resolve().parent.parent
REQUIRED_UNITS = ('armmex', 'armllt', 'armbeamer', 'armhlt', 'armdrag', 'armpw')


def canonical_bytes(value):
    return (json.dumps(value, indent=2, sort_keys=True, allow_nan=False) + '\n').encode('utf-8')


def sha256(path):
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


def fnv1a64(data):
    value = 0xcbf29ce484222325
    for byte in data:
        value = ((value ^ byte) * 0x100000001b3) & 0xffffffffffffffff
    return f'fnv1a64:{value:016x}'


def write_json(path, value):
    path = Path(path)
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open('xb') as stream:
        stream.write(canonical_bytes(value))


def validate_catalog(catalog):
    units = catalog.get('unit_catalog', {})
    missing = sorted(set(REQUIRED_UNITS) - units.keys())
    if missing:
        raise ValueError(f'missing required native unit definitions: {missing}')
    for name in REQUIRED_UNITS:
        for key in ('metal_cost', 'energy_cost', 'build_time'):
            value = units[name].get(key)
            if not isinstance(value, (float, int)) or not math.isfinite(value) or value < 0:
                raise ValueError(f'{name}.{key} must be a finite nonnegative number')
        if len(units[name].get('footprint', [])) != 2:
            raise ValueError(f'{name} must declare its native footprint')
    if units['armmex'].get('extracts_metal', 0) <= 0:
        raise ValueError('extractor must have positive native extracts_metal')
    return catalog


def validate_real_map(data):
    """Refuse approximate replay terrain or unspecified movement information."""
    provenance = data.get('provenance', {})
    identity=provenance.get('identity') or {}
    identity_keys=('map_name','map_checksum','game_name','game_version','mod_checksum','engine_version','exporter_revision')
    if (provenance.get('format')!='visigoth.native_map' or provenance.get('format_version',0)<1
            or not all(identity.get(key) for key in identity_keys)
            or not provenance.get('movement_schema') or provenance.get('extraction_scale',0)<=0):
        raise ValueError('real maps require complete native acquisition identity and movement metadata')
    heights = data.get('heights')
    layers = data.get('passability')
    if not heights or not layers or not data.get('metal_nodes'):
        raise ValueError('real maps require complete height, movement masks and metal nodes')
    if len(heights.get('values', [])) != heights.get('cols', 0) * heights.get('rows', 0):
        raise ValueError('incomplete real-map height grid')
    for layer in layers:
        if not layer.get('movement_class') or len(layer.get('passable', [])) != layer.get('cols', 0)*layer.get('rows', 0):
            raise ValueError('incomplete real-map movement mask')
    if provenance.get('extractor_radius', 0) <= 0:
        raise ValueError('real maps require native extractor radius')
    return data


def controlled_fixtures(catalog):
    validate_catalog(catalog)
    extraction = catalog['unit_catalog']['armmex']['extracts_metal']
    clusters = {
        'poor-single': ([(1376, 768)], [1.0]),
        'rich-pair': ([(1376, 656), (1376, 880)], [8.6, 8.6]),
        'variable-triangle': ([(1376, 592), (1376, 944), (1600, 768)], [1.0, 4.2, 8.6]),
        'irregular-five': ([(1376, 512), (1568, 672), (1376, 864), (1664, 1056), (1824, 832)],
                           [1.0, 8.6, 2.3, 4.2, 6.1]),
    }
    maps, cases = {}, []
    for family, split in [('flat', 'train'), ('choke', 'train'), ('hill', 'development'),
                          ('depression', 'holdout'), ('cliff', 'holdout')]:
        values = []
        for z in range(25):
            for x in range(33):
                px, pz = x*64, z*64
                # Broad shallow slopes: mask derives from pinned movement-class maxslope.
                height = 10.0
                if family in ('hill', 'depression'):
                    bump = max(0, 1 - math.hypot((px-1376)/768, (pz-768)/1024)) * 100
                    height += bump if family == 'hill' else -bump
                elif family == 'cliff' and px >= 1088:
                    height += 600
                elif family == 'choke' and px == 1088 and not 704 <= pz <= 832:
                    height += 600
                values.append(height)
        # Keep depression above water to isolate height and slope from water rules.
        if family == 'depression':
            values = [v+110 for v in values]
        heights = dict(cols=33, rows=25, origin_x=0.0, origin_z=0.0,
                       step_x=64.0, step_z=64.0, values=values)
        layers = passability_from_height(heights, ['bot2'])
        for cluster, (positions, richness) in clusters.items():
            name = f'{family}-{cluster}.json'
            nodes = []
            for (x,z), display in zip(positions, richness):
                y = values[round(z/64)*33 + round(x/64)]
                nodes.append(dict(x=float(x), y=y, z=float(z), yield_value=display/extraction))
            data = dict(source_version=1, map_name=f'SYNTHETIC defense {family} {cluster}',
                        width=2048.0, depth=1536.0, heights=heights, passability=layers,
                        metal_nodes=nodes, geothermal_nodes=[], static_blockers=[], continuous_metal=None,
                        water_level=0.0, wind_min=0.0, wind_max=0.0, tidal=0.0,
                        extractor_radius=64.0,
                        ach_provenance=dict(kind='synthetic_controlled', family=family,
                                        extractor_radius=64.0,
                                        approximations=['64-unit sampled height grid',
                                                        'source movement-class slope mask; no slope speed',
                                                        'explicit synthetic 64-unit extractor radius',
                                                        'no BAR map transfer claim']))
            data['content_hash'] = 'synthetic:defense:' + hashlib.sha256(canonical_bytes(data)).hexdigest()
            maps[name] = data
            for mission in ('protect_extractors', 'deny_region'):
                cases.append(dict(id=f'{family}-{cluster}-{mission}', family=family, split=split,
                                  map=name, mission=mission, display_metal_per_second=richness,
                                  protected_nodes=list(range(len(nodes))), anchor=[1216, 768],
                                  frontage=128 if family == 'choke' else 512,
                                  attack_goal=[1376,768], attackers=[dict(definition='armpw',
                                  position=[256, z]) for z in (672,736,800,864)],
                                  region=dict(min=[1280,448], max=[1952,1152]),
                                  extractor_radius=64.0, seeds=[31], max_ticks=1800))
    return maps, cases


def enumerate_templates():
    templates = [dict(id='no-defense', composition=[], wall_count=0, clear_gap=0,
                      wall_gap=0, barrier_offset=128, rotation=0, anchor_offset=[0,0])]
    # First 12 are a deliberately varied, bounded paired smoke comparison.
    starters = [([],4,0), (['armllt'],0,0), (['armllt']*2,0,32), (['armbeamer'],0,0),
                (['armhlt'],0,0), (['armllt'],4,0), (['armbeamer'],4,32),
                (['armhlt'],4,96), (['armllt','armbeamer'],0,96),
                (['armllt','armhlt'],4,32), ([],4,96)]
    for index,(composition,walls,gap) in enumerate(starters):
        templates.append(dict(id=f'smoke-{index:02}', composition=composition, wall_count=walls,
                              clear_gap=gap,wall_gap=0 if index!=10 else 32,
                              barrier_offset=128,rotation=0,anchor_offset=[0,0]))
    for composition, walls, gap, wall_gap, offset, rotation, anchor in itertools.product(
            [('armllt',)*3, ('armbeamer',)*2, ('armhlt',)*2, ('armllt','armbeamer','armllt')],
            [0,4], [0,32,96], [0,32,96], [128,192], [-20,0,20], [(0,0),(-64,0),(64,0)]):
        templates.append(dict(id=f'template-{len(templates):04}', composition=list(composition),
                              wall_count=walls,clear_gap=gap,wall_gap=wall_gap,
                              barrier_offset=offset,rotation=rotation,anchor_offset=list(anchor)))
    return templates


def place_template(template, case, catalog):
    """Local z line; MiniBAR placement footprints use sixteen-elmo blocks."""
    units = catalog['unit_catalog']
    angle = math.radians(template['rotation'])
    cx = case['anchor'][0] + template['anchor_offset'][0]
    cz = case['anchor'][1] + template['anchor_offset'][1]
    result = []
    for composition,gap,lateral in [(template['composition'],template['clear_gap'],0),
                                    ([template.get('barrier_definition') or 'armdrag']*template['wall_count'],template['wall_gap'],
                                     -template['barrier_offset'])]:
        widths = [max(units[name]['footprint'])*16 for name in composition]
        cursor = -(sum(widths)+max(0,len(widths)-1)*gap)/2
        for name,width in zip(composition,widths):
            local_z = cursor + width/2
            result.append(dict(definition=name, position=[round(cx+lateral*math.cos(angle)-local_z*math.sin(angle),6),
                                                         round(cz+lateral*math.sin(angle)+local_z*math.cos(angle),6)],
                               facing=case.get('defender_facing','west')))
            cursor += width+gap
    return result


def select_candidates(templates,limit,catalog):
    """Keep the twelve seed recipes; spread additional slots across unique geometry.

    Geometry keys use the source catalog footprints, including composition,
    rotation and anchor. Irrelevant parameters cannot consume search slots.
    """
    unique=[]
    seen=set()
    for template in templates:
        placements=place_template(template,dict(anchor=[0,0]),catalog)
        key=canonical_bytes(sorted(placements,key=lambda p:(p['definition'],p['position'],p['facing'])))
        if key not in seen:
            seen.add(key)
            unique.append(template)
    if len(unique)<=limit:
        return unique
    seed_count=min(12,limit)
    seeds=unique[:seed_count]
    remaining=unique[seed_count:]
    slots=limit-seed_count
    if slots==0:
        return seeds
    indices=[round(i*(len(remaining)-1)/(slots-1)) for i in range(slots)] if slots>1 else [len(remaining)//2]
    return seeds+[remaining[index] for index in indices]


def installed_cost(defenders, catalog):
    return {key:sum(catalog['unit_catalog'][d['definition']][field] for d in defenders)
            for key,field in [('metal','metal_cost'),('energy','energy_cost'),('build_work','build_time')]}


def score_result(result, baseline, mission, weights):
    if (result['case_id'],result['seed']) != (baseline['case_id'],baseline['seed']):
        raise ValueError('fitness requires the same case and seed as no-defense control')
    conversion = weights['energy_to_metal']
    cost = result['defense_cost']
    components = dict(installed_metal=cost['metal'], installed_energy_equivalent=cost['energy']*conversion,
                      build_work=cost['build_work'],
                      operating_energy_equivalent=max(0,result['energy_consumed']-baseline['energy_consumed'])*conversion,
                      enemy_losses=result['attacker_losses']['metal']-baseline['attacker_losses']['metal'])
    if mission == 'protect_extractors':
        components['preserved_metal'] = sum(e['metal_generated'] for e in result['extractors'])-sum(e['metal_generated'] for e in baseline['extractors'])
        components['saved_extractor_value'] = baseline['extractor_losses']['metal']-result['extractor_losses']['metal']
        benefit = components['preserved_metal']+components['saved_extractor_value']
    elif mission == 'deny_region':
        components['extra_denial_seconds'] = result['denial_seconds']-baseline['denial_seconds']
        components['prevented_unique_entries'] = baseline['breakthroughs']-result['breakthroughs']
        benefit = components['extra_denial_seconds']*weights['denial_value_per_second']+components['prevented_unique_entries']*weights['region_value']
    else:
        raise ValueError(f'unknown mission: {mission}')
    components['score'] = benefit+components['enemy_losses']-components['installed_metal']-components['installed_energy_equivalent']-components['operating_energy_equivalent']
    return components


class NativeRunner:
    """Every attempted native execution has durable preregistration; no retries."""
    def __init__(self, executable, output, max_calls, timeout=180):
        if isinstance(max_calls,bool) or not isinstance(max_calls,int) or not 1 <= max_calls <= 100000:
            raise ValueError('max_calls must be a finite integer in [1, 100000]')
        self.command = list(executable) if isinstance(executable,(list,tuple)) else [str(executable)]
        self.output = Path(output)
        self.output.mkdir(parents=True, exist_ok=False)
        self.max_calls,self.timeout,self.calls = max_calls,timeout,0
        self.ledger = self.output/'ledger.jsonl'
        write_json(self.ledger.with_suffix('.contract.json'),dict(schema_version=1,max_calls=max_calls))

    def evaluate(self, request, label):
        if self.calls >= self.max_calls:
            raise ValueError('native call budget exhausted')
        if Path(label).name != label or not label:
            raise ValueError('evaluation label must be a plain filename stem')
        input_path = self.output/f'{label}.input.json'
        output_path = self.output/f'{label}.result.json'
        write_json(input_path, request)
        self.calls += 1
        registration = dict(call=self.calls,input_sha256=sha256(input_path),
                            input_fnv1a64=fnv1a64(input_path.read_bytes()),recorded_before_execution=True,
                            max_ticks=request['max_ticks'],case_id=request['case_id'])
        with self.ledger.open('a',encoding='utf-8') as stream:
            stream.write(json.dumps(registration,sort_keys=True)+'\n')
            stream.flush()
            import os
            os.fsync(stream.fileno())
        command = self.command+['--input',str(input_path.resolve()),'--out',str(output_path.resolve()),
                                '--ledger',str(self.ledger.resolve())]
        start = time.monotonic()
        try:
            process = subprocess.run(command,capture_output=True,timeout=self.timeout,check=False)
            stdout,stderr,code = process.stdout,process.stderr,process.returncode
        except (subprocess.TimeoutExpired,OSError) as exc:
            stdout,stderr,code = getattr(exc,'stdout',None) or b'',str(exc).encode('utf-8'),None
        (self.output/f'{label}.stdout.txt').write_bytes(stdout)
        (self.output/f'{label}.stderr.txt').write_bytes(stderr)
        record = dict(status='ok' if code==0 and output_path.exists() else 'failed',returncode=code,
                      call=self.calls,label=label,elapsed_seconds=time.monotonic()-start,
                      input_sha256=registration['input_sha256'])
        if record['status']=='ok':
            try:
                def reject_nonfinite(value):
                    raise ValueError(f'nonfinite JSON constant: {value}')
                def finite_float(value):
                    number=float(value)
                    if not math.isfinite(number):
                        raise ValueError(f'nonfinite JSON number: {value}')
                    return number
                record['result']=json.loads(output_path.read_text(encoding='utf-8'),parse_constant=reject_nonfinite,
                                            parse_float=finite_float)
                if not isinstance(record['result'],dict):
                    record.pop('result')
                    raise ValueError('native output must be a JSON object')
                if record['result'].get('fitness_qualified') is False:
                    record.update(status='unqualified',reason='native result is not fitness qualified; inspect navigation_errors, unresolved entry deaths and route_stalled_attackers')
            except (ValueError,OSError) as exc:
                record.update(status='failed',error=f'invalid native output: {exc}')
        if output_path.exists():
            record['result_sha256']=sha256(output_path)
        write_json(self.output/f'{label}.evaluation.json',record)
        print(f'evaluation {self.calls}/{self.max_calls} {label}: {record["status"]} ({record["elapsed_seconds"]:.2f}s)',flush=True)
        return record


def prepare_fixtures(output, catalog_path):
    output,catalog_path=Path(output),Path(catalog_path)
    catalog=validate_catalog(json.loads(catalog_path.read_text(encoding='utf-8')))
    maps,cases=controlled_fixtures(catalog)
    if (output/'manifest.json').exists() or (output/'maps').exists() or (output/'scenarios').exists():
        raise FileExistsError('fixture manifest/maps/scenarios already exist; use a fresh output directory')
    output.mkdir(parents=True,exist_ok=True)
    for name,data in maps.items():
        write_json(output/'maps'/name,data)
    for case in cases:
        write_json(output/'scenarios'/f'{case["id"]}.json',case)
    manifest=dict(schema_version=1,fixture_kind='synthetic_controlled',catalog_path=str(catalog_path.resolve()),
                  catalog_sha256=sha256(catalog_path),cases=cases,templates=enumerate_templates(),
                  smoke_case_ids=['flat-poor-single-protect_extractors','choke-rich-pair-deny_region'],
                  split_contract='Whole terrain families: flat/choke train, hill development, depression/cliff holdout.',
                  map_sha256={name:sha256(output/'maps'/name) for name in maps})
    write_json(output/'manifest.json',manifest)
    return manifest


def check_fixtures(output,catalog_path):
    output,catalog_path=Path(output),Path(catalog_path)
    catalog=validate_catalog(json.loads(catalog_path.read_text(encoding='utf-8')))
    maps,cases=controlled_fixtures(catalog)
    manifest=json.loads((output/'manifest.json').read_text(encoding='utf-8'))
    if manifest['catalog_sha256']!=sha256(catalog_path) or manifest['cases']!=cases or manifest['templates']!=enumerate_templates():
        raise ValueError('fixture manifest differs from current generator/catalog')
    for name,data in maps.items():
        path=output/'maps'/name
        if path.read_bytes()!=canonical_bytes(data) or manifest['map_sha256'][name]!=sha256(path):
            raise ValueError(f'generated fixture differs: {path}')
    for case in cases:
        path=output/'scenarios'/f'{case["id"]}.json'
        if path.read_bytes()!=canonical_bytes(case):
            raise ValueError(f'generated scenario differs: {path}')
    return True


def request_for(case, template, manifest_dir, catalog_path, catalog, seed, sample_stride=0):
    mission = dict(kind=case['mission'])
    if case['mission']=='deny_region':
        mission.update(case['region'])
    request = dict(schema_version=1,case_id=case['id'],map_path=str((Path(manifest_dir)/'maps'/case['map']).resolve()),
                catalog_path=str(Path(catalog_path).resolve()),max_ticks=case['max_ticks'],seed=seed,
                movement_class='bot2',energy_income=500.0,sample_stride=sample_stride,
                extractor_definition='armmex',extractor_radius=case['extractor_radius'],
                protected_nodes=case['protected_nodes'],defenders=place_template(template,case,catalog),
                attackers=copy.deepcopy(case['attackers']),attack_goal=case['attack_goal'],mission=mission)
    if case.get('enhanced_attacker', False):
        request['enhanced_attacker'] = True
    return request


def run_search(manifest_path, executable, output, *, mode='smoke', max_calls=24, max_cases=2,
               max_candidates=12, max_metal=3000, max_energy=30000,max_build_work=100000,
               energy_to_metal=1/60,region_value=100,denial_value_per_second=2,
               evaluate_splits=False,sample_stride=0,timeout=180):
    manifest_path=Path(manifest_path)
    manifest=json.loads(manifest_path.read_text(encoding='utf-8'))
    catalog_path=Path(manifest['catalog_path'])
    if sha256(catalog_path)!=manifest['catalog_sha256']:
        raise ValueError('catalog hash differs from prepared fixtures')
    catalog=validate_catalog(json.loads(catalog_path.read_text(encoding='utf-8')))
    if any(not isinstance(v,int) or isinstance(v,bool) or v<1 for v in (max_cases,max_candidates)):
        raise ValueError('case and candidate limits must be positive integers')
    for value in (max_metal,max_energy,max_build_work,energy_to_metal,region_value,denial_value_per_second):
        if not math.isfinite(value) or value<0:
            raise ValueError('budgets and score conversions must be finite and nonnegative')
    train=[c for c in manifest['cases'] if c['split']=='train']
    if mode=='smoke':
        by_id={c['id']:c for c in train}
        train=[by_id[key] for key in manifest['smoke_case_ids']][:max_cases]
    elif mode!='search':
        raise ValueError('mode must be smoke or search')
    else:
        # Interleave missions/clusters while whole-family train split stays fixed.
        train=train[:max_cases]
    templates=(select_candidates(manifest['templates'],max_candidates,catalog) if mode=='search'
               else manifest['templates'][:max_candidates])
    if templates[0]['id']!='no-defense':
        raise ValueError('zero-investment control must be the first candidate')
    evaluations=[c for c in manifest['cases'] if c['split']!='train'] if evaluate_splits else []
    planned=sum(len(c['seeds'])*len(templates) for c in train)+sum(len(c['seeds'])*2 for c in evaluations)
    if planned>max_calls:
        raise ValueError(f'planned upper bound {planned} calls exceeds max_calls={max_calls}; reduce limits explicitly')
    # Refuse modified map fixtures before creating a run or launching anything.
    for case in train+evaluations:
        map_path=manifest_path.parent/'maps'/case['map']
        if sha256(map_path)!=manifest['map_sha256'][case['map']]:
            raise ValueError(f'map hash changed: {case["map"]}')
    runner=NativeRunner(executable,output,max_calls,timeout)
    weights=dict(energy_to_metal=energy_to_metal,region_value=region_value,
                 denial_value_per_second=denial_value_per_second)
    command=list(executable) if isinstance(executable,(list,tuple)) else [str(executable)]
    executable_path=Path(command[0]).resolve()
    # Save byte-exact native inputs so later source edits cannot change the evidence.
    snapshot=runner.output/'inputs'
    snapshot.mkdir()
    (snapshot/'catalog.json').write_bytes(catalog_path.read_bytes())
    (snapshot/'manifest.json').write_bytes(manifest_path.read_bytes())
    (snapshot/'maps').mkdir()
    for name in sorted({c['map'] for c in train+evaluations}):
        (snapshot/'maps'/name).write_bytes((manifest_path.parent/'maps'/name).read_bytes())
    receipt=dict(schema_version=1,mode=mode,max_calls=max_calls,planned_upper_bound=planned,
                 manifest_sha256=sha256(manifest_path),catalog_sha256=sha256(catalog_path),
                 executable=str(executable_path),command=[str(v) for v in command],executable_sha256=sha256(executable_path),
                 source_sha256={str(p.relative_to(ROOT)):sha256(p) for p in
                                [Path(__file__),ROOT/'tools'/'train-defense-templates.py']},
                 weights=weights,budgets=dict(metal=max_metal,energy=max_energy,build_work=max_build_work),
                 map_sha256=manifest['map_sha256'],train_cases=[c['id'] for c in train],
                 templates=templates,evaluate_splits=evaluate_splits)
    write_json(runner.output/'receipt.json',receipt)
    records=[]
    totals={t['id']:[] for t in templates}

    def evaluate(case,seed,template,baseline):
        request=request_for(case,template,snapshot,snapshot/'catalog.json',catalog,seed,sample_stride)
        label=f'{len(records)+1:05}-{case["id"]}-{seed}-{template["id"]}'
        cost=installed_cost(request['defenders'],catalog)
        metadata=dict(case_id=case['id'],split=case['split'],seed=seed,template_id=template['id'],cost=cost)
        if any(cost[key]>budget for key,budget in [('metal',max_metal),('energy',max_energy),('build_work',max_build_work)]):
            record=dict(status='rejected',reason='separate installed cost budget exceeded',request=request)
            write_json(runner.output/f'{label}.rejected.json',record)
        else:
            record=runner.evaluate(request,label)
        record.update(metadata)
        if record['status']=='ok' and baseline is not None:
            record['fitness']=score_result(record['result'],baseline,case['mission'],weights)
        records.append(record)
        return record

    for case in train:
        for seed in case['seeds']:
            control=evaluate(case,seed,templates[0],None)
            if control['status']!='ok':
                continue
            totals['no-defense'].append(0.0)
            control['fitness']=dict(score=0.0)
            for template in templates[1:]:
                record=evaluate(case,seed,template,control['result'])
                if record['status']=='ok':
                    totals[template['id']].append(record['fitness']['score'])
    expected=sum(len(c['seeds']) for c in train)
    ranking=sorted([dict(template_id=key,mean_score=sum(values)/len(values),cases=len(values))
                    for key,values in totals.items() if len(values)==expected and values],
                   key=lambda item:(-item['mean_score'],item['template_id']))
    selected=next((t for t in templates if ranking and t['id']==ranking[0]['template_id']),None)
    selected_reason=('highest qualified mean score across every training case' if selected is not None
                     else 'no candidate qualified across every training case')
    skipped_evaluation_reason=('fixed-winner evaluation was not requested' if not evaluate_splits
                               else selected_reason if selected is None else None)
    case_rankings={}
    for case in train:
        entries=[]
        for template in templates:
            matching=[r for r in records if r['case_id']==case['id'] and r['template_id']==template['id']]
            if len(matching)==len(case['seeds']) and all(r['status']=='ok' and 'fitness' in r for r in matching):
                cost=matching[0]['cost']
                entries.append(dict(template_id=template['id'],mean_score=sum(r['fitness']['score'] for r in matching)/len(matching),cost=cost))
        entries.sort(key=lambda item:(-item['mean_score'],item['template_id']))
        pareto=[entry for entry in entries if not any(
            other['mean_score']>=entry['mean_score'] and
            all(other['cost'][key]<=entry['cost'][key] for key in ['metal','energy','build_work']) and
            (other['mean_score']>entry['mean_score'] or any(other['cost'][key]<entry['cost'][key] for key in ['metal','energy','build_work']))
            for other in entries)]
        display_yields=case.get('display_metal_per_second')
        if display_yields is None:
            map_data=json.loads((snapshot/'maps'/case['map']).read_text(encoding='utf-8'))
            extraction=catalog['unit_catalog']['armmex']['extracts_metal']
            display_yields=[map_data['metal_nodes'][index]['yield_value']*extraction
                            for index in case['protected_nodes']]
        case_rankings[case['id']]=dict(ranking=entries,pareto=pareto,
                                     selected_template=entries[0]['template_id'] if entries else None,
                                     display_metal_per_second=display_yields,mission=case['mission'])
    for case in evaluations if selected is not None else []:
        for seed in case['seeds']:
            control=evaluate(case,seed,templates[0],None)
            if control['status']=='ok':
                evaluate(case,seed,selected,control['result'])
    summary=dict(native_calls=runner.calls,max_calls=max_calls,planned_upper_bound=planned,
                 selected_template=selected,selected_reason=selected_reason,
                 skipped_evaluation_reason=skipped_evaluation_reason,
                 training_ranking=ranking,case_rankings=case_rankings,weights=weights,
                 records=records,status_counts={status:sum(r['status']==status for r in records)
                                               for status in ['ok','failed','rejected','unqualified']},
                 conclusion=manifest.get('fixture_kind','unspecified')+' development evidence; no policy promotion or BAR integration claim.')
    write_json(runner.output/'summary.json',summary)
    artifacts={str(p.relative_to(runner.output)):sha256(p) for p in sorted(runner.output.rglob('*')) if p.is_file()}
    write_json(runner.output/'artifacts.sha256.json',artifacts)
    print(json.dumps({key:summary[key] for key in ['native_calls','status_counts','training_ranking']},indent=2),flush=True)
    return summary
