"""Explicit stopped hybrid-run archive transitions; no native processes are launched.

Archive evidence preserves original bytes. Archived controllers are deliberately
retired: readers must use index.json rather than opening the frozen registry.
"""
from __future__ import annotations
import contextlib
import hashlib
import json
import math
import os
from pathlib import Path
import subprocess
import tempfile
import time
from hybrid_registry import _replace_with_retry


def _hash(path):
    digest=hashlib.sha256()
    with Path(path).open('rb') as stream:
        for block in iter(lambda:stream.read(1024*1024),b''):digest.update(block)
    return digest.hexdigest()


def _digest(value):
    return hashlib.sha256(json.dumps(value,sort_keys=True,separators=(',',':'),allow_nan=False).encode()).hexdigest()


def _read(path):
    return json.loads(Path(path).read_text(encoding='utf-8'))


def _canonical(path):
    from training_retention import _normal_path
    return Path(os.path.abspath(_normal_path(path)))


def _safe(root,path):
    from training_retention import safe_path
    # Preserve this module's CWD-relative semantics before delegating containment
    # and reparse checks; normalize native extended drive/UNC spellings first.
    return safe_path(_canonical(root),_canonical(path),must_exist=False)


def _output_scope(root):
    if any(part.lower() in ('target','.git') for part in root.parts):
        raise ValueError('Cargo targets and version-control paths are protected')
    if (root/'Cargo.toml').exists():raise ValueError('source crate roots are protected')
    for ancestor in (root,*root.parents):
        if not (ancestor/'.git').exists():continue
        try:
            result=subprocess.run(['git','-C',str(ancestor),'ls-files','--cached','--',root.relative_to(ancestor).as_posix()],
                                  capture_output=True,timeout=15,env={**os.environ,'GIT_OPTIONAL_LOCKS':'0'})
        except (OSError,subprocess.SubprocessError) as exc:raise ValueError('cannot verify tracked source exclusion') from exc
        if result.returncode:raise ValueError('cannot verify tracked source exclusion')
        if result.stdout:raise ValueError('tracked source files are protected')
        break


def _write(path,value):
    path=Path(path);_safe(path.parent,path);path.parent.mkdir(parents=True,exist_ok=True)
    data=json.dumps(value,indent=2,sort_keys=True,allow_nan=False).encode()+b'\n'
    fd,name=tempfile.mkstemp(dir=path.parent,prefix='.history-')
    try:
        with os.fdopen(fd,'wb') as stream:stream.write(data);stream.flush();os.fsync(stream.fileno())
        _replace_with_retry(name,path)
    finally:
        if os.path.exists(name):os.unlink(name)


@contextlib.contextmanager
def _locks(root,create=True):
    handles=[]
    try:
        for folder in (root,root/'batch'):
            path=folder/'controller.lock'
            if not folder.exists():continue
            _safe(root,path)
            if not create and not path.exists():continue
            # Existing lock bytes remain unchanged. New lock creation is restricted
            # to apply; preview tests a temporary open only if already present.
            stream=path.open('a+b' if create else 'r+b');handles.append(stream)
            if create and stream.seek(0,2)==0:stream.write(b'\0');stream.flush()
            stream.seek(0)
            try:
                if os.name=='nt':
                    import msvcrt
                    msvcrt.locking(stream.fileno(),msvcrt.LK_NBLCK,1)
                else:
                    import fcntl
                    fcntl.flock(stream.fileno(),fcntl.LOCK_EX|fcntl.LOCK_NB)
            except OSError as exc:raise ValueError('controller lock is held') from exc
        yield
    finally:
        for stream in reversed(handles):stream.close()


def _pins(history):
    path=_safe(history,Path(history)/'pins.json')
    if not path.exists():return {'schema':1,'runs':{}}
    value=_read(path)
    if value.get('schema')!=1 or not isinstance(value.get('runs'),dict):raise ValueError('invalid pins registry')
    return value


def _is_pinned(root,history):
    root=_canonical(root)
    return any(_canonical(key)==root and value.get('pinned') is True for key,value in _pins(history)['runs'].items())


@contextlib.contextmanager
def _pin_lock(history):
    history.mkdir(parents=True,exist_ok=True)
    path=_safe(history,history/'pins.lock');stream=path.open('a+b')
    try:
        if stream.seek(0,2)==0:stream.write(b'\0');stream.flush()
        deadline=time.monotonic()+10
        while True:
            stream.seek(0)
            try:
                if os.name=='nt':
                    import msvcrt
                    msvcrt.locking(stream.fileno(),msvcrt.LK_NBLCK,1)
                else:
                    import fcntl
                    fcntl.flock(stream.fileno(),fcntl.LOCK_EX|fcntl.LOCK_NB)
                break
            except OSError as exc:
                if time.monotonic()>=deadline:raise ValueError('history pin registry is locked; retry pin operation') from exc
                time.sleep(.025)
        yield
    finally:stream.close()


