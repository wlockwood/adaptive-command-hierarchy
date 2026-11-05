"""Read-only finite campaign analysis. Never imports or invokes native runners.

Capacities describe a fixed design, terrain, mission, attacker, geometry and seed.
Unknowns and successful controls cannot establish defense resistance. Geometry
is confounded with scenario assignment: no causal barrier winner is inferred.
"""
from __future__ import annotations

from collections import Counter, defaultdict
import csv
import hashlib
import json
import math
from pathlib import Path


OUTCOMES = ('resisted', 'broken', 'unknown', 'unchallenged')
EXEMPLARS = {'max_llt': ('armllt', 23), 'ten_mlt': ('armbeamer', 10),
             'five_hlt': ('armhlt', 5), 'two_mrpc': ('armguard', 2)}
LIMITATIONS = [
    'Finite declared force levels only; observed extrema are not exact capacity thresholds.',
    'Each seed has only its declared levels; alternating seeds do not provide both seeds at every level.',
    'Barrier and spacing assignments are confounded with scenarios; no causal barrier comparison is supported.',
    'There is no unconditional global champion. Conditional leaders require identical scenario, geometry template, seed and level coverage, with complete paired qualified fitness.',
    'Native physics and actor approximations remain those of the frozen campaign; this analysis does not establish BAR/Recoil parity.',
]


def _json(value):
    return json.dumps(value, sort_keys=True, separators=(',', ':'), allow_nan=False)


def _sha(raw):
    return hashlib.sha256(raw).hexdigest()


def _cost(raw):
    result = {k: float(raw[k]) for k in ('metal', 'energy', 'build_work')}
    if any(not math.isfinite(v) or v < 0 for v in result.values()):
        raise ValueError('costs must be finite and nonnegative')
    result['resource_value'] = result['metal'] + result['energy'] / 60
    if 'resource_value' in raw and not math.isclose(result['resource_value'], raw['resource_value'], abs_tol=1e-6):
        raise ValueError('cost disagrees with M+E/60')
    return result


def _passed(result, case):
    if case['mission'] == 'deny_region':
        count = result.get('breakthroughs')
        return count == 0 if type(count) is int and count >= 0 else None
    extractors = result.get('extractors')
    expected = case['protected_nodes']
    if (not isinstance(extractors, list) or len(extractors) != len(expected)
            or {e.get('node_index') for e in extractors if isinstance(e, dict)} != set(expected)
            or any(not isinstance(e, dict) or type(e.get('survived')) is not bool for e in extractors)):
        return None
    return all(e['survived'] for e in extractors) if expected else None


def _qualified(record):
    return (record is not None and record.get('status') == 'ok'
            and record.get('result', {}).get('fitness_qualified') is True)


def _outcome(record, control, case):
    if not _qualified(record):
        return 'unknown'
    passed = _passed(record['result'], case)
    if passed is False:
        return 'broken'
    if passed is None or not _qualified(control):
        return 'unknown'
    baseline = _passed(control['result'], case)
    return 'unknown' if baseline is None else 'unchallenged' if baseline else 'resisted'


def _read_records(run, allow_partial):
    records, hashes, torn = {}, {}, []
    for path in sorted(run.glob('worker-*/results*.jsonl')):
        raw = path.read_bytes()
        hashes[str(path.relative_to(run))] = _sha(raw)
        lines = raw.splitlines(keepends=True)
        for index, line in enumerate(lines):
            try:
                record = json.loads(line)
            except ValueError:
                if allow_partial and index == len(lines)-1 and not line.endswith(b'\n'):
                    torn.append(str(path.relative_to(run)))
                    continue
                raise ValueError(f'corrupt result line in {path}; partial final lines require --allow-partial') from None
            job = record.get('job_id')
            if type(job) is not int or job < 0:
                raise ValueError('result lacks a valid job identity')
            if job in records:
                raise ValueError(f'duplicate job identity {job}')
            records[job] = record
    return records, hashes, torn


def _distinct(records):
    hashes = [r.get('input_sha256') for r in records]
    return dict(attempted_trials=len(hashes),
                distinct_request_count=len({h for h in hashes if h}),
                request_hash_unavailable=sum(not h for h in hashes))


