"""Synthetic terminal-campaign tests for resilient compact retention (ACH-1280).

Campaigns are produced by the real ``Scheduler``/``Journal`` writers with the
checked-in fake native boundary, inside temporary folders. No real run, process,
drive letter or native executable is touched. These are source tests, not
training health or qualification.
"""
from __future__ import annotations

import copy
import hashlib
import json
import os
from pathlib import Path
import random
import re
import shutil
import subprocess
import sys
import tempfile
import time
import unittest
from unittest import mock

import ach_data_paths as storage
import overnight_fixed_training as fixed
import resilient_retention as rr
from resilient_training import FORMAT
from resilient_training_scheduler import Scheduler
from resilient_training_state import Journal, OutputLock
from resilient_training_test_helpers import FakeOwned, fixture, reset


class ScoredOwned(FakeOwned):
    """Fake native boundary whose winner score is chosen per lane name."""
    winner_scores = {}

    def __init__(self, argv, cwd, folder, **kwargs):
        super().__init__(argv, cwd, folder, **kwargs)
        if '--pipeline-job' in argv:
            request = fixed.read(argv[argv.index('--pipeline-job')+1])
            if request['policy'].endswith('winner.json'):
                for lane, score in self.winner_scores.items():
                    if lane in request['policy']:
                        output = Path(argv[argv.index('--out')+1])
                        result = fixed.read(output/'result.json')
                        result['score'] = score
                        fixed.persist(output/'result.json', result)


def snapshot(root):
    rows = {}
    for base, _, names in os.walk(root):
        for name in names:
            path = Path(base)/name
            rows[path.relative_to(root).as_posix()] = (path.stat().st_size, hashlib.sha256(path.read_bytes()).hexdigest())
    return rows


def build_campaign(parent, scores=None, modes=None, lanes=2, guardian=True):
    """A terminal campaign laid out like prepare()/Scheduler write it."""
    reset()
    ScoredOwned.winner_scores = dict(scores or {})
    FakeOwned.modes = dict(modes or {})
    root = Path(parent)/'resilient-fixture'
    root.mkdir(parents=True)
    manifest = fixture(root, lanes=lanes, iterations=3)
    rng = random.Random(1280)
    for lane in manifest['lanes']:
        folder = Path(lane['root'])
        frozen = folder/'frozen'
        frozen.mkdir()
        (frozen/'ach-train.fake').write_bytes(bytes(rng.randrange(256) for _ in range(20000)))
        fixed.persist(frozen/'build-receipt.json', dict(artifacts={'ach-train.fake': {'sha256': 'x'}}))
        config = fixed.read(folder/'config.json')
        config.update(actor_archive_interval=1, iterations=3)
        fixed.persist(folder/'config.json', config)
        record = fixed.read(folder/'manifest.json')
        record['pins'] = {str(p.resolve()): fixed.sha(p) for p in frozen.iterdir()}
        fixed.persist(folder/'manifest.json', record)
    clock = [1.]
    scheduler = Scheduler(root, manifest, clock=lambda: clock[0], wall=lambda: clock[0], factory=ScoredOwned)
    try:
        for _ in range(60):
            if scheduler.tick():
                break
            clock[0] += 1
        else:
            raise AssertionError('fixture scheduler did not terminate')
        runs = [lane['run'] for lane in scheduler.state['lanes']]
    finally:
        scheduler.lock.close()
    scripts = root/'frozen/scripts'
    scripts.mkdir(parents=True)
    (scripts/'resilient_training.py').write_text('# frozen script\n')
    campaign = dict(format=FORMAT, created_utc=fixed.stamp(), controls=manifest['controls'],
        lanes=[dict(root=lane['root'], manifest_sha256=fixed.sha(Path(lane['root'])/'manifest.json')) for lane in manifest['lanes']],
        limits=manifest['limits'], cap_bytes=manifest['cap_bytes'], min_free_bytes=0, measurement=None,
        pins={str(p.resolve()): fixed.sha(p) for p in scripts.rglob('*') if p.is_file()}, promotion=False)
    fixed.persist(root/'resilient-manifest.json', campaign)
    fixed.persist(root/'contract.json', dict(format=FORMAT+'-contract', manifest_sha256=fixed.sha(root/'resilient-manifest.json'),
                  limits=campaign['limits'], final_deadline=campaign['controls']['final_deadline']))
    for run in runs:
        run = Path(run)
        archive = run/'actor-archive'
        archive.mkdir()
        for iteration in range(4):
            model = json.dumps(dict(parameters=[rng.random() for _ in range(3000)])).encode()
            (archive/f'iteration-{iteration:06d}.json').write_bytes(model)
            fixed.persist(archive/f'iteration-{iteration:06d}.metadata.json', dict(schema_version=1, iteration=iteration,
                reason='initial' if iteration == 0 else 'interval', policy_sha256=hashlib.sha256(model).hexdigest(),
                input_fingerprint='fingerprint', bundle_inputs=[], build_identity={}))
        (run/'best-policy.json').write_bytes((archive/'iteration-000000.json').read_bytes())
        fixed.persist(run/'report.json', dict(completed_iterations=3))
        (run/'checkpoint.json.tmp').write_bytes(b'orphan atomic temporary')
    finished = {}
    with (root/'journal.jsonl').open('rb') as stream:
        for line in stream:
            row = json.loads(line)
            if row['event'] == 'attempt_finished':
                finished[row['fields']['id']] = row['fields']
    for folder in sorted((root/'attempts').iterdir()):
        fields = finished[folder.name]
        code = 0 if fields['reason'] == 'exited' else 1
        fixed.persist(folder/'command.json', dict(argv=['fake'], cwd=str(root), deadline=None))
        fixed.persist(folder/'owned.json', dict(pid=1, utc=fixed.stamp(), tree_attached=True))
        fixed.persist(folder/'native.json', dict(pid=2, argv=['fake'], utc=fixed.stamp()))
        fixed.persist(folder/'exit.json', dict(returncode=code, utc=fixed.stamp()))
        (folder/'stdout.log').write_text(''.join('progress line %05d of the fake native trainer\n' % n for n in range(400)))
        (folder/'stderr.log').write_text('warning: synthetic\n' * 20)
        fixed.persist(folder/'activity.json', dict(phase='rollouts', finished_episodes=3, native_ticks=30))
    if guardian:
        fixed.persist(root/'guardian-state.json', dict(running=False, terminal=True, recoveries=0, ownership=rr.EMPTY_TREE))
    return root


