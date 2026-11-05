"""Read-only learned-actor selection for new sessions, never production promotion."""
import hashlib
import json
import math
import time
from pathlib import Path

FEATURES = 'ach-platoon-features-v3'
ACTIONS = ['direct', 'screen', 'pincer', 'regroup']


def read(path):
    return json.loads(Path(path).read_text(encoding='utf-8-sig'))


def sha(path):
    digest = hashlib.sha256()
    with Path(path).open('rb') as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b''):
            digest.update(chunk)
    return digest.hexdigest()


def validate_actor(actor, contract=None):
    if not isinstance(actor, dict) or actor.get('schema_version') != 1 or actor.get('feature_schema') != FEATURES:
        raise ValueError('incompatible actor feature schema')
    inputs, actions, hidden = actor.get('input_names'), actor.get('action_names'), actor.get('hidden')
    if not isinstance(inputs, list) or not inputs or any(not isinstance(x, str) or not x for x in inputs) or len(set(inputs)) != len(inputs):
        raise ValueError('invalid actor input names')
    if actions != ACTIONS or type(hidden) is not int or not 1 <= hidden <= 256:
        raise ValueError('incompatible actor architecture')
    parameters = actor.get('parameters')
    expected = len(inputs) * hidden + hidden + hidden * len(actions) + len(actions)
    if not isinstance(parameters, list) or len(parameters) != expected or any(type(x) not in (int, float) or not math.isfinite(x) for x in parameters):
        raise ValueError('invalid actor parameters')
    for key, expected_value in (contract or {}).items():
        if actor.get(key) != expected_value:
            raise ValueError('actor differs from prepared contract: ' + key)
    return actor


def panel_identity(plan):
    rows = []
    for row in plan['panel']:
        path = Path(row['scenario'])
        case = read(path)
        resolve = lambda value: (path.parent / value).resolve() if not Path(value).is_absolute() else Path(value)
        rows.append(dict(id=row['id'], seed=row['seed'], scenario_sha256=sha(path),
                         map_sha256=sha(resolve(case['map_path'])), catalog_sha256=sha(resolve(case['catalog_path']))))
    return hashlib.sha256(json.dumps(rows, sort_keys=True, separators=(',', ':')).encode()).hexdigest()


def expected_identities(profile):
    return dict(trainer_sha256=sha(profile['trainer']), catalog_sha256=sha(profile['catalog']),
                feature_identity=FEATURES, reward_identity='resource_value_v1')


def identities_for_run(root, plan):
    values = dict(plan.get('identities', {}))
    if 'trainer_sha256' not in values:
        values['trainer_sha256'] = sha(plan['trainer'])
    if 'catalog_sha256' not in values:
        batch = read(root / 'batch/plan.json')
        values['catalog_sha256'] = sha(batch['catalog'])
    values.setdefault('feature_identity', FEATURES)
    values.setdefault('reward_identity', 'resource_value_v1')
    if sha(plan['trainer'])!=values['trainer_sha256']:
        raise ValueError('source trainer identity changed')
    first=read(plan['panel'][0]['scenario']);case=Path(plan['panel'][0]['scenario'])
    catalog=Path(first['catalog_path'])
    if not catalog.is_absolute():catalog=case.parent/catalog
    if sha(catalog)!=values['catalog_sha256']:
        raise ValueError('source catalog identity changed')
    return values


def validate_evidence(candidate,panel):
    ids=[row['id']for row in panel]
    identity=hashlib.sha256(json.dumps([candidate['branch'],candidate['version']],ensure_ascii=True).encode()).hexdigest()
    if candidate.get('id')!=identity or set(candidate.get('results',{}))!=set(ids):
        raise ValueError('invalid published candidate identity/coverage')
    score=candidate.get('mean_score')
    if type(score)not in(int,float)or not math.isfinite(score):raise ValueError('invalid candidate score')
    scores=[]
    for row in panel:
        result=candidate['results'][row['id']]
        if(result.get('policy_sha256')!=candidate['actor_sha256']or result.get('seed')!=row['seed']
           or result.get('reward_profile')!='resource_value_v1'or result.get('side')!=0
           or result.get('resource_valid')is not True or result.get('outcome_valid')is not True
           or type(result.get('success'))is not bool
           or type(result.get('score'))not in(int,float)or not math.isfinite(result['score'])):
            raise ValueError('invalid candidate evaluation evidence')
        scores.append(result['score'])
    if not math.isclose(math.fsum(x/len(ids)for x in scores),score,rel_tol=1e-12,abs_tol=1e-9):
        raise ValueError('candidate mean does not match evidence')


def _result(candidate, root, timestamp, panel_key, mode='warm_start'):
    return dict(mode=mode, optimizer_state='fresh', source_campaign=str(root), source_checkpoint=candidate.get('checkpoint'),
                actor_path=candidate['actor'], actor_sha256=candidate['actor_sha256'], branch=candidate.get('branch'),
                version=candidate.get('version'), candidate_id=candidate.get('id'), panel_identity=panel_key,
                mean_score=candidate.get('mean_score'), completed_utc=timestamp)


