"""Verified, restartable relocation of ACH data; never follows reparse targets."""
from __future__ import annotations

import argparse
import concurrent.futures
from contextlib import closing
import ctypes
import hashlib
import json
import os
from pathlib import Path
import shutil
import sqlite3
import stat
import struct
import subprocess
import sys
import tempfile
import time
import uuid

from overnight_fixed_training import KeepAwake, persist, read, stamp
from ach_data_ntfs import LockedEntry, WriterExclusion, copy_file, copy_directory_streams, stream_hashes
from ach_data_read_ahead import ReadAhead

REPO = Path(__file__).resolve().parents[1]
REPARSE = 0x400


def absolute(path):
    path = Path(path)
    if '..' in path.parts:
        raise ValueError('parent traversal is not permitted')
    return Path(os.path.abspath(path))


def inside(path, root):
    try:
        absolute(path).relative_to(absolute(root))
        return True
    except ValueError:
        return False


def is_reparse(path):
    return reparse_info(Path(path).lstat())


def reparse_info(info):
    return stat.S_ISLNK(info.st_mode) or bool(getattr(info, 'st_file_attributes', 0) & REPARSE)


def validate_mapping(source, destination, repo, store):
    source, destination, repo, store = map(absolute, (source, destination, repo, store))
    if source == repo or not inside(source, repo) or '.git' in [part.casefold() for part in source.relative_to(repo).parts]:
        raise ValueError('source escapes the authorized data scope')
    for part in source.parents:
        if part == repo:
            break
        if os.path.lexists(part) and is_reparse(part):
            raise ValueError('source has an unexpected reparse ancestor')
    if destination == store or not inside(destination, store) or inside(destination, repo):
        raise ValueError('destination escapes the authorized data store')
    for part in destination.parents:
        if part == store:
            break
        if os.path.lexists(part) and is_reparse(part):
            raise ValueError('destination has an unexpected reparse ancestor')
    for root in (repo, store):
        for part in (root, *root.parents):
            if os.path.lexists(part) and is_reparse(part):
                raise ValueError('declared root has a reparse ancestor: '+str(part))


def long_path(path):
    value = str(absolute(path))
    return '\\\\?\\'+value if os.name == 'nt' and not value.startswith('\\\\?\\') else value


def win_kernel():
    from ctypes import wintypes as w
    kernel = ctypes.WinDLL('kernel32', use_last_error=True)
    kernel.CreateFileW.argtypes = [w.LPCWSTR, w.DWORD, w.DWORD, ctypes.c_void_p, w.DWORD, w.DWORD, w.HANDLE]
    kernel.CreateFileW.restype = w.HANDLE
    kernel.DeviceIoControl.argtypes = [w.HANDLE, w.DWORD, ctypes.c_void_p, w.DWORD,
                                     ctypes.c_void_p, w.DWORD, ctypes.POINTER(w.DWORD), ctypes.c_void_p]
    kernel.DeviceIoControl.restype = w.BOOL
    kernel.CloseHandle.argtypes = [w.HANDLE]
    kernel.CloseHandle.restype = w.BOOL
    return kernel


def control(path, code, payload):
    from ctypes import wintypes as w
    kernel = win_kernel()
    handle = kernel.CreateFileW(long_path(path), 0xC0000000, 7, None, 3, 0x02200000, None)
    if handle == ctypes.c_void_p(-1).value:
        raise ctypes.WinError(ctypes.get_last_error())
    try:
        returned = w.DWORD()
        buffer = ctypes.create_string_buffer(payload)
        if not kernel.DeviceIoControl(handle, code, buffer, len(payload), None, 0, ctypes.byref(returned), None):
            raise ctypes.WinError(ctypes.get_last_error())
    finally:
        kernel.CloseHandle(handle)


def compression(path, enabled=True):
    if os.name == 'nt':
        control(path, 0x9C040, struct.pack('<H', 1 if enabled else 0))


