import unittest
import numpy as np
from tools import ach_multiregime_fit as f
from tools.ach_multiregime_strategy import REGIMES

class FitTests(unittest.TestCase):
    def cases(self):
        return [{'case_id':f'{r}-{i}', 'geometry':f'{r}-{i}', 'regime':r, 'split':'training', 'seed':j*4+i} for j,r in enumerate(REGIMES) for i in range(4)]
    def test_grouped_folds_and_development_rejected(self):
        cases=self.cases(); folds=f.grouped_folds(cases)
        self.assertEqual([len(x) for x in folds], [4]*4)
        self.assertEqual(len(set.union(*map(set,folds))), 16)
        cases[0]['split']='development'
        with self.assertRaises(ValueError): f.grouped_folds(cases)
    def test_identity_and_legal_mask(self):
        rng=np.random.default_rng(9); x=rng.random((4,25)); x[:,21:25]=np.eye(4)
        for hidden in (0,8):
            model=f.initialize(hidden,19)
            np.testing.assert_allclose(f.logits(model,x), 16*np.eye(4), atol=1e-12)
            mask=np.ones((4,4),dtype=bool); mask[:,0]=False
            self.assertTrue(np.all(f.probabilities(model,x,mask)[:,0]==0))
    def test_cross_validation_stays_within_training_cases(self):
        rows=[]
        for case in self.cases():
            x=[0.0]*25; x[21]=1.0
            rows.append((case,[(x,[True,True,False,False],1,0.5)]))
        result=f.cross_validate(rows,0,7,max_epochs=20,patience=20,interval=10)
        self.assertEqual(len(result['fold_geometries']),4)
        self.assertEqual(sum(map(len,result['fold_geometries'])),16)
        self.assertIn(result['chosen_epoch'],(0,10,20))
        self.assertEqual(result['stopping_epoch'],20)

    def test_empty_mask_is_rejected(self):
        with self.assertRaises(ValueError):
            f.probabilities(f.initialize(0,1),np.zeros((1,25)),np.zeros((1,4),dtype=bool))

    def test_optimizes_deterministically(self):
        x=np.zeros((8,25)); x[:,21]=1; x[:,0]=1
        data={'x':x, 'mask':np.ones((8,4),dtype=bool), 'action':np.ones(8,dtype=int), 'adv':np.ones(8), 'weight':np.ones(8)/8}
        for hidden in (0,8):
            a=f.fit(data,hidden,7,epochs=20); b=f.fit(data,hidden,7,epochs=20)
            np.testing.assert_array_equal(a,b)
            self.assertGreater(f.logits(a,x)[0,1], f.logits(f.initialize(hidden,7),x)[0,1])
            self.assertEqual(len(f.export(a)['parameters']),104 if hidden==0 else 244)

if __name__=='__main__': unittest.main()
