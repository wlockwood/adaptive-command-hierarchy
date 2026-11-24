"""NTFS streams and handle-bound retirement for the ACH relocation tool."""
from __future__ import annotations

import ctypes
from functools import lru_cache
import hashlib
import os
from pathlib import Path
import threading

_buffers=threading.local()


def normal(value):
    value = os.fspath(value)
    for prefix in ('\\\\?\\', '\\??\\'):
        if value.startswith(prefix):
            value = value[len(prefix):]
    return os.path.normcase(os.path.normpath(value))


def extended(path):
    value = os.path.abspath(path)
    return value if value.startswith('\\\\?\\') else '\\\\?\\'+value


@lru_cache(maxsize=1)
def api():
    from ctypes import wintypes as w
    kernel = ctypes.WinDLL('kernel32', use_last_error=True)
    signatures = {
        'CreateFileW': ([w.LPCWSTR,w.DWORD,w.DWORD,ctypes.c_void_p,w.DWORD,w.DWORD,w.HANDLE], w.HANDLE),
        'CloseHandle': ([w.HANDLE],w.BOOL),
        'ReadFile': ([w.HANDLE,ctypes.c_void_p,w.DWORD,ctypes.POINTER(w.DWORD),ctypes.c_void_p],w.BOOL),
        'GetFinalPathNameByHandleW': ([w.HANDLE,w.LPWSTR,w.DWORD,w.DWORD],w.DWORD),
        'GetFileInformationByHandleEx': ([w.HANDLE,ctypes.c_int,ctypes.c_void_p,w.DWORD],w.BOOL),
        'SetFileInformationByHandle': ([w.HANDLE,ctypes.c_int,ctypes.c_void_p,w.DWORD],w.BOOL),
        'FindFirstStreamW': ([w.LPCWSTR,ctypes.c_int,ctypes.c_void_p,w.DWORD],w.HANDLE),
        'FindNextStreamW': ([w.HANDLE,ctypes.c_void_p],w.BOOL),
        'FindClose': ([w.HANDLE],w.BOOL),
        'CopyFileW': ([w.LPCWSTR,w.LPCWSTR,w.BOOL],w.BOOL),
    }
    for name,(arguments,result) in signatures.items():
        function=getattr(kernel,name)
        function.argtypes,function.restype=arguments,result
    return kernel


def named_streams(path):
    if os.name != 'nt':
        return []
    class Stream(ctypes.Structure):
        _fields_=[('size',ctypes.c_longlong),('name',ctypes.c_wchar*296)]
    kernel,data=api(),Stream()
    handle=kernel.FindFirstStreamW(extended(path),0,ctypes.byref(data),0)
    if handle == ctypes.c_void_p(-1).value:
        error=ctypes.get_last_error()
        if error == 38:
            return []
        raise ctypes.WinError(error)
    values=[]
    try:
        while True:
            if data.name != '::$DATA':
                values.append(data.name)
            if not kernel.FindNextStreamW(handle,ctypes.byref(data)):
                error=ctypes.get_last_error()
                if error != 38:
                    raise ctypes.WinError(error)
                break
    finally:
        kernel.FindClose(handle)
    return sorted(values)


def handle_digest(handle):
    from ctypes import wintypes as w
    kernel=api()
    value=hashlib.sha256()
    if not hasattr(_buffers,'read'):
        _buffers.read=ctypes.create_string_buffer(4*2**20)
    buffer=_buffers.read
    count=w.DWORD()
    while True:
        if not kernel.ReadFile(handle,buffer,len(buffer),ctypes.byref(count),None):
            raise ctypes.WinError(ctypes.get_last_error())
        if not count.value:
            return value.hexdigest()
        value.update(memoryview(buffer).cast('B')[:count.value])


def stream_hashes(path):
    values={}
    if os.name != 'nt':
        return values
    kernel=api()
    for name in named_streams(path):
        handle=kernel.CreateFileW(extended(str(path)+name),0x80000000,7,None,3,0x00200000,None)
        if handle == ctypes.c_void_p(-1).value:
            raise ctypes.WinError(ctypes.get_last_error())
        try:
            values[name]=handle_digest(handle)
        finally:
            kernel.CloseHandle(handle)
    return values


