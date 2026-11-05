"""Pure fixture tests for opt-in live experience retention."""
import hashlib
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

from training_retention import LiveRetention, protected_paths, safe_path


def write(path, value):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(value), encoding='utf-8')


class RetentionTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.base = Path(self.temp.name)
        self.root = self.base / 'run'
        self.root.mkdir()
        self.config = dict(schema_version=1, soft_bytes=0, hard_bytes=4096,
                           history_root=str(self.base / 'history'))
        self.state = dict(active={}, pipeline=dict(ready=[], updating=None), retention_commits={})
        self.save()

    def save(self):
        write(self.root / 'state.json', self.state)

    def job(self, name='j1', disposition='consumed'):
        folder = self.root / 'jobs' / name
        output = folder / 'output'
        payload = output / 'experience.json'
        write(payload, {'payload': 'x' * 256})
        write(folder / 'start-process.json', dict(pid=123, creation_filetime=456))
        write(folder / 'final-process.json', dict(pid=123, actual_exit_code=0,
              exit_observation='owned Popen.wait() return value'))
        write(output / 'result.json', dict(schema_version=1, operation='rollout', job_id=name,
              snapshot_sha256='snapshot', experience_sha256=hashlib.sha256(payload.read_bytes()).hexdigest()))
        meta = dict(id=name, folder=str(folder), output=str(output), disposition=disposition,
                    payloads=[str(payload)], source_snapshot='snapshot')
        self.state['retention_commits'][str(folder.relative_to(self.root))] = dict(disposition=disposition)
        self.save()
        return meta, payload

    def test_committed_payload_reclaimed_once_with_evidence_preserved(self):
        meta, payload = self.job()
        size = payload.stat().st_size
        retention = LiveRetention(self.root, self.config)
        retention.note_completed(meta, self.state)
        retention.sweep(self.state, force=True)
        self.assertFalse(payload.exists())
        self.assertTrue(payload.with_name('result.json').exists())
        self.assertEqual(retention.summary()['reclaimed_bytes'], size)
        again = LiveRetention(self.root, self.config)
        again.note_completed(meta, self.state)
        again.sweep(self.state, force=True)
        self.assertEqual(again.summary()['reclaimed_bytes'], size)

    def test_requires_durable_commit_and_matching_terminal_identity(self):
        meta, payload = self.job()
        self.state['retention_commits'].clear()
        self.save()
        with self.assertRaises(ValueError):
            LiveRetention(self.root, self.config).note_completed(meta, self.state)
        self.job()
        write(Path(meta['folder']) / 'final-process.json', dict(pid=999, actual_exit_code=0,
              exit_observation='owned Popen.wait() return value'))
        with self.assertRaises(ValueError):
            LiveRetention(self.root, self.config).note_completed(meta, self.state)
        self.assertTrue(payload.exists())

    def test_ready_updating_and_active_request_protect_after_enqueue(self):
        for key in ('ready', 'updating', 'active'):
            with self.subTest(key=key):
                meta, payload = self.job(key)
                retention = LiveRetention(self.root, self.config)
                retention.note_completed(meta, self.state)
                if key == 'active':
                    self.state['active'] = {'update': {'request': {'experiences': [str(payload)]}}}
                else:
                    self.state['pipeline'][key] = [{'path': str(payload)}]
                self.save()
                self.assertIn(payload, protected_paths(self.root, self.state))
                retention.sweep(self.state, force=True)
                self.assertTrue(payload.exists())
                self.state['active'] = {}
                self.state['pipeline'] = dict(ready=[], updating=None)
                self.save()

    def test_changed_payload_and_changed_durable_state_refuse(self):
        meta, payload = self.job()
        retention = LiveRetention(self.root, self.config)
        retention.note_completed(meta, self.state)
        payload.write_text('changed', encoding='utf-8')
        with self.assertRaises(ValueError):
            retention.sweep(self.state, force=True)
        self.assertTrue(payload.exists())
        self.state['active'] = {'new': {'request': {'experiences': [str(payload)]}}}
        with self.assertRaises(ValueError):
            retention.sweep(self.state, force=True)

    def test_pin_prevents_all_cleanup(self):
        meta, payload = self.job()
        retention = LiveRetention(self.root, self.config)
        retention.note_completed(meta, self.state)
        write(self.base / 'history' / 'pins.json', {str(self.root.resolve()): True})
        self.assertTrue(retention.sweep(self.state, force=True)['pinned'])
        self.assertTrue(payload.exists())

    def test_sharing_failure_deferred_then_retry(self):
        meta, payload = self.job()
        retention = LiveRetention(self.root, self.config)
        retention.note_completed(meta, self.state)
        with patch('training_retention.os.unlink', side_effect=PermissionError('sharing')) as unlink:
            result = retention.sweep(self.state, force=True)
        self.assertLessEqual(unlink.call_count, 3)
        self.assertEqual(result['pending_delete_failures'], 1)
        self.assertTrue(payload.exists())
        retention.sweep(self.state, force=True)
        self.assertFalse(payload.exists())

    def test_crash_after_delete_before_completion_reconciles_once(self):
        meta, payload = self.job()
        retention = LiveRetention(self.root, self.config)
        retention.note_completed(meta, self.state)
        original = retention._append
        def append(event):
            if event['event'] == 'deleted':
                raise RuntimeError('simulated crash')
            original(event)
        with patch.object(retention, '_append', side_effect=append):
            with self.assertRaises(RuntimeError):
                retention.sweep(self.state, force=True)
        self.assertFalse(payload.exists())
        restarted = LiveRetention(self.root, self.config)
        restarted.sweep(self.state, force=True)
        reclaimed = restarted.summary()['reclaimed_bytes']
        self.assertGreater(reclaimed, 0)
        self.assertEqual(LiveRetention(self.root, self.config).summary()['reclaimed_bytes'], reclaimed)

    def test_repeated_commits_bound_raw_payloads_and_do_not_walk_jobs(self):
        retention = LiveRetention(self.root, self.config)
        with patch.object(Path, 'rglob', side_effect=AssertionError('per-completion scan')):
            for number in range(40):
                meta, payload = self.job(str(number), disposition='stale' if number % 2 else 'consumed')
                retention.note_completed(meta, self.state)
                retention.sweep(self.state, force=True)
                self.assertFalse(payload.exists())
        self.assertEqual(list(self.root.rglob('experience.json')), [])
        self.assertEqual(retention.summary()['pending_delete_failures'], 0)

    def test_paths_traversal_links_and_reparse_ancestors_refused(self):
        with self.assertRaises(ValueError):
            safe_path(self.root, '../outside', must_exist=False)
        with self.assertRaises(ValueError):
            safe_path(self.root, self.base, must_exist=False)
        directory = self.root / 'linked'
        directory.mkdir()
        with patch('training_retention._is_reparse', side_effect=lambda path: path == directory):
            with self.assertRaises(ValueError):
                safe_path(self.root, directory / 'missing', must_exist=False)
        if hasattr(Path, 'symlink_to'):
            link = self.root / 'link'
            try:
                link.symlink_to(self.base, target_is_directory=True)
            except OSError:
                return
            with self.assertRaises(ValueError):
                safe_path(self.root, link / 'missing', must_exist=False)


    def test_folder_only_meta_resolved_commit_pruning_and_structured_pin(self):
        meta, payload = self.job()
        meta.pop('id')
        meta.pop('output')
        retention = LiveRetention(self.root, self.config)
        retention.note_completed(meta, self.state)
        write(self.base / 'history' / 'pins.json',
              {'schema': 1, 'runs': {str(self.root.resolve()): {'pinned': True}}})
        self.assertTrue(retention.sweep(self.state, force=True)['pinned'])
        self.assertTrue(payload.exists())
        write(self.base / 'history' / 'pins.json', {'schema': 1, 'runs': {}})
        result = retention.sweep(self.state, force=True)
        self.assertEqual(result['resolved_commits'], [str(Path(meta['folder']).relative_to(self.root))])
        self.state['retention_commits'].clear()
        self.save()
        self.assertEqual(LiveRetention(self.root, self.config).sweep(self.state, force=True)['reclaimed_bytes'],
                         result['reclaimed_bytes'])

    def test_journal_partial_tail_recovers_last_durable_intent(self):
        meta, payload = self.job()
        retention = LiveRetention(self.root, self.config)
        retention.note_completed(meta, self.state)
        with retention.journal.open('ab') as stream:
            stream.write(b'{"event":"del')
        restarted = LiveRetention(self.root, self.config)
        restarted.sweep(self.state, force=True)
        self.assertFalse(payload.exists())
        self.assertGreater(LiveRetention(self.root, self.config).summary()['reclaimed_bytes'], 0)


    def test_changed_receipt_refuses_and_references_through_reparse_refuse(self):
        meta, payload = self.job()
        retention = LiveRetention(self.root, self.config)
        retention.note_completed(meta, self.state)
        receipt = Path(meta['folder']) / 'final-process.json'
        data = json.loads(receipt.read_text())
        data['new_field'] = 'changed'
        write(receipt, data)
        with self.assertRaises(ValueError):
            retention.sweep(self.state, force=True)
        self.assertTrue(payload.exists())
        self.state['active'] = {'request': {'experience': str(payload)}}
        with patch('training_retention._is_reparse', side_effect=lambda p: p == payload.parent):
            with self.assertRaises(ValueError):
                protected_paths(self.root, self.state)

    def test_result_file_alone_and_non_payload_deletion_refuse(self):
        meta, payload = self.job()
        receipt = Path(meta['folder']) / 'final-process.json'
        receipt.unlink()
        with self.assertRaises((ValueError, FileNotFoundError)):
            LiveRetention(self.root, self.config).note_completed(meta, self.state)
        self.job()
        meta['payloads'] = [str(payload.with_name('result.json'))]
        with self.assertRaises(ValueError):
            LiveRetention(self.root, self.config).note_completed(meta, self.state)
        self.assertTrue(payload.exists())

    def test_payload_changed_during_sharing_retry_is_not_deleted(self):
        meta, payload = self.job()
        retention = LiveRetention(self.root, self.config)
        retention.note_completed(meta, self.state)
        import os
        original = os.unlink
        def replace_then_retry(path):
            if Path(path) == payload:
                payload.write_text('replacement', encoding='utf-8')
                raise PermissionError('sharing while replacement arrives')
            return original(path)
        with patch('training_retention.os.unlink', side_effect=replace_then_retry):
            with self.assertRaises(ValueError):
                retention.sweep(self.state, force=True)
        self.assertTrue(payload.exists())

    def test_durable_reference_changed_during_sharing_retry_refuses(self):
        meta, payload = self.job()
        retention = LiveRetention(self.root, self.config)
        retention.note_completed(meta, self.state)
        def protect_then_retry(path):
            changed = json.loads((self.root / 'state.json').read_text())
            changed['pipeline']['ready'] = [{'path': str(payload)}]
            write(self.root / 'state.json', changed)
            raise PermissionError('sharing while state changes')
        with patch('training_retention.os.unlink', side_effect=protect_then_retry):
            with self.assertRaises(ValueError):
                retention.sweep(self.state, force=True)
        self.assertTrue(payload.exists())

    @unittest.skipUnless(__import__('os').name == 'nt', 'Windows extended paths')
    def test_native_windows_extended_paths_share_containment_and_protection(self):
        meta, payload = self.job()
        extended = chr(92) * 2 + '?' + chr(92) + str(payload.resolve())
        extended_root = chr(92) * 2 + '?' + chr(92) + str(self.root.resolve())
        self.assertEqual(safe_path(self.root, extended), payload)
        self.assertEqual(safe_path(extended_root, payload), payload)
        self.state['pipeline']['ready'] = [{'path': extended}]
        self.save()
        self.assertIn(payload, protected_paths(self.root, self.state))
        with self.assertRaises(ValueError):
            safe_path(self.root, extended_root + chr(92) + '..' + chr(92) + 'outside', must_exist=False)
        with self.assertRaises(ValueError):
            safe_path(self.root, extended + '.', must_exist=False)
        with patch('training_retention._is_reparse', side_effect=lambda path: path == payload.parent):
            with self.assertRaises(ValueError):
                safe_path(self.root, extended)

    @unittest.skipUnless(__import__('os').name == 'nt', 'Windows namespace paths')
    def test_extended_unc_normalization_and_device_namespaces_refused(self):
        slash = chr(92)
        root = slash * 2 + 'server' + slash + 'share' + slash + 'run'
        ordinary = Path(root) / 'input.json'
        extended = slash * 2 + '?' + slash + 'UNC' + slash + str(ordinary)[2:]
        with patch('training_retention.os.path.lexists', return_value=False):
            self.assertEqual(safe_path(root, extended, must_exist=False), ordinary)
        for suffix in ('GLOBALROOT' + slash + 'Device' + slash + 'HarddiskVolume1', 'Volume{123}' + slash):
            with self.assertRaises(ValueError):
                safe_path(self.root, slash * 2 + '?' + slash + suffix, must_exist=False)
        for value in (slash * 2 + '.' + slash + 'C:' + slash + 'file',
                      str(self.root / 'input.json') + ':stream',
                      str(self.root / 'ambiguous ') + slash + 'file.json'):
            with self.assertRaises(ValueError):
                safe_path(self.root, value, must_exist=False)

    @unittest.skipUnless(__import__('os').name == 'nt', 'Windows pin path aliases')
    def test_full_pin_matches_case_and_extended_aliases(self):
        meta, payload = self.job()
        retention = LiveRetention(self.root, self.config)
        retention.note_completed(meta, self.state)
        aliases = [str(self.root).swapcase(), chr(92) * 2 + '?' + chr(92) + str(self.root).lower()]
        for alias in aliases:
            write(self.base / 'history' / 'pins.json', {'schema': 1, 'runs': {alias: {'pinned': True}}})
            self.assertTrue(retention.sweep(self.state, force=True)['pinned'])
            self.assertTrue(payload.exists())

    @unittest.skipUnless(__import__('os').name == 'nt', 'Windows pin path aliases')
    def test_malformed_matched_pin_alias_refuses_even_with_other_true_alias(self):
        retention = LiveRetention(self.root, self.config)
        for record in ({}, {'pinned': 'false'}, None):
            write(self.base / 'history' / 'pins.json', {'schema': 1, 'runs': {
                str(self.root): {'pinned': True}, str(self.root).swapcase(): record}})
            with self.assertRaises(ValueError):
                retention.summary()


if __name__ == '__main__':
    unittest.main()
