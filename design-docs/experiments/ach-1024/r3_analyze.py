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
by = json.load(open(HERE / 'r3/results.json'))
R3 = ROOT / 'examples/bar-headroom-platoons-r3'
man = json.loads((R3 / 'split-manifest.json').read_text())
dl = {}
for r in man['scenarios']:
    d = E.deadline_of(R3 / r['path'])
    for s in r['seeds']: dl[f"{Path(r['path']).stem}-{s}"] = d
W = {r['case']: r for r in by['W']}
cases = list(W)
raid = [c for c in cases if W[c]['mission'] == 'raid']
print('nonzero exits', sum(r['exit'] != 0 for v in by.values() for r in v))
def stat(rows):
    byc = {r['case']: r for r in rows}
    both = [c for c in raid if E.gates_ok(W[c], dl[c]) and E.gates_ok(byc[c], dl[c])]
    t = 100 * sum(byc[c]['tick'] - W[c]['tick'] for c in both) / sum(W[c]['tick'] for c in both)
    wf = sum(not E.gates_ok(W[c], dl[c]) for c in raid); af = sum(not E.gates_ok(byc[c], dl[c]) for c in raid)
    return dict(tick=t, loss=sum(byc[c]['losses'] for c in raid) - sum(W[c]['losses'] for c in raid), arm_losses=sum(byc[c]['losses'] for c in raid), fails=af, wfails=wf, ncells=len(both),
                faster=sum(byc[c]['tick'] < W[c]['tick'] for c in both), slower=sum(byc[c]['tick'] > W[c]['tick'] for c in both))
print('W: raid losses', sum(W[c]['losses'] for c in raid), 'gate fails', stat(by['W'])['wfails'])
noise = json.load(open(HERE / 'r3/noise256.json')) if (HERE / 'r3/noise256.json').exists() else None
nd = np.array([[stat(r)['tick'], stat(r)['loss']] for r in noise.values()]) if noise else None
if nd is not None: print('noise (256 unselected W draws): tick %+.1f%% sd %.1f ; loss %+.1f sd %.1f' % (nd[:, 0].mean(), nd[:, 0].std(), nd[:, 1].mean(), nd[:, 1].std()))
for k in by:
    if k == 'W': continue
    s = stat(by[k])
    extra = ''
    if nd is not None:
        extra = ' | draws at least as good: ticks %.3f losses %.3f both %.3f' % ((nd[:, 0] <= s['tick']).mean(), (nd[:, 1] <= s['loss']).mean(), ((nd[:, 0] <= s['tick']) & (nd[:, 1] <= s['loss'])).mean())
    print(k.ljust(12), 'ticks %+.1f%% over %d cells (faster %d slower %d) | raid losses %d (%+d) | gate fails %d (W %d)%s' % (s['tick'], s['ncells'], s['faster'], s['slower'], s['arm_losses'], s['loss'], s['fails'], s['wfails'], extra))
print()
print('case'.ljust(40), *[k[:7].ljust(9) for k in by])
for c in cases:
    cells = []
    for k, rows in by.items():
        r = next(x for x in rows if x['case'] == c)
        cells.append((('%s/L%d' % (r['tick'] if r['mission'] != 'defend' else 'def', r['losses'])) if E.gates_ok(r, dl[c]) else 'FAIL/L%d' % r['losses']).ljust(9))
    print(c.ljust(40), *cells)
