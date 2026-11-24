"""Source tests for the ACH-1278 resource-claim registry.

Only temporary folders and disposable fake Python worker processes are used. No native work,
campaign, run folder or real PID is touched. These are source tests, not training health.
"""
import ast
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile
import threading
import time
import unittest
from unittest import mock

import training_resource_claims as claims
from training_resource_claims import (Attestation, ClaimOwnershipError, ClaimRefused, ClaimRequest,
                                      ClaimService, OperatorOverride, OutputReservation, Policy,
                                      SharedFile)

HERE = Path(__file__).resolve().parent

CHILD = r'''
import json, sys, time
from pathlib import Path
sys.path.insert(0, sys.argv[1])
import training_resource_claims as c
root, profile, workers, go, result, done = sys.argv[2:8]
service = c.ClaimService(root, c.Policy(4, 0), free_bytes=lambda v, p: 10**12)
while not Path(go).exists():
    time.sleep(.01)
decision = service.admit(c.ClaimRequest(profile, profile+'-campaign', int(workers),
    outputs=(c.OutputReservation(Path(root)/'out'/profile, 1024),)))
Path(result).write_text(json.dumps(dict(admitted=decision.admitted, reasons=list(decision.reasons))))
deadline = time.time()+60
while not Path(done).exists() and time.time() < deadline:
    time.sleep(.01)
if decision.admitted:
    service.release(decision.claim)
'''

FREE = {}


def fake_service(root, ceiling=8, floor=0, free=None, **kwargs):
    """Volumes are the first path component under 'volA'/'volB' names; free space is a mutable dict."""
    FREE.clear()
    FREE.update(free or {'A': 10**9, 'B': 10**9})
    volume = lambda path: 'B' if 'volB' in str(path) else 'A'
    return ClaimService(root, Policy(ceiling, floor), volume_of=volume,
                        free_bytes=lambda v, p: FREE[v], **kwargs)


def request(base, profile, workers, size=0, volume='volA', shared=()):
    return ClaimRequest(profile, profile+'-campaign', workers,
                        outputs=(OutputReservation(Path(base)/volume/profile, size),), shared=tuple(shared))


class Temp(unittest.TestCase):
    def setUp(self):
        self._tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self._tmp.cleanup)
        self.base = Path(self._tmp.name)
        self.root = self.base/'registry'
        self.workers = []

    def fake_worker(self):
        process = subprocess.Popen([sys.executable, '-B', '-c', 'import time; time.sleep(120)'],
                                   stdin=subprocess.DEVNULL)
        self.workers.append(process)
        self.addCleanup(lambda: (process.kill(), process.wait()))
        return process

    def claim_files(self):
        return sorted(p.name for p in (self.root/'claims').glob('*.json'))


class ConcurrencyTests(Temp):
    def test_two_real_processes_cannot_overbook_workers(self):
        go, done = self.base/'go', self.base/'done'
        children = []
        for name in ('alpha', 'beta'):
            result = self.base/(name+'.json')
            children.append((result, subprocess.Popen(
                [sys.executable, '-B', '-c', CHILD, str(HERE), str(self.root), name, '3', str(go),
                 str(result), str(done)], stdin=subprocess.DEVNULL)))
        self.addCleanup(lambda: [(p.kill(), p.wait()) for _, p in children])
        time.sleep(1.0)  # let both import before the barrier opens
        go.write_text('go')
        deadline = time.time()+60
        while not all(r.exists() for r, _ in children) and time.time() < deadline:
            time.sleep(.05)
        results = [json.loads(r.read_text()) for r, _ in children]
        self.assertEqual(sorted(r['admitted'] for r in results), [False, True], results)
        refused = next(r for r in results if not r['admitted'])
        self.assertIn('worker capacity exceeded', refused['reasons'][0])
        service = ClaimService(self.root, Policy(4, 0))
        view = service.inspect()
        self.assertEqual(view['workers_claimed'], 3)
        self.assertEqual([c['owner_state'] for c in view['claims']], ['live'])
        done.write_text('done')
        for _, process in children:
            self.assertEqual(process.wait(timeout=60), 0)
        self.assertEqual(self.claim_files(), [])
        self.assertEqual(len(list((self.root/'receipts').glob('*.json'))), 1)

    def test_threads_cannot_overbook_declared_capacity(self):
        outcomes = []
        barrier = threading.Barrier(8)

        def attempt(index):
            service = ClaimService(self.root, Policy(5, 0), volume_of=lambda path: 'A',
                                   free_bytes=lambda volume, path: 10**9)
            barrier.wait()
            outcomes.append(service.admit(request(self.base, 'p%d' % index, 1)).admitted)
        threads = [threading.Thread(target=attempt, args=(i,)) for i in range(8)]
        for thread in threads:
            thread.start()
        for thread in threads:
            thread.join(60)
        self.assertEqual(sum(outcomes), 5, outcomes)
        self.assertEqual(len(self.claim_files()), 5)

    def test_busy_lock_refuses_without_changing_registry(self):
        service = fake_service(self.root, lock_timeout=.2)
        (self.root).mkdir(parents=True)
        with claims.OutputLock(self.root/'registry.lock'):
            decision = service.admit(request(self.base, 'p', 1))
        self.assertFalse(decision.admitted)
        self.assertIn('busy', decision.reasons[0])
        self.assertEqual(self.claim_files(), [])


