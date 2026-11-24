import json, sys
from pathlib import Path
import sys
sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from _ach_paths import code_root
ROOT = code_root(__file__)
sys.path.insert(0, str(ROOT / 'runs/ach-1018'))
import evalkit as E
R3 = ROOT / 'examples/bar-headroom-platoons-r3'
man = json.loads((R3 / 'split-manifest.json').read_text())
cells = [('r3', R3 / r['path'], s) for r in man['scenarios'] for s in r['seeds']]
models = E.SCRATCH / 'phase1-models'
jobs = []
for d in range(256):
    jobs += [dict(label=f'draw{d:03d}', model=models / f'draw{d:03d}.json', path=p, seed=s, partition=part) for part, p, s in cells]
rows = E.run_jobs(jobs, workers=14)
by = {}
for j, r in zip(jobs, rows): by.setdefault(j['label'], []).append(r)
json.dump(by, open(Path(__file__).parent / 'r3/noise256.json', 'w'))
