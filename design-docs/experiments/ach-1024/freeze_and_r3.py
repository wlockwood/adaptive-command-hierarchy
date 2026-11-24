"""Freeze every ACH-1024 arm, then execute the reserved R3 cells exactly once."""
import datetime, json, sys
from pathlib import Path
import sys
sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from _ach_paths import code_root
ROOT = code_root(__file__)
sys.path.insert(0, str(ROOT / 'runs/ach-1018'))
import evalkit as E
HERE = Path(__file__).parent
R3 = ROOT / 'examples/bar-headroom-platoons-r3'
ARMS = {'W': E.W_PATH, 'S': E.S_PATH,
        'Nrule0': HERE / 'N_draw212.json', 'Nrule2': HERE / 'N_draw066.json'}
for arm in ('A0', 'A1', 'A2'):
    for sd in ('83', '89'):
        ARMS[f'{arm}s{sd}'] = HERE / f'es/{arm}s{sd}/safe-policy.json'
SCRIPTED = ['coordinated', 'direct', 'pincer']
OUT = HERE / 'r3'
freeze = HERE / 'freeze.json'
if (OUT / 'results.json').exists():
    sys.exit('R3 already executed')
manifest = json.loads((R3 / 'split-manifest.json').read_text())
cells = [('r3', R3 / r['path'], s) for r in manifest['scenarios'] for s in r['seeds']]
assert len(cells) == 12
if not freeze.exists():
    freeze.write_text(json.dumps(dict(frozen_utc=datetime.datetime.now(datetime.timezone.utc).isoformat(),
        manifest_sha256=E.sha(R3 / 'split-manifest.json'), runner_sha256=E.sha(E.RUNNER),
        arms={k: dict(path=str(v), sha256=E.sha(v)) for k, v in ARMS.items()}, scripted=SCRIPTED), indent=1))
spec = json.loads(freeze.read_text())
for k, v in spec['arms'].items():
    assert E.sha(v['path']) == v['sha256'], k
OUT.mkdir(exist_ok=True)
jobs = []
for label, v in spec['arms'].items():
    jobs += [dict(label=label, model=v['path'], path=p, seed=s, partition=part) for part, p, s in cells]
for label in SCRIPTED:
    jobs += [dict(label=label, policy=label, path=p, seed=s, partition=part) for part, p, s in cells]
rows = E.run_jobs(jobs)
by = {}
for j, r in zip(jobs, rows):
    by.setdefault(j['label'], []).append(r)
(OUT / 'results.json').write_text(json.dumps(by, indent=1))
print('R3 executed once', {k: len(v) for k, v in by.items()})