def set_pin(root,history_root,pinned=True):
    root=_safe(root,root);history=_safe(history_root,history_root)
    key=str(root)
    with _pin_lock(history):
        pins=_pins(history)
        # Path equality preserves case-insensitive Win32 identity without
        # rewriting source paths that are keys in frozen identity manifests.
        for existing in list(pins['runs']):
            if _canonical(existing)==root:pins['runs'].pop(existing)
        if pinned:pins['runs'][key]={'pinned':True}
        _write(history/'pins.json',pins)
    return {'run':key,'pinned':bool(pinned)}


def _pid_exited(pid):
    """Fail closed on inaccessible/unknown process identity; never signal it."""
    if type(pid)!=int or pid<=0:return False
    if os.name=='nt':
        import ctypes
        from ctypes import wintypes
        kernel=ctypes.WinDLL('kernel32',use_last_error=True)
        kernel.OpenProcess.argtypes=[wintypes.DWORD,wintypes.BOOL,wintypes.DWORD];kernel.OpenProcess.restype=wintypes.HANDLE
        kernel.WaitForSingleObject.argtypes=[wintypes.HANDLE,wintypes.DWORD];kernel.WaitForSingleObject.restype=wintypes.DWORD
        kernel.CloseHandle.argtypes=[wintypes.HANDLE]
        handle=kernel.OpenProcess(0x100000,False,pid)
        if not handle:return ctypes.get_last_error()==87
        try:return kernel.WaitForSingleObject(handle,0)==0
        finally:kernel.CloseHandle(handle)
    try:os.kill(pid,0)
    except ProcessLookupError:return True
    except OSError:return False
    return False


def _stopped(root):
    if not (root/'plan.json').is_file() or not (root/'state.json').is_file():raise ValueError('unrecognized training root')
    plan=_read(_safe(root,root/'plan.json'));state=_read(_safe(root,root/'state.json'))
    if plan.get('schema_version')!=1 or not all(k in plan for k in ('panel','controller','frozen_sha256','batch_workers','pipeline_workers')):
        raise ValueError('unrecognized training root')
    controller=_safe(root,plan['controller'])
    bound_controllers={_canonical(path) for path in plan['frozen_sha256']}
    if not controller.is_relative_to(root/'frozen') or controller not in bound_controllers:
        raise ValueError('unrecognized frozen training controller')
    if state.get('stage') not in ('stopped','completed','expired') or not isinstance(state.get('active'),dict):
        raise ValueError('active or unknown run is protected')
    if state['active']:
        if plan.get('deadline_epoch',math.inf)>time.time():raise ValueError('recoverable active metadata is protected')
        for job in state['active'].values():
            if not isinstance(job,dict) or not job.get('folder'):raise ValueError('unknown active process is protected')
            folder=_safe(root,Path(job['folder']));final=folder/'final-process.json';start=folder/'start-process.json'
            terminal=final.is_file() and _read(final).get('actual_exit_code') is not None
            if not terminal and (not start.is_file() or not _pid_exited(_read(start).get('pid'))):
                raise ValueError('active native process is protected')
    if state.get('stop_reason') not in ('deadline','completed','expired','stop_at','finished'):
        if not isinstance(plan.get('deadline_epoch'),(int,float)) or plan['deadline_epoch']>time.time():
            raise ValueError('interrupted/recoverable run with future deadline is protected')
    if state.get('plan_sha256')!=_hash(root/'plan.json'):raise ValueError('plan identity changed')
    if (root/'archive.json').exists():raise ValueError('run is already archived')
    batch=root/'batch/state.json'
    if batch.exists() and _read(batch).get('active'):
        raise ValueError('active batch is protected')
    for start in root.rglob('start-process.json'):
        _safe(root,start)
        final=start.with_name('final-process.json')
        if not final.is_file() or _read(final).get('actual_exit_code') is None:
            if not _pid_exited(_read(start).get('pid')):
                raise ValueError('native process lacks authoritative exit proof')
    return plan,state