class DiskTests(Temp):
    def test_two_claimants_cannot_overbook_free_disk_and_floor(self):
        service = fake_service(self.root, floor=10, free={'A': 100, 'B': 100})
        first = service.admit(request(self.base, 'p1', 1, 50))
        self.assertTrue(first.admitted)
        second = service.admit(request(self.base, 'p2', 1, 50))
        self.assertFalse(second.admitted)
        self.assertIn('insufficient free disk', second.reasons[0])
        self.assertTrue(service.admit(request(self.base, 'p2', 1, 40)).admitted)
        self.assertFalse(service.admit(request(self.base, 'p3', 1, 1)).admitted)

    def test_real_free_space_is_measured_by_default(self):
        free = claims.measured_free_bytes('x', self.base)
        if free+1 > claims.MAX_RESERVATION_BYTES:
            self.skipTest('volume has more free space than the largest reservation')
        service = ClaimService(self.root, Policy(2, 0))
        decision = service.admit(request(self.base, 'p', 1, free+1))
        self.assertFalse(decision.admitted)
        self.assertIn('insufficient free disk', decision.reasons[0])
        self.assertEqual(self.claim_files(), [])

    def test_shared_frozen_files_are_counted_once(self):
        service = fake_service(self.root, free={'A': 85, 'B': 85})
        shared = (SharedFile('sha256:frozen', self.base/'volA'/'frozen', 30),)
        self.assertTrue(service.admit(request(self.base, 'p1', 1, 20, shared=shared)).admitted)
        second = service.admit(request(self.base, 'p2', 1, 20, shared=shared))
        self.assertTrue(second.admitted, second.reasons)  # 20+20+30 = 70 fits; summing twice would be 100
        self.assertEqual(second.accounting['volumes']['A']['shared_after'], 30)
        self.assertFalse(service.admit(request(self.base, 'p3', 1, 20, shared=shared)).admitted)
        service.release(second.claim)
        with self.assertRaises(ValueError):  # the same key may not be declared with two sizes
            service.admit(request(self.base, 'p4', 1, 0, shared=shared+(SharedFile('sha256:frozen', 'x', 31),)))
        conflict = service.admit(request(self.base, 'p4', 1, 0, shared=(SharedFile('sha256:frozen', self.base/'volA'/'f', 31),)))
        self.assertFalse(conflict.admitted)
        self.assertIn('conflicts', conflict.reasons[0])

    def test_separate_volumes_are_independent(self):
        service = fake_service(self.root, free={'A': 100, 'B': 100})
        self.assertTrue(service.admit(request(self.base, 'p1', 1, 80, 'volA')).admitted)
        self.assertTrue(service.admit(request(self.base, 'p2', 1, 80, 'volB')).admitted)
        self.assertFalse(service.admit(request(self.base, 'p3', 1, 80, 'volA')).admitted)
        both = ClaimRequest('p4', 'c', 1, outputs=(OutputReservation(self.base/'volA'/'x', 10),
                                                  OutputReservation(self.base/'volB'/'x', 30)))
        self.assertFalse(service.admit(both).admitted)  # B has only 20 left even though A has 20 left
        both = ClaimRequest('p4', 'c', 1, outputs=(OutputReservation(self.base/'volA'/'x', 10),
                                                  OutputReservation(self.base/'volB'/'x', 10)))
        decision = service.admit(both)
        self.assertTrue(decision.admitted)
        self.assertEqual(set(decision.accounting['volumes']), {'A', 'B'})

    def test_volume_identity_is_real_and_unknown_volume_fails_safely(self):
        self.assertEqual(claims.volume_identity(self.base/'a'/'not'/'yet'), claims.volume_identity(self.base))
        self.assertTrue(claims.volume_identity(self.base).startswith('dev-'))

        def unknown(_path):
            raise ValueError('volume identity unavailable')
        service = ClaimService(self.root, Policy(2, 0), volume_of=unknown)
        decision = service.admit(request(self.base, 'p', 1, 1))
        self.assertFalse(decision.admitted)
        self.assertIn('cannot identify volume', decision.reasons[0])

    def test_update_remaining_only_lowers_and_frees_capacity(self):
        service = fake_service(self.root, free={'A': 100, 'B': 100})
        decision = service.admit(request(self.base, 'p1', 1, 80))
        self.assertFalse(service.admit(request(self.base, 'p2', 1, 40)).admitted)
        service.update_remaining(decision.claim, {self.base/'volA'/'p1': 30})
        with self.assertRaises(ValueError):
            service.update_remaining(decision.claim, {self.base/'volA'/'p1': 31})
        self.assertTrue(service.admit(request(self.base, 'p2', 1, 40)).admitted)


