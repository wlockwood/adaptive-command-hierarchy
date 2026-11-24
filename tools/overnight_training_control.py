"""Live control for the supervisor's owned, in-process PPO trainer workers.

Requests never open a process by PID. Only the controller's original Popen handle
may suspend/resume the trainer; no retry, launch or deadline extension is implied.
"""
import json
import os
from pathlib import Path
import signal
import sys
import threading
import time
import uuid


def publish(path, value):
    # Lazy import also works when the canonical runtime runs as __main__.
    from overnight_fixed_training import persist
    persist(path, value)


def read_json(path):
    until=time.monotonic()+1.
    while True:
        try:return json.loads(Path(path).read_text(encoding='utf-8-sig'))
        except OSError as error:
            code=getattr(error,'winerror',None)
            transient=(code in (5,32,33) or (sys.platform=='win32' and code is None and error.errno==13))
            if not transient or time.monotonic()>=until:raise
            time.sleep(.025)


class OwnedSuspension:
    """Suspend every thread of this exact owned process, retaining its memory.

    PPO/native workers are threads in ach-train. Parallel final evaluation jobs
    are registered individually with TrainingControl using their owned handles.
    """
    def __init__(self, process, clock=None):
        self.process = process
        self.paused = False
        self.clock=clock or time.monotonic
        self.pause_started=None
        self.pause_total=0.
        if sys.platform == 'win32':
            import ctypes
            native = ctypes.WinDLL('ntdll')
            self.suspend = native.NtSuspendProcess
            self.resume = native.NtResumeProcess
            for function in (self.suspend, self.resume):
                function.argtypes = [ctypes.c_void_p]
                function.restype = ctypes.c_long

    def set_paused(self, paused):
        if paused == self.paused: return
        if self.process.poll() is not None:return
        if sys.platform == 'win32':
            status = (self.suspend if paused else self.resume)(int(self.process._handle))
            if status < 0:
                if self.process.poll() is not None:return
                raise OSError('owned trainer suspension failed, NTSTATUS 0x%08x' % (status & 0xffffffff))
        else:
            try:os.kill(self.process.pid, signal.SIGSTOP if paused else signal.SIGCONT)
            except ProcessLookupError:
                if self.process.poll() is not None:return
                raise
        if paused:self.pause_started=self.clock()
        else:
            self.pause_total+=self.clock()-self.pause_started
            self.pause_started=None
        self.paused = paused

    def paused_seconds(self):
        return self.pause_total+(self.clock()-self.pause_started if self.paused else 0.)


class TrainingCancelled(RuntimeError):
    pass


class TrainingControl:
    def __init__(self, root, ledger, watch):
        self.root = Path(root)
        self.ledger = ledger
        self.watch = watch
        self.session = uuid.uuid4().hex
        self.request = None
        self.state = 'running'
        self.paused=False
        self.children={}
        self.lock=threading.RLock()
        self.error=None
        self.cancelled=False
        self.publish()

    def publish(self):
        publish(self.root/'control-state.json', dict(session=self.session, state=self.state,
                request=self.request, controller_pid=os.getpid(), utc_epoch=time.time(),
                explicit_paused_seconds=round(self.watch.explicit_paused_seconds, 3),
                deadlines_extended=False))

    def _poll(self):
        if self.cancelled:raise TrainingCancelled('supervisor cancelled remaining owned work')
        if self.error is not None:raise RuntimeError('training control failed') from self.error
        try: request = read_json(self.root/'control-request.json')
        except FileNotFoundError: request = {}
        if request.get('session') == self.session and request.get('request') != self.request:
            action = request.get('action')
            if action not in ('pause', 'resume'): raise ValueError('invalid training control action')
            try:
                for suspension in self.children.values():
                    process=getattr(suspension,'process',None)
                    if process is None or process.poll() is None:suspension.set_paused(action=='pause')
            except BaseException as error:
                self.error=error
                raise
            self.paused=action=='pause'
            self.watch.set_training_paused(self.paused)
            self.request = request['request']
            self.ledger.append('training_control', action=action, request=self.request, session=self.session,
                               deadlines_extended=False)
        self.state = 'paused' if self.paused else 'running'
        self.publish()

    def poll(self, suspension=None):
        with self.lock:
            if suspension is not None:
                self.children[id(suspension)]=suspension
                if self.paused:suspension.set_paused(True)
            self._poll()

    def start_process(self, create):
        with self.lock:
            self._poll()
            if self.paused:return None
            process=create()
            if process is not None:
                try:
                    if process.poll() is None:
                        self.children[process.pid]=OwnedSuspension(process,self.watch.clock)
                except BaseException:
                    # The caller has not received this handle yet. Clean it up
                    # here if registration fails, before it can become orphaned.
                    if process.poll() is None:
                        try:process.kill()
                        except OSError:
                            if process.poll() is None:raise
                    process.wait(timeout=5)
                    raise
            return process

    def suspension(self, process):
        with self.lock:return self.children.get(process.pid)

    def unregister(self, process):
        with self.lock:
            if process is not None:self.children.pop(process.pid,None)
            self.publish()

    def cancel(self):
        """Stop owned handles before an executor waits; never resume suspended work."""
        with self.lock:
            self.cancelled=True
            self.state='cancelling'
            errors=[]
            # Prevent process creation under this same lock before signalling
            # every registered process. Workers perform their normal wait/job
            # cleanup; waiting here would deadlock their unregister operation.
            for suspension in self.children.values():
                process=getattr(suspension,'process',None)
                if process is not None and process.poll() is None:
                    try:process.kill()
                    except OSError as error:
                        if process.poll() is None:errors.append(repr(error))
            self.ledger.append('cancel_requested',session=self.session,termination_errors=errors,
                               resumed_compute=False)
            self.publish()

    def close(self):
        with self.lock:
            self.watch.set_training_paused(False)
            self.state = 'stopped'
            self.publish()


def request_control(root, action, wait_seconds=10):
    if action not in ('pause', 'resume'): raise ValueError('invalid training control action')
    root = Path(root)
    try: state = read_json(root/'control-state.json')
    except FileNotFoundError as error:
        raise ValueError('no active pause-capable controller; stopped or legacy runs need a new continuation package') from error
    if state.get('state') not in ('running', 'paused') or not 0 <= time.time()-state['utc_epoch'] < 15:
        raise ValueError('no active training attempt; pause/resume requires a live supervisor')
    request = dict(session=state['session'], request=uuid.uuid4().hex, action=action)
    publish(root/'control-request.json', request)
    if wait_seconds == 0: return dict(requested=action, acknowledged=False, **request)
    until = time.monotonic()+wait_seconds
    while time.monotonic() < until:
        state = read_json(root/'control-state.json')
        if state.get('session') != request['session'] or state.get('state') == 'stopped':
            raise ValueError('controller stopped before acknowledging request')
        if state.get('request') == request['request']:
            return dict(requested=action, acknowledged=True, **state)
        time.sleep(.1)
    raise ValueError('control request not acknowledged; inspect control-state.json before assuming training paused')
