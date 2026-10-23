"""ACH-1024: draws (sigma=0.01 of W) on fresh seed sets for aggregate-cap rule design.
selection seeds 501-504, validation seeds 601-604, over the 14 optimisation scenarios."""
import json, sys
from pathlib import Path
sys.path.insert(0, str(Path(__file__).parent))
import evalkit as E
cs = E.cells(['d2_train', 'd2_dev', 'guard_train', 'guard_dev'])
scen = {}
for part, p, s in cs:
    scen.setdefault(str(p), (part, p))
models = E.SCRATCH / 'phase1-models'
SEL, VAL = [501, 502, 503, 504], [601, 602, 603, 604]
def jobs_for(label, model):
    return [dict(label=label, model=model, path=p, seed=sd, partition=part, tag=tag) for part, p in scen.values() for tag, seeds in (('sel', SEL), ('val', VAL)) for sd in seeds]
jobs = jobs_for('W', E.W_PATH)
for d in range(512):
    jobs += jobs_for(f'draw{d:03d}', models / f'draw{d:03d}.json')
rows = E.run_jobs(jobs, workers=14)
out = {}
for j, r in zip(jobs, rows):
    r['scenario'] = Path(j['path']).stem; r['tag'] = j['tag']
    out.setdefault(j['label'], []).append(r)
json.dump(out, open(Path(__file__).parent / 'phase1' / 'caprule_data.json', 'w'))
print('done', len(out), len(rows))
