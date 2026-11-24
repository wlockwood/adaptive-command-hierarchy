"""Owned child execution with deadlines, byte/free-space caps and tree-terminal proof.

`OwnedRunner` reuses `resilient_training_process.OwnedProcess` (gated activation
wrapper plus a Windows Job Object): the command cannot run before the tree is
attached and `stop()` returns only once the owned tree is empty or raises.
`FunctionRunner` runs in-process handlers with the same result contract and is
used only by tests/`fake-run --inline`; it owns nothing and never forks.
"""
import threading
import time
from pathlib import Path

from .clock import awake_clock


def _result(status, folder, started, returncode=None, terminal=True, awake=0., reason=None):
    result = dict(status=status, folder=str(folder), started=started, returncode=returncode,
                  tree_terminal=terminal, awake_seconds=round(awake, 3))
    if reason:
        result['reason'] = reason
    return result


class OwnedRunner:
    owns_process_trees = True

    def __init__(self, wall=time.time, awake=None, sleep=time.sleep, poll_seconds=0.05):
        self.wall, self.awake, self.sleep, self.poll_seconds = wall, awake, sleep, poll_seconds
        self.launches = []
        self.lock = threading.Lock()

    def run(self, argv, folder, *, cwd, env=None, wall_deadline, awake_seconds, byte_limit, measure,
            min_free_bytes, free_bytes, abort=None, before_launch=None, on_launch=None):
        from resilient_training_process import OwnedProcess
        folder = Path(folder)
        if self.wall() >= wall_deadline:
            return _result('not_started_deadline', folder, False)
        if before_launch:
            before_launch()  # durable launch intent; may itself span the cutoff
        if self.wall() >= wall_deadline:
            return _result('not_started_deadline', folder, False)
        awake = self.awake or awake_clock()
        with self.lock:
            self.launches.append(list(argv))
        try:
            owned = OwnedProcess(argv, cwd, folder, env=env, deadline=wall_deadline)
        except TimeoutError:
            return _result('not_started_deadline', folder, False)
        except BaseException as error:
            return _result('launch_error', folder, False, terminal=False, reason=repr(error)[:300])
        status, reason, started = None, None, awake()
        try:
            if on_launch:
                on_launch(owned.process.pid)
            while owned.poll() is None and status is None:
                if abort is not None and abort.is_set():
                    status = 'aborted'
                elif self.wall() >= wall_deadline:
                    status = 'deadline'
                elif awake() - started >= awake_seconds:
                    status = 'awake_allowance'
                elif measure() > byte_limit:
                    status = 'byte_cap'
                elif free_bytes() < min_free_bytes:
                    status = 'free_space'
                else:
                    self.sleep(self.poll_seconds)
        except BaseException as error:  # guard/journal failure while the child is alive
            status, reason = 'monitor_error', repr(error)[:300]
        used = awake() - started
        try:
            owned.stop()  # terminates and proves the whole owned tree is gone
            terminal = owned.cleaned
        except BaseException as error:
            terminal, reason = False, (reason or '') + ' cleanup:' + repr(error)[:200]
            status = status or 'cleanup_unknown'
        code = owned.process.returncode
        if status is None:
            status = 'exited' if code == 0 else 'failed'
            if measure() > byte_limit:
                status = 'byte_cap'
        return _result(status, folder, True, code, terminal, used, reason)


class FunctionRunner:
    """Test double with the OwnedRunner result contract. handler(argv, folder, abort) -> (code, stdout_text)."""
    owns_process_trees = False

    def __init__(self, handler, wall=time.time):
        self.handler, self.wall = handler, wall
        self.launches = []
        self.lock = threading.Lock()

    def run(self, argv, folder, *, cwd=None, env=None, wall_deadline, awake_seconds=None, byte_limit, measure,
            min_free_bytes, free_bytes, abort=None, before_launch=None, on_launch=None):
        folder = Path(folder)
        if self.wall() >= wall_deadline:
            return _result('not_started_deadline', folder, False)
        if before_launch:
            before_launch()
        if self.wall() >= wall_deadline:
            return _result('not_started_deadline', folder, False)
        folder.mkdir(parents=True, exist_ok=False)
        with self.lock:
            self.launches.append(list(argv))
        if on_launch:
            on_launch(0)
        try:
            code, text = self.handler(list(argv), folder, abort)
        except BaseException as error:
            code, text = 1, repr(error)
        (folder / 'stdout.log').write_text(text if isinstance(text, str) else '', encoding='utf-8')
        status = 'exited' if code == 0 else 'failed'
        if abort is not None and abort.is_set() and code != 0:
            status = 'aborted'
        if measure() > byte_limit:
            status = 'byte_cap'
        return _result(status, folder, True, code)
