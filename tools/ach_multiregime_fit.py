"""Fit identity-anchored Strategy DensePolicies from training-only native games.

The objective is an advantage-weighted imitation proxy, not an unbiased policy
value estimate. Native paired development evaluation remains mandatory.
"""
import argparse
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
    from tools.ach_multiregime_strategy import REGIMES, STRATEGY_INPUTS, STRATEGY_ACTIONS, integrity
except ModuleNotFoundError:
    from ach_multiregime_strategy import REGIMES, STRATEGY_INPUTS, STRATEGY_ACTIONS, integrity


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


def initialize(hidden, seed):
    if hidden == 0:
        w=np.zeros((4,26)); w[np.arange(4),22+np.arange(4)]=16
        return w.ravel()
    if hidden != 8: raise ValueError('hidden must be 0 or 8')
    w=np.zeros((8,26)); w[np.arange(4),22+np.arange(4)]=1
    limit=math.sqrt(6/33); w[4:,1:]=np.random.default_rng(seed).uniform(-limit,limit,(4,25))
    v=np.zeros((4,9)); v[np.arange(4),1+np.arange(4)]=16/math.tanh(1)
    return np.concatenate((w.ravel(),v.ravel()))


def logits(model,x):
    a=np.column_stack((np.ones(len(x)),x))
    if len(model)==104: return a @ model.reshape(4,26).T
    w=model[:208].reshape(8,26); v=model[208:].reshape(4,9)
    h=np.tanh(a @ w.T)
    return np.column_stack((np.ones(len(x)),h)) @ v.T


def probabilities(model,x,mask):
    if not np.all(mask.any(axis=1)): raise ValueError('empty action mask')
    z=np.where(mask, logits(model,x)/4, -np.inf); z-=z.max(axis=1,keepdims=True)
    p=np.exp(z); return p/p.sum(axis=1,keepdims=True)


def gradient(model, initial, data):
    x=data['x']; mask=data['mask']; action=data['action']
    p=probabilities(model,x,mask); p[np.arange(len(x)),action]-=1
    dz=p*(data['weight']*data['adv'])[:,None]/4
    a=np.column_stack((np.ones(len(x)),x))
    if len(model)==104: g=(dz.T @ a).ravel()
    else:
        w=model[:208].reshape(8,26); v=model[208:].reshape(4,9)
        h=np.tanh(a@w.T); ha=np.column_stack((np.ones(len(x)),h))
        gv=dz.T@ha; gw=((dz@v[:,1:])*(1-h*h)).T@a
        g=np.concatenate((gw.ravel(),gv.ravel()))
    return g+0.0001*(model-initial)


class Optimizer:
    def __init__(self, data, hidden, seed):
        self.data=data; self.model=initialize(hidden,seed); self.initial=self.model.copy()
        self.m=np.zeros_like(self.model); self.v=np.zeros_like(self.model); self.step_count=0

    def step(self):
        self.step_count+=1; step=self.step_count
        g=gradient(self.model,self.initial,self.data); norm=np.linalg.norm(g)
        if norm>5: g*=5/norm
        self.m=0.9*self.m+0.1*g; self.v=0.999*self.v+0.001*g*g
        self.model-=0.03*(self.m/(1-0.9**step))/(np.sqrt(self.v/(1-0.999**step))+1e-8)


def fit(data,hidden,seed,epochs=600):
    optimizer=Optimizer(data,hidden,seed)
    for _ in range(epochs): optimizer.step()
    return optimizer.model


def export(model):
    return {'schema_version':1,'feature_schema':'ach-strategy-policy-v1','input_names':list(STRATEGY_INPUTS),
            'action_names':list(STRATEGY_ACTIONS),'hidden':0 if len(model)==104 else 8,
            'parameters':model.tolist()}


def sha(path): return hashlib.sha256(Path(path).read_bytes()).hexdigest()
def read(path): return json.loads(Path(path).read_text(encoding='utf-8-sig'))


