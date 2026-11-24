"""Owned, gated process trees: a child cannot execute native work before attachment."""
from __future__ import annotations

import ctypes
import os
from pathlib import Path
import subprocess
import sys
import time

from overnight_fixed_training import persist, read, stamp


def loop_lease_expired(heartbeat, now, lease):
    value = heartbeat.get('loop_awake')
    return type(value) not in (int, float) or not 0 <= now-value <= lease


def creation_identity(handle):
    from ctypes import wintypes as w
    kernel = ctypes.WinDLL('kernel32', use_last_error=True)
    kernel.GetProcessTimes.argtypes = [w.HANDLE]+[ctypes.POINTER(w.FILETIME)]*4
    kernel.GetProcessTimes.restype = w.BOOL
    values = [w.FILETIME() for _ in range(4)]
    if not kernel.GetProcessTimes(handle, *(ctypes.byref(value) for value in values)):
        raise ctypes.WinError(ctypes.get_last_error())
    return (values[0].dwHighDateTime << 32) | values[0].dwLowDateTime


class WindowsJob:
    def __init__(self, process):
        from ctypes import wintypes as w

        class Basic(ctypes.Structure):
            _fields_ = [('user', ctypes.c_int64), ('job', ctypes.c_int64), ('flags', w.DWORD),
                        ('minimum', ctypes.c_size_t), ('maximum', ctypes.c_size_t),
                        ('active_limit', w.DWORD), ('affinity', ctypes.c_size_t),
                        ('priority', w.DWORD), ('scheduling', w.DWORD)]

        class IO(ctypes.Structure):
            _fields_ = [(name, ctypes.c_uint64) for name in
                        ('read_ops', 'write_ops', 'other_ops', 'read_bytes', 'write_bytes', 'other_bytes')]

        class Extended(ctypes.Structure):
            _fields_ = [('basic', Basic), ('io', IO), ('process_memory', ctypes.c_size_t),
                        ('job_memory', ctypes.c_size_t), ('peak_process', ctypes.c_size_t),
                        ('peak_job', ctypes.c_size_t)]

        self.kernel = ctypes.WinDLL('kernel32', use_last_error=True)
        signatures = {
            'CreateJobObjectW': ([ctypes.c_void_p, w.LPCWSTR], w.HANDLE),
            'SetInformationJobObject': ([w.HANDLE, ctypes.c_int, ctypes.c_void_p, w.DWORD], w.BOOL),
            'AssignProcessToJobObject': ([w.HANDLE, w.HANDLE], w.BOOL),
            'TerminateJobObject': ([w.HANDLE, w.UINT], w.BOOL),
            'QueryInformationJobObject': ([w.HANDLE, ctypes.c_int, ctypes.c_void_p, w.DWORD, ctypes.c_void_p], w.BOOL),
            'CloseHandle': ([w.HANDLE], w.BOOL),
        }
        for name, (args, result) in signatures.items():
            function = getattr(self.kernel, name)
            function.argtypes, function.restype = args, result
        self.handle = self.kernel.CreateJobObjectW(None, None)
        if not self.handle:
            raise ctypes.WinError(ctypes.get_last_error())
        limits = Extended()
        limits.basic.flags = 0x2000  # JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE
        try:
            if (not self.kernel.SetInformationJobObject(self.handle, 9, ctypes.byref(limits), ctypes.sizeof(limits))
                    or not self.kernel.AssignProcessToJobObject(self.handle, int(process._handle))):
                raise ctypes.WinError(ctypes.get_last_error())
        except BaseException:
            self.close()
            raise

    def active(self):
        # JOBOBJECT_BASIC_ACCOUNTING_INFORMATION: four LARGE_INTEGERs, four DWORDs.
        buffer = (ctypes.c_ubyte * 48)()
        if not self.kernel.QueryInformationJobObject(self.handle, 1, buffer, 48, None):
            raise ctypes.WinError(ctypes.get_last_error())
        return ctypes.c_uint32.from_buffer(buffer, 40).value

    def terminate(self):
        if not self.kernel.TerminateJobObject(self.handle, 1):
            raise ctypes.WinError(ctypes.get_last_error())

    def close(self):
        if self.handle:
            self.kernel.CloseHandle(self.handle)
            self.handle = None


