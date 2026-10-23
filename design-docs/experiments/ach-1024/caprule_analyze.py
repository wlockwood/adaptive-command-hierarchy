import json, sys
from pathlib import Path
import numpy as np
sys.path.insert(0, str(Path(__file__).parent))
import evalkit as E
D = json.load(open(Path(__file__).parent / 'phase1' / 'caprule_data.json'))
cs = E.cells(['d2_train', 'd2_dev', 'guard_train', 'guard_dev'])
dl = {Path(p).stem: E.deadline_of(p) for _, p, _ in cs}
part = {Path(p).stem: ('train' if pt.endswith('train') else 'dev') for pt, p, _ in cs}
W = D['W']
def rows(label, tag): return [r for r in D[label] if r['tag'] == tag]
def totals(rs): return sum(r['losses'] for r in rs)
def fails(rs): return sum(not E.gates_ok(r, dl[r['scenario']]) for r in rs)
def timing(rs): return sum(r['tick'] for r in rs if r['mission'] != 'defend' and E.gates_ok(r, dl[r['scenario']]))
wsel, wval = rows('W', 'sel'), rows('W', 'val')
print('W: sel losses', totals(wsel), 'fails', fails(wsel), '| val losses', totals(wval), 'fails', fails(wval))
bycell = lambda rs: {(r['scenario'], r['seed']): r for r in rs}
wc = bycell(wsel)
def rule_feasible(label):
    rs = rows(label, 'sel'); c = bycell(rs)
    res = {}
    # A per-case
    res['A per-case'] = all(c[k]['losses'] <= wc[k]['losses'] for k in wc)
    # B per-scenario pooled over 4 seeds
    scen = sorted({k[0] for k in wc})
    res['B per-scenario'] = all(sum(c[k]['losses'] for k in wc if k[0] == s) <= sum(wc[k]['losses'] for k in wc if k[0] == s) for s in scen)
    # C per-partition
    res['C per-partition'] = all(sum(c[k]['losses'] for k in wc if part[k[0]] == p) <= sum(wc[k]['losses'] for k in wc if part[k[0]] == p) for p in ('train', 'dev'))
    t, tw = totals(rs), totals(wsel)
    for tol in (0, 2, 4):
        res[f'D global +{tol}'] = t <= tw + tol
    return res
labels = [k for k in D if k != 'W']
feas = {l: rule_feasible(l) for l in labels}
gates_ok_sel = {l: fails(rows(l, 'sel')) <= fails(wsel) for l in labels}
val_delta = {l: totals(rows(l, 'val')) - totals(wval) for l in labels}
val_tick = {l: timing(rows(l, 'val')) - timing(wval) for l in labels}
all_d = np.array(list(val_delta.values()))
print('all %d draws: validation loss delta mean %.1f sd %.1f; tick delta mean %.0f' % (len(labels), all_d.mean(), all_d.std(), np.mean(list(val_tick.values()))))
for rule in feas[labels[0]]:
    ok = [l for l in labels if feas[l][rule] and gates_ok_sel[l]]
    if not ok: print(rule.ljust(18), 'feasible 0'); continue
    vd = np.array([val_delta[l] for l in ok]); vt = np.array([val_tick[l] for l in ok])
    print(rule.ljust(18), 'feasible %3d (%.1f%%)' % (len(ok), 100 * len(ok) / len(labels)), '| validation loss delta mean %+.1f (all draws %+.1f), share with val delta<=0: %.2f (all %.2f) | val tick delta mean %+.0f' % (vd.mean(), all_d.mean(), (vd <= 0).mean(), (all_d <= 0).mean(), vt.mean()))
# selection power: among rule-feasible draws, does lower selection timing predict lower validation timing?
sel_t = {l: timing(rows(l, 'sel')) - timing(wsel) for l in labels}
for rule in ('D global +2', 'D global +4'):
    ok = [l for l in labels if feas[l][rule] and gates_ok_sel[l]]
    if len(ok) > 10:
        x = np.array([sel_t[l] for l in ok]); y = np.array([val_tick[l] for l in ok])
        print(rule, 'corr(sel tick delta, val tick delta) = %.2f over %d' % (np.corrcoef(x, y)[0, 1], len(ok)))
        best = sorted(ok, key=lambda l: sel_t[l])[:10]
        print('   top10 by selection timing: sel delta mean %+.0f -> val delta mean %+.0f ; val loss delta mean %+.1f' % (np.mean([sel_t[l] for l in best]), np.mean([val_tick[l] for l in best]), np.mean([val_delta[l] for l in best])))
