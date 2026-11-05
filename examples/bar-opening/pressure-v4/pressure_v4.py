#!/usr/bin/env python3
"""NEW nearby-defense construction pressure family. Offline preparation only.

The old v2/v3 families remain unchanged. Calibration measures the constructor's
first actual forward progress; opposing Pawns are released 30 ticks later. They
defend their own nearby extractor through ordinary Operations. No scout role is
overridden and no referee fact reaches either actor. Pressure must still arise
physically; this generator never claims it did.
"""
import argparse
import copy
import hashlib
import importlib.util
import json
import math
from pathlib import Path
import shutil
import tempfile

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
SPEC = importlib.util.spec_from_file_location('pressure_v4_source_v2', HERE.parent / 'pressure-v2/pressure_v2.py')
v2 = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(v2)
SEED, HORIZON = 12170, 6000
FORWARD, ENEMY_MEX, ENEMY_START = (1920, 768), (1984, 1088), (2432, 1120)
RULE = {'offset_ticks': 30, 'formula': 'first_actual_forward_constructor_Progress_gt_zero_tick + 30',
        'target': {'side': 0, 'definition': 'armmex', 'builder_definition': 'armck',
                   'position': {'x': 1920, 'z': 768}},
        'failure': 'refuse missing, mismatched, damaged or truncated calibration; no retries or retuning'}
PROPOSAL = {'world_calls': 3, 'captures': 3, 'max_ticks': HORIZON, 'parallelism': 1,
            'retries': 0, 'optimizer_updates': 0,
            'stages': ['unpressured calibration', 'one frozen risk-off/on pair'],
            'status': 'PROPOSED_NOT_REGISTERED'}


def need(condition, message):
    if not condition:
        raise ValueError(message)


def point(p):
    return dict(x=p[0], z=p[1])


def distance(a, b):
    return math.dist(a, b)


def canonical(value):
    return (json.dumps(value, sort_keys=True, indent=2, allow_nan=False) + '\n').encode()


def sha(path):
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


def read(path):
    return json.loads(Path(path).read_text(encoding='utf-8-sig'))


def opponent_plan(release):
    # All placements fit in the public flat map. The home mex is 326 units from
    # the forward site, while the commander/factory remain >500 away. This makes
    # a home-defense Pawn a plausible local threat without a fictitious scout raid.
    s = v2.step
    plan = [s([], 'armmex', 'build', 'armcom', *ENEMY_MEX, 'west'),
            s([0], 'armsolar', 'build', 'armcom', 2464, 1376, 'west'),
            s([1], 'armsolar', 'build', 'armcom', 2768, 1376, 'west'),
            s([2], 'armlab', 'build', 'armcom', *ENEMY_START, 'west'),
            s([3], 'armsolar', 'build', 'armcom', 2464, 1664, 'west'),
            s([4], 'armsolar', 'build', 'armcom', 2768, 1664, 'west')]
    if release is not None:
        first = s([3, 5], 'armpw', 'produce', 'armlab', *ENEMY_START, 'west')
        first['not_before_tick'] = release
        plan += [first, s([6], 'armpw', 'produce', 'armlab', *ENEMY_START, 'west')]
    return plan


def case_config(release, risk):
    c = v2.build_case(v2.load(v2.BASE), dict(id='calibration', pressure=False, risk=True, seed=SEED, capture=True))
    c.update(name='ACH-1168 pressure-v4 ' + ('calibration' if release is None else 'risk-on' if risk else 'risk-off'),
             seed=SEED, max_ticks=HORIZON, catalog_path='inputs/catalog.json', map_path='inputs/map.json',
             capture_replay=True, full_rate_replay=True, capture_construction_trace=True,
             capture_release_trace=True, continued_production=False)
    c['adaptive_energy']['wind_contract_path'] = 'inputs/wind-contract.json'
    c['starts'][1]['position'] = point(ENEMY_START)
    c['plans'][1] = opponent_plan(release)
    # Explicit independent source-valued investment ceiling; no augmentation.
    c['investment_limit'] = dict(metal=1800, energy=100000)
    c['adaptive_economy'].pop('risk_priced_continuation', None)
    if risk or release is None:
        c['adaptive_economy']['risk_priced_continuation'] = True
    return c


