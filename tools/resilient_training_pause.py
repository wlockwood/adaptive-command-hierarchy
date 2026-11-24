"""Explicit operator pause/resume/stop for FRESH resilient campaigns (ACH-1277).

Design, in one place:

* The scheduler owns every native attempt (an ``OwnedProcess``: a gated wrapper
  plus its native tree, attached to a Windows Job Object or a POSIX session).
  Only the scheduler suspends or resumes them, through the exact handles it
  already holds. Nothing here ever opens a process by a PID taken from a file,
  and a PID found in the owned Job Object is proven to still belong to that
  Job Object (``IsProcessInJob``) before it is touched.
* An operator asks through ``pause-request.json``. The scheduler answers in
  ``pause-state.json`` and appends every decision to ``pause-ledger.jsonl``
  (append-only, fsynced). The ledger, not a status file, is what a replacement
  scheduler reads, so a pause survives guardian recovery: the replacement boots
  paused (fail closed) and launches nothing until an operator resumes it. An
  accepted ``stop`` is equally sticky.
* A request names the scheduler ``session`` it was written for, a unique id and
  a timestamp. A request for another session, an expired request, a replayed
  id, or a resume that names a different ``pause_id`` is rejected and recorded.
* Pause suspends the whole owned tree of every running attempt (all Job Object
  members, re-enumerated until a pass finds nothing new, so a process created
  while we suspend cannot escape) and blocks every new launch. The scheduler
  loop, heartbeat, journal and guardian keep running, so an explicit pause is
  visible as ``control_state: paused`` on a live heartbeat, while a hung
  scheduler still lets its loop lease expire and is recovered by the guardian.
* Pause time is excluded from progress leases and awake allowances by shifting
  the watch's ``last_progress``/``started`` forward by the paused time. Prior
  stall age is therefore preserved, never reset. Absolute cutoffs are wall-clock
  and keep running; budgets already charged stay charged and nothing is refunded.
* Cancellation (``stop``, absolute cutoff, block, scheduler shutdown) terminates
  the owned tree directly. Suspended processes are never resumed first.

POSIX suspension (SIGSTOP/SIGCONT of the wrapper's session) is implemented but
only the Windows Job Object path is exercised by the checked-in tests.
"""
from __future__ import annotations

import argparse
import collections
import ctypes
import json
import os
from pathlib import Path
import signal
import sys
import time
import uuid

import overnight_fixed_training as fixed

FORMAT = 'ach-resilient-pause-v1'
STATE = 'pause-state.json'
REQUEST = 'pause-request.json'
LEDGER = 'pause-ledger.jsonl'
ACTIONS = ('pause', 'resume', 'stop')
CLI_MODES = ACTIONS+('pause-status',)
REQUEST_TTL = 120.       # an unanswered request older than this was abandoned by its operator
STATE_FRESH = 15.        # a state record older than this is not a live scheduler
MAX_PASSES = 50          # bound on tree re-enumeration while suspending


class PauseFault(RuntimeError):
    """Suspension state is uncertain. The scheduler must fail closed (block the campaign)."""


# --------------------------------------------------------------------------- files

def _write_json(path, value):
    path = Path(path)
    temp = path.with_name(path.name+'.'+uuid.uuid4().hex+'.tmp')
    with temp.open('wb') as stream:
        stream.write(fixed.raw(value))
        stream.flush()
        os.fsync(stream.fileno())
    until = time.monotonic()+2.
    while True:
        try:
            os.replace(temp, path)
            return
        except PermissionError:
            if time.monotonic() >= until:
                temp.unlink()
                raise
            time.sleep(.01)


def _read_json(path):
    """A parsed object, or None when the file is absent, torn or briefly locked."""
    until = time.monotonic()+.5
    while True:
        try:
            value = json.loads(Path(path).read_text(encoding='utf-8-sig'))
            return value if isinstance(value, dict) else None
        except (FileNotFoundError, ValueError):
            return None
        except OSError:
            if time.monotonic() >= until:
                return None
            time.sleep(.01)


# --------------------------------------------------------------------------- process-tree suspension

