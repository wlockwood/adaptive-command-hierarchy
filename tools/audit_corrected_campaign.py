"""ACH-1175: read-only audit of a finished cohort-mode hybrid campaign.

Reads retained files only. Never launches a process, edits the campaign, or
infers a value that a file does not record (those stay None / listed unknown).
"""
import argparse
import glob
import hashlib
import json
import math
import os
from pathlib import Path


def read(path):
    with Path(path).open(encoding='utf-8') as stream:
        return json.load(stream)


def sha(path):
    digest = hashlib.sha256()
    with Path(path).open('rb') as stream:
        for block in iter(lambda: stream.read(1 << 20), b''):
            digest.update(block)
    return digest.hexdigest()


def dist(values):
    """Plain summary; an empty or all-unknown list reports count 0, never a made-up zero."""
    values = sorted(v for v in values if isinstance(v, (int, float)) and math.isfinite(v))
    if not values:
        return {'count': 0}

    def q(p):
        return values[min(len(values) - 1, int(p * (len(values) - 1) + 0.5))]
    mean = sum(values) / len(values)
    var = sum((v - mean) ** 2 for v in values) / len(values)
    return {'count': len(values), 'min': values[0], 'p10': q(.1), 'median': q(.5), 'p90': q(.9),
            'max': values[-1], 'mean': mean, 'stddev': math.sqrt(var)}


def jobs_dir(run):
    return Path(run) / 'jobs'


def cohort_integrity(run, plan, state):
    """Independent re-derivation of: one full predeclared cohort per update, no discard."""
    run = Path(run)
    findings = []
    cohorts = {}
    for path in sorted(glob.glob(str(run / 'pipeline' / 'cohorts' / 'cohort-*.json'))):
        doc = read(path)
        cohorts[doc['index']] = doc
    updates = []
    for folder in sorted(glob.glob(str(jobs_dir(run) / 'pipeline-update-*'))):
        result = Path(folder) / 'output' / 'result.json'
        checkpoint = Path(folder) / 'output' / 'checkpoint.json'
        if result.is_file() and checkpoint.is_file():
            updates.append((Path(folder).name, read(result), read(checkpoint)))
    updates.sort(key=lambda row: row[1]['model_version'])
    consumed = 0
    member_attempt_ids = []
    previously_used = set()
    for name, result, checkpoint in updates:
        version = result['model_version']
        index = version - 1
        cohort = cohorts.get(index)
        if cohort is None:
            findings.append({'update': name, 'problem': 'no cohort record', 'cohort_index': index})
            continue
        # used_job_ids is cumulative along the model lineage: this update's own jobs are the new ones.
        everything = checkpoint['used_job_ids']
        if len(everything) != len(set(everything)):
            findings.append({'update': name, 'problem': 'duplicate consumed job'})
        if not previously_used <= set(everything):
            findings.append({'update': name, 'problem': 'lineage lost previously consumed jobs'})
        used = [job for job in everything if job not in previously_used]
        previously_used = set(everything)
        members = {m['member_id']: m for m in cohort['members']}
        seen = set()
        for job in used:
            request = read(run / 'requests' / (job + '.json'))
            member = None
            for candidate in members.values():
                if candidate['seed'] == request['seed'] and candidate['sampler_seed'] == request['sampler_seed']:
                    member = candidate
                    break
            if member is None:
                findings.append({'update': name, 'job': job, 'problem': 'consumed job matches no declared member'})
                continue
            if member['member_id'] in seen:
                findings.append({'update': name, 'job': job, 'problem': 'member consumed twice'})
            seen.add(member['member_id'])
            if Path(request['scenario']).name != Path(member['scenario']).name:
                findings.append({'update': name, 'job': job, 'problem': 'scenario differs from declaration'})
            if request.get('snapshot') and Path(request['snapshot']) != Path(cohort['parent']['snapshot']):
                findings.append({'update': name, 'job': job, 'problem': 'rollout snapshot is not the cohort parent'})
        member_attempt_ids.append(len(used))
        if seen != set(members) or len(used) != len(members):
            findings.append({'update': name, 'problem': 'not exactly the declared member set',
                             'declared': len(members), 'consumed': len(used)})
        if result.get('accepted_episodes') != len(members):
            findings.append({'update': name, 'problem': 'accepted_episodes differs from cohort size'})
        if checkpoint.get('parent_snapshot_sha256') != cohort['parent']['snapshot_sha256']:
            findings.append({'update': name, 'problem': 'update parent differs from cohort parent'})
        consumed += 1
    discarded = state.get('pipeline', {}).get('discarded_experiences')
    return {'cohort_records': len(cohorts), 'updates_with_receipts': len(updates), 'fully_consumed_cohorts': consumed,
            'unconsumed_cohort_indexes': sorted(set(cohorts) - {r['model_version'] - 1 for _, r, _ in updates}),
            'consumed_sizes': dist(member_attempt_ids), 'discarded_experiences_state': discarded,
            'findings': findings, 'ok': not findings and consumed == len(updates) and discarded == 0}