def _files(root):
    """Stat every file once. The root and its ancestors are validated once; each
    directory is validated by its own link check before the walk descends into
    it, so a file's ancestor chain is never re-checked per file (ACH-1176: that
    re-check cost 119 s on an 87,621-file campaign)."""
    from training_retention import _is_reparse,_normal_path
    def spelled(name):
        # Per-entry Windows spelling rules (trailing dot/space aliases, reserved names, streams) without
        # re-checking ancestors: the prefix component keeps the multi-part stream rule meaningful.
        _normal_path(os.path.join('x',name))
    root=_safe(root,root);rows=[]
    for base,dirs,names in os.walk(root,followlinks=False):
        base=Path(base)
        for name in dirs:
            spelled(name)
            if name.lower() in ('target','.git'):raise ValueError('Cargo target or version-control subtree is protected')
            if _is_reparse(base/name):raise ValueError('symlink/reparse path is protected: '+str(base/name))
        for name in names:
            spelled(name)
            path=base/name
            if _is_reparse(path):raise ValueError('symlink/reparse path is protected: '+str(path))
            if name=='controller.lock':continue
            info=path.stat();rows.append({'path':path.relative_to(root).as_posix(),'size':info.st_size,'mtime_ns':info.st_mtime_ns})
    return sorted(rows,key=lambda row:row['path'])


def _selected(root,registry,keep_top):
    candidates=list(registry.get('candidates',{}).values());chosen={}
    for branch in sorted({c['branch'] for c in candidates}):
        group=[c for c in candidates if c['branch']==branch];available=[]
        for c in group:
            path=_safe(root,Path(c['actor']))
            if path.exists() and _hash(path)==c.get('actor_sha256'):available.append(c)
        if not available:continue
        for c in (min(available,key=lambda c:c['version']),max(available,key=lambda c:c['version'])):chosen[c['id']]=c
        seen=set();count=0
        for c in sorted(available,key=lambda c:(-c.get('mean_score',-math.inf),c['actor_sha256'])):
            if c.get('pinned'):chosen[c['id']]=c
            complete=c.get('status')=='qualified' and set(c.get('results',{}))==set(registry['panel_ids'])
            if complete and c['actor_sha256'] not in seen and count<keep_top:
                chosen[c['id']]=c;seen.add(c['actor_sha256']);count+=1
    return list(chosen.values())


def _preview_run(root,history_root,keep_top=3):
    root=_safe(root,root);history=_safe(history_root,history_root)
    if history.is_relative_to(root) or root.is_relative_to(history):raise ValueError('history and run roots must be separate')
    if type(keep_top)!=int or keep_top<0:raise ValueError('invalid keep_top')
    _output_scope(root)
    plan,state=_stopped(root)
    if _is_pinned(root,history):raise ValueError('full run is pinned')
    files=_files(root)
    if any(any(part.lower() in ('target','.git') for part in Path(row['path']).parts) for row in files):
        raise ValueError('Cargo target or version-control subtree is protected')
    registry=_read(root/'registry.json');selected=_selected(root,registry,keep_top)
    keep_models={str(_safe(root,Path(c[field]))).lower() for c in selected for field in ('actor','checkpoint') if c.get(field)}
    # Selected checkpoint/replay dependencies override disposable-file rules.
    dependency_paths=set();pending=[root/rel for rel in (r['path'] for r in files) if ('frozen' in Path(rel).parts or 'replay' in rel.lower())]
    pending += [Path(c[field]) for c in selected for field in ('actor','checkpoint') if c.get(field)]
    visited=set()
    while pending:
        path=_safe(root,pending.pop())
        if path in visited:continue
        visited.add(path)
        if not path.is_file() or path.suffix!='.json':continue
        try:value=_read(path)
        except (ValueError,UnicodeError):continue
        stack=[value]
        while stack:
            item=stack.pop()
            if isinstance(item,dict):stack.extend(item.values())
            elif isinstance(item,list):stack.extend(item)
            elif isinstance(item,str):
                from training_retention import _normal_path
                try:
                    ref=_normal_path(item)
                    if not ref.is_absolute():ref=path.parent/ref
                    ref=_canonical(ref)
                except ValueError:continue # JSON labels/URLs are not file references.
                if ref.is_relative_to(root) and ref.exists():
                    ref=_safe(root,ref)
                    if ref.is_file():dependency_paths.add(ref);pending.append(ref)
    discard=[];preserve=[];discard_bytes=0
    for row in files:
        rel=Path(row['path']);path=root/rel
        saved=any('replay' in p.lower() or p.lower() in ('review','saved','pins') for p in rel.parts)
        raw=rel.name in ('experience.json','trajectories.json','trajectory.json','trajectories.jsonl','experience.jsonl')
        old_model=rel.parts[0]=='candidates' and rel.name in ('actor.json','checkpoint.json') and str(path).lower() not in keep_models
        disposable=not saved and (raw or old_model) and 'frozen' not in rel.parts and path not in dependency_paths
        (discard if disposable else preserve).append(row['path'])
        if disposable:discard_bytes+=row['size']
    fingerprint={'files':files,'plan_sha256':_hash(root/'plan.json'),'state_sha256':_hash(root/'state.json'),'registry_sha256':_hash(root/'registry.json')}
    value={'schema':1,'run':str(root),'history_root':str(history),'keep_top':keep_top,'fingerprint':fingerprint,
           'selected':selected,'preserve':preserve,'delete':discard,'estimated_reclaimed_bytes':discard_bytes,
           'resumable':False,'transition':'retire frozen controller; original evidence archived'}
    value['preview_sha256']=_digest(value)
    return value