def load_cases(manifest,receipt):
    cases=[c for c in read(manifest)['cases'] if c['split']=='training']
    cases=[dict(c,geometry=c['map_geometry_sha256']) for c in cases]
    grouped_folds(cases); rec=read(receipt)
    if (rec.get('schema') != 'ach-phase2-selected-training-receipt-v1' or rec.get('sealed_calls') != 0
        or rec.get('manifest_sha256') != sha(manifest)
        or set(rec['completed']) != {c['case_id'] for c in cases}):
        raise ValueError('training receipt incomplete or contains unexpected cases')
    for path,digest in rec['native_ledgers'].items():
        if sha(path)!=digest: raise ValueError('native ledger hash mismatch')
    hashes={str(manifest):sha(manifest),str(receipt):sha(receipt)}; rows=[]
    for source in rec['source_receipts'].values():
        if sha(source['path']) != source['sha256']: raise ValueError('source receipt mismatch')
        hashes[source['path']]=source['sha256']
    for case in cases:
        for kind in ('map','catalog','scenario'):
            path=Path(manifest).parent/case[kind]
            if sha(path)!=case[kind+'_sha256']: raise ValueError('manifest asset hash mismatch')
            hashes[str(path)]=sha(path)
        entry=rec['completed'][case['case_id']]; path=Path(entry['result'])
        if sha(path)!=entry['sha256']: raise ValueError('case result hash mismatch')
        hashes[str(path)]=sha(path); result=read(path)
        source=rec['source_receipts'][entry['source']]
        original=read(source['path'])
        if (entry['native_case_id'] != case['native_case_id'] or entry['source'] != case['native_source']
            or entry['source_receipt_sha256'] != source['sha256']
            or original['completed'][entry['native_case_id']] != {'result':entry['result'],'sha256':entry['sha256']}
            or rec['native_ledgers'].get(entry['ledger']) != entry['ledger_sha256']
            or original['native_ledgers'].get(entry['ledger']) != entry['ledger_sha256']
            or result['case_id'] != entry['native_case_id']
            or any(result[k]!=case[k] for k in ('geometry','regime','seed'))
            or result['native']['native_ledger_sha256'] != entry['ledger_sha256']):
            raise ValueError('case identity mismatch')
        if result['native']['opening_sha256'] != rec['binary_sha256']: raise ValueError('binary mismatch')
        arms=result['arms']; native={}
        identity=export(initialize(0,0)); expected=strategy_posture_preferences(identity)
        for name in ('baseline',)+STRATEGY_ACTIONS[:3]:
            summary=arms[name]; rawpath=Path(summary['result']); raw=read(rawpath); hashes[str(rawpath)]=sha(rawpath)
            scenario_path=rawpath.parent/'scenario.json'; scenario=read(scenario_path); hashes[str(scenario_path)]=sha(scenario_path)
            policy=None if name=='baseline' else scenario['macro_strategy_per_side'][0]['posture_policy']
            if name != 'baseline' and policy != expected[name]: raise ValueError('unexpected posture policy: '+name)
            if not integrity(raw,summary,require_policy=name!='baseline',policy=policy):
                raise ValueError('native integrity failed: '+case['case_id']+' '+name)
            native[name]=raw
        baseline=arms['baseline']['score']; examples=[]
        for index,name in enumerate(STRATEGY_ACTIONS[:3]):
            advantage=math.tanh((arms[name]['score']-baseline)/10)
            side=next(s for s in native[name]['sides'] if s['side']==0)
            for item in side['macro_strategy']['decisions']:
                p=item.get('policy')
                if not p or p['action']!=index or p['action']==p['baseline'] or sum(p['mask'])<2: continue
                x=p['inputs']; b=p['baseline']
                if x[21:25] != [int(i==b) for i in range(4)]: raise ValueError('invalid baseline one-hot')
                examples.append((x,p['mask'],index,advantage))
        if not examples: raise ValueError('no eligible overrides: '+case['case_id'])
        rows.append((case,examples))
    return rows, hashes


