"""ACH-1018 phase 0: fixed-plan controls on the 36 exposed cells (no held-out).

Runs the frozen ACH-1009 runner in compact mode with each scripted platoon policy
(coordinated heuristic, direct, pincer, screen, regroup) so we can see whether the
plans the learned policy never selects are viable at all.
"""
import concurrent.futures, json, subprocess, sys, time, hashlib
from pathlib import Path

import sys
sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from _ach_paths import code_root
ROOT = code_root(__file__)
OUT = Path(__file__).resolve().parent / 'fixed'
BUNDLE = ROOT / 'examples/bar-diverse-platoons'
RUNNER = ROOT / 'runs/ach-1009/frozen/ach-runner.exe'
RUNNER_SHA = 'b7a009f719d558428cf41f0742d315ec5b6d8754261a99cebfa4ad7de5485889'
POLICIES = ['coordinated', 'direct', 'pincer', 'screen', 'regroup']
MANIFEST = json.loads((BUNDLE / 'split-manifest.json').read_text(encoding='utf-8'))


def sha(p): return hashlib.sha256(Path(p).read_bytes()).hexdigest()


def cells():
    out = []
    for s in MANIFEST['scenarios']:
        if s['partition'] in ('training', 'regression', 'diagnostic'):
            for seed in s['seeds']:
                out.append((s['partition'], BUNDLE / s['path'], seed))
    for g in MANIFEST['existing_guards']:
        for seed in g['seeds']:
            out.append(('existing_guard', (BUNDLE / g['path']).resolve(), seed))
    return out


def run(job):
    policy, partition, path, seed = job
    dest = OUT / policy / f'{path.stem}-{seed}'
    argv = [str(RUNNER), '--scenario', str(path), '--seed', str(seed), '--platoon-policy', policy,
            '--learner-side', '0', '--evidence', 'metrics', '--out', str(dest)]
    proc = subprocess.run(argv, cwd=ROOT, capture_output=True, text=True)
    row = dict(policy=policy, partition=partition, case=f'{path.stem}-{seed}', exit=proc.returncode)
    if proc.returncode == 0:
        m = json.loads((dest / 'metrics.json').read_text(encoding='utf-8'))
        own = next(o for o in m['summary']['outcomes'] if o['side'] == 0)
        row.update(mission=own['mission'], goal=own['success'], actor=own['actor_completed'] and own['actor_status'] == 'completed',
                   losses=own['losses'], tick=m['objective_success_ticks'][0], ticks=m['summary']['ticks'],
                   rejected=m['summary']['rejected'], disagree=m['summary']['completion_disagreements'],
                   applied=m['configuration']['bots'][0]['platoon_policy'])
    else:
        row['stderr'] = proc.stderr[-300:]
    return row


if __name__ == '__main__':
    assert sha(RUNNER) == RUNNER_SHA
    cs = cells()
    assert len(cs) == 36, len(cs)
    jobs = [(p, part, path, seed) for p in POLICIES for part, path, seed in cs]
    started = time.monotonic()
    with concurrent.futures.ThreadPoolExecutor(max_workers=8) as pool:
        rows = list(pool.map(run, jobs))
    OUT.mkdir(parents=True, exist_ok=True)
    (OUT / 'results.json').write_text(json.dumps(rows, indent=1), encoding='utf-8')
    print('jobs', len(rows), 'seconds', round(time.monotonic() - started, 1), 'nonzero exits', sum(r['exit'] != 0 for r in rows))