def analyze_campaign(run, *, allow_partial=False, plan_path=None, band_step=.1):
    """Read durable results and return conservative, explicitly scoped evidence."""
    if not math.isfinite(band_step) or not 0 < band_step <= 1:
        raise ValueError('cost band step must be in (0,1]')
    run = Path(run).resolve()
    plan_path = Path(plan_path).resolve() if plan_path else run/'plan.json'
    plan_bytes = plan_path.read_bytes()
    plan = json.loads(plan_bytes)
    receipt_path = run/'receipt.json'
    receipt = json.loads(receipt_path.read_bytes()) if receipt_path.exists() else {}
    if receipt.get('plan_sha256', _sha(plan_bytes)) != _sha(plan_bytes):
        raise ValueError('plan identity differs from run receipt')
    if plan.get('schema_version') != 1 or plan.get('energy_per_metal') != 60:
        raise ValueError('schema 1 and energy_per_metal=60 required')
    contexts, designs = plan['contexts'], plan['designs']
    count = receipt.get('design_count', len(designs))
    if type(count) is not int or not 0 <= count <= len(designs) or not contexts:
        raise ValueError('invalid declared design allocation')
    planned = (count+1)*len(contexts)
    if receipt.get('planned_calls', planned) != planned:
        raise ValueError('run allocation disagrees with plan/receipt')
    records, hashes, torn = _read_records(run, allow_partial)
    order = plan.get('execution_context_order', list(range(len(contexts))))
    if sorted(order) != list(range(len(contexts))):
        raise ValueError('invalid execution context permutation')
    by_pair = {}
    for job, record in records.items():
        block, offset = divmod(job, len(contexts))
        # Frozen plans opting into scheduling rotate each design block by 37
        # positions before applying the public permutation. Legacy plans keep
        # the original contiguous context order.
        context_index = (order[(offset+block*37) % len(contexts)]
                         if plan.get('execution_context_order') is not None else offset)
        design = None if block == 0 else block-1
        if (job >= planned or record.get('design_index') != design
                or record.get('context_index') != context_index
                or record.get('role') != ('control' if design is None else 'defense')):
            raise ValueError('result identity disagrees with declared job allocation')
        if record.get('status') not in ('ok','unqualified','failed','unknown'):
            raise ValueError('invalid native result status')
        if record['status'] in ('ok','unqualified'):
            context = contexts[context_index]
            case = plan['cases'][context['case_index']]
            result = record.get('result', {})
            if (result.get('case_id'),result.get('seed'),result.get('ticks')) != (case['id'],context['seed'],case['max_ticks']):
                raise ValueError('native result identity differs from frozen scenario')
            if (record['status']=='ok') != (result.get('fitness_qualified') is True):
                raise ValueError('native qualification identity mismatch')
        by_pair[design, context_index] = record
    complete = len(records) == planned and not torn
    if not complete and not allow_partial:
        raise ValueError(f'partial campaign: {len(records)}/{planned} durable results; use --allow-partial')
    curves, design_summaries, point_rows = [], [], []
    caps = plan.get('strict_caps', {})
    for di, design in enumerate(designs[:count]):
        groups, points = defaultdict(list), []
        for ci, context in enumerate(contexts):
            case = plan['cases'][context['case_index']]
            variant = design['variants'][str(context['curve_index'])]
            record, control = by_pair.get((di,ci)), by_pair.get((None,ci))
            outcome = _outcome(record, control, case)
            attack = _cost(context['attack_cost'])
            raw_score = record.get('fitness', {}).get('score') if record else None
            score = (raw_score if _qualified(record) and _qualified(control)
                     and isinstance(raw_score,(int,float)) and not isinstance(raw_score,bool)
                     and math.isfinite(raw_score) else None)
            point = dict(design_index=di, design_id=design['id'], context_index=ci,
                         case_id=case['id'], mission=case['mission'], archetype=context['archetype'],
                         curve_index=context['curve_index'], seed=context['seed'], level=context['level'],
                         attack_resource_value=attack['resource_value'], attack_metal=attack['metal'],
                         attack_energy=attack['energy'], attack_build_work=attack['build_work'],
                         status=record['status'] if record else 'missing', outcome=outcome,
                         observed_mission_failure=(_passed(record.get('result', {}),case) is False) if record else False,
                         control_status=control['status'] if control else 'missing',
                         worker=record.get('worker') if record else None,
                         call=record.get('call') if record else None, fitness_score=score,
                         input_sha256=record.get('input_sha256') if record else None)
            points.append(point)
            groups[context['curve_index'],context['seed']].append((point, variant))
        for (curve_index,seed), entries in groups.items():
            points_in_curve = sorted([p for p,v in entries], key=lambda p:(p['attack_resource_value'],p['level']))
            variant = entries[0][1]
            geometry = dict(defenders=variant['defenders'],template=variant.get('template'),anchor_offset=variant.get('anchor_offset'))
            if any(_json(dict(defenders=v['defenders'],template=v.get('template'),anchor_offset=v.get('anchor_offset'))) != _json(geometry) for p,v in entries):
                raise ValueError('curve does not have fixed geometry')
            resisted = [p for p in points_in_curve if p['outcome']=='resisted']
            broken = [p for p in points_in_curve if p['outcome']=='broken']
            largest = max(resisted,key=lambda p:p['attack_resource_value']) if resisted else None
            smallest = min(broken,key=lambda p:p['attack_resource_value']) if broken else None
            nonmonotonic = bool(largest and smallest and largest['attack_resource_value'] > smallest['attack_resource_value'])
            status = ('nonmonotonic' if nonmonotonic else 'resisted_and_broken_observed' if largest and smallest
                      else 'lower_bound_only' if largest else 'upper_bound_only' if smallest else 'undetermined')
            cost = _cost(variant['cost'])
            bands = {key: math.ceil(cost[key]/float(caps[key])/band_step-1e-12)
                     for key in ('resource_value','build_work') if caps.get(key,0)>0}
            observed = [by_pair[di,p['context_index']] for p in points_in_curve if (di,p['context_index']) in by_pair]
            curve = dict(design_index=di,design_id=design['id'],case_id=points_in_curve[0]['case_id'],
                         mission=points_in_curve[0]['mission'],archetype=points_in_curve[0]['archetype'],
                         curve_index=curve_index,seed=seed,geometry_sha256=_sha(_json(geometry).encode()),
                         geometry=geometry,defense_cost=cost,cost_bands=bands,
                         expected_trials=len(entries), expected_levels=sorted(p['level'] for p in points_in_curve),
                         missing_trials=sum(p['status']=='missing' for p in points_in_curve),
                         outcome_counts=dict(Counter(p['outcome'] for p in points_in_curve)),
                         max_observed_resisted=largest,min_observed_broken=smallest,
                         nonmonotonic=nonmonotonic,capacity_status=status,exact_breaking_point=False,
                         incomplete=any(p['outcome'] in ('unknown','unchallenged')
                                        or p['control_status']!='ok' for p in points_in_curve),
                         all_paired_fitness_available=all(p['fitness_score'] is not None for p in points_in_curve),
                         mean_paired_fitness=(sum(p['fitness_score'] for p in points_in_curve)/len(entries)
                                             if all(p['fitness_score'] is not None for p in points_in_curve) else None),
                         points=points_in_curve,**_distinct(observed))
            curves.append(curve)
        selected = [by_pair[di,p['context_index']] for p in points if (di,p['context_index']) in by_pair]
        design_summaries.append(dict(id=design['id'],design_index=di,counts=design['counts'],
            strict=not design.get('out_of_core',False),base_gun_cost=_cost(design['cost']),
            expected_trials=len(contexts),outcome_counts={k:sum(p['outcome']==k for p in points) for k in OUTCOMES},
            observed_mission_failures=sum(p['observed_mission_failure'] for p in points),
            incomplete=any(p['outcome'] in ('unknown','unchallenged') or p['control_status']!='ok' for p in points),
            points=points,**_distinct(selected)))
        point_rows.extend(points)
    leaders = _conditional_leaders(curves)
    exemplars = {}
    for label,(unit,amount) in EXEMPLARS.items():
        matches = [d for d in design_summaries if d['counts'].get(unit)==amount
                   and sum(d['counts'].values())==amount]
        exemplars[label] = dict(unit=unit,count=amount,designs=matches,
                               available_in_declared_run=bool(matches))
    return dict(schema_version=1,format='ach.defense_budget_analysis',run_path=str(run),
                plan_path=str(plan_path),plan_sha256=_sha(plan_bytes),result_file_sha256=hashes,
                receipt_sha256=_sha(receipt_path.read_bytes()) if receipt_path.exists() else None,
                native_executable_sha256=receipt.get('executable_sha256'),
                execution_source_sha256=receipt.get('source_sha256'),
                frozen_plan_limitations=plan.get('limitations',[]),
                complete=complete,full_campaign_complete=complete and count==len(designs),
                partial_opt_in=allow_partial,planned_calls=planned,missing_calls=planned-len(records),
                attempted_calls=len(records),**{k:v for k,v in _distinct(list(records.values())).items() if k!='attempted_trials'},
                selected_design_count=count,full_plan_design_count=len(designs),
                controls=_distinct([r for r in records.values() if r['role']=='control']),
                status_counts=dict(Counter(r['status'] for r in records.values())),
                seeds=sorted({c['seed'] for c in contexts}),energy_per_metal=60,energy_to_metal=1/60,
                cost_band_step=band_step,cost_band_reference=caps,ignored_torn_final_lines=torn,
                designs=design_summaries,curves=curves,exemplars=exemplars,
                conditional_cost_band_leaders=leaders,limitations=LIMITATIONS)


