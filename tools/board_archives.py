"""Verified monthly 7z storage for completed board history. Never archives live tasks.

pack preserves loose files; compact removes only unchanged, verified copies.
restore recreates an original completed/ path without overwriting changed files.
inspect reports interrupted-maintenance states read-only; recover performs only
the explicitly named actions that it can prove safe (see BoardArchives.recover).
"""
from __future__ import annotations
import argparse
from datetime import datetime,timezone
import hashlib
import json
import os
from pathlib import Path
import platform
import re
import shutil
import stat
import subprocess
import sys
import tempfile
import threading
import time
import uuid
from contextlib import contextmanager,ExitStack
from hybrid_registry import _atomic_write
from ach_data_paths import code_root, configured_data_root

ROOT=Path(__file__).resolve().parents[1]
COMPRESSION=['-t7z','-mx=9','-m0=LZMA2','-md=64m','-mfb=273','-ms=on','-mmt=2']
CATALOG='archive-catalog.json'

def need(ok,message):
    if not ok:raise ValueError(message)

def sha(path):
    digest=hashlib.sha256()
    with Path(path).open('rb') as stream:
        for block in iter(lambda:stream.read(1024**2),b''):digest.update(block)
    return digest.hexdigest()

def read(path):return json.loads(Path(path).read_bytes())

def publish(path,value):
    # Reuse bounded Windows reader-lock recovery and clean up only our own
    # uniquely named temporary. A failed publication must leave the old catalog
    # usable without a stale fixed .tmp preventing every subsequent attempt.
    data=(json.dumps(value,ensure_ascii=False,indent=2,allow_nan=False)+'\n').encode('utf-8')
    _atomic_write(Path(path),data)

def seven_zip(explicit=None):
    # WindowsApps can expose a nonlaunchable app-execution alias named 7z.
    choices=[explicit,r'C:\Program Files\7-Zip\7z.exe',shutil.which('7z'),shutil.which('7zz')]
    for value in choices:
        if value and Path(value).is_file():return str(Path(value).resolve())
    raise ValueError('7-Zip executable required; supply --seven-zip PATH')

def regular(path):
    info=path.lstat()
    need(stat.S_ISREG(info.st_mode) and not path.is_symlink()
         and not getattr(info,'st_file_attributes',0)&getattr(stat,'FILE_ATTRIBUTE_REPARSE_POINT',0),
         'regular non-reparse file required: '+str(path))

def member_name(name):
    need(isinstance(name,str) and name not in ('','.', '..') and '/' not in name and '\\' not in name
         and ':' not in name and not name.startswith('-'),'unsafe archive member')
    return name

def task_anchor(row):return (row.get('task_id') or Path(row['name']).stem).lower()

@contextmanager
def locked_file(path,delete=False):
    """Open one exact file while excluding writers and renames.

    Path-level hash/unlink has a lost-edit race. Windows share modes protect
    both the contents and pathname until deletion is marked on the same handle.
    Other platforms keep loose originals until equivalent exclusion is supplied.
    """
    need(sys.platform=='win32','safe compaction requires Windows file-sharing locks; originals retained')
    import ctypes
    from ctypes import wintypes as w
    import msvcrt
    kernel=ctypes.WinDLL('kernel32',use_last_error=True)
    kernel.CreateFileW.argtypes=[w.LPCWSTR,w.DWORD,w.DWORD,ctypes.c_void_p,w.DWORD,w.DWORD,w.HANDLE]
    kernel.CreateFileW.restype=w.HANDLE
    kernel.GetFileInformationByHandleEx.argtypes=[w.HANDLE,ctypes.c_int,ctypes.c_void_p,w.DWORD]
    kernel.GetFileInformationByHandleEx.restype=w.BOOL
    kernel.SetFileInformationByHandle.argtypes=[w.HANDLE,ctypes.c_int,ctypes.c_void_p,w.DWORD]
    kernel.SetFileInformationByHandle.restype=w.BOOL
    kernel.CloseHandle.argtypes=[w.HANDLE];kernel.CloseHandle.restype=w.BOOL
    access=0x80000000|(0x10000 if delete else 0) # GENERIC_READ, optionally DELETE
    handle=kernel.CreateFileW(str(path),access,1,None,3,0x00200000,None) # share READ only
    if handle==ctypes.c_void_p(-1).value:raise ctypes.WinError(ctypes.get_last_error())
    try:
        class Attributes(ctypes.Structure):
            _fields_=[('attributes',w.DWORD),('tag',w.DWORD)]
        attributes=Attributes()
        if not kernel.GetFileInformationByHandleEx(handle,9,ctypes.byref(attributes),ctypes.sizeof(attributes)):
            raise ctypes.WinError(ctypes.get_last_error())
        need(not attributes.attributes & (0x400|0x10),'regular non-reparse file required: '+str(path))
        descriptor=msvcrt.open_osfhandle(handle,os.O_RDONLY|os.O_BINARY)
    except BaseException:
        kernel.CloseHandle(handle)
        raise
    # open_osfhandle transfers ownership; closing this stream closes the handle.
    with os.fdopen(descriptor,'rb') as stream:yield stream,kernel,handle

def remove_verified(path,size,digest):
    """Hash and disposition-mark the same write/rename-protected handle."""
    import ctypes
    with locked_file(path,delete=True) as (stream,kernel,handle):
        actual=hashlib.sha256();actual_size=0
        for block in iter(lambda:stream.read(1024**2),b''):
            actual.update(block);actual_size+=len(block)
        need(actual_size==size and actual.hexdigest()==digest,'changed source before removal: '+str(path))
        mark_delete(kernel,handle)

def mark_delete(kernel,handle):
    import ctypes
    disposition=ctypes.c_ubyte(1) # FILE_DISPOSITION_INFO.DeleteFile is BOOLEAN, not BOOL
    if not kernel.SetFileInformationByHandle(handle,4,ctypes.byref(disposition),ctypes.sizeof(disposition)):
        raise ctypes.WinError(ctypes.get_last_error())

LOCK_NAME='.archive.lock'
LOCK_SCHEMA='ach-archive-lock-v1'
ARCHIVE_NAME=re.compile(r'agent-board-(\d{4}-\d{2})(?:-([0-9a-f]{16}))?\.7z')
PENDING_NAME=re.compile(r'\.agent-board-(\d{4}-\d{2})\.pending\.7z')
RECOVERY_ACTIONS=('clear-stale-lock','remove-redundant-pending','promote-pending','discard-pending',
                  'adopt-archive','refresh-inventories')
