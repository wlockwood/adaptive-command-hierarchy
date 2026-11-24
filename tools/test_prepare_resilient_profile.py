"""ACH-1279 tests: temporary synthetic fixtures only; no trainer, campaign or real profile is touched."""
import contextlib
import hashlib
import io
import json
import math
from pathlib import Path
import subprocess
import sys
import tempfile
import types
import unittest
from unittest import mock

HERE = Path(__file__).resolve().parent
if str(HERE) not in sys.path:
    sys.path.insert(0, str(HERE))

import prepare_resilient_profile as prep
import resilient_training as launcher

TRAINER_BYTES = b'synthetic trainer bytes; never executed'
OPTIONS = dict(slots=2, reserves=4, workers=32, iterations=1550, output_gib=5.5)


def digest(path):
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


def tree(root):
    return {str(p.relative_to(root)): digest(p) for p in sorted(Path(root).rglob('*')) if p.is_file()}


def dump(path, value):
    Path(path).parent.mkdir(parents=True, exist_ok=True)
    Path(path).write_text(json.dumps(value, sort_keys=True), encoding='utf-8')


class Fixture:
    """Synthetic tools directory, frozen-source tree, build receipt, inputs and calibration."""

    def __init__(self, root):
        self.root = Path(root)
        self.tools = self.root/'tools'
        self.write_tools()
        self.build = self.root/'old/build'
        (self.build/'bin').mkdir(parents=True)
        self.trainer = self.build/'bin/ach-train.exe'
        self.trainer.write_bytes(TRAINER_BYTES)
        self.source_root = self.root/'old/frozen-source'
        rows = []
        for name in ('ach/Cargo.toml', 'ach/src/lib.rs', 'minibar/Cargo.toml'):
            path = self.source_root/name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text('source '+name)
            rows.append(dict(path=str(path), sha256=digest(path)))
        self.receipt = self.build/'build-receipt.json'
        dump(self.receipt, dict(build_identity=dict(ach='1', minibar='2'), sources=rows,
            artifacts={'ach-train.exe': dict(path=str(self.trainer), sha256=digest(self.trainer))}, scope='fixture'))
        self.catalog, self.pools, self.actor = (self.root/'in'/n for n in ('catalog.json', 'pools.json', 'actor.json'))
        dump(self.catalog, dict(units=[1]))
        dump(self.pools, dict(pools=[2]))
        dump(self.actor, dict(parameters=[0.5, -0.25]))
        self.calibration = self.root/'in/calibration.json'
        self.write_calibration()
        self.out_parent = self.root/'packages'
        self.out_parent.mkdir()
        self.campaigns = self.root/'campaigns'

    def write_tools(self):
        self.tools.mkdir()
        (self.tools/'fixtures').mkdir()
        (self.tools/'fixtures/data.json').write_text('{"data": 1}')
        (self.tools/'resilient_training.py').write_text(
            "SCRIPTS = ('resilient_training.py', 'helper_a.py')\n"
            "import json\nimport helper_a\n"
            "def lazy():\n    import helper_lazy\n"
            "DATA = 'fixtures/data.json'\nLOADED = 'helper_loaded.py'\n")
        (self.tools/'helper_a.py').write_text('import os\nfrom helper_b import value\n')
        (self.tools/'helper_b.py').write_text('value = 1\n')
        (self.tools/'helper_lazy.py').write_text('import sys\n')
        (self.tools/'helper_loaded.py').write_text('x = 1\n')

    def write_calibration(self, **changes):
        value = dict(trainer_sha256=digest(self.trainer), train=128, development=32, workers=16,
            seconds_per_update=72.2, bytes_per_update=228022., startup_seconds=579.2, final_case_seconds=10.1,
            max_no_progress_seconds=70.6, max_update_seconds=276.6, fixed_bytes_per_lane=67108864,
            campaign='synthetic-completed-measurement', contract_sha256='a'*64,
            measured_utc='2026-11-12T14:39:46+00:00')
        value.update(changes)
        value = {k: v for k, v in value.items() if v is not None}
        self.calibration.write_text(json.dumps(value), encoding='utf-8')

    def arguments(self, name='new-profile', **changes):
        values = dict(out=self.out_parent/name, trainer=self.trainer, catalog=self.catalog, pools=self.pools,
            actor=self.actor, calibration=self.calibration, output_parent=self.campaigns,
            options=dict(OPTIONS), hours=[10, 72], tools_dir=self.tools)
        values.update(changes)
        return values

    def prepare(self, name='new-profile', **changes):
        plan_only = changes.pop('plan_only', False)
        return prep.prepare_profile(plan_only=plan_only, **self.arguments(name, **changes))