def validate(c, *, pressure):
    need(c.get('schema_version') == 1 and c.get('seed') == SEED and c.get('max_ticks') == HORIZON, 'identity/horizon differs')
    need(c.get('continued_production') is False, 'extra production is forbidden')
    need(c['plans'][0] == v2.builder_plan(), 'builder plan differs')
    need(c['starts'][1]['position'] == point(ENEMY_START), 'enemy start differs')
    release = c['plans'][1][6].get('not_before_tick') if pressure else None
    need(not pressure or type(release) is int and 1 <= release < HORIZON, 'invalid absolute gate')
    need(c['plans'][1] == opponent_plan(release), 'enemy plan/role/position differs')
    need(c['adaptive_economy']['max_expansions'] == 1 and c['adaptive_economy']['max_defenses'] == 0
         and c['adaptive_economy']['max_power_topups'] == 0, 'uncontrolled adaptive jobs')
    catalog = v2.catalog()
    for plan in c['plans']:
        for i, s in enumerate(plan):
            need(s['definition'] in catalog[s['producer_definition']]['build_options'], 'invalid producer')
            need(all(type(n) is int and 0 <= n < i for n in s['after']), 'nonbackward dependency')
    need(c['scout_definitions'] == ['armflea'], 'scout classification must remain unchanged')


def map_config():
    m = v2.load(v2.MAP)
    old = next(n for n in m['metal_nodes'] if (n['x'], n['z']) == v2.FIRST_MEX[1])
    old.update(point(ENEMY_MEX))
    m['map_name'] = 'ACH pressure-v4 nearby defended economy'
    m['content_hash'] = 'synthetic:ach-pressure-v4:'
    m['content_hash'] += hashlib.sha256(canonical(m)).hexdigest()
    return m


def inventory(out):
    return {p.relative_to(out).as_posix(): sha(p) for p in sorted(out.rglob('*')) if p.is_file()}


def prepare(out):
    out = Path(out).resolve()
    if out.exists():
        raise FileExistsError(out)
    out.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=out.parent, prefix=out.name + '.partial-') as tmp:
        stage = Path(tmp)
        (stage / 'inputs').mkdir()
        (stage / 'inputs/map.json').write_bytes(canonical(map_config()))
        for name, source in [('catalog.json', v2.CATALOG), ('wind-contract.json', v2.WIND)]:
            shutil.copyfile(source, stage / 'inputs' / name)
        c = case_config(None, False)
        validate(c, pressure=False)
        (stage / 'calibration.json').write_bytes(canonical(c))
        criteria = {'version': 4, 'frozen_before_observation': True, 'target': RULE['target'],
                    'pressure_required': ['exact live progressing constructor-built forward frame',
                         'enemy local threat after first progress and before completion',
                         'recorded fire or HP loss on that exact unfinished frame or its builder'],
                    'failed_availability': 'not_created, unsuitable for benefit/teaching; no repeat',
                    'benefit': 'report both arms, completed/canceled/lost/censored and resource/time evidence; no promotion',
                    'source_geometry_only': 'nearby defense and nominal travel are hypotheses, not actual pressure'}
        (stage / 'criteria.json').write_bytes(canonical(criteria))
        manifest = {'format': 'pressure-v4-registration', 'schema_version': 1, 'rule': RULE, 'proposal': PROPOSAL,
                    'files': inventory(stage), 'source_pins': [{ 'path': str(p.resolve()), 'sha256': sha(p)}
                    for p in [Path(__file__), Path(v2.__file__), v2.BASE, v2.MAP, v2.CATALOG, v2.WIND]]}
        (stage / 'registration.json').write_bytes(canonical(manifest))
        need(check(stage) == [], 'prepared validation failed')
        stage.rename(out)
    return manifest


def check(bundle):
    try:
        out = Path(bundle).resolve()
        m = read(out / 'registration.json')
        need(m['format'] == 'pressure-v4-registration' and m['rule'] == RULE and m['proposal'] == PROPOSAL, 'registration changed')
        for rel, digest in m['files'].items():
            p = (out / rel).resolve()
            need(p.is_relative_to(out) and sha(p) == digest, 'input changed: ' + rel)
        for p in m['source_pins']:
            need(sha(p['path']) == p['sha256'], 'source changed: ' + p['path'])
        need(read(out / 'inputs/map.json') == map_config(), 'map differs')
        need(read(out / 'calibration.json') == case_config(None, False), 'calibration differs')
        validate(read(out / 'calibration.json'), pressure=False)
        return []
    except (OSError, ValueError, KeyError, TypeError) as error:
        return [str(error)]


