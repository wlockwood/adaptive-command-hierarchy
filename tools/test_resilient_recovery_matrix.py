#!/usr/bin/env python3
"""Deterministic mixed-fault recovery matrix for unattended resilient training (ACH-1281).

Exercises uncovered fault boundaries without native training/evaluation episodes:
- Pre-charge vs post-charge deadline faults (charge conservation)
- Native checkpoint commit before scheduler receipt / attempt_finished
- Exhausted final validation retries transitioning lane to failed
- Mid-run output_cap, disk_floor, and pin-tamper global blocks
- Overshoot target rejection and gate failure spillover to reserve lane
- Scheduler lock contention and unclosed-guardian refusal
- Guardian scheduler_recoveries exhaustion
- Bounded disposable OwnedProcess tree termination via Windows Job Object
"""
from __future__ import annotations

import json
import os
from pathlib import Path
import shutil
import sys
import tempfile
import time
import unittest
from unittest import mock

TOOLS_DIR = Path(__file__).resolve().parent
if str(TOOLS_DIR) not in sys.path:
    sys.path.insert(0, str(TOOLS_DIR))

import overnight_fixed_training as fixed
import resilient_training_guardian as guardian
from resilient_training_process import OwnedProcess
from resilient_training_scheduler import Scheduler, completion_code
from resilient_training_state import Journal, OutputLock
from resilient_training_test_helpers import FakeOwned, fixture, reset


