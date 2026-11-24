"""Launch one ACH-1024 ES arm. usage: launch_es.py LABEL CAP(percase|aggN) OPT_SEED"""
import json, subprocess, sys, hashlib
from pathlib import Path
import sys
sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from _ach_paths import code_root
ROOT = code_root(__file__)
sys.path.insert(0, str(ROOT / 'runs/ach-1018'))
import evalkit as E
label, cap, seed = sys.argv[1], sys.argv[2], int(sys.argv[3])
trainer = ROOT / 'runs/ach-1024/trainer/ach-train.exe'
out = ROOT / 'runs/ach-1024/es' / label
cfgdir = ROOT / 'runs/ach-1024/es-configs'; cfgdir.mkdir(parents=True, exist_ok=True)
idx = json.loads((E.SRC / 'source-index.json').read_text(encoding='utf-8'))
train = [str(E.SRC / p) for p in idx['train']] + [str(c[1]) for c in E.cells(['d2_train']) if c[2] == 7]
dev = [str(E.SRC / p) for p in idx['development']] + [str(c[1]) for c in E.cells(['d2_dev']) if c[2] == 31]
cfg = dict(schema_version=1, train=train, development=dev, seeds=[501, 502], development_seeds=[503, 504], side=0,
           hidden=8, reward_profile='success_time_v1', generations=32, population=16, workers=5, seed=seed,
           sigma=.01, learning_rate=.003, initial_policy=str(E.W_PATH), allow_infeasible_reference=True)
if cap.startswith('agg'):
    cfg['aggregate_loss_cap'] = int(cap[3:])
path = cfgdir / f'{label}.json'; path.write_text(json.dumps(cfg, indent=2), encoding='utf-8')
out.parent.mkdir(parents=True, exist_ok=True)
log = open(out.parent / f'{label}.log', 'w')
p = subprocess.Popen([str(trainer), '--safe-tempo-config', str(path), '--out', str(out)], cwd=ROOT, stdout=log, stderr=subprocess.STDOUT)
rc = p.wait(); (out.parent / f'{label}.exit').write_text(str(rc))