# discard-pending deletes bytes on the operator's say-so, so 'all' never includes it.
ALL_SAFE_ACTIONS=tuple(a for a in RECOVERY_ACTIONS if a!='discard-pending')

class ArchiveBusy(FileExistsError):
    """The archive transaction lock is held, or was left behind, by another owner."""

_LOCAL=threading.Lock();_LOCAL_HOLDERS={}

def pid_state(pid):
    """'alive', 'not-running' or 'unknown'. Informational only: never proof of ownership."""
    if not isinstance(pid,int) or isinstance(pid,bool) or pid<=0:return 'unknown'
    if os.name=='nt':
        import ctypes
        from ctypes import wintypes as w
        kernel=ctypes.WinDLL('kernel32',use_last_error=True)
        kernel.OpenProcess.argtypes=[w.DWORD,w.BOOL,w.DWORD];kernel.OpenProcess.restype=ctypes.c_void_p
        kernel.GetExitCodeProcess.argtypes=[ctypes.c_void_p,ctypes.POINTER(w.DWORD)];kernel.GetExitCodeProcess.restype=w.BOOL
        kernel.CloseHandle.argtypes=[ctypes.c_void_p];kernel.CloseHandle.restype=w.BOOL
        handle=kernel.OpenProcess(0x1000,False,pid) # PROCESS_QUERY_LIMITED_INFORMATION; never os.kill on Windows
        if not handle:
            code=ctypes.get_last_error()
            return 'not-running' if code==87 else 'alive' if code==5 else 'unknown'
        try:
            status=w.DWORD()
            if not kernel.GetExitCodeProcess(handle,ctypes.byref(status)):return 'unknown'
            return 'alive' if status.value==259 else 'not-running' # STILL_ACTIVE
        finally:kernel.CloseHandle(handle)
    try:os.kill(pid,0)
    except ProcessLookupError:return 'not-running'
    except PermissionError:return 'alive'
    except OSError:return 'unknown'
    return 'alive'

def parse_lock(data):
    text=data.decode('utf-8','replace').strip()
    if text.isdigit():return dict(format='legacy-pid',pid=int(text))
    try:value=json.loads(text)
    except ValueError:value=None
    if (isinstance(value,dict) and value.get('schema')==LOCK_SCHEMA and isinstance(value.get('token'),str)
            and type(value.get('pid')) is int):
        return dict(format='v1',pid=value['pid'],host=value.get('host'),token=value['token'],created=value.get('created'))
    return dict(format='unreadable')

def lock_facts(data):
    facts=parse_lock(data);facts['sha256']=hashlib.sha256(data).hexdigest();facts['pid_state']=pid_state(facts.get('pid'))
    return facts

def lock_clearance(facts,confirm):
    """(clearable, reason, needs_confirmation) once no live process holds the lock file open.

    A recorded PID is never sufficient by itself: PIDs are reused and the legacy
    lock format kept no file open. Operator confirmation names the exact lock bytes.
    """
    confirmed=confirm is not None and confirm==facts['sha256']
    if facts['format']=='v1':
        if facts.get('host')!=platform.node():return False,'lock was written on another host; investigate there',False
        if facts['pid_state']=='alive' and not confirmed:
            return False,'recorded pid is running (possibly reused); confirm the lock digest to override',True
        return True,'exclusive handle acquired: no live holder has the lock file open',False
    if facts['format']=='legacy-pid':
        if facts['pid_state']=='alive':return False,'legacy lock pid is still running',False
        if not confirmed:return False,'legacy lock carries no ownership proof; confirm its digest after checking no archive command runs',True
        if facts['pid_state']!='not-running':return False,'legacy lock pid state is unknown',False
        return True,'operator confirmed legacy lock whose pid is not running',False
    if not confirmed:return False,'lock content is unreadable; confirm its digest to clear it',True
    return True,'operator confirmed unreadable lock',False