def normal_link(target):
    value = os.fspath(target)
    for prefix in ('\\\\?\\', '\\??\\'):
        if value.startswith(prefix):
            value = value[len(prefix):]
    return os.path.normcase(os.path.normpath(value))


def directory_link(link, target):
    link, target = Path(link), Path(target)
    if os.name != 'nt':
        link.symlink_to(target, target_is_directory=True)
        return
    link.mkdir()
    substitute = ('\\??\\'+normal_link(absolute(target))).encode('utf-16-le')
    printable = str(absolute(target)).encode('utf-16-le')
    names = substitute+b'\0\0'+printable+b'\0\0'
    payload = struct.pack('<LHHHHHH', 0xA0000003, 8+len(names), 0,
                          0, len(substitute), len(substitute)+2, len(printable))+names
    try:
        control(link, 0x900A4, payload)
    except BaseException:
        link.rmdir()  # removes only this freshly created empty link/directory
        raise


def digest(path):
    value = hashlib.sha256()
    with Path(path).open('rb') as stream:
        for block in iter(lambda: stream.read(4*2**20), b''):
            value.update(block)
    return value.hexdigest()


def entries(root):
    root = Path(root)
    stack = [(root, '.')]
    while stack:
        path, relative = stack.pop()
        info = path.lstat()
        attributes = getattr(info, 'st_file_attributes', 0)
        if reparse_info(info):
            yield relative, 'link', info, os.readlink(path)
        elif stat.S_ISDIR(info.st_mode):
            yield relative, 'dir', info, None
            with os.scandir(path) as children:
                stack.extend((Path(child.path), child.name if relative == '.' else relative+'/'+child.name)
                             for child in children)
        elif stat.S_ISREG(info.st_mode):
            yield relative, 'file', info, None
        else:
            raise ValueError('unsupported special file: '+str(path))


def child(root, relative):
    if relative == '.':
        return Path(root)
    candidate = Path(relative)
    if candidate.is_absolute() or '..' in candidate.parts or ':' in relative:
        raise ValueError('invalid inventory member')
    return Path(root)/candidate


def plain_path(path, boundary, include_leaf=True):
    path,boundary=Path(path),Path(boundary)
    if not path.is_absolute():path=absolute(path)
    if not boundary.is_absolute():boundary=absolute(boundary)
    if '..' in path.parts or '..' in boundary.parts:
        raise ValueError('parent traversal is not permitted')
    try:
        path.relative_to(boundary)
    except ValueError:
        raise ValueError('entry escaped its declared physical tree')
    chain=(path,*path.parents) if include_leaf else path.parents
    for entry in chain:
        try:
            info=entry.lstat()
        except FileNotFoundError:
            info=None
        if info is not None and reparse_info(info):
            raise ValueError('unexpected reparse ancestor: '+str(entry))
        if entry == boundary:
            break


def signature(row):
    relative, kind, info, target = row
    return relative, kind, info.st_size if kind == 'file' else 0, info.st_mtime_ns if kind == 'file' else 0, target


def safe_remove_file(path):
    path = Path(path)
    try:
        path.unlink()
    except PermissionError:
        path.chmod(stat.S_IWRITE)
        path.unlink()


