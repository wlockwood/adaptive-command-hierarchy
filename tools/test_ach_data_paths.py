"""Storage discovery and real profile preparation, without native execution."""
import contextlib
import io
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import types
import unittest
from unittest import mock

import ach_data_paths as paths
import overnight_fixed_training as fixed
import resilient_training as resilient
import verify_resilient_training as verify


class StorageTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name).resolve()
        self.repo = self.root/'code'
        self.store = self.root/'data'
        self.repo.mkdir()
        self.store.mkdir()
        self.env = mock.patch.dict(os.environ, {}, clear=False)
        self.env.start()
        self.addCleanup(self.env.stop)
        os.environ.pop('ACH_CODE_ROOT', None)
        os.environ.pop('ACH_DATA_ROOT', None)

    def configure(self, destination=None):
        path = destination or self.repo/'.ach-storage.json'
        path.write_text(json.dumps(dict(schema=1, code_root=str(self.repo), data_root=str(self.store))))

    def test_unconfigured_explicit_repo_does_not_consult_real_checkout(self):
        self.assertIsNone(paths.configured_data_root(self.repo))
        self.assertEqual(paths.code_root(self.repo), self.repo)
        self.assertEqual(paths.runs_root(self.repo), self.repo/'runs')
        self.assertEqual(paths.profiles_root(self.repo), self.repo/'runs')
        self.assertEqual(paths.builds_root(self.repo), self.repo/'runs')
        self.assertEqual(paths.cargo_target_root(self.repo), self.repo/'target')
        self.assertEqual(paths.dataset_root('models', self.repo), self.repo/'models')
        self.assertEqual(paths.dataset_root('examples', self.repo), self.repo/'examples')

    def test_configured_paths_and_explicit_environment_overrides(self):
        self.configure()
        self.assertEqual(paths.data_root(self.repo), self.store)
        self.assertEqual(paths.runs_root(self.repo), self.store/'runs')
        self.assertEqual(paths.profiles_root(self.repo), self.store/'profiles')
        self.assertEqual(paths.builds_root(self.repo), self.store/'builds')
        self.assertEqual(paths.cargo_target_root(self.repo), self.store/'cache/cargo/ach/target')
        self.assertEqual(paths.dataset_root('examples', self.repo), self.store/'inputs/examples')
        self.assertEqual(paths.dataset_root('experiments', self.repo), self.store/'inputs/experiments')
        self.assertEqual(paths.dataset_root('models', self.repo), self.store/'models')
        os.environ['ACH_DATA_ROOT'] = str(self.root/'override')
        os.environ['ACH_CODE_ROOT'] = str(self.root/'other-code')
        self.assertEqual(paths.code_root(self.repo), self.root/'other-code')
        self.assertEqual(paths.runs_root(self.repo), self.root/'override/runs')

    def test_frozen_module_discovers_store_ancestor_without_source_checkout_import(self):
        self.configure(self.store/'storage.json')
        scripts = self.store/'profiles/example/frozen/scripts'
        scripts.mkdir(parents=True)
        shutil.copyfile(paths.__file__, scripts/'ach_data_paths.py')
        command = [sys.executable, '-B', '-c',
            'import ach_data_paths as p; print(p.code_root()); print(p.runs_root())']
        result = subprocess.run(command, cwd=scripts, capture_output=True, text=True, check=True)
        self.assertEqual(result.stdout.splitlines(), [str(self.repo), str(self.store/'runs')])
        self.assertEqual(paths.code_root(scripts), self.repo)

    def test_source_and_data_aliases_resolve_to_canonical_roots(self):
        self.configure(self.store/'storage.json')
        alias = self.root/'data-alias'
        code_alias = self.root/'source-alias'
        os.symlink(self.store, alias, target_is_directory=True)
        os.symlink(self.repo, code_alias, target_is_directory=True)
        self.assertEqual(paths.code_root(alias), self.repo)
        self.assertEqual(paths.runs_root(alias), self.store/'runs')
        self.configure()
        self.assertEqual(paths.runs_root(code_alias), self.store/'runs')

    def test_unconfigured_launchers_keep_explicit_output_requirement(self):
        with mock.patch.object(verify, 'REPO', self.repo):
            with self.assertRaisesRegex(ValueError, '--out is required'):
                verify.output_path('build')
            self.assertEqual(verify.output_path('build', self.root/'chosen'), self.root/'chosen')
        with mock.patch.object(resilient, 'HERE', self.repo/'tools'), contextlib.redirect_stderr(io.StringIO()):
            with self.assertRaises(SystemExit):
                resilient.parser().parse_args(['prepare', '--trainer', 't', '--catalog', 'c',
                    '--pools', 'p', '--actor', 'a', '--seed', '1'])

    def test_malformed_configuration_and_escaping_dataset_are_rejected(self):
        (self.repo/'.ach-storage.json').write_text('{"schema": 99}')
        with self.assertRaisesRegex(ValueError, 'storage'):
            paths.data_root(self.repo)
        (self.repo/'.ach-storage.json').unlink()
        for name in ('../outside', '/outside', 'inputs/examples', ''):
            with self.subTest(name=name), self.assertRaises(ValueError):
                paths.dataset_root(name, self.repo)

    def test_frozen_script_closure_includes_storage_resolver(self):
        self.assertIn('ach_data_paths.py', resilient.script_files())

    def test_future_default_outputs_use_configured_roots_without_creating_them(self):
        self.configure()
        with mock.patch.object(verify, 'REPO', self.repo):
            self.assertEqual(verify.output_path('build').parent, self.store/'builds')
            self.assertEqual(verify.output_path('profile').parent, self.store/'profiles')
            self.assertEqual(verify.output_path('native-study').parent, self.store/'runs')
        with mock.patch.object(resilient, 'HERE', self.repo/'tools'):
            parsed = resilient.parser().parse_args(['prepare', '--trainer', 't', '--catalog', 'c',
                '--pools', 'p', '--actor', 'a', '--seed', '1'])
            self.assertEqual(parsed.out.parent, self.store/'runs')
        self.assertEqual(list(self.store.iterdir()), [])

    def test_profile_preparation_freezes_storage_and_checks_actual_recipe(self):
        self.configure()
        build = self.root/'build'
        (build/'bin').mkdir(parents=True)
        trainer = build/'bin/ach-train.exe'
        trainer.write_bytes(b'not executable')
        source = self.root/'frozen-source/ach/src/lib.rs'
        source.parent.mkdir(parents=True)
        source.write_text('source')
        fixed.persist(build/'build-receipt.json', dict(sources=[dict(path=str(source), sha256=fixed.sha(source))],
            artifacts={'ach-train.exe': dict(path=str(trainer), sha256=fixed.sha(trainer))}))
        measurement = dict(trainer_sha256=fixed.sha(trainer), train=128, development=32, workers=16,
            seconds_per_update=72., startup_seconds=580., bytes_per_update=228022.,
            fixed_bytes_per_lane=67108864, final_case_seconds=10., max_no_progress_seconds=71.)
        values = dict(out=self.store/'profiles/fresh', trainer=trainer)
        for name in ('catalog', 'pools', 'actor', 'calibration'):
            path = self.root/(name+'.json')
            fixed.persist(path, measurement if name == 'calibration' else {})
            values[name] = path
        # Keep the real scripts, but give their temporary checkout its own config.
        tools = self.repo/'tools'
        tools.mkdir()
        for name in resilient.script_files():
            (tools/name).parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(resilient.HERE/name, tools/name)
        with mock.patch.object(verify, 'REPO', self.repo), contextlib.redirect_stdout(io.StringIO()):
            verify.make_profile(types.SimpleNamespace(**values))
        profile_path = values['out']/'profile.json'
        profile = fixed.read(profile_path)
        self.assertEqual(Path(profile['output_parent']), self.store/'runs')
        self.assertTrue((values['out']/'frozen/scripts/ach_data_paths.py').is_file())
        before = profile_path.read_bytes()
        self.assertTrue(resilient.profile_report(profile_path, 10, now=1000)['ready'])
        # Stored advisory recipe cannot make a mismatching actual worker recipe ready.
        changed = profile | {'options': profile['options'] | {'workers': 16}}
        fixed.persist(values['out']/'changed.json', changed)
        self.assertFalse(resilient.profile_report(values['out']/'changed.json', 10, now=1000)['ready'])
        self.assertEqual(profile_path.read_bytes(), before)

        # A profile can live on a different volume from its campaign outputs.
        # Simulate limited space at the actual output store, with ample space
        # at the profile itself; readiness must use the output volume.
        portable = dict(profile)
        portable.pop('entry')
        fixed.persist(self.repo/'profile.json', portable)
        def disk_space(path):
            return types.SimpleNamespace(free=1 if Path(path).is_relative_to(self.store) else 10**15)
        with mock.patch.object(resilient.shutil, 'disk_usage', side_effect=disk_space):
            report = resilient.profile_report(self.repo/'profile.json', 10, now=1000)
        self.assertFalse(report['ready'])
        self.assertTrue(any('free disk' in problem for problem in report['problems']))

    def test_relocated_profile_refuses_stale_entry_without_rewriting_metadata(self):
        folder = self.store/'profiles/moved'
        folder.mkdir(parents=True)
        old = self.repo/'runs/old/frozen/scripts/resilient_training.py'
        profile = folder/'profile.json'
        fixed.persist(profile, dict(entry=str(old), pins={}))
        before = profile.read_bytes()
        with self.assertRaisesRegex(ValueError, 'fresh.*profile'):
            resilient.profile_report(profile, 10)
        self.assertEqual(profile.read_bytes(), before)


if __name__ == '__main__':
    unittest.main()