class BoardArchives:
    """Every operation runs inside transaction(); the lock is reentrant per manager.

    Public mutators (pack, compact, restore, verify, write_inventories, recover)
    take the transaction themselves, so library callers cannot forget it, and a
    caller that already holds it (the CLI, an outer library block) never
    deadlocks. A second manager, or another thread, sees ArchiveBusy (a
    FileExistsError) immediately or after the optional timeout. Inspect is
    read-only and takes no lock.

    File-sharing locks protect payload bytes. The transaction lock serializes
    catalog generations across pack, compact and restore operations.
    """
    def __init__(self,root=ROOT,executable=None,lock_timeout=0.0):
        self.lock_timeout=lock_timeout;self._state=threading.Lock();self._depth=0;self._owner=None;self._handle=None
        self.root=Path(root).resolve();self.folder=self.root/'agent-board/completed'
        self.lock_path=self.folder/LOCK_NAME
        need(self.folder.is_dir() and self.folder.resolve()==self.folder,'real completed directory required')
        # The transaction lock belongs to this board. A storage configuration
        # for a different checkout must not point it at another board's data.
        data=configured_data_root(self.root) if code_root(self.root)==self.root else None
        self.archive_folder=data/'history/agent-board' if data else self.folder
        need(self.archive_folder.resolve()==self.archive_folder,'real archive directory required')
        self.exe=seven_zip(executable)

    def archive_path(self,name):
        path=self.archive_folder/member_name(name)
        need(self.archive_folder.resolve()==self.archive_folder and path.resolve().parent==self.archive_folder,
             'archive escaped its directory')
        return path

    def catalog_path(self):
        path=self.archive_path(CATALOG)
        if path.exists():regular(path)
        return path

    @property
    def held(self):
        return self._depth>0 and self._owner==threading.get_ident()

    def need_held(self):
        need(self.held,'archive transaction() must be held for this operation')

    @contextmanager
    def transaction(self,timeout=None):
        """Exclusive, reentrant archive transaction; fails with ArchiveBusy, never deadlocks."""
        self._enter(self.lock_timeout if timeout is None else timeout)
        try:yield self
        finally:self._leave()

    def _enter(self,timeout):
        me=threading.get_ident();deadline=time.monotonic()+max(0.0,timeout)
        while True:
            with self._state:
                if self._depth:
                    if self._owner==me:
                        self._depth+=1;return
                    busy=lambda:'archive transaction is held by another thread using this manager'
                else:
                    key=str(self.lock_path)
                    with _LOCAL:other=_LOCAL_HOLDERS.get(key)
                    if other is not None and other[0]==me:
                        # Waiting would block this thread on a lock it holds itself.
                        raise ArchiveBusy('archive transaction already held by another manager in this thread; '
                                          'reuse that manager instead of nesting a second one')
                    try:self._handle=self._acquire()
                    except ArchiveBusy:busy=self._busy_message # read the owner only if we give up: readers delay its release
                    else:
                        self._depth=1;self._owner=me
                        with _LOCAL:_LOCAL_HOLDERS[key]=(me,id(self))
                        return
            if time.monotonic()>=deadline:raise ArchiveBusy(busy())
            time.sleep(0.02)

    def _leave(self):
        with self._state:
            self._depth-=1
            if self._depth:return
            fd,identity,_=self._handle;self._handle=None;self._owner=None
            with _LOCAL:_LOCAL_HOLDERS.pop(str(self.lock_path),None)
        self._release(fd,identity)

    def _acquire(self):
        """Create the lock exclusively and keep its handle open for the whole transaction.

        The open handle is the liveness proof: a recoverer that can reopen the
        file without write sharing knows no live process still owns it.
        """
        meta=dict(schema=LOCK_SCHEMA,token=uuid.uuid4().hex,pid=os.getpid(),host=platform.node(),
                  created=datetime.now(timezone.utc).isoformat(timespec='seconds'),root=str(self.folder))
        try:fd=os.open(self.lock_path,os.O_CREAT|os.O_EXCL|os.O_RDWR|getattr(os,'O_BINARY',0))
        except (FileExistsError,PermissionError) as error:
            if isinstance(error,PermissionError) and not self.lock_path.exists():raise
            raise ArchiveBusy('archive transaction lock exists') from None
        try:
            os.write(fd,json.dumps(meta).encode('utf-8'));os.fsync(fd)
            info=os.fstat(fd)
        except BaseException:
            os.close(fd)
            try:self.lock_path.unlink()
            except OSError:pass
            raise
        return fd,(info.st_dev,info.st_ino),meta

    def _release(self,fd,identity):
        os.close(fd);deadline=time.monotonic()+10
        while True:
            try:
                now=os.stat(self.lock_path)
                # Never unlink a successor's lock if recovery replaced ours.
                if not identity[1] or (now.st_dev,now.st_ino)==identity:self.lock_path.unlink()
                return
            except FileNotFoundError:return
            except PermissionError: # a contender or inspector is reading the lock for a moment
                if time.monotonic()>=deadline:raise
                time.sleep(0.01)

    def _busy_message(self):
        try:facts=lock_facts(self.lock_path.read_bytes())
        except OSError:return 'archive transaction lock exists ('+str(self.lock_path)+') and could not be read'
        owner='pid %s on %s since %s'%(facts.get('pid'),facts.get('host'),facts.get('created')) if facts['format']=='v1' \
            else 'legacy lock, pid %s'%facts.get('pid') if facts['format']=='legacy-pid' else 'unreadable lock content'
        return ('archive transaction lock is held ('+owner+'); wait for it, or run '
                '`python tools/board_archives.py inspect` to diagnose a stale lock')

    def probe_lock(self):
        """'live' if some process holds the lock file open, 'unowned' if none can, else 'unknown'."""
        if sys.platform!='win32':return 'unknown'
        try:
            with locked_file(self.lock_path):return 'unowned'
        except FileNotFoundError:return 'absent'
        except OSError as error:
            return 'live' if getattr(error,'winerror',None) in (5,32,33) else 'unknown'
        except ValueError:return 'unknown'

    def lock_info(self):
        try:data=self.lock_path.read_bytes()
        except FileNotFoundError:return None
        except OSError as error:return dict(format='unreadable',sha256=None,pid=None,pid_state='unknown',holder='unknown',
                                           this_manager=False,error=str(error))
        info=lock_facts(data);info['holder']=self.probe_lock()
        info['this_manager']=bool(self._handle and self._handle[2]['token']==info.get('token'))
        return info

    def command(self,args,cwd=None):
        result=subprocess.run([self.exe,*args],cwd=cwd,capture_output=True,encoding='utf-8',errors='replace',timeout=300)
        need(result.returncode==0,'7-Zip failed: '+result.stdout[-1500:]+result.stderr[-1500:])
        return result.stdout

    def payload(self,row):
        name=member_name(row['name']);path=self.folder/name
        need(row['path']=='agent-board/completed/'+name,'source path must match completed member')
        need(path.resolve().parent==self.folder,'completed source escaped its directory')
        regular(path)
        need(path.stat().st_size==row['size'] and sha(path)==row['sha256'],'changed source: '+name)
        return path

    def verify_month(self,record):
        archive=self.archive_path(record['archive'])
        regular(archive)
        need(sha(archive)==record['sha256'],'archive digest mismatch: '+archive.name)
        listed=self.command(['l','-slt','-ba','-sccUTF-8',str(archive)])
        names=[line[7:] for line in listed.splitlines() if line.startswith('Path = ')]
        expected={r['name'] for r in record['files']}|{'MANIFEST.json'}
        if record.get('historical_index'):expected.add('historical-index.md')
        need(len(names)==len(set(names)) and set(names)==expected,'archive member inventory mismatch')
        for name in names:member_name(name)
        self.command(['t','-bb0','-sccUTF-8',str(archive)])
        # Extraction is disposable, entirely beneath the named workspace.
        with tempfile.TemporaryDirectory(prefix='.verify-',dir=self.folder) as tmp:
            extracted=Path(tmp).resolve();need(extracted.parent==self.folder,'verification directory escaped')
            self.command(['x','-y','-bb0','-sccUTF-8',str(archive),'-o'+str(extracted)])
            need({p.name for p in extracted.iterdir()}==expected,'extracted inventory mismatch')
            for path in extracted.iterdir():regular(path)
            need(sha(extracted/'MANIFEST.json')==record['manifest_sha256'],'embedded manifest digest mismatch')
            manifest=read(extracted/'MANIFEST.json')
            need(manifest['files']==record['files'] and manifest['month']==record['month'],'embedded manifest content mismatch')
            for row in record['files']:
                file=extracted/row['name']
                need(file.stat().st_size==row['size'] and sha(file)==row['sha256'],'extracted payload mismatch: '+row['name'])
            if record.get('historical_index'):
                need(sha(extracted/'historical-index.md')==record['historical_index']['sha256'],'historical index mismatch')
        return len(record['files'])

    def verify(self):
        with self.transaction():
            catalog=read(self.catalog_path())
            need(catalog['schema']=='ach-board-monthly-catalog-v1','catalog schema')
            count=sum(self.verify_month(r) for r in catalog['archives'].values())
            return dict(verified_files=count,months=sorted(catalog['archives']))

    def pack(self,plan_path):
        with self.transaction():return self._pack(plan_path)

    def _pack(self,plan_path):
        self.need_held()
        self.archive_folder.mkdir(parents=True,exist_ok=True)
        plan=read(plan_path)
        need(plan['schema']=='ach-agent-board-monthly-archive-plan-v1','reviewed plan required')
        entries=plan['entries'];need(entries and len({r['name'].casefold() for r in entries})==len(entries),'duplicate/empty plan')
        for row in entries:
            need(re.fullmatch(r'\d{4}-\d{2}',row['month']) is not None,'invalid month')
            self.payload(row)
        previous=read(self.catalog_path()) if self.catalog_path().exists() else {'archives':{}}
        for record in previous['archives'].values():self.verify_month(record)
        # Existing members are immutable. New sweeps add loose completed files.
        old={r['name']:(month,r) for month,rec in previous['archives'].items() for r in rec['files']}
        for row in entries:
            if row['name'] in old:
                month,original=old[row['name']]
                need(row['month']==month and row['sha256']==original['sha256'],'archived history changed; retain as a separately named revision')
        archives=dict(previous['archives']);retired=list(previous.get('retired_archives',[]))
        months=sorted({r['month'] for r in entries})
        for month in months:
            extra=[r for r in entries if r['month']==month]
            inherited=previous['archives'].get(month)
            rows={r['name']:r for r in inherited['files']} if inherited else {}
            rows.update({r['name']:r for r in extra});rows=sorted(rows.values(),key=lambda r:r['name'])
            with tempfile.TemporaryDirectory(prefix='.pack-',dir=self.folder) as tmp:
                staging=Path(tmp).resolve();need(staging.parent==self.folder,'staging directory escaped')
                if inherited:
                    self.command(['x','-y','-bb0',str(self.archive_path(inherited['archive'])),'-o'+str(staging)])
                    (staging/'MANIFEST.json').unlink()
                for row in extra:shutil.copyfile(self.payload(row),staging/row['name'])
                history=inherited.get('historical_index') if inherited else None
                original=plan.get('historical_index')
                if not history and original and original['recommended_archive_month']==month:
                    copy=self.root/original['preserved_copy'];regular(copy)
                    need(sha(copy)==original['sha256'],'preserved original index changed')
                    shutil.copyfile(copy,staging/'historical-index.md');history=original
                manifest=dict(schema='ach-board-monthly-manifest-v1',month=month,files=rows,historical_index=history)
                publish(staging/'MANIFEST.json',manifest)
                manifest_digest=sha(staging/'MANIFEST.json')
                if inherited and manifest_digest==inherited['manifest_sha256']:
                    continue
                # Never replace the archive named by the published catalog.
                # If any later month fails, its old catalog remains usable.
                suffix='-'+manifest_digest[:16] if inherited else ''
                destination=self.archive_path(f'agent-board-{month}{suffix}.7z')
                need(not destination.exists(),'archive destination already exists outside this transaction: '+destination.name
                     +'; run `python tools/board_archives.py inspect` (it may be an unpublished verified archive)')
                pending=self.archive_path(f'.agent-board-{month}.pending.7z')
                need(not pending.exists(),'incomplete previous archive; inspect pending file before retry '
                     '(`python tools/board_archives.py inspect`)')
                self.command(['a',*COMPRESSION,'-sse','-y','-bb0','-sccUTF-8',str(pending),'.'],cwd=staging)
                record=dict(month=month,archive=pending.name,sha256=sha(pending),bytes=pending.stat().st_size,
                            manifest_sha256=sha(staging/'MANIFEST.json'),files=rows,historical_index=history,compression=COMPRESSION)
                self.verify_month(record)
                # Atomic exclusive publication refuses a concurrent/new target.
                os.link(pending,destination);pending.unlink()
                record['archive']=destination.name;archives[month]=record
                if inherited:retired.append(inherited)
        catalog=dict(schema='ach-board-monthly-catalog-v1',archives=archives,retired_archives=retired,plan_sha256=sha(plan_path))
        publish(self.catalog_path(),catalog)
        self.write_inventories(catalog)
        return self.verify()

    def inventory_text(self,month,record):
        archive=self.archive_path(record['archive'])
        link=record['archive'] if self.archive_folder==self.folder else archive.as_uri()
        lines=[f'# Completed board tasks: {month}','',
            f"[Download verified monthly archive]({link}) · {len(record['files'])} files. Original bytes, patches and support files are preserved.",'',
            'Restore one file from the repository root:', '',
            '```powershell',f'python tools/board_archives.py restore --file {record["files"][0]["name"]}','```','',
            'Restore an entire month with `python tools/board_archives.py restore --month '+month+'`. Existing changed files are never overwritten.', '']
        groups={}
        for row in record['files']:groups.setdefault(task_anchor(row),[]).append(row)
        for anchor,rows in sorted(groups.items()):
            heading=rows[0].get('task_id') or Path(rows[0]['name']).stem
            lines += [f'### {heading}','']
            lines += [f"- `{r['name']}` — {r['size']:,} bytes; SHA-256 `{r['sha256'][:16]}…`." for r in rows]
            lines += ['']
        return '\n'.join(lines)

    def write_inventories(self,catalog,months=None):
        with self.transaction():
            for month,record in sorted(catalog['archives'].items()):
                if months is None or month in months:
                    (self.folder/f'{month}.md').write_text(self.inventory_text(month,record),encoding='utf-8')

    def compact(self):
        with self.transaction():
            catalog=read(self.catalog_path())
            with ExitStack() as protected:
                # Keep verified replacement copies immutable through the last source
                # deletion. A hash checked before locking is only a stale snapshot.
                for record in catalog['archives'].values():
                    protected.enter_context(locked_file(self.archive_path(record['archive'])))
                return self._compact(catalog)

    def _compact(self,catalog):
        self.need_held()
        need(catalog['schema']=='ach-board-monthly-catalog-v1','catalog schema')
        for record in catalog['archives'].values():self.verify_month(record)
        targets=[];old_archives=[]
        for record in catalog['archives'].values():
            for row in record['files']:
                if (self.folder/row['name']).exists():targets.append((self.payload(row),row))
        for old in catalog.get('retired_archives',[]):
            if old.get('compacted'):continue
            path=self.archive_path(old['archive'])
            if not path.exists():continue
            need(path.resolve().parent==self.archive_folder,'retired archive escaped')
            regular(path);need(sha(path)==old['sha256'],'retired archive changed')
            current=catalog['archives'][old['month']]
            need(current['archive']!=old['archive'],'current archive cannot be retired')
            members={r['name']:r for r in current['files']}
            need(all(r['name'] in members and members[r['name']]['sha256']==r['sha256']
                     and members[r['name']]['size']==r['size'] for r in old['files']),'retired archive has unique payloads')
            if old.get('historical_index'):
                need(current.get('historical_index',{}).get('sha256')==old['historical_index']['sha256'],'historical index not preserved')
            old_archives.append((path,old))
        # All sources pass before any is removed. Recheck each immediately.
        for path,row in targets:
            self.payload(row);remove_verified(path,row['size'],row['sha256'])
        for path,old in old_archives:
            remove_verified(path,old['bytes'],old['sha256'])
            tombstone={key:old[key] for key in ('archive','sha256','month','manifest_sha256')}
            old.clear();old.update(**tombstone,compacted=True)
        if old_archives:publish(self.catalog_path(),catalog)
        return dict(removed_files=len(targets),removed_bytes=sum(r['size'] for p,r in targets),removed_superseded_archives=len(old_archives))

    def restore(self,name=None,month=None):
        with self.transaction():return self._restore(name,month)

    def _restore(self,name,month):
        self.need_held()
        need(bool(name)^bool(month),'choose exactly one --file or --month')
        if name:member_name(name)
        catalog=read(self.catalog_path());selected=[]
        for key,record in catalog['archives'].items():
            rows=[r for r in record['files'] if r['name']==name] if name else (record['files'] if month==key else [])
            if rows:
                self.verify_month(record)
                for row in rows:
                    destination=self.folder/row['name']
                    if destination.exists():self.payload(row)
                    else:selected.append((record,row))
        need(any(r['name']==name for rec in catalog['archives'].values() for r in rec['files']) if name else month in catalog['archives'],'archive entry not found')
        for record,row in selected:
            with tempfile.TemporaryDirectory(prefix='.restore-',dir=self.folder) as tmp:
                stage=Path(tmp).resolve();need(stage.parent==self.folder,'restore directory escaped')
                self.command(['x','-y','-bb0',str(self.archive_path(record['archive'])),row['name'],'-o'+str(stage)])
                file=stage/row['name'];regular(file);need(sha(file)==row['sha256'],'restore digest mismatch')
                destination=self.folder/row['name'];need(not destination.exists(),'restore target appeared concurrently')
                # Same-volume link creation is atomic and refuses an existing
                # destination. Temp cleanup removes only the staging link.
                os.link(file,destination)
        return dict(restored_files=len(selected))

    # ---- interrupted-maintenance diagnostics and explicit recovery ----------

    def load_catalog(self):
        """(catalog, problem). An absent catalog is an empty first generation, not a problem."""
        path=self.archive_folder/CATALOG
        if not path.exists() and not path.is_symlink():
            return dict(schema='ach-board-monthly-catalog-v1',archives={},retired_archives=[]),None
        try:
            regular(path);catalog=read(path)
            need(isinstance(catalog,dict) and catalog.get('schema')=='ach-board-monthly-catalog-v1',
                 'unsupported catalog schema: '+str(catalog.get('schema') if isinstance(catalog,dict) else type(catalog).__name__))
            need(isinstance(catalog.get('archives'),dict) and isinstance(catalog.get('retired_archives',[]),list),'catalog layout')
            for month,record in catalog['archives'].items():
                need(re.fullmatch(r'\d{4}-\d{2}',month) is not None and isinstance(record['archive'],str)
                     and isinstance(record['files'],list) and isinstance(record['sha256'],str),'catalog record layout')
            for record in catalog.get('retired_archives',[]):need(isinstance(record['archive'],str),'catalog retired layout')
        except (OSError,ValueError,KeyError,TypeError) as error:
            return None,str(error)
        catalog.setdefault('retired_archives',[])
        return catalog,None

    def scan_archives(self,catalog):
        """Classify *.7z files that the catalog does not reference. Without a catalog all are 'unknown'."""
        known=set()
        if catalog:
            known={r['archive'].casefold() for r in catalog['archives'].values()}
            known|={r['archive'].casefold() for r in catalog['retired_archives']}
        found=dict(pending=[],candidate=[],unknown=[])
        if not self.archive_folder.is_dir():return found
        for path in sorted(self.archive_folder.iterdir()):
            if not path.name.lower().endswith('.7z') or path.name.casefold() in known:continue
            kind='pending' if PENDING_NAME.fullmatch(path.name) else 'candidate' if ARCHIVE_NAME.fullmatch(path.name) else 'unknown'
            found[kind].append(path)
        return found

    def archive_evidence(self,path,integrity):
        evidence=dict(bytes=None,sha256=None)
        try:
            regular(path);evidence.update(bytes=path.stat().st_size,sha256=sha(path))
        except (OSError,ValueError) as error:
            evidence['problem']=str(error);return evidence
        if integrity: # read-only 7z commands: list and test, no extraction
            try:
                listed=self.command(['l','-slt','-ba','-sccUTF-8',str(path)])
                need('MANIFEST.json' in [l[7:] for l in listed.splitlines() if l.startswith('Path = ')],'no MANIFEST.json member')
                self.command(['t','-bb0','-sccUTF-8',str(path)])
                evidence['structure']='ok'
            except (ValueError,OSError,subprocess.SubprocessError) as error:
                evidence['structure']='failed: '+str(error)[:300]
        return evidence

    def identical_elsewhere(self,path,size,digest):
        names=[]
        for other in sorted(self.archive_folder.iterdir()):
            if other.name==path.name or not other.name.lower().endswith('.7z'):continue
            try:
                regular(other)
                if other.stat().st_size==size and sha(other)==digest:names.append(other.name)
            except (OSError,ValueError):continue
        return names

    def inventory_state(self,month,record):
        path=self.folder/f'{month}.md'
        if not path.exists():return 'missing'
        try:return 'current' if path.read_text(encoding='utf-8')==self.inventory_text(month,record) else 'stale'
        except (OSError,ValueError):return 'stale'

    def inspect(self,integrity=True):
        """Read-only diagnosis; never takes the transaction lock or changes any file.

        Findings carry code, severity, subject, detail, the recover() action that
        could address them (or None) and supporting evidence. 7z list/test runs
        for unreferenced archives unless integrity is False.
        """
        findings=[];behind=[]
        def add(code,severity,subject,detail,action=None,**evidence):
            findings.append(dict(code=code,severity=severity,subject=subject,detail=detail,action=action,evidence=evidence))
        info=self.lock_info()
        if info and info['holder']!='absent':
            facts={k:info.get(k) for k in ('format','pid','pid_state','host','token','created','sha256')}
            if info['this_manager'] or info['holder']=='live':
                add('lock-held','info',LOCK_NAME,'transaction lock is held by a live owner; wait for it',**facts)
            elif info['holder']=='unknown':
                add('ambiguous-lock','warning',LOCK_NAME,'ownership cannot be proved on this platform; remove it manually only '
                    'after confirming no archive command is running',**facts)
            else:
                ok,reason,needs=lock_clearance(info,None)
                if ok:add('stale-lock','warning',LOCK_NAME,'no live process holds the lock file: '+reason,'clear-stale-lock',**facts)
                else:add('ambiguous-lock','warning',LOCK_NAME,reason,'clear-stale-lock',needs_confirmation=needs,
                         confirm_sha256=info['sha256'] if needs else None,**facts)
        catalog,problem=self.load_catalog()
        if problem:
            unsupported=problem.startswith('unsupported catalog schema')
            add('catalog-schema-unsupported' if unsupported else 'catalog-unreadable','error',CATALOG,problem)
            behind.append('unsupported-schema' if unsupported else 'unreadable')
        else:
            for month,record in sorted(catalog['archives'].items()):
                try:
                    path=self.archive_path(record['archive']);regular(path)
                    changed=path.stat().st_size!=record.get('bytes') or sha(path)!=record['sha256']
                except FileNotFoundError:
                    add('catalog-archive-missing','error',record['archive'],'published archive is missing',month=month);continue
                except (OSError,ValueError) as error:
                    add('catalog-archive-unsafe','error',record['archive'],str(error),month=month);continue
                if changed:add('catalog-archive-changed','error',record['archive'],'published archive bytes differ from the catalog',month=month)
        scan=self.scan_archives(catalog)
        published={r['sha256']:r['archive'] for r in (catalog['archives'].values() if catalog else [])}
        evidence={p:self.archive_evidence(p,integrity) for kind in scan.values() for p in kind}
        def twins(path):
            ev=evidence[path];found=[]
            if ev['sha256'] in published and published[ev['sha256']]!=path.name:found.append(published[ev['sha256']])
            found+=[o.name for o in evidence if o!=path and evidence[o]['sha256']==ev['sha256'] and ev['sha256'] and o.name!=path.name]
            return sorted(set(found))
        by_month={}
        for path in scan['candidate']:by_month.setdefault(ARCHIVE_NAME.fullmatch(path.name).group(1),[]).append(path.name)
        for path in scan['pending']:
            ev=evidence[path];same=twins(path)
            state='unreadable' if ev.get('problem') else 'duplicate' if same else 'incomplete' if ev.get('structure','ok')!='ok' \
                else 'complete' if ev.get('structure')=='ok' else 'unchecked'
            action={'duplicate':'remove-redundant-pending','complete':'promote-pending','unchecked':'promote-pending',
                    'incomplete':'discard-pending'}.get(state)
            detail={'duplicate':'abandoned pending archive is a byte-identical duplicate of '+', '.join(same)+'; removable',
                    'complete':'abandoned pending archive passes the 7z structure test; promote-pending proves every hash before linking it',
                    'unchecked':'abandoned pending archive; integrity not tested in this inspection',
                    'incomplete':'abandoned pending archive failed its integrity test; it is left untouched unless the operator confirms its digest',
                    'unreadable':'abandoned pending archive is not a regular file; left untouched'}[state]
            add('abandoned-pending-archive','warning',path.name,detail,action,state=state,redundant_with=same,
                needs_confirmation=state=='incomplete',confirm_sha256=ev['sha256'] if state=='incomplete' else None,**ev)
        for path in scan['candidate']:
            ev=evidence[path];month=ARCHIVE_NAME.fullmatch(path.name).group(1)
            rivals=[n for n in by_month[month] if n!=path.name]
            if ev.get('problem') or ev.get('structure','ok')!='ok':
                add('unpublished-archive','warning',path.name,'unreferenced archive does not pass the integrity test; left untouched',
                    None,month=month,**ev)
            else:
                add('unpublished-archive','warning',path.name,'archive is not referenced by the catalog'
                    +('; several unpublished archives exist for this month, so none will be adopted' if rivals else
                      '; adopt-archive proves its manifest and every payload hash before publishing it'),
                    None if rivals else 'adopt-archive',month=month,competing=rivals,**ev)
                behind.append('unpublished-archive:'+path.name)
        for path in scan['unknown']:
            add('unknown-archive','warning',path.name,'archive is neither published nor a recognized pending/unpublished name; '
                'never touched by this tool',None,**evidence[path])
        if catalog:
            stale=[]
            for month,record in sorted(catalog['archives'].items()):
                try:state=self.inventory_state(month,record)
                except ValueError:continue
                if state!='current':
                    stale.append(month)
                    add('stale-inventory' if state=='stale' else 'missing-inventory','warning',f'{month}.md',
                        'generated monthly inventory does not match the published catalog','refresh-inventories',month=month)
            if stale:behind.append('stale-inventories:'+','.join(stale))
        if self.folder.is_dir():
            for path in sorted(self.folder.iterdir()):
                if path.is_dir() and path.name.startswith(('.pack-','.verify-','.restore-')):
                    add('leftover-workspace','info',path.name,'interrupted staging directory; reported only, never removed')
        if self.archive_folder.is_dir():
            for path in sorted(self.archive_folder.glob('.'+CATALOG+'.*')):
                add('catalog-temp-fragment','info',path.name,'unique catalog temporary left by a failed publication; reported only')
        if behind:
            add('old-catalog','warning',CATALOG,'published catalog trails the archive folder: '+'; '.join(behind),reasons=behind)
        counts={}
        for item in findings:counts[item['code']]=counts.get(item['code'],0)+1
        return dict(schema='ach-archive-inspection-v1',read_only=True,
                    ok=not any(f['severity'] in ('warning','error') for f in findings),findings=findings,summary=counts)

    def recover(self,actions,confirm_lock_sha256=None,confirm_discard=None,timeout=None):
        """Perform only the named recovery actions, each behind its own proof.

        clear-stale-lock          lock file reopenable without write sharing (no live owner) and
                                  not belonging to another host; a running recorded pid, or a legacy/
                                  unreadable lock, additionally needs confirm_lock_sha256 == lock digest.
        remove-redundant-pending  pending archive byte-identical to another archive in the folder.
        promote-pending           pending archive that passes full verification; linked (never overwriting)
                                  under its generation name, then the pending name is removed.
        discard-pending           delete a pending archive that fails verification, only when
                                  confirm_discard[name] equals its current SHA-256.
        adopt-archive             publish an unreferenced agent-board-YYYY-MM[-digest].7z into the catalog after the
                                  whole current generation and the archive (inventory, 7z test, extraction, every
                                  payload and manifest hash) verify, it preserves published members, matches its name,
                                  and no loose file differs from it. Ambiguous or failing files are left untouched.
        refresh-inventories       rewrite generated YYYY-MM.md files that disagree with the verified catalog.
        'all' means every action except discard-pending. Loose completed files are never removed.
        Refusals are reported, not raised; running again is idempotent.
        """
        actions=list(dict.fromkeys(actions));need(actions,'name at least one recovery action')
        if 'all' in actions:actions=[*ALL_SAFE_ACTIONS,*[a for a in actions if a!='all' and a not in ALL_SAFE_ACTIONS]]
        for action in actions:need(action in RECOVERY_ACTIONS,'unknown recovery action: '+action)
        confirm_discard=dict(confirm_discard or {})
        report=dict(schema='ach-archive-recovery-v1',actions=actions,performed=[],refused=[])
        if 'clear-stale-lock' in actions:self._clear_stale_lock(confirm_lock_sha256,report)
        later=[a for a in RECOVERY_ACTIONS if a in actions and a!='clear-stale-lock']
        if later:
            try:
                with self.transaction(timeout):
                    for action in later:
                        try:
                            catalog,problem=self.load_catalog()
                            need(problem is None,'catalog unusable, nothing published or removed: '+str(problem))
                            getattr(self,'_recover_'+action.replace('-','_'))(catalog,report,confirm_discard)
                        except (ValueError,OSError,subprocess.SubprocessError) as error:
                            report['refused'].append(dict(action=action,subject='*',reason=str(error)))
            except ArchiveBusy as error:
                report['refused'].append(dict(action=','.join(later),subject=LOCK_NAME,reason=str(error)))
        report['after']=self.inspect(integrity=False)['summary']
        return report

    def _clear_stale_lock(self,confirm,report):
        def refuse(reason,**more):report['refused'].append(dict(action='clear-stale-lock',subject=LOCK_NAME,reason=reason,**more))
        if not self.lock_path.exists():return
        if self.held:return refuse('this manager holds the lock')
        if sys.platform!='win32':
            return refuse('ownership proof needs Windows file-sharing locks; remove the lock manually after confirming no archive command runs')
        try:
            with locked_file(self.lock_path,delete=True) as (stream,kernel,handle):
                facts=lock_facts(stream.read(65536))
                ok,reason,needs=lock_clearance(facts,confirm)
                if not ok:
                    return refuse(reason,needs_confirmation=needs,confirm_sha256=facts['sha256'] if needs else None,
                                  pid=facts.get('pid'),pid_state=facts['pid_state'])
                mark_delete(kernel,handle)
                report['performed'].append(dict(action='clear-stale-lock',subject=LOCK_NAME,proof=reason,
                                                sha256=facts['sha256'],pid=facts.get('pid'),token=facts.get('token')))
        except FileNotFoundError:return
        except OSError as error:
            if getattr(error,'winerror',None) in (5,32,33):return refuse('a live process holds the lock file open; not cleared')
            raise
        except ValueError as error:return refuse(str(error))

    def _prove_archive(self,path,month):
        """Build a catalog record from an unreferenced archive and verify every hash. Caller holds a read lock."""
        try:
            regular(path);size=path.stat().st_size;digest=sha(path)
            with tempfile.TemporaryDirectory(prefix='.verify-',dir=self.folder) as tmp:
                out=Path(tmp).resolve();need(out.parent==self.folder,'verification directory escaped')
                self.command(['x','-y','-bb0','-sccUTF-8',str(path),'MANIFEST.json','-o'+str(out)])
                regular(out/'MANIFEST.json');manifest_digest=sha(out/'MANIFEST.json');manifest=read(out/'MANIFEST.json')
            need(isinstance(manifest,dict) and manifest.get('schema')=='ach-board-monthly-manifest-v1'
                 and manifest.get('month')==month,'manifest does not describe month '+month)
            rows=manifest['files'];need(isinstance(rows,list) and rows,'manifest lists no files')
            seen=set()
            for row in rows:
                name=member_name(row['name']);need(name.casefold() not in seen,'duplicate manifest member');seen.add(name.casefold())
                need(row['path']=='agent-board/completed/'+name and type(row['size']) is int
                     and re.fullmatch(r'[0-9a-f]{64}',row['sha256']) is not None,'malformed manifest row: '+name)
            record=dict(month=month,archive=path.name,sha256=digest,bytes=size,manifest_sha256=manifest_digest,files=rows,
                        historical_index=manifest.get('historical_index'),adopted_by='recover')
            self.verify_month(record)
            return record
        except (KeyError,TypeError,AttributeError) as error:
            raise ValueError('malformed archive manifest: '+repr(error)) from None

    def _check_generation(self,record,catalog):
        month=record['month'];match=ARCHIVE_NAME.fullmatch(record['archive']);suffix=match.group(2)
        inherited=catalog['archives'].get(month)
        if suffix:
            need(record['manifest_sha256'][:16]==suffix,'archive name does not match its embedded manifest digest')
            need(inherited is not None,'suffixed generation names a month that is not published')
        else:need(inherited is None,'first-generation archive name conflicts with the published month')
        new={r['name']:r for r in record['files']}
        if inherited:
            need(inherited['archive']!=record['archive'],'archive is already published')
            need(record['manifest_sha256']!=inherited['manifest_sha256'],'duplicate of the published generation')
            need(all(n in new and new[n]['sha256']==r['sha256'] and new[n]['size']==r['size']
                     for n,r in ((x['name'],x) for x in inherited['files'])),'archive does not preserve published members')
            if inherited.get('historical_index'):
                need((record.get('historical_index') or {}).get('sha256')==inherited['historical_index']['sha256'],
                     'archive does not preserve the historical index')
        for other,rec in catalog['archives'].items():
            if other!=month:need(not any(r['name'] in new for r in rec['files']),'a member is already archived under month '+other)
        for row in record['files']:
            if (self.folder/row['name']).exists() or (self.folder/row['name']).is_symlink():
                try:self.payload(row)
                except ValueError as error:raise ValueError('loose file differs from the archived member: '+str(error)) from None

    def _recover_remove_redundant_pending(self,catalog,report,confirm):
        for path in self.scan_archives(catalog)['pending']:
            try:
                regular(path);size=path.stat().st_size;digest=sha(path);same=self.identical_elsewhere(path,size,digest)
                if not same:continue
                remove_verified(path,size,digest)
                report['performed'].append(dict(action='remove-redundant-pending',subject=path.name,identical_to=same,sha256=digest))
            except (OSError,ValueError) as error:
                report['refused'].append(dict(action='remove-redundant-pending',subject=path.name,reason=str(error)))

    def _recover_promote_pending(self,catalog,report,confirm):
        for path in self.scan_archives(catalog)['pending']:
            month=PENDING_NAME.fullmatch(path.name).group(1)
            try:
                catalog,problem=self.load_catalog();need(problem is None,'catalog unusable: '+str(problem))
                with ExitStack() as hold:
                    hold.enter_context(locked_file(path)) # writers and renames excluded while proving and linking
                    record=self._prove_archive(path,month)
                    name=f'agent-board-{month}'+('-'+record['manifest_sha256'][:16] if month in catalog['archives'] else '')+'.7z'
                    destination=self.archive_path(name)
                    need(not destination.exists() and not destination.is_symlink(),'promotion target already exists: '+name)
                    record['archive']=name;self._check_generation(record,catalog)
                    os.link(path,destination) # atomic; refuses an existing target
                remove_verified(path,record['bytes'],record['sha256'])
                report['performed'].append(dict(action='promote-pending',subject=path.name,archive=name,sha256=record['sha256']))
            except (OSError,ValueError,subprocess.SubprocessError) as error:
                report['refused'].append(dict(action='promote-pending',subject=path.name,reason=str(error)))

    def _recover_discard_pending(self,catalog,report,confirm):
        pending={p.name:p for p in self.scan_archives(catalog)['pending']}
        for name in sorted(set(confirm)-set(pending)):
            report['refused'].append(dict(action='discard-pending',subject=name,reason='not a pending archive in this folder'))
        for name,path in sorted(pending.items()):
            if name not in confirm:continue
            try:
                regular(path);size=path.stat().st_size;digest=sha(path)
                need(confirm[name]==digest,'confirmed digest does not match the pending archive')
                complete=False
                with locked_file(path):
                    try:self._prove_archive(path,PENDING_NAME.fullmatch(name).group(1));complete=True
                    except ValueError:pass # verification failure is what makes it discardable
                need(not complete,'pending archive verifies completely; promote it instead of discarding')
                remove_verified(path,size,digest)
                report['performed'].append(dict(action='discard-pending',subject=name,sha256=digest))
            except (OSError,ValueError,subprocess.SubprocessError) as error:
                report['refused'].append(dict(action='discard-pending',subject=name,reason=str(error)))

    def _recover_adopt_archive(self,catalog,report,confirm):
        by_month={}
        for path in self.scan_archives(catalog)['candidate']:
            by_month.setdefault(ARCHIVE_NAME.fullmatch(path.name).group(1),[]).append(path)
        if not by_month:return
        work=json.loads(json.dumps(catalog))
        for record in work['archives'].values():self.verify_month(record) # the generation being extended must be intact
        proven=[]
        with ExitStack() as hold:
            for month,paths in sorted(by_month.items()):
                if len(paths)>1:
                    for path in paths:
                        report['refused'].append(dict(action='adopt-archive',subject=path.name,
                                                      reason='ambiguous: %d unpublished archives for %s'%(len(paths),month)))
                    continue
                path=paths[0]
                try:
                    hold.enter_context(locked_file(path)) # held until the new catalog is published
                    record=self._prove_archive(path,month);self._check_generation(record,work)
                except (OSError,ValueError,subprocess.SubprocessError) as error:
                    report['refused'].append(dict(action='adopt-archive',subject=path.name,reason=str(error)));continue
                inherited=work['archives'].get(month)
                if inherited:work['retired_archives'].append(inherited)
                work['archives'][month]=record;proven.append((record,inherited))
            if not proven:return
            publish(self.catalog_path(),work)
            self.write_inventories(work,months={r['month'] for r,_ in proven})
            for record,inherited in proven:
                report['performed'].append(dict(action='adopt-archive',subject=record['archive'],month=record['month'],
                    files=len(record['files']),sha256=record['sha256'],replaced=inherited['archive'] if inherited else None))
            report['verified']=self.verify()

    def _recover_refresh_inventories(self,catalog,report,confirm):
        stale=[m for m,r in sorted(catalog['archives'].items()) if self.inventory_state(m,r)!='current']
        if not stale:return
        self.verify() # inventories only ever describe a fully verified catalog
        self.write_inventories(catalog,months=set(stale))
        report['performed'].append(dict(action='refresh-inventories',subject=','.join(stale)))

