"""Fixture-only tests of lossless, reference-aware case bundle retirement."""
import hashlib
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch
import zipfile

from training_case_cache import archive_retired_bundles


def digest(data):
    return hashlib.sha256(data).hexdigest()


def write(path, data):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(data), encoding='utf-8')


class CaseCacheTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name) / 'managed'
        self.history = Path(self.tmp.name) / 'history'
        self.generator = self.root / 'frozen/scripts/prepare-procedural-battles.py'
        self.generator.parent.mkdir(parents=True)
        self.generator.write_bytes(b'frozen generator')
        self.plan = {'retention': {'schema': 1, 'enabled': True},
                     'frozen_sha256': {str(self.generator): digest(self.generator.read_bytes())}}
        write(self.root / 'plan.json', self.plan)
        self.state = {'pipeline_bundle': 1, 'active': {}, 'pipeline': {'ready': [], 'updating': None},
                      'plan_sha256': digest((self.root / 'plan.json').read_bytes())}
        self.bundle = self.root / 'pipeline/cases/bundle-000000'
        files = {'train/0000.json': b'{"map_path":"../inputs/map.json"}',
                 'inputs/map.json': b'{"original":"map bytes"}'}
        for name, value in files.items():
            file = self.bundle / name
            file.parent.mkdir(parents=True, exist_ok=True)
            file.write_bytes(value)
        manifest = {'schema_version': 1, 'generator_sha256': digest(self.generator.read_bytes()),
                    'cases': [{'file': 'train/0000.json'}],
                    'outputs': {name: digest(value) for name, value in files.items()}}
        write(self.bundle / 'manifest.json', manifest)
        self.original = {str(p.relative_to(self.bundle)).replace('\\', '/'): p.read_bytes()
                         for p in self.bundle.rglob('*') if p.is_file()}
        self.save()

    def save(self):
        write(self.root / 'state.json', self.state)

    def run_cache(self):
        return archive_retired_bundles(self.root, self.state, self.history)

    def test_archive_preserves_exact_files_and_index_hashes_idempotently(self):
        result = self.run_cache()
        self.assertEqual(result['archived_bundles'], 1)
        self.assertEqual(result['reclaimed_bytes'], sum(map(len, self.original.values())))
        self.assertFalse(self.bundle.exists())
        archive = self.root / 'pipeline/case-history/bundle-000000.zip'
        with zipfile.ZipFile(archive) as source:
            self.assertEqual(set(source.namelist()), set(self.original))
            for name, data in self.original.items():
                self.assertEqual(source.read(name), data)
        index = json.loads(archive.with_suffix('.index.json').read_text())
        self.assertEqual(index['archive_sha256'], digest(archive.read_bytes()))
        self.assertEqual(set(index['files']), set(self.original))
        self.assertEqual(self.run_cache()['reclaimed_bytes'], 0)
        self.assertEqual(self.run_cache()['archived_bundles'], 0)

    def test_referenced_active_ready_updating_and_snapshot_bundle_stay(self):
        scenario = str(self.bundle / 'train/0000.json')
        for place in ('active', 'ready', 'updating', 'snapshot'):
            with self.subTest(place=place):
                self.state['active'] = {}
                self.state['pipeline'] = {'ready': [], 'updating': None}
                if place == 'active':
                    self.state['active'] = {'job': {'request': {'scenario': scenario}}}
                elif place == 'snapshot':
                    snapshot = self.root / 'pipeline/models/checkpoint.json'
                    write(snapshot, {'state': {'bundle_inputs': [{'scenario': scenario}]}})
                    self.state['pipeline']['snapshot'] = str(snapshot)
                else:
                    experience = self.root / 'jobs/job/output/experience.json'
                    write(experience, {'scenario': scenario})
                    self.state['pipeline'][place] = [{'path': str(experience)}]
                self.save()
                self.assertEqual(self.run_cache()['archived_bundles'], 0)
                self.assertTrue(self.bundle.exists())

    def test_full_pin_and_unmanaged_and_current_bundle_stay(self):
        write(self.history / 'pins.json', {'schema': 1, 'runs': {str(self.root): {'pinned': True}}})
        self.assertEqual(self.run_cache()['archived_bundles'], 0)
        self.assertTrue(self.bundle.exists())
        write(self.history / 'pins.json', {'schema': 1, 'runs': {}})
        self.state['pipeline_bundle'] = 0
        self.save()
        self.assertEqual(self.run_cache()['archived_bundles'], 0)
        self.plan['retention']['enabled'] = False
        write(self.root / 'plan.json', self.plan)
        self.state['plan_sha256'] = digest((self.root / 'plan.json').read_bytes())
        self.save()
        self.assertEqual(self.run_cache()['archived_bundles'], 0)
        self.assertTrue(self.bundle.exists())

    def test_changed_source_generator_or_unsaved_state_refused(self):
        (self.bundle / 'train/0000.json').write_bytes(b'changed')
        with self.assertRaises(ValueError):
            self.run_cache()
        self.assertTrue(self.bundle.exists())
        (self.bundle / 'train/0000.json').write_bytes(self.original['train/0000.json'])
        self.generator.write_bytes(b'changed generator')
        with self.assertRaises(ValueError):
            self.run_cache()
        self.assertTrue(self.bundle.exists())

    def test_unknown_references_and_missing_experience_fail_closed(self):
        self.state['pipeline']['ready'] = [{'job_id': 'unknown', 'path': str(self.root / 'missing.json')}]
        self.save()
        with self.assertRaises(ValueError):
            self.run_cache()
        self.assertTrue(self.bundle.exists())

    def test_traversal_manifest_and_reparse_refused(self):
        manifest = json.loads((self.bundle / 'manifest.json').read_text())
        manifest['outputs']['../outside'] = 'invalid'
        write(self.bundle / 'manifest.json', manifest)
        with self.assertRaises(ValueError):
            self.run_cache()
        write(self.bundle / 'manifest.json', json.loads(self.original['manifest.json']))
        with patch('training_case_cache.safe_path', side_effect=ValueError('reparse')):
            with self.assertRaises(ValueError):
                self.run_cache()
        self.assertTrue(self.bundle.exists())

    def test_crash_during_removal_reconciles_losslessly(self):
        import os
        original_unlink = os.unlink
        calls = []
        def crash(path, *args, **kwargs):
            if str(path).startswith(str(self.bundle)):
                calls.append(path)
                if len(calls) == 2:
                    raise RuntimeError('crash after first removal')
            return original_unlink(path, *args, **kwargs)
        with patch('training_case_cache.os.unlink', side_effect=crash):
            with self.assertRaises(RuntimeError):
                self.run_cache()
        recovered = self.run_cache()
        self.assertFalse(self.bundle.exists())
        self.assertEqual(recovered['archived_bundles'], 1)
        self.assertEqual(self.run_cache()['reclaimed_bytes'], 0)
        with zipfile.ZipFile(self.root / 'pipeline/case-history/bundle-000000.zip') as source:
            self.assertEqual({name: source.read(name) for name in source.namelist()}, self.original)

    def test_completed_archives_are_not_rehashed_on_subsequent_calls(self):
        self.run_cache()
        with patch('training_case_cache._verify_archive', side_effect=AssertionError('historical scan')):
            self.assertEqual(self.run_cache()['archived_bundles'], 0)

    def test_frozen_input_and_reparse_bundle_protect_or_refuse(self):
        manifest_path = self.bundle / 'manifest.json'
        self.plan['frozen_sha256'][str(manifest_path)] = digest(manifest_path.read_bytes())
        write(self.root / 'plan.json', self.plan)
        self.state['plan_sha256'] = digest((self.root / 'plan.json').read_bytes())
        self.save()
        self.assertEqual(self.run_cache()['archived_bundles'], 0)
        self.plan['frozen_sha256'].pop(str(manifest_path))
        write(self.root / 'plan.json', self.plan)
        self.state['plan_sha256'] = digest((self.root / 'plan.json').read_bytes())
        self.save()
        import training_retention
        actual = training_retention._is_reparse
        with patch('training_retention._is_reparse', side_effect=lambda path: path == self.bundle or actual(path)):
            with self.assertRaises(ValueError):
                self.run_cache()
        self.assertTrue(self.bundle.exists())

    def test_changed_snapshot_identity_and_state_refuse(self):
        snapshot = self.root / 'pipeline/models/checkpoint.json'
        write(snapshot, {'state': {'bundle_inputs': []}})
        self.state['pipeline']['snapshot'] = str(snapshot)
        self.state['pipeline']['snapshot_sha256'] = 'wrong'
        self.save()
        with self.assertRaises(ValueError):
            self.run_cache()
        self.assertTrue(self.bundle.exists())
        self.state['pipeline'] = {'ready': [], 'updating': None}
        self.state['pipeline_bundle'] = 2
        with self.assertRaises(ValueError):
            self.run_cache()
        self.assertTrue(self.bundle.exists())

    @unittest.skipUnless(__import__('os').name == 'nt', 'Windows native canonical paths')
    def test_native_extended_snapshot_config_and_scenario_keep_referenced_bundle(self):
        def native(path):
            return chr(92) * 2 + '?' + chr(92) + str(path.resolve())
        config = self.root / 'pipeline/config.json'
        write(config, {'train': [native(self.bundle / 'train/0000.json')]})
        snapshot = self.root / 'pipeline/models/checkpoint.json'
        write(snapshot, {'state': {'config': native(config),
                                  'bundle_inputs': [{'path': native(self.bundle / 'train/0000.json')}]}})
        self.state['pipeline']['snapshot'] = native(snapshot)
        self.state['pipeline']['snapshot_sha256'] = digest(snapshot.read_bytes())
        self.save()
        self.assertEqual(self.run_cache()['archived_bundles'], 0)
        self.assertTrue(self.bundle.exists())

    def _sharing_replacement_run(self, suffix):
        import os
        original_replace = os.replace
        state_bytes = (self.root / 'state.json').read_bytes()
        failed = []
        def locked_once(source, destination):
            if str(destination).endswith(suffix) and not failed:
                failed.append(str(destination))
                error = PermissionError('synthetic transient read lock')
                error.winerror = 32
                raise error
            return original_replace(source, destination)
        with patch('training_case_cache.os.replace', side_effect=locked_once):
            result = self.run_cache()
        self.assertEqual(len(failed), 1)
        self.assertEqual(result['archived_bundles'], 1)
        self.assertEqual((self.root / 'state.json').read_bytes(), state_bytes)
        with zipfile.ZipFile(self.root / 'pipeline/case-history/bundle-000000.zip') as source:
            self.assertEqual({name: source.read(name) for name in source.namelist()}, self.original)
        self.assertEqual(self.run_cache()['reclaimed_bytes'], 0)

    def test_archive_zip_publication_recovers_transient_windows_read_lock(self):
        self._sharing_replacement_run('.zip')

    def test_archive_metadata_publication_recovers_transient_windows_read_lock(self):
        self._sharing_replacement_run('.index.json')

    def test_unlink_sharing_failure_leaves_pending_archive_for_next_sweep(self):
        import os
        original_unlink = os.unlink
        calls = []
        def locked_source(path, *args, **kwargs):
            if str(path).startswith(str(self.bundle)):
                calls.append(path)
                raise PermissionError('synthetic source sharing lock')
            return original_unlink(path, *args, **kwargs)
        with patch('training_case_cache.os.unlink', side_effect=locked_source):
            result = self.run_cache()
        self.assertEqual(len(calls), 3)
        self.assertEqual(result['archived_bundles'], 0)
        self.assertTrue(self.bundle.exists())
        index = json.loads((self.root / 'pipeline/case-history/bundle-000000.index.json').read_text())
        self.assertEqual(index['status'], 'archived')
        self.assertEqual(self.run_cache()['archived_bundles'], 1)
        self.assertFalse(self.bundle.exists())

    @unittest.skipUnless(__import__('os').name == 'nt', 'Windows pin path aliases')
    def test_full_pin_case_and_extended_aliases_prevent_case_retirement(self):
        aliases = [str(self.root).swapcase(), chr(92) * 2 + '?' + chr(92) + str(self.root).lower()]
        for alias in aliases:
            write(self.history / 'pins.json', {'schema': 1, 'runs': {alias: {'pinned': True}}})
            self.assertEqual(self.run_cache()['archived_bundles'], 0)
            self.assertTrue(self.bundle.exists())

    @unittest.skipUnless(__import__('os').name == 'nt', 'Windows pin path aliases')
    def test_malformed_matched_pin_alias_refuses_case_retirement(self):
        for record in ({}, {'pinned': 'false'}, None):
            write(self.history / 'pins.json', {'schema': 1, 'runs': {str(self.root).swapcase(): record}})
            with self.assertRaises(ValueError):
                self.run_cache()
            self.assertTrue(self.bundle.exists())


if __name__ == '__main__':
    unittest.main()
