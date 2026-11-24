import unittest
from pathlib import Path
import tempfile
from unittest import mock

import overnight_fixed_training as fixed
import resilient_training_guardian as guardian

from resilient_training_guardian import scheduler_fault, terminal_recovery_status


class GuardianTests(unittest.TestCase):
    def test_unknown_cleanup_publishes_unknown_ownership_and_never_restarts(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            fixed.persist(root/'scheduler-heartbeat.json', dict(pid=10, loop_awake=0))
            starts = []
            class Unknown:
                def __init__(self, argv, cwd, folder, **kwargs):
                    starts.append(self)
                    Path(folder).mkdir(parents=True)
                    fixed.persist(Path(folder)/'native.json', dict(pid=10))
                def poll(self):
                    return None
                def stop(self):
                    raise RuntimeError('tree cleanup unknown')
            manifest = {'controls': dict(final_deadline=10**12, lease_seconds=60, scheduler_recoveries=8)}
            with mock.patch.object(guardian.fixed, 'make_awake_clock', return_value=lambda: 100.), \
                    self.assertRaisesRegex(RuntimeError, 'cleanup unknown'):
                guardian.guard(root, manifest, 'digest', factory=Unknown)
            status = fixed.read(root/'status.json')
            self.assertTrue(status['terminal'])
            self.assertIsNone(status['active_workers'])
            self.assertIn('cleanup unknown', status['blocked'])
            self.assertEqual(len(starts), 1)

    def test_terminal_journal_repairs_stale_status_without_native_repeat(self):
        authority = dict(terminal=True, blocked=None, attempts=4, episodes=19,
            lanes=[dict(stage='completed', training_reason='iteration_cap', last_commit=3,
                        snapshot={'completed_episodes': 17})])
        repaired = terminal_recovery_status(authority, {'terminal': False, 'active_workers': 5})
        self.assertTrue(repaired['terminal'])
        self.assertEqual(repaired['active_workers'], 0)
        self.assertEqual(repaired['completed_updates'], 3)
        self.assertEqual(repaired['charged_episodes'], 19)
    def test_old_scheduler_heartbeat_cannot_validate_replacement(self):
        beat = dict(pid=10, loop_awake=1000)
        self.assertIsNone(scheduler_fault(None, beat, 11, now=1100, started=1099, lease=60))
        self.assertEqual(scheduler_fault(None, beat, 11, now=1300, started=1000, lease=60), 'scheduler_boot_timeout')

    def test_fresh_file_does_not_hide_frozen_loop(self):
        beat = dict(pid=11, loop_awake=1000, utc='just updated')
        self.assertEqual(scheduler_fault(None, beat, 11, now=1061, started=1000, lease=60), 'scheduler_loop_lease')
        self.assertEqual(scheduler_fault(1, beat, 11, now=1001, started=1000, lease=60), 'scheduler_exit_1')


if __name__ == '__main__':
    unittest.main()
