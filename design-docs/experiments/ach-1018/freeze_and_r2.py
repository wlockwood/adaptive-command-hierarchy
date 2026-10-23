"""Freeze every ACH-1018 arm, then execute the reserved R2 cells exactly once.

Refuses to run if r2/results.json exists. No arm may change after freeze.json is written.
"""
import datetime, hashlib, json, sys
from pathlib import Path
sys.path.insert(0, str(Path(__file__).parent))
import evalkit as E

HERE = Path(__file__).parent
ROOT = E.ROOT
ARMS = {
    'W': E.W_PATH,
    'S': E.S_PATH,
    'N': HERE / 'N.json',
    'E83raw': HERE / 'es/E83/raw-development-best-policy.json',
    'E89raw': HERE / 'es/E89/raw-development-best-policy.json',
    'P': HERE / 'P.json',
    'PE83': HERE / 'es/PE83/safe-policy.json',
    'PE89': HERE / 'es/PE89/safe-policy.json',
    'PE83raw': HERE / 'es/PE83/raw-development-best-policy.json',
    'PE89raw': HERE / 'es/PE89/raw-development-best-policy.json',
}
SCRIPTED = ['coordinated', 'direct', 'pincer']
OUT = HERE / 'r2'
freeze = OUT.parent / 'freeze.json'
if (OUT / 'results.json').exists():
    sys.exit('R2 already executed; refusing')
if not freeze.exists():
    freeze.write_text(json.dumps(dict(
        frozen_utc=datetime.datetime.now(datetime.timezone.utc).isoformat(),
        manifest_sha256=E.sha(E.H2 / 'split-manifest.json'), runner_sha256=E.sha(E.RUNNER),
        arms={k: dict(path=str(v), sha256=E.sha(v)) for k, v in ARMS.items()}, scripted=SCRIPTED,
        rule='every arm above is evaluated on R2 exactly once; no selection or retuning after results'), indent=1))
    print('frozen', freeze)
spec = json.loads(freeze.read_text())
for k, v in spec['arms'].items():
    assert E.sha(v['path']) == v['sha256'], k
assert E.sha(E.RUNNER) == spec['runner_sha256']
r2 = E.cells(['r2'])
assert len(r2) == 12
OUT.mkdir(exist_ok=True)
jobs = []
for label, v in spec['arms'].items():
    jobs += [dict(label=label, model=v['path'], path=p, seed=s, partition=part) for part, p, s in r2]
for label in SCRIPTED:
    jobs += [dict(label=label, policy=label, path=p, seed=s, partition=part) for part, p, s in r2]
rows = E.run_jobs(jobs)
by = {}
for job, row in zip(jobs, rows):
    by.setdefault(job['label'], []).append(row)
(OUT / 'results.json').write_text(json.dumps(by, indent=1))
print('R2 executed once:', {k: len(v) for k, v in by.items()})