def failed_jobs(state):
    rows = []
    for item in state.get('failed_jobs', []):
        job = item.get('job', {})
        rows.append({'id': job.get('id'), 'kind': job.get('kind'), 'cohort_index': job.get('cohort_index'),
                     'cohort_member': job.get('cohort_member'),
                     'keys': sorted(k for k in item if k != 'job')})
    return rows


def failed_receipts(run, state):
    rows = []
    for item in state.get('failed_jobs', []):
        job_id = item.get('job', {}).get('id')
        final = jobs_dir(run) / str(job_id) / 'final-process.json'
        if final.is_file():
            f = read(final)
            rows.append({'id': job_id, 'status': f.get('status'), 'deadline_reached': f.get('deadline_reached'),
                         'exit_code': f.get('actual_exit_code')})
        else:
            rows.append({'id': job_id, 'status': 'no final receipt'})
    return rows


def update_diagnostics(run):
    rows = []
    unavailable = {}
    for folder in sorted(glob.glob(str(jobs_dir(run) / 'pipeline-update-*'))):
        path = Path(folder) / 'output' / 'result.json'
        if not path.is_file():
            continue
        result = read(path)
        diag = result.get('ppo_diagnostics')
        post = ((diag or {}).get('statistics') or {}).get('post_update') or {}
        for name in (diag or {}).get('unavailable_statistics', []):
            unavailable[name] = unavailable.get(name, 0) + 1
        advantage = ((diag or {}).get('statistics') or {}).get('raw_actor_advantage') or {}
        rows.append({'version': result['model_version'], 'diagnostics_present': diag is not None,
                     'approx_kl': post.get('approx_kl'), 'clip_fraction': post.get('clip_fraction'),
                     'nonfinite': post.get('nonfinite_ratio_count'), 'actor_samples': post.get('actor_sample_count'),
                     'decisions': result.get('decision_count'), 'episodes': result.get('accepted_episodes'),
                     'ticks': result.get('accepted_ticks'),
                     'critic_mse_before': ((diag or {}).get('statistics') or {}).get('critic_mse_before_update'),
                     'advantage_mean': advantage.get('mean'), 'advantage_stddev': advantage.get('stddev')})
    rows.sort(key=lambda r: r['version'])
    return rows, unavailable


def batch_updates(run):
    rows = []
    for folder in sorted(glob.glob(str(Path(run) / 'batch' / 'batches' / 'batch-*'))):
        report = Path(folder) / 'learning-000' / 'report.json'
        log = Path(folder) / 'learning-000' / 'training.jsonl'
        if not (report.is_file() and log.is_file()):
            continue
        r = read(report)
        lines = [json.loads(line) for line in log.read_text(encoding='utf-8').splitlines() if line.strip()]
        first = lines[0]
        ppo = ((first.get('diagnostics') or {}).get('ppo')) or {}
        post = ppo.get('post_update') or {}
        rows.append({'batch': Path(folder).name, 'completed_episodes': r['completed_episodes'],
                     'train_episodes': first.get('train_episodes'), 'development_episodes': first.get('development_episodes'),
                     'iterations': r['completed_iterations'], 'native_ticks': r['native_ticks'],
                     'train_rollout_score_before_update': r.get('best_train_rollout_score_before_update'),
                     'development_score': first.get('development_score'),
                     'development_success_rate': first.get('development_success_rate'),
                     'approx_kl': post.get('approx_kl'), 'clip_fraction': post.get('clip_fraction'),
                     'incumbent_changed': first.get('incumbent_changed')})
    return rows


def army_bin(count):
    if count is None:
        return None
    return '1-3' if count <= 3 else '4-20' if count <= 20 else '21-100' if count <= 100 else '>100'


def panel_strata(run):
    manifest = read(Path(run) / 'panel' / 'manifest.json')
    strata = {}
    for position, case in enumerate(manifest['cases']):
        # Registry ids are manifest positions (train 0..23 then development 24..31), not file stems.
        name = 'case-%04d' % position
        scenario = read(Path(run) / 'panel' / case['file'])
        own = (case.get('mobile_counts') or [None])[0]
        strata[name] = {'mission': None, 'factions': case.get('factions'), 'regime': case.get('regime'),
                        'terrain': case.get('terrain'), 'army': army_bin(own), 'own_units': own,
                        'enemy_units': (case.get('mobile_counts') or [None, None])[1]}
    return strata


