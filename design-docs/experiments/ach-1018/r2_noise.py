"""Post-freeze noise calibration: 256 UNSELECTED sigma=0.01 perturbations of W on the R2 cells.
Does not change any frozen arm or its result; only gives the distribution a single arm is judged against."""
import json, sys
from pathlib import Path
sys.path.insert(0, str(Path(__file__).parent))
import evalkit as E
r2 = E.cells(['r2'])
models = E.SCRATCH / 'phase1-models'
jobs = []
for d in range(256):
    jobs += [dict(label=f'draw{d:03d}', model=models / f'draw{d:03d}.json', path=p, seed=s, partition=part) for part, p, s in r2]
rows = E.run_jobs(jobs, workers=14)
by = {}
for job, row in zip(jobs, rows):
    by.setdefault(job['label'], []).append(row)
json.dump(by, open(Path(__file__).parent / 'r2' / 'noise256.json', 'w'))
print('done', len(by))