def copy_file(source,destination):
    if os.name != 'nt':
        import shutil
        shutil.copy2(source,destination)
    elif not api().CopyFileW(extended(source),extended(destination),False):
        raise ctypes.WinError(ctypes.get_last_error())


def copy_directory_streams(source,destination):
    for name in named_streams(source):
        with open(extended(str(source)+name),'rb') as src, open(extended(str(destination)+name),'wb') as dst:
            import shutil
            shutil.copyfileobj(src,dst,1024*1024)


class LockedEntry:
    """No-follow leaf handle, resolved-path check, deny writes/deletes while held."""
    def __init__(self,path,delete=False,allow_reparse=False):
        self.path=Path(path)
        self.handle=None
        self.stream_handles={}
        kernel=api()
        access=0x80010100 if delete else 0x80000000
        self.handle=kernel.CreateFileW(extended(path),access,1,None,3,0x02200000,None)
        if self.handle == ctypes.c_void_p(-1).value:
            self.handle=None
            raise ctypes.WinError(ctypes.get_last_error())
        try:
            self.assert_path()
            basic=(ctypes.c_ubyte*40)()
            if not kernel.GetFileInformationByHandleEx(self.handle,0,basic,40):
                raise ctypes.WinError(ctypes.get_last_error())
            self.attributes=ctypes.c_uint32.from_buffer(basic,32).value
            if self.attributes&0x400 and not allow_reparse:
                raise ValueError('retirement handle is a reparse point')
        except BaseException:
            self.close()
            raise

    def assert_path(self):
        buffer=ctypes.create_unicode_buffer(32768)
        size=api().GetFinalPathNameByHandleW(self.handle,buffer,len(buffer),0)
        if not 0 < size < len(buffer):
            raise ctypes.WinError(ctypes.get_last_error())
        if normal(buffer.value) != normal(os.path.abspath(self.path)):
            raise ValueError('opened entry escaped its declared physical path: '+str(self.path))

    def fingerprint(self):
        names=named_streams(self.path)
        for name in names:
            if name not in self.stream_handles:
                handle=api().CreateFileW(extended(str(self.path)+name),0x80000000,5,None,3,0x00200000,None)
                if handle == ctypes.c_void_p(-1).value:
                    raise ctypes.WinError(ctypes.get_last_error())
                self.stream_handles[name]=handle
        if names != sorted(self.stream_handles):
            raise ValueError('named stream namespace changed while locked')
        values={name:handle_digest(handle) for name,handle in self.stream_handles.items()}
        return (None if self.attributes&0x10 else handle_digest(self.handle), values)

    def assert_streams(self):
        if named_streams(self.path) != sorted(self.stream_handles):
            raise ValueError('named stream namespace changed before retirement')

    def delete(self):
        # Delete this checked object, not whatever a later pathname might name.
        self.assert_path()
        self.assert_streams()
        flags=ctypes.c_uint32(0x11)  # DELETE | IGNORE_READONLY_ATTRIBUTE
        if not api().SetFileInformationByHandle(self.handle,21,ctypes.byref(flags),4):
            raise ctypes.WinError(ctypes.get_last_error())

    def close(self):
        for handle in self.stream_handles.values():
            api().CloseHandle(handle)
        self.stream_handles.clear()
        if self.handle is not None:
            api().CloseHandle(self.handle)
            self.handle=None

    def __enter__(self):
        return self

    def __exit__(self,*_):
        self.close()


class WriterExclusion:
    """Deny new read/write lockfile opens; retain rename/delete sharing for cutover."""
    def __init__(self,path):
        self.path=path
        self.handle=api().CreateFileW(extended(path),0x80000000,5,None,3,0x00200000,None)
        if self.handle == ctypes.c_void_p(-1).value:
            self.handle=None
            raise ctypes.WinError(ctypes.get_last_error())

    def close(self):
        if self.handle is not None:
            api().CloseHandle(self.handle)
            self.handle=None
