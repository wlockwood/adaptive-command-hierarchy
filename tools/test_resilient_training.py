import datetime as dt
import tempfile
from pathlib import Path
import types
import unittest
import contextlib
import io
from unittest import mock

import overnight_fixed_training as fixed

import resilient_training as resilient


class PreparationTests(unittest.TestCase):
    def test_profile_check_is_read_only_and_uses_fresh_duration(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            pinned = root/'trainer'
            pinned.write_text('pinned')
            profile = dict(pins={str(pinned): fixed.sha(pinned)},
                inputs={name: str(pinned) for name in ('trainer', 'catalog', 'pools', 'actor', 'calibration')},
                options=dict(workers=32, slots=2, reserves=4, iterations=1600, output_gib=6),
                recipe=dict(trainer_sha256=fixed.sha(pinned), train=128, development=32, workers=16),
                calibration=dict(trainer_sha256=fixed.sha(pinned), train=128, development=32, workers=16,
                    seconds_per_update=72., startup_seconds=580., bytes_per_update=228022.,
                    fixed_bytes_per_lane=67108864, final_case_seconds=10., max_no_progress_seconds=71.))
            fixed.persist(root/'profile.json', profile)
            before = {str(p): fixed.sha(p) for p in root.rglob('*') if p.is_file()}
            report = resilient.profile_report(root/'profile.json', 72, now=1000.)
            self.assertTrue(report['ready'])
            self.assertEqual(report['controls']['final_deadline'], 1000.+72*3600)
            self.assertEqual(before, {str(p): fixed.sha(p) for p in root.rglob('*') if p.is_file()})
            for changes in ({'workers': 16}, {'train_cases': 64}, {'development_cases': 16}):
                changed = dict(profile, options=profile['options'] | changes)
                fixed.persist(root/'changed.json', changed)
                self.assertFalse(resilient.profile_report(root/'changed.json', 72, now=1000.)['ready'])
            changed = dict(profile, calibration=profile['calibration'] | {'trainer_sha256': 'wrong'})
            fixed.persist(root/'changed.json', changed)
            self.assertFalse(resilient.profile_report(root/'changed.json', 72, now=1000.)['ready'])

    def test_prepare_and_check_launch_nothing_and_check_writes_nothing(self):
        with tempfile.TemporaryDirectory() as folder:
            base = Path(folder)
            build = base/'build'
            (build/'bin').mkdir(parents=True)
            trainer = build/'bin/ach-train.exe'
            trainer.write_bytes(b'not executable')
            source = base/'frozen-source/source.rs'
            source.parent.mkdir()
            source.write_text('source')
            fixed.persist(build/'build-receipt.json', dict(build_identity={},
                artifacts={'ach-train.exe': {'sha256': fixed.sha(trainer)}},
                sources=[dict(path=str(source), sha256=fixed.sha(source))]))
            inputs = []
            for name in ('catalog', 'pools', 'actor'):
                path = base/(name+'.json')
                fixed.persist(path, {})
                inputs += ['--'+name, str(path)]
            args = resilient.parser().parse_args(['prepare', '--out', str(base/'run'),
                '--trainer', str(trainer), *inputs, '--seed', '1', '--hours', '.1',
                '--final-minutes', '1', '--verification', '--slots', '1', '--reserves', '1',
                '--workers', '2', '--iterations', '3', '--train-cases', '2',
                '--development-cases', '1', '--final-cases', '1', '--recoveries', '3'])
            def generate(folder, catalog, pools, seed, cases, **kwargs):
                folder.mkdir(parents=True)
                rows = []
                for i in range(cases):
                    path = folder/f'{i}.json'
                    fixed.persist(path, dict(max_ticks=30, seed=seed, index=i))
                    rows.append(dict(file=path.name, partition='train', generation_seed=seed+i))
                return {'cases': rows}
            with mock.patch.object(fixed, 'load', return_value=types.SimpleNamespace(build=generate)), \
                    mock.patch('subprocess.Popen', side_effect=AssertionError('unexpected launch')), \
                    contextlib.redirect_stdout(io.StringIO()):
                resilient.prepare(args)
                before = {str(p): fixed.sha(p) for p in args.out.rglob('*') if p.is_file()}
                result = resilient.check(args.out)
                self.assertFalse(result['readiness_problems'])
                self.assertEqual(before, {str(p): fixed.sha(p) for p in args.out.rglob('*') if p.is_file()})
                (args.out/'frozen/scripts/resilient_training.py').write_text('changed')
                with self.assertRaises(ValueError):
                    resilient.check(args.out)

    def test_recovery_budget_includes_repeat_startup_and_reserved_final(self):
        limits = resilient.budgets(train=4, development=2, final=3, iterations=9,
                                   chunk=2, lanes=3, recoveries=2, final_retries=1)
        self.assertEqual(limits['training_attempts'], 3*(1+4+2))
        self.assertEqual(limits['training_episodes'], 3*(10+9*6+2*16))
        self.assertEqual(limits['attempts']-limits['training_attempts'], 36)
        self.assertEqual(limits['episodes']-limits['training_episodes'], 36)

    def test_hours_reserve_evaluation_and_reject_bad_settings(self):
        args = resilient.parser().parse_args(['prepare', '--out', 'new', '--trainer', 'x',
            '--catalog', 'x', '--pools', 'x', '--actor', 'x', '--seed', '1', '--hours', '72'])
        settings = resilient.settings(args, now=1000)
        self.assertEqual(settings['final_deadline']-1000, 72*3600)
        self.assertEqual(settings['final_deadline']-settings['train_deadline'], 3600)
        self.assertEqual(settings['slots']+settings['reserves'], 6)
        for key, value in [('hours', float('nan')), ('workers', 1), ('recoveries', -1),
                           ('chunk', 0), ('final_minutes', 5000), ('seed', 2**64-2)]:
            with self.subTest(key=key), self.assertRaises(ValueError):
                resilient.settings(types.SimpleNamespace(**(vars(args) | {key: value})), now=1000)

    def test_calibration_must_match_recipe_and_supply_enough_work_and_storage(self):
        recipe = {'trainer_sha256': 'abc', 'train': 128, 'development': 32, 'workers': 4}
        measurement = recipe | {'seconds_per_update': 60., 'bytes_per_update': 2000,
                                'startup_seconds': 120., 'final_case_seconds': 10., 'max_no_progress_seconds': 10.}
        self.assertEqual(resilient.capacity_problems(recipe, measurement, iterations=10000,
            lanes=6, slots=2, duration=72*3600, cap=10**10, final_cases=32, final_seconds=3600), [])
        self.assertTrue(resilient.capacity_problems(recipe, measurement | {'trainer_sha256': 'wrong'},
            iterations=10000, lanes=6, slots=2, duration=72*3600, cap=10**10, final_cases=32, final_seconds=3600))
        for changes in ({'iterations': 1}, {'cap': 1}, {'final_seconds': 1}):
            values = dict(iterations=10000, lanes=6, slots=2, duration=72*3600,
                          cap=10**10, final_cases=32, final_seconds=3600) | changes
            self.assertTrue(resilient.capacity_problems(recipe, measurement, **values))

    def test_calibration_rejects_healthy_work_that_cannot_fit_attempt_bounds(self):
        recipe = {'trainer_sha256': 'abc', 'train': 128, 'development': 32, 'workers': 4}
        measurement = recipe | dict(seconds_per_update=1900., bytes_per_update=2000,
            startup_seconds=2000., final_case_seconds=1., max_no_progress_seconds=400.)
        problems = resilient.capacity_problems(recipe, measurement, iterations=10000,
            lanes=6, slots=2, duration=72*3600, cap=10**10, final_cases=32,
            final_seconds=3600, attempt_seconds=1800, stall_seconds=300, chunk=2)
        self.assertTrue(any('attempt' in problem for problem in problems))
        self.assertTrue(any('stall' in problem for problem in problems))

    def test_final_time_reserve_uses_configured_retries(self):
        recipe = {'trainer_sha256': 'abc', 'train': 128, 'development': 32, 'workers': 4}
        measurement = recipe | dict(seconds_per_update=60., bytes_per_update=2000,
            startup_seconds=120., final_case_seconds=10., max_no_progress_seconds=10.)
        options = dict(iterations=10000, lanes=6, slots=2, duration=72*3600,
                       cap=10**10, final_cases=32, final_seconds=3600)
        self.assertEqual(resilient.capacity_problems(recipe, measurement, **options, final_retries=1), [])
        self.assertTrue(resilient.capacity_problems(recipe, measurement, **options, final_retries=3))

    def test_final_job_must_fit_no_telemetry_allowance_and_gap_measurement_is_required(self):
        recipe = {'trainer_sha256': 'abc', 'train': 128, 'development': 32, 'workers': 4}
        measurement = recipe | dict(seconds_per_update=60., bytes_per_update=2000,
            startup_seconds=120., final_case_seconds=600., max_no_progress_seconds=10.)
        options = dict(iterations=10000, lanes=6, slots=2, duration=72*3600,
                       cap=10**10, final_cases=1, final_seconds=7200)
        self.assertTrue(any('final job' in row for row in resilient.capacity_problems(recipe, measurement, **options)))
        measurement['final_case_seconds'] = 10.
        for bad in (None, -1, float('nan'), float('inf'), '10'):
            changed = measurement | {'max_no_progress_seconds': bad}
            self.assertTrue(resilient.capacity_problems(recipe, changed, **options))
        del measurement['max_no_progress_seconds']
        self.assertTrue(resilient.capacity_problems(recipe, measurement, **options))

    def test_contested_balanced_panel_recipe_prepare_check_and_calibration_guard(self):
        units, factions = {}, {}
        for faction, prefix in (('armada', 'arm'), ('cortex', 'cor'), ('legion', 'leg')):
            combat = []
            for role, metal, energy in (('light', 50, 300), ('medium', 200, 600), ('heavy', 800, 1200),
                                        ('scout', 30, 60), ('radar', 60, 600), ('asset', 500, 900)):
                name = prefix + role
                mobile = role not in ('radar', 'asset')
                units[name] = {
                    'metal_cost': metal, 'energy_cost': energy, 'is_mobile': mobile,
                    'health': metal * 3, 'movement_class': 'BOT' if mobile else None,
                    'radar_radius': 3500 if role == 'radar' else 0,
                    'simulation': {
                        'radius': 18 if mobile else 40, 'max_speed': 60 if mobile else 0,
                        'weapons': [{'range': 300, 'damage': 20, 'reload': 1}] if mobile else [],
                    },
                }
                if role in ('light', 'medium', 'heavy'):
                    combat.append(name)
            factions[faction] = {
                'combat': combat, 'scouts': [prefix + 'scout'], 'radar': prefix + 'radar',
                'asset': prefix + 'asset', 'product': prefix + 'light',
            }
        with tempfile.TemporaryDirectory() as folder:
            base = Path(folder)
            build = base/'build'
            (build/'bin').mkdir(parents=True)
            trainer = build/'bin/ach-train.exe'
            trainer.write_bytes(b'not executable')
            source = base/'frozen-source/source.rs'
            source.parent.mkdir()
            source.write_text('source')
            fixed.persist(build/'build-receipt.json', dict(build_identity={},
                artifacts={'ach-train.exe': {'sha256': fixed.sha(trainer)}},
                sources=[dict(path=str(source), sha256=fixed.sha(source))]))
            catalog, pools, actor = base/'catalog.json', base/'pools.json', base/'actor.json'
            fixed.persist(catalog, {'unit_catalog': units})
            fixed.persist(pools, {'schema_version': 1, 'factions': factions})
            fixed.persist(actor, {})
            args = resilient.parser().parse_args([
                'prepare', '--out', str(base/'run'), '--trainer', str(trainer),
                '--catalog', str(catalog), '--pools', str(pools), '--actor', str(actor),
                '--seed', '1', '--hours', '.1', '--final-minutes', '1', '--verification',
                '--slots', '1', '--reserves', '1', '--workers', '2', '--iterations', '3',
                '--train-cases', '4', '--development-cases', '4', '--final-cases', '4',
                '--panel-recipe', 'contested_balanced',
            ])
            with mock.patch('subprocess.Popen', side_effect=AssertionError('unexpected launch')), \
                    contextlib.redirect_stdout(io.StringIO()):
                resilient.prepare(args)
                checked = resilient.check(args.out)
            self.assertFalse(checked['readiness_problems'])
            lane = fixed.read(base/'run/lanes/lane-00/manifest.json')
            self.assertEqual(lane['panel_recipe'], 'contested_balanced')
            recipe = resilient.recipe_for(lane)
            self.assertEqual(recipe['panel_recipe'], 'contested_balanced')
            for split in ('train', 'development', 'final'):
                panel_manifest = fixed.read(base/'run/lanes/lane-00/frozen/panels'/split/'manifest.json')
                self.assertEqual(panel_manifest['panel_recipe'], 'contested_balanced')
                self.assertEqual({(c['mission'], c['terrain']) for c in panel_manifest['cases']},
                                 {('defend', 'flat'), ('defend', 'ridge'), ('raid', 'flat'), ('raid', 'ridge')})

            base_measurement = dict(trainer_sha256=recipe['trainer_sha256'], train=4, development=4, workers=2,
                                    seconds_per_update=10., bytes_per_update=2000, startup_seconds=10.,
                                    final_case_seconds=2., max_no_progress_seconds=5.)
            cap_kw = dict(iterations=10, lanes=2, slots=1, duration=100, cap=10**9, final_cases=4, final_seconds=300)
            self.assertTrue(resilient.capacity_problems(recipe, base_measurement, **cap_kw))
            self.assertEqual(resilient.capacity_problems(recipe, base_measurement | {'panel_recipe': 'contested_balanced'}, **cap_kw), [])
            proc_recipe = {k: v for k, v in recipe.items() if k != 'panel_recipe'}
            self.assertTrue(resilient.capacity_problems(proc_recipe, base_measurement | {'panel_recipe': 'contested_balanced'}, **cap_kw))


if __name__ == '__main__':
    unittest.main()
