import unittest

from tools import ach_multiregime_all_pairs as matched
from tools import ach_multiregime_pairwise as pairwise


class PairwiseEntrypointTests(unittest.TestCase):
    def test_pairwise_entrypoint_uses_matched_trainer(self):
        self.assertIs(pairwise.main, matched.main)
        self.assertIs(pairwise.loss, matched.loss)
        self.assertIs(pairwise.cross_validate, matched.cross_validate)


if __name__ == '__main__':
    unittest.main()
