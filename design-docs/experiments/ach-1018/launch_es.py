"""Launch ACH-1018 ES arms through the patched trainer (opt-in allow_infeasible_reference).

usage: launch_es.py LABEL INITIAL_POLICY OPT_SEED
Optimisation cells: 4 D2-train + 3 original train scenarios (seeds 7,19) and
4 D2-dev + 3 original dev scenarios (seeds 31,43): the same 28-cell shape as ACH-1015.
"""
import json, subprocess, sys, hashlib
from pathlib import Path

import sys
sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from _ach_paths import code_root
ROOT = code_root(__file__)
sys.path.insert(0, str(Path(__file__).parent))
import evalkit as E

label, initial, seed = sys.argv[1], Path(sys.argv[2]).resolve(), int(sys.argv[3])
trainer = ROOT / 'runs/ach-1018/trainer/ach-train.exe'
out = ROOT / 'runs/ach-1018/es' / label
cfgdir = ROOT / 'runs/ach-1018/es-configs'
cfgdir.mkdir(parents=True, exist_ok=True)
idx = json.loads((E.SRC / 'source-index.json').read_text(encoding='utf-8'))
train = [str(E.SRC / p) for p in idx['train']] + [str(c[1]) for c in E.cells(['d2_train']) if c[2] == 7]
dev = [str(E.SRC / p) for p in idx['development']] + [str(c[1]) for c in E.cells(['d2_dev']) if c[2] == 31]
assert len(train) == len(dev) == 7
cfg = dict(schema_version=1, train=train, development=dev, seeds=[7, 19], development_seeds=[31, 43], side=0,
           hidden=8, reward_profile='success_time_v1', generations=32, population=16, workers=8, seed=seed,
           sigma=.01, learning_rate=.003, initial_policy=str(initial), allow_infeasible_reference=True)
path = cfgdir / f'{label}.json'
path.write_text(json.dumps(cfg, indent=2), encoding='utf-8')
out.parent.mkdir(parents=True, exist_ok=True)
log = open(out.parent / f'{label}.log', 'w')
proc = subprocess.Popen([str(trainer), '--safe-tempo-config', str(path), '--out', str(out)], cwd=ROOT, stdout=log, stderr=subprocess.STDOUT)
print(label, 'pid', proc.pid, 'trainer sha', hashlib.sha256(trainer.read_bytes()).hexdigest()[:16], flush=True)
rc = proc.wait()
(out.parent / f'{label}.exit').write_text(str(rc))
print(label, 'exit', rc)