class OwnershipTests(Temp):
    def test_multiple_profiles_and_duplicate_profile(self):
        service = fake_service(self.root, ceiling=8)
        for profile, workers in (('p1', 2), ('p2', 3), ('p3', 3)):
            self.assertTrue(service.admit(request(self.base, profile, workers)).admitted)
        self.assertFalse(service.admit(request(self.base, 'p4', 1)).admitted)
        duplicate = service.admit(request(self.base, 'p1', 1))
        self.assertFalse(duplicate.admitted)
        self.assertTrue(any('already holds' in r for r in duplicate.reasons))
        self.assertEqual(service.inspect()['workers_claimed'], 8)

    def test_clean_release_writes_receipt_and_frees_capacity(self):
        service = fake_service(self.root, ceiling=4)
        decision = service.admit(request(self.base, 'p1', 4, 10))
        self.assertFalse(service.admit(request(self.base, 'p2', 1)).admitted)
        with self.assertRaises(ClaimOwnershipError):
            service.release(claims.Claim(decision.claim.claim_id, 'wrong-secret', {}))
        receipt = service.release(decision.claim)
        self.assertEqual((receipt['method'], receipt['workers'], receipt['profile']), ('owner', 4, 'p1'))
        self.assertEqual(receipt['outputs'][0]['remaining_bytes'], 10)
        self.assertEqual(self.claim_files(), [])
        self.assertEqual(service.release(decision.claim), receipt)  # idempotent for the owner
        self.assertTrue(service.admit(request(self.base, 'p2', 4)).admitted)
        self.assertFalse((self.base/'volA').exists())  # admission never creates campaign folders

    def test_hold_releases_on_error_and_refusal_raises_before_body(self):
        service = fake_service(self.root, ceiling=2)
        with self.assertRaises(RuntimeError):
            with service.hold(request(self.base, 'p1', 2)):
                raise RuntimeError('launcher failed')
        self.assertEqual(self.claim_files(), [])
        with service.hold(request(self.base, 'p1', 2)):
            ran = []
            with self.assertRaises(ClaimRefused):
                with service.hold(request(self.base, 'p2', 1)):
                    ran.append(True)
            self.assertEqual(ran, [])

    def test_hold_preserves_capacity_when_worker_cleanup_is_unknown(self):
        service = fake_service(self.root, ceiling=2)
        cleanup = {'confirmed': False}
        class UnknownWorker:
            def stop(self):
                raise RuntimeError('owned cleanup unknown')
        with self.assertRaisesRegex(RuntimeError, 'owned cleanup unknown'):
            with service.hold(request(self.base, 'p1', 2),
                              release_when=lambda: cleanup['confirmed']):
                UnknownWorker().stop()
                cleanup['confirmed'] = True
        self.assertEqual(len(self.claim_files()), 1)
        self.assertFalse(service.admit(request(self.base, 'p2', 1)).admitted)
        self.assertEqual(list((self.root/'receipts').glob('*.json')), [])

    def test_hold_releases_after_explicit_clean_worker_exit_even_with_body_error(self):
        service = fake_service(self.root, ceiling=2)
        cleanup = {'confirmed': False}
        with self.assertRaisesRegex(RuntimeError, 'operation failed'):
            with service.hold(request(self.base, 'p1', 2),
                              release_when=lambda: cleanup['confirmed']):
                try:
                    raise RuntimeError('operation failed')
                finally:
                    cleanup['confirmed'] = True
        self.assertEqual(self.claim_files(), [])

    def test_crash_leaves_claim_counted_until_explicit_attested_reclaim(self):
        worker = self.fake_worker()
        owner = claims.owner_of_pid(worker.pid)
        self.assertIsNotNone(owner['start_token'], 'this platform must provide a process start token')
        service = fake_service(self.root, ceiling=4, owner=owner)
        decision = service.admit(request(self.base, 'p1', 4))
        self.assertEqual(service.inspect()['claims'][0]['owner_state'], 'live')
        worker.kill()
        worker.wait()
        self.assertEqual(service.inspect()['claims'][0]['owner_state'], 'gone')
        self.assertFalse(fake_service(self.root, ceiling=4).admit(request(self.base, 'p2', 1)).admitted)
        claim_id = decision.claim.claim_id
        with self.assertRaises(ClaimOwnershipError):
            service.reclaim(claim_id, Attestation('op', 'verified manually', confirmed_no_workers=False))
        survivor = self.fake_worker()
        receipt = service.reclaim(claim_id, Attestation('op', 'verified manually', confirmed_no_workers=True))
        self.assertEqual(receipt['method'], 'operator_reclaim')
        self.assertEqual(receipt['attestation']['owner_state'], 'gone')
        self.assertIsNone(survivor.poll())  # reclaiming never touches any process
        self.assertTrue(fake_service(self.root, ceiling=4).admit(request(self.base, 'p2', 4)).admitted)

    def test_unknown_host_is_ambiguous_and_needs_explicit_acceptance(self):
        foreign = dict(pid=os.getpid(), start_token=1, host='some-other-host', instance='x')
        service = fake_service(self.root, ceiling=2, owner=foreign)
        decision = service.admit(request(self.base, 'p1', 2))
        self.assertEqual(service.inspect()['claims'][0]['owner_state'], 'unknown')
        self.assertFalse(service.admit(request(self.base, 'p2', 1)).admitted)
        with self.assertRaises(ClaimOwnershipError):
            service.reclaim(decision.claim.claim_id, Attestation('op', 'no workers there', True))
        service.reclaim(decision.claim.claim_id, Attestation('op', 'no workers there', True, True))

    def test_pid_reuse_and_old_timestamps_never_authorize_stealing(self):
        worker = self.fake_worker()
        real = claims.owner_of_pid(worker.pid)
        stale = dict(real, start_token=real['start_token']+12345)  # same pid, different process generation
        service = fake_service(self.root, ceiling=3, owner=stale)
        decision = service.admit(request(self.base, 'p1', 3))
        path = self.root/'claims'/(decision.claim.claim_id+'.json')
        record = json.loads(path.read_text())
        record.update(created_utc='2000-01-01T00:00:00+00:00', heartbeat_utc='2000-01-01T00:00:00+00:00')
        path.write_text(json.dumps(record))
        self.assertEqual(service.inspect()['claims'][0]['owner_state'], 'reused')
        self.assertFalse(service.admit(request(self.base, 'p2', 1)).admitted)  # old timestamp: still counted
        impostor = claims.Claim(decision.claim.claim_id, 'secret-guessed-from-pid', {})
        with self.assertRaises(ClaimOwnershipError):
            service.release(impostor)
        with self.assertRaises(ClaimOwnershipError):
            service.reclaim(decision.claim.claim_id, Attestation('op', 'pid is reused', True))
        self.assertIsNone(worker.poll())
        service.reclaim(decision.claim.claim_id, Attestation('op', 'pid is reused', True, True))
        self.assertIsNone(worker.poll(), 'the process holding the reused pid must be untouched')

    def test_live_owner_cannot_be_reclaimed_even_with_attestation(self):
        worker = self.fake_worker()
        service = fake_service(self.root, ceiling=3, owner=claims.owner_of_pid(worker.pid))
        decision = service.admit(request(self.base, 'p1', 3))
        with self.assertRaises(ClaimOwnershipError):
            service.reclaim(decision.claim.claim_id, Attestation('op', 'trying anyway', True, True))
        self.assertEqual(self.claim_files(), [decision.claim.claim_id+'.json'])

    def test_damaged_registry_fails_closed_and_preserves_evidence(self):
        service = fake_service(self.root, ceiling=4)
        good = service.admit(request(self.base, 'p1', 1))
        bad = self.root/'claims'/('0'*32+'.json')
        bad.write_bytes(b'{"format": "ach-training-resource-claim-v1", "claim_id"')
        torn = self.root/'claims'/'stray.json.tmp'
        torn.write_bytes(b'{')
        before = {p.name: p.read_bytes() for p in (self.root/'claims').iterdir()}
        decision = service.admit(request(self.base, 'p2', 1))
        self.assertFalse(decision.admitted)
        self.assertIn('ambiguous', decision.reasons[0])
        self.assertEqual(before, {p.name: p.read_bytes() for p in (self.root/'claims').iterdir()})
        view = service.inspect()
        self.assertEqual(len(view['problems']), 1)
        self.assertEqual(view['leftovers'], ['stray.json.tmp'])
        self.assertEqual(service.release(good.claim)['method'], 'owner')  # an intact claim can still be released
        bad.unlink()
        mismatched = self.root/'claims'/('2'*32+'.json')
        mismatched.write_text(json.dumps(dict(format=claims.CLAIM_FORMAT, claim_id='1'*32)))
        self.assertEqual(len(service.inspect()['problems']), 1)  # name/identity mismatch is also ambiguous
        self.assertFalse(service.admit(request(self.base, 'p3', 1)).admitted)


