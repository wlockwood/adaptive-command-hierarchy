import json, sys, collections
from pathlib import Path
sys.path.insert(0, str(Path(__file__).parent))
import evalkit as E
by = json.load(open(Path(__file__).parent / 'r2' / 'results.json'))
r2 = E.cells(['r2'])
dl = {E.case_name(p, s): E.deadline_of(p) for _, p, s in r2}
W = {r['case']: r for r in by['W']}
caps = {c: r['losses'] for c, r in W.items()}
cases = [E.case_name(p, s) for _, p, s in r2]
print('nonzero exits:', sum(r['exit'] != 0 for v in by.values() for r in v))
print('case'.ljust(44), *[k[:7].ljust(9) for k in by])
for c in cases:
    cells = []
    for k, rows in by.items():
        r = next(x for x in rows if x['case'] == c)
        cells.append((('%s/L%d' % (r['tick'] if r['mission'] != 'defend' else 'def', r['losses'])) if E.gates_ok(r, dl[c]) else 'FAIL/L%d' % r['losses']).ljust(9))
    print(c.ljust(44), *cells)
print()
print('arm'.ljust(12), 'gates ok', 'raid-tick-sum (cells W passes & arm passes)', 'losses(raid)', 'cells faster', 'cells slower', 'cells fewer losses', 'cells more losses')
wraid = [c for c in cases if W[c]['mission'] == 'raid']
wsum = sum(W[c]['tick'] for c in wraid if E.gates_ok(W[c], dl[c]))
for k, rows in by.items():
    byc = {r['case']: r for r in rows}
    ok = sum(E.gates_ok(byc[c], dl[c]) for c in cases)
    both = [c for c in wraid if E.gates_ok(W[c], dl[c]) and E.gates_ok(byc[c], dl[c])]
    ts = sum(byc[c]['tick'] for c in both); tw = sum(W[c]['tick'] for c in both)
    fast = sum(byc[c]['tick'] < W[c]['tick'] for c in both); slow = sum(byc[c]['tick'] > W[c]['tick'] for c in both)
    fl = sum(byc[c]['losses'] < W[c]['losses'] for c in cases); ml = sum(byc[c]['losses'] > W[c]['losses'] for c in cases)
    loss = sum(byc[c]['losses'] for c in wraid)
    print(k.ljust(12), '%2d/12' % ok, '%d vs W %d (%+.1f%%) over %d cells' % (ts, tw, 100 * (ts - tw) / tw, len(both)), 'raid losses %d (W %d)' % (loss, sum(W[c]['losses'] for c in wraid)), fast, slow, fl, ml)
