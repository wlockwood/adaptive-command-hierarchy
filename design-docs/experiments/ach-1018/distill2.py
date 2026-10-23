"""Robust-label variant of the plan-selection fix: arm labels from 8 fresh seeds per TRAIN family."""
import json, sys, time
from pathlib import Path
import numpy as np
sys.path.insert(0, str(Path(__file__).parent))
import evalkit as E, distill as D

SEEDS = list(range(501, 509))
fams = {}
for part, p, s in D.TRAIN:
    fams.setdefault(D.family(E.case_name(p, s)), (part, p))
dlf = {f: E.deadline_of(p) for f, (_, p) in fams.items()}
arms = {'W': dict(model=E.W_PATH), 'coordinated': dict(policy='coordinated'), 'direct': dict(policy='direct'), 'pincer': dict(policy='pincer')}
jobs, meta = [], []
for arm, kw in arms.items():
    for f, (part, p) in fams.items():
        for s in SEEDS:
            jobs.append(dict(path=p, seed=s, partition=part, **kw)); meta.append((arm, f))
rows = E.run_jobs(jobs)
stat = {}
for (arm, f), r in zip(meta, rows):
    stat.setdefault((arm, f), []).append(r)
labels = {}
table = {}
for f, (part, p) in fams.items():
    mission = stat[('W', f)][0]['mission']
    cand = {}
    for arm in arms:
        rs = stat[(arm, f)]
        ok = [E.gates_ok(r, dlf[f]) for r in rs]
        cand[arm] = dict(pass_rate=float(np.mean(ok)), mean_loss=float(np.mean([r['losses'] for r in rs])),
                         mean_tick=float(np.mean([r['tick'] if o else 2000 for r, o in zip(rs, ok)])))
    table[f] = cand
    if mission != 'raid':
        labels[f] = 'W'; continue
    w = cand['W']
    elig = {a: c for a, c in cand.items() if c['pass_rate'] >= w['pass_rate'] and c['mean_loss'] <= w['mean_loss'] + 1e-9}
    best = min(elig, key=lambda a: (elig[a]['mean_tick'], a != 'W'))
    labels[f] = best if elig[best]['mean_tick'] < w['mean_tick'] - 1e-9 else 'W'
json.dump(dict(labels=labels, table=table), open(D.OUT / 'labels2.json', 'w'), indent=1)
for f in fams: print(f.ljust(46), labels[f].ljust(12), {a: (round(c['pass_rate'], 2), round(c['mean_loss'], 2), round(c['mean_tick'])) for a, c in table[f].items()})
base = json.load(open(Path(__file__).parent / 'phase1' / 'baselines.json'))
caps = {r['case']: r['losses'] for r in base['W']}
students = []
for lam in (1e-3, 1e-2, 1e-1):
    students += D.run_dagger(lam, 3, labels, f'v2lam{lam:g}')
res = {}
for path in students:
    rr = E.run_jobs([dict(model=path, path=pp, seed=s, partition=part) for part, pp, s in D.ALL])
    trk = E.constraint_key([r for r in rr if r['partition'] in D.TRAIN_PARTS], caps, D.dl)
    dvk = E.constraint_key([r for r in rr if r['partition'] in D.DEV_PARTS], caps, D.dl)
    res[path.name] = dict(train_key=trk, dev_key=dvk, rows=rr)
    print(path.name.ljust(26), 'train', trk, 'dev', dvk, flush=True)
json.dump(res, open(D.OUT / 'student_eval_v2.json', 'w'))
