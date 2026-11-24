"""ACH-1277 tests: explicit pause/resume/stop for resilient campaigns, against REAL disposable workers.

The workers are plain Python child processes started through the real ``OwnedProcess`` (wrapper + Job Object).
They do no training: each one only appends a byte to ``spin.bin`` about every 10 ms ("compute"), publishes an
activity file, and finally commits the same synthetic checkpoint/result that ``resilient_training_test_helpers``
uses. A frozen ``spin.bin`` therefore proves the process tree is not computing. No Cargo, no native episode, no
real campaign and no process that this module did not spawn is ever touched.

The scheduler integration tests need the ACH-1277 patch (``agent-board/ACH-1277-pause-resume.patch``) on
``resilient_training*.py``; without it they are skipped, and only the self-contained controller tests run.
"""
from __future__ import annotations

import contextlib
import ctypes
import io
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import threading
import time
import unittest
from unittest import mock

THIS = Path(__file__).resolve()
sys.path.insert(0, str(THIS.parent))

DEADLINE = 150.   # every spawned disposable process exits by itself after this long, even if a test dies


# --------------------------------------------------------------------------- disposable worker (child mode)

def _json_atomic(path, value):
    temp = path.with_name(path.name+'.tmp')
    temp.write_text(json.dumps(value))
    for attempt in range(200):          # a reader may briefly hold the target open on Windows
        try:
            os.replace(temp, path)
            return
        except PermissionError:
            time.sleep(.005)
    os.replace(temp, path)


def spinner_main(path):
    path, end = Path(path), time.time()+DEADLINE
    while time.time() < end:
        with path.open('ab') as stream:
            stream.write(b'x')
        time.sleep(.01)
    return 0


def worker_main(argv):
    """Stand-in for the native trainer. Mode comes from files in $ACH1277_CONTROL, never from the scheduler."""
    end = time.time()+DEADLINE
    original = argv[argv.index('--')+1:]
    folder = Path(os.environ['ACH_TRAIN_ACTIVITY_FILE']).parent
    control, text, mode = Path(os.environ['ACH1277_CONTROL']), ' '.join(original), None
    for path in sorted(control.glob('mode-*.txt')):
        if path.stem[5:] != 'default' and path.stem[5:] in text:
            mode = path.read_text().strip()
            break
    if mode is None:
        default = control/'mode-default.txt'
        mode = default.read_text().strip() if default.exists() else 'free:20'
    kind, _, count = mode.partition(':')
    steps = int(count or 20)
    child = None
    if kind == 'tree':
        child = subprocess.Popen([sys.executable, '-B', str(THIS), '--spinner', str(folder/'child-spin.bin')],
                                 creationflags=getattr(subprocess, 'CREATE_NO_WINDOW', 0))
        (folder/'child.pid').write_text(str(child.pid))
    done = 0
    while time.time() < end:
        with (folder/'spin.bin').open('ab') as stream:
            stream.write(b'x')
        if kind == 'fail':
            return 1
        if kind in ('free', 'tree'):
            grant = steps
        else:
            try:
                grant = int((folder/'grant').read_text())
            except (OSError, ValueError):
                grant = 0
        if done < min(grant, steps):
            done += 1
            _json_atomic(folder/'activity.json', dict(phase='rollouts', finished_episodes=done,
                         native_ticks=done*10, total_episodes=steps, active_workers=1))
        if done >= steps and kind != 'hang':
            break
        time.sleep(.01)
    if child is not None:
        child.kill()
    from resilient_training_test_helpers import FakeOwned
    FakeOwned(original, os.getcwd(), folder/'commit')
    return 0


if __name__ == '__main__' and len(sys.argv) > 1 and sys.argv[1] == '--worker':
    raise SystemExit(worker_main(sys.argv[2:]))
if __name__ == '__main__' and len(sys.argv) > 2 and sys.argv[1] == '--spinner':
    raise SystemExit(spinner_main(sys.argv[2]))

import overnight_fixed_training as fixed  # noqa: E402
import resilient_training_pause as pause  # noqa: E402
import resilient_training_process as process_module  # noqa: E402
import resilient_training_scheduler as scheduler_module  # noqa: E402
from resilient_training_process import OwnedProcess  # noqa: E402
from resilient_training_test_helpers import fixture  # noqa: E402

PATCHED = hasattr(scheduler_module.Scheduler, 'cancel') and hasattr(scheduler_module.WorkWatch, 'set_paused')
NEEDS_PATCH = unittest.skipUnless(PATCHED, 'apply agent-board/ACH-1277-pause-resume.patch to resilient_training*.py')
WINDOWS = unittest.skipUnless(sys.platform == 'win32', 'real suspension is exercised on the Windows Job Object path only')


# --------------------------------------------------------------------------- helpers

def pid_alive(pid):
    """Whether a process we spawned is still running. Never signals it."""
    if sys.platform != 'win32':
        try:
            os.kill(pid, 0)
            return True
        except OSError:
            return False
    from ctypes import wintypes as w
    kernel = ctypes.WinDLL('kernel32', use_last_error=True)
    kernel.OpenProcess.argtypes, kernel.OpenProcess.restype = [w.DWORD, w.BOOL, w.DWORD], w.HANDLE
    kernel.GetExitCodeProcess.argtypes = [w.HANDLE, ctypes.POINTER(w.DWORD)]
    kernel.CloseHandle.argtypes = [w.HANDLE]
    handle = kernel.OpenProcess(0x1000, False, pid)
    if not handle:
        return False
    try:
        code = w.DWORD()
        return bool(kernel.GetExitCodeProcess(handle, ctypes.byref(code))) and code.value == 259
    finally:
        kernel.CloseHandle(handle)


def size(path):
    try:
        return Path(path).stat().st_size
    except OSError:
        return 0


def wait_until(condition, timeout=25., interval=.05, what='condition'):
    end = time.monotonic()+timeout
    while time.monotonic() < end:
        value = condition()
        if value:
            return value
        time.sleep(interval)
    raise AssertionError('timed out waiting for '+what)


class ResumeSpy:
    """Records every TreeSuspension.resume call, so a cancellation path can prove it never resumed anything."""
    def __init__(self, case):
        self.calls, self.original = [], pause.TreeSuspension.resume
        spy = self
        def resume(instance):
            spy.calls.append(sorted(instance.held))
            return spy.original(instance)
        pause.TreeSuspension.resume = resume
        case.addCleanup(setattr, pause.TreeSuspension, 'resume', self.original)