class _Windows:
    """Process-handle suspension. Every call is made on a handle we opened and verified."""
    SUSPEND_RESUME = 0x0800
    QUERY_LIMITED = 0x1000
    STILL_ACTIVE = 259
    NOT_FOUND = 87      # ERROR_INVALID_PARAMETER: no such PID
    MORE_DATA = 234

    def __init__(self):
        from ctypes import wintypes as w
        kernel = ctypes.WinDLL('kernel32', use_last_error=True)
        native = ctypes.WinDLL('ntdll')
        signatures = {
            'OpenProcess': ([w.DWORD, w.BOOL, w.DWORD], w.HANDLE),
            'CloseHandle': ([w.HANDLE], w.BOOL),
            'IsProcessInJob': ([w.HANDLE, w.HANDLE, ctypes.POINTER(w.BOOL)], w.BOOL),
            'QueryInformationJobObject': ([w.HANDLE, ctypes.c_int, ctypes.c_void_p, w.DWORD, ctypes.c_void_p], w.BOOL),
            'GetExitCodeProcess': ([w.HANDLE, ctypes.POINTER(w.DWORD)], w.BOOL),
        }
        for name, (arguments, result) in signatures.items():
            function = getattr(kernel, name)
            function.argtypes, function.restype = arguments, result
        for name in ('NtSuspendProcess', 'NtResumeProcess'):
            function = getattr(native, name)
            function.argtypes, function.restype = [w.HANDLE], ctypes.c_long
        self.w, self.kernel, self.native = w, kernel, native

    def members(self, job):
        """PIDs currently in the Job Object (JobObjectBasicProcessIdList)."""
        count = 64
        width = ctypes.sizeof(ctypes.c_size_t)
        while True:
            size = 8+count*width
            buffer = (ctypes.c_ubyte*size)()
            if self.kernel.QueryInformationJobObject(job, 3, buffer, size, None):
                listed = ctypes.c_uint32.from_buffer(buffer, 4).value
                return [ctypes.c_size_t.from_buffer(buffer, 8+i*width).value for i in range(listed)]
            if ctypes.get_last_error() != self.MORE_DATA or count > 1 << 20:
                raise ctypes.WinError(ctypes.get_last_error())
            count = ctypes.c_uint32.from_buffer(buffer, 0).value+16

    def open_member(self, pid, job):
        """A handle to PID only if it is (still) a member of OUR job; None if it left or was recycled."""
        handle = self.kernel.OpenProcess(self.SUSPEND_RESUME | self.QUERY_LIMITED, False, pid)
        if not handle:
            if ctypes.get_last_error() == self.NOT_FOUND:
                return None
            raise ctypes.WinError(ctypes.get_last_error())
        try:
            inside = self.w.BOOL()
            if not self.kernel.IsProcessInJob(handle, job, ctypes.byref(inside)):
                raise ctypes.WinError(ctypes.get_last_error())
            if not inside.value or not self.alive(handle):
                self.kernel.CloseHandle(handle)
                return None
            return handle
        except BaseException:
            self.kernel.CloseHandle(handle)
            raise

    def alive(self, handle):
        code = self.w.DWORD()
        if not self.kernel.GetExitCodeProcess(handle, ctypes.byref(code)):
            raise ctypes.WinError(ctypes.get_last_error())
        return code.value == self.STILL_ACTIVE

    def suspend(self, handle):
        status = self.native.NtSuspendProcess(handle)
        if status < 0 and self.alive(handle):
            raise OSError('NtSuspendProcess failed, NTSTATUS 0x%08x' % (status & 0xffffffff))

    def resume(self, handle):
        status = self.native.NtResumeProcess(handle)
        if status < 0 and self.alive(handle):
            raise OSError('NtResumeProcess failed, NTSTATUS 0x%08x' % (status & 0xffffffff))

    def close(self, handle):
        self.kernel.CloseHandle(handle)


_WINDOWS = None


def _windows():
    global _WINDOWS
    if _WINDOWS is None:
        _WINDOWS = _Windows()
    return _WINDOWS


