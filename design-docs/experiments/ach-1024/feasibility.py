"""Scripted-control feasibility screen for the candidate headroom curriculum.

Only scripted policies run (coordinated, direct, pincer). No learned policy touches any
candidate cell. Results are used solely to confirm a scenario is achievable by at least one
scripted plan before freezing.
"""
import concurrent.futures, json, subprocess, sys
from pathlib import Path

import sys
sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from _ach_paths import code_root
ROOT = code_root(__file__)
RUNNER = ROOT / 'runs/ach-1009/frozen/ach-runner.exe'
cur = Path(sys.argv[1])
out = Path(sys.argv[2])
manifest = json.loads((cur / 'split-manifest.json').read_text(encoding='utf-8'))
jobs = [(p, cur / r['path'], seed, r['partition'])
        for r in manifest['scenarios'] for seed in r['seeds']
        for p in ('coordinated', 'direct', 'pincer')]


def run(job):
    policy, path, seed, part = job
    dest = out / policy / f'{path.stem}-{seed}'
    argv = [str(RUNNER), '--scenario', str(path), '--seed', str(seed), '--platoon-policy', policy,
            '--learner-side', '0', '--evidence', 'metrics', '--out', str(dest)]
    proc = subprocess.run(argv, cwd=ROOT, capture_output=True, text=True)
    row = dict(policy=policy, case=f'{path.stem}-{seed}', partition=part, exit=proc.returncode)
    if proc.returncode == 0:
        m = json.loads((dest / 'metrics.json').read_text(encoding='utf-8'))
        own = next(o for o in m['summary']['outcomes'] if o['side'] == 0)
        row.update(mission=own['mission'], goal=own['success'], actor=own['actor_completed'] and own['actor_status'] == 'completed',
                   losses=own['losses'], tick=m['objective_success_ticks'][0], ticks=m['summary']['ticks'])
    else:
        row['stderr'] = proc.stderr[-300:]
    return row


with concurrent.futures.ThreadPoolExecutor(max_workers=8) as pool:
    rows = list(pool.map(run, jobs))
out.mkdir(parents=True, exist_ok=True)
(out / 'results.json').write_text(json.dumps(rows, indent=1), encoding='utf-8')
cases = []
for r in rows:
    if r['case'] not in cases:
        cases.append(r['case'])
by = {(r['policy'], r['case']): r for r in rows}
for c in cases:
    cells = []
    for p in ('coordinated', 'direct', 'pincer'):
        r = by[(p, c)]
        cells.append(('%s/L%s' % (r.get('tick'), r.get('losses')) if r.get('goal') and r.get('actor') else 'FAIL(L%s)' % r.get('losses')) if r['exit'] == 0 else 'ERR')
    print(c.ljust(52), by[('direct', c)]['partition'].ljust(8), *[x.ljust(12) for x in cells])