def dataset(rows):
    x=[]; mask=[]; action=[]; adv=[]; weight=[]
    for case,examples in rows:
        for xx,mm,aa,rr in examples:
            x.append(xx);mask.append(mm);action.append(aa);adv.append(rr);weight.append(1/(len(rows)*len(examples)))
    return dict(x=np.array(x),mask=np.array(mask,dtype=bool),action=np.array(action),adv=np.array(adv),weight=np.array(weight))


def loss(model,data):
    p=probabilities(model,data['x'],data['mask'])
    return float(-np.sum(data['weight']*data['adv']*np.log(np.maximum(1e-30,p[np.arange(len(p)),data['action']]))))


def cross_validate(rows,hidden,seed,max_epochs,patience,interval=10):
    folds=grouped_folds([r[0] for r in rows]); splits=[]
    for fold in folds:
        train=dataset([r for r in rows if r[0]['geometry'] not in fold]); valid=dataset([r for r in rows if r[0]['geometry'] in fold]); splits.append((train,valid))
    optimizers=[Optimizer(t,hidden,seed) for t,_ in splits]
    curve=[]; best=float('inf'); chosen=0; stale=0
    for epoch in range(0,max_epochs+1):
        if epoch % interval == 0:
            scores=[loss(opt.model,v) for opt,(_,v) in zip(optimizers,splits)]; mean=float(np.mean(scores))
            curve.append({'epoch':epoch,'fold_losses':scores,'mean_loss':mean})
            if mean < best-1e-9: best=mean; chosen=epoch; stale=0
            else: stale+=interval
            if stale>=patience: break
        if epoch < max_epochs:
            for opt in optimizers: opt.step()
    return {'chosen_epoch':chosen,'fold_geometries':[sorted(x) for x in folds], 'curve':curve,
            'stopping_epoch':curve[-1]['epoch']}


def main():
    p=argparse.ArgumentParser(); p.add_argument('--manifest',required=True);p.add_argument('--receipt',required=True);p.add_argument('--out',required=True)
    p.add_argument('--epochs',type=int,default=600);p.add_argument('--patience',type=int,default=100);p.add_argument('--seed',type=int,default=20261130)
    args=p.parse_args(); out=Path(args.out).resolve(); root=Path('E:/ach/runs').resolve()
    if root not in out.parents or out.exists(): raise ValueError('output must be a new directory under E:/ach/runs')
    if not 10<=args.epochs<=5000 or not 10<=args.patience<=args.epochs: raise ValueError('invalid epoch bounds')
    rows,hashes=load_cases(args.manifest,args.receipt); out.mkdir(parents=True)
    report={'method':'advantage-weighted imitation of fixed-posture native trajectories; off-policy proxy, not native policy value',
            'selection_rule':read(args.receipt)['selection_rule'], 'exclusions':read(args.receipt)['exclusions'],
            'provenance_note':'Raw native result and scenario hashes recorded at ingestion; not execution-time pins. Integrity selection is outcome-conditioned.',
            'temperature_note':'Temperature 4 smooths training probabilities only; exported action selection uses unscaled runtime logits.',
            'seed':args.seed,'max_epochs':args.epochs,'patience':args.patience,'input_sha256':hashes,
            'case_examples':{c['case_id']:len(e) for c,e in rows},'candidates':{}}
    for hidden in (0,8):
        cv=cross_validate(rows,hidden,args.seed,args.epochs,args.patience)
        model=fit(dataset(rows),hidden,args.seed,cv['chosen_epoch']); path=out/f'actor-hidden-{hidden}.json'
        path.write_text(json.dumps(export(model),indent=2)+'\n',encoding='utf-8')
        cv.update({'path':str(path),'sha256':sha(path)});report['candidates'][str(hidden)]=cv
    report['trainer_sha256']=sha(__file__); (out/'fit-report.json').write_text(json.dumps(report,indent=2)+'\n',encoding='utf-8')
    print(json.dumps(report['candidates'],indent=2))

if __name__=='__main__': main()