class OverrideTests(Temp):
    def test_worker_override_is_visible_bounded_and_not_inherited(self):
        service = fake_service(self.root, ceiling=8)  # bound: 2 extra workers
        self.assertTrue(service.admit(request(self.base, 'p1', 8)).admitted)
        self.assertFalse(service.admit(request(self.base, 'p2', 2)).admitted)
        too_big = service.admit(request(self.base, 'p2', 3), OperatorOverride('op', 'urgent comparison', extra_workers=3))
        self.assertFalse(too_big.admitted)
        self.assertIn('exceeds its bounds', too_big.reasons[0])
        insufficient = service.admit(request(self.base, 'p2', 3), OperatorOverride('op', 'urgent comparison', extra_workers=2))
        self.assertFalse(insufficient.admitted)  # needs 3 over the ceiling, bound is 2: no silent clamp
        granted = service.admit(request(self.base, 'p2', 2), OperatorOverride('op', 'urgent comparison', extra_workers=2))
        self.assertTrue(granted.admitted)
        self.assertEqual(granted.overrides_applied[0]['kind'], 'extra_workers')
        self.assertEqual(granted.overrides_applied[0]['needed'], 2)
        stored = json.loads((self.root/'claims'/(granted.claim.claim_id+'.json')).read_text())
        self.assertEqual(stored['overrides'][0]['operator'], 'op')
        self.assertEqual(stored['workers'], 2)  # the claim's own declared workers are not rewritten
        # the next claimant gains no headroom from the earlier override
        self.assertFalse(service.admit(request(self.base, 'p3', 1)).admitted)
        self.assertEqual(service.release(granted.claim)['overrides'][0]['reason'], 'urgent comparison')

    def test_unneeded_override_is_not_applied_and_limits_stay_in_force(self):
        service = fake_service(self.root, ceiling=8, free={'A': 100, 'B': 100})
        override = OperatorOverride('op', 'just in case', extra_workers=2, relax_free_bytes=0)
        decision = service.admit(request(self.base, 'p1', 2), override)
        self.assertTrue(decision.admitted)
        self.assertEqual(decision.overrides_applied, ())
        duplicate = service.admit(request(self.base, 'p1', 1), override)
        self.assertFalse(duplicate.admitted)  # identity refusals are never overridable
        with self.assertRaises(ValueError):
            service.admit(request(self.base, 'p9', 0))  # campaign limit on declared workers
        with self.assertRaises(ValueError):
            OperatorOverride('op', 'short', extra_workers=1)
        with self.assertRaises(ValueError):
            OperatorOverride('op', 'requests nothing here')

    def test_disk_floor_override_is_bounded_and_never_exceeds_free_space(self):
        service = fake_service(self.root, floor=10, free={'A': 100, 'B': 100})  # floor bound: 5
        refused = service.admit(request(self.base, 'p1', 1, 96))
        self.assertFalse(refused.admitted)
        self.assertFalse(service.admit(request(self.base, 'p1', 1, 96),
                         OperatorOverride('op', 'tight but safe', relax_free_bytes=5)).admitted)  # needs 6
        granted = service.admit(request(self.base, 'p1', 1, 95), OperatorOverride('op', 'tight but safe', relax_free_bytes=5))
        self.assertTrue(granted.admitted)
        self.assertEqual(granted.overrides_applied[0]['kind'], 'relax_free_bytes')
        beyond = service.admit(request(self.base, 'p2', 1, 6), OperatorOverride('op', 'no space at all', relax_free_bytes=5))
        self.assertFalse(beyond.admitted)  # reservations may never exceed measured free space
        self.assertIn('insufficient free disk', beyond.reasons[0])