def learned_candidate(candidate,plan):
    if candidate.get('version',-1)>0:return True
    return(candidate.get('version')==0 and plan.get('source_selection',{}).get('mode')in('warm_start','explicit_warm_start')
           and candidate.get('actor_sha256')==plan.get('initial_policy_sha256'))


def _candidates(root, profile):
    plan, state = read(root / 'plan.json'), read(root / 'state.json')
    if state.get('plan_sha256') != sha(root / 'plan.json'):
        raise ValueError('source plan changed: ' + str(root))
    if state.get('stage') != 'stopped' or plan.get('role', 'training') != 'training':
        return []
    if plan.get('deadline_epoch',0)>time.time() and state.get('stop_reason')not in('deadline','completed','expired','finished'):
        return []
    for filename,digest in plan.get('frozen_sha256',{}).items():
        if sha(filename)!=digest:raise ValueError('frozen source input changed: '+filename)
    expected = expected_identities(profile)
    if identities_for_run(root, plan) != expected:
        return []
    registry = read(root / 'registry.json')
    ids = [row['id'] for row in plan['panel']]
    if registry.get('panel_ids') != ids:
        raise ValueError('source panel identities changed')
    fingerprint = panel_identity(plan)
    output = []
    for c in registry['candidates'].values():
        if c.get('status') != 'qualified' or not learned_candidate(c,plan):
            continue
        validate_evidence(c,plan['panel'])
        actor = Path(c['actor'])
        # Missing retired weights are unavailable, not an excuse to use an initializer.
        if not actor.is_file():
            continue
        if sha(actor) != c['actor_sha256']:
            raise ValueError('candidate actor hash changed')
        validate_actor(read(actor), profile.get('actor_contract'))
        output.append(_result(c, root, plan['created_utc'], fingerprint))
    return output


def select_source(profile, prepared_dir, *, source_model=None, baseline=False):
    if source_model is not None and baseline:
        raise ValueError('choose an explicit model or original baseline, not both')
    if source_model is not None or baseline:
        path = Path(source_model if source_model is not None else profile['baseline_actor']).resolve()
        actor = validate_actor(read(path), profile.get('actor_contract'))
        return dict(mode='explicit_warm_start' if source_model is not None else 'baseline', optimizer_state='fresh',
                    actor_path=str(path), actor_sha256=sha(path), actor=actor, source_campaign=None,
                    source_checkpoint=None, candidate_id=None, branch=None, version=None, panel_identity=None)
    roots, history_known = set(), False
    for lineage in [Path(prepared_dir), *(Path(p) for p in profile.get('lineage_prepared_dirs', []))]:
        for receipt in (lineage / 'launches').glob('*/launch.json'):
            launch = read(receipt)
            if launch.get('role', 'training') != 'training':
                continue
            history_known = True
            roots.add(Path(launch['output']).resolve())
    available = []
    errors = []
    for root in sorted(roots):
        if not (root / 'state.json').is_file():
            continue
        try:
            available.extend(_candidates(root, profile))
        except (OSError, ValueError, KeyError, TypeError) as error:
            errors.append(str(error))
    history = Path(profile.get('history_root', Path(prepared_dir).parent / 'training-history'))
    if history.exists():
        # Import lazily; readiness remains usable before any archives exist.
        from training_history import archive_candidates
        expected = expected_identities(profile)
        archive_errors=[]
        archived=archive_candidates(history,errors=archive_errors)
        # A shared archive can contain other profiles. Only recorded launch
        # lineage makes history known; unrelated or corrupt foreign entries
        # must not prevent a genuine first initialization.
        if roots:errors.extend(x['reason']for x in archive_errors)
        for c in archived:
            if Path(c['run']).resolve()not in roots:continue
            history_known = True
            archived_plan=read(Path(c['archive'])/'evidence/plan.json')
            if c.get('role', 'training') != 'training' or c.get('status') != 'qualified' or not learned_candidate(c,archived_plan):
                continue
            if any(c.get(k) != v for k, v in expected.items()):
                continue
            validate_evidence(c,c['panel_rows'])
            actor_path = Path(c['actor'])
            if not actor_path.is_file() or sha(actor_path) != c['actor_sha256']:
                raise ValueError('archived learned actor missing or changed')
            validate_actor(read(actor_path), profile.get('actor_contract'))
            available.append(_result(c, c['run'], c['completed_utc'], c['panel_identity']))
    if not available:
        if history_known:
            raise ValueError('known history has no compatible available evaluated learned model; ' + '; '.join(errors))
        if profile.get('baseline_actor'):
            result = select_source(profile, prepared_dir, baseline=True)
            result['mode'] = 'first_initialization'
            return result
        raise ValueError('no learned history or configured baseline; choose --source-model explicitly')
    session_key=lambda c:(c['completed_utc'],c['source_campaign'])
    latest = max(session_key(c) for c in available)
    finalists = [c for c in available if session_key(c) == latest]
    winner = sorted(finalists, key=lambda c: (-c['mean_score'], c['actor_sha256']))[0]
    winner['actor'] = validate_actor(read(winner['actor_path']), profile.get('actor_contract'))
    winner['reason'] = 'best complete-panel learned actor in latest compatible completed lineage session'
    if errors:winner['history_warnings']=errors
    return winner
