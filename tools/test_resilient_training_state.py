import copy
import json
from pathlib import Path
import tempfile
import unittest

import resilient_training_state as state


class JournalTests(unittest.TestCase):
    def test_replays_precharged_attempt_without_refund(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            journal = state.Journal(root)
            value = {'attempts': 0, 'episodes': 0, 'pending': {}}
            state.reserve(value, {'id': 'a', 'episodes': 7, 'kind': 'train'},
                          {'attempts': 2, 'episodes': 10})
            journal.commit(value, 'reserved')
            recovered = state.Journal(root).state
            self.assertEqual(recovered, value)
            self.assertEqual(recovered['episodes'], 7)
            with self.assertRaises(ValueError):
                state.reserve(recovered, {'id': 'b', 'episodes': 7, 'kind': 'train'},
                              {'attempts': 2, 'episodes': 10})
            self.assertEqual(state.Journal(root).state, value)

    def test_duplicate_job_and_final_budget_cannot_be_spent_on_training(self):
        value = {'attempts': 0, 'episodes': 0, 'pending': {}}
        limits = {'attempts': 3, 'episodes': 12, 'training_attempts': 1, 'training_episodes': 7}
        job = {'id': 'a', 'episodes': 7, 'kind': 'train'}
        state.reserve(value, job, limits)
        before = copy.deepcopy(value)
        for other in (job, {'id': 'b', 'episodes': 1, 'kind': 'train'}):
            with self.assertRaises(ValueError):
                state.reserve(value, other, limits)
            self.assertEqual(value, before)
        state.reserve(value, {'id': 'c', 'episodes': 1, 'kind': 'final'}, limits)
        self.assertEqual(value['episodes'], 8)

    def test_torn_or_modified_ledger_is_refused(self):
        with tempfile.TemporaryDirectory() as folder:
            journal = state.Journal(Path(folder))
            journal.commit({'attempts': 0, 'episodes': 0}, 'initial')
            path = Path(folder)/'journal.jsonl'
            original = path.read_bytes()
            path.write_bytes(original + b'{"unfinished":')
            with self.assertRaises(ValueError):
                state.Journal(Path(folder))
            row = json.loads(original)
            row['state']['episodes'] = 99
            path.write_text(json.dumps(row)+'\n')
            with self.assertRaises(ValueError):
                state.Journal(Path(folder))

    def test_lock_excludes_another_owner_and_releases(self):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder)/'owner.lock'
            with state.OutputLock(path):
                with self.assertRaises((OSError, ValueError)):
                    state.OutputLock(path)
            with state.OutputLock(path):
                pass


if __name__ == '__main__':
    unittest.main()
