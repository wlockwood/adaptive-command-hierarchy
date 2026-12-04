import unittest
from pathlib import Path
from unittest.mock import patch

from tools import run_unfiltered_strategy_development as dev


class DevelopmentSelectionTests(unittest.TestCase):
    def test_selected_model_must_be_best_converged_cv_architecture(self):
        def candidate(score):
            selected = {'l2': 0.01, 'learning_rate': 0.03, 'chosen_epoch': 20,
                        'stopping_epoch': 50, 'best_loss': score}
            grid = [dict(selected, l2=l2, learning_rate=rate, best_loss=score + 1)
                    for l2 in (0.001, 0.01, 0.05, 0.2) for rate in (0.01, 0.03)]
            grid[3] = dict(selected)
            return {'selected': selected, 'grid': grid, 'interior_minimum': True}
        report = {'status': 'selected', 'selected_hidden': 0, 'max_epochs': 100,
                  'candidates': {'0': candidate(0.1), '8': candidate(0.2)}}
        dev.validate_cv_selection(report)
        report['selected_hidden'] = 8
        with self.assertRaises(ValueError): dev.validate_cv_selection(report)
        report['selected_hidden'] = 0
        report['candidates']['0']['selected']['chosen_epoch'] = 0
        with self.assertRaises(ValueError): dev.validate_cv_selection(report)

    def test_checkpoint_must_match_winning_architecture_and_cv_hash(self):
        path = Path('E:/ach/runs/example/actor.json').resolve()
        report = {'selected_hidden': 0, 'selected_sha256': 'digest',
                  'candidates': {'0': {'path': str(path), 'sha256': 'digest'}}}
        with patch.object(dev.census, 'sha256', return_value='digest'), \
             patch.object(dev.panel, 'valid_policy', return_value=True):
            dev.validate_selected_checkpoint(report, path, path.parent, {'hidden': 0})
            with self.assertRaises(ValueError):
                dev.validate_selected_checkpoint(report, path, path.parent, {'hidden': 8})
            report['candidates']['0']['sha256'] = 'other'
            with self.assertRaises(ValueError):
                dev.validate_selected_checkpoint(report, path, path.parent, {'hidden': 0})


if __name__ == '__main__':
    unittest.main()
