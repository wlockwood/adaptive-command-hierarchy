"""Tests for watch_resilient_training.py.

Fixtures are written by the real Scheduler/Journal/guardian helpers (with the
checked-in fake native boundary) inside temporary directories; no real run
directory is read, nothing native or Cargo-related is started.
Run: python -B -m unittest test_watch_resilient_training   (from tools/)
"""
import contextlib
import copy
import hashlib
import io
import json
import os
from pathlib import Path
import tempfile
import time
import unittest
from unittest import mock

import overnight_fixed_training as fixed
from resilient_training_guardian import terminal_recovery_status
from resilient_training_scheduler import Scheduler
from resilient_training_state import Journal
from resilient_training_test_helpers import FakeOwned, fixture, reset
import watch_resilient_training as watch


def tree_digest(root):
    """Names, sizes, mtimes and bytes of everything below root (lock files: metadata only)."""
    entries = {}
    for path in sorted(Path(root).rglob('*')):
        rel = path.relative_to(root).as_posix()
        if path.is_dir():
            entries[rel] = ('dir',)
            continue
        stat = path.stat()
        body = None if path.suffix == '.lock' else hashlib.sha256(path.read_bytes()).hexdigest()
        entries[rel] = ('file', body, stat.st_size, stat.st_mtime_ns)
    return entries


class Campaign:
    """A synthetic campaign produced by the real writers."""

    def __init__(self, root, lanes=2, iterations=3):
        reset()
        self.root = Path(root)
        self.root.mkdir(parents=True, exist_ok=True)
        manifest = fixture(self.root, lanes=lanes, iterations=iterations)
        wall = time.time()
        manifest['controls'].update(train_deadline=wall + 3600, final_deadline=wall + 7200, workers=2)
        self.manifest = manifest
        fixed.persist(self.root / 'resilient-manifest.json', dict(
            format='ach-resilient-fixed-ppo-v1', created_utc=fixed.stamp(), controls=manifest['controls'],
            lanes=manifest['lanes'], limits=manifest['limits'], cap_bytes=manifest['cap_bytes'],
            min_free_bytes=0, promotion=False))
        self.clock = [0.]
        self.scheduler = Scheduler(self.root, manifest, clock=lambda: self.clock[0], factory=FakeOwned)

    def tick(self, count=1):
        for _ in range(count):
            self.clock[0] += 11
            self.scheduler.tick()
        return self

    def run_to_terminal(self, limit=300):
        for _ in range(limit):
            self.tick()
            if self.scheduler.state['terminal']:
                return self
        raise AssertionError('fixture campaign did not finish')

    def activity(self, attempt='a000000001', **values):
        body = dict(phase='rollouts', finished_episodes=4, total_episodes=10, native_ticks=50, active_workers=2)
        body.update(values)
        folder = self.root / 'attempts' / attempt
        folder.mkdir(parents=True, exist_ok=True)
        fixed.persist(folder / 'activity.json', body)

    def release(self):
        self.scheduler.lock.close()

    def observer(self, offset=1.0):
        base = time.time()
        return watch.Observer(self.root, clock=lambda: base + offset, sleep=lambda _: None)

    def snapshot(self, offset=1.0):
        return self.observer(offset).observe()


def active_campaign(root):
    """Training attempt hung inside the fake native boundary, trainer activity published."""
    campaign = Campaign(root)
    FakeOwned.modes = {'--gradient-config': 'hang'}
    campaign.tick(2)
    campaign.activity()
    campaign.tick(1)  # scheduler reads activity; status refreshes
    campaign.release()
    return campaign


class SnapshotStateTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)

    def test_active_reports_distinct_counters_without_claiming_health(self):
        campaign = active_campaign(self.root)
        snap = campaign.snapshot()
        self.assertEqual(snap['campaign']['state'], 'active')
        self.assertEqual(snap['freshness']['verdict'], 'fresh')
        counters = snap['counters']
        self.assertEqual(counters['committed_updates']['value'], 0)
        self.assertEqual(counters['committed_episodes']['value'], 0)
        self.assertEqual(counters['charged']['attempts'], 1)
        self.assertEqual(counters['charged']['training_attempts'], 1)
        self.assertEqual(counters['charged']['episodes'], 8)
        self.assertEqual(counters['pending_attempts'], 1)
        self.assertEqual(counters['pending_reserved_episodes'], 8)
        self.assertEqual(counters['remaining_allowance']['attempts'], counters['limits']['attempts'] - 1)
        self.assertEqual(snap['workers']['active'], 2)
        self.assertEqual(snap['workers']['reserved'], 2)
        attempt = snap['attempts'][0]
        self.assertEqual(attempt['activity']['finished_episodes'], 4)
        self.assertEqual(attempt['controller_reported']['phase'], 'rollouts')
        self.assertEqual(snap['next_check']['code'], 'confirm_counters_advance')
        self.assertIn('not evidence of progress', snap['next_check']['text'])
        self.assertEqual(snap['progress']['last_durable_commit_utc'], watch.UNKNOWN)
        self.assertEqual(snap['progress']['observed_in_session']['mode'], 'single_observation')
        text = watch.render_text(snap).lower()
        self.assertNotIn('healthy', text)

        def keys(value):
            if isinstance(value, dict):
                for key, item in value.items():
                    yield key
                    yield from keys(item)
            elif isinstance(value, list):
                for item in value:
                    yield from keys(item)
        self.assertFalse([k for k in keys(snap) if 'cpu' in k.lower() or 'util' in k.lower()])
        self.assertIn('Neither is CPU utilization', snap['workers']['note'])
        self.assertIn('train', snap['cutoffs'])
        self.assertTrue(snap['cutoffs']['train']['utc'].endswith('+00:00'))
        self.assertGreater(snap['cutoffs']['final']['seconds_remaining'], 3000)

    def test_committed_charged_and_training_counters_never_merge(self):
        campaign = Campaign(self.root)
        campaign.run_to_terminal()
        campaign.release()
        snap = campaign.snapshot()
        counters = snap['counters']
        state = campaign.scheduler.state
        self.assertEqual(counters['committed_updates']['value'], sum(l['last_commit'] for l in state['lanes']))
        self.assertEqual(counters['committed_episodes']['value'],
                         sum(l['snapshot']['completed_episodes'] for l in state['lanes']))
        charged = counters['charged']
        self.assertEqual((charged['attempts'], charged['episodes'], charged['training_attempts'],
                          charged['training_episodes']),
                         (state['attempts'], state['episodes'], state['training_attempts'],
                          state['training_episodes']))
        self.assertGreater(charged['attempts'], charged['training_attempts'])
        self.assertGreater(charged['attempts'], counters['committed_updates']['value'])
        self.assertNotEqual(charged['episodes'], counters['committed_episodes']['value'])

    def test_terminal_complete_with_final_pairs_and_stale_liveness_is_not_stale(self):
        campaign = Campaign(self.root)
        campaign.run_to_terminal()
        campaign.release()
        snap = campaign.snapshot(offset=100000)  # liveness files are very old, but the campaign is over
        self.assertEqual(snap['campaign']['state'], 'terminal_complete')
        self.assertEqual(snap['final_pairs']['status'], 'complete')
        self.assertTrue(all(l['final']['complete_pairs'] == 1 for l in snap['lanes'] if l['final']['status'] != 'not_reached'))
        self.assertEqual(snap['workers']['active'], 0)
        self.assertEqual(snap['next_check']['code'], 'review_terminal_evidence')
        self.assertIn('not evidence of learning benefit', snap['next_check']['text'])

    def test_terminal_status_reconstructed_by_guardian_is_still_read(self):
        campaign = Campaign(self.root)
        campaign.run_to_terminal()
        campaign.release()
        authority = Journal(self.root).state
        fixed.persist(self.root / 'status.json', terminal_recovery_status(authority, fixed.read(self.root / 'status.json')))
        snap = campaign.snapshot()
        self.assertEqual(snap['campaign']['state'], 'terminal_complete')

    def test_stale_heartbeat_makes_workers_unknown_and_names_process_check(self):
        campaign = active_campaign(self.root)
        snap = campaign.snapshot(offset=600)
        self.assertEqual(snap['campaign']['state'], 'stale')
        self.assertEqual(snap['freshness']['verdict'], 'stale')
        self.assertEqual(snap['workers']['active'], watch.UNKNOWN)
        self.assertEqual(snap['workers']['last_reported_active'], 2)
        self.assertEqual(snap['next_check']['code'], 'verify_processes')
        self.assertIn(str(snap['freshness']['scheduler_pid']), snap['next_check']['text'])
        self.assertIn('guardian', snap['next_check']['text'])

    def test_either_stale_liveness_record_alone_makes_the_campaign_stale(self):
        campaign = active_campaign(self.root)
        offset = 600
        later = watch.iso(time.time() + offset)
        status = fixed.read(self.root / 'status.json')
        status['utc'] = later  # status looks fresh, heartbeat is 10 minutes old
        fixed.persist(self.root / 'status.json', status)
        snap = campaign.snapshot(offset=offset)
        self.assertEqual(snap['campaign']['state'], 'stale')
        self.assertEqual(snap['freshness']['reason'], 'heartbeat_older_than_lease')
        beat = fixed.read(self.root / 'scheduler-heartbeat.json')
        beat['utc'] = later
        fixed.persist(self.root / 'scheduler-heartbeat.json', beat)
        status['utc'] = fixed.stamp()  # heartbeat fresh, status old
        fixed.persist(self.root / 'status.json', status)
        snap = campaign.snapshot(offset=offset)
        self.assertEqual(snap['campaign']['state'], 'stale')
        self.assertEqual(snap['freshness']['reason'], 'status_older_than_allowed')

    def test_recovering_lane_after_failed_attempt(self):
        campaign = Campaign(self.root)
        FakeOwned.modes = {'--gradient-config': 'fail'}
        campaign.tick(2)
        campaign.release()
        snap = campaign.snapshot()
        self.assertEqual(snap['campaign']['state'], 'recovering')
        self.assertEqual(snap['lanes'][0]['stage'], 'recovering')
        self.assertEqual(snap['recovery']['lanes_in_recovery'], [0])
        self.assertEqual(snap['recovery']['lane_recoveries_total'], 1)
        self.assertEqual(snap['next_check']['code'], 'confirm_recovery_commits')
        self.assertEqual(snap['counters']['committed_updates']['value'], 0)
        # failed work stays charged (the reserve lane was also started while lane 0 backs off)
        self.assertEqual(snap['counters']['charged']['attempts'], campaign.scheduler.state['attempts'])
        self.assertGreaterEqual(snap['counters']['charged']['attempts'], 1)

    def test_recovering_guardian_between_scheduler_attempts(self):
        campaign = active_campaign(self.root)
        fixed.persist(self.root / 'guardian-state.json', dict(
            utc=fixed.stamp(), recoveries=1, running=False, next_action='recover_scheduler',
            reason='scheduler_loop_lease'))
        with (self.root / 'guardian-events.jsonl').open('ab') as stream:
            stream.write(json.dumps(dict(utc=fixed.stamp(), reason='scheduler_loop_lease', recoveries=0,
                                         cleanup='owned tree confirmed empty')).encode() + b'\n')
        snap = campaign.snapshot(offset=70)  # heartbeat is past its 60 s lease, guardian record is recent
        self.assertEqual(snap['campaign']['state'], 'recovering')
        self.assertEqual(snap['recovery']['guardian']['recoveries'], 1)
        self.assertEqual(snap['recovery']['guardian']['last_event']['reason'], 'scheduler_loop_lease')
        # an old recovery record does not stay "recovering": the guardian does not relaunch itself
        self.assertEqual(campaign.snapshot(offset=100000)['campaign']['state'], 'stale')

    def test_failed_blocked_campaign(self):
        campaign = Campaign(self.root)
        FakeOwned.modes = {'--gradient-config': 'hang'}
        campaign.tick(2)
        campaign.scheduler.block('disk_floor')
        campaign.tick()
        campaign.release()
        snap = campaign.snapshot(offset=5000)
        self.assertEqual(snap['campaign']['state'], 'failed')
        self.assertEqual(snap['campaign']['blocked'], 'disk_floor')
        self.assertEqual(snap['next_check']['code'], 'inspect_preserved_evidence')
        self.assertIn('disk_floor', snap['next_check']['text'])
        self.assertIn('Preserve', snap['next_check']['text'])

    def test_terminal_with_incomplete_final_pairs(self):
        campaign = Campaign(self.root)
        campaign.run_to_terminal()
        campaign.release()
        journal = Journal(self.root)  # real writer appends a correctly chained row
        state = copy.deepcopy(journal.state)
        lane = next(l for l in state['lanes'] if l['final_results'])
        removed = 'final-winner-00'
        lane['final_results'].pop(removed)
        lane['final_failed'].append(removed)
        lane['stage'] = 'failed'
        journal.commit(state, 'lane_final', lane=0, complete=False)
        snap = campaign.snapshot()
        self.assertEqual(snap['campaign']['state'], 'terminal_incomplete_final')
        self.assertEqual(snap['final_pairs']['status'], 'incomplete')
        incomplete = [l for l in snap['lanes'] if l['final']['status'] == 'incomplete'][0]
        self.assertEqual(incomplete['final']['complete_pairs'], 0)
        self.assertEqual(incomplete['final']['missing_keys'], [removed])
        self.assertEqual(incomplete['final']['failed_keys'], [removed])
        self.assertEqual(snap['next_check']['code'], 'inspect_incomplete_finals')
        self.assertIn('Do not relaunch or repair', snap['next_check']['text'])

    def test_explicit_pause_only_when_represented_and_fresh(self):
        campaign = active_campaign(self.root)
        self.assertNotEqual(campaign.snapshot()['campaign']['state'], 'paused')  # never inferred
        status = fixed.read(self.root / 'status.json')
        status.update(paused=True)
        fixed.persist(self.root / 'status.json', status)
        self.assertEqual(campaign.snapshot()['campaign']['state'], 'paused')
        stale = campaign.snapshot(offset=600)
        self.assertEqual(stale['campaign']['state'], 'stale')
        self.assertIn('pause_claim_stale', [r['code'] for r in stale['campaign']['reasons']])

    def test_unknown_when_evidence_is_missing_or_unverifiable(self):
        empty = watch.Observer(self.root, clock=lambda: time.time()).observe()
        self.assertEqual(empty['campaign']['state'], 'unknown')
        missing = watch.Observer(self.root / 'nope').observe()
        self.assertEqual(missing['campaign']['state'], 'unknown')
        self.assertEqual(missing['next_check']['code'], 'locate_campaign')

        campaign = active_campaign(self.root / 'a')
        (campaign.root / 'scheduler-heartbeat.json').unlink()
        snap = campaign.snapshot()
        self.assertEqual(snap['campaign']['state'], 'unknown')
        self.assertEqual(snap['freshness']['verdict'], watch.UNKNOWN)
        self.assertEqual(snap['workers']['active'], watch.UNKNOWN)

        broken = active_campaign(self.root / 'b')
        journal = broken.root / 'journal.jsonl'
        data = bytearray(journal.read_bytes())
        data[40] ^= 0x01
        journal.write_bytes(bytes(data))
        before = tree_digest(broken.root)
        snap = broken.snapshot()
        self.assertEqual(snap['campaign']['state'], 'unknown')
        self.assertEqual(snap['sources']['journal']['status'], 'invalid')
        self.assertIn('error', snap['sources']['journal'])
        self.assertEqual(tree_digest(broken.root), before)  # never repaired

    def test_torn_journal_tail_is_a_warning_and_verified_prefix_is_used(self):
        campaign = active_campaign(self.root)
        with (self.root / 'journal.jsonl').open('ab') as stream:
            stream.write(b'{"sequence": 99, "partial')
        snap = campaign.snapshot()
        self.assertIn('journal_torn_tail', [w['code'] for w in snap['warnings']])
        self.assertEqual(snap['sources']['journal']['status'], 'ok')
        self.assertEqual(snap['counters']['charged']['attempts'], 1)

    def test_status_newer_than_journal_with_different_charge_is_flagged(self):
        campaign = active_campaign(self.root)
        status = fixed.read(self.root / 'status.json')
        status['charged_attempts'] += 5
        status['utc'] = fixed.stamp()
        fixed.persist(self.root / 'status.json', status)
        snap = campaign.snapshot()
        self.assertIn('status_journal_mismatch', [w['code'] for w in snap['warnings']])
        self.assertEqual(snap['counters']['charged']['attempts'], 1)  # journal wins

    def test_monitor_does_not_take_the_scheduler_lock(self):
        campaign = Campaign(self.root)
        FakeOwned.modes = {'--gradient-config': 'hang'}
        campaign.tick(3)  # scheduler.lock is still held by this process
        try:
            snap = campaign.snapshot()
            self.assertEqual(snap['campaign']['state'], 'active')
        finally:
            campaign.release()


