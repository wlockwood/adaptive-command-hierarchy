"""External fault controls for fresh verification children, with exact Windows identity checks."""
import ctypes
from pathlib import Path
import sys

from resilient_training_process import creation_identity


def open_verified(record):
    from ctypes import wintypes as w
    kernel = ctypes.WinDLL('kernel32', use_last_error=True)
    kernel.OpenProcess.argtypes = [w.DWORD, w.BOOL, w.DWORD]
    kernel.OpenProcess.restype = w.HANDLE
    kernel.CloseHandle.argtypes = [w.HANDLE]
    kernel.QueryFullProcessImageNameW.argtypes = [w.HANDLE, w.DWORD, w.LPWSTR, ctypes.POINTER(w.DWORD)]
    kernel.QueryFullProcessImageNameW.restype = w.BOOL
    handle = kernel.OpenProcess(0x1000 | 0x100000 | 1, False, record['pid'])
    if not handle:
        raise ProcessLookupError(record['pid'])
    try:
        if creation_identity(handle) != record['creation_filetime']:
            raise ValueError('verification PID was reused')
        buffer, size = ctypes.create_unicode_buffer(32768), w.DWORD(32768)
        if not kernel.QueryFullProcessImageNameW(handle, 0, buffer, ctypes.byref(size)):
            raise ctypes.WinError(ctypes.get_last_error())
        if Path(buffer.value).resolve() != Path(record['argv'][0]).resolve():
            raise ValueError('verification process image differs')
        return kernel, handle
    except BaseException:
        kernel.CloseHandle(handle)
        raise


def terminate_verified(record):
    from ctypes import wintypes as w
    kernel, handle = open_verified(record)
    try:
        kernel.TerminateProcess.argtypes = [w.HANDLE, w.UINT]
        kernel.TerminateProcess.restype = w.BOOL
        kernel.WaitForSingleObject.argtypes = [w.HANDLE, w.DWORD]
        kernel.WaitForSingleObject.restype = w.DWORD
        if not kernel.TerminateProcess(handle, 239):
            raise ctypes.WinError(ctypes.get_last_error())
        if kernel.WaitForSingleObject(handle, 10000) != 0:
            raise RuntimeError('verification termination did not complete')
    finally:
        kernel.CloseHandle(handle)


def suspend_verified(record):
    """Suspend only threads whose owner PID matches the verified, held process."""
    from ctypes import wintypes as w
    kernel, process = open_verified(record)
    class Entry(ctypes.Structure):
        _fields_ = [('size', w.DWORD), ('usage', w.DWORD), ('thread', w.DWORD), ('owner', w.DWORD),
                    ('priority', w.LONG), ('delta', w.LONG), ('flags', w.DWORD)]
    kernel.CreateToolhelp32Snapshot.argtypes = [w.DWORD, w.DWORD]
    kernel.CreateToolhelp32Snapshot.restype = w.HANDLE
    kernel.Thread32First.argtypes = kernel.Thread32Next.argtypes = [w.HANDLE, ctypes.POINTER(Entry)]
    kernel.Thread32First.restype = kernel.Thread32Next.restype = w.BOOL
    kernel.OpenThread.argtypes = [w.DWORD, w.BOOL, w.DWORD]
    kernel.OpenThread.restype = w.HANDLE
    kernel.SuspendThread.argtypes = [w.HANDLE]
    kernel.SuspendThread.restype = w.DWORD
    snapshot = kernel.CreateToolhelp32Snapshot(4, 0)
    suspended = 0
    try:
        if snapshot == ctypes.c_void_p(-1).value:
            raise ctypes.WinError(ctypes.get_last_error())
        entry = Entry()
        entry.size = ctypes.sizeof(entry)
        valid = kernel.Thread32First(snapshot, ctypes.byref(entry))
        while valid:
            if entry.owner == record['pid']:
                thread = kernel.OpenThread(2, False, entry.thread)
                if not thread:
                    raise ctypes.WinError(ctypes.get_last_error())
                try:
                    if kernel.SuspendThread(thread) == 0xffffffff:
                        raise ctypes.WinError(ctypes.get_last_error())
                    suspended += 1
                finally:
                    kernel.CloseHandle(thread)
            valid = kernel.Thread32Next(snapshot, ctypes.byref(entry))
        if not suspended:
            raise ProcessLookupError('verification process exited before suspension')
        return suspended
    finally:
        if snapshot and snapshot != ctypes.c_void_p(-1).value:
            kernel.CloseHandle(snapshot)
        kernel.CloseHandle(process)