def release_from_result(r):
    need(r['name'] == case_config(None, False)['name'] and type(r['seed']) is int and r['seed'] == SEED
         and r['ticks'] == HORIZON and type(r['rejected_actions']) is int and r['rejected_actions'] == 0,
         'calibration result identity/failure')
    t = r['construction_trace']
    need(t['truncated'] is False and t['damage'] == [] and type(r['referee']['damage_events']) is int
         and r['referee']['damage_events'] == 0, 'damaged or truncated calibration')
    side = next(s for s in r['sides'] if s['side'] == 0)
    jobs = [j for j in side['jobs'] if j['definition'] == 'armmex' and j['requested_position'] == point(FORWARD)]
    need(len(jobs) == 1, 'forward job is not unique')
    j = jobs[0]
    need(next((u['definition'] for u in side['units'] if u['unit'] == j['builder']), None) == 'armck', 'wrong constructor')
    events = [w['event'] for w in t['events'] if w['side'] == 0 and w['event']['job'] == j['job']]
    placed = [e['tick'] for e in events if isinstance(e['kind'], dict)
              and e['kind'].get('placed') == dict(project=j['project'], frame=j['frame'])]
    need(len(placed) == 1, 'missing/mismatched placement')
    progress = []
    previous_tick = -1
    for e in events:
        need(type(e['tick']) is int and 0 <= e['tick'] <= HORIZON and e['tick'] >= previous_tick, 'event tick regressed')
        previous_tick = e['tick']
        body = e['kind'].get('progress') if isinstance(e['kind'], dict) else None
        if body is not None:
            need(body['project'] == j['project'] and type(body['progress']) in (float, int)
                 and math.isfinite(body['progress']) and 0 <= body['progress'] <= 1, 'bad progress binding')
            if body['progress'] > 0:
                progress.append(e['tick'])
    need(progress and min(progress) >= placed[0], 'no actual progressing project')
    release = min(progress) + RULE['offset_ticks']
    need(release < HORIZON, 'release outside horizon')
    return release


def timing_preflight(result, release, effective_plan):
    """Conservative experiment admission, not a physical feasibility proof.

    Refuse a nominal production window that already misses completion, instead
    of spending the pair on it. This no-assistance model ignores acceleration,
    queue dispatch, resource stalls, route length, reset/ownership and targeting
    delays. The generous 256-unit exit envelope is an explicit diagnostic bound
    for this authored lab, not a learned reach or a universal factory rule.
    """
    side0 = next(s for s in result['sides'] if s['side'] == 0)
    side1 = next(s for s in result['sides'] if s['side'] == 1)
    targets = [j for j in side0['jobs'] if j['definition'] == 'armmex'
               and j['requested_position'] == point(FORWARD)]
    need(len(targets) == 1, 'timing requires unique calibrated target')
    completed = targets[0].get('completed_tick')
    need(type(completed) is int and completed > release and targets[0]['activated']
         and targets[0]['progress'] == 1, 'calibrated unfinished window unavailable')
    need(completion_witness(result, 0, targets[0]), 'target completion lacks exact owned history')
    prepared = effective_plan['sides'][1]['bootstrap_jobs']
    need(prepared and all(s['kind'] == 'build' for s in prepared)
         and any(s['definition'] == 'armlab' for s in prepared), 'prepared calibration factory program unavailable')
    builds = []
    for index, step in enumerate(prepared):
        matches = [j for j in side1['jobs'] if j['job'] == 1000001 + index]
        need(len(matches) == 1, 'prepared opponent dependency job missing or duplicated')
        j = matches[0]
        need(j['definition'] == step['definition'] and j['requested_position'] == step['position'],
             'actual opponent dependency differs from prepared program')
        need(completion_witness(result, 1, j), 'opponent dependency lacks exact completion/activation history')
        builds.append(j)
    need(all(type(j.get('completed_tick')) is int and j['activated'] and j['progress'] == 1 for j in builds),
         'opponent mandatory program did not finish in calibration')
    ready = max(release, max(j['completed_tick'] for j in builds))
    catalog = v2.catalog()
    pawn, factory = catalog['armpw'], catalog['armlab']
    work_ticks = pawn['build_time'] / factory['build_speed'] * 30
    weapon_range = max(w['range'] for w in pawn['simulation']['weapons'])
    travel_ticks = max(0, distance(ENEMY_START, FORWARD) - 256 - weapon_range) / pawn['simulation']['max_speed'] * 30
    nominal = ready + work_ticks + travel_ticks
    need(nominal < completed, 'nominal production/travel misses calibrated unfinished window; refuse pair without retuning')
    return {'release_tick': release, 'dependencies_ready_tick': ready, 'target_completed_tick': completed,
            'nominal_unassisted_production_ticks': work_ticks, 'optimistic_exit_envelope': 256,
            'optimistic_travel_ticks': travel_ticks, 'nominal_first_range_tick': nominal,
            'nominal_no_assist_window_possible': True, 'physical_pressure_proven': False,
            'scope': 'source-valued experiment admission hypothesis; actual pressure still required'}