def candidates(registry):
    return list(registry['candidates'].values())


def curve(registry, branch):
    rows = []
    panel = set(registry['panel_ids'])
    for c in sorted((c for c in candidates(registry) if c['branch'] == branch), key=lambda c: c['version']):
        results = c.get('results', {})
        scores = [results[k]['score'] for k in sorted(results)]
        rows.append({'version': c['version'], 'id': c['id'][:12], 'status': c['status'],
                     'complete': set(results) == panel, 'cases': len(results),
                     'mean_score': c.get('mean_score'),
                     'success_rate': (sum(1 for k in results if results[k].get('success')) / len(results)) if results else None,
                     'min_case': min(scores) if scores else None})
    return rows


def find(registry, branch, version):
    for c in candidates(registry):
        if c['branch'] == branch and c['version'] == version:
            return c
    return None


def with_missions(strata, registry):
    """Mission comes from the evaluation's own recorded requested_mission (not inferred)."""
    out = {k: dict(v) for k, v in strata.items()}
    for c in candidates(registry):
        for case, result in c.get('results', {}).items():
            mission = result.get('requested_mission')
            if mission is not None and case in out:
                out[case]['mission'] = mission
    return out


def flip_attribution(registry):
    """How much of the curve's movement is whole-case success flips (about 1000 points each)?"""
    panel = set(registry['panel_ids'])
    out = {}
    for branch in ('pipeline', 'batch'):
        versions = sorted((c for c in candidates(registry) if c['branch'] == branch and set(c.get('results', {})) == panel),
                          key=lambda c: c['version'])
        total_abs = flip_abs = 0.0
        flips_by_case = {}
        steps = 0
        for a, b in zip(versions, versions[1:]):
            steps += 1
            for case in panel:
                ra, rb = a['results'][case], b['results'][case]
                delta = abs(rb['score'] - ra['score'])
                total_abs += delta
                if bool(ra.get('success')) != bool(rb.get('success')):
                    flip_abs += delta
                    flips_by_case[case] = flips_by_case.get(case, 0) + 1
        ranked = sorted(flips_by_case.items(), key=lambda kv: -kv[1])
        out[branch] = {'adjacent_steps': steps, 'share_of_absolute_score_movement_from_success_flips': flip_abs / total_abs if total_abs else None,
                       'cases_that_ever_flip': len(flips_by_case), 'total_flip_events': sum(flips_by_case.values()),
                       'top_flipping_cases': ranked[:8],
                       'flip_events_in_top_5_cases': sum(v for _, v in ranked[:5])}
    return out


def paired(registry, strata, a, b):
    """Case-wise delta b - a over cases both evaluated."""
    rows = []
    for case in sorted(set(a['results']) & set(b['results'])):
        ra, rb = a['results'][case], b['results'][case]
        rows.append({'case': case, 'a': ra['score'], 'b': rb['score'], 'delta': rb['score'] - ra['score'],
                     'a_success': bool(ra.get('success')), 'b_success': bool(rb.get('success')),
                     **{k: strata.get(case, {}).get(k) for k in ('mission', 'army', 'regime')}})
    deltas = [r['delta'] for r in rows]
    by = {}
    for key in ('mission', 'army', 'regime'):
        groups = {}
        for r in rows:
            groups.setdefault(str(r[key]), []).append(r)
        by[key] = {g: {'cases': len(v), 'mean_delta': sum(x['delta'] for x in v) / len(v),
                       'a_success': sum(x['a_success'] for x in v), 'b_success': sum(x['b_success'] for x in v)}
                   for g, v in sorted(groups.items())}
    gained = sum(1 for r in rows if r['b_success'] and not r['a_success'])
    lost = sum(1 for r in rows if r['a_success'] and not r['b_success'])
    return {'cases': len(rows), 'mean_delta': sum(deltas) / len(deltas) if deltas else None,
            'improved': sum(1 for d in deltas if d > 1e-9), 'worsened': sum(1 for d in deltas if d < -1e-9),
            'success_gained': gained, 'success_lost': lost, 'by_stratum': by,
            'largest_gains': sorted(rows, key=lambda r: -r['delta'])[:3],
            'largest_losses': sorted(rows, key=lambda r: r['delta'])[:3]}