class Harness:
    """A synthetic campaign driven by hand: fake scheduler clock, real disposable worker processes."""
    def __init__(self, case, lanes=2, slots=2, iterations=3, workers=2, modes=None, real_time=False,
                 prepare=None, start=1000., **controls):
        self.case = case
        self.base = Path(tempfile.mkdtemp(prefix='ach1277-'))
        self.root, self.ctl = self.base/'campaign', self.base/'ctl'
        self.root.mkdir()
        self.ctl.mkdir()
        self.manifest = fixture(self.root, lanes=lanes, iterations=iterations)
        self.manifest['controls'].update(slots=slots, reserves=max(0, lanes-slots), workers=workers, **controls)
        if real_time:        # the fixture's fake-clock cutoffs would already have passed on the real wall clock
            self.manifest['controls'].update(train_deadline=time.time()+3600., final_deadline=time.time()+7200.)
        for token, mode in (modes or {'default': 'tree:3000'}).items():
            self.mode(token, mode)
        self.now = [start]
        self.real_time = real_time
        self.created, self.schedulers, self.bystanders, self.lock = [], [], [], threading.Lock()
        self.patch = mock.patch.dict(os.environ, ACH1277_CONTROL=str(self.ctl))
        self.patch.start()
        case.addCleanup(self.close)
        if prepare:
            prepare(self.root)
        self.s = self.scheduler()

    def mode(self, token, mode):
        (self.ctl/('mode-'+token+'.txt')).write_text(mode)

    def clock(self):
        return time.time() if self.real_time else self.now[0]

    def factory(self, argv, cwd, folder, env=None, deadline=None):
        owned = OwnedProcess([sys.executable, '-B', str(THIS), '--worker', '--']+[str(a) for a in argv],
                             cwd, folder, env=env)
        self.created.append(owned)
        return owned

    def scheduler(self):
        clock = time.monotonic if self.real_time else self.clock
        scheduler = scheduler_module.Scheduler(self.root, self.manifest, clock=clock, wall=self.clock,
                                               factory=self.factory)
        self.schedulers.append(scheduler)
        return scheduler

    def bystander(self):
        """An unrelated process: must keep computing through every pause, resume and stop."""
        path = self.base/('bystander-%d.bin' % len(self.bystanders))
        process = subprocess.Popen([sys.executable, '-B', str(THIS), '--spinner', str(path)],
                                   creationflags=getattr(subprocess, 'CREATE_NO_WINDOW', 0))
        self.bystanders.append(process)
        wait_until(lambda: size(path) > 5, what='bystander to compute')
        return process, path

    # -- driving
    def tick(self, n=1, dt=1., real=0.):
        done = False
        for _ in range(n):
            done = self.s.tick()
            self.now[0] += dt
            if real:
                time.sleep(real)
        return done

    def control(self, action, pause_id=None, dt=1., acknowledged=True):
        state = pause.read_state(self.root)
        if state is None or self.clock()-state['utc_epoch'] >= 10:
            self.tick(dt=1.)         # the operator needs a fresh state record; a big clock jump made it old
        request = pause.write_request(self.root, action, pause_id=pause_id, epoch=self.clock)
        self.tick(dt=dt)
        state = pause.read_state(self.root)
        if acknowledged:
            self.case.assertEqual(state['last_request'], request['request'], state)
        return state

    def pending(self):
        return dict(self.s.state['pending'])

    def folder(self, identity):
        return Path(self.s.state['pending'][identity]['folder'])

    def spins(self, identities=None):
        paths = []
        for identity in identities or sorted(self.s.running):
            folder = self.folder(identity)
            paths += [folder/'spin.bin']+([folder/'child-spin.bin'] if (folder/'child.pid').exists() or
                                          size(folder/'child-spin.bin') else [])
        return paths

    def wait_spinning(self, identities=None, tree=True):
        for identity in identities or sorted(self.s.running):
            folder = self.folder(identity)
            wait_until(lambda: size(folder/'spin.bin') > 5, what='worker %s to compute' % identity)
            if tree:
                wait_until(lambda: size(folder/'child-spin.bin') > 5, what='grandchild %s to compute' % identity)

    def grant(self, identity, count):
        (self.folder(identity)/'grant').write_text(str(count))

    def pids(self, identity):
        folder = self.folder(identity)
        found = {}
        if (folder/'owned.json').exists():
            found['wrapper'] = fixed.read(folder/'owned.json')['pid']
        if (folder/'native.json').exists():
            found['native'] = fixed.read(folder/'native.json')['pid']
        if (folder/'child.pid').exists():
            found['child'] = int((folder/'child.pid').read_text())
        return found

    def all_pids(self):
        found = set()
        for folder in (self.root/'attempts').glob('a*'):
            for name in ('owned.json', 'native.json'):
                if (folder/name).exists():
                    with contextlib.suppress(OSError, ValueError, KeyError):
                        found.add(fixed.read(folder/name)['pid'])
            if (folder/'child.pid').exists():
                found.add(int((folder/'child.pid').read_text()))
        return found

    def ledger(self):
        path = self.root/pause.LEDGER
        return [json.loads(line) for line in path.read_text().splitlines() if line.strip()] if path.exists() else []

    # -- assertions
    def assert_frozen(self, paths, seconds=.5):
        before = [size(p) for p in paths]
        time.sleep(seconds)
        self.case.assertEqual(before, [size(p) for p in paths], 'a suspended tree kept computing')
        return before

    def assert_computing(self, paths):
        for path in paths:
            start = size(path)
            wait_until(lambda: size(path) > start, what=str(path.name)+' to compute again')

    def close(self):
        for scheduler in self.schedulers:
            for owned, _ in list(scheduler.running.values()):
                with contextlib.suppress(BaseException):
                    owned.stop()
            for owned in self.created:
                with contextlib.suppress(BaseException):
                    owned.stop()
            with contextlib.suppress(BaseException):
                scheduler.pause.close()
            with contextlib.suppress(BaseException):
                scheduler.lock.close()
        for process in self.bystanders:
            with contextlib.suppress(BaseException):
                process.kill()
                process.wait(10)
        survivors = [p for p in self.all_pids() if pid_alive(p)]
        self.patch.stop()
        shutil.rmtree(self.base, ignore_errors=True)
        if survivors:
            raise AssertionError('disposable worker processes survived cleanup: %s' % survivors)


# --------------------------------------------------------------------------- pure accounting and protocol (no processes)

