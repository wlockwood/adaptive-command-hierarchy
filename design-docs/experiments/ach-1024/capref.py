"""ACH-1024 offline rule study: W on 8 fresh seeds per optimisation scenario (de-biased loss reference)."""
import json, sys
from pathlib import Path
import numpy as np
sys.path.insert(0, str(Path(__file__).parent))
import evalkit as E
cs = E.cells(['d2_train', 'd2_dev', 'guard_train', 'guard_dev'])
scen = {}
for part, p, s in cs:
    scen.setdefault(str(p), (part, p))
jobs = [dict(model=E.W_PATH, path=p, seed=sd, partition=part) for part, p in scen.values() for sd in range(501, 509)]
rows = E.run_jobs(jobs)
out = {}
for j, r in zip(jobs, rows):
    out.setdefault(Path(j['path']).stem, []).append(r)
json.dump(out, open(Path(__file__).parent / 'phase1' / 'w_fresh_seeds.json', 'w'))
for k, v in out.items():
    print(k.ljust(48), 'mean losses %.2f' % np.mean([r['losses'] for r in v]), 'pass', np.mean([E.gates_ok(r, E.deadline_of(Path(j['path']))) for j, r in zip(jobs, rows) if Path(j['path']).stem == k]).round(2))