class Transfer:
    def __init__(self, repo, store, identity):
        self.repo, self.store = absolute(repo), absolute(store)
        for root in (self.repo, self.store):
            for parent in (root, *root.parents):
                if os.path.lexists(parent) and is_reparse(parent):
                    raise ValueError('declared migration root traverses a reparse point')
        if not identity or any(c not in 'abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789-_' for c in identity):
            raise ValueError('invalid migration identity')
        self.folder = self.store/'migration'/identity
        self.folder.mkdir(parents=True, exist_ok=True)
        compression(self.folder, False)  # hot SQLite/WAL pages stay uncompressed
        self.state_path = self.folder/'state.json'
        state = read(self.state_path) if self.state_path.exists() else None
        if state and (state['repo'] != str(self.repo) or state['store'] != str(self.store)):
            raise ValueError('migration identity belongs to different roots')
        self.records = state['records'] if state else {}
        self.next_progress = 0

    def save(self):
        persist(self.state_path, dict(schema=1, repo=str(self.repo), store=str(self.store),
                                      utc=stamp(), records=self.records))

    def progress(self, key, phase, **fields):
        if time.monotonic() < self.next_progress:
            return
        persist(self.folder/'progress.json', dict(utc=stamp(), mapping=key, phase=phase, **fields))
        self.next_progress = time.monotonic()+10

    def add(self, key, source, destination):
        if not key or any(c not in 'abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789-_' for c in key):
            raise ValueError('invalid mapping identity')
        source, destination = absolute(source), absolute(destination)
        validate_mapping(source, destination, self.repo, self.store)
        if key in self.records:
            record = self.records[key]
            if record['source'] != str(source) or record['destination'] != str(destination):
                raise ValueError('mapping identity changed')
            return
        if not source.exists() or is_reparse(source):
            raise ValueError('source must be a real existing data entry')
        if os.path.lexists(destination):
            raise ValueError('new migration destination already exists: '+str(destination))
        self.records[key] = dict(source=str(source), destination=str(destination), phase='new',
            directory=source.is_dir(), database=str(self.folder/(key+'.sqlite')),
            backup=str(source.with_name(source.name+'.ach-migration-'+uuid.uuid4().hex)),
            files=0, bytes=0, verified=0, retired=0)
        self.save()

    def database(self, key):
        db = sqlite3.connect(self.records[key]['database'])
        db.execute('pragma journal_mode=WAL')
        db.execute('pragma synchronous=FULL')
        db.execute('pragma cache_size=-32768')
        db.execute('create table if not exists items(path text primary key,kind text,size integer,mtime integer,target text,attrs integer,sha text,verified integer default 0,retired integer default 0)')
        if 'streams' not in {row[1] for row in db.execute('pragma table_info(items)')}:
            db.execute('alter table items add column streams text')
            db.commit()
        return db

    def inventory(self, key):
        record = self.records[key]
        if record['phase'] != 'new':
            return
        db = self.database(key)
        try:
            db.execute('delete from items')
            files = size = 0
            for number, row in enumerate(entries(record['source']), 1):
                relative, kind, info, target = row
                if kind == 'link' and not Path(target).is_absolute():
                    raise ValueError('relative reparse targets require explicit relocation handling: '+relative)
                db.execute('insert into items(path,kind,size,mtime,target,attrs) values(?,?,?,?,?,?)',
                    (relative, kind, info.st_size if kind == 'file' else 0,
                     info.st_mtime_ns if kind == 'file' else 0, target, getattr(info, 'st_file_attributes', 0)))
                if kind == 'file':
                    files += 1
                    size += info.st_size
                if number % 2048 == 0:
                    db.commit()
                    self.progress(key, 'inventory', files=files, bytes=size)
            db.commit()
            record.update(phase='inventoried', files=files, bytes=size)
            self.save()
        finally:
            db.close()

    def copy(self, key):
        record = self.records[key]
        if record['phase'] not in ('inventoried', 'copying'):
            return
        source, destination = Path(record['source']), Path(record['destination'])
        destination.parent.mkdir(parents=True, exist_ok=True)
        record['phase'] = 'copying'
        self.save()
        plain_path(source,self.repo)
        plain_path(destination.parent,self.store)
        if not record['directory']:
            copy_file(source, destination)
        elif os.name == 'nt':
            destination.mkdir(exist_ok=True)
            compression(destination)
            log = self.folder/(key+'-robocopy.log')
            command = ['robocopy', str(source), str(destination), '/E', '/COPY:DAT', '/DCOPY:DAT',
                       '/SL', '/SJ', '/SPARSE:Y', '/R:2', '/W:1', '/MT:8', '/NP', '/NFL', '/NDL',
                       '/UNILOG+:'+str(log)]
            with (self.folder/(key+'-copy.stdout')).open('ab') as output:
                process = subprocess.Popen(command, stdout=output, stderr=subprocess.STDOUT,
                                           creationflags=getattr(subprocess, 'CREATE_NO_WINDOW', 0))
                try:
                    while process.poll() is None:
                        if shutil.disk_usage(self.store).free < 16*2**30:
                            raise ValueError('copy paused at 16-GiB destination safety floor; source remains unchanged')
                        self.progress(key, 'copy', pid=process.pid, free_bytes=shutil.disk_usage(self.store).free,
                                      logical_bytes=record['bytes'], files=record['files'])
                        time.sleep(2)
                    if process.returncode >= 8:
                        raise ValueError('Robocopy failed with code '+str(process.returncode)+'; inspect '+str(log))
                    record['robocopy_returncode'] = process.returncode
                finally:
                    if process.poll() is None:
                        process.terminate()
                        process.wait(timeout=30)
        else:
            shutil.copytree(source, destination, symlinks=True, dirs_exist_ok=True, copy_function=shutil.copy2)
        if record['directory'] and os.name == 'nt':
            db=self.database(key)
            try:
                for (relative,) in db.execute("select path from items where kind='dir'"):
                    a,b=child(source,relative),child(destination,relative)
                    plain_path(a,source);plain_path(b,destination)
                    copy_directory_streams(a,b)
            finally:
                db.close()
        record['phase'] = 'copied'
        self.save()

    def verify(self, key):
        record = self.records[key]
        if record['phase'] not in ('copied', 'verifying'):
            return
        record['phase'] = 'verifying'
        self.save()
        source, destination = Path(record['source']), Path(record['destination'])
        db = self.database(key)
        verified = db.execute("select count(*) from items where kind='file' and verified=1").fetchone()[0]
        try:
            rows = db.execute('select path,kind,size,mtime,target from items where verified=0 order by path')
            def check(row):
                relative, kind, size, mtime, target = row
                a, b = child(source, relative), child(destination, relative)
                if os.name == 'nt' and kind == 'file':
                    # A checked no-follow handle proves the complete physical
                    # path and denies concurrent writes/rename. This is both
                    # stronger and cheaper than repeatedly statting ancestors.
                    with LockedEntry(a) as left_lock, LockedEntry(b) as right_lock:
                        before, copied = a.stat(), b.stat()
                        if left_lock.attributes&0x10 or right_lock.attributes&0x10:
                            raise ValueError('file became a directory: '+relative)
                        if (before.st_size,before.st_mtime_ns)!=(size,mtime):
                            raise ValueError('source changed during transfer: '+relative)
                        if (copied.st_size,copied.st_mtime_ns)!=(size,mtime):
                            raise ValueError('destination metadata differs: '+relative)
                        left,right=left_lock.fingerprint(),right_lock.fingerprint()
                        left_lock.assert_path();right_lock.assert_path()
                        left_lock.assert_streams();right_lock.assert_streams()
                        if left != right:
                            raise ValueError('source/destination hashes differ: '+relative)
                        return relative,left[0],json.dumps(left[1],sort_keys=True)
                plain_path(a,source,include_leaf=kind!='link')
                plain_path(b,destination,include_leaf=kind!='link')
                if kind == 'link':
                    if not is_reparse(b) or normal_link(os.readlink(b)) != normal_link(target):
                        raise ValueError('reparse identity differs: '+relative)
                    return relative, None, '{}'
                if is_reparse(b):
                    raise ValueError('unexpected destination reparse: '+relative)
                if kind == 'dir':
                    if not b.is_dir():
                        raise ValueError('missing destination directory: '+relative)
                    left_streams,right_streams=stream_hashes(a),stream_hashes(b)
                    if left_streams != right_streams:
                        raise ValueError('directory named streams differ: '+relative)
                    return relative, None, json.dumps(left_streams,sort_keys=True)
                before = a.stat()
                if before.st_size != size or before.st_mtime_ns != mtime:
                    raise ValueError('source changed during transfer: '+relative)
                if b.stat().st_size != size:
                    raise ValueError('destination size differs: '+relative)
                left, right = digest(a), digest(b)
                left_streams,right_streams=stream_hashes(a),stream_hashes(b)
                after = a.stat()
                if (before.st_size, before.st_mtime_ns) != (after.st_size, after.st_mtime_ns) or left != right:
                    raise ValueError('source/destination SHA256 differs: '+relative)
                if left_streams != right_streams:
                    raise ValueError('file named streams differ: '+relative)
                if b.stat().st_mtime_ns != mtime:
                    raise ValueError('destination timestamp differs: '+relative)
                return relative, left, json.dumps(left_streams,sort_keys=True)
            # Measured cold-file checks on the destination SATA volume benefit
            # from this bounded I/O queue; worker buffers use at most 64 MiB.
            with concurrent.futures.ThreadPoolExecutor(max_workers=16 if os.name == 'nt' else 4) as pool:
                while True:
                    batch = rows.fetchmany(256)
                    if not batch:
                        break
                    for relative, sha, streams in pool.map(check, batch):
                        db.execute('update items set sha=?,streams=?,verified=1 where path=?', (sha,streams,relative))
                        if sha:
                            verified += 1
                    db.commit()
                    record['verified'] = verified
                    self.progress(key, 'verify', verified=verified, files=record['files'])
            record.update(phase='verified', verified=verified, stream_validation=1)
            self.save()
        finally:
            db.close()

    def source_unchanged(self, key, root):
        db = self.database(key)
        try:
            seen = 0
            for row in entries(root):
                relative, kind, size, mtime, target = signature(row)
                plain_path(child(root,relative),root,include_leaf=kind!='link')
                old = db.execute('select kind,size,mtime,target,streams from items where path=?', (relative,)).fetchone()
                if not old or old[:4] != (kind, size, mtime, target):
                    raise ValueError('source tree changed before cutover: '+relative)
                if kind != 'link' and stream_hashes(child(root,relative)) != json.loads(old[4] or '{}'):
                    raise ValueError('source named streams changed before cutover: '+relative)
                seen += 1
            if seen != db.execute('select count(*) from items').fetchone()[0]:
                raise ValueError('source tree lost entries before cutover')
        finally:
            db.close()

    def check_locks(self, key, root):
        if os.name != 'nt':
            return []
        db = self.database(key)
        handles=[]
        try:
            names=('.cargo-lock','controller.lock','guardian.lock','scheduler.lock','launch.lock','launcher.lock')
            for (relative,) in db.execute("select path from items where kind='file'"):
                if relative.rsplit('/',1)[-1].lower() not in names:
                    continue
                path = child(root, relative)
                plain_path(path,root)
                try:
                    handles.append(WriterExclusion(path))
                except OSError as error:
                    raise ValueError('writer lock is busy or unavailable: '+str(path)) from error
            return handles
        except BaseException:
            for handle in handles:handle.close()
            raise
        finally:
            db.close()

    def cutover(self, key):
        record = self.records[key]
        source, destination, backup = map(Path, (record['source'], record['destination'], record['backup']))
        validate_mapping(source, destination, self.repo, self.store)
        if record.get('stream_validation') != 1:
            raise ValueError('all entries need named-stream verification before cutover')
        source_locks=[]
        destination_locks=self.check_locks(key,destination)
        try:
            if record['phase'] == 'verified' and not backup.exists():
                source_locks=self.check_locks(key,source)
            self._cutover_locked(key,source,destination,backup,source_locks)
        finally:
            for handle in source_locks+destination_locks:handle.close()

    def _cutover_locked(self,key,source,destination,backup,source_locks):
        record=self.records[key]
        if record['phase'] == 'verified':
            if not backup.exists():
                self.source_unchanged(key, source)
                # Windows refuses parent-directory rename with open child
                # handles, even when they grant delete sharing. Close for
                # rename, then exclude writers again at the physical backup
                # and revalidate the complete tree before publishing a link.
                for handle in source_locks:handle.close()
                source.rename(backup)
            elif os.path.lexists(source):
                if not is_reparse(source) or source.resolve() != destination.resolve():
                    raise ValueError('source reappeared after rename; preserving both versions')
            source_locks.extend(self.check_locks(key,backup))
            self.source_unchanged(key,backup)
            record['phase'] = 'renamed'
            self.save()
        if record['phase'] == 'renamed':
            if not os.path.lexists(source):
                if record['directory']:
                    directory_link(source, destination)
                else:
                    source.symlink_to(destination)
            if not is_reparse(source) or source.resolve() != destination.resolve():
                raise ValueError('compatibility path differs; source backup preserved')
            record['phase'] = 'linked'
            self.save()
        # New writers can only reach the destination lockfiles after linking.
        # Releasing old-source handles allows their verified files to retire.
        for handle in source_locks:handle.close()
        if record['phase'] == 'linked':
            self.retire(key)

    def retire(self, key):
        record = self.records[key]
        backup = Path(record['backup'])
        # This check precedes every recursive retirement; no external tree may
        # be followed even if an attacker replaces a backup with a junction.
        if not inside(backup, self.repo) or backup == self.repo or (backup.exists() and is_reparse(backup)):
            raise ValueError('unsafe source backup')
        db = self.database(key)
        try:
            record['retired']=db.execute("select count(*) from items where kind='file' and retired=1").fetchone()[0]
            rows = db.execute("select path,kind,sha,size,mtime,target,streams from items where kind!='dir' and retired=0 order by path")

            def prepare_destination(row):
                relative,kind,sha,_,_,_,streams=row
                if os.name != 'nt' or kind != 'file':return None
                if not sha:raise ValueError('unverified source file')
                locked=LockedEntry(child(record['destination'],relative))
                try:
                    if locked.fingerprint() != (sha,json.loads(streams or '{}')):
                        raise ValueError('verified destination changed; source backup retained: '+relative)
                    return locked  # Deny writes until sequential source removal.
                except BaseException:
                    locked.close()
                    raise

            def checked_rows():
                with ReadAhead(prepare_destination,workers=16 if os.name=='nt' else 1) as ahead:
                    while True:
                        batch=rows.fetchmany(256)
                        if not batch:return
                        with ahead.batch(batch) as prepared:
                            yield from prepared

            # Workers only read/hold destination handles. Source hashing and
            # every deletion remain sequential, including hard-linked files.
            with closing(checked_rows()) as prepared:
                for number,(row,dest_lock) in enumerate(prepared,1):
                    relative,kind,sha,size,mtime,target,streams=row
                    a = child(backup, relative)
                    b = child(record['destination'], relative)
                    if os.name != 'nt' or kind == 'link':
                        plain_path(a,backup,include_leaf=kind!='link')
                        plain_path(b,record['destination'],include_leaf=kind!='link')
                    if kind == 'link':
                        if not is_reparse(b) or normal_link(os.readlink(b)) != normal_link(target):
                            raise ValueError('destination link changed before source retirement')
                        if os.path.lexists(a):
                            if not is_reparse(a) or normal_link(os.readlink(a)) != normal_link(target):
                                raise ValueError('source link changed before retirement')
                            if os.name == 'nt':
                                with LockedEntry(a,delete=True,allow_reparse=True) as locked:
                                    locked.delete()
                            elif a.is_dir():a.rmdir()
                            else:a.unlink()
                    else:
                        expected=(sha,json.loads(streams or '{}'))
                        if not sha:raise ValueError('unverified source file')
                        if os.name == 'nt':
                            with dest_lock:
                                if a.exists():
                                    with LockedEntry(a,delete=True) as source_lock:
                                        if source_lock.fingerprint() != expected:
                                            raise ValueError('source changed after cutover; backup retained: '+relative)
                                        dest_lock.assert_path()
                                        dest_lock.assert_streams()
                                        source_lock.delete()
                        else:
                            if digest(b) != sha:raise ValueError('destination changed')
                            if a.exists():
                                if digest(a) != sha:raise ValueError('source changed')
                                safe_remove_file(a)
                    db.execute('update items set retired=1 where path=?', (relative,))
                    if kind == 'file':record['retired'] += 1
                    if number % 256 == 0:
                        db.commit()
                        self.progress(key, 'retire', retired=record['retired'], files=record['files'])
            db.commit()
            directories = db.execute("select path,streams from items where kind='dir' order by case when path='.' then -1 else length(path) end desc").fetchall()
            for relative,streams in directories:
                directory = child(backup, relative)
                if directory.exists():
                    dest=child(record['destination'],relative)
                    if os.name == 'nt':
                        expected=(None,json.loads(streams or '{}'))
                        with LockedEntry(dest) as dest_lock, LockedEntry(directory,delete=True) as locked:
                            if dest_lock.fingerprint() != expected or locked.fingerprint() != expected:
                                raise ValueError('directory named stream changed before retirement')
                            dest_lock.assert_streams()
                            locked.delete()
                    else:
                        plain_path(directory,backup);plain_path(dest,record['destination'])
                        directory.rmdir()
            record.update(phase='complete', completed_utc=stamp())
            self.save()
        finally:
            db.close()

    def run(self, key):
        record = self.records[key]
        if record['phase'] == 'complete':
            if Path(record['source']).resolve() != Path(record['destination']).resolve():
                raise ValueError('completed compatibility link changed')
            return
        self.inventory(key)
        self.copy(key)
        self.verify(key)
        self.cutover(key)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('operation', choices=('probe', 'copy', 'verify', 'apply', 'status'))
    parser.add_argument('--repo', type=Path, default=REPO)
    parser.add_argument('--store', type=Path, default=Path('E:/ach'))
    parser.add_argument('--identity', default='20261112-v1')
    parser.add_argument('--mapping', type=Path)
    parser.add_argument('--keys', nargs='*')
    args = parser.parse_args()
    if args.operation == 'probe':
        args.store.mkdir(parents=True, exist_ok=True)
        compression(args.store)
        folder = args.store/'migration'/('probe-'+uuid.uuid4().hex)
        with tempfile.TemporaryDirectory() as temporary:
            source = Path(temporary)/'data'
            source.mkdir()
            (source/'compressed.dat').write_bytes(b'compression proof\n'*65536)
            destination = folder/'data'
            engine = Transfer(Path(temporary), args.store, 'probe-'+uuid.uuid4().hex)
            engine.add('probe', source, destination)
            engine.run('probe')
            info = (destination/'compressed.dat').stat()
            if os.name == 'nt' and not info.st_file_attributes & 0x800:
                raise ValueError('destination did not inherit NTFS compression')
            print(json.dumps(dict(probe_passed=True, destination=str(destination),
                logical_bytes=info.st_size, compressed=bool(getattr(info, 'st_file_attributes', 0)&0x800))))
        return
    if args.operation == 'status':
        if not args.identity or any(c not in 'abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789-_' for c in args.identity):
            raise ValueError('invalid migration identity')
        print(json.dumps(read(args.store/'migration'/args.identity/'state.json')['records'], indent=2))
        return
    from resilient_training_state import OutputLock
    engine = Transfer(args.repo, args.store, args.identity)
    with OutputLock(engine.folder/'engine.lock'), KeepAwake():
        # Reload only after acquiring ownership; another process may have
        # completed a phase between construction and this lock.
        engine = Transfer(args.repo, args.store, args.identity)
        mappings = read(args.mapping) if args.mapping else []
        for item in mappings:
            engine.add(item['key'], item['source'], item['destination'])
        for key in args.keys or list(engine.records):
            print('MIGRATE '+key, flush=True)
            if args.operation in ('copy','verify'):
                engine.inventory(key)
                engine.copy(key)
                if args.operation == 'verify':
                    engine.verify(key)
                print('COPIED '+key+'; SOURCE UNCHANGED', flush=True)
            else:
                engine.run(key)
                print('COMPLETE '+key, flush=True)


if __name__ == '__main__':
    main()
