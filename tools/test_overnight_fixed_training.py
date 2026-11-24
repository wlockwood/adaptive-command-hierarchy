import datetime as dt
import hashlib
import importlib.util
import json
from pathlib import Path
import tempfile
import unittest
import sys
import time
from unittest import mock

HERE = Path(__file__).resolve().parent
if str(HERE) not in sys.path:
    sys.path.insert(0, str(HERE))


def module():
    spec = importlib.util.spec_from_file_location('overnight_fixed_training', Path(__file__).with_name('overnight_fixed_training.py'))
    value = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(value)
    return value


class PureTests(unittest.TestCase):
    def test_episode_accounting(self):
        m = module()
        self.assertEqual(m.accounting(128, 32, 32, 1000), {'startup': 288, 'gate': 448, 'continuation': 159840, 'final': 64, 'total': 160352, 'attempts': 66})

    def test_gate_requires_credit_and_real_update(self):
        m = module()
        initial = {'actor': {'parameters': [0]}, 'actor_optimizer': {'step': 0}}
        updated = {'actor': {'parameters': [1]}, 'actor_optimizer': {'step': 1}, 'completed_iterations': 1}
        row = {'actor_advantage': {'eligible': 2, 'raw_nonzero': 1, 'raw_positive': 1, 'raw_negative': 0}}
        self.assertTrue(m.headroom(initial, updated, row)['passed'])
        row['actor_advantage']['raw_nonzero'] = 0
        self.assertFalse(m.headroom(initial, updated, row)['passed'])
        row['actor_advantage']['raw_nonzero'] = 1
        updated['actor']['parameters'] = [0]
        self.assertFalse(m.headroom(initial, updated, row)['passed'])

    def test_headroom_records_development_delta_and_optional_regression_guard(self):
        m = module()
        initial = {'actor': {'parameters': [0]}, 'actor_optimizer': {'step': 0}, 'best_development_score': 800.8}
        updated = {'actor': {'parameters': [1]}, 'actor_optimizer': {'step': 1}, 'completed_iterations': 1}
        row = {'actor_advantage': {'eligible': 2, 'raw_nonzero': 1}, 'development_score': 609.5}
        ungated = m.headroom(initial, updated, row)
        self.assertTrue(ungated['passed'])
        self.assertAlmostEqual(ungated['development_score_delta'], -191.3)
        gated = m.headroom(initial, updated, row, max_dev_score_drop=31.25)
        self.assertFalse(gated['passed'])
        self.assertFalse(gated['checks']['development_non_regression'])

    def test_ledger_precharges_without_refund(self):
        m = module()
        with tempfile.TemporaryDirectory() as folder:
            ledger = m.Ledger(Path(folder) / 'ledger.jsonl', 2, 5)
            ledger.charge('gate', 4)
            with self.assertRaises(ValueError):
                ledger.charge('resume', 2)
            self.assertEqual(ledger.episodes, 4)
            self.assertEqual(json.loads(ledger.path.read_text().splitlines()[0])['event'], 'charge')

    def test_changed_pin_is_refused(self):
        m = module()
        with tempfile.TemporaryDirectory() as folder:
            file = Path(folder) / 'pin'; file.write_text('one')
            pins = {str(file): m.sha(file)}
            m.verify(pins)
            file.write_text('two')
            with self.assertRaises(ValueError): m.verify(pins)

    def test_final_cases_are_isolated(self):
        m = module()
        self.assertTrue(m.isolated([{'seed': 1, 'sha256': 'a'}], [{'seed': 2, 'sha256': 'b'}]))
        self.assertFalse(m.isolated([{'seed': 1, 'sha256': 'a'}], [{'seed': 1, 'sha256': 'b'}]))

    def test_owned_fake_process_deadline_and_precharge(self):
        m = module()
        class Job:
            def close(self): pass
        class Owned:
            @staticmethod
            def attach_owned_job(process): return Job()
            @staticmethod
            def creation_identity(handle): return 1
        with tempfile.TemporaryDirectory() as folder:
            root=Path(folder);ledger=m.Ledger(root/'ledger.jsonl',1,1)
            result=m.owned_attempt([sys.executable,'-c','import time;time.sleep(10)'],'fake',1,
                                   time.time()+.15,root,ledger,Owned())
            self.assertEqual(result['status'],'deadline')
            events=[json.loads(line)['event'] for line in ledger.path.read_text().splitlines()]
            self.assertEqual(events,['charge','launch_intent','launched','result'])
            self.assertEqual(ledger.episodes,1)

    def test_no_launch_after_expiry(self):
        m=module()
        with tempfile.TemporaryDirectory() as folder:
            root=Path(folder);ledger=m.Ledger(root/'ledger.jsonl',1,1)
            result=m.owned_attempt(['nonexistent'],'late',1,time.time()-1,root,ledger,None)
            self.assertEqual(result['status'],'not_started_deadline')
            self.assertFalse(ledger.path.exists())

    def test_launch_failure_stays_charged(self):
        m=module()
        with tempfile.TemporaryDirectory() as folder:
            root=Path(folder);ledger=m.Ledger(root/'ledger.jsonl',1,1)
            with self.assertRaises(OSError):
                m.owned_attempt([str(root/'missing.exe')],'missing',1,time.time()+2,root,ledger,None)
            self.assertEqual(ledger.episodes,1)
            events=[json.loads(line)['event'] for line in ledger.path.read_text().splitlines()]
            self.assertEqual(events,['charge','launch_intent','controller_error'])

    def test_f32_snapshot_widening_does_not_forge_actor_change(self):
        m=module()
        initial={'actor':{'parameters':[0.12949877977371216]},'actor_optimizer':{'step':0}}
        updated={'actor':{'parameters':[0.12949878]},'actor_optimizer':{'step':1},'completed_iterations':1}
        row={'actor_advantage':{'eligible':2,'raw_nonzero':1}}
        self.assertFalse(m.headroom(initial,updated,row)['passed'])

    def test_only_three_distinct_new_archives_trigger_stagnation(self):
        m=module()
        with tempfile.TemporaryDirectory() as folder:
            root=Path(folder);archive=root/'learning/actor-archive';archive.mkdir(parents=True)
            manifest={'cap_bytes':10**8,'min_free_bytes':0,'stall_seconds':300}
            watcher=m.Watch(root,manifest)
            m.persist(root/'learning/checkpoint.json',{'completed_iterations':30,'actor':{'parameters':[1]}})
            for number in (0,10,20):
                path=archive/f'iteration-{number:06}.json';m.persist(path,{'parameters':[1]})
                m.persist(path.with_suffix('.metadata.json'),{'iteration':number})
            self.assertIsNone(watcher.poll());self.assertEqual(watcher.identical,2)
            self.assertIsNone(watcher.poll());self.assertEqual(watcher.identical,2)
            path=archive/'iteration-000030.json';m.persist(path,{'parameters':[1]})
            m.persist(path.with_suffix('.metadata.json'),{'iteration':30})
            self.assertEqual(watcher.poll(),'three_identical_archived_actors')

    def test_resource_limit_prevents_a_launch_and_charge(self):
        m=module()
        with tempfile.TemporaryDirectory() as folder:
            root=Path(folder);ledger=m.Ledger(root/'ledger.jsonl',1,1)
            watcher=m.ResourceWatch(root,{'cap_bytes':-1,'min_free_bytes':0})
            result=m.owned_attempt(['nonexistent'],'capped',1,time.time()+1,root,ledger,None,watcher)
            self.assertEqual(result['status'],'output_cap');self.assertFalse(ledger.path.exists())


