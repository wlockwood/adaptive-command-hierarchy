import json, sys
from pathlib import Path
import numpy as np
sys.path.insert(0, str(Path(__file__).parent))
import evalkit as E
P = Path(__file__).parent / 'phase1'
base = json.load(open(P / 'baselines.json')); draws = json.load(open(P / 'draws.json'))
cs = E.cells(['d2_train', 'd2_dev', 'guard_train', 'guard_dev'])
dl = {E.case_name(p, s): E.deadline_of(p) for _, p, s in cs}
W = {r['case']: r for r in base['W']}
caps = {c: r['losses'] for c, r in W.items()}
bad = [(k, r['case']) for k, v in list(base.items()) + list(draws.items()) for r in v if r['exit'] != 0]
print('nonzero exits', len(bad))
def key(rows): return E.constraint_key(rows, caps, dl)
print('W key', key(base['W']), 'S key', key(base['S']))
for k in ('coordinated', 'direct', 'pincer'): print(k, 'key', key(base[k]))
# W on D2 cells
d2 = [c for c, (part, *_) in zip([E.case_name(p, s) for _, p, s in cs], cs) if part.startswith('d2')]
part_of = {E.case_name(p, s): part for part, p, s in cs}
raid = {c for c in W if W[c]['mission'] == 'raid'}
def tsum(rows, sel): return sum(r['tick'] for r in rows if r['case'] in sel and E.gates_ok(r, dl[r['case']]))
wfail = {c for c in W if not E.gates_ok(W[c], dl[c])}
print('cells where W fails gates:', sorted(wfail))
d2raid = {c for c in raid if part_of[c].startswith('d2') and c not in wfail}
print('D2 raid cells', len(d2raid), 'W D2 tick-sum', tsum(base['W'], d2raid), 'W losses D2', sum(W[c]['losses'] for c in d2raid))
print('W table (D2):')
for c in sorted(d2raid): print('  ', c.ljust(48), W[c]['tick'], 'L', W[c]['losses'], {k: ((r['tick'], r['losses']) if E.gates_ok(r, dl[c]) else 'FAIL') for k in ('coordinated', 'direct', 'pincer') for r in base[k] if r['case'] == c})
# draw statistics
keys = {d: key(rows) for d, rows in draws.items()}
feas = [d for d, k in keys.items() if k[0] == 0 and k[1] == 0 and k[2] == 0]
print('draws', len(draws), 'feasible', len(feas), 'identical-to-W key', sum(1 for k in keys.values() if k == key(base['W'])))
ex = [k[1] for k in keys.values()]; print('excess loss units mean %.1f median %.1f min %d' % (np.mean(ex), np.median(ex), min(ex)))
print('case violations >0 in', sum(1 for k in keys.values() if k[0] > 0))
wt = key(base['W'])[3]
print('feasible draws timing (W %d):' % wt, sorted(keys[d][3] for d in feas)[:12])
# jointly improving
joint = 0; rows_j = []
for d in feas:
    imp = [r['case'] for r in draws[d] if r['mission'] != 'defend' and wtick(r['case']) is not None and r['tick'] < wtick(r['case'])]
    if len(imp) >= 3: joint += 1; rows_j.append((d, len(imp)))
print('feasible draws improving >=3 cells jointly:', joint, rows_j[:10])
# hindsight best per cell over fixed plans + all draws, within caps
def wtick(c): return W[c]['tick'] if E.gates_ok(W[c], dl[c]) else None
def best_for(c, pool):
    best = (wtick(c) if wtick(c) is not None else 10**9, 'W')
    for label, rows in pool.items():
        for r in rows:
            if r['case'] == c and E.gates_ok(r, dl[c]) and r['losses'] <= caps[c] and r['tick'] < best[0]:
                best = (r['tick'], label)
    return best