def _conditional_leaders(curves):
    groups = defaultdict(list)
    for curve in curves:
        if curve['missing_trials'] or not curve['all_paired_fitness_available']:
            continue
        key = _json(dict(case_id=curve['case_id'],archetype=curve['archetype'],seed=curve['seed'],
                         expected_levels=curve['expected_levels'],cost_bands=curve['cost_bands'],
                         geometry_template=curve['geometry']['template'],anchor_offset=curve['geometry']['anchor_offset']))
        groups[key].append(curve)
    leaders = []
    for key, candidates in sorted(groups.items()):
        if len(candidates)<2:
            continue
        best = max(c['mean_paired_fitness'] for c in candidates)
        leaders.append(dict(conditions=json.loads(key),candidate_count=len(candidates),
                            best_mean_paired_fitness=best,
                            leader_design_ids=[c['design_id'] for c in candidates if c['mean_paired_fitness']==best],
                            interpretation='Observed paired economic fitness for these exact finite scenarios; geometry is confounded and no causal barrier claim follows.'))
    return leaders


def _csv(path, rows):
    if not rows:
        path.write_text('',encoding='utf-8')
        return
    with path.open('w',newline='',encoding='utf-8') as output:
        writer = csv.DictWriter(output,fieldnames=list(rows[0]))
        writer.writeheader()
        writer.writerows({k:_json(v) if isinstance(v,(dict,list)) else v for k,v in row.items()} for row in rows)