def preview_run(root,history_root,keep_top=3):
    root=_safe(root,root)
    with _locks(root,create=False):return _preview_run(root,history_root,keep_top)


def _panel_rows(root,plan,archive=None):
    rows=[]
    for case in plan['panel']:
        row={k:case.get(k) for k in ('id','seed','scenario_sha256','map_sha256','catalog_sha256')}
        scenario=case.get('scenario')
        if scenario:
            path=_safe(root,Path(scenario))
            physical=archive/'evidence'/path.relative_to(root) if archive else path
            row['scenario_sha256']=_hash(physical);document=_read(physical)
            for key in ('map','catalog'):
                ref=document.get(key+'_path')
                if ref:
                    target=Path(ref) if Path(ref).is_absolute() else path.parent/ref
                    target=_safe(root,target)
                    physical=archive/'evidence'/target.relative_to(root) if archive else target
                    row[key+'_sha256']=_hash(physical)
        rows.append(row)
    return rows


def _panel_identity(root,plan):return _digest(_panel_rows(root,plan))


def _role(plan):
    if plan.get('smoke') or plan.get('qualification'):return 'qualification'
    return plan.get('role',plan.get('purpose','training'))


def _archive_dir(root,history):
    return history/'sessions'/hashlib.sha256(str(root).encode()).hexdigest()[:24]