@NEEDS_PATCH
class WatchTests(unittest.TestCase):
    def watch(self, now, stall=300, runtime=600):
        root = Path(tempfile.mkdtemp(prefix='ach1277-watch-'))
        self.addCleanup(shutil.rmtree, root, True)
        return root, scheduler_module.WorkWatch(root/'activity.json', root/'checkpoint.json', lambda: now[0], stall, runtime)

    def test_pause_is_not_stall_age_and_prior_age_is_preserved_not_reset(self):
        now = [0.]
        root, watch = self.watch(now)
        fixed.persist(root/'activity.json', dict(phase='rollouts', finished_episodes=1, native_ticks=1))
        now[0] = 10
        self.assertIsNone(watch.poll())          # real progress at t=10
        now[0] = 200
        self.assertIsNone(watch.poll())          # stall age 190
        watch.set_paused(True)
        now[0] = 9000
        self.assertIsNone(watch.poll(), 'a paused attempt must never be reported stalled or over-age')
        watch.set_paused(False)
        self.assertAlmostEqual(now[0]-watch.last_progress, 190.)
        self.assertAlmostEqual(watch.paused_seconds, 8800.)
        now[0] = 9100
        self.assertIsNone(watch.poll())          # age 290 < 300
        now[0] = 9111
        self.assertEqual(watch.poll(), 'no_native_or_commit_progress')   # 301: age was NOT reset by resume

    def test_pause_is_excluded_from_the_awake_allowance_but_awake_time_still_counts(self):
        now = [0.]
        root, watch = self.watch(now, stall=10**9, runtime=600)
        now[0] = 300
        self.assertIsNone(watch.poll())
        watch.set_paused(True)
        now[0] = 100000
        watch.account_pause()
        watch.set_paused(False)
        now[0] = 100299
        self.assertIsNone(watch.poll())          # 599 awake seconds in total
        now[0] = 100301
        self.assertEqual(watch.poll(), 'attempt_awake_limit')

    def test_incremental_pause_accounting_matches_one_shot(self):
        now = [0.]
        _, watch = self.watch(now, stall=10**9, runtime=10**9)
        watch.set_paused(True)
        for t in (5, 50, 51, 400):
            now[0] = t
            watch.account_pause()
        watch.set_paused(False)
        self.assertEqual((watch.paused_seconds, watch.started, watch.last_progress), (400, 400, 400))
        watch.set_paused(False)      # idempotent
        self.assertEqual(watch.paused_seconds, 400)


class LedgerAndRequestTests(unittest.TestCase):
    def controller(self, **kw):
        root = Path(tempfile.mkdtemp(prefix='ach1277-ledger-'))
        self.addCleanup(shutil.rmtree, root, True)
        self.now = [100.]
        return root, pause.PauseController(root, lambda: self.now[0], epoch=lambda: self.now[0], **kw)

    def request(self, controller, action='pause', **fields):
        value = dict(format=pause.FORMAT, session=controller.session, request=os.urandom(4).hex(), action=action,
                     requested_epoch=self.now[0], pause_id=None)
        value.update(fields)
        pause._write_json(controller.root/pause.REQUEST, value)
        controller.service({})
        return value

    def test_every_stale_or_invalid_request_is_rejected_and_recorded(self):
        root, controller = self.controller()
        cases = (dict(session='other-scheduler'), dict(requested_epoch=100-121), dict(requested_epoch=100+31),
                 dict(action='explode'), dict(format='v0'), dict(requested_epoch='yesterday'))
        for fields in cases:
            with self.subTest(fields=fields):
                value = self.request(controller, **fields)
                self.assertTrue(controller.last_result.startswith('rejected:'), controller.last_result)
                self.assertEqual(controller.last_request, value['request'])
                self.assertFalse(controller.paused)
        self.assertTrue(all(row['event'] in ('boot', 'rejected') for row in
                            map(json.loads, (root/pause.LEDGER).read_text().splitlines())))

    def test_replayed_request_id_has_no_second_effect(self):
        _, controller = self.controller()
        first = self.request(controller, 'pause')
        self.assertEqual(controller.last_result, 'applied')
        self.request(controller, 'resume', pause_id=controller.pause_id, request='resume-1')
        self.assertFalse(controller.paused)
        pause._write_json(controller.root/pause.REQUEST, first)    # an old pause file reappears
        controller.service({})
        self.assertFalse(controller.paused, 'a replayed pause request must be ignored')

    def test_resume_naming_another_pause_id_is_refused(self):
        _, controller = self.controller()
        self.request(controller, 'pause')
        number = controller.pause_id
        self.request(controller, 'resume', pause_id=number+1)
        self.assertEqual(controller.last_result, 'rejected:stale_pause_id')
        self.assertTrue(controller.paused)
        self.request(controller, 'resume', pause_id=number)
        self.assertFalse(controller.paused)

    def test_torn_ledger_fails_closed_to_paused_and_never_glues_rows(self):
        root = Path(tempfile.mkdtemp(prefix='ach1277-torn-'))
        self.addCleanup(shutil.rmtree, root, True)
        (root/pause.LEDGER).write_bytes(b'{"event": "boot", "paused": false, "pause_id": null}\n{"event": "pau')
        controller = pause.PauseController(root, lambda: 1., epoch=lambda: 1.)
        self.assertTrue(controller.paused and controller.ledger_unreadable)
        rows = (root/pause.LEDGER).read_bytes().split(b'\n')
        self.assertEqual(len([r for r in rows if r.strip()]), 3)       # old boot, torn row (own line), new boot

    def test_resume_row_after_pause_row_means_running_and_stop_is_sticky(self):
        root = Path(tempfile.mkdtemp(prefix='ach1277-sticky-'))
        self.addCleanup(shutil.rmtree, root, True)
        rows = [dict(event='pause', paused=True, pause_id=4), dict(event='resume', paused=False, pause_id=None)]
        (root/pause.LEDGER).write_text(''.join(json.dumps(r)+'\n' for r in rows))
        self.assertFalse(pause.PauseController(root, lambda: 1., epoch=lambda: 1.).paused)
        (root/pause.LEDGER).write_text(''.join(json.dumps(r)+'\n' for r in rows+[dict(event='stop', paused=False)]))
        controller = pause.PauseController(root, lambda: 1., epoch=lambda: 1.)
        self.assertTrue(controller.stop_pending and controller.launches_blocked)
        pause_row = dict(event='pause', paused=True, pause_id=7)
        (root/pause.LEDGER).write_text(json.dumps(pause_row)+'\n')
        carried = pause.PauseController(root, lambda: 1., epoch=lambda: 1.)
        self.assertTrue(carried.paused)
        self.assertGreater(carried.pause_id, 7, 'a replacement scheduler names a NEW pause id')

    def test_operator_refuses_campaigns_without_the_protocol_or_a_live_scheduler(self):
        root = Path(tempfile.mkdtemp(prefix='ach1277-old-'))
        self.addCleanup(shutil.rmtree, root, True)
        for action in pause.ACTIONS:
            with self.assertRaisesRegex(ValueError, 'cannot be paused'):
                pause.write_request(root, action)
        self.assertFalse((root/pause.REQUEST).exists(), 'nothing may be written to a campaign without the protocol')
        controller_root, controller = self.controller()
        with self.assertRaisesRegex(ValueError, 'no live scheduler'):
            pause.write_request(controller_root, 'pause', epoch=lambda: self.now[0]+500)
        controller.close()
        with self.assertRaisesRegex(ValueError, 'no live scheduler'):
            pause.write_request(controller_root, 'pause', epoch=lambda: self.now[0])
        buffer = io.StringIO()
        with contextlib.redirect_stderr(buffer):
            self.assertEqual(pause.main(['pause', '--root', str(root), '--wait-seconds', '0.1']), 1)
        self.assertIn('refused', buffer.getvalue())

    def test_a_request_left_by_an_earlier_session_cannot_pause_its_replacement(self):
        root, first = self.controller()
        value = self.request(first, 'pause')
        replacement = pause.PauseController(root, lambda: self.now[0], epoch=lambda: self.now[0])
        pause._write_json(root/pause.REQUEST, value)
        replacement.service({})
        self.assertEqual(replacement.last_result, 'rejected:stale_session')
        self.assertTrue(replacement.paused, 'the carried pause is released only by a request for the new session')