def instability(points):
    """Adjacent-version swings of a mean-score curve; sign changes are direction reversals."""
    scores = [p['mean_score'] for p in points if p['complete'] and p['mean_score'] is not None]
    steps = [b - a for a, b in zip(scores, scores[1:])]
    reversals = sum(1 for a, b in zip(steps, steps[1:]) if a * b < 0)
    return {'evaluated': len(scores), 'step_abs': dist([abs(s) for s in steps]), 'direction_reversals': reversals,
            'reversal_rate': (reversals / (len(steps) - 1)) if len(steps) > 1 else None}


def saturation(registry, ids):
    """Cases at the success ceiling for every named actor (nothing left to teach) or never solved."""
    panel = sorted(registry['panel_ids'])
    always, never = [], []
    for case in panel:
        flags = [bool(c['results'][case].get('success')) for c in ids if case in c['results']]
        if flags and all(flags):
            always.append(case)
        if flags and not any(flags):
            never.append(case)
    return {'panel_cases': len(panel), 'solved_by_all_named_actors': len(always), 'solved_by_none': never}


def parameter_drift(run, registry):
    """Relative L2 movement of the actor parameters, to size a matched null perturbation."""
    def vector(c):
        path = Path(c['actor'])
        if not path.is_file():
            path = Path(run) / 'candidates' / c['id'] / 'actor.json'
        return read(path)['parameters']

    def rel(a, b):
        num = math.sqrt(sum((x - y) ** 2 for x, y in zip(a, b)))
        den = math.sqrt(sum(x * x for x in a)) or 1.0
        return num / den
    out = {}
    versions = sorted((c for c in candidates(registry) if c['branch'] == 'pipeline'), key=lambda c: c['version'])
    vectors = {c['version']: vector(c) for c in versions}
    steps = [rel(vectors[a['version']], vectors[b['version']]) for a, b in zip(versions, versions[1:])]
    out['pipeline_adjacent_relative_l2'] = dist(steps)
    base = vectors[0]
    out['relative_l2_from_initializer'] = {str(v): rel(base, vectors[v]) for v in (9, 24, 72, 142) if v in vectors}
    out['parameter_count'] = len(base)
    return out


def telemetry(state):
    idle = state.get('pipeline_idle', {})
    slot = idle.get('slot_seconds', {})
    busy = idle.get('busy_slot_seconds')
    idle_total = sum(v for v in slot.values() if isinstance(v, (int, float)))
    resources = state.get('native_resources', {})
    return {'pipeline_idle_slot_seconds': slot, 'pipeline_busy_slot_seconds': busy,
            'pipeline_idle_fraction_of_accounted_slot_time': (idle_total / (idle_total + busy)) if busy is not None and idle_total + busy else None,
            'native_resources': resources,
            'pipeline_cpu_per_wall': (resources.get('pipeline', {}).get('cpu_seconds') / resources['pipeline']['wall_seconds']) if resources.get('pipeline', {}).get('wall_seconds') else None,
            'batch_cpu_per_wall': (resources.get('batch', {}).get('cpu_seconds') / resources['batch']['wall_seconds']) if resources.get('batch', {}).get('wall_seconds') else None}


