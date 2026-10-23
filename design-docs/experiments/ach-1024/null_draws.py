"""ACH-1024 null: the 512 unselected sigma=0.01 draws of W on the exact 28 optimisation cells (fresh seeds)."""
import json, sys
from pathlib import Path
sys.path.insert(0, str(Path(__file__).resolve().parents[1] / 'ach-1018'))
import evalkit as E
idx = json.loads((E.SRC / 'source-index.json').read_text(encoding='utf-8'))
train = [E.SRC / p for p in idx['train']] + [c[1] for c in E.cells(['d2_train']) if c[2] == 7]
dev = [E.SRC / p for p in idx['development']] + [c[1] for c in E.cells(['d2_dev']) if c[2] == 31]
cells = [('train', p, s) for p in train for s in (501, 502)] + [('dev', p, s) for p in dev for s in (503, 504)]
assert len(cells) == 28
models = E.SCRATCH / 'phase1-models'
jobs = [dict(label='W', model=E.W_PATH, path=p, seed=s, partition=part) for part, p, s in cells]
for d in range(512):
    jobs += [dict(label=f'draw{d:03d}', model=models / f'draw{d:03d}.json', path=p, seed=s, partition=part) for part, p, s in cells]
rows = E.run_jobs(jobs, workers=10)
out = {}
for j, r in zip(jobs, rows):
    out.setdefault(j['label'], []).append(r)
json.dump(out, open(Path(__file__).parent / 'null_draws.json', 'w'))
print('done', len(out))