def apply_preview(preview,history_root):
    history=_safe(history_root,history_root);root=_safe(preview['run'],preview['run'])
    if str(history)!=preview.get('history_root'):raise ValueError('history root differs from preview')
    unsigned={k:v for k,v in preview.items() if k!='preview_sha256'}
    if _digest(unsigned)!=preview.get('preview_sha256'):raise ValueError('preview was changed')
    archive=_safe(history,_archive_dir(root,history));receipt=archive/'index.json'
    if _is_pinned(root,history):raise ValueError('full run is pinned')
    _output_scope(root)
    with _locks(root):
        if receipt.exists():
            index=_read(receipt)
            if index['preview_sha256']!=preview['preview_sha256']:raise ValueError('conflicting archive transition')
            if _canonical(index['run'])!=root or _canonical(index['archive'])!=archive:raise ValueError('archive context changed')
            if _read(_safe(history,archive/'preview.json'))!=preview:raise ValueError('durable archive preview changed')
            _archived_context(history,archive,index)
        else:
            current=_preview_run(root,history,preview['keep_top'])
            if current!=preview:raise ValueError('run changed since preview')
            plan,state=_stopped(root)
            for path,digest in plan['frozen_sha256'].items():
                if _hash(_safe(root,Path(path)))!=digest:raise ValueError('frozen dependency changed')
            evidence=[]
            for rel in preview['preserve']:
                source=_safe(root,root/rel);destination=_safe(history,archive/'evidence'/rel)
                destination.parent.mkdir(parents=True,exist_ok=True)
                # Atomic export; an interrupted copy cannot become published evidence.
                content_hash=hashlib.sha256();size=0
                fd,name=tempfile.mkstemp(dir=destination.parent,prefix='.export-')
                try:
                    with os.fdopen(fd,'wb') as stream, source.open('rb') as original:
                        for block in iter(lambda:original.read(1024*1024),b''):
                            stream.write(block);content_hash.update(block);size+=len(block)
                        stream.flush();os.fsync(stream.fileno())
                    _replace_with_retry(name,destination)
                finally:
                    if os.path.exists(name):os.unlink(name)
                digest=content_hash.hexdigest()
                if _hash(destination)!=digest:raise ValueError('archive copy verification failed')
                evidence.append({'path':rel,'sha256':digest,'size':size})
            identities=dict(plan.get('identities',{}))
            if 'trainer_sha256' not in identities and plan.get('trainer'):
                identities['trainer_sha256']=_hash(_safe(root,Path(plan['trainer'])))
            if 'catalog_sha256' not in identities and (root/'batch/plan.json').exists():
                catalog=_read(root/'batch/plan.json').get('catalog')
                if catalog:identities['catalog_sha256']=_hash(_safe(root,Path(catalog)))
            identities.setdefault('feature_identity','ach-platoon-features-v3');identities.setdefault('reward_identity','resource_value_v1')
            candidates=[]
            for original in preview['selected']:
                c=dict(original)
                for field in ('actor','checkpoint'):
                    if not c.get(field):continue
                    rel=_safe(root,Path(c[field])).relative_to(root);c[field]=str(archive/'evidence'/rel)
                    if _hash(c[field])!=original[field+'_sha256']:raise ValueError('model hash mismatch')
                    document=_read(c[field])
                    if field=='actor':
                        from training_sources import validate_actor
                        validate_actor(document)
                c.update(identities)
                c.update(run=str(root),completed_utc=plan.get('created_utc',state.get('completed_utc',plan.get('stop_at'))),
                         panel_identity=_panel_identity(root,plan),panel_rows=_panel_rows(root,plan),panel_ids=_read(root/'registry.json')['panel_ids'],archive=str(archive))
                c.update(result_count=len(c.get('results',{})),role=_role(plan),
                         identities=identities)
                candidates.append(c)
            index={'schema':1,'run':str(root),'archive':str(archive),'resumable':False,'preview_sha256':preview['preview_sha256'],
                   'candidates':candidates,'evidence':evidence,'identities':identities,'delete_pending':True,
                   'managed':plan.get('retention',{}).get('schema')==1 and plan.get('retention',{}).get('enabled') is True and _role(plan)=='training' and state.get('active')=={} and state.get('stop_reason') in ('deadline','completed','expired','stop_at','finished')}
            index['disposed']=[dict(path=rel,size=(root/rel).stat().st_size,sha256=_hash(_safe(root,root/rel)),reason='stopped archive disposal') for rel in preview['delete']]
            _write(archive/'preview.json',preview)
            _write(receipt,index)
        # Validate every published archive byte before source deletion, including retries.
        for item in index['evidence']:
            if _hash(_safe(history,archive/'evidence'/item['path']))!=item['sha256']:raise ValueError('archive evidence changed')
        expected={r['path']:r for r in preview['fingerprint']['files']}
        source_hashes={r['path']:r['sha256'] for r in index['evidence']+index['disposed']}
        # Validate all surviving source bytes before retiring any entry point,
        # including retries after a previous partially completed transition.
        for rel,row in expected.items():
            path=_safe(root,root/rel)
            if not path.exists():continue
            info=path.stat()
            if info.st_size!=row['size'] or info.st_mtime_ns!=row['mtime_ns'] or _hash(path)!=source_hashes[rel]:
                raise ValueError('source changed before archive deletion')
        if _is_pinned(root,history):raise ValueError('full run became pinned')
        _write(root/'archive.json',{'schema':1,'archive':str(archive),'resumable':False,'preview_sha256':preview['preview_sha256']})
        # Retire entry points before deleting any other source. Never leave an old
        # controller with a seemingly healthy registry after a partial transition.
        ordered=['plan.json','state.json']+[r['path'] for r in preview['fingerprint']['files'] if r['path'] not in ('plan.json','state.json')]
        for rel in ordered:
            path=_safe(root,root/rel)
            if not path.exists():continue
            if _is_pinned(root,history):raise ValueError('full run became pinned')
            info=path.stat();row=expected[rel]
            if info.st_size!=row['size'] or info.st_mtime_ns!=row['mtime_ns']:raise ValueError('source changed during archive transition')
            if _hash(path)!=source_hashes[rel]:raise ValueError('source bytes changed during archive transition')
            try:path.unlink()
            except OSError as exc:
                index['pending_error']={'path':rel,'error':str(exc),'retry_plan':str(archive/'preview.json')}
                _write(receipt,index)
                raise
        index['delete_pending']=False;index.pop('pending_error',None);_write(receipt,index)
    for base,dirs,names in os.walk(root,topdown=False,followlinks=False):
        for name in dirs:
            path=_safe(root,Path(base)/name)
            try:path.rmdir()
            except OSError:pass # only empty directories; controller lock files survive.
    return {'run':str(root),'archive':str(archive),'resumable':False,'reclaimed_bytes':preview['estimated_reclaimed_bytes']}