# --------------------------------------------------------------------------- real process trees

@WINDOWS
class TreeSuspensionTests(unittest.TestCase):
    def test_suspend_freezes_the_whole_owned_tree_and_nothing_else(self):
        h = Harness(self, lanes=1, slots=1)
        _, bystander_file = h.bystander()
        h.tick()
        h.wait_spinning()
        identity = sorted(h.s.running)[0]
        owned = h.s.running[identity][0]
        hold = pause.TreeSuspension(owned)
        paths = h.spins()
        hold.suspend()
        try:
            pids = h.pids(identity)
            self.assertEqual(set(pids), {'wrapper', 'native', 'child'})
            self.assertTrue(set(pids.values()) <= set(hold.pids), (pids, hold.pids))
            self.assertEqual(sorted(hold.pids), sorted(set(hold.pids)))
            self.assertNotIn(os.getpid(), hold.pids)
            h.assert_frozen(paths)
            bystander_before = size(bystander_file)
            time.sleep(.3)
            self.assertGreater(size(bystander_file), bystander_before, 'an unrelated process must be untouched')
        finally:
            hold.resume()
            hold.release()
        h.assert_computing(paths)
        hold.suspend()           # a second cycle reuses nothing stale
        h.assert_frozen(paths)
        hold.resume()
        hold.release()
        h.assert_computing(paths)

    def test_terminating_a_suspended_tree_never_resumes_it(self):
        h = Harness(self, lanes=1, slots=1)
        h.tick()
        h.wait_spinning()
        identity = sorted(h.s.running)[0]
        owned = h.s.running[identity][0]
        spy = ResumeSpy(self)
        hold = pause.TreeSuspension(owned)
        hold.suspend()
        paths = h.spins()
        frozen = h.assert_frozen(paths)
        pids = h.pids(identity)
        owned.stop()
        hold.release()
        self.assertEqual(spy.calls, [])
        self.assertEqual(frozen, [size(p) for p in paths], 'cancelling a suspended tree let it compute')
        for pid in pids.values():
            self.assertFalse(pid_alive(pid), pid)
        self.assertTrue(owned.cleaned)

    def test_a_tree_that_exited_while_suspended_is_handled(self):
        h = Harness(self, lanes=1, slots=1, modes={'default': 'tree:3000'})
        h.tick()
        h.wait_spinning()
        owned = h.s.running[sorted(h.s.running)[0]][0]
        hold = pause.TreeSuspension(owned)
        hold.suspend()
        owned.stop()
        hold.resume()            # nothing alive: must not raise
        hold.release()


# --------------------------------------------------------------------------- scheduler integration

