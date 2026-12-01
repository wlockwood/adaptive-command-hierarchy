"""Alternative training-only pairwise loss for Strategy fixed-posture data.

Each game-level outcome is used as a soft preference between the logged fixed
posture and the scripted baseline. This is an off-policy proxy, not an unbiased
estimate of the value of deploying a changing policy.
"""
import numpy as np
try:
    from tools import ach_multiregime_fit as base
except ModuleNotFoundError:
    import ach_multiregime_fit as base


def _pairs(data):
    x=data['x']; baseline_features=x[:,21:25]
    if not np.all((baseline_features==0)|(baseline_features==1)) or not np.all(baseline_features.sum(axis=1)==1):
        raise ValueError('scripted baseline features must be one-hot')
    baseline=np.argmax(baseline_features,axis=1); action=data['action']; mask=data['mask']
    rows=np.arange(len(x))
    if not (np.all(mask[rows,baseline]) and np.all(mask[rows,action]) and np.all(action!=baseline)):
        raise ValueError('both compared actions must be legal and distinct')
    if not np.all(np.isfinite(data['adv'])) or not np.all(np.abs(data['adv'])<=1):
        raise ValueError('advantage must be finite and bounded')
    return baseline, action, rows


def loss(model,data):
    baseline,action,rows=_pairs(data)
    z=base.logits(model,data['x']); difference=(z[rows,action]-z[rows,baseline])/4
    target=(data['adv']+1)/2
    return float(np.sum(data['weight']*np.abs(data['adv'])*(np.logaddexp(0,difference)-target*difference)))


def gradient(model,initial,data):
    baseline,action,rows=_pairs(data); x=data['x']; z=base.logits(model,x)
    difference=np.clip((z[rows,action]-z[rows,baseline])/4,-700,700)
    target=(data['adv']+1)/2
    d=(1/(1+np.exp(-difference))-target)*data['weight']*np.abs(data['adv'])/4
    dz=np.zeros((len(x),4));dz[rows,action]=d;dz[rows,baseline]=-d
    a=np.column_stack((np.ones(len(x)),x))
    if len(model)==104: g=(dz.T@a).ravel()
    else:
        w=model[:208].reshape(8,26);v=model[208:].reshape(4,9)
        h=np.tanh(a@w.T);ha=np.column_stack((np.ones(len(x)),h))
        g=np.concatenate(((((dz@v[:,1:])*(1-h*h)).T@a).ravel(),(dz.T@ha).ravel()))
    return g+0.0001*(model-initial)

class Optimizer:
    def __init__(self,data,hidden,seed):
        self.data=data; self.model=base.initialize(hidden,seed); self.initial=self.model.copy()
        self.m=np.zeros_like(self.model);self.v=np.zeros_like(self.model);self.steps=0
    def step(self):
        self.steps+=1; t=self.steps
        g=gradient(self.model,self.initial,self.data); norm=np.linalg.norm(g)
        if norm>5: g*=5/norm
        self.m=0.9*self.m+0.1*g;self.v=0.999*self.v+0.001*g*g
        self.model-=0.03*(self.m/(1-0.9**t))/(np.sqrt(self.v/(1-0.999**t))+1e-8)


def fit(data,hidden,seed,epochs):
    optimizer=Optimizer(data,hidden,seed)
    for _ in range(epochs): optimizer.step()
    return optimizer.model


def cross_validate(rows,hidden,seed,max_epochs,patience,interval=10):
    folds=base.grouped_folds([c for c,_ in rows]); splits=[]
    for fold in folds:
        train=base.dataset([r for r in rows if r[0]['geometry'] not in fold])
        valid=base.dataset([r for r in rows if r[0]['geometry'] in fold])
        splits.append((train,valid))
    optimizers=[Optimizer(train,hidden,seed) for train,_ in splits]
    curve=[];best=float('inf');chosen=0;stale=0
    for epoch in range(max_epochs+1):
        if epoch%interval==0:
            values=[loss(opt.model,valid) for opt,(_,valid) in zip(optimizers,splits)]
            mean=float(np.mean(values));curve.append({'epoch':epoch,'fold_losses':values,'mean_loss':mean})
            if mean<best-1e-9: best=mean;chosen=epoch;stale=0
            else: stale+=interval
            if stale>=patience: break
        if epoch<max_epochs:
            for opt in optimizers: opt.step()
    return {'chosen_epoch':chosen,'stopping_epoch':curve[-1]['epoch'],
            'fold_geometries':[sorted(fold) for fold in folds],'curve':curve}


def main():
    import argparse
    import json
    from pathlib import Path
    parser=argparse.ArgumentParser()
    parser.add_argument('--manifest',required=True);parser.add_argument('--receipt',required=True)
    parser.add_argument('--out',required=True)
    args=parser.parse_args()
    out=Path(args.out).resolve();root=Path('E:/ach/runs').resolve()
    if root not in out.parents or out.exists(): raise ValueError('output must be a new directory under E:/ach/runs')
    # One fixed, predeclared candidate; no development data enters this fit.
    hidden=0;seed=20261130;epochs=3000;patience=300
    rows,hashes=base.load_cases(args.manifest,args.receipt)
    cv=cross_validate(rows,hidden,seed,epochs,patience)
    model=fit(base.dataset(rows),hidden,seed,cv['chosen_epoch'])
    out.mkdir(parents=True)
    actor=out/'actor-pairwise-linear.json'
    actor.write_text(json.dumps(base.export(model),indent=2)+'\n',encoding='utf-8')
    receipt=base.read(args.receipt)
    report={'method':'advantage-weighted pairwise soft-label cross entropy; off-policy proxy, not native policy value',
            'architecture':'linear','seed':seed,'max_epochs':epochs,'patience':patience,
            'target':'(1+tanh(native paired score difference/10))/2; sample weight multiplied by absolute tanh advantage',
            'temperature_note':'temperature 4 affects training loss only; runtime actions use unscaled logits',
            'provenance_note':'Raw native result and scenario hashes recorded at ingestion, not execution time. Integrity selection is outcome-conditioned.',
            'selection_rule':receipt['selection_rule'],'exclusions':receipt['exclusions'],
            'input_sha256':hashes,'case_examples':{c['case_id']:len(e) for c,e in rows},
            'trainer_sha256':base.sha(__file__),'loader_sha256':base.sha(base.__file__),
            'actor_path':str(actor),'actor_sha256':base.sha(actor),'cross_validation':cv}
    (out/'fit-report.json').write_text(json.dumps(report,indent=2)+'\n',encoding='utf-8')
    print(json.dumps({'chosen_epoch':cv['chosen_epoch'],'stopping_epoch':cv['stopping_epoch'],
                      'actor_path':str(actor),'actor_sha256':base.sha(actor)},indent=2))


if __name__=='__main__': main()