def _archived_context(history,folder,index):
    root=_safe(index['run'],index['run'])
    if _canonical(index['archive'])!=folder or _archive_dir(root,history)!=folder:
        raise ValueError('archive source/destination context changed')
    if root.is_relative_to(history) or history.is_relative_to(root):raise ValueError('overlapping archive context')
    preview=_read(_safe(history,folder/'preview.json'))
    if preview.get('schema')!=1 or preview.get('run')!=str(root) or preview.get('history_root')!=str(history):
        raise ValueError('durable preview context changed')
    unsigned={key:value for key,value in preview.items() if key!='preview_sha256'}
    if _digest(unsigned)!=preview.get('preview_sha256') or index.get('preview_sha256')!=preview['preview_sha256']:
        raise ValueError('durable preview hash changed')
    evidence=_safe(history,folder/'evidence')
    for name,key in (('plan.json','plan_sha256'),('state.json','state_sha256'),('registry.json','registry_sha256')):
        if _hash(_safe(history,evidence/name))!=preview['fingerprint'][key]:raise ValueError('original archive authority changed: '+name)
    plan=_read(evidence/'plan.json');state=_read(evidence/'state.json');registry=_read(evidence/'registry.json')
    if state.get('plan_sha256')!=preview['fingerprint']['plan_sha256']:raise ValueError('original plan binding changed')
    for original_path,digest in plan['frozen_sha256'].items():
        path=folder/'evidence'/_safe(root,Path(original_path)).relative_to(root)
        if _hash(_safe(history,path))!=digest:raise ValueError('original frozen archive input changed')
    return root,preview,plan,state,registry


def _archive_model_path(root,folder,value):
    return folder/'evidence'/_safe(root,Path(value)).relative_to(root)


def _archive_identities(root,folder,plan):
    identities=dict(plan.get('identities',{}))
    if 'trainer_sha256' not in identities and plan.get('trainer'):
        identities['trainer_sha256']=_hash(_archive_model_path(root,folder,plan['trainer']))
    batch=folder/'evidence/batch/plan.json'
    if 'catalog_sha256' not in identities and batch.exists():
        catalog=_read(batch).get('catalog')
        if catalog:identities['catalog_sha256']=_hash(_archive_model_path(root,folder,catalog))
    identities.setdefault('feature_identity','ach-platoon-features-v3');identities.setdefault('reward_identity','resource_value_v1')
    return identities


def _validate_archive_candidate(candidate,root,folder,preview,plan,registry):
    original=registry['candidates'][candidate['id']]
    if candidate['id'] not in {row['id'] for row in preview['selected']}:raise ValueError('candidate was not selected for export')
    for field in ('id','branch','version','status','results','mean_score','actor_sha256','checkpoint_sha256'):
        if candidate.get(field)!=original.get(field):raise ValueError('candidate differs from original registry: '+field)
    if not isinstance(original.get('branch'),str) or not original['branch'] or type(original.get('version'))!=int or original['version']<0:
        raise ValueError('invalid original candidate branch/version')
    for field in ('actor','checkpoint'):
        value=original.get(field);expected=str(_archive_model_path(root,folder,value)) if value else None
        if candidate.get(field)!=expected:raise ValueError('candidate export path differs from original registry')
        digest=original.get(field+'_sha256')
        if value and (not isinstance(digest,str) or len(digest)!=64 or any(c not in '0123456789abcdef' for c in digest)):
            raise ValueError('invalid original model hash')
    ids=registry['panel_ids']
    if ids!=[row['id'] for row in plan['panel']] or candidate.get('panel_ids')!=ids:
        raise ValueError('candidate panel differs from original evidence')
    results=original.get('results',{})
    if candidate.get('result_count')!=len(results):raise ValueError('candidate result coverage changed')
    if original.get('status')=='qualified':
        if set(results)!=set(ids) or not ids:raise ValueError('incomplete original evaluation')
        scores=[results[case]['score'] for case in ids]
        if any(type(score) not in (int,float) or not math.isfinite(score) for score in scores):raise ValueError('invalid original score')
        if not math.isclose(math.fsum(score/len(ids) for score in scores),original['mean_score'],rel_tol=1e-12,abs_tol=1e-9):
            raise ValueError('original candidate mean differs from results')
    panel_rows=_panel_rows(root,plan,folder)
    if candidate.get('panel_identity')!=_digest(panel_rows) or candidate.get('panel_rows')!=panel_rows:
        raise ValueError('candidate panel identity changed')
    expected_identities=_archive_identities(root,folder,plan)
    if candidate.get('identities')!=expected_identities or any(candidate.get(key)!=value for key,value in expected_identities.items()):
        raise ValueError('candidate input identity changed')
    if candidate.get('role')!=_role(plan) or candidate.get('run')!=str(root) or candidate.get('archive')!=str(folder):
        raise ValueError('candidate source context changed')
    expected_created=plan.get('created_utc')
    if expected_created is not None and candidate.get('completed_utc')!=expected_created:raise ValueError('candidate session recency changed')