class TreeSuspension:
    """Suspend and resume one ``OwnedProcess`` tree, using only handles it already holds.

    Windows: every Job Object member is opened by PID, then PROVEN to belong to
    this job (``IsProcessInJob``) before ``NtSuspendProcess``. The opened handles
    are kept until resume/release, so a recycled PID can never be resumed by
    mistake and each suspension is paired with exactly one resume. POSIX: the
    wrapper was started in its own session, so the process group is the tree
    (a descendant that deliberately leaves its session is not covered).
    """
    def __init__(self, owned):
        process = getattr(owned, 'process', None)
        if process is None or not hasattr(process, 'poll'):
            raise PauseFault('owned attempt exposes no process handle to suspend')
        self.owned, self.process = owned, process
        self.held = {}
        self.suspended = False
        if sys.platform == 'win32':
            job = getattr(owned, 'job', None)
            if job is None or not getattr(job, 'handle', None):
                raise PauseFault('owned attempt has no attached Job Object')
            self.job = job
        elif not hasattr(os, 'killpg'):
            raise PauseFault('process-group suspension is unavailable')

    @property
    def pids(self):
        return sorted(self.held) if sys.platform == 'win32' else ([self.process.pid] if self.suspended else [])

    def suspend(self):
        if self.suspended:
            return
        try:
            if sys.platform == 'win32':
                self._suspend_job()
            elif self.process.poll() is None:
                if os.getpgid(self.process.pid) != self.process.pid:
                    raise PauseFault('owned wrapper is not its own process-group leader')
                os.killpg(self.process.pid, signal.SIGSTOP)
            self.suspended = True
        except BaseException as error:
            try:
                self.resume()
            except BaseException as again:
                # Handles are retained so the caller can retry; never drop a still-suspended process.
                raise PauseFault('partial suspension could not be rolled back: %r (after %r)' % (again, error)) from error
            self.release()
            raise

    def _suspend_job(self):
        api, job = _windows(), self.job.handle
        for _ in range(MAX_PASSES):
            new = 0
            for pid in api.members(job):
                if pid in self.held:
                    continue
                if pid == os.getpid():
                    raise PauseFault('refusing to suspend the scheduler itself')
                handle = api.open_member(pid, job)
                if handle is None:
                    continue
                try:
                    api.suspend(handle)
                except BaseException:
                    api.close(handle)
                    raise
                self.held[pid] = handle
                new += 1
            if not new:   # a pass that finds no unsuspended member: nothing is left to spawn another
                return
        raise PauseFault('owned process tree kept changing while suspending')

    def resume(self):
        problems = []
        if sys.platform == 'win32':
            api = _windows()
            for pid, handle in list(self.held.items()):
                try:
                    api.resume(handle)
                except BaseException as error:
                    problems.append('pid %d: %r' % (pid, error))
                    continue
                api.close(handle)
                del self.held[pid]
        elif self.suspended and self.process.poll() is None:
            try:
                os.killpg(self.process.pid, signal.SIGCONT)
            except ProcessLookupError:
                pass
            except OSError as error:
                problems.append(repr(error))
        if problems:
            raise PauseFault('resume incomplete: '+'; '.join(problems))
        self.suspended = False

    def release(self):
        """Drop OS handles WITHOUT resuming. Cancellation uses this after terminating the tree."""
        if sys.platform == 'win32':
            api = _windows()
            for handle in self.held.values():
                api.close(handle)
            self.held.clear()
        self.suspended = False


# --------------------------------------------------------------------------- scheduler-side controller

def _load_ledger(path):
    """(paused, stopped, highest pause id, unreadable). A torn tail fails closed to paused."""
    paused = stopped = unreadable = False
    highest = 0
    path = Path(path)
    if not path.exists():
        return paused, stopped, highest, unreadable
    lines = path.read_bytes().split(b'\n')
    tail = lines.pop()          # b'' when the file ends with a newline
    for line in lines:
        if not line.strip():
            continue
        try:
            row = json.loads(line)
            paused = bool(row['paused'])
            highest = max(highest, int(row.get('pause_id') or 0))
            stopped = stopped or row.get('event') == 'stop'
            unreadable = False
        except (ValueError, KeyError, TypeError):
            unreadable = True   # only the LAST line decides: a later valid row supersedes
    if tail.strip():
        unreadable = True
    if unreadable:
        paused = True
    return paused, stopped, highest, unreadable