@NEEDS_PATCH
@WINDOWS
class SchedulerPauseTests(unittest.TestCase):
    def test_pause_suspends_every_training_worker_blocks_launches_and_resume_keeps_the_same_handles(self):
        h = Harness(self, lanes=3, slots=2, iterations=3, modes={'default': 'tree:3000'})
        _, bystander_file = h.bystander()
        h.tick()
        self.assertEqual(sorted(h.s.running), ['a000000001', 'a000000002'])
        self.assertEqual(h.s.state['lanes'][2]['stage'], 'reserve')          # the queued lane
        h.wait_spinning()
        handles = {i: h.s.running[i][0] for i in h.s.running}
        pids = {i: h.pids(i) for i in handles}
        paths = h.spins()
        self.assertEqual(len(paths), 4)
        state = h.control('pause')
        self.assertEqual((state['last_result'], state['state'], state['held_attempts']),
                         ('applied', 'paused', sorted(handles)))
        self.assertEqual(fixed.read(h.root/'status.json')['control_state'], 'paused')
        row = [r for r in h.ledger() if r['event'] == 'pause'][0]
        for identity, found in pids.items():
            self.assertTrue(set(found.values()) <= set(row['processes'][identity]), (found, row['processes']))
        self.assertNotIn(os.getpid(), sum(row['processes'].values(), []))
        frozen = h.assert_frozen(paths)
        bystander_before = size(bystander_file)
        before_beats = fixed.read(h.root/'scheduler-heartbeat.json')['loop_sequence']
        h.tick(n=30, dt=100.)            # 3000 s: far beyond the 300 s stall and 600 s awake allowances
        self.assertEqual(sorted(h.s.running), sorted(handles), 'a paused attempt must not be reaped')
        self.assertEqual(h.s.state['attempts'], 2, 'nothing may launch while paused')
        self.assertEqual(h.s.state['lanes'][2]['stage'], 'reserve')
        self.assertEqual(frozen, [size(p) for p in paths])
        beat = fixed.read(h.root/'scheduler-heartbeat.json')
        self.assertGreater(beat['loop_sequence'], before_beats)
        self.assertEqual(beat['control_state'], 'paused')       # live scheduler, explicitly paused
        status = fixed.read(h.root/'status.json')
        self.assertTrue(status['pause']['paused'])
        self.assertEqual((status['active_workers'], status['suspended_workers']), (0, 2))
        self.assertIn('paused', status['next_action'])
        self.assertTrue(all(r['suspended'] for r in status['running']))
        state = h.control('resume')
        self.assertEqual((state['last_result'], state['state'], state['held_attempts']), ('applied', 'running', []))
        self.assertEqual(fixed.read(h.root/'status.json')['control_state'], 'running')
        for identity, owned in handles.items():
            self.assertIs(h.s.running[identity][0], owned, 'resume must act on the very same owned handles')
            self.assertGreaterEqual(h.s.running[identity][1].paused_seconds, 2900)
        h.assert_computing(paths)
        h.tick(dt=1.)
        self.assertEqual(sorted(h.s.running), sorted(handles))
        self.assertEqual(h.s.state['attempts'], 2)
        self.assertGreater(size(bystander_file), bystander_before)
        state = h.control('stop')
        self.assertTrue(h.s.state['terminal'])
        self.assertEqual(h.s.state['blocked'], 'operator_stop')
        self.assertEqual(fixed.read(h.root/'status.json')['control_state'], 'stopped')
        self.assertEqual(fixed.read(h.root/'scheduler-heartbeat.json')['control_state'], 'stopped')
        for found in pids.values():
            for pid in found.values():
                self.assertFalse(pid_alive(pid), pid)
        before = size(bystander_file)
        wait_until(lambda: size(bystander_file) > before, what='bystander to survive the whole campaign')
        self.assertEqual(pause.read_state(h.root)['state'], 'stopped')

    def test_stall_age_before_the_pause_is_kept_and_pause_time_is_not_counted(self):
        h = Harness(self, lanes=1, slots=1, modes={'default': 'gated:50'}, start=1.)
        h.tick()
        identity = sorted(h.s.running)[0]
        wait_until(lambda: size(h.folder(identity)/'spin.bin') > 3, what='worker')
        h.grant(identity, 1)
        wait_until(lambda: (h.folder(identity)/'activity.json').exists(), what='first real progress')
        h.now[0] = 11.
        h.tick()                                   # progress observed at t=11
        h.now[0] = 200.
        h.tick()                                   # stall age 189 < 300
        self.assertIn(identity, h.s.running)
        h.control('pause')                         # t=200
        h.now[0] = 5000.
        h.tick()
        self.assertIn(identity, h.s.running, 'paused time counted as no-progress or awake time')
        h.control('resume')                        # t=5001: stall age 190, not 0 and not 4990
        watch = h.s.running[identity][1]
        self.assertAlmostEqual(h.now[0]-1-watch.last_progress, 190., delta=2)
        h.now[0] = 5100.
        h.tick()
        self.assertIn(identity, h.s.running)       # 289 s
        pid_native = h.pids(identity)['native']
        h.now[0] = 5115.
        h.tick()                                   # 304 s: only possible if resume did not reset the age
        self.assertNotIn(identity, h.s.running)
        receipt = fixed.read(h.root/'attempts'/identity/'receipt.json')
        self.assertEqual(receipt['reason'], 'no_native_or_commit_progress')
        self.assertAlmostEqual(receipt['observations']['paused_seconds'], 4800., delta=3)
        self.assertFalse(pid_alive(pid_native))

    def test_queued_work_and_several_final_workers_wait_while_paused(self):
        h = Harness(self, lanes=2, slots=2, iterations=1, workers=2,
                    modes={'default': 'free:3', 'pipeline-job': 'gated:3'})
        def finals():
            return sorted(i for i, j in h.s.state['pending'].items() if j['kind'] == 'final')
        for _ in range(400):
            h.tick(real=.1)
            if len(finals()) == 2 and all(i in h.s.running for i in finals()):
                break
        else:
            self.fail('finals never started')
        running = finals()
        keys_running = {h.s.state['pending'][i]['final_key'] for i in running}
        for identity in running:
            wait_until(lambda: size(h.folder(identity)/'spin.bin') > 3, what='final worker')
        charged = h.s.state['attempts']
        self.assertEqual(charged, 4)               # two training + two finals; two finals still queued
        lane_view = lambda: [(lane['stage'], dict(lane['final_attempts']), lane.get('winner_sha256'))
                             for lane in h.s.state['lanes']]
        view = lane_view()
        paths = [h.folder(i)/'spin.bin' for i in running]
        h.control('pause')
        h.assert_frozen(paths)
        h.tick(n=20, dt=50.)
        self.assertEqual((h.s.state['attempts'], finals()), (charged, running), 'queued finals launched while paused')
        self.assertEqual(lane_view(), view, 'a blocked final launch must not even half-start (attempt count, stage)')
        h.control('resume')
        h.assert_computing(paths)
        for _ in range(600):
            for identity in list(h.s.running):
                h.grant(identity, 3)
            if h.tick(real=.1):
                break
        else:
            self.fail('campaign did not finish after resume')
        lanes = h.s.state['lanes']
        self.assertEqual([lane['stage'] for lane in lanes], ['completed', 'completed'])
        self.assertEqual(h.s.state['attempts'], 6)            # budget charged once per attempt; pause refunded nothing
        for lane in lanes:
            self.assertEqual(lane['final_failed'], [])
        self.assertTrue(keys_running <= {k for lane in lanes for k in lane['final_results']})
        self.assertEqual({fixed.read(h.root/'attempts'/i/'receipt.json')['reason'] for i in running}, {'exited'})

    def test_stale_and_replayed_requests_do_nothing_against_a_live_campaign(self):
        h = Harness(self, lanes=1, slots=1)
        h.tick()
        h.wait_spinning()
        paths = h.spins()
        session = pause.read_state(h.root)['session']
        def send(**fields):
            value = dict(format=pause.FORMAT, session=session, request=os.urandom(4).hex(), action='pause',
                         requested_epoch=h.now[0], pause_id=None)
            value.update(fields)
            pause._write_json(h.root/pause.REQUEST, value)
            h.tick()
            return value, pause.read_state(h.root)
        for fields, why in ((dict(session='dead-session'), 'stale_session'),
                            (dict(requested_epoch=h.now[0]-500), 'expired_request'),
                            (dict(requested_epoch=h.now[0]+500), 'future_request'),
                            (dict(action='pause-forever'), 'invalid_action')):
            value, state = send(**fields)
            self.assertEqual(state['last_result'], 'rejected:'+why)
            self.assertFalse(state['paused'])
        time.sleep(.2)
        self.assertTrue(all(size(p) > 0 for p in paths))
        h.assert_computing(paths)                  # still computing after four rejected requests
        value, state = send()
        self.assertEqual(state['last_result'], 'applied')
        h.assert_frozen(paths)
        resume, state = send(action='resume', pause_id=state['pause_id']+7)
        self.assertEqual(state['last_result'], 'rejected:stale_pause_id')
        self.assertTrue(state['paused'])
        h.assert_frozen(paths)
        h.control('resume')
        pause._write_json(h.root/pause.REQUEST, value)       # replay of the old pause request
        h.tick(n=3)
        self.assertFalse(pause.read_state(h.root)['paused'])
        h.assert_computing(paths)
        events = [r for r in h.ledger() if r['event'] == 'rejected']
        self.assertEqual(len(events), 5)

    def test_failed_final_launch_is_not_retried_into_free_worker_capacity_while_paused(self):
        h = Harness(self, lanes=1, slots=1, iterations=1, workers=2,
                    modes={'default': 'free:3', 'pipeline-job': 'gated:3'})
        real, failed = h.factory, []
        def flaky(argv, cwd, folder, env=None, deadline=None):
            if '--pipeline-job' in argv and not failed:
                failed.append(folder)
                raise OSError('injected final launch failure')
            return real(argv, cwd, folder, env=env, deadline=deadline)
        h.s.factory = flaky
        lane = h.s.state['lanes'][0]
        for _ in range(400):
            h.tick(real=.1)
            if lane['final_attempts']:
                break
        else:
            self.fail('finals never started')
        self.assertEqual(len(failed), 1)
        self.assertEqual(sorted(lane['final_attempts'].values()), [1, 1])       # one failed, one running
        self.assertEqual(len(h.s.running), 1)                                    # a free worker slot remains
        running = sorted(h.s.running)[0]
        wait_until(lambda: size(h.folder(running)/'spin.bin') > 3, what='final worker')
        h.control('pause')
        attempts, counted = h.s.state['attempts'], dict(lane['final_attempts'])
        h.tick(n=10, dt=30.)
        self.assertEqual((h.s.state['attempts'], dict(lane['final_attempts']), sorted(h.s.running)),
                         (attempts, counted, [running]), 'a failed final was retried into free capacity while paused')
        h.control('resume')
        h.tick(n=2)
        self.assertEqual(h.s.state['attempts'], attempts+1)
        self.assertEqual(sorted(lane['final_attempts'].values()), [1, 2])

    def test_pause_before_any_launch_leaves_every_lane_untouched_until_resume(self):
        h = Harness(self, lanes=3, slots=2)
        h.control('pause')                         # nothing is running yet; everything is queued
        view = lambda: [(lane['stage'], lane['startups'], lane['run'], lane['retry_at']) for lane in h.s.state['lanes']]
        before = view()
        h.tick(n=15, dt=40.)
        self.assertEqual((h.s.state['attempts'], h.s.running, view()), (0, {}, before),
                         'a blocked training launch must not even half-start (startups, run folder, stage)')
        self.assertFalse((h.root/'attempts').exists() and list((h.root/'attempts').iterdir()))
        h.control('resume')
        h.tick()
        self.assertEqual(sorted(h.s.running), ['a000000001', 'a000000002'])

    def test_launch_setup_failure_is_recovered_normally_and_a_later_pause_still_works(self):
        h = Harness(self, lanes=1, slots=1)
        real = h.factory
        failures = [OSError('injected owned-launch failure')]
        def flaky(argv, cwd, folder, env=None, deadline=None):
            if failures:
                raise failures.pop()
            return real(argv, cwd, folder, env=env, deadline=deadline)
        h.s.factory = flaky
        h.tick()
        self.assertEqual(h.s.state['attempts'], 1)
        self.assertEqual(h.s.running, {})
        self.assertTrue(h.s.state['last_error']['reason'].startswith('launch_failed'), h.s.state['last_error'])
        self.assertEqual(h.s.state['lanes'][0]['stage'], 'recovering')
        h.control('pause')                         # pausing with nothing running and a retry pending
        h.tick(n=10, dt=60.)
        self.assertEqual((h.s.state['attempts'], h.s.running), (1, {}), 'a retry launched while paused')
        h.control('resume')
        h.tick(n=3)
        self.assertEqual(len(h.s.running), 1)
        h.wait_spinning()
        paths = h.spins()
        h.control('pause')
        h.assert_frozen(paths)
        h.control('resume')
        h.assert_computing(paths)

    def test_suspension_setup_failure_rolls_back_and_leaves_the_campaign_running(self):
        h = Harness(self, lanes=2, slots=2)
        h.tick()
        h.wait_spinning()
        paths = h.spins()
        class Refuses(pause.TreeSuspension):
            def suspend(self):
                raise OSError('injected suspension failure')
        made = []
        def factory(owned):
            made.append(owned)
            return pause.TreeSuspension(owned) if len(made) == 1 else Refuses(owned)
        h.s.pause.factory = factory
        state = h.control('pause')
        self.assertTrue(state['last_result'].startswith('failed:'), state['last_result'])
        self.assertEqual((state['paused'], state['held_attempts'], state['launches_blocked']), (False, [], False))
        h.assert_computing(paths)                  # the half-done first suspension was rolled back
        self.assertFalse(h.s.state['terminal'])
        for _, watch in h.s.running.values():
            self.assertIsNone(watch.pause_mark)
        self.assertIn('pause_failed', [r['event'] for r in h.ledger()])
        h.s.pause.factory = pause.TreeSuspension
        state = h.control('pause')
        self.assertEqual(state['last_result'], 'applied')
        h.assert_frozen(paths)
        h.control('resume')
        h.assert_computing(paths)

    def test_unrecoverable_pause_or_resume_failure_blocks_and_kills_without_resuming(self):
        for stage in ('rollback', 'resume'):
            with self.subTest(stage=stage):
                h = Harness(self, lanes=2, slots=2)
                h.tick()
                h.wait_spinning()
                pids = [p for i in h.s.running for p in h.pids(i).values()]
                class Broken(pause.TreeSuspension):
                    def resume(self):
                        raise pause.PauseFault('injected: cannot resume')
                class Refuses(pause.TreeSuspension):
                    def suspend(self):
                        raise OSError('injected')
                made = []
                def factory(owned):
                    made.append(owned)
                    return Broken(owned) if stage == 'resume' or len(made) == 1 else Refuses(owned)
                h.s.pause.factory = factory
                h.control('pause', acknowledged=stage == 'resume')
                if stage == 'resume':
                    self.assertTrue(h.s.pause.paused)
                    h.control('resume', acknowledged=False)
                self.assertTrue(h.s.state['terminal'])
                self.assertTrue(h.s.state['blocked'].startswith('pause_fault'), h.s.state['blocked'])
                for pid in pids:
                    self.assertFalse(pid_alive(pid), pid)

    def test_absolute_cutoffs_keep_running_while_paused_and_a_pause_refunds_or_extends_nothing(self):
        h = Harness(self, lanes=2, slots=2, train_deadline=5000., final_deadline=9000., start=100.)
        _, bystander_file = h.bystander()
        spy = ResumeSpy(self)
        h.tick()
        h.wait_spinning()
        paths = h.spins()
        pids = [p for i in h.s.running for p in h.pids(i).values()]
        controls_before = dict(h.s.controls)
        h.control('pause')
        frozen = h.assert_frozen(paths)
        attempts = h.s.state['attempts']
        h.now[0] = 4000.
        h.tick(n=2)
        self.assertEqual(len(h.s.running), 2)
        h.now[0] = 5000.                           # the training cutoff arrives while paused
        h.tick()
        self.assertEqual(h.s.running, {}, 'the absolute cutoff must reap paused attempts')
        for identity in ('a000000001', 'a000000002'):
            self.assertEqual(fixed.read(h.root/'attempts'/identity/'receipt.json')['reason'], 'deadline')
        for pid in pids:
            self.assertFalse(pid_alive(pid), pid)
        self.assertEqual(spy.calls, [], 'cancellation resumed a suspended tree')
        self.assertEqual(frozen, [size(p) for p in paths], 'cancellation let a suspended tree compute')
        self.assertEqual(h.s.state['attempts'], attempts)
        self.assertEqual(h.s.controls, controls_before)
        self.assertEqual(h.s.pause.snapshot()['deadlines_extended'], False)
        # No lane committed anything before its training cutoff, so the campaign is over; that is the
        # ordinary cutoff outcome, reached without ever resuming a suspended tree.
        self.assertTrue(h.s.state['terminal'])
        self.assertEqual({lane['training_reason'] for lane in h.s.state['lanes']}, {'training_deadline'})
        self.assertEqual(pause.read_state(h.root)['state'], 'stopped')
        before = size(bystander_file)
        wait_until(lambda: size(bystander_file) > before, what='bystander')

    def test_final_cutoff_while_paused_kills_suspended_finals_without_resuming(self):
        h = Harness(self, lanes=1, slots=1, iterations=1, workers=2, final_deadline=5000.,
                    modes={'default': 'free:3', 'pipeline-job': 'tree:3000'}, start=100.)
        spy = ResumeSpy(self)
        for _ in range(300):
            h.tick(real=.1, dt=1.)
            if any(j['kind'] == 'final' for j in h.s.state['pending'].values()) and len(h.s.running) == 2:
                break
        else:
            self.fail('finals never started')
        h.wait_spinning()
        paths = h.spins()
        pids = [p for i in h.s.running for p in h.pids(i).values()]
        h.control('pause')
        frozen = h.assert_frozen(paths)
        h.now[0] = 5000.
        h.tick()
        self.assertTrue(h.s.state['terminal'])
        self.assertEqual(h.s.state['blocked'], 'absolute_deadline')
        self.assertEqual(spy.calls, [])
        self.assertEqual(frozen, [size(p) for p in paths])
        for pid in pids:
            self.assertFalse(pid_alive(pid), pid)
        rows = [r for r in h.ledger() if r['event'] == 'terminated_while_suspended']
        self.assertEqual(len(rows), 2)
        self.assertEqual({(r['reason'], r['resumed_compute']) for r in rows}, {('deadline', False)})

    def test_resume_waiting_at_the_training_cutoff_does_not_resume_expired_work(self):
        h = Harness(self, lanes=1, slots=1, train_deadline=110., final_deadline=200., start=100.)
        spy = ResumeSpy(self)
        h.tick()
        h.wait_spinning()
        paths = h.spins()
        h.control('pause')
        frozen = h.assert_frozen(paths)
        pause.write_request(h.root, 'resume', epoch=h.clock)
        h.now[0] = 110.
        h.tick()
        self.assertEqual(spy.calls, [])
        self.assertEqual(frozen, [size(p) for p in paths])
        self.assertEqual(fixed.read(h.root/'attempts/a000000001/receipt.json')['reason'], 'deadline')

    def test_stop_while_paused_terminates_trees_that_never_computed_again(self):
        h = Harness(self, lanes=3, slots=3, workers=3)
        _, bystander_file = h.bystander()
        spy = ResumeSpy(self)
        h.tick()
        h.wait_spinning()
        paths = h.spins()
        pids = [p for i in h.s.running for p in h.pids(i).values()]
        h.control('pause')
        frozen = h.assert_frozen(paths)
        h.control('stop')
        self.assertTrue(h.s.state['terminal'])
        self.assertEqual(h.s.state['blocked'], 'operator_stop')
        self.assertEqual(spy.calls, [], 'stop briefly resumed computation')
        self.assertEqual(frozen, [size(p) for p in paths], 'stop let a suspended tree compute')
        for pid in pids:
            self.assertFalse(pid_alive(pid), pid)
        events = h.ledger()
        stop = [r for r in events if r['event'] == 'stop'][0]
        self.assertIs(stop['resumed_compute'], False)
        cancelled = [r for r in events if r['event'] == 'terminated_while_suspended']
        self.assertEqual(len(cancelled), 3)
        self.assertEqual({(r['reason'], r['resumed_compute']) for r in cancelled},
                         {('campaign_blocked: operator_stop', False)})
        self.assertTrue(all(lane['stage'] == 'failed' for lane in h.s.state['lanes']))
        self.assertEqual(h.s.pause.holds, {})
        before = size(bystander_file)
        wait_until(lambda: size(bystander_file) > before, what='unrelated process to keep computing')

    def test_interrupting_the_scheduler_while_paused_terminates_without_resuming(self):
        h = Harness(self, lanes=2, slots=2)
        _, bystander_file = h.bystander()
        spy = ResumeSpy(self)
        h.tick()
        h.wait_spinning()
        paths = h.spins()
        pids = [p for i in h.s.running for p in h.pids(i).values()]
        h.control('pause')
        frozen = h.assert_frozen(paths)
        with mock.patch.object(scheduler_module.time, 'sleep', side_effect=KeyboardInterrupt):
            with self.assertRaises(KeyboardInterrupt):
                h.s.run()
        self.assertEqual(spy.calls, [])
        self.assertEqual(frozen, [size(p) for p in paths])
        for pid in pids:
            self.assertFalse(pid_alive(pid), pid)
        self.assertEqual(pause.read_state(h.root)['state'], 'stopped')
        before = size(bystander_file)
        wait_until(lambda: size(bystander_file) > before, what='bystander')

    def test_ordinary_failure_and_exit_of_a_paused_attempt_release_its_hold(self):
        h = Harness(self, lanes=1, slots=1, modes={'default': 'gated:2'})
        h.tick()
        identity = sorted(h.s.running)[0]
        wait_until(lambda: size(h.folder(identity)/'spin.bin') > 3, what='worker')
        h.control('pause')
        self.assertEqual(sorted(h.s.pause.holds), [identity])
        pid = h.pids(identity)['wrapper']
        owned = h.s.running[identity][0]
        owned.process.kill()                       # an external failure of our own spawned wrapper
        wait_until(lambda: owned.poll() is not None, what='wrapper to die')
        h.tick()
        self.assertNotIn(identity, h.s.running)
        self.assertEqual(h.s.pause.holds, {})
        self.assertFalse(pid_alive(pid))
        self.assertTrue(h.s.pause.paused)
        self.assertEqual(h.s.state['attempts'], 1)
        h.control('resume')

    def test_guardian_replacement_boots_paused_and_needs_a_fresh_resume(self):
        h = Harness(self, lanes=2, slots=2)
        _, bystander_file = h.bystander()
        h.tick()
        h.wait_spinning()
        old = h.s
        old_state = h.control('pause')
        paths = h.spins()
        pids = [p for i in h.s.running for p in h.pids(i).values()]
        h.assert_frozen(paths)
        # The guardian tears down the (hung) scheduler's whole owned tree and starts a replacement.
        spy = ResumeSpy(self)
        for owned, _ in list(old.running.values()):
            owned.stop()
        old.lock.close()
        stale_resume = pause.write_request(h.root, 'resume', epoch=h.clock)
        for pid in pids:
            self.assertFalse(pid_alive(pid), pid)
        self.assertEqual(spy.calls, [])
        new = h.scheduler()
        h.s = new
        self.assertTrue(new.pause.paused, 'a replacement must fail closed')
        self.assertNotEqual(new.pause.session, old.pause.session)
        self.assertGreater(new.pause.pause_id, old_state['pause_id'])
        self.assertEqual(new.state['pending'], {})
        for identity in ('a000000001', 'a000000002'):
            self.assertEqual(fixed.read(h.root/'attempts'/identity/'receipt.json')['reason'], 'scheduler_interrupted')
        attempts = new.state['attempts']
        h.tick(n=10, dt=30.)
        self.assertEqual((new.state['attempts'], new.running), (attempts, {}), 'a replacement launched while paused')
        self.assertEqual(pause.read_state(h.root)['last_result'], 'rejected:stale_session')
        self.assertEqual(fixed.read(h.root/pause.REQUEST)['request'], stale_resume['request'])
        state = h.control('resume')
        self.assertEqual(state['last_result'], 'applied')
        h.tick(n=3)
        self.assertGreater(new.state['attempts'], attempts)
        h.wait_spinning()
        before = size(bystander_file)
        wait_until(lambda: size(bystander_file) > before, what='bystander')

    def test_a_carried_stop_blocks_the_replacement_before_any_launch(self):
        def prepare(root):
            (root/pause.LEDGER).write_text(json.dumps(dict(event='stop', paused=False, pause_id=None))+'\n')
        h = Harness(self, lanes=1, slots=1, prepare=prepare)
        h.tick()
        self.assertTrue(h.s.state['terminal'])
        self.assertEqual(h.s.state['blocked'], 'operator_stop')
        self.assertEqual(h.s.state['attempts'], 0)

    def test_torn_ledger_replacement_waits_for_an_operator_even_though_nothing_ran(self):
        def prepare(root):
            (root/pause.LEDGER).write_bytes(b'{"event": "pause", "paused": tru')
        h = Harness(self, lanes=1, slots=1, prepare=prepare)
        h.tick(n=5, dt=10.)
        self.assertEqual((h.s.state['attempts'], h.s.running), (0, {}))
        self.assertTrue(pause.read_state(h.root)['ledger_unreadable'])
        h.control('resume')
        h.tick(n=2)
        self.assertEqual(h.s.state['attempts'], 1)

    def test_resilient_training_cli_exposes_the_commands_and_freezes_the_module(self):
        import resilient_training as launcher
        self.assertIn('resilient_training_pause.py', launcher.SCRIPTS)
        self.assertIn('resilient_training_pause.py', launcher.script_files())
        self.assertIn('resilient_training_pause.py', launcher.script_closure(('resilient_training_scheduler.py',)))
        for mode in pause.CLI_MODES:
            self.assertEqual(launcher.parser().parse_args([mode, '--root', 'x']).mode, mode)
        root = Path(tempfile.mkdtemp(prefix='ach1277-cli-'))
        self.addCleanup(shutil.rmtree, root, True)
        with mock.patch.object(sys, 'argv', ['resilient_training.py', 'pause', '--root', str(root)]):
            with self.assertRaisesRegex(ValueError, 'cannot be paused'):
                launcher.main()
        self.assertEqual(os.listdir(root), [])

    def test_guardian_event_says_whether_a_lapsed_lease_belonged_to_a_paused_scheduler(self):
        import resilient_training_guardian as guardian
        root = Path(tempfile.mkdtemp(prefix='ach1277-guardian-'))
        self.addCleanup(shutil.rmtree, root, True)
        fixed.persist(root/'scheduler-heartbeat.json', dict(pid=10, loop_awake=0., control_state='paused'))
        class Hung:
            def __init__(self, argv, cwd, folder, **kwargs):
                Path(folder).mkdir(parents=True)
                fixed.persist(Path(folder)/'native.json', dict(pid=10))
                self.stopped = False
            def poll(self):
                return None
            def stop(self):
                self.stopped = True
        manifest = {'controls': dict(final_deadline=10**12, lease_seconds=60, scheduler_recoveries=0)}
        with mock.patch.object(guardian.fixed, 'make_awake_clock', return_value=lambda: 1000.), \
                mock.patch.object(guardian.fixed, 'KeepAwake', contextlib.nullcontext):
            self.assertEqual(guardian.guard(root, manifest, 'digest', factory=Hung), 2)
        event = json.loads((root/'guardian-events.jsonl').read_text().splitlines()[0])
        self.assertEqual((event['reason'], event['last_heartbeat_control_state']), ('scheduler_loop_lease', 'paused'))
        # An explicitly paused but live scheduler keeps renewing, so the guardian sees no fault at all.
        beat = dict(pid=10, loop_awake=990., control_state='paused')
        self.assertIsNone(guardian.scheduler_fault(None, beat, 10, now=1000., started=0., lease=60.))