class ReadOnlyTests(unittest.TestCase):
    def test_observing_leaves_every_source_byte_and_name_unchanged(self):
        with tempfile.TemporaryDirectory() as folder:
            roots = {}
            roots['active'] = active_campaign(Path(folder) / 'active')
            roots['recovering'] = Campaign(Path(folder) / 'recovering')
            FakeOwned.modes = {'--gradient-config': 'fail'}
            roots['recovering'].tick(2)
            roots['recovering'].release()
            roots['terminal'] = Campaign(Path(folder) / 'terminal').run_to_terminal()
            roots['terminal'].release()
            roots['empty'] = Path(folder) / 'empty'
            roots['empty'].mkdir()
            for name, item in roots.items():
                root = item.root if isinstance(item, Campaign) else item
                before = tree_digest(root)
                for offset in (1, 700, 100000):
                    base = time.time()
                    watch.Observer(root, clock=lambda: base + offset).observe()
                out = io.StringIO()
                self.assertEqual(watch.main(['--campaign', str(root), '--json'], out=out), 0, name)
                self.assertEqual(watch.main(['--campaign', str(root)], out=out), 0, name)
                observer = watch.Observer(root, sleep=lambda _: None)
                watch.run(observer, polls=3, interval=1.0, quiet_interval=1.0, out=out, sleep=lambda _: None)
                self.assertEqual(tree_digest(root), before, name)

    def test_module_opens_files_for_reading_only(self):
        source = Path(watch.__file__).read_text()
        for forbidden in ("'wb'", "'ab'", "'w'", "'a'", "'a+b'", "write_text", "write_bytes", "unlink(",
                          "rmtree", "os.remove", "os.rename", "os.replace", "subprocess", "os.kill",
                          "mkdir", "persist(", "OutputLock", "msvcrt", "fcntl"):
            self.assertNotIn(forbidden, source, forbidden)


class PollingTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.campaign = active_campaign(Path(self.temp.name))
        self.root = self.campaign.root
        self.moments = [0.0]
        self.base = time.time()

    def keep_alive(self, step):
        """Re-stamp liveness records as a running scheduler would, in the fake clock's time."""
        stamp = watch.iso(self.base + 1 + self.moments[0])
        for name in ('scheduler-heartbeat.json', 'status.json'):
            body = fixed.read(self.root / name)
            body['utc'] = stamp
            fixed.persist(self.root / name, body)

    def drive(self, mutate, polls, quiet=0.0, interval=10.0, max_seconds=None, as_json=False):
        steps = []

        def sleep(seconds):
            self.moments[0] += seconds
            steps.append(len(steps))
            mutate(len(steps))

        out = io.StringIO()
        base = self.base
        observer = watch.Observer(self.root, clock=lambda: base + 1 + self.moments[0], sleep=lambda _: None)
        emitted = watch.run(observer, polls=polls, interval=interval, max_seconds=max_seconds,
                            quiet_interval=quiet, as_json=as_json, out=out, sleep=sleep,
                            monotonic=lambda: self.moments[0])
        return emitted, out.getvalue(), observer

    def test_unchanged_polls_are_silent_and_heartbeat_churn_is_not_a_change(self):
        def churn(step):
            beat = fixed.read(self.root / 'scheduler-heartbeat.json')
            beat.update(loop_sequence=beat['loop_sequence'] + 1, utc=fixed.stamp(), loop_awake=beat['loop_awake'] + 1)
            fixed.persist(self.root / 'scheduler-heartbeat.json', beat)
        emitted, text, observer = self.drive(churn, polls=4)
        self.assertEqual(emitted, 1)
        self.assertEqual(observer.polls, 4)
        self.assertEqual(text.count('STATE:'), 1)

    def test_real_counter_advance_is_a_meaningful_change_and_is_observed(self):
        def advance(step):
            if step == 2:
                self.campaign.activity(finished_episodes=7, native_ticks=80)
        emitted, text, observer = self.drive(advance, polls=4)
        self.assertEqual(emitted, 2)
        self.assertEqual(observer.last_advance_epoch is not None, True)
        snap = observer.observe()
        self.assertEqual(snap['progress']['observed_in_session']['mode'], 'polling')
        self.assertIsNotNone(snap['progress']['observed_in_session']['last_advance_utc'])

    def test_quiet_interval_prints_one_line_notice_without_health_claim(self):
        emitted, text, _ = self.drive(self.keep_alive, polls=7, quiet=25.0, interval=10.0)
        self.assertEqual(emitted, 1)
        notices = [line for line in text.splitlines() if 'no meaningful change' in line]
        self.assertEqual(len(notices), 2)  # at 30 s and at 60 s of polling
        self.assertTrue(all('NEXT CHECK' in line for line in notices))
        self.assertTrue(all('healthy' not in line.lower() for line in notices))

    def test_json_quiet_notice_and_change_events(self):
        def advance(step):
            if step == 3:
                self.campaign.activity(finished_episodes=9)
        emitted, text, _ = self.drive(advance, polls=6, quiet=15.0, interval=10.0, as_json=True)
        rows = [json.loads(line) for line in text.splitlines()]
        self.assertEqual(rows[0]['event'], 'snapshot')
        self.assertIn('change', [r['event'] for r in rows])
        self.assertIn('unchanged', [r['event'] for r in rows])
        self.assertTrue(all(r['schema'] == watch.SCHEMA for r in rows))

    def test_polling_is_bounded_by_count_and_by_max_seconds(self):
        _, _, observer = self.drive(lambda s: None, polls=3)
        self.assertEqual(observer.polls, 3)
        _, _, observer = self.drive(lambda s: None, polls=1000, interval=10.0, max_seconds=35.0)
        self.assertLessEqual(observer.polls, 4)

    def test_no_observed_advance_warns_instead_of_trusting_the_heartbeat(self):
        # polls span more than the 300 s stall allowance of the fixture, with no counter movement
        _, _, observer = self.drive(self.keep_alive, polls=6, interval=70.0)
        snap = observer.observe()
        self.assertIn('no_observed_advance', [w['code'] for w in snap['warnings']])


