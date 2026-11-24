"""Do ES picks generalise to fresh seeds on the SAME 14 scenarios (validation seeds 601-604)?"""
import json, sys
from pathlib import Path
import numpy as np
import sys
sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from _ach_paths import code_root
ROOT = code_root(__file__)
sys.path.insert(0, str(ROOT / 'runs/ach-1018'))
import evalkit as E
HERE = Path(__file__).parent
D = json.load(open(ROOT / 'runs/ach-1018/phase1/caprule_data.json'))
cs = E.cells(['d2_train', 'd2_dev', 'guard_train', 'guard_dev'])
scen = {}
for part, p, s in cs: scen.setdefault(Path(p).stem, (part, p))
VAL = [601, 602, 603, 604]
dl = {k: E.deadline_of(p) for k, (_, p) in scen.items()}
arms = {'S': E.S_PATH}
for a in ('A0', 'A1', 'A2'):
    for sd in ('83', '89'): arms[f'{a}s{sd}'] = HERE / f'es/{a}s{sd}/safe-policy.json'
arms['Nrule0'] = HERE / 'N_draw212.json'; arms['Nrule2'] = HERE / 'N_draw066.json'
jobs = []
for k, m in arms.items():
    jobs += [dict(label=k, model=m, path=p, seed=sd, partition=part) for part, p in scen.values() for sd in VAL]
rows = E.run_jobs(jobs)
res = {}
for j, r in zip(jobs, rows):
    r['scenario'] = Path(j['path']).stem; res.setdefault(j['label'], []).append(r)
def val(rs): return [r for r in rs if r['tag'] == 'val'] if rs and 'tag' in rs[0] else rs
def stat(rs):
    rs = [r for r in rs if r['mission'] != 'defend' and r['mission'] != 'withdraw']
    ok = [r for r in rs if E.gates_ok(r, dl[r['scenario']])]
    return sum(r['tick'] for r in ok), sum(r['losses'] for r in rs), len(rs) - len(ok)
W = [r for r in D['W'] if r['tag'] == 'val']
wt, wl, wf = stat(W)
print('W val: ticks', wt, 'raid losses', wl, 'gate fails', wf)
nd = []
for d, rs in D.items():
    if d == 'W': continue
    t, l, f = stat([r for r in rs if r['tag'] == 'val']); nd.append(((t - wt) / wt * 100 if f == wf else np.nan, l - wl))
nd = np.array(nd, dtype=float)
print('noise: tick mean %.1f%% sd %.1f ; loss mean %.1f sd %.1f' % (np.nanmean(nd[:, 0]), np.nanstd(nd[:, 0]), nd[:, 1].mean(), nd[:, 1].std()))
for k, rs in res.items():
    t, l, f = stat(rs)
    print(k.ljust(8), 'ticks %+.1f%% (note: gate fails %d vs W %d) raid losses %+d' % ((t - wt) / wt * 100, f, wf, l - wl))
json.dump(res, open(HERE / 'val_same_scenarios.json', 'w'))