def roomy_disk():
    return mock.patch.object(launcher.shutil, 'disk_usage', return_value=types.SimpleNamespace(free=2**50))


class PreparationTests(unittest.TestCase):
    def setUp(self):
        self.folder = tempfile.TemporaryDirectory()
        self.addCleanup(self.folder.cleanup)
        self.fx = Fixture(self.folder.name)

    def test_package_passes_existing_read_only_checker_and_reports_hashes(self):
        report = self.fx.prepare()
        out = Path(report['profile']).parent
        profile = json.loads((out/'profile.json').read_text())
        with roomy_disk():
            for hours in (10, 72):
                checked = launcher.profile_report(out/'profile.json', hours)
                self.assertTrue(checked['ready'], checked['problems'])
        self.assertEqual(profile['entry'], str(out/'frozen/scripts/resilient_training.py'))
        self.assertEqual(profile['options'], OPTIONS)
        self.assertEqual(profile['recipe'], dict(trainer_sha256=digest(self.fx.trainer), train=128,
                                                development=32, workers=16))
        self.assertFalse((out/prep.MARKER).exists())
        for row in report['files']:
            self.assertEqual(digest(row['copied']), row['sha256'])
            self.assertTrue(Path(row['copied']).is_relative_to(out))
            if not row['rewritten']:
                self.assertEqual(digest(row['original']), row['sha256'])
                self.assertNotEqual(Path(row['original']), Path(row['copied']))
        self.assertEqual({r['copied'] for r in report['files']}, set(profile['pins']))
        copied = {str(p) for p in out.rglob('*') if p.is_file()}
        self.assertEqual(copied, set(profile['pins'])|{str(out/'profile.json'), str(out/prep.REPORT)})
        rows = {r['role'] for r in report['files']}
        self.assertEqual(rows, {'script', 'data', 'trainer', 'build-receipt', 'build-source', 'catalog',
                                'pools', 'actor', 'calibration'})
        saved = json.loads((out/prep.REPORT).read_text())
        self.assertEqual(saved['profile_sha256'], digest(out/'profile.json'))
        self.assertEqual(saved['executed'], dict(trainer=False, helper_scripts=False, native_work=False,
                                                  calibration=False))
        self.assertTrue(all('--check-only' in c or 'explicit' in c for c in saved['launch_is_separate']))
        receipt = json.loads((out/'inputs/build/build-receipt.json').read_text())
        self.assertEqual(receipt['copied_from_build_receipt_sha256'], digest(self.fx.receipt))
        self.assertTrue(all(Path(r['path']).is_relative_to(out/'frozen-source') for r in receipt['sources']))

    def test_package_is_independent_of_originals_after_preparation(self):
        report = self.fx.prepare()
        out = Path(report['profile']).parent
        for path in (*self.fx.tools.rglob('*.py'), self.fx.trainer, self.fx.catalog, self.fx.calibration):
            path.write_bytes(path.read_bytes()+b'\n#changed after preparation')
        with roomy_disk():
            self.assertTrue(launcher.profile_report(out/'profile.json', 10)['ready'])

    def test_closure_includes_transitive_lazy_and_literal_helpers(self):
        report = self.fx.prepare()
        scripts = {Path(r['copied']).name for r in report['files'] if r['role'] == 'script'}
        self.assertEqual(scripts, {'resilient_training.py', 'helper_a.py', 'helper_b.py',
                                   'helper_lazy.py', 'helper_loaded.py'})
        self.assertEqual([r['original'] for r in report['files'] if r['role'] == 'data'],
                         [str((self.fx.tools/'fixtures/data.json').resolve())])

    def test_real_helper_closure_contains_launcher_closure_read_only(self):
        if not (HERE/'resilient_training.py').is_file():
            self.skipTest('launcher not present')
        found = prep.closure(HERE)
        self.assertLessEqual(set(launcher.script_files()), set(found['scripts'])|set(found['data']))
        self.assertIn('platoon_panel_recipe.py', found['scripts'])
        self.assertIn('prepare_contested_defend_panels.py', found['scripts'])

    def test_preparation_is_reproducible_and_old_profiles_stay_byte_identical(self):
        legacy = self.fx.out_parent/'legacy-profile'
        dump(legacy/'profile.json', dict(old=True))
        (legacy/'frozen/scripts').mkdir(parents=True)
        (legacy/'frozen/scripts/resilient_training.py').write_text('old frozen launcher')
        before = tree(self.fx.root)
        first = self.fx.prepare('first')
        second = self.fx.prepare('second')
        self.assertEqual({k: v for k, v in tree(self.fx.root).items()
                          if not k.startswith(('packages\\first', 'packages\\second', 'packages/first', 'packages/second'))},
                         before)
        one, two = Path(first['profile']).parent, Path(second['profile']).parent
        same = lambda root: {k: v for k, v in tree(root).items()
                             if k not in ('profile.json', prep.REPORT, 'inputs\\build\\build-receipt.json',
                                          'inputs/build/build-receipt.json')}
        self.assertEqual(same(one), same(two))
        self.assertEqual(json.loads((one/'profile.json').read_text())['pins'].keys().__len__(),
                         len(json.loads((two/'profile.json').read_text())['pins']))

    def test_existing_destination_is_refused_and_left_unchanged(self):
        for kind in ('directory', 'empty', 'file'):
            destination = self.fx.out_parent/('exists-'+kind)
            if kind == 'file':
                destination.write_text('keep')
            else:
                destination.mkdir()
                if kind == 'directory':
                    (destination/'profile.json').write_text('{"keep": true}')
            before = tree(destination) if destination.is_dir() else digest(destination)
            with self.assertRaisesRegex(prep.Refusal, 'NEW output'):
                self.fx.prepare('exists-'+kind)
            self.assertEqual(tree(destination) if destination.is_dir() else digest(destination), before)

    def test_missing_parent_and_output_inside_tools_are_refused(self):
        with self.assertRaisesRegex(prep.Refusal, 'does not exist'):
            self.fx.prepare(out=self.fx.root/'nowhere/new')
        with self.assertRaisesRegex(prep.Refusal, 'inside the tools'):
            self.fx.prepare(out=self.fx.tools/'new')

    def test_missing_imports_are_refused_before_anything_is_written(self):
        (self.fx.tools/'helper_b.py').unlink()
        with self.assertRaisesRegex(prep.Refusal, "unresolved import 'helper_b'"):
            self.fx.prepare()
        self.assertFalse((self.fx.out_parent/'new-profile').exists())

    def test_missing_seed_helper_and_local_packages_are_refused(self):
        (self.fx.tools/'helper_a.py').unlink()
        with self.assertRaisesRegex(prep.Refusal, 'helper_a'):
            self.fx.prepare()
        (self.fx.tools/'helper_a.py').write_text('import pkg.sub\n')
        (self.fx.tools/'pkg').mkdir()
        with self.assertRaisesRegex(prep.Refusal, 'local package'):
            self.fx.prepare()

    def test_lazy_missing_import_is_refused_and_allowlist_is_explicit(self):
        (self.fx.tools/'helper_lazy.py').write_text('import not_a_stdlib_module\n')
        with self.assertRaisesRegex(prep.Refusal, 'not_a_stdlib_module'):
            self.fx.prepare()
        report = self.fx.prepare(allowed_imports=['not_a_stdlib_module'])
        self.assertTrue(Path(report['profile']).is_file())

    def test_moved_build_sources_are_refused_then_accepted_only_with_matching_hashes(self):
        moved = self.fx.root/'relocated/frozen-source'
        moved.parent.mkdir()
        self.fx.source_root.rename(moved)
        with self.assertRaisesRegex(prep.Refusal, 'missing.*--source-root'):
            self.fx.prepare()
        self.assertFalse((self.fx.out_parent/'new-profile').exists())
        (moved/'ach/src/lib.rs').write_text('tampered')
        with self.assertRaisesRegex(prep.Refusal, 'differs from its receipt'):
            self.fx.prepare(source_root=moved)
        (moved/'ach/src/lib.rs').write_text('source ach/src/lib.rs')
        report = self.fx.prepare(source_root=moved)
        self.assertEqual(report['build']['source_root'], str(moved.resolve()))
        self.assertTrue(any(r['original'].startswith(str(self.fx.source_root)) for r in report['files']
                            if r['role'] == 'build-source'))

    def test_unsafe_or_unfrozen_receipt_sources_and_wrong_trainer_are_refused(self):
        original = json.loads(self.fx.receipt.read_text())
        for path, message in ((str(self.fx.root/'elsewhere/a.rs'), 'not a frozen copy'),
                              (str(self.fx.source_root/'..'/'..'/'escape.rs'), 'safe relative')):
            broken = json.loads(json.dumps(original))
            broken['sources'][0]['path'] = path
            if message == 'safe relative':
                broken['sources'][0]['path'] = str(self.fx.source_root)+'/../escape.rs'
            dump(self.fx.receipt, broken)
            with self.assertRaisesRegex(prep.Refusal, message):
                self.fx.prepare()
        dump(self.fx.receipt, original)
        self.fx.trainer.write_bytes(b'a different trainer')
        with self.assertRaisesRegex(prep.Refusal, 'differs from its build receipt'):
            self.fx.prepare()

    def test_mutation_during_copying_is_refused_and_leaves_no_package(self):
        real = prep._copy_file
        for when in ('after', 'before'):
            def mutate(source, destination, when=when):
                if Path(source).name == 'helper_b.py':
                    if when == 'before':
                        Path(source).write_text('value = 2\n')
                    result = real(source, destination)
                    if when == 'after':
                        Path(source).write_text('value = 3\n')
                    return result
                return real(source, destination)
            with mock.patch.object(prep, '_copy_file', side_effect=mutate):
                with self.assertRaisesRegex(prep.Refusal, 'changed (while copying|during preparation)'):
                    self.fx.prepare('mutating-'+when)
            self.assertFalse((self.fx.out_parent/('mutating-'+when)).exists())
            (self.fx.tools/'helper_b.py').write_text('value = 1\n')

    def test_copy_that_differs_from_source_is_refused(self):
        real = prep._copy_file
        def corrupt(source, destination):
            digest_value = real(source, destination)
            if Path(source).name == 'actor.json':
                Path(destination).write_bytes(b'{}')
            return digest_value
        with mock.patch.object(prep, '_copy_file', side_effect=corrupt):
            with self.assertRaisesRegex(prep.Refusal, 'copied file differs'):
                self.fx.prepare()
        self.assertFalse((self.fx.out_parent/'new-profile').exists())

    def test_worker_and_panel_mismatch_with_calibration_is_refused(self):
        self.setUp_no_write()
        for changes, options, message in (
                (dict(workers=8), {}, 'worker/panel mismatch.*workers=8'),
                (dict(train=64), {}, 'worker/panel mismatch.*train=64'),
                (dict(development=16), {}, 'worker/panel mismatch.*development'),
                ({}, dict(train_cases=64), 'worker/panel mismatch.*train=128'),
                ({}, dict(slots=1, reserves=0), 'worker/panel mismatch.*workers=16'),
                (dict(trainer_sha256='b'*64), {}, 'different trainer'),
                (dict(train=128.0), {}, 'worker/panel mismatch')):
            self.fx.write_calibration(**changes)
            with self.assertRaisesRegex(prep.Refusal, message):
                self.fx.prepare(options=dict(OPTIONS, **options))
        self.fx.write_calibration()
        with self.assertRaisesRegex(prep.Refusal, 'divide evenly'):
            self.fx.prepare(options=dict(OPTIONS, workers=31))

    def test_incomplete_or_invalid_calibration_is_refused(self):
        self.setUp_no_write()
        for key in prep.MEASUREMENTS+prep.PROVENANCE+('trainer_sha256', 'train', 'workers'):
            self.fx.write_calibration(**{key: None})
            with self.assertRaisesRegex(prep.Refusal, 'incomplete calibration|provenance'):
                self.fx.prepare()
        for key in prep.MEASUREMENTS:
            for bad in (0, -1, True, 'fast'):
                self.fx.write_calibration(**{key: bad})
                with self.assertRaisesRegex(prep.Refusal, 'invalid measurement: '+key):
                    self.fx.prepare()
        self.fx.write_calibration()
        text = json.dumps({**json.loads(self.fx.calibration.read_text()), 'seconds_per_update': float('nan')})
        self.fx.calibration.write_text(text)
        with self.assertRaisesRegex(prep.Refusal, 'invalid measurement'):
            self.fx.prepare()
        self.fx.write_calibration(contract_sha256='xyz')
        with self.assertRaisesRegex(prep.Refusal, 'sha256 digest'):
            self.fx.prepare()
        self.fx.calibration.write_text('[1, 2]')
        with self.assertRaisesRegex(prep.Refusal, 'JSON object'):
            self.fx.prepare()

    def setUp_no_write(self):
        patcher = mock.patch.object(prep, 'execute', side_effect=AssertionError('refusal must precede any write'))
        patcher.start()
        self.addCleanup(patcher.stop)

    def test_insufficient_declared_work_supply_is_refused(self):
        self.setUp_no_write()
        with self.assertRaisesRegex(prep.Refusal, 'finite work supply'):
            self.fx.prepare(options=dict(OPTIONS, iterations=1000), hours=[72])
        with self.assertRaisesRegex(prep.Refusal, 'finite work supply'):
            self.fx.prepare(options=dict(OPTIONS, iterations=1000), hours=[10, 72])
        with self.assertRaisesRegex(prep.Refusal, 'finite work supply'):
            self.fx.prepare(options=dict(OPTIONS, reserves=0, slots=2), hours=[72])
        self.assertFalse((self.fx.out_parent/'new-profile').exists())
        report = self.fx.prepare(options=dict(OPTIONS, iterations=1000), hours=[10], plan_only=True)
        self.assertLess(report['capacity'][0]['max_hours_supported'], 72)
        self.assertGreater(report['capacity'][0]['max_hours_supported'], 10)

    def test_finite_output_capacity_is_enforced(self):
        self.setUp_no_write()
        with self.assertRaisesRegex(prep.Refusal, 'exceed reserved output capacity'):
            self.fx.prepare(options=dict(OPTIONS, output_gib=1))
        for bad in (math.nan, math.inf, -1, 0, 1025):
            with self.assertRaises(ValueError):
                self.fx.prepare(options=dict(OPTIONS, output_gib=bad))
        with self.assertRaisesRegex(prep.Refusal, 'declare explicitly: output_gib'):
            self.fx.prepare(options={k: v for k, v in OPTIONS.items() if k != 'output_gib'})
        with self.assertRaisesRegex(prep.Refusal, 'declare explicitly: workers'):
            self.fx.prepare(options={k: v for k, v in OPTIONS.items() if k != 'workers'})
        with self.assertRaisesRegex(prep.Refusal, 'unsupported profile option'):
            self.fx.prepare(options=dict(OPTIONS, hours=10))
        with self.assertRaisesRegex(prep.Refusal, 'must be an integer'):
            self.fx.prepare(options=dict(OPTIONS, iterations=1550.0))
        self.assertFalse((self.fx.out_parent/'new-profile').exists())

    def test_invalid_duration_is_refused(self):
        for hours in ([169], [0], [math.nan], [1]):
            with self.assertRaises(ValueError):
                self.fx.prepare(hours=hours)

    def test_free_space_is_reported_as_warning_not_refusal(self):
        with mock.patch.object(prep.shutil, 'disk_usage', return_value=types.SimpleNamespace(free=1)), \
                mock.patch.object(launcher.shutil, 'disk_usage', return_value=types.SimpleNamespace(free=1)):
            report = self.fx.prepare(hours=[10])
        self.assertTrue(report['warnings'])
        self.assertTrue(all('free' in w for w in report['warnings']))

    def test_actor_catalog_and_pool_inputs_are_validated(self):
        dump(self.fx.actor, dict(parameters=[]))
        with self.assertRaisesRegex(prep.Refusal, 'parameter list'):
            self.fx.prepare()
        self.fx.actor.write_text('not json')
        with self.assertRaisesRegex(prep.Refusal, 'actor is not valid JSON'):
            self.fx.prepare()
        self.fx.actor.unlink()
        with self.assertRaisesRegex(prep.Refusal, 'actor is missing'):
            self.fx.prepare()

    def test_preparation_never_executes_anything_or_accepts_timing_guesses(self):
        def refuse(*_a, **_k):
            raise AssertionError('preparation must not execute processes')
        with mock.patch.object(subprocess, 'Popen', refuse), mock.patch.object(subprocess, 'run', refuse), \
                mock.patch('os.system', refuse), mock.patch('os.startfile', refuse, create=True):
            self.fx.prepare()
        flags = {action.option_strings[0] for action in prep.parser()._actions if action.option_strings}
        self.assertFalse({f for f in flags if any(w in f for w in ('seconds-per-update', 'bytes-per-update',
                                                                   'startup-seconds', 'final-case-seconds', 'no-progress',
                                                                   'measure', 'estimate', 'guess'))})
        self.assertIn('--calibration', flags)
        import ast
        tree_ = ast.parse(Path(prep.__file__).read_text())
        imported = {a.name.split('.')[0] for n in ast.walk(tree_) if isinstance(n, ast.Import) for a in n.names}
        imported |= {n.module.split('.')[0] for n in ast.walk(tree_) if isinstance(n, ast.ImportFrom)}
        self.assertFalse(imported & {'subprocess', 'importlib', 'runpy', 'multiprocessing', 'ctypes'})
        called = {n.func.id for n in ast.walk(tree_) if isinstance(n, ast.Call) and isinstance(n.func, ast.Name)}
        self.assertFalse(called & {'exec', 'eval', '__import__', 'compile'})
        attributes = {n.attr for n in ast.walk(tree_) if isinstance(n, ast.Attribute)}
        self.assertFalse(attributes & {'system', 'Popen', 'startfile', 'spawn', 'execv', 'run'})

    def test_plan_mode_validates_and_writes_nothing(self):
        before = tree(self.fx.root)
        report = self.fx.prepare(plan_only=True)
        self.assertTrue(report['planned_only'])
        self.assertEqual(tree(self.fx.root), before)
        self.assertFalse((self.fx.out_parent/'new-profile').exists())

    def test_command_line_reports_success_and_refusal(self):
        arguments = ['--out', str(self.fx.out_parent/'cli'), '--trainer', str(self.fx.trainer),
                     '--catalog', str(self.fx.catalog), '--pools', str(self.fx.pools), '--actor', str(self.fx.actor),
                     '--calibration', str(self.fx.calibration), '--output-parent', str(self.fx.campaigns),
                     '--tools-dir', str(self.fx.tools), '--hours', '10', '--slots', '2', '--reserves', '4',
                     '--workers', '32', '--iterations', '1550', '--output-gib', '5.5']
        stdout, stderr = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(stdout), contextlib.redirect_stderr(stderr):
            self.assertEqual(prep.main(arguments+['--plan']), 0)
        self.assertTrue(json.loads(stdout.getvalue())['planned_only'])
        stdout = io.StringIO()
        with contextlib.redirect_stdout(stdout):
            self.assertEqual(prep.main(arguments), 0)
        self.assertEqual(json.loads(stdout.getvalue())['profile'], str(self.fx.out_parent.resolve()/'cli/profile.json'))
        with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(stderr):
            self.assertEqual(prep.main(arguments), 1)
        self.assertIn('profile preparation refused', stderr.getvalue())

    def test_contested_balanced_panel_recipe_requires_matching_calibration(self):
        with self.assertRaisesRegex(prep.Refusal, 'panel_recipe'):
            self.fx.prepare('bad-recipe', options=dict(OPTIONS, panel_recipe='contested_balanced'))
        self.fx.write_calibration(panel_recipe='contested_balanced')
        with self.assertRaisesRegex(prep.Refusal, 'panel_recipe'):
            self.fx.prepare('proc-vs-contested')
        report = self.fx.prepare('contested-ok', options=dict(OPTIONS, panel_recipe='contested_balanced'))
        out = Path(report['profile']).parent
        profile = json.loads((out/'profile.json').read_text())
        self.assertEqual(profile['options']['panel_recipe'], 'contested_balanced')
        self.assertEqual(profile['recipe']['panel_recipe'], 'contested_balanced')
        with roomy_disk():
            self.assertTrue(launcher.profile_report(out/'profile.json', 10)['ready'])

    def test_frozen_board_receipt_json_prepares_profile_without_mutating_build(self):
        old_receipt = json.loads(self.fx.receipt.read_text(encoding='utf-8'))
        self.fx.receipt.unlink()
        receipt_json = self.fx.build/'receipt.json'
        dump(receipt_json, dict(
            status='FROZEN_ACTUAL_COMPILER_ARTIFACT_NO_NATIVE_AUTHORITY',
            source_closure_root=str(self.fx.source_root),
            executables={
                'ach-train': dict(path=str(self.fx.trainer), sha256=digest(self.fx.trainer)),
            },
            sources=old_receipt['sources'],
            compiler_receipt=dict(path=str(self.fx.build/'compiler-receipt.json'), sha256='0'*64),
        ))
        before_build = tree(self.fx.build)
        before_sources = tree(self.fx.source_root)

        report = self.fx.prepare('frozen-board')
        self.assertEqual(tree(self.fx.build), before_build)
        self.assertEqual(tree(self.fx.source_root), before_sources)
        self.assertFalse((self.fx.build/'build-receipt.json').exists())

        out = Path(report['profile']).parent
        with roomy_disk():
            self.assertTrue(launcher.profile_report(out/'profile.json', 10)['ready'])
        normalized = json.loads((out/'inputs/build/build-receipt.json').read_text(encoding='utf-8'))
        self.assertEqual(normalized['format'], 'ach-normalized-frozen-board-receipt-v1')
        self.assertEqual(normalized['copied_from_build_receipt_sha256'], digest(receipt_json))
        self.assertEqual(normalized['build_identity']['algorithm'], 'fnv1a64-path-and-content-v1')
        self.assertTrue(all(Path(r['path']).is_relative_to(out/'frozen-source') for r in normalized['sources']))

        # Relocated frozen-source still refuses unless --source-root is given, then passes cleanly.
        moved = self.fx.root/'relocated-board/frozen-source'
        moved.parent.mkdir()
        self.fx.source_root.rename(moved)
        with self.assertRaisesRegex(prep.Refusal, 'missing.*--source-root'):
            self.fx.prepare('frozen-board-missing-moved')
        relocated = self.fx.prepare('frozen-board-relocated', source_root=moved)
        self.assertEqual(relocated['build']['source_root'], str(moved.resolve()))

        # Wrong trainer SHA is still refused.
        self.fx.trainer.write_bytes(b'tampered trainer')
        with self.assertRaisesRegex(prep.Refusal, 'differs from its build receipt'):
            self.fx.prepare('frozen-board-bad-trainer', source_root=moved)


if __name__ == '__main__':
    unittest.main()