def completion_witness(result, side, job):
    events = [w['event'] for w in result['construction_trace']['events']
              if w['side'] == side and w['event']['job'] == job['job']]
    witness = dict(project=job['project'], frame=job['frame'])
    placed = [e['tick'] for e in events if isinstance(e['kind'], dict) and e['kind'].get('placed') == witness]
    completed = [e['tick'] for e in events if isinstance(e['kind'], dict)
                 and e['kind'].get('completed') == witness and e['tick'] == job['completed_tick']]
    activated = [e['tick'] for e in events if isinstance(e['kind'], dict)
                 and e['kind'].get('activated') == dict(frame=job['frame'])]
    return bool(len(placed) == len(completed) == 1 and activated
                and placed[0] <= completed[0] <= min(activated))


def derive(prepared, calibration, out):
    prepared, run, out = map(lambda p: Path(p).resolve(), [prepared, calibration, out])
    need(check(prepared) == [], 'registration invalid')
    need((run / 'scenario.json').read_bytes() == (prepared / 'calibration.json').read_bytes(), 'wrong consumed scenario')
    manifest = read(run / 'manifest.json')
    for name, key in [('map', 'map_sha256'), ('catalog', 'catalog_sha256'), ('wind-contract', 'wind_contract_sha256')]:
        rel = 'inputs/' + name + '.json'
        need(sha(run / rel) == sha(prepared / rel) == manifest['effective_plan']['inputs'][key], 'consumed input mismatch')
    release = release_from_result(read(run / 'result.json'))
    feasibility = timing_preflight(read(run / 'result.json'), release, manifest['effective_plan'])
    if out.exists():
        raise FileExistsError(out)
    out.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=out.parent, prefix=out.name + '.partial-') as tmp:
        stage = Path(tmp)
        shutil.copytree(prepared / 'inputs', stage / 'inputs')
        for risk in [False, True]:
            c = case_config(release, risk)
            validate(c, pressure=True)
            (stage / ('pressure-on.json' if risk else 'pressure-off.json')).write_bytes(canonical(c))
        shutil.copyfile(prepared / 'criteria.json', stage / 'criteria.json')
        m = {'format': 'pressure-v4-derived', 'release_tick': release, 'rule': RULE,
             'calibration_feasibility': feasibility,
             'registration_sha256': sha(prepared / 'registration.json'),
             'calibration_result_sha256': sha(run / 'result.json'),
             'calibration_manifest_sha256': sha(run / 'manifest.json'),
             'proposal': PROPOSAL, 'files': inventory(stage), 'status': 'FROZEN_UNQUALIFIED'}
        (stage / 'derived-manifest.json').write_bytes(canonical(m))
        need(check(prepared) == [], 'registration changed during derivation')
        stage.rename(out)
    return m


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('operation', choices=['prepare', 'check', 'derive'])
    parser.add_argument('--out', type=Path)
    parser.add_argument('--prepared', type=Path)
    parser.add_argument('--calibration', type=Path)
    args = parser.parse_args()
    if args.operation == 'prepare':
        result = prepare(args.out)
    elif args.operation == 'derive':
        result = derive(args.prepared, args.calibration, args.out)
    else:
        result = check(args.prepared)
    print(json.dumps(result, indent=2))
    raise SystemExit(1 if args.operation == 'check' and result else 0)
