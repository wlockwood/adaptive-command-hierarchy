import json, sys
from pathlib import Path
import numpy as np
sys.path.insert(0, str(Path(__file__).resolve().parents[1] / 'ach-1018'))
import evalkit as E
D = json.load(open(Path(__file__).parent / 'null_draws.json'))
dl = {}
def dline(r):
    return dl.setdefault(r['case'].rsplit('-', 1)[0], None)
# deadlines from scenario files: reuse E.deadline_of via paths
idx = json.loads((E.SRC / 'source-index.json').read_text(encoding='utf-8'))
paths = [E.SRC / p for p in idx['train'] + idx['development']] + [c[1] for c in E.cells(['d2_train', 'd2_dev']) if c[2] in (7, 31)]
DL = {p.stem: E.deadline_of(p) for p in paths}
def ok(r): return E.gates_ok(r, DL[r['case'].rsplit('-', 1)[0]])
def key(rows, ref, agg):
    v = sum(not ok(r) for r in rows)
    if agg is None:
        refc = {r['case']: r['losses'] for r in ref}
        ex = sum(max(0, r['losses'] - refc[r['case']]) for r in rows); cvc = sum(r['losses'] > refc[r['case']] for r in rows)
    else:
        ex = max(0, sum(r['losses'] for r in rows) - sum(r['losses'] for r in ref) - agg); cvc = int(ex > 0)
    t = sum(r['tick'] if ok(r) else 10**9 for r in rows if r['mission'] != 'defend')
    return (v, ex, cvc, t)
W = D['W']
print('W fails', [r['case'] for r in W if not ok(r)], 'W losses', sum(r['losses'] for r in W), 'W tick(sum, failing counted 1e9)', key(W, W, 0)[3])
res = {}
for name, agg in (('percase', None), ('agg0', 0), ('agg2', 2)):
    keys = {d: key(rows, W, agg) for d, rows in D.items() if d != 'W'}
    wk = key(W, W, agg)
    feas = {d: k for d, k in keys.items() if k[0] <= wk[0] and k[1] == 0}   # at least as few gate violations as W, within cap
    zero = {d: k for d, k in keys.items() if k[0] == 0 and k[1] == 0}
    best = sorted(feas.items(), key=lambda kv: kv[1])[:3]
    print(name, 'W key', wk, '| not-worse-than-W-gates & within cap:', len(feas), '(%.1f%%)' % (100 * len(feas) / 512), '| fully feasible (0 violations):', len(zero), '| best', best)
    res[name] = dict(feasible=len(feas), fully=len(zero), best=best[0] if best else None)
json.dump(res, open(Path(__file__).parent / 'null_picks.json', 'w'))