class PauseController:
    """Owned by one ``Scheduler``. All state changes happen in the scheduler thread, in ``service``."""

    def __init__(self, root, clock, *, epoch=time.time, ttl=REQUEST_TTL, factory=TreeSuspension):
        self.root, self.clock, self.epoch, self.ttl = Path(root), clock, epoch, ttl
        self.factory = factory
        self.session = uuid.uuid4().hex
        self.holds = {}                 # attempt id -> TreeSuspension (the exact owned handles)
        self.handled = collections.deque(maxlen=256)
        self.closed = False
        self.last_request = self.last_result = None
        self.explicit_seconds = 0.
        self.paused_epoch = None
        self.published = -1e9
        ledger = self.root/LEDGER
        paused, stopped, highest, self.ledger_unreadable = _load_ledger(ledger)
        if ledger.exists() and ledger.stat().st_size and not ledger.read_bytes().endswith(b'\n'):
            with ledger.open('ab') as stream:        # never glue a new row onto a torn one
                stream.write(b'\n')
        self.max_id = highest
        self.paused = paused
        self.stop_pending = stopped     # an accepted stop survives a scheduler crash
        self.pause_id = 0
        self.mark = self.clock()
        if paused:
            # A replacement scheduler inherits the pause with a pause id the operator can name.
            self.max_id += 1
            self.pause_id = self.max_id
            self.paused_epoch = self.epoch()
        self._append('boot', carried_pause=paused, carried_stop=stopped, ledger_unreadable=self.ledger_unreadable)
        self.publish(force=True)

    # -- properties
    @property
    def launches_blocked(self):
        return self.paused or self.stop_pending

    @property
    def control_state(self):
        return ('stopped' if self.closed else 'stopping' if self.stop_pending
                else 'paused' if self.paused else 'running')

    def snapshot(self):
        return dict(paused=self.paused, control_state=self.control_state, pause_id=self.pause_id or None,
                    session=self.session, explicit_paused_seconds=round(self.explicit_seconds, 3),
                    held_attempts=sorted(self.holds), launches_blocked=self.launches_blocked,
                    last_request=self.last_request, last_result=self.last_result, deadlines_extended=False)

    # -- durable record
    def _append(self, event, **fields):
        row = dict(format=FORMAT, event=event, session=self.session, pid=os.getpid(), utc=fixed.stamp(),
                   epoch=self.epoch(), paused=self.paused, pause_id=self.pause_id or None,
                   deadlines_extended=False, **fields)
        with (self.root/LEDGER).open('ab') as stream:
            stream.write(json.dumps(row, sort_keys=True, allow_nan=False).encode()+b'\n')
            stream.flush()
            os.fsync(stream.fileno())

    def publish(self, force=False):
        now = self.clock()
        if not force and now-self.published < 1.:
            return
        self.published = now
        _write_json(self.root/STATE, dict(format=FORMAT, state=self.control_state, scheduler_pid=os.getpid(),
            paused_since_epoch=self.paused_epoch if self.paused else None, ledger_unreadable=self.ledger_unreadable,
            utc=fixed.stamp(), utc_epoch=self.epoch(), **self.snapshot()))

    # -- scheduler hooks
    def service(self, running):
        """Apply at most one operator request, credit pause time, publish. ``running``: id -> (owned, watch)."""
        if self.closed:
            return
        self._reconcile(running)
        request = _read_json(self.root/REQUEST)
        if request is not None:
            self._handle(request, running)
        self._account(running)
        self.publish()

    def forget(self, identity, reason=None):
        """The attempt was stopped/finished. Release handles; NEVER resume a tree that is being cancelled."""
        hold = self.holds.pop(identity, None)
        if hold is not None:
            try:
                if reason:
                    self._append('terminated_while_suspended', attempt=identity, reason=reason, resumed_compute=False)
            finally:
                hold.release()

    def close(self):
        if self.closed:
            return
        for identity in list(self.holds):
            self.forget(identity)
        self.closed = True
        try:
            self.publish(force=True)
        except OSError:
            pass

    # -- internals
    def _reconcile(self, running):
        for identity, hold in list(self.holds.items()):
            entry = running.get(identity)
            if entry is None or entry[0] is not hold.owned:
                self.forget(identity)

    def _account(self, running):
        now = self.clock()
        elapsed = max(0., now-self.mark)
        self.mark = now
        if not self.paused:
            return
        self.explicit_seconds += elapsed
        for _, watch in running.values():
            watch.account_pause()

    def _finish(self, request_id, event, result, **fields):
        self.last_request, self.last_result = request_id, result
        self._append(event, request=request_id, result=result, **fields)
        self.publish(force=True)

    def _stale(self, request):
        if request.get('format') != FORMAT:
            return 'unsupported_format'
        if request.get('action') not in ACTIONS:
            return 'invalid_action'
        if request.get('session') != self.session:
            return 'stale_session'
        stamp = request.get('requested_epoch')
        if type(stamp) not in (int, float) or stamp != stamp:
            return 'invalid_timestamp'
        age = self.epoch()-stamp
        if age > self.ttl:
            return 'expired_request'
        if age < -30.:
            return 'future_request'
        return None

    def _handle(self, request, running):
        request_id = request.get('request')
        if not isinstance(request_id, str) or not request_id or request_id in self.handled:
            return
        self.handled.append(request_id)
        action = request.get('action')
        reason = self._stale(request)
        if reason:
            return self._finish(request_id, 'rejected', 'rejected:'+reason, action=action)
        if action == 'stop':
            self.stop_pending = True
            return self._finish(request_id, 'stop', 'applied', action=action, resumed_compute=False,
                                held_attempts=sorted(self.holds))
        if action == 'pause':
            return self._pause(request_id, running)
        if self.paused and request.get('pause_id') != self.pause_id:
            return self._finish(request_id, 'rejected', 'rejected:stale_pause_id', action=action)
        return self._resume(request_id, running)

    def _pause(self, request_id, running):
        if self.paused:
            return self._finish(request_id, 'noop', 'noop:already_paused', action='pause')
        if self.stop_pending:
            return self._finish(request_id, 'rejected', 'rejected:stopping', action='pause')
        self.max_id += 1
        self.paused, self.pause_id = True, self.max_id
        self.mark, self.paused_epoch = self.clock(), self.epoch()
        self._append('pause_begin', request=request_id)       # intent is durable BEFORE any suspension
        holds = {}
        try:
            for identity, (owned, watch) in running.items():
                watch.set_paused(True)                         # mark first: suspension latency is excluded
                holds[identity] = hold = self.factory(owned)
                hold.suspend()
        except Exception as error:
            problems = []
            for hold in holds.values():
                try:
                    hold.resume()
                except Exception as again:
                    problems.append(repr(again))
                hold.release()
            for _, watch in running.values():
                watch.set_paused(False)
            self.paused, self.pause_id, self.paused_epoch = False, 0, None
            if problems:
                self._append('pause_failed', request=request_id, error=repr(error), rollback_errors=problems)
                raise PauseFault('pause failed (%r) and rollback was incomplete: %s' % (error, problems)) from error
            return self._finish(request_id, 'pause_failed', 'failed:'+repr(error), action='pause')
        self.holds.update(holds)
        self._finish(request_id, 'pause', 'applied', action='pause', attempts=sorted(holds),
                     processes={identity: hold.pids for identity, hold in holds.items()})

    def _resume(self, request_id, running):
        if not self.paused:
            return self._finish(request_id, 'noop', 'noop:not_paused', action='resume')
        self._account(running)
        for identity, hold in list(self.holds.items()):
            entry = running.get(identity)
            if entry is None or entry[0] is not hold.owned:
                self.forget(identity)
                continue
            try:
                hold.resume()
            except Exception as error:
                raise PauseFault('resume of attempt %s failed: %r' % (identity, error)) from error
            hold.release()
            del self.holds[identity]
        for _, watch in running.values():
            watch.set_paused(False)
        attempts = sorted(running)
        self.paused, self.pause_id, self.paused_epoch = False, 0, None
        self._finish(request_id, 'resume', 'applied', action='resume', attempts=attempts,
                     explicit_paused_seconds=round(self.explicit_seconds, 3))


