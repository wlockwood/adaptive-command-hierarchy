import unittest
import numpy as np
from tools import ach_multiregime_fit as base
from tools import ach_multiregime_pairwise as pair

class PairwiseTests(unittest.TestCase):
    def data(self, advantage):
        x=np.zeros((4,25)); x[:,21]=1
        return dict(x=x,mask=np.tile([True,True,False,False],(4,1)),
                    action=np.ones(4,dtype=int),adv=np.full(4,advantage),weight=np.ones(4)/4)
    def test_loss_is_nonnegative_and_target_bounded(self):
        for adv in (-1.0,0.0,1.0):
            d=self.data(adv); m=base.initialize(0,1)
            self.assertGreaterEqual(pair.loss(m,d),0)
            self.assertTrue(np.isfinite(pair.loss(m,d)))
    def test_signed_preferences_reverse_gradient(self):
        m=base.initialize(0,1); positive=self.data(1); negative=self.data(-1)
        gp=pair.gradient(m,m,positive).reshape(4,26)
        gn=pair.gradient(m,m,negative).reshape(4,26)
        self.assertLess(gp[1,0],0)
        self.assertGreater(gn[1,0],0)
    def test_zero_advantage_has_no_influence(self):
        d=self.data(0); m=base.initialize(0,1)
        self.assertEqual(pair.loss(m,d),0)
        np.testing.assert_array_equal(pair.gradient(m,m,d),np.zeros_like(m))
    def test_mask_and_baseline_validation(self):
        d=self.data(1); d['mask'][:,1]=False
        with self.assertRaises(ValueError): pair.loss(base.initialize(0,1),d)
        d=self.data(1); d['x'][:,21:25]=0
        with self.assertRaises(ValueError): pair.loss(base.initialize(0,1),d)
    def test_training_is_deterministic_and_cross_validates(self):
        cases=[]
        for regime in base.REGIMES:
            for index in range(4):
                case={'case_id':regime+str(index),'geometry':regime+str(index),
                      'regime':regime,'split':'training','seed':base.REGIMES.index(regime)*4+index}
                x=[0.0]*25; x[21]=1.0
                cases.append((case,[(x,[True,True,False,False],1,0.5)]))
        first=pair.cross_validate(cases,0,9,20,20)
        self.assertEqual(first,pair.cross_validate(cases,0,9,20,20))
        self.assertEqual(len(first['fold_geometries']),4)
        self.assertEqual(len(first['curve']),3)

    def test_gradient_matches_finite_difference(self):
        d=self.data(0.5); model=base.initialize(0,1); grad=pair.gradient(model,model,d)
        eps=1e-5; index=26
        a=model.copy();b=model.copy();a[index]+=eps;b[index]-=eps
        numerical=(pair.loss(a,d)-pair.loss(b,d))/(2*eps)
        self.assertAlmostEqual(grad[index],numerical,places=7)
        model=base.initialize(8,1); grad=pair.gradient(model,model,d); index=208+1
        a=model.copy();b=model.copy();a[index]+=eps;b[index]-=eps
        numerical=(pair.loss(a,d)-pair.loss(b,d))/(2*eps)
        self.assertAlmostEqual(grad[index],numerical,places=7)

if __name__=='__main__': unittest.main()