class ResilientRecoveryMatrixTests(unittest.TestCase):
    def setUp(self):
        reset()

    def _drive(self, scheduler: Scheduler, clock: list[float], limit: int = 40) -> None:
        for _ in range(limit):
            if scheduler.tick():
                return
            clock[0] += 1.0
        self.fail("scheduler did not reach terminal state within step bound")

    def test_charge_fsync_interruption_keeps_recovered_charge_without_starting_worker(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            manifest = fixture(root, lanes=1, iterations=2)
            sched = Scheduler(root, manifest, clock=lambda: 1., wall=lambda: 1., factory=FakeOwned)
            try:
                with mock.patch('resilient_training_state.os.fsync', side_effect=OSError('append interrupted')):
                    with self.assertRaisesRegex(OSError, 'append interrupted'):
                        sched.tick()
                self.assertEqual(len(FakeOwned.starts), 0)
                # Full append reached the file but the in-memory publication failed.
                self.assertEqual(Journal(root).state['attempts'], 1)
                self.assertEqual(len(Journal(root).state['pending']), 1)
            finally:
                sched.lock.close()
            recovered = Scheduler(root, manifest, clock=lambda: 1., wall=lambda: 1., factory=FakeOwned)
            try:
                self.assertEqual(recovered.state['attempts'], 1)
                self.assertEqual(recovered.state['pending'], {})
                self.assertEqual(len(FakeOwned.starts), 0)
            finally:
                recovered.lock.close()

    def test_torn_journal_refuses_restart_without_repair_or_replacement(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            manifest = fixture(root, lanes=1, iterations=2)
            sched = Scheduler(root, manifest, factory=FakeOwned)
            sched.lock.close()
            path = root/'journal.jsonl'
            with path.open('ab') as stream:
                stream.write(b'{"sequence":2')
            before = path.read_bytes()
            with self.assertRaisesRegex(ValueError, 'ambiguous recovery journal'):
                Scheduler(root, manifest, factory=FakeOwned)
            self.assertEqual(path.read_bytes(), before)
            self.assertEqual(FakeOwned.starts, [])
            with OutputLock(root/'scheduler.lock'):
                pass  # failed construction released only its own lock

    def test_receipt_reader_lock_failure_preserves_charge_for_restart_adoption(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            manifest = fixture(root, lanes=1, iterations=2)
            sched = Scheduler(root, manifest, clock=lambda: 1., wall=lambda: 1., factory=FakeOwned)
            sched.tick()
            real_persist = fixed.persist
            def persist(path, value):
                if Path(path).name == 'receipt.json':
                    raise PermissionError('persistent reader lock')
                return real_persist(path, value)
            try:
                with mock.patch.object(fixed, 'persist', side_effect=persist):
                    with self.assertRaisesRegex(PermissionError, 'persistent reader lock'):
                        sched.tick()
                self.assertEqual(Journal(root).state['attempts'], 1)
                self.assertEqual(len(Journal(root).state['pending']), 1)
                self.assertEqual(len(FakeOwned.starts), 1)
            finally:
                sched.lock.close()
            recovered = Scheduler(root, manifest, clock=lambda: 1., wall=lambda: 1., factory=FakeOwned)
            try:
                self.assertEqual(recovered.state['attempts'], 1)
                self.assertEqual(recovered.state['lanes'][0]['last_commit'], 1)
                self.assertEqual(recovered.state['pending'], {})
            finally:
                recovered.lock.close()

    def test_final_results_before_receipts_are_adopted_without_recharge(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            manifest = fixture(root, lanes=1, iterations=1)
            sched = Scheduler(root, manifest, clock=lambda: 1., wall=lambda: 1., factory=FakeOwned)
            sched.tick()
            sched.tick()  # training committed; both fake final results published, not collected
            charges = sched.state['attempts']
            self.assertEqual(charges, 3)
            self.assertEqual(len(sched.state['pending']), 2)
            self.assertTrue(all(Path(j['output']).joinpath('result.json').is_file()
                                for j in sched.state['pending'].values()))
            for owned, _ in sched.running.values():
                owned.stop()  # guardian's proof of empty previous tree
            sched.lock.close()
            recovered = Scheduler(root, manifest, clock=lambda: 1., wall=lambda: 1., factory=FakeOwned)
            try:
                self.assertEqual(recovered.state['attempts'], charges)
                self.assertEqual(len(recovered.state['lanes'][0]['final_results']), 2)
                self.assertEqual(recovered.state['pending'], {})
                self.assertTrue(recovered.tick())
                self.assertEqual(len(FakeOwned.starts), 3)
            finally:
                recovered.lock.close()

    def test_cleanup_interruption_after_native_commit_leaves_pending_and_never_replaces(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            manifest = fixture(root, lanes=1, iterations=2)
            sched = Scheduler(root, manifest, clock=lambda: 1., wall=lambda: 1., factory=FakeOwned)
            sched.tick()
            def interrupted():
                raise RuntimeError('scheduler interrupted during owned cleanup')
            FakeOwned.starts[0].stop = interrupted
            try:
                for _ in range(2):
                    with self.assertRaisesRegex(RuntimeError, 'interrupted during owned cleanup'):
                        sched.tick()
                self.assertEqual(len(FakeOwned.starts), 1)
                self.assertEqual(Journal(root).state['attempts'], 1)
                self.assertEqual(len(Journal(root).state['pending']), 1)
                self.assertFalse((root/'attempts/a000000001/receipt.json').exists())
            finally:
                sched.lock.close()

    def test_pre_charge_deadline_skips_reserve_whereas_post_charge_deadline_preserves_charge(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            manifest = fixture(root, lanes=1, iterations=2)
            # Test 1: wall already past job deadline before charge_and_launch -> 0 charges.
            clock = [1.0]
            wall = [float(manifest["controls"]["train_deadline"]) + 1.0]
            sched = Scheduler(root, manifest, clock=lambda: clock[0], wall=lambda: wall[0], factory=FakeOwned)
            try:
                sched.tick()
                self.assertEqual(sched.state["attempts"], 0)
                self.assertEqual(sched.state["episodes"], 0)
                self.assertEqual(len(FakeOwned.starts), 0)
                self.assertEqual(sched.state["lanes"][0]["stage"], "unused")
            finally:
                sched.lock.close()

        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            manifest = fixture(root, lanes=1, iterations=2)
            clock = [1.0]
            calls = [0]

            # Advance wall past deadline right after reserve() runs inside charge_and_launch().
            def advancing_wall():
                calls[0] += 1
                # Wait until after tick() checks global deadlines and reaches post-reserve cutoff check.
                state_now = Journal(root).state if (root / "journal.jsonl").is_file() else None
                if (root / "attempts" / "a000000001").exists() or (state_now or {}).get("attempts", 0) > 0:
                    return float(manifest["controls"]["train_deadline"]) + 0.5
                return 10.0

            sched = Scheduler(root, manifest, clock=lambda: clock[0], wall=advancing_wall, factory=FakeOwned)
            try:
                sched.tick()
                # Charge happened cleanly BEFORE deadline abort check -> attempt must stay charged!
                self.assertEqual(sched.state["attempts"], 1)
                self.assertGreater(sched.state["episodes"], 0)
                self.assertEqual(len(FakeOwned.starts), 0)
                self.assertEqual(sched.state["pending"], {})
                # Note: attempts/a000000001 folder is created by factory(), so pre-factory
                # not_started_deadline records finish in journal.jsonl without an attempt folder.
                self.assertFalse((root / "attempts" / "a000000001" / "receipt.json").exists())
                rows = [json.loads(line) for line in (root / "journal.jsonl").read_text(encoding="utf-8").splitlines() if line]
                fin_events = [r for r in rows if r.get("event") == "attempt_finished"]
                self.assertEqual(len(fin_events), 1)
                self.assertEqual(fin_events[0]["fields"]["reason"], "not_started_deadline")
            finally:
                sched.lock.close()

    def test_commit_before_receipt_adopts_on_restart_without_recharging(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            manifest = fixture(root, lanes=1, iterations=3)
            clock = [1.0]
            sched = Scheduler(root, manifest, clock=lambda: clock[0], wall=lambda: clock[0], factory=FakeOwned)
            # First tick launches & FakeOwned commits iteration 1 synchronously, pending not yet collected.
            sched.tick()
            self.assertEqual(sched.state["attempts"], 1)
            self.assertFalse((root / "attempts" / "a000000001" / "receipt.json").exists())
            sched.lock.close()

            # Simulate crash right after native commit & before receipt.json / attempt_finished.
            recovered = Scheduler(root, manifest, clock=lambda: clock[0], wall=lambda: clock[0], factory=FakeOwned)
            try:
                self.assertEqual(recovered.state["lanes"][0]["last_commit"], 1)
                self.assertEqual(recovered.state["attempts"], 1)
                receipt = fixed.read(root / "attempts" / "a000000001" / "receipt.json")
                self.assertEqual(receipt["action"], "committed")
                self.assertEqual(receipt["reason"], "scheduler_interrupted")
                self._drive(recovered, clock)
                self.assertEqual(recovered.state["lanes"][0]["stage"], "completed")
                self.assertEqual(recovered.state["lanes"][0]["last_commit"], 3)
            finally:
                recovered.lock.close()

    def test_exhausted_final_validation_retries_retires_lane_without_comparison(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            manifest = fixture(root, lanes=1, iterations=1)
            clock = [1.0]

            class BadFinalOwned(FakeOwned):
                def __init__(self, argv, cwd, folder, **kwargs):
                    super().__init__(argv, cwd, folder, **kwargs)
                    if "--pipeline-job" in argv:
                        output = Path(argv[argv.index("--out") + 1])
                        res = fixed.read(output / "result.json")
                        res["outcome_valid"] = False
                        fixed.persist(output / "result.json", res)

            sched = Scheduler(root, manifest, clock=lambda: clock[0], wall=lambda: clock[0], factory=BadFinalOwned)
            try:
                self._drive(sched, clock)
                lane = sched.state["lanes"][0]
                self.assertTrue(sched.state["terminal"])
                self.assertEqual(lane["stage"], "failed")
                self.assertEqual(sorted(lane["final_failed"]), ["final-initial-00", "final-winner-00"])
                summary = fixed.read(root / "lanes" / "lane-00" / "final" / "summary.json")
                self.assertIsNone(summary["comparison"])
                self.assertFalse(summary["promotion"])
                self.assertNotEqual(completion_code(sched.state), 0)
            finally:
                sched.lock.close()

    def test_output_cap_and_disk_floor_block_running_workers_cleanly(self):
        for fault_mode, expected_block in (("output_cap", "output_cap"), ("disk_floor", "disk_floor")):
            with self.subTest(fault_mode=fault_mode), tempfile.TemporaryDirectory() as folder:
                root = Path(folder)
                manifest = fixture(root, lanes=1, iterations=2)
                clock = [1.0]
                FakeOwned.modes = {"lane-00": "hang"}
                sched = Scheduler(root, manifest, clock=lambda: clock[0], wall=lambda: clock[0], factory=FakeOwned)
                try:
                    sched.tick()  # starts hanging worker
                    self.assertEqual(len(sched.running), 1)
                    clock[0] += 11.0  # pass next_resource check window
                    if fault_mode == "output_cap":
                        with mock.patch("resilient_training_scheduler.fixed.tree_bytes", return_value=manifest["cap_bytes"] + 1):
                            done = sched.tick()
                    else:
                        FakeUsage = type("Usage", (), {"free": manifest["min_free_bytes"] - 1})
                        with mock.patch("shutil.disk_usage", return_value=FakeUsage()):
                            done = sched.tick()
                    self.assertTrue(done)
                    self.assertTrue(sched.state["terminal"])
                    self.assertEqual(sched.state["blocked"], expected_block)
                    self.assertTrue(all(job.cleaned for job in FakeOwned.starts))
                    self.assertEqual(sched.state["attempts"], 1)
                    self.assertEqual(sched.state["pending"], {})
                finally:
                    sched.lock.close()

    def test_overshoot_commit_and_pin_mutation_refuse_and_block(self):
        # Test 1: overshoot target iterations is rejected as checkpoint_or_gate_invalid
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            manifest = fixture(root, lanes=1, iterations=2)
            clock = [1.0]

            class OvershootOwned(FakeOwned):
                def __init__(self, argv, cwd, folder, **kwargs):
                    super().__init__(argv, cwd, folder, **kwargs)
                    if "--gradient-config" in argv:
                        run = Path(argv[argv.index("--out") + 1])
                        ckpt = fixed.read(run / "checkpoint.json")
                        ckpt["completed_iterations"] = 999  # exceeds target=1
                        fixed.persist(run / "checkpoint.json", ckpt)

            sched = Scheduler(root, manifest, clock=lambda: clock[0], wall=lambda: clock[0], factory=OvershootOwned)
            try:
                self._drive(sched, clock)
                self.assertEqual(sched.state["lanes"][0]["stage"], "failed")
                self.assertIn("invalid committed checkpoint", sched.state["lanes"][0]["training_reason"])
            finally:
                sched.lock.close()

        # Test 2: pin tampered before launch triggers global launch_validation block
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            manifest = fixture(root, lanes=1, iterations=2)
            lane_man_path = root / "lanes" / "lane-00" / "manifest.json"
            lane_man = fixed.read(lane_man_path)
            lane_man["pins"][str(root / "trainer.fake")] = fixed.sha(root / "trainer.fake")
            fixed.persist(lane_man_path, lane_man)
            # Mutate pinned trainer bytes right before first launch tick
            (root / "trainer.fake").write_bytes(b"tampered-trainer")
            clock = [1.0]
            sched = Scheduler(root, manifest, clock=lambda: clock[0], wall=lambda: clock[0], factory=FakeOwned)
            try:
                self._drive(sched, clock)
                self.assertTrue(sched.state["terminal"])
                self.assertTrue(str(sched.state["blocked"]).startswith("launch_validation:"))
                self.assertEqual(sched.state["attempts"], 0)
            finally:
                sched.lock.close()

    def test_lock_contention_refusal_and_guardian_exhaustion_or_unclean_prior(self):
        # Concurrent scheduler lock is refused without disturbing journal/status.
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            manifest = fixture(root, lanes=1, iterations=1)
            first = Scheduler(root, manifest, factory=FakeOwned)
            try:
                with self.assertRaises((OSError, ValueError)):
                    Scheduler(root, manifest, factory=FakeOwned)
            finally:
                first.lock.close()

        # Prior guardian left running=True without cleanup receipt -> refused immediately.
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            fixed.persist(root / "guardian-state.json", {"running": True, "recoveries": 0})
            manifest = {"controls": {"final_deadline": 10**12, "lease_seconds": 60, "scheduler_recoveries": 1}}
            with self.assertRaisesRegex(ValueError, "prior guardian ended without a cleanup receipt"):
                guardian.guard(root, manifest, "digest", factory=FakeOwned)

        # Guardian exhausts scheduler_recoveries after repeated non-zero exits and stops cleanly.
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            starts = []

            class ExitFail:
                def __init__(self, argv, cwd, folder, **kwargs):
                    starts.append(self)
                    Path(folder).mkdir(parents=True)
                    fixed.persist(Path(folder) / "native.json", {"pid": 42})

                def poll(self):
                    return 3

                def stop(self):
                    pass

            manifest = {"controls": {"final_deadline": 10**12, "lease_seconds": 60, "scheduler_recoveries": 1}}
            now = [100.0]

            def fake_clock():
                now[0] += 5.0
                return now[0]

            with mock.patch.object(guardian.fixed, "make_awake_clock", return_value=fake_clock), \
                    mock.patch("time.sleep", return_value=None):
                code = guardian.guard(root, manifest, "digest", factory=ExitFail)
            self.assertEqual(code, 2)
            self.assertEqual(len(starts), 2)
            status = fixed.read(root / "status.json")
            self.assertTrue(status["terminal"])
            self.assertEqual(status["blocked"], "scheduler_exit_3")
            self.assertFalse(status["promotion"])

    def test_owned_process_kills_bounded_disposable_child_and_cleans_tree(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            attempt_dir = root / "attempt-dispose"
            owned = OwnedProcess(
                [sys.executable, "-c", "import time; time.sleep(60)"],
                root,
                attempt_dir,
            )
            try:
                self.assertIsNone(owned.poll())
                self.assertTrue((attempt_dir / "owned.json").is_file())
                deadline = time.monotonic() + 5.0
                while not (attempt_dir / "native.json").is_file() and time.monotonic() < deadline:
                    time.sleep(0.05)
                self.assertTrue((attempt_dir / "native.json").is_file())
            finally:
                owned.stop()
            self.assertTrue(owned.cleaned)
            self.assertIsNone(owned.cleanup_error)
            self.assertIsNotNone(owned.poll())


if __name__ == "__main__":
    unittest.main()