# --------------------------------------------------------------------------- operator side

def read_state(root):
    return _read_json(Path(root)/STATE)


def write_request(root, action, *, pause_id=None, epoch=time.time):
    """Write one control request for the live scheduler session named in ``pause-state.json``.

    Refuses campaigns without the pause protocol (prepared before ACH-1277) and
    states that are not fresh. It never opens, signals or enumerates a process.
    """
    if action not in ACTIONS:
        raise ValueError('invalid resilient control action')
    root = Path(root)
    state = read_state(root)
    if state is None or state.get('format') != FORMAT:
        raise ValueError('no pause-capable scheduler here; campaigns prepared before ACH-1277 '
                         'cannot be paused and need a new package')
    stamp = state.get('utc_epoch')
    if (state.get('state') not in ('running', 'paused') or type(stamp) not in (int, float)
            or not 0 <= epoch()-stamp < STATE_FRESH):
        raise ValueError('no live scheduler; pause/resume requires a running campaign')
    request = dict(format=FORMAT, session=state['session'], request=uuid.uuid4().hex, action=action,
                   requested_epoch=epoch(),
                   pause_id=(pause_id if pause_id is not None else state.get('pause_id')) if action == 'resume' else None)
    _write_json(root/REQUEST, request)
    return request


def request_control(root, action, wait_seconds=10., *, pause_id=None, epoch=time.time, sleep=time.sleep):
    """Ask the live scheduler of ``root`` to pause, resume or stop, and wait for its acknowledgement."""
    request = write_request(root, action, pause_id=pause_id, epoch=epoch)
    if wait_seconds == 0:
        return dict(requested=action, acknowledged=False, request=request['request'])
    until = time.monotonic()+wait_seconds
    while time.monotonic() < until:
        current = read_state(root)
        if current is not None and current.get('session') == request['session']:
            if current.get('last_request') == request['request']:
                return dict(requested=action, acknowledged=True, request=request['request'],
                            result=current['last_result'], state=current)
            if current.get('state') == 'stopped':
                raise ValueError('scheduler stopped before acknowledging the request')
        elif current is not None:
            raise ValueError('scheduler session changed before acknowledging the request; re-read '+STATE)
        sleep(.05)
    raise ValueError('control request not acknowledged; inspect '+STATE+' before assuming the campaign paused')