def main(argv=None):
    parser=argparse.ArgumentParser(description=__doc__);parser.add_argument('--root',type=Path,default=ROOT)
    parser.add_argument('--seven-zip');parser.add_argument('--lock-timeout',type=float,default=0.0,
        help='seconds to wait for another archive command; default fails immediately with exit 3')
    sub=parser.add_subparsers(dest='mode',required=True)
    p=sub.add_parser('pack');p.add_argument('--plan',type=Path,required=True)
    sub.add_parser('verify');sub.add_parser('compact')
    p=sub.add_parser('restore');p.add_argument('--file');p.add_argument('--month')
    p=sub.add_parser('inspect',help='read-only diagnosis of locks, unpublished/pending archives and catalog age (exit 1 if action needed)')
    p.add_argument('--no-integrity',action='store_true',help='skip 7z list/test of unreferenced archives')
    p=sub.add_parser('recover',help='perform explicitly named recovery actions; refusals are reported')
    p.add_argument('--action',action='append',required=True,choices=[*RECOVERY_ACTIONS,'all'])
    p.add_argument('--confirm-lock-sha256',help='exact digest of a lock that cannot otherwise be proved stale')
    p.add_argument('--confirm-discard',action='append',default=[],metavar='NAME=SHA256',help='pending archive to discard')
    args=parser.parse_args(argv)
    try:
        manager=BoardArchives(args.root,args.seven_zip,args.lock_timeout)
        if args.mode=='inspect':
            result=manager.inspect(integrity=not args.no_integrity);code=0 if result['ok'] else 1
        elif args.mode=='recover':
            confirm=dict(item.split('=',1) for item in args.confirm_discard if '=' in item)
            need(len(confirm)==len(args.confirm_discard),'--confirm-discard needs NAME=SHA256')
            result=manager.recover(args.action,args.confirm_lock_sha256,confirm);code=1 if result['refused'] else 0
        else:
            result=manager.pack(args.plan) if args.mode=='pack' else manager.restore(args.file,args.month) if args.mode=='restore' else getattr(manager,args.mode)()
            code=0
    except ArchiveBusy as error:
        print('archive busy: '+str(error),file=sys.stderr);return 3
    except ValueError as error:
        print('error: '+str(error),file=sys.stderr);return 2
    print(json.dumps(result,indent=2 if args.mode in ('inspect','recover') else None))
    return code

if __name__=='__main__':raise SystemExit(main())
