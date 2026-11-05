import importlib.util
import json
from pathlib import Path
import tempfile
import unittest
import sys
import time
from unittest import mock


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


if __name__ == '__main__': unittest.main()
