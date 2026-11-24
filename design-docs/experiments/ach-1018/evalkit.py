"""Shared evaluation helpers for ACH-1018 (frozen runner, compact metrics, trainer-equivalent gates)."""
import concurrent.futures, hashlib, json, shutil, subprocess, tempfile
from pathlib import Path

import sys
sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from _ach_paths import code_root
ROOT = code_root(__file__)
RUNNER = ROOT / 'runs/ach-1009/frozen/ach-runner.exe'
RUNNER_SHA = 'b7a009f719d558428cf41f0742d315ec5b6d8754261a99cebfa4ad7de5485889'
H2 = ROOT / 'examples/bar-headroom-platoons'
DIV = ROOT / 'examples/bar-diverse-platoons'
SRC = ROOT / 'examples/bar-diverse-platoon-sources'
W_PATH = ROOT / 'models/platoon/safe-tempo-review-2026-10-21.json'
S_PATH = ROOT / 'models/platoon/diverse-review-2026-10-22.json'
SCRATCH = Path(tempfile.gettempdir()) / 'ach1018-scratch'
MANIFEST = json.loads((H2 / 'split-manifest.json').read_text(encoding='utf-8'))


def sha(p):
    return hashlib.sha256(Path(p).read_bytes()).hexdigest()


def cells(partitions):
    """partitions: any of d2_train, d2_dev, r2, guard_train, guard_dev. Returns (partition, path, seed)."""
    out = []
    for r in MANIFEST['scenarios']:
        if r['partition'] in partitions:
            for seed in r['seeds']:
                out.append((r['partition'], H2 / r['path'], seed))
    idx = json.loads((SRC / 'source-index.json').read_text(encoding='utf-8'))
    if 'guard_train' in partitions:
        out += [('guard_train', SRC / p, s) for p in idx['train'] for s in idx['seeds']]
    if 'guard_dev' in partitions:
        out += [('guard_dev', SRC / p, s) for p in idx['development'] for s in idx['development_seeds']]
    return out


def case_name(path, seed):
    return f'{Path(path).stem}-{seed}'


def run_one(job):
    """job: dict(model=path|None, policy=str|None, path, seed, partition, trace=False, keep=None)."""
    path, seed = Path(job['path']), job['seed']
    SCRATCH.mkdir(parents=True, exist_ok=True)
    scenario = path
    tmp = None
    if job.get('trace'):
        s = json.loads(path.read_text(encoding='utf-8'))
        s['bots'][0]['policy_trace'] = True
        s['catalog_path'] = str((path.parent / s['catalog_path']).resolve())
        s['map_path'] = str((path.parent / s['map_path']).resolve())
        tmp = Path(tempfile.mkdtemp(dir=SCRATCH))
        scenario = tmp / 's.json'
        scenario.write_text(json.dumps(s), encoding='utf-8')
    dest = Path(tempfile.mkdtemp(dir=SCRATCH)) / 'o'
    argv = [str(RUNNER), '--scenario', str(scenario), '--seed', str(seed), '--learner-side', '0',
            '--evidence', 'full' if job.get('trace') else 'metrics', '--out', str(dest)]
    if job.get('model'):
        argv += ['--platoon-model', str(job['model'])]
    else:
        argv += ['--platoon-policy', job['policy']]
    proc = subprocess.run(argv, cwd=ROOT, capture_output=True, text=True)
    row = dict(case=case_name(path, seed), partition=job['partition'], seed=seed, exit=proc.returncode)
    try:
        if proc.returncode != 0:
            row['stderr'] = proc.stderr[-300:]
            return row
        mf = dest / ('summary.json' if job.get('trace') else 'metrics.json')
        data = json.loads(mf.read_text(encoding='utf-8'))
        summary = data if job.get('trace') else data['summary']
        own = next(o for o in summary['outcomes'] if o['side'] == 0)
        if job.get('trace'):
            tick = None  # full evidence carries no first-success clock; traces are for decisions only
        else:
            tick = data['objective_success_ticks'][0]
        row.update(mission=own['mission'], goal=bool(own['success']),
                   actor=bool(own['actor_completed'] and own['actor_status'] == 'completed'),
                   losses=own['losses'], tick=tick, ticks=summary['ticks'],
                   rejected=summary['rejected'], disagree=summary['completion_disagreements'],
                   final_hash=data.get('final_state_hash'))
        if job.get('trace') and job.get('collect'):
            row['decisions'] = job['collect'](dest)
    finally:
        shutil.rmtree(dest.parent, ignore_errors=True)
        if tmp:
            shutil.rmtree(tmp, ignore_errors=True)
    return row


def run_jobs(jobs, workers=12):
    with concurrent.futures.ThreadPoolExecutor(max_workers=workers) as pool:
        return list(pool.map(run_one, jobs))


def deadline_of(path):
    s = json.loads(Path(path).read_text(encoding='utf-8'))
    return min(s['bots'][0]['deadline'], s['bots'][0]['expires'])


def gates_ok(row, deadline):
    """Trainer-equivalent per-case gates (goal, actor, rejects, disagreement, clock/duration)."""
    if row.get('exit') != 0:
        return False
    ok = row['goal'] and row['actor'] and row['rejected'] == 0 and row['disagree'] == 0
    if row['mission'] in ('raid', 'withdraw'):
        ok = ok and isinstance(row['tick'], int) and 0 <= row['tick'] <= min(deadline, row['ticks'])
    else:
        ok = ok and row['ticks'] >= deadline
    return bool(ok)


def timing(row, deadline):
    """Raid/Withdraw first-success tick; Defend contributes 0 (as the trainer's clock_timing)."""
    if row['mission'] not in ('raid', 'withdraw'):
        return 0
    return row['tick'] if gates_ok(row, deadline) else 10**9


def constraint_key(rows, caps, deadlines):
    """(case_violations, excess_loss_units, casualty_violating_cases, timing) vs per-case caps."""
    v = e = c = t = 0
    for r in rows:
        ok = gates_ok(r, deadlines[r['case']])
        v += (not ok)
        excess = max(0, (r.get('losses') or 0) - caps[r['case']])
        e += excess
        c += excess > 0
        t += timing(r, deadlines[r['case']]) if ok else 10**9 if r['mission'] != 'defend' else 0
    return (v, e, c, t)
