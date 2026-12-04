import unittest
from unittest.mock import patch
import numpy as np
from tools import ach_multiregime_fit as f
from tools.ach_multiregime_strategy import REGIMES

class FitTests(unittest.TestCase):
    def test_training_entrypoint_uses_matched_all_pairs(self):
        with patch('tools.ach_multiregime_all_pairs.main') as main:
            f.main()
            main.assert_called_once_with()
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
    def test_empty_mask_is_rejected(self):
        with self.assertRaises(ValueError):
            f.probabilities(f.initialize(0,1),np.zeros((1,25)),np.zeros((1,4),dtype=bool))

if __name__=='__main__': unittest.main()