def write_analysis(result, output, *, plot=False):
    """Create a fresh output directory. Run evidence is never rewritten."""
    output = Path(output).resolve()
    run = Path(result['run_path']).resolve()
    if output == run or run in output.parents:
        raise ValueError('analysis output must be outside the evidence run directory')
    output.mkdir(parents=True,exist_ok=False)
    plot_status = 'not_requested'
    if plot:
        plot_status = _plot(result,output/'exemplar-responses.png')
    document = dict(result,plot_status=plot_status)
    (output/'analysis.json').write_text(json.dumps(document,indent=2,sort_keys=True,allow_nan=False)+'\n',encoding='utf-8')
    _csv(output/'points.csv',[p for d in result['designs'] for p in d['points']])
    _csv(output/'curves.csv',[{k:v for k,v in c.items() if k not in ('points','geometry')}
                              for c in result['curves']])
    _csv(output/'designs.csv',[{k:v for k,v in d.items() if k!='points'} for d in result['designs']])
    _csv(output/'conditional-cost-band-leaders.csv',result['conditional_cost_band_leaders'])
    return document


def _plot(result,path):
    try:
        import matplotlib
        matplotlib.use('Agg')
        import matplotlib.pyplot as plt
    except ImportError:
        return 'matplotlib_unavailable'
    fig,axes = plt.subplots(2,2,figsize=(15,11),layout='constrained')
    colors = dict(resisted='#167d39',broken='#ba2020',unknown='#999999',unchallenged='#c5931a')
    for axis,(label,exemplar) in zip(axes.flat,result['exemplars'].items()):
        ids = {d['id'] for d in exemplar['designs']}
        curves = [c for c in result['curves'] if c['design_id'] in ids]
        for row,curve in enumerate(curves):
            for point in curve['points']:
                axis.scatter(point['attack_resource_value'],row,c=colors[point['outcome']],s=18)
        axis.set_title(f"{label}: {exemplar['count']} {exemplar['unit']}")
        axis.set_xscale('log')
        axis.set_xlabel('Attacker actual metal + energy / 60')
        axis.set_yticks(range(len(curves)),[f"{c['case_id']} / {c['archetype']} / s{c['seed']}" for c in curves],fontsize=5)
        if not curves:
            axis.text(.5,.5,'Not evaluated in this declared run',ha='center',transform=axis.transAxes)
        axis.grid(axis='x',alpha=.2)
    from matplotlib.lines import Line2D
    fig.legend(handles=[Line2D([],[],color=color,marker='o',linestyle='',label=label)
                        for label,color in colors.items()],loc='outside lower center',ncol=4)
    fig.suptitle('Observed finite mission responses; each row fixes scenario, geometry and seed\nGrey includes missing/unqualified evidence. No causal barrier comparison.')
    fig.savefig(path,dpi=180)
    plt.close(fig)
    return 'written'