@NEEDS_PATCH
@WINDOWS
class OperatorCommandTests(unittest.TestCase):
    def test_cli_round_trip_against_a_live_scheduler_thread(self):
        h = Harness(self, lanes=1, slots=1, real_time=True)
        stop = threading.Event()
        errors = []
        def drive():
            try:
                while not stop.is_set() and not h.s.tick():
                    time.sleep(.05)
            except BaseException as error:   # surfaced to the test thread
                errors.append(error)
        thread = threading.Thread(target=drive, daemon=True)
        thread.start()
        self.addCleanup(thread.join, 30)
        self.addCleanup(stop.set)
        wait_until(lambda: h.s.running and size(h.root/'attempts'/'a000000001'/'spin.bin') > 5, what='worker')
        wait_until(lambda: (pause.read_state(h.root) or {}).get('state') == 'running', what='state')
        paths = [h.root/'attempts'/'a000000001'/p for p in ('spin.bin', 'child-spin.bin')]
        out = io.StringIO()
        def run(*argv):
            with contextlib.redirect_stdout(out):
                return pause.main(list(argv)+['--root', str(h.root), '--wait-seconds', '15'])
        self.assertEqual(run('pause'), 0)
        self.assertTrue(json.loads(out.getvalue())['state']['paused'])
        h.assert_frozen(paths)
        out.truncate(0), out.seek(0)
        self.assertEqual(run('pause-status'), 0)
        self.assertEqual(json.loads(out.getvalue())['state'], 'paused')
        out.truncate(0), out.seek(0)
        self.assertEqual(run('resume'), 0)
        h.assert_computing(paths)
        out.truncate(0), out.seek(0)
        self.assertEqual(run('stop'), 0)
        wait_until(lambda: h.s.state['terminal'], what='stop')
        self.assertEqual(h.s.state['blocked'], 'operator_stop')
        stop.set()
        thread.join(30)
        self.assertEqual(errors, [])


if __name__ == '__main__':
    unittest.main()