class OwnedProcess:
    def __init__(self, argv, cwd, folder, env=None, deadline=None, wrapper=None):
        self.folder = Path(folder)
        self.folder.mkdir(parents=True, exist_ok=False)
        self.process = self.job = None
        self.cleaned = False
        self.cleanup_error = None
        self.stdout = self.stderr = None
        persist(self.folder/'command.json', dict(argv=[str(a) for a in argv], cwd=str(cwd), deadline=deadline))
        try:
            self.stdout = (self.folder/'stdout.log').open('xb')
            self.stderr = (self.folder/'stderr.log').open('xb')
            self.process = subprocess.Popen(
                [sys.executable, '-B', str(Path(wrapper or __file__).resolve()), '_child', str(self.folder.resolve())],
                cwd=cwd, stdin=subprocess.DEVNULL, stdout=self.stdout, stderr=self.stderr,
                env=env, creationflags=getattr(subprocess, 'CREATE_NO_WINDOW', 0),
                start_new_session=sys.platform != 'win32')
            if sys.platform == 'win32':
                self.job = WindowsJob(self.process)
            persist(self.folder/'owned.json', dict(pid=self.process.pid, utc=stamp(), tree_attached=True))
            if deadline is not None and time.time() >= deadline:
                raise TimeoutError('absolute deadline crossed during owned launch')
            # This is the only permission for the wrapper to start its command.
            (self.folder/'activate').write_bytes(b'owned\n')
        except BaseException:
            self.stop()
            raise

    def poll(self):
        return self.process.poll()

    def stop(self):
        if self.cleaned:
            return
        if self.cleanup_error:
            raise RuntimeError('owned process tree cleanup unknown: '+self.cleanup_error)
        try:
            if self.job:
                self.job.terminate()
                deadline = time.monotonic()+10
                while self.job.active():
                    if time.monotonic() >= deadline:
                        raise RuntimeError('owned process tree cleanup unknown; refusing replacement')
                    time.sleep(.02)
            elif self.process and self.process.poll() is None:
                if sys.platform != 'win32':
                    import signal
                    os.killpg(self.process.pid, signal.SIGKILL)
                else:
                    self.process.kill()  # activation was never granted if attachment failed
            if self.process:
                self.process.wait(timeout=10)
            self.cleaned = True
        except BaseException as error:
            self.cleanup_error = repr(error)
            raise
        finally:
            if self.job:
                self.job.close()
            if self.stdout:
                self.stdout.close()
            if self.stderr:
                self.stderr.close()


def child(folder):
    folder = Path(folder)
    deadline = time.monotonic()+120
    while not (folder/'activate').exists():
        if time.monotonic() >= deadline:
            return 124
        time.sleep(.02)
    command = read(folder/'command.json')
    if command.get('deadline') is not None and time.time() >= command['deadline']:
        return 124
    process = subprocess.Popen(command['argv'], cwd=command['cwd'], stdin=subprocess.DEVNULL,
                               creationflags=getattr(subprocess, 'CREATE_NO_WINDOW', 0))
    identity = dict(pid=process.pid, argv=command['argv'], utc=stamp())
    if sys.platform == 'win32':
        identity['creation_filetime'] = creation_identity(int(process._handle))
    persist(folder/'native.json', identity)
    returncode = process.wait()
    persist(folder/'exit.json', dict(returncode=returncode, utc=stamp()))
    return returncode if 0 <= returncode <= 255 else 1


if __name__ == '__main__':
    if len(sys.argv) == 3 and sys.argv[1] == '_child':
        raise SystemExit(child(sys.argv[2]))
    raise SystemExit('internal owned-process wrapper')