def archive_candidates(history_root,errors=None):
    """Return verified available exports; optionally explain rejected known history."""
    history=_safe(history_root,history_root);rows=[]
    sessions=history/'sessions'
    if not sessions.exists():return rows
    for folder in sessions.iterdir():
        try:
            index=_read(_safe(history,folder/'index.json'))
            if index.get('schema')!=1 or not isinstance(index.get('candidates'),list) or not isinstance(index.get('evidence'),list):
                raise ValueError('invalid archive index schema')
            if any(not isinstance(c,dict) for c in index['candidates']):raise ValueError('invalid archive candidate record')
            root,preview,plan,state,registry=_archived_context(history,folder,index)
            model_paths={str(_archive_model_path(root,folder,c[field])) for c in preview['selected'] for field in ('actor','checkpoint') if c.get(field)}
            for item in index['evidence']:
                path=_safe(history,folder/'evidence'/item['path'])
                if str(path) not in model_paths and _hash(path)!=item['sha256']:raise ValueError('archive input/evidence changed')
        except (OSError,ValueError,KeyError,TypeError) as exc:
            if errors is not None:errors.append({'archive':str(folder),'reason':str(exc)})
            continue
        for candidate in index['candidates']:
            try:
                _validate_archive_candidate(candidate,root,folder,preview,plan,registry)
                actor=_safe(history,Path(candidate['actor']))
                checkpoint=candidate.get('checkpoint')
                if checkpoint and _hash(_safe(history,Path(checkpoint)))!=candidate.get('checkpoint_sha256'):
                    raise ValueError('archived checkpoint missing or changed')
                if not actor.is_file() or _hash(actor)!=candidate['actor_sha256']:
                    raise ValueError('archived actor missing or changed')
                _read(actor);rows.append(candidate)
            except (OSError,ValueError,KeyError,TypeError) as exc:
                if errors is not None:errors.append({'archive':str(folder),'candidate':candidate.get('id'),'reason':str(exc)})
    return rows


def inventory_runs(runs_root):
    root=_safe(runs_root,runs_root);rows=[]
    for path in sorted(root.iterdir()):
        if not path.is_dir():continue
        try:
            _safe(root,path)
            if (path/'archive.json').exists():rows.append({'run':str(path),'status':'archived',**_read(path/'archive.json')});continue
            plan,state=_stopped(path)
            rows.append({'run':str(path),'status':'stopped','managed':bool(plan.get('retention',{}).get('enabled')),
                         'completed_utc':state.get('completed_utc',plan.get('stop_at',plan.get('created_utc',''))),
                         'bytes':sum(row['size'] for row in _files(path))})
        except (ValueError,OSError,KeyError,TypeError) as exc:rows.append({'run':str(path),'status':'protected','reason':str(exc)})
    return rows


def _pending_managed_archives(runs,history):
    pending=[];errors=[];sessions=history/'sessions'
    if not sessions.exists():return pending,errors
    for folder in sessions.iterdir():
        try:
            folder=_safe(history,folder)
            if not (folder/'index.json').exists():continue # incomplete export has not retired its source
            index=_read(folder/'index.json')
            if not index.get('delete_pending') or index.get('managed') is not True:continue
            root,preview,plan,state,registry=_archived_context(history,folder,index)
            if root.parent!=runs:raise ValueError('pending archive is outside selected runs root')
            retention=plan.get('retention',{})
            ended=state.get('stage') in ('stopped','completed','expired') and state.get('active')=={} and state.get('stop_reason') in ('deadline','completed','expired','stop_at','finished')
            if retention.get('schema')!=1 or retention.get('enabled') is not True or _role(plan)!='training' or not ended:
                raise ValueError('pending archive was not an ended managed training session')
            pending.append((root,preview,folder))
        except (OSError,ValueError,KeyError,TypeError) as exc:
            errors.append({'archive':str(folder),'reason':str(exc),'retry_plan':str(folder/'preview.json')})
    return pending,errors


