"""ACH-1018 Phase 1: headroom map on the 28 optimisation cells (D2 + 12 original guards).

No training. Evaluates W, S, scripted plans, and 256 unselected sigma=0.01 perturbations of W.
R2 is never touched.
"""
import json, sys, time
from pathlib import Path
import numpy as np
sys.path.insert(0, str(Path(__file__).parent))
import evalkit as E

OUT = Path(__file__).parent / 'phase1'
OUT.mkdir(exist_ok=True)
PARTS = ['d2_train', 'd2_dev', 'guard_train', 'guard_dev']
cs = E.cells(PARTS)
assert len(cs) == 28, len(cs)
dl = {E.case_name(p, s): E.deadline_of(p) for _, p, s in cs}
assert E.sha(E.RUNNER) == E.RUNNER_SHA


def jobs_for(label, model=None, policy=None):
    return [dict(label=label, model=model, policy=policy, path=p, seed=s, partition=part) for part, p, s in cs]


t0 = time.monotonic()
results = {}
fixed = {'W': dict(model=E.W_PATH), 'S': dict(model=E.S_PATH),
         'coordinated': dict(policy='coordinated'), 'direct': dict(policy='direct'), 'pincer': dict(policy='pincer')}
for label, kw in fixed.items():
    results[label] = E.run_jobs(jobs_for(label, **kw))
    print(label, 'done', round(time.monotonic() - t0, 1), flush=True)
json.dump(results, open(OUT / 'baselines.json', 'w'), indent=1)

W = json.loads(E.W_PATH.read_text(encoding='utf-8'))
caps = {r['case']: r['losses'] for r in results['W']}
draws = []
rng = np.random.default_rng(1018)
models_dir = E.SCRATCH / 'phase1-models'
models_dir.mkdir(parents=True, exist_ok=True)
base = np.array(W['parameters'], dtype=np.float32)
all_jobs = []
for d in range(256):
    p = (base + np.float32(0.01) * rng.standard_normal(base.shape).astype(np.float32)).astype(np.float32)
    m = dict(W)
    m['parameters'] = [float(x) for x in p]
    path = models_dir / f'draw{d:03d}.json'
    path.write_text(json.dumps(m), encoding='utf-8')
    all_jobs += [dict(label=f'draw{d:03d}', model=path, path=pp, seed=s, partition=part) for part, pp, s in cs]
rows = E.run_jobs(all_jobs, workers=14)
by = {}
for job, row in zip(all_jobs, rows):
    by.setdefault(job['label'], []).append(row)
json.dump(by, open(OUT / 'draws.json', 'w'))
print('draws done', round(time.monotonic() - t0, 1), 'episodes', len(rows) + sum(len(v) for v in results.values()), flush=True)