pool_fixed = {k: base[k] for k in ('coordinated', 'direct', 'pincer')}
pool_all = dict(pool_fixed); pool_all.update(draws)
for name, pool in (('fixed plans', pool_fixed), ('draws only', draws), ('fixed + draws', pool_all)):
    tot = sum(best_for(c, pool)[0] for c in d2raid)
    print('hindsight best per D2 raid cell using %s: %d vs W %d  (%.1f%%)' % (name, tot, tsum(base['W'], d2raid), 100 * (tsum(base['W'], d2raid) - tot) / tsum(base['W'], d2raid)))
allraid = {c for c in raid if c not in wfail}
for name, pool in (('fixed plans', pool_fixed), ('draws only', draws), ('fixed + draws', pool_all)):
    tot = sum(best_for(c, pool)[0] for c in allraid); w = sum(W[c]['tick'] for c in allraid)
    print('hindsight best, all 28-cell raid cells using %s: %d vs W %d (%.1f%%)' % (name, tot, w, 100 * (w - tot) / w))
import collections
print('who wins D2 hindsight (fixed+draws):', collections.Counter(('draw' if b[1].startswith('draw') else b[1]) for b in (best_for(c, pool_all) for c in d2raid)))

print('---- corrected comparison (W itself fails one cell) ----')
okcells = [c for c in W if c not in wfail]
def within(rows):
    byc = {r['case']: r for r in rows}
    for c in okcells:
        r = byc[c]
        if not E.gates_ok(r, dl[c]) or r['losses'] > caps[c]:
            return False
    return True
good = [d for d, rows in draws.items() if within(rows)]
print('draws that pass every W-passing cell within W caps:', len(good), 'of', len(draws))
byc_w = {c: wtick(c) for c in okcells}
for d in good:
    byc = {r['case']: r for r in draws[d]}
    imp = [c for c in okcells if W[c]['mission'] != 'defend' and byc[c]['tick'] < byc_w[c]]
    fixed_wfail = [c for c in wfail if E.gates_ok(byc[c], dl[c])]
    print('  ', d, 'improves', len(imp), 'cells, tick delta', sum(byc[c]['tick'] - byc_w[c] for c in okcells if W[c]['mission'] != 'defend'), 'fixes W-failed cell:', bool(fixed_wfail))
# null for best-of-k selection: hindsight gain of a random pool of k draws (within caps per cell)
rng = np.random.default_rng(5)
keys_d = list(draws)
def pool_gain(pool, sel):
    tot = 0; w = 0
    for c in sel:
        best = byc_w[c]
        for lab in pool:
            for r in draws[lab]:
                if r['case'] == c and E.gates_ok(r, dl[c]) and r['losses'] <= caps[c] and r['tick'] < best: best = r['tick']
        tot += best; w += byc_w[c]
    return 100 * (w - tot) / w
sel = [c for c in d2raid]
for k in (3, 10, 256):
    vals = [pool_gain([keys_d[i] for i in rng.choice(len(keys_d), k, replace=False)], sel) for _ in range(30 if k < 256 else 1)]
    print('null pool of %d random draws: hindsight D2 gain mean %.1f%% (min %.1f max %.1f)' % (k, np.mean(vals), min(vals), max(vals)))
print('fixed-plan pool (3 plans): %.1f%%' % (100 * (tsum(base['W'], d2raid) - sum(best_for(c, pool_fixed)[0] for c in d2raid)) / tsum(base['W'], d2raid)))
# What does W fail on, and who fixes it
for c in wfail:
    print('W fails', c, 'W:', {k: (W[c].get(k)) for k in ('goal', 'actor', 'losses', 'ticks')}, '; fixed plans:', {k: (E.gates_ok(r, dl[c]), r['tick'], r['losses']) for k in ('coordinated', 'direct', 'pincer') for r in base[k] if r['case'] == c}, '; S:', [(E.gates_ok(r, dl[c]), r['tick']) for r in base['S'] if r['case'] == c], '; draws fixing:', sum(1 for d, rows in draws.items() for r in rows if r['case'] == c and E.gates_ok(r, dl[c])))