def compact_managed_sessions(runs_root,history_root,keep_recent=3,history_limit_bytes=20*2**30,progress=None):
    """Filter manifests first; inspect native receipts only for archive targets.

    No legacy/research subtree is traversed by automatic maintenance. Retained
    managed source bytes are stat-accounted without reading their job receipts.

    progress, if given, receives one dict per phase ({'phase': ..., ...}); it is
    observe-only, and a failing callback never changes maintenance.
    """
    def note(**event):
        if progress is None:return
        try:progress(event)
        except Exception:pass
    if type(keep_recent)!=int or keep_recent<0 or history_limit_bytes<0:raise ValueError('invalid history budget')
    history=_safe(history_root,history_root);runs=_safe(runs_root,runs_root)
    eligible=[];skipped=[];managed=[];accounting_errors=[];compacted=[]
    note(phase='start',runs=str(runs),history=str(history))
    pending,pending_archives=_pending_managed_archives(runs,history)
    note(phase='pending_archives',pending=len(pending),errors=len(pending_archives))
    pending_roots=set()
    for root,preview,folder in pending:
        managed.append(root);pending_roots.add(root)
        try:compacted.append(apply_preview(preview,history))
        except (ValueError,OSError,KeyError,TypeError) as exc:
            pending_archives.append({'run':str(root),'archive':str(folder),'reason':str(exc),'retry_plan':str(folder/'preview.json')})
    for path in sorted(runs.iterdir()):
        if not path.is_dir() or path in pending_roots:continue
        try:
            _safe(runs,path)
            manifest=_safe(path,path/'plan.json')
            if not manifest.is_file():continue
            plan=_read(manifest);retention=plan.get('retention',{})
            if retention.get('schema')!=1 or retention.get('enabled') is not True or _role(plan)!='training':
                skipped.append({'run':str(path),'reason':'unmanaged or research manifest'});continue
            required=('panel','controller','frozen_sha256','batch_workers','pipeline_workers')
            if plan.get('schema_version')!=1 or not all(k in plan for k in required):
                skipped.append({'run':str(path),'reason':'unrecognized training manifest'});continue
            managed.append(path)
            state=_read(_safe(path,path/'state.json'))
            ended=state.get('stage') in ('stopped','completed','expired') and state.get('active')=={} and state.get('stop_reason') in ('deadline','completed','expired','stop_at','finished')
            if not ended:
                skipped.append({'run':str(path),'reason':'active, unknown or recoverable session'});continue
            eligible.append({'run':str(path),'created_utc':plan.get('created_utc','')})
        except (ValueError,OSError,KeyError,TypeError) as exc:
            skipped.append({'run':str(path),'reason':str(exc)})
    eligible.sort(key=lambda row:row['created_utc'],reverse=True)
    note(phase='classified',managed=len(managed),eligible=len(eligible),archive_targets=len(eligible[keep_recent:]))
    for row in eligible[keep_recent:]:
        note(phase='archive_run',run=row['run'])
        try:compacted.append(apply_preview(preview_run(row['run'],history),history))
        except (ValueError,OSError) as exc:
            skipped.append(dict(row,reason=str(exc)))
            folder=_archive_dir(Path(row['run']),history);receipt=folder/'index.json'
            if receipt.exists() and _read(receipt).get('delete_pending'):
                pending_archives.append({'run':row['run'],'archive':str(folder),'reason':str(exc),'retry_plan':str(folder/'preview.json')})
    retained=0
    for path in sorted(set(managed)):
        note(phase='account_run',run=str(path))
        try:retained+=sum(row['size'] for row in _files(path))
        except (OSError,ValueError) as exc:accounting_errors.append({'run':str(path),'reason':str(exc)})
    note(phase='account_history',retained_bytes=retained)
    if history.exists():
        try:retained+=sum(row['size'] for row in _files(history))
        except (OSError,ValueError) as exc:accounting_errors.append({'history':str(history),'reason':str(exc)})
    blocked=retained>history_limit_bytes or bool(accounting_errors) or bool(pending_archives)
    note(phase='done',retained_bytes=retained,blocked=blocked)
    return {'compacted':compacted,'skipped':skipped,'retained_bytes':retained,
            'history_limit_bytes':history_limit_bytes,'protected_excess_bytes':max(0,retained-history_limit_bytes),
            'status':'no_safe_reclaim' if blocked else 'within_budget','accounting_errors':accounting_errors,'pending_archives':pending_archives,
            'reason':('archive deletion remains pending; release sharing locks/check pins, then retry maintenance or apply its retry_plan' if pending_archives else 'remaining bytes are selected models, original evidence, pins or recent detailed sessions; unpin or raise the history budget') if blocked else None}
