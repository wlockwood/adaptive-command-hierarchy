"""Strategy policy primitives and matched native training entry point."""
from collections import Counter
import hashlib
import json
import math
from pathlib import Path
import numpy as np
try:
    from tools.ach_hierarchical_grounding import strategy_posture_preferences
except ModuleNotFoundError:
    from ach_hierarchical_grounding import strategy_posture_preferences
try:
    from tools.ach_multiregime_strategy import REGIMES, STRATEGY_INPUTS, STRATEGY_INPUTS_V2, STRATEGY_ACTIONS, integrity
except ModuleNotFoundError:
    from ach_multiregime_strategy import REGIMES, STRATEGY_INPUTS, STRATEGY_INPUTS_V2, STRATEGY_ACTIONS, integrity


def grouped_folds(cases):
    if len(cases) != 16 or any(c['split'] != 'training' for c in cases):
        raise ValueError('exactly 16 training cases required')
    for key in ('case_id', 'geometry', 'seed'):
        if len({c[key] for c in cases}) != 16:
            raise ValueError('duplicate ' + key)
    if Counter(c['regime'] for c in cases) != {r:4 for r in REGIMES}:
        raise ValueError('four cases per regime required')
    folds=[set() for _ in range(4)]
    for regime in REGIMES:
        for i, c in enumerate(sorted((c for c in cases if c['regime']==regime), key=lambda c:c['geometry'])):
            folds[i].add(c['geometry'])
    return folds


def initialize(hidden, seed, schema='v1'):
    if schema not in ('v1', 'v2'): raise ValueError('unsupported feature schema')
    count = 25 if schema == 'v1' else 32
    width = count + 1
    if hidden == 0:
        w=np.zeros((4,width)); w[np.arange(4),22+np.arange(4)]=16
        return w.ravel()
    if hidden != 8: raise ValueError('hidden must be 0 or 8')
    w=np.zeros((8,width)); w[np.arange(4),22+np.arange(4)]=1
    limit=math.sqrt(6/(count+8)); w[4:,1:]=np.random.default_rng(seed).uniform(-limit,limit,(4,count))
    v=np.zeros((4,9)); v[np.arange(4),1+np.arange(4)]=16/math.tanh(1)
    return np.concatenate((w.ravel(),v.ravel()))


def logits(model,x):
    a=np.column_stack((np.ones(len(x)),x))
    width=x.shape[1]+1
    if len(model)==4*width: return a @ model.reshape(4,width).T
    if len(model)!=8*width+36: raise ValueError('model width differs from inputs')
    w=model[:8*width].reshape(8,width); v=model[8*width:].reshape(4,9)
    h=np.tanh(a @ w.T)
    return np.column_stack((np.ones(len(x)),h)) @ v.T


def probabilities(model,x,mask):
    if not np.all(mask.any(axis=1)): raise ValueError('empty action mask')
    z=np.where(mask, logits(model,x)/4, -np.inf); z-=z.max(axis=1,keepdims=True)
    p=np.exp(z); return p/p.sum(axis=1,keepdims=True)


def export(model):
    forms={104:('v1',0),244:('v1',8),132:('v2',0),300:('v2',8)}
    schema,hidden=forms[len(model)]
    return {'schema_version':1,'feature_schema':'ach-strategy-policy-'+schema,'input_names':list(STRATEGY_INPUTS if schema=='v1' else STRATEGY_INPUTS_V2),
            'action_names':list(STRATEGY_ACTIONS),'hidden':hidden,
            'parameters':model.tolist()}


def sha(path): return hashlib.sha256(Path(path).read_bytes()).hexdigest()
def read(path): return json.loads(Path(path).read_text(encoding='utf-8-sig'))


def main():
    try:
        from tools.ach_multiregime_all_pairs import main as matched_main
    except ModuleNotFoundError:
        from ach_multiregime_all_pairs import main as matched_main
    matched_main()


if __name__ == '__main__':
    main()