class CommandLineTests(unittest.TestCase):
    def test_latest_uses_storage_routing_and_picks_newest_manifest(self):
        with tempfile.TemporaryDirectory() as folder:
            data = Path(folder) / 'data'
            runs = data / 'runs'
            older = Campaign(runs / 'resilient-20260101T000000Z')
            older.release()
            time.sleep(0.02)
            newer = Campaign(runs / 'resilient-20250101T000000Z')  # name older, manifest newer
            newer.release()
            (runs / 'unrelated').mkdir()
            out = io.StringIO()
            with mock.patch.dict(os.environ, {'ACH_DATA_ROOT': str(data)}):
                self.assertEqual(watch.main(['--latest', '--json'], out=out), 0)
            report = json.loads(out.getvalue())
            self.assertEqual(Path(report['campaign']['root']), newer.root)
            self.assertEqual(report['event'], 'snapshot')
            self.assertTrue(report['read_only'])

    def test_missing_directory_and_empty_runs_root_exit_two(self):
        with tempfile.TemporaryDirectory() as folder:
            err = io.StringIO()
            self.assertEqual(watch.main(['--campaign', str(Path(folder) / 'missing')], err=err), 2)
            self.assertEqual(watch.main(['--latest', '--runs-root', folder], err=err), 2)

    def test_invalid_polling_bounds_are_refused(self):
        for argv in (['--polls', '0'], ['--polls', '2', '--interval', '0'], ['--max-seconds', '0'],
                     ['--quiet-interval', '-1'], []):
            with self.subTest(argv=argv), contextlib.redirect_stderr(io.StringIO()), \
                    self.assertRaises(SystemExit):
                watch.parse_arguments(['--campaign', '.'] + argv if argv else [])

    def test_single_snapshot_text_names_next_check(self):
        with tempfile.TemporaryDirectory() as folder:
            campaign = active_campaign(Path(folder))
            out = io.StringIO()
            self.assertEqual(watch.main(['--campaign', str(campaign.root)], out=out), 0)
            text = out.getvalue()
            self.assertIn('STATE: ', text)
            self.assertIn('NEXT CHECK [', text)
            self.assertIn('Charged allowance', text)
            self.assertIn('not CPU use', text)


if __name__ == '__main__':
    unittest.main()