def amend_journal(root, lanes=None, **changes):
    journal = Journal(root)
    state = copy.deepcopy(journal.state)
    state.update(changes)
    for index, values in (lanes or {}).items():
        state['lanes'][index].update(values)
    journal.commit(state, 'test_amendment')


class Base(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory(ignore_cleanup_errors=True)
        self.addCleanup(self.temp.cleanup)
        self.base = Path(self.temp.name).resolve()
        patcher = mock.patch.dict(os.environ, {}, clear=False)
        patcher.start()
        self.addCleanup(patcher.stop)
        for name in ('ACH_DATA_ROOT', 'ACH_CODE_ROOT'):
            os.environ.pop(name, None)
        # An E:-style layout: code and data live in independent temporary roots.
        self.code = self.base/'code'
        self.data = self.base/'data'
        self.code.mkdir()
        self.data.mkdir()
        (self.code/'.ach-storage.json').write_text(json.dumps(
            dict(schema=1, code_root=str(self.code), data_root=str(self.data))))
        self.runs = storage.runs_root(self.code)
        self.runs.mkdir(parents=True)
        self.history = rr.default_history_root(self.code)

    def campaign(self, **kwargs):
        parent = Path(tempfile.mkdtemp(dir=self.runs))
        return build_campaign(parent, **kwargs)

    def plan(self, root, **kwargs):
        return rr.preview_campaign(root, self.history, repo=self.code, **kwargs)

    def apply(self, plan):
        return rr.apply_plan(plan, self.history, plan['preview_sha256'], repo=self.code)

    def discards(self, plan):
        return {row['path'] for row in plan['files'] if row['action'] == 'discard'}


class PlanTests(Base):
    def test_research_policy_is_recognized_for_resume_and_retained(self):
        root = self.campaign()
        run = root/'lanes/lane-00/learning-000'
        checkpoint = fixed.read(run/'checkpoint.json')
        checkpoint['config']['research_only'] = True
        fixed.persist(run/'checkpoint.json', checkpoint)
        (run/'best-policy.json').rename(run/'research-best-policy.json')
        problems = rr._lane_byte_problems(0, {'run': str(run)}, run.parent)
        self.assertFalse(any('research-best-policy.json is missing' in item for item in problems))
        plan = self.plan(root)
        selected = [row for row in plan['files'] if row['path'].endswith('research-best-policy.json')]
        self.assertEqual(len(selected), 1)
        self.assertEqual(selected[0]['action'], 'retain')

    def test_dry_run_writes_nothing_and_explains_retained_versus_discardable(self):
        root = self.campaign(scores={'lane-00': 120., 'lane-01': 130.})
        before = snapshot(root)
        plan = self.plan(root)
        self.assertEqual(snapshot(root), before)
        self.assertFalse(self.history.exists())
        categories = plan['categories']
        for required in ('journal_accounting', 'contracts_pins', 'build_identity_frozen_inputs', 'initial_checkpoint',
                         'selected_policy', 'full_resume_checkpoint', 'selection_history', 'archive_metadata',
                         'selected_actor_snapshot', 'final_receipts', 'attempt_receipts'):
            self.assertEqual(categories[required]['action'], 'retain', required)
        self.assertEqual({name for name, bucket in categories.items() if bucket['action'] == 'discard'},
                         {'unselected_actor_snapshot', 'validated_attempt_diagnostics', 'orphan_temp'})
        found = self.discards(plan)
        for lane in (0, 1):
            self.assertIn(f'lanes/lane-{lane:02d}/learning-000/actor-archive/iteration-000001.json', found)
            self.assertIn(f'lanes/lane-{lane:02d}/learning-000/actor-archive/iteration-000002.json', found)
            self.assertNotIn(f'lanes/lane-{lane:02d}/learning-000/actor-archive/iteration-000000.json', found)
            self.assertNotIn(f'lanes/lane-{lane:02d}/learning-000/actor-archive/iteration-000003.json', found)
            self.assertNotIn(f'lanes/lane-{lane:02d}/learning-000/checkpoint.json', found)
        self.assertIn('plan', rr.render_review(plan).lower())
        self.assertIn(plan['preview_sha256'], rr.render_review(plan))
        self.assertTrue(all(row['sha256'] for row in plan['files'] if row['action'] == 'discard'))
        self.assertEqual(plan['estimated_reclaimed_bytes'], sum(r['size'] for r in plan['files'] if r['action'] == 'discard'))

    def test_nominated_review_replay_is_retained_and_bad_nomination_refused(self):
        root = self.campaign(scores={'lane-00': 120.})
        first = self.plan(root)
        target = next(row['path'] for row in first['files'] if row['category'] == 'validated_attempt_diagnostics')
        plan = self.plan(root, nominations=[target])
        row = next(r for r in plan['files'] if r['path'] == target)
        self.assertEqual((row['action'], row['category']), ('retain', 'nominated_review_replay'))
        self.assertEqual(plan['discard_count'], first['discard_count']-1)
        if sys.platform == 'win32':
            self.apply(plan)
            self.assertTrue((root/target).is_file())
        for bad in ('missing/replay.json', '../outside.json', str(root/'journal.jsonl')):
            with self.subTest(bad=bad), self.assertRaises(ValueError):
                self.plan(root, nominations=[bad])

    def test_negative_flat_failed_unused_and_blocked_outcomes_are_preserved(self):
        root = self.campaign()  # fake winner equals initial: flat paired delta
        plan = self.plan(root)
        self.assertEqual(plan['discard_count'], 0)
        self.assertTrue(all(lane['outcome'] == 'negative_or_flat' for lane in plan['lanes']))
        before = snapshot(root)
        self.assertEqual(self.apply(plan)['status'], 'nothing_to_compact')
        self.assertEqual(snapshot(root), before)
        self.assertFalse(self.history.exists())
        for label, changes in (('blocked', dict(blocked='output_cap')),
                               ('failed', dict(lanes={0: dict(stage='failed'), 1: dict(stage='failed')}))):
            with self.subTest(label):
                root = self.campaign(scores={'lane-00': 120., 'lane-01': 120.})
                amend_journal(root, **changes)
                plan = self.plan(root)
                self.assertEqual(plan['discard_count'], 0)
                self.assertNotIn('positive', {lane['outcome'] for lane in plan['lanes']})

    def test_failed_attempt_logs_are_preserved_while_validated_ones_compact(self):
        root = self.campaign(scores={'lane-00': 120., 'lane-01': 120.}, modes={'--gradient-resume': 'fail'})
        plan = self.plan(root)
        self.assertEqual([lane['outcome'] for lane in plan['lanes']], ['positive', 'positive'])
        rows = {row['path']: row for row in plan['files']}
        failed, validated = [], []
        with (root/'journal.jsonl').open('rb') as stream:
            for line in stream:
                event = json.loads(line)
                if event['event'] == 'attempt_finished':
                    fields = event['fields']
                    (validated if rr._attempt_validated(fields) else failed).append(fields['id'])
        self.assertTrue(failed and validated)
        for identity in failed:
            for name in rr.DIAGNOSTICS:
                row = rows[f'attempts/{identity}/{name}']
                self.assertEqual((row['action'], row['category']), ('retain', 'attempt_evidence_preserved'))
        for identity in validated:
            for name in rr.DIAGNOSTICS:
                self.assertEqual(rows[f'attempts/{identity}/{name}']['action'], 'discard')

    def test_reserves_are_classified_independently(self):
        left = self.campaign(scores={'lane-00': 120., 'lane-01': 120.})
        right = self.campaign(scores={'lane-00': 100., 'lane-01': 120.})
        pick = lambda plan: {p for p in self.discards(plan) if p.startswith('lanes/lane-01/')}
        self.assertEqual(pick(self.plan(left)), pick(self.plan(right)))
        self.assertTrue(pick(self.plan(left)))
        self.assertFalse({p for p in self.discards(self.plan(right)) if p.startswith('lanes/lane-00/')})
        mixed = self.campaign(scores={'lane-00': 120.})
        before = snapshot(mixed)
        plan = self.plan(mixed)
        self.assertEqual([lane['outcome'] for lane in plan['lanes']], ['positive', 'negative_or_flat'])
        self.apply(plan)
        after = snapshot(mixed)
        reserve = {k: v for k, v in before.items() if k.startswith('lanes/lane-01/')}
        self.assertEqual({k: v for k, v in after.items() if k in reserve}, reserve)
        self.assertEqual(len([k for k in reserve if k not in after]), 0)
        unused = self.campaign(scores={'lane-00': 120.})
        amend_journal(unused, lanes={1: dict(stage='unused', run=None)})
        plan = self.plan(unused)
        self.assertEqual([lane['outcome'] for lane in plan['lanes']], ['positive', 'unused'])
        self.assertFalse({p for p in self.discards(plan) if p.startswith('lanes/lane-01/')})


class ApplyRestoreTests(Base):
    def setUp(self):
        if sys.platform != 'win32' and self._testMethodName != 'test_compaction_on_platform_without_mandatory_exclusion_fails_closed':
            self.skipTest('positive compaction requires Windows mandatory file sharing')
        super().setUp()
        self.root = self.campaign(scores={'lane-00': 120., 'lane-01': 130.})

    def test_acknowledged_apply_archives_removes_and_restore_is_verified(self):
        before = snapshot(self.root)
        plan = self.plan(self.root)
        with self.assertRaises(ValueError):
            rr.apply_plan(plan, self.history, '0'*64, repo=self.code)
        tampered = dict(plan, estimated_reclaimed_bytes=1)
        with self.assertRaises(ValueError):
            rr.apply_plan(tampered, self.history, plan['preview_sha256'], repo=self.code)
        self.assertEqual(snapshot(self.root), before)
        self.assertTrue(rr.assess_resumable(self.root)['resumable_supported'])
        result = self.apply(plan)
        after = snapshot(self.root)
        removed = self.discards(plan)
        self.assertEqual(set(before) - set(after), removed)
        self.assertEqual({k for k in after if k not in before}, {rr.MARKER, rr.OWN_LOCK})
        self.assertTrue(all(after[k] == before[k] for k in after if k in before))
        self.assertEqual(result['reclaimed_bytes'], sum(before[k][0] for k in removed))
        self.assertEqual(result['reclaimed_bytes'], plan['estimated_reclaimed_bytes'])
        self.assertLess(result['archive_bytes'], result['reclaimed_bytes'])
        marker = json.loads((self.root/rr.MARKER).read_text())
        self.assertEqual((marker['status'], marker['resumable']), ('compacted', False))
        verdict = rr.assess_resumable(self.root, self.history)
        self.assertFalse(verdict['resumable_supported'])
        self.assertTrue(verdict['compacted'])
        self.assertTrue(history_is_under_data_root(self.history, self.data))
        restored = rr.restore_campaign(self.root, self.history)
        self.assertEqual((restored['restored'], restored['already_present']), (len(removed), 0))
        self.assertTrue(restored['resumable_supported'], restored['reasons'])
        final = snapshot(self.root)
        self.assertTrue(all(final[k] == before[k] for k in before))
        self.assertEqual(json.loads((self.root/rr.MARKER).read_text())['status'], 'restored')
        self.assertTrue(rr.assess_resumable(self.root, self.history)['resumable_supported'])
        self.assertEqual(rr.restore_campaign(self.root, self.history)['restored'], 0)

    def test_measured_fixture_savings_are_consistent(self):
        total = rr.tree_bytes(self.root)
        plan = self.plan(self.root)
        result = self.apply(plan)
        remaining = rr.tree_bytes(self.root)
        added = (self.root/rr.MARKER).stat().st_size + (self.root/rr.OWN_LOCK).stat().st_size
        self.assertEqual(total-remaining+added, result['reclaimed_bytes'])
        self.assertGreater(result['reclaimed_bytes'], 0)
        self.assertGreater(result['reclaimed_bytes']-added, result['archive_bytes'])

    def test_apply_is_idempotent_and_resumes_an_interrupted_transition(self):
        plan = self.plan(self.root)
        calls, real = [], rr._remove

        def flaky(path, *args):
            calls.append(path)
            if len(calls) == 3:
                raise PermissionError('sharing violation')
            real(path, *args)
        with mock.patch.object(rr, '_remove', flaky), self.assertRaises(PermissionError):
            self.apply(plan)
        archive = rr._archive_dir(self.root, self.history.resolve(), plan['preview_sha256'])
        index = json.loads((archive/'index.json').read_text())
        self.assertTrue(index['delete_pending'])
        self.assertIn('pending_error', index)
        self.assertEqual(json.loads((self.root/rr.MARKER).read_text())['status'], 'pending')
        verdict = rr.assess_resumable(self.root, self.history)
        self.assertFalse(verdict['resumable_supported'])
        payload = hashlib.sha256((archive/'payload.zip').read_bytes()).hexdigest()
        first = self.apply(plan)
        self.assertEqual(first['status'], 'compacted')
        self.assertFalse(first['already_applied'])
        self.assertEqual(hashlib.sha256((archive/'payload.zip').read_bytes()).hexdigest(), payload)
        gone = snapshot(self.root)
        self.assertTrue(self.discards(plan).isdisjoint(gone))
        second = self.apply(plan)
        self.assertTrue(second['already_applied'])
        self.assertEqual((second['reclaimed_bytes'], second['archive_bytes']), (first['reclaimed_bytes'], first['archive_bytes']))
        self.assertEqual(snapshot(self.root), gone)
        self.assertFalse(json.loads((archive/'index.json').read_text())['delete_pending'])

    def test_retry_after_interruption_refuses_a_changed_source(self):
        plan = self.plan(self.root)
        real, calls = rr._remove, []

        def flaky(path, *args):
            calls.append(path)
            if len(calls) == 2:
                raise PermissionError('sharing violation')
            real(path, *args)
        with mock.patch.object(rr, '_remove', flaky), self.assertRaises(PermissionError):
            self.apply(plan)
        victim = self.root/'lanes/lane-00/final/summary.json'
        victim.write_text(victim.read_text()+'\n ')
        with self.assertRaisesRegex(ValueError, 'changed'):
            self.apply(plan)

    def test_edit_between_path_check_and_deletion_is_preserved(self):
        plan = self.plan(self.root)
        original, edited = rr._remove, []
        def edit_then_remove(path, *args):
            if not edited:
                path.write_bytes(b'new concurrent evidence must survive')
                edited.append(path)
            return original(path, *args)
        with mock.patch.object(rr, '_remove', side_effect=edit_then_remove):
            with self.assertRaisesRegex(ValueError, 'changed source'):
                self.apply(plan)
        self.assertEqual(edited[0].read_bytes(), b'new concurrent evidence must survive')

    @unittest.skipUnless(sys.platform == 'win32', 'Windows mandatory file sharing')
    def test_archive_writer_is_excluded_through_source_deletion(self):
        plan = self.plan(self.root)
        payload = rr._archive_dir(self.root, self.history.resolve(), plan['preview_sha256'])/'payload.zip'
        original, checked = rr._remove, []
        def attempt_archive_write(path, *args):
            if not checked:
                before = payload.read_bytes()
                with self.assertRaises(PermissionError):
                    payload.write_bytes(b'corrupted replacement')
                self.assertEqual(payload.read_bytes(), before)
                checked.append(True)
            return original(path, *args)
        with mock.patch.object(rr, '_remove', side_effect=attempt_archive_write):
            self.apply(plan)
        self.assertEqual(checked, [True])

    def test_compaction_on_platform_without_mandatory_exclusion_fails_closed(self):
        plan = self.plan(self.root)
        before = snapshot(self.root)
        with mock.patch.object(rr.sys, 'platform', 'linux'):
            with self.assertRaisesRegex(ValueError, 'Windows file-sharing locks'):
                self.apply(plan)
        self.assertEqual(snapshot(self.root), before)

    def test_changed_source_is_refused_before_anything_is_written(self):
        edits = {
            'discardable bytes': lambda r, p: (r/sorted(self.discards(p))[0]).write_bytes(b'changed'),
            'retained receipt': lambda r, p: (r/'lanes/lane-00/final/summary.json').write_text('{}'),
            'new file': lambda r, p: (r/'surprise.json').write_text('{}'),
            'status authority': lambda r, p: (r/'status.json').write_text(json.dumps(dict(terminal=True, active_workers=0, x=1))),
            'frozen pin': lambda r, p: (r/'lanes/lane-01/frozen/build-receipt.json').write_text('{}'),
        }
        for label, edit in edits.items():
            with self.subTest(label):
                root = self.campaign(scores={'lane-00': 120.})
                stale = self.plan(root)
                edit(root, stale)
                before = snapshot(root)
                with self.assertRaises(ValueError):
                    self.apply(stale)
                after = snapshot(root)
                after.pop(rr.OWN_LOCK, None)
                self.assertEqual(after, before)
                self.assertFalse((root/rr.MARKER).exists())
                self.assertFalse(self.history.exists() and any(self.history.rglob('payload.zip')))

    def test_tampered_journal_is_refused(self):
        journal = self.root/'journal.jsonl'
        data = bytearray(journal.read_bytes())
        data[data.index(b'"attempts"')+12] ^= 1
        journal.write_bytes(bytes(data))
        with self.assertRaises(ValueError):
            self.plan(self.root)

    def test_restore_verifies_archive_destination_and_identity(self):
        plan = self.plan(self.root)
        self.apply(plan)
        archive = rr._archive_dir(self.root, self.history.resolve(), plan['preview_sha256'])
        good = (archive/'payload.zip').read_bytes()
        damaged = bytearray(good)
        damaged[len(damaged)//2] ^= 0xFF
        (archive/'payload.zip').write_bytes(bytes(damaged))
        with self.assertRaises(ValueError):
            rr.restore_campaign(self.root, self.history)
        self.assertTrue(self.discards(plan).isdisjoint(snapshot(self.root)))
        (archive/'payload.zip').write_bytes(good)
        conflict = self.root/sorted(self.discards(plan))[0]
        conflict.write_bytes(b'different bytes')
        with self.assertRaisesRegex(ValueError, 'overwrite'):
            rr.restore_campaign(self.root, self.history)
        self.assertEqual(conflict.read_bytes(), b'different bytes')
        conflict.unlink()
        moved = self.runs/'moved-copy'
        shutil.copytree(self.root, moved)
        with self.assertRaisesRegex(ValueError, 'canonical path identity'):
            rr.restore_campaign(moved, self.history)
        self.assertTrue(rr.restore_campaign(self.root, self.history)['resumable_supported'])
        os.unlink(self.root/sorted(self.discards(plan))[1])
        self.assertFalse(rr.assess_resumable(self.root, self.history)['resumable_supported'])

    def test_restore_never_overwrites_a_destination_created_during_publication(self):
        plan = self.plan(self.root)
        self.apply(plan)
        real_mkstemp, created = rr.tempfile.mkstemp, []
        def new_destination(*args, **kwargs):
            result = real_mkstemp(*args, **kwargs)
            if kwargs.get('prefix') == '.restore-' and not created:
                parent = Path(kwargs['dir'])
                entry = next(e for e in plan['files'] if e['action'] == 'discard'
                             and (self.root/e['path']).parent == parent)
                path = self.root/entry['path']
                path.write_bytes(b'new destination owned by another writer')
                created.append(path)
            return result
        with mock.patch.object(rr.tempfile, 'mkstemp', side_effect=new_destination):
            with self.assertRaises(FileExistsError):
                rr.restore_campaign(self.root, self.history)
        self.assertEqual(created[0].read_bytes(), b'new destination owned by another writer')

    def test_a_moved_copy_never_supports_a_resume_assertion(self):
        moved = self.runs/'moved-copy'
        shutil.copytree(self.root, moved)
        verdict = rr.assess_resumable(moved)
        self.assertFalse(verdict['resumable_supported'])
        self.assertIn('canonical path identity', ' '.join(verdict['reasons']))
        with self.assertRaisesRegex(ValueError, 'canonical path identity'):
            self.plan(moved)

    def test_explicit_release_of_the_full_resume_checkpoint_is_restorable(self):
        plan = self.plan(self.root, release_full_resume=True)
        released = {p for p in self.discards(plan) if p.endswith('/checkpoint.json')}
        self.assertEqual(len(released), 2)
        self.apply(plan)
        self.assertFalse(rr.assess_resumable(self.root, self.history)['resumable_supported'])
        self.assertTrue(rr.restore_campaign(self.root, self.history)['resumable_supported'])

    def test_a_compacted_campaign_cannot_be_planned_again_until_restored(self):
        self.apply(self.plan(self.root))
        with self.assertRaisesRegex(ValueError, 'already compacted'):
            self.plan(self.root)
        rr.restore_campaign(self.root, self.history)
        again = self.plan(self.root)
        self.assertGreater(again['discard_count'], 0)
        self.assertEqual(self.apply(again)['status'], 'compacted')


def history_is_under_data_root(history, data):
    return rr._within(history, data)


class SafetyTests(Base):
    def test_pin_and_unpin(self):
        root = self.campaign(scores={'lane-00': 120.})
        plan = self.plan(root)
        self.assertFalse(rr.is_pinned(root, self.history))
        rr.pin_campaign(root, self.history, True)
        self.assertTrue(rr.is_pinned(root, self.history))
        before = snapshot(root)
        with self.assertRaisesRegex(ValueError, 'pinned'):
            self.plan(root)
        with self.assertRaisesRegex(ValueError, 'pinned'):
            self.apply(plan)  # pinned after the plan was reviewed
        self.assertEqual(snapshot(root), before)
        rr.pin_campaign(root, self.history, False)
        self.assertFalse(rr.is_pinned(root, self.history))
        if sys.platform == 'win32':
            self.assertEqual(self.apply(self.plan(root))['status'], 'compacted')
        else:
            with self.assertRaisesRegex(ValueError, 'Windows file-sharing locks'):
                self.apply(self.plan(root))
        self.assertIn('pins.json', {p.name for p in self.history.iterdir()})

    def test_active_or_unknown_ownership_is_refused(self):
        root = self.campaign(scores={'lane-00': 120.})
        with OutputLock(root/'scheduler.lock'):
            with self.assertRaisesRegex(ValueError, 'ownership|lock'):
                self.plan(root)
        status = json.loads((root/'status.json').read_text())
        for label, name, value in (
                ('status ownership unknown', 'status.json', dict(status, ownership='unknown')),
                ('active workers unknown', 'status.json', dict(status, active_workers=None)),
                ('status not terminal', 'status.json', dict(status, terminal=False)),
                ('guardian running', 'guardian-state.json', dict(running=True, terminal=True)),
                ('guardian ownership unknown', 'guardian-state.json', dict(running=False, ownership='unknown'))):
            with self.subTest(label):
                path = root/name
                original = path.read_bytes()
                path.write_text(json.dumps(value))
                with self.assertRaisesRegex(ValueError, 'ownership'):
                    self.plan(root)
                path.write_bytes(original)
        self.plan(root)
        root2 = self.campaign(scores={'lane-00': 120.})
        amend_journal(root2, terminal=False)
        with self.assertRaisesRegex(ValueError, 'terminal'):
            self.plan(root2)
        root3 = self.campaign(scores={'lane-00': 120.})
        (root3/'journal.jsonl').unlink()
        with self.assertRaises((ValueError, OSError)):
            self.plan(root3)

    def test_a_live_native_process_blocks_until_it_has_exited(self):
        root = self.campaign(scores={'lane-00': 120.})
        attempt = sorted((root/'attempts').iterdir())[0]
        worker = subprocess.Popen([sys.executable, '-B', '-c', 'import time; time.sleep(120)'])
        try:
            (attempt/'exit.json').unlink()
            fixed.persist(attempt/'native.json', dict(pid=worker.pid, argv=['disposable'], utc=fixed.stamp()))
            with self.assertRaisesRegex(ValueError, 'exit proof'):
                self.plan(root)
        finally:
            worker.kill()
            worker.wait(timeout=30)
        self.assertEqual(self.plan(root)['lanes'][0]['stage'], 'completed')

    def test_command_line_dry_run_apply_assess_restore_and_pin(self):
        import contextlib
        import io
        root = self.campaign(scores={'lane-00': 120.})
        out = self.base/'plan.json'
        base = ['--repo', str(self.code)]

        def run(*args):
            buffer = io.StringIO()
            with contextlib.redirect_stdout(buffer), contextlib.redirect_stderr(io.StringIO()):
                return rr.main(list(args)), buffer.getvalue()
        before = snapshot(root)
        code, text = run('plan', '--root', str(root), '--out', str(out), *base)
        self.assertEqual(code, 0)
        self.assertEqual(snapshot(root), before)
        plan = json.loads(out.read_text())
        self.assertIn(plan['preview_sha256'], text)
        self.assertEqual(run('apply', '--plan', str(out), '--ack', 'wrong', *base)[0], 2)
        self.assertEqual(run('pin', '--root', str(root), *base)[0], 0)
        self.assertEqual(run('apply', '--plan', str(out), '--ack', plan['preview_sha256'], *base)[0], 2)
        self.assertEqual(run('unpin', '--root', str(root), *base)[0], 0)
        if sys.platform != 'win32':
            self.assertEqual(run('apply', '--plan', str(out), '--ack', plan['preview_sha256'], *base)[0], 2)
            return
        self.assertEqual(run('apply', '--plan', str(out), '--ack', plan['preview_sha256'], *base)[0], 0)
        self.assertFalse(json.loads(run('assess', '--root', str(root), *base)[1])['resumable_supported'])
        code, text = run('restore', '--root', str(root), *base)
        self.assertEqual(code, 0)
        self.assertTrue(json.loads(text)['resumable_supported'])

    def test_data_routing_follows_ach_data_paths_without_hardcoded_drives(self):
        source = Path(rr.__file__).read_text(encoding='utf-8')
        self.assertIsNone(re.search(r'(?<![A-Za-z0-9_])[A-Za-z]:[\\/]', source))
        self.assertEqual(self.history, self.data/'runs'/'training-history')
        root = self.campaign(scores={'lane-00': 120.})
        plan = self.plan(root)
        self.assertEqual((plan['routing']['configured'], plan['routing']['history_on_data_root'],
                          plan['routing']['campaign_on_data_root']), (True, True, True))
        elsewhere = self.base/'checkout-history'
        with self.assertRaisesRegex(ValueError, 'routed'):
            rr.preview_campaign(root, elsewhere, repo=self.code)
        allowed = rr.preview_campaign(root, elsewhere, repo=self.code, allow_external_history=True)
        self.assertFalse(allowed['routing']['history_on_data_root'])
        with self.assertRaises(ValueError):
            rr.preview_campaign(root, root/'history', repo=self.code)
        other = self.base/'other-data'
        with mock.patch.dict(os.environ, {'ACH_DATA_ROOT': str(other)}):
            self.assertEqual(rr.default_history_root(self.code), other.resolve()/'runs'/'training-history')
            with self.assertRaisesRegex(ValueError, 'routed'):
                rr.preview_campaign(root, self.history, repo=self.code)
        plain = self.base/'plain-checkout'
        plain.mkdir()
        parent = plain/'runs'/'run'
        parent.mkdir(parents=True)
        unconfigured = build_campaign(parent, scores={'lane-00': 120.})
        history = rr.default_history_root(plain)
        self.assertEqual(history, plain.resolve()/'runs'/'training-history')
        routed = rr.preview_campaign(unconfigured, history, repo=plain)
        self.assertFalse(routed['routing']['configured'])
        if sys.platform == 'win32':
            applied = rr.apply_plan(routed, history, routed['preview_sha256'], repo=plain)
            self.assertEqual(applied['status'], 'compacted')
            self.assertTrue(rr.restore_campaign(unconfigured, history)['resumable_supported'])
        else:
            with self.assertRaisesRegex(ValueError, 'Windows file-sharing locks'):
                rr.apply_plan(routed, history, routed['preview_sha256'], repo=plain)


if __name__ == '__main__':
    unittest.main()
