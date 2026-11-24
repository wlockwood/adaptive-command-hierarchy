"""Prospective campaign controls. Fake clocks/processes never launch training."""
import contextlib
import datetime as dt
import importlib.util
import io
import json
from pathlib import Path
import sys
import tempfile
import types
import unittest
from unittest import mock


def module():
    path = Path(__file__).with_name('overnight_fixed_training.py')
    spec = importlib.util.spec_from_file_location('campaign_under_test', path)
    value = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(value)
    return value


def options(**changes):
    values = dict(train_cutoff='2030-01-02T06:00:00-08:00',
                  final_cutoff='2030-01-02T07:00:00-08:00', workers=48,
                  iterations=37, seed=2000, parallel_initial_reference=True)
    values.update(changes)
    return types.SimpleNamespace(**values)


class CampaignControls(unittest.TestCase):
    def test_paired_final_report_keeps_catastrophic_regression_and_no_promotion(self):
        m=module();rows=[]
        for i,(before,after) in enumerate(((1000,1001),(1000,1001),(1000,0))):
            rows += [dict(key=f'final-initial-{i:02d}',score=before,success=True),
                     dict(key=f'final-winner-{i:02d}',score=after,success=after>0)]
        report=m.final_comparison(rows[::-1],3)
        self.assertLess(report['paired_mean_delta'],0)
        self.assertEqual((report['gains'],report['losses'],report['success_to_failure']),(2,1,1))
        self.assertFalse(report['promotion'])
        for bad in (rows[:-1],rows+[rows[0]],rows[:-1]+[dict(key='final-winner-02',score=float('nan'),success=True)]):
            with self.assertRaises(ValueError):m.final_comparison(bad,3)

    def test_explicit_settings_reject_bad_bounds_before_any_output(self):
        m = module()
        now = dt.datetime(2030, 1, 1, tzinfo=dt.timezone.utc).timestamp()
        for changes in ({'train_cutoff': '2030-01-02T06:00:00'},
                        {'final_cutoff': '2030-01-02'}, {'workers': 0},
                        {'workers': 257}, {'iterations': 0}, {'iterations': 10001},
                        {'seed': -1}, {'seed': 2**64 - 1},
                        {'train_cutoff': '2029-12-31T06:00:00+00:00'},
                        {'final_cutoff': '2030-01-02T05:00:00-08:00'}):
            with self.subTest(changes=changes), self.assertRaises(ValueError):
                m.preparation_settings(options(**changes), now=now)

    def test_requested_settings_drive_config_contract_and_accounting(self):
        self._prepare_and_check({}, (128, 32, 32))

    def test_larger_independent_panels_bind_real_config_and_full_final_budget(self):
        self._prepare_and_check(dict(train_cases=512, development_cases=128, final_cases=128), (512, 128, 128))

    def test_invalid_panel_counts_are_refused_before_output(self):
        m=module();now=dt.datetime(2030, 1, 1, tzinfo=dt.timezone.utc).timestamp()
        for key in ('train_cases','development_cases','final_cases'):
            for value in (0, -1, True, 1.5, 2049):
                with self.subTest(key=key,value=value),self.assertRaises(ValueError):
                    m.preparation_settings(options(**{key:value}),now=now)

    def _prepare_and_check(self, changes, counts):
        m = module()
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder); build = root/'build'; (build/'bin').mkdir(parents=True)
            source = root/'frozen-source/source.txt'; source.parent.mkdir(); source.write_text('frozen')
            trainer = build/'bin/ach-train.exe'; trainer.write_bytes(b'not executable')
            inputs = {}
            for name in ('catalog', 'pools', 'actor'):
                path = root/(name+'.json'); path.write_text('{}'); inputs[name] = path
            m.persist(build/'build-receipt.json', dict(
                artifacts={'ach-train.exe': {'sha256': m.sha(trainer)}},
                sources=[{'path': str(source), 'sha256': m.sha(source)}], build_identity='test-frozen'))

            def generate(folder, catalog, pools, *, seed, cases, **kwargs):
                folder.mkdir(parents=True)
                rows = []
                for index in range(cases):
                    path = folder/f'{index}.json'; m.persist(path, {'max_ticks': 30, 'seed': seed, 'index': index})
                    rows.append(dict(file=path.name, partition='train', generation_seed=seed+index))
                return {'cases': rows}

            args = options(out=root/'new', trainer=trainer, **inputs, **changes)
            with mock.patch.object(m, 'load', return_value=types.SimpleNamespace(build=generate)), \
                 mock.patch.object(m.subprocess, 'Popen', side_effect=AssertionError('prepare launched a child')), \
                 mock.patch.object(m.time, 'time', return_value=dt.datetime(2030, 1, 1, tzinfo=dt.timezone.utc).timestamp()), \
                 contextlib.redirect_stdout(io.StringIO()):
                m.prepare(args)
                manifest = m.check(args.out)
                config = m.read(manifest['config'])
                self.assertEqual((config['workers'], config['iterations'], config['seed']), (48, 37, 2000))
                self.assertIs(config['parallel_initial_reference'], True)
                self.assertEqual(tuple(len(manifest['panels'][key]) for key in ('train','development','final')),counts)
                self.assertEqual((len(config['train']),len(config['development'])),counts[:2])
                self.assertEqual(manifest['accounting'], m.accounting(*counts, 37))
                self.assertEqual(manifest['train_cutoff'], args.train_cutoff)
                self.assertEqual(manifest['final_cutoff'], args.final_cutoff)
                contract = root/'contract.json'
                m.persist(contract, dict(format='ach-1225-root-contract-v1', root_reviewed=True,
                    manifest_sha256=m.sha(args.out/'manifest.json'),
                    max_attempts=manifest['accounting']['attempts'], max_episodes=manifest['accounting']['total'],
                    **{key: manifest[key] for key in ('train_cutoff', 'final_cutoff', 'cap_bytes', 'min_free_bytes', 'stall_seconds')}))
                m.check(args.out, contract, m.sha(contract))
                bad = m.read(contract); bad['max_episodes'] += 1; m.persist(contract, bad)
                with self.assertRaisesRegex(ValueError, 'max_episodes'):
                    m.check(args.out, contract, m.sha(contract))

    def test_missing_cutoffs_are_a_cli_error_before_prepare(self):
        m = module()
        argv = ['overnight', 'prepare', '--out', 'new', '--trainer', 'x', '--catalog', 'x', '--pools', 'x', '--actor', 'x']
        with mock.patch.object(sys, 'argv', argv), mock.patch.object(m, 'prepare') as prepare, \
             contextlib.redirect_stderr(io.StringIO()), self.assertRaises(SystemExit):
            m.main()
        prepare.assert_not_called()

    def test_suspend_does_not_spend_stall_allowance_but_awake_stall_does(self):
        m = module()
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder); clock = {'awake': 0., 'wall': 1000.}
            watcher = m.Watch(root, {'cap_bytes': 10**8, 'min_free_bytes': 0, 'stall_seconds': 300},
                              clock=lambda: clock['awake'], wall=lambda: clock['wall'])
            self.assertIsNone(watcher.poll())
            clock.update(awake=14., wall=1725.)
            self.assertIsNone(watcher.poll())
            clock.update(awake=301., wall=2012.)
            self.assertEqual(watcher.poll(), 'no_native_or_commit_progress')
            self.assertAlmostEqual(watcher.paused_seconds, 711.)

    def test_power_hold_requests_only_system_and_releases_on_error(self):
        m = module(); flags = []
        with self.assertRaisesRegex(RuntimeError, 'body'):
            with m.KeepAwake(api=lambda flag: flags.append(flag) or 1):
                raise RuntimeError('body')
        self.assertEqual(flags, [0x80000001, 0x80000000])

    def test_failed_power_request_never_enters_work(self):
        m = module(); entered = []
        with self.assertRaises(OSError):
            with m.KeepAwake(api=lambda flags: 0):
                entered.append(True)
        self.assertEqual(entered, [])

    def test_deadline_crossed_during_prelaunch_watch_never_charges_or_launches(self):
        m=module();wall={'now':99.}
        class SlowWatch:
            def poll(self):wall['now']=101.;return None
        fake=types.SimpleNamespace(pid=4242,poll=lambda:0,wait=lambda timeout=None:0)
        with tempfile.TemporaryDirectory() as folder:
            root=Path(folder);ledger=m.Ledger(root/'ledger.jsonl',1,1)
            with mock.patch.object(m.time,'time',side_effect=lambda:wall['now']), \
                 mock.patch.object(m.subprocess,'Popen',return_value=fake) as launch:
                result=m.owned_attempt(['FAKE_NOT_EXECUTED'],'post-watch',1,100.,root,ledger,None,SlowWatch())
            self.assertEqual(result['status'],'not_started_deadline')
            launch.assert_not_called()
            self.assertEqual((ledger.attempts,ledger.episodes),(0,0))
            self.assertFalse(ledger.path.exists())

    def test_deadline_crossed_during_precharge_keeps_charge_and_durable_nonlaunch(self):
        m=module();wall={'now':99.}
        fake=types.SimpleNamespace(pid=4242,poll=lambda:0,wait=lambda timeout=None:0)
        with tempfile.TemporaryDirectory() as folder:
            root=Path(folder);ledger=m.Ledger(root/'ledger.jsonl',1,1)
            append=ledger.append
            def slow_log(event,**fields):
                append(event,**fields)
                if event=='launch_intent':wall['now']=101.
            with mock.patch.object(m.time,'time',side_effect=lambda:wall['now']), \
                 mock.patch.object(ledger,'append',side_effect=slow_log), \
                 mock.patch.object(m.subprocess,'Popen',return_value=fake) as launch:
                result=m.owned_attempt(['FAKE_NOT_EXECUTED'],'post-charge',1,100.,root,ledger,None)
            self.assertEqual(result['status'],'not_started_deadline')
            launch.assert_not_called()
            self.assertEqual((ledger.attempts,ledger.episodes),(1,1))
            self.assertEqual(m.read(root/'attempts/post-charge/result.json'),result)
            events=[json.loads(line)['event'] for line in ledger.path.read_text().splitlines()]
            self.assertEqual(events,['charge','launch_intent','result'])

    def test_health_reviews_are_durable_on_cadence_and_after_resume(self):
        m = module()
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder); clock = {'awake': 0., 'wall': 1000.}
            watcher = m.Watch(root, {'cap_bytes': 10**8, 'min_free_bytes': 0, 'stall_seconds': 10000},
                              clock=lambda: clock['awake'], wall=lambda: clock['wall'])
            watcher.poll()
            clock.update(awake=1799., wall=2799.); watcher.poll()
            clock.update(awake=1800., wall=2800.); watcher.poll()
            clock.update(awake=1801., wall=5501.); watcher.poll()
            clock.update(awake=1802., wall=5502.); watcher.poll()
            rows = [json.loads(line) for line in (root/'health-reviews.jsonl').read_text().splitlines()]
            self.assertEqual([r['reason'] for r in rows], ['initial', 'periodic', 'resume'])
            self.assertAlmostEqual(rows[-1]['paused_seconds'], 2700.)

    @unittest.skipUnless(sys.platform == 'win32', 'Windows awake clock binding')
    def test_real_awake_clock_is_monotone_without_changing_power_state(self):
        m = module(); clock = m.make_awake_clock()
        self.assertGreaterEqual(clock(), 0.)
        self.assertGreaterEqual(clock(), clock()-1.)


if __name__ == '__main__':
    unittest.main()