def audit(run):
    run = Path(run)
    plan = read(run / 'plan.json')
    state = read(run / 'state.json')
    registry = read(run / 'registry.json')
    registry_for_strata = registry
    strata = with_missions(panel_strata(run), registry_for_strata)
    diag_rows, unavailable = update_diagnostics(run)
    batch_rows = batch_updates(run)
    init_batch, init_pipe = find(registry, 'batch', 0), find(registry, 'pipeline', 0)
    pipe_complete = [c for c in candidates(registry) if c['branch'] == 'pipeline' and set(c.get('results', {})) == set(registry['panel_ids'])]
    batch_complete = [c for c in candidates(registry) if c['branch'] == 'batch' and set(c.get('results', {})) == set(registry['panel_ids'])]
    best_pipe = max(pipe_complete, key=lambda c: c['mean_score'])
    late_pipe = max(pipe_complete, key=lambda c: c['version'])
    best_batch = max(batch_complete, key=lambda c: c['mean_score'])
    named = {'initializer_batch_v0': init_batch, 'initializer_pipeline_v0': init_pipe, 'best_pipeline': best_pipe,
             'late_pipeline': late_pipe, 'best_batch': best_batch}
    pipe_curve, batch_curve = curve(registry, 'pipeline'), curve(registry, 'batch')
    committed = sum(r['completed_episodes'] for r in batch_rows)
    return {
        'schema_version': 1, 'run': str(run), 'read_only': True,
        'plan': {'plan_sha256_matches_state': sha(run / 'plan.json') == state.get('plan_sha256'),
                 'stage': state.get('stage'), 'stop_reason': state.get('stop_reason'),
                 'sampling': plan.get('pipeline_sampling') or plan.get('sampling'),
                 'sampling_temperature': plan.get('sampling_temperature')},
        'cohort_integrity': cohort_integrity(run, plan, state),
        'failed_jobs': failed_jobs(state), 'failed_job_receipts': failed_receipts(run, state),
        'episode_accounting': {
            'batch_updates': len(batch_rows),
            'batch_total_episodes_recorded': committed,
            'batch_train_episodes_recorded': sum(r['train_episodes'] or 0 for r in batch_rows),
            'batch_development_episodes_recorded': sum(r['development_episodes'] or 0 for r in batch_rows),
            'pipeline_updates': len(diag_rows), 'pipeline_ppo_episodes': sum(r['episodes'] or 0 for r in diag_rows),
            'pipeline_evaluation_calls_retained': len(glob.glob(str(jobs_dir(run) / 'pipeline-evaluate-*'))),
            'batch_evaluation_calls_retained': len(glob.glob(str(jobs_dir(run) / 'batch-evaluate-*'))),
            'note': 'total_episodes (256/batch) is the recorded committed count; train_episodes (96) is the sampled set the PPO update '
                    'uses. The retained fields do not state how the other 128 per batch are composed: unknown.'},
        'diagnostics': {
            'pipeline_update_rows': len(diag_rows),
            'pipeline_with_actual_diagnostics': sum(1 for r in diag_rows if r['diagnostics_present']),
            'pipeline_approx_kl': dist([r['approx_kl'] for r in diag_rows]),
            'pipeline_clip_fraction': dist([r['clip_fraction'] for r in diag_rows]),
            'pipeline_nonfinite_ratio_total': sum(r['nonfinite'] or 0 for r in diag_rows),
            'pipeline_critic_mse_before': dist([r['critic_mse_before'] for r in diag_rows]),
            'pipeline_advantage_stddev': dist([r['advantage_stddev'] for r in diag_rows]),
            'unavailable_statistics_by_update_count': unavailable,
            'batch_approx_kl': dist([r['approx_kl'] for r in batch_rows]),
            'batch_clip_fraction': dist([r['clip_fraction'] for r in batch_rows]),
            'batch_rows_with_diagnostics': sum(1 for r in batch_rows if r['approx_kl'] is not None)},
        'curves': {'pipeline': pipe_curve, 'batch': batch_curve},
        'instability': {'pipeline': instability(pipe_curve), 'batch': instability(batch_curve)},
        'named_actors': {k: {'id': v['id'][:12], 'branch': v['branch'], 'version': v['version'],
                             'mean_score': v['mean_score'],
                             'success_rate': sum(1 for r in v['results'].values() if r.get('success')) / len(v['results'])}
                         for k, v in named.items()},
        'paired_on_exposed_panel': {
            'best_pipeline_vs_initializer': paired(registry, strata, init_pipe, best_pipe),
            'late_pipeline_vs_initializer': paired(registry, strata, init_pipe, late_pipe),
            'late_pipeline_vs_best_pipeline': paired(registry, strata, best_pipe, late_pipe),
            'best_batch_vs_initializer': paired(registry, strata, init_batch, best_batch)},
        'flip_attribution': flip_attribution(registry),
        'parameter_drift': parameter_drift(run, registry),
        'strata_counts': {k: {str(g): sum(1 for v in strata.values() if str(v[k]) == str(g)) for g in sorted({str(v[k]) for v in strata.values()})}
                          for k in ('mission', 'army', 'regime')},
        'saturation': saturation(registry, [init_pipe, best_pipe, late_pipe, best_batch]),
        'telemetry': telemetry(state),
        'caveats': [
            'every comparison uses the 32 selection cases that also steered candidate selection (exposed); no held-out claim',
            'cohort fix and temperature 4 -> 1 changed together; causation of any change cannot be attributed to either',
            'one campaign, one seed; no confidence interval is claimed',
            'unavailable PPO statistics (listed) stay unknown'],
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--run', type=Path, required=True)
    parser.add_argument('--out', type=Path, required=True)
    args = parser.parse_args()
    result = audit(args.run)
    args.out.parent.mkdir(parents=True, exist_ok=True)
    stage = args.out.with_name(args.out.name + '.tmp')
    stage.write_text(json.dumps(result, indent=2, sort_keys=True) + '\n', encoding='utf-8')
    os.replace(stage, args.out)
    print(json.dumps({'ok': result['cohort_integrity']['ok'], 'out': str(args.out)}))


if __name__ == '__main__':
    main()
