"""Pre-registered robustness check: 8 weight jitters (sigma=0.001) of frozen arm S on the R2 cells."""
import json, sys
from pathlib import Path
import numpy as np
sys.path.insert(0, str(Path(__file__).parent))
import evalkit as E
r2 = E.cells(['r2'])
dl = {E.case_name(p, s): E.deadline_of(p) for _, p, s in r2}
by = json.load(open(Path(__file__).parent / 'r2' / 'results.json'))
W = {r['case']: r for r in by['W']}
S0 = json.loads(E.S_PATH.read_text())
rng = np.random.default_rng(77)
out = {}
for arm, path in (('S', E.S_PATH),):
    base = np.array(json.loads(Path(path).read_text())['parameters'], dtype=np.float32)
    jobs = []
    for j in range(8):
        p = (base + np.float32(0.001) * rng.standard_normal(base.shape).astype(np.float32)).astype(np.float32)
        m = dict(S0); m['parameters'] = [float(x) for x in p]
        mp = E.SCRATCH / f'jitter-{arm}-{j}.json'
        mp.write_text(json.dumps(m))
        jobs += [dict(label=f'{arm}j{j}', model=mp, path=pp, seed=s, partition=part) for part, pp, s in r2]
    rows = E.run_jobs(jobs)
    for j in range(8):
        rs = [r for job, r in zip(jobs, rows) if job['label'] == f'{arm}j{j}']
        byc = {r['case']: r for r in rs}
        raid = [c for c in W if W[c]['mission'] == 'raid']
        both = [c for c in raid if E.gates_ok(byc[c], dl[c])]
        t = 100 * sum(byc[c]['tick'] - W[c]['tick'] for c in both) / sum(W[c]['tick'] for c in both)
        l = sum(byc[c]['losses'] for c in raid) - sum(W[c]['losses'] for c in raid)
        out[f'{arm}j{j}'] = dict(tick_pct=round(t, 2), raid_loss_delta=l, gate_fails=len(raid) - len(both))
        print(arm, j, out[f'{arm}j{j}'])
json.dump(out, open(Path(__file__).parent / 'r2' / 'jitter.json', 'w'), indent=1)