def command(args):
    """CLI body shared by ``resilient_training.py pause|resume|stop|pause-status`` and ``__main__``."""
    root = Path(args.root).resolve()
    if args.mode == 'pause-status':
        state = read_state(root)
        if state is None:
            raise ValueError('no pause-state.json; this campaign has no operator pause control')
        state['age_seconds'] = round(time.time()-state['utc_epoch'], 3)
        print(json.dumps(state, indent=2, sort_keys=True))
        return 0
    result = request_control(root, args.mode, args.wait_seconds)
    print(json.dumps(result, indent=2, sort_keys=True))
    return 0 if result['acknowledged'] and result['result'].split(':')[0] in ('applied', 'noop') else 1


def add_parsers(sub):
    for name, text in (('pause', 'suspend every owned native attempt and block new launches'),
                       ('resume', 'resume exactly the attempts this scheduler session paused'),
                       ('stop', 'cancel the campaign (terminal); owned trees are killed, never resumed first'),
                       ('pause-status', 'print pause-state.json')):
        item = sub.add_parser(name, help=text)
        item.add_argument('--root', type=Path, required=True)
        item.add_argument('--wait-seconds', type=float, default=15.)


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    add_parsers(parser.add_subparsers(dest='mode', required=True))
    try:
        return command(parser.parse_args(argv))
    except (ValueError, OSError) as error:
        print('resilient pause control refused: '+str(error), file=sys.stderr)
        return 1


if __name__ == '__main__':
    raise SystemExit(main())