class BoundaryTests(Temp):
    def test_invalid_requests_are_rejected(self):
        service = fake_service(self.root)
        for bad in (0, True, 257, 1.5, '2'):
            with self.assertRaises(ValueError):
                service.admit(ClaimRequest('p', 'c', bad))
        with self.assertRaises(ValueError):
            service.admit(ClaimRequest('', 'c', 1))
        with self.assertRaises(ValueError):
            service.admit(request(self.base, 'p', 1, -1))
        with self.assertRaises(ValueError):
            Policy(0)
        self.assertEqual(self.claim_files(), [])

    def test_default_registry_routes_through_storage_configuration(self):
        data = (self.base/'configured-data').resolve()
        with mock.patch.dict(os.environ, {'ACH_DATA_ROOT': str(data)}):
            self.assertEqual(claims.default_registry_root(), data/'profiles'/'resource-claims')
        self.assertFalse(data.exists())  # resolving never creates anything
        source = (HERE/'training_resource_claims.py').read_text()
        self.assertIsNone(re.search(r'(?<![A-Za-z])[A-Za-z]:[\\/]', source))  # no hardcoded drive paths

    def test_module_has_no_process_control_or_native_launch(self):
        tree = ast.parse((HERE/'training_resource_claims.py').read_text())
        imported = {a.name.split('.')[0] for n in ast.walk(tree) if isinstance(n, ast.Import) for a in n.names}
        imported |= {n.module.split('.')[0] for n in ast.walk(tree) if isinstance(n, ast.ImportFrom) and n.module}
        self.assertFalse(imported & {'subprocess', 'signal', 'multiprocessing', 'psutil'})
        called = {n.func.attr for n in ast.walk(tree) if isinstance(n, ast.Call) and isinstance(n.func, ast.Attribute)}
        self.assertFalse(called & {'kill', 'terminate', 'killpg', 'send_signal', 'Popen', 'system', 'TerminateProcess',
                                   'TerminateJobObject', 'SuspendThread'})

    def test_admission_writes_only_inside_the_registry(self):
        service = fake_service(self.root, ceiling=2)
        before = set(self.base.rglob('*'))
        decision = service.admit(request(self.base, 'p1', 1, 5, shared=(SharedFile('k', self.base/'volA'/'k', 1),)))
        service.release(decision.claim)
        created = {p for p in set(self.base.rglob('*'))-before}
        self.assertTrue(all(self.root in p.parents or p == self.root for p in created), created)
        self.assertFalse((self.base/'volA').exists())


if __name__ == '__main__':
    unittest.main()