class AtomicPublicationTests(unittest.TestCase):
    @unittest.skipUnless(sys.platform == 'win32', 'real Windows reader-sharing behavior')
    def test_publication_waits_for_a_real_reader_to_finish(self):
        import threading
        m = module()
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / 'progress.json'
            path.write_text('{"old":true}')
            reader = path.open('rb')
            def release():
                time.sleep(0.1)
                reader.close()
            thread = threading.Thread(target=release)
            thread.start()
            try:
                m.persist(path, {'finished_episodes': 9})
            finally:
                thread.join(timeout=2)
                reader.close()
            self.assertEqual(json.loads(path.read_text()), {'finished_episodes': 9})

    def test_transient_windows_locks_retry_same_completed_payload(self):
        m = module()
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / 'progress.json'
            path.write_text('{"old":true}')
            actual_replace = m.os.replace
            calls = []
            def replace(source, destination):
                calls.append(Path(source).read_bytes())
                if len(calls) <= 3:
                    error = PermissionError('temporary reader lock')
                    error.winerror = (5, 32, 33)[len(calls)-1]
                    raise error
                return actual_replace(source, destination)
            with mock.patch.object(m.os, 'replace', side_effect=replace), mock.patch.object(m.time, 'sleep'):
                m.persist(path, {'finished_episodes': 7})
            self.assertEqual(json.loads(path.read_text()), {'finished_episodes': 7})
            self.assertEqual(len(calls), 4)
            self.assertTrue(all(payload == calls[0] for payload in calls))
            self.assertFalse(path.with_name('progress.json.tmp').exists())

    def test_persistent_and_unrelated_errors_preserve_prior_publication(self):
        m = module()
        for code in (5, 87):
            with self.subTest(code=code), tempfile.TemporaryDirectory() as folder:
                path = Path(folder) / 'progress.json'
                path.write_text('{"old":true}')
                error = PermissionError('locked or unrelated')
                error.winerror = code
                clock = iter((0., 11., 12., 13.))
                with mock.patch.object(m.os, 'replace', side_effect=error), \
                     mock.patch.object(m.time, 'monotonic', side_effect=lambda: next(clock)), \
                     mock.patch.object(m.time, 'sleep') as sleep:
                    with self.assertRaises(PermissionError): m.persist(path, {'new': True})
                self.assertEqual(json.loads(path.read_text()), {'old': True})
                self.assertEqual(json.loads(path.with_name('progress.json.tmp').read_text()), {'new': True})
                sleep.assert_not_called()


