"""Read recorded hybrid evidence and create a separate, non-promoting review."""
import argparse
from collections import Counter
from datetime import datetime, timezone
import hashlib
import json
import math
from pathlib import Path

from training_sources import validate_evidence


def digest(path):
    checksum = hashlib.sha256()
    with path.open('rb') as stream:
        for block in iter(lambda: stream.read(1024 * 1024), b''):
            checksum.update(block)
    return checksum.hexdigest()


def number(value):
    return type(value) in (int, float) and math.isfinite(value)


def build_review(run):
    """Never writes to run; missing or invalid records become explicit unknowns."""
    run = Path(run).resolve()
    warnings, sources = [], {}

    def read(name):
        path = run / name
        try:
            raw = path.read_bytes()
            value = json.loads(raw, parse_constant=lambda x: (_ for _ in ()).throw(ValueError(x)))
            if not isinstance(value, dict):
                raise ValueError('expected JSON object')
            sources[name] = hashlib.sha256(raw).hexdigest()
            return value
        except (OSError, ValueError, TypeError) as error:
            warnings.append(f'{name}: {type(error).__name__}: {error}')
            return {}

    plan, state, status, registry, batch = [read(name) for name in
        ('plan.json', 'state.json', 'status.json', 'registry.json', 'batch/state.json')]

    def verify(path, expected):
        if not isinstance(path, str) or not isinstance(expected, str):
            return 'unknown'
        try:
            target = Path(path)
            if not target.is_absolute():
                target = run / target
            target = target.resolve()
            if not target.is_relative_to(run):
                return 'outside_run_not_read'
            return 'matched' if digest(target) == expected else 'mismatch'
        except (OSError, ValueError):
            return 'missing_or_unreadable'

    frozen = plan.get('frozen_sha256')
    frozen_checks = {str(p): verify(p, h) for p, h in frozen.items()} if isinstance(frozen, dict) else {}
    plan_match = (sources.get('plan.json') == state.get('plan_sha256')) if sources.get('plan.json') and state.get('plan_sha256') else None
    panel = plan.get('panel')
    panel_valid = (isinstance(panel, list) and bool(panel) and
                   all(isinstance(row, dict) and isinstance(row.get('id'), str) for row in panel))
    panel_ids = [row['id'] for row in panel] if panel_valid else []
    panel_valid = panel_valid and len(set(panel_ids)) == len(panel_ids) and registry.get('panel_ids') == panel_ids
    candidates = registry.get('candidates')
    candidates = candidates if isinstance(candidates, dict) else {}
    qualified, exclusions = [], []
    for candidate_id, candidate in candidates.items():
        if not isinstance(candidate, dict) or candidate.get('status') != 'qualified':
            continue
        try:
            if not panel_valid:
                raise ValueError('plan/registry fixed panel unavailable or inconsistent')
            if plan_match is not True:
                raise ValueError('state plan hash not verified')
            if any(check != 'matched' for check in frozen_checks.values()):
                raise ValueError('registered frozen input hash not matched')
            if candidate_id != candidate.get('id'):
                raise ValueError('registry key differs from candidate identity')
            validate_evidence(candidate, panel)
            if verify(candidate.get('actor'), candidate.get('actor_sha256')) != 'matched':
                raise ValueError('immutable actor bytes unavailable or hash mismatched')
            qualified.append({key: candidate.get(key) for key in
                ('id', 'branch', 'version', 'actor', 'actor_sha256', 'source_actor',
                 'checkpoint', 'checkpoint_sha256', 'source_checkpoint', 'mean_score')})
            qualified[-1]['success_rate'] = sum(candidate['results'][key]['success'] for key in panel_ids) / len(panel_ids)
            qualified[-1]['panel_cases'] = len(panel_ids)
            qualified[-1]['actor_hash_check'] = 'matched'
        except (ValueError, KeyError, TypeError, OverflowError) as error:
            exclusions.append({'id': candidate_id, 'reason': str(error)})
    qualified.sort(key=lambda c: (-c['mean_score'], str(c['id'])))
    initial = [c for c in qualified if c['version'] == 0 and c['actor_sha256'] == plan.get('initial_policy_sha256')]
    learned = [c for c in qualified if type(c['version']) is int and c['version'] > 0]
    best, initializer = next(iter(learned), None), next(iter(initial), None)
    comparison = dict(best_qualified_learned=best, initializer=initializer,
        mean_score_delta=best['mean_score'] - initializer['mean_score'] if best and initializer else None,
        success_rate_delta=best['success_rate'] - initializer['success_rate'] if best and initializer else None,
        qualified_evidence_count=len(qualified), excluded_qualified_candidates=exclusions,
        interpretation='Reused fixed-panel selection evidence only; no held-out, generalization, or promotion conclusion.')

    completed = batch.get('completed')
    completed = completed if isinstance(completed, list) else None

    def total(field):
        if completed is None or any(not isinstance(row, dict) or not number(row.get(field)) for row in completed):
            return None
        return sum(row[field] for row in completed)

    pipeline = state.get('pipeline', status.get('pipeline', {}))
    pipeline = pipeline if isinstance(pipeline, dict) else {}
    failures = state.get('failed_jobs')
    failures = failures if isinstance(failures, list) else None
    failure_summary = []
    for entry in failures or []:
        if not isinstance(entry, dict):
            warnings.append('malformed failed_jobs entry')
            continue
        job, receipt = entry.get('job', {}), entry.get('receipt', {})
        job = job if isinstance(job, dict) else {}
        receipt = receipt if isinstance(receipt, dict) else {}
        failure_summary.append(dict(job_id=job.get('id'), branch=job.get('branch'), kind=job.get('kind'),
            utc=entry.get('utc'), receipt=receipt))
    storage = state.get('storage', status.get('storage'))
    statuses = Counter(c.get('status') if isinstance(c.get('status'), str) else 'unknown'
                       for c in candidates.values() if isinstance(c, dict))
    for key in ('stage', 'stop_reason'):
        if key in state and key in status and state[key] != status[key]:
            warnings.append(f'state/status {key} disagree; state is reported')
    return dict(schema_version=1, generated_utc=datetime.now(timezone.utc).isoformat(), run=str(run),
        stage=state.get('stage', status.get('stage')), stop_reason=state.get('stop_reason', status.get('stop_reason')),
        error=state.get('error'), deadline=plan.get('stop_at'), training_scope=plan.get('training_scope'),
        snapshot_note='Files read independently; running/partial runs are not an atomic snapshot. Null means unknown.',
        learning=dict(batch=dict(completed_batches=len(completed) if completed is not None else None,
            updates=total('iterations'), committed_episodes=total('episodes'), committed_native_ticks=total('native_ticks')),
            pipeline={key: pipeline.get(key) for key in ('version', 'updates', 'used_episodes', 'used_ticks', 'completed_matches', 'discarded_experiences')}),
        global_jobs=dict(completed=state.get('completed_jobs'), failed=len(failures) if failures is not None else status.get('failed_jobs'),
                         failures=failure_summary, disabled=state.get('disabled', status.get('disabled'))),
        candidate_statuses=dict(statuses), fixed_panel=comparison,
        storage_recorded=storage, case_cache_recorded=state.get('case_cache'),
        identities=dict(plan_sha256=sources.get('plan.json'), state_plan_sha256=state.get('plan_sha256'),
            plan_hash_matched=plan_match, registered_frozen_hash_counts=dict(Counter(frozen_checks.values())),
            registered_frozen_checks=frozen_checks, declared_identities=plan.get('identities'),
            selected_model_source_recorded=plan.get('source_selection'),
            initializer_actor_sha256=plan.get('initial_policy_sha256'), input_file_sha256=sources),
        actions=dict(model_promotion=False, source_run_mutated=False), warnings=warnings)


