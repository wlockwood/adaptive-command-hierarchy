"""Extend the unselected sigma=0.01 null to 512 draws (same RNG stream as phase1.py)."""
import json, sys
from pathlib import Path
import numpy as np
sys.path.insert(0, str(Path(__file__).parent))
import evalkit as E
cs = E.cells(['d2_train', 'd2_dev', 'guard_train', 'guard_dev'])
W = json.loads(E.W_PATH.read_text(encoding='utf-8'))
base = np.array(W['parameters'], dtype=np.float32)
rng = np.random.default_rng(1018)
models_dir = E.SCRATCH / 'phase1-models'
jobs = []
for d in range(512):
    p = (base + np.float32(0.01) * rng.standard_normal(base.shape).astype(np.float32)).astype(np.float32)
    if d < 256:
        continue
    m = dict(W); m['parameters'] = [float(x) for x in p]
    path = models_dir / f'draw{d:03d}.json'
    path.write_text(json.dumps(m), encoding='utf-8')
    jobs += [dict(label=f'draw{d:03d}', model=path, path=pp, seed=s, partition=part) for part, pp, s in cs]
rows = E.run_jobs(jobs, workers=10)
by = json.load(open(Path(__file__).parent / 'phase1' / 'draws.json'))
for job, row in zip(jobs, rows):
    by.setdefault(job['label'], []).append(row)
json.dump(by, open(Path(__file__).parent / 'phase1' / 'draws512.json', 'w'))
print('draws', len(by))