class FrozenBoardReceiptTests(unittest.TestCase):
    def _make_frozen_board_build(self, root):
        build = root / 'frozen-board-build'
        (build / 'bin').mkdir(parents=True)
        trainer = build / 'bin/ach-train.exe'
        trainer.write_bytes(b'synthetic frozen-board trainer')
        frozen_source = build / 'frozen-source'
        rows = []
        for rel in ('ach/Cargo.toml', 'ach/src/lib.rs', 'minibar/Cargo.toml'):
            path = frozen_source / rel
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text('content of ' + rel, encoding='utf-8')
            rows.append(dict(path=str(path), sha256=hashlib.sha256(path.read_bytes()).hexdigest()))
        receipt_path = build / 'receipt.json'
        receipt_payload = dict(
            status='FROZEN_ACTUAL_COMPILER_ARTIFACT_NO_NATIVE_AUTHORITY',
            source_closure_root=str(frozen_source),
            executables={
                'ach-train': dict(
                    path=str(trainer),
                    sha256=hashlib.sha256(trainer.read_bytes()).hexdigest(),
                )
            },
            sources=rows,
            compiler_receipt=dict(path=str(build / 'compiler-receipt.json'), sha256='0' * 64),
        )
        receipt_path.write_text(json.dumps(receipt_payload), encoding='utf-8')
        return build, trainer, frozen_source, receipt_path

    def _prepare_args(self, root, trainer, out_dir, panel_recipe='procedural'):
        import types
        catalog = root / 'catalog.json'
        pools = root / 'pools.json'
        actor = root / 'actor.json'
        for p in (catalog, pools, actor):
            p.write_text('{}', encoding='utf-8')
        return types.SimpleNamespace(
            out=out_dir,
            trainer=trainer,
            catalog=catalog,
            pools=pools,
            actor=actor,
            workers=4,
            iterations=2,
            seed=100,
            train_cutoff='2030-01-01T01:00:00+00:00',
            final_cutoff='2030-01-01T02:00:00+00:00',
            parallel_initial_reference=True,
            train_cases=2,
            development_cases=1,
            final_cases=1,
            panel_recipe=panel_recipe,
        )

    def _fake_panel_gen(self, m):
        def fake_gen(folder, catalog, pools, *, seed, cases, **kwargs):
            Path(folder).mkdir(parents=True)
            rows = []
            for idx in range(cases):
                case_file = Path(folder) / f'{idx}.json'
                m.persist(case_file, dict(max_ticks=30, seed=seed, index=idx))
                rows.append(dict(file=case_file.name, partition='train', generation_seed=seed + idx))
            return dict(cases=rows)
        return fake_gen

    def test_prepare_normalizes_frozen_board_receipt_without_mutating_build(self):
        m = module()
        import frozen_build_receipt
        import types
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            build, trainer, frozen_source, receipt_path = self._make_frozen_board_build(root)
            build_before = {str(p): m.sha(p) for p in sorted(build.rglob('*')) if p.is_file()}
            self.assertEqual(frozen_build_receipt.locate_receipt(trainer), receipt_path)

            now = dt.datetime(2030, 1, 1, tzinfo=dt.timezone.utc).timestamp()
            out = root / 'campaign'
            args = self._prepare_args(root, trainer, out)
            with mock.patch.object(m, 'load', return_value=types.SimpleNamespace(build=self._fake_panel_gen(m))), \
                 mock.patch.object(m.time, 'time', return_value=now):
                import contextlib, io
                with contextlib.redirect_stdout(io.StringIO()):
                    m.prepare(args)
                manifest = m.check(out)

            build_after = {str(p): m.sha(p) for p in sorted(build.rglob('*')) if p.is_file()}
            self.assertEqual(build_after, build_before)
            self.assertFalse((build / 'build-receipt.json').exists())

            expected_id = frozen_build_receipt.source_identity(frozen_source)
            self.assertEqual(expected_id['algorithm'], 'fnv1a64-path-and-content-v1')
            self.assertEqual(manifest['build_identity'], expected_id)
            normalized = m.read(out / 'frozen/build-receipt.json')
            self.assertEqual(normalized['format'], 'ach-normalized-frozen-board-receipt-v1')
            self.assertEqual(normalized['copied_from_receipt_sha256'], m.sha(receipt_path))
            self.assertEqual(normalized['build_identity'], expected_id)
            self.assertIn(str((frozen_source / 'ach/src/lib.rs').resolve()), manifest['pins'])

    def test_frozen_board_receipt_refuses_trainer_mismatch_or_tampered_source(self):
        m = module()
        import types
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            _build, trainer, frozen_source, _receipt_path = self._make_frozen_board_build(root)
            now = dt.datetime(2030, 1, 1, tzinfo=dt.timezone.utc).timestamp()
            with mock.patch.object(m.time, 'time', return_value=now):
                (frozen_source / 'ach/src/lib.rs').write_text('tampered', encoding='utf-8')
                with mock.patch.object(m, 'load', return_value=types.SimpleNamespace(build=self._fake_panel_gen(m))):
                    with self.assertRaisesRegex(ValueError, 'frozen build source differs'):
                        m.prepare(self._prepare_args(root, trainer, root / 'bad-source'))
                trainer.write_bytes(b'different trainer')
                with self.assertRaisesRegex(ValueError, 'trainer differs'):
                    m.prepare(self._prepare_args(root, trainer, root / 'bad-trainer'))


if __name__ == '__main__': unittest.main()