def markdown(review):
    def display(value):
        return 'unknown' if value is None else str(value)
    rows = ['# Hybrid training evidence review', '', f"Run: `{review['run']}`", '',
        f"Stage: **{display(review['stage'])}**; stop reason: **{display(review['stop_reason'])}**.",
        f"Deadline: {display(review['deadline'])}. Scope: {display(review['training_scope'])}.", '', review['snapshot_note'], '']
    for branch, metrics in review['learning'].items():
        rows.append(f"{branch}: " + '; '.join(f'{key}={display(value)}' for key, value in metrics.items()) + '.')
    rows += ['', f"Global jobs: completed={display(review['global_jobs']['completed'])}; failed={display(review['global_jobs']['failed'])}.",
             '', 'Controller error: `' + json.dumps(review['error']) + '`', '']
    comparison = review['fixed_panel']
    for key in ('initializer', 'best_qualified_learned'):
        candidate = comparison[key]
        rows.append(f"{key}: " + ('unknown (no admissible recorded metrics).' if candidate is None else
            f"`{candidate['id']}` ({candidate['branch']} v{candidate['version']}), mean score {candidate['mean_score']}, success rate {candidate['success_rate']}."))
    rows += [f"Mean score delta: {display(comparison['mean_score_delta'])}; success-rate delta: {display(comparison['success_rate_delta'])}.",
             comparison['interpretation'], '', 'Recorded retention/storage: `' + json.dumps(review['storage_recorded'], sort_keys=True) + '`',
             '', f"Plan hash matched: {display(review['identities']['plan_hash_matched'])}. Registered frozen hashes: `{json.dumps(review['identities']['registered_frozen_hash_counts'])}`.",
             'Selected model source (recorded): `' + json.dumps(review['identities']['selected_model_source_recorded'], sort_keys=True) + '`',
             '', 'Candidate actors selected above have matching immutable actor file hashes. Source/checkpoint paths are recorded provenance; this report does not prove process provenance.',
             'No model promotion or source-run mutation performed. Full failures, exclusions, hashes and unknown metrics are in review.json.', '']
    if review['warnings']:
        rows += ['Warnings:', ''] + ['- ' + warning for warning in review['warnings']]
    return '\n'.join(rows) + '\n'


def write_review(run, out):
    run, out = Path(run).resolve(), Path(out).resolve()
    if not run.is_dir():
        raise ValueError('run must be an existing directory')
    if out.is_relative_to(run) or run.is_relative_to(out):
        raise ValueError('output must be separate from source run and its ancestors')
    if out.exists():
        raise FileExistsError('output directory already exists')
    review = build_review(run)
    out.mkdir(parents=True, exist_ok=False)
    (out / 'review.json').write_text(json.dumps(review, indent=2, allow_nan=False) + '\n', encoding='utf-8')
    (out / 'review.md').write_text(markdown(review), encoding='utf-8')
    return review


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--run', type=Path, required=True)
    parser.add_argument('--out', type=Path, required=True, help='new report directory outside run')
    args = parser.parse_args()
    try:
        review = write_review(args.run, args.out)
    except (OSError, ValueError) as error:
        parser.exit(1, f'review-hybrid-training: {error}\n')
    print(f"Review written: {args.out / 'review.md'}; stage={review['stage']}; stop_reason={review['stop_reason']}; warnings={len(review['warnings'])}")


if __name__ == '__main__':
    main()
