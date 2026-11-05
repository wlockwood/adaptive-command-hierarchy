"""Lossless retirement of unreferenced generated pipeline case bundles.

Call only under controller ownership after saving state. This cache transition
preserves every original byte in a verified ZIP and hash index before removing
individual source files. It never changes models or native learning behavior.
"""
from __future__ import annotations

import hashlib
import json
import os
from pathlib import Path, PurePosixPath
import re
import time
import zipfile

from hybrid_registry import _replace_with_retry
from training_retention import _pinned_for_root, safe_path


BUNDLE = re.compile(r'bundle-[0-9]{6}')


def _read(path):
    with path.open(encoding='utf-8') as stream:
        return json.load(stream)


def _hash(path):
    value = hashlib.sha256()
    with path.open('rb') as stream:
        for block in iter(lambda: stream.read(1024 * 1024), b''):
            value.update(block)
    return value.hexdigest()


def _relative(name):
    if not isinstance(name, str) or '\\' in name or ':' in name:
        raise ValueError('unsafe bundle member path')
    path = PurePosixPath(name)
    if path.is_absolute() or not path.parts or any(p in ('.', '..') for p in path.parts) or str(path) != name:
        raise ValueError('unsafe bundle member path')
    return name


def _persist(root, path, value):
    temporary = safe_path(root, str(path) + '.tmp', must_exist=False)
    safe_path(root, path, must_exist=False)
    with temporary.open('w', encoding='utf-8', newline='\n') as stream:
        json.dump(value, stream, sort_keys=True, allow_nan=False)
        stream.write('\n')
        stream.flush()
        os.fsync(stream.fileno())
    _replace_with_retry(temporary, path)


def _pinned(root, history_root):
    history_root = safe_path(history_root, history_root, must_exist=False)
    file = safe_path(history_root, 'pins.json', must_exist=False)
    if not file.exists():
        return False
    pins = _read(file)
    if pins.get('schema') != 1 or not isinstance(pins.get('runs'), dict):
        raise ValueError('invalid pin registry')
    return _pinned_for_root(pins, root)


def _references(root, state, plan):
    """Inspect bounded live requests, experiences and current snapshot inputs."""
    paths = set()
    opened = set()
    def visit(value, context, follow=True, depth=0):
        if depth > 32:
            raise ValueError('input reference nesting exceeds safe bound')
        if isinstance(value, dict):
            for key, child in value.items():
                # Hashes, command lines and diagnostics cannot express inputs.
                if key in ('command', 'environment', 'frozen_sha256') or key.endswith('_sha256'):
                    continue
                visit(child, context, follow, depth + 1)
        elif isinstance(value, list):
            for child in value:
                visit(child, context, follow, depth + 1)
        elif isinstance(value, str) and (value.endswith('.json') or value.startswith(str(root))):
            raw = Path(value)
            candidate = raw if raw.is_absolute() else context / raw
            # Generated scenario maps legitimately use ../inputs within the
            # verified bundle; normalize lexically, then enforce root/link checks.
            path = safe_path(root, Path(os.path.abspath(candidate)), must_exist=False)
            paths.add(path)
            if follow and path.suffix == '.json':
                if path in opened:
                    return
                if len(opened) >= 2048:
                    raise ValueError('too many live input references; refusing cache cleanup')
                if not path.is_file():
                    raise ValueError('missing live input reference: ' + str(path))
                opened.add(path)
                visit(_read(path), path.parent, True, depth + 1)
    active = state.get('active')
    pipeline = state.get('pipeline')
    if not isinstance(active, dict) or not isinstance(pipeline, dict):
        raise ValueError('unknown active/pipeline reference metadata')
    for metadata in active.values():
        if not isinstance(metadata, dict) or not isinstance(metadata.get('request'), dict):
            # Batch native tasks use a separately frozen campaign; their output
            # is not a generated pipeline case, but must identify that branch.
            if not isinstance(metadata, dict) or metadata.get('kind') != 'batch':
                raise ValueError('unknown active native request')
        else:
            visit(metadata['request'], root)
    for key in ('ready', 'updating'):
        items = pipeline.get(key)
        if items is None and key == 'updating':
            continue
        if not isinstance(items, list) or len(items) > 256:
            raise ValueError('malformed live experience queue')
        for item in items:
            if not isinstance(item, dict) or not isinstance(item.get('path'), str):
                raise ValueError('malformed live experience reference')
            visit(item['path'], root)
    cohort = pipeline.get('cohort')
    if cohort is not None:
        members = cohort.get('members') if isinstance(cohort, dict) else None
        if not isinstance(members, list) or len(members) > 256:
            raise ValueError('malformed live cohort references')
        for member in members:
            if not isinstance(member, dict) or not isinstance(member.get('scenario'), str):
                raise ValueError('malformed live cohort scenario')
            # Pending and retryable members have no active/ready request yet.
            # Follow their scenario dependencies and retain the declared bytes.
            visit(member['scenario'], root)
            for path in member.get('input_sha256', {}):
                visit(path, root)
    if pipeline.get('snapshot') is not None:
        snapshot = safe_path(root, pipeline['snapshot'])
        expected = pipeline.get('snapshot_sha256')
        if expected is not None and _hash(snapshot) != expected:
            raise ValueError('current snapshot identity changed')
        visit(pipeline['snapshot'], root)
    for key in ('pending', 'recovery', 'retry', 'requests', 'bundle_inputs', 'config'):
        if key in state:
            visit(state[key], root)
    for value in plan.get('frozen_sha256', {}):
        paths.add(safe_path(root, value))
    return paths


def _verify_archive(root, archive, index):
    safe_path(root, archive)
    if _hash(archive) != index['archive_sha256']:
        raise ValueError('case archive digest changed')
    with zipfile.ZipFile(archive) as source:
        names = source.namelist()
        if len(names) != len(set(names)) or set(names) != set(index['files']):
            raise ValueError('case archive member inventory changed')
        for name in names:
            _relative(name)
            metadata = index['files'][name]
            data = source.read(name)
            if len(data) != metadata['size'] or hashlib.sha256(data).hexdigest() != metadata['sha256']:
                raise ValueError('case archive member digest changed')


def _source_files(root, folder):
    files = {}
    if not folder.exists():
        return files
    for path in folder.rglob('*'):
        path = safe_path(root, path)
        if path.is_file():
            files[path.relative_to(folder).as_posix()] = path
        elif not path.is_dir():
            raise ValueError('unknown bundle filesystem entry')
    return files


def _new_index(root, folder, archive, generator_hash):
    manifest_path = safe_path(root, folder / 'manifest.json')
    manifest = _read(manifest_path)
    if (manifest.get('schema_version') != 1 or manifest.get('generator_sha256') != generator_hash
            or not isinstance(manifest.get('outputs'), dict) or not isinstance(manifest.get('cases'), list)):
        raise ValueError('unrecognized generated bundle manifest')
    expected = {_relative(name): value for name, value in manifest['outputs'].items()}
    for case in manifest['cases']:
        if not isinstance(case, dict) or case.get('file') not in expected:
            raise ValueError('case missing from bundle hash manifest')
    files = _source_files(root, folder)
    if set(files) != set(expected) | {'manifest.json'}:
        raise ValueError('bundle contains unrecognized or missing source files')
    for name, value in expected.items():
        if _hash(files[name]) != value:
            raise ValueError('bundle source content changed: ' + name)
    entries = {name: {'sha256': _hash(path), 'size': path.stat().st_size} for name, path in files.items()}
    temporary = safe_path(root, str(archive) + '.tmp', must_exist=False)
    if not archive.exists():
        with zipfile.ZipFile(temporary, 'w', compression=zipfile.ZIP_DEFLATED) as output:
            for name in sorted(files):
                output.write(files[name], arcname=name)
        with temporary.open('r+b') as stream:
            os.fsync(stream.fileno())
        _replace_with_retry(temporary, archive)
    index = {'schema': 1, 'source': folder.relative_to(root).as_posix(), 'files': entries,
             'archive_sha256': _hash(archive), 'deleted': [], 'status': 'archived'}
    _verify_archive(root, archive, index)
    return index


def archive_retired_bundles(root, state, history_root):
    """Archive safe older bundle directories, returning this call's removals."""
    root = safe_path(root, root)
    history_root = Path(os.path.abspath(history_root))
    result = {'archived_bundles': 0, 'reclaimed_bytes': 0, 'archives': []}
    plan_path = safe_path(root, 'plan.json')
    plan = _read(plan_path)
    retention = plan.get('retention', {})
    if retention.get('schema', retention.get('schema_version')) != 1 or not retention.get('enabled'):
        return result
    if _read(safe_path(root, 'state.json')) != state or state.get('plan_sha256') != _hash(plan_path):
        raise ValueError('case cache requires unchanged durable controller state')
    if _pinned(root, history_root):
        return result
    current = state.get('pipeline_bundle')
    if type(current) is not int or current < 0:
        raise ValueError('unknown current bundle index')
    generator = safe_path(root, 'frozen/scripts/prepare-procedural-battles.py')
    frozen = plan.get('frozen_sha256', {})
    generator_hash = frozen.get(str(generator))
    if not generator_hash or _hash(generator) != generator_hash:
        raise ValueError('frozen case generator changed')
    protected = _references(root, state, plan)
    cases = safe_path(root, 'pipeline/cases', must_exist=False)
    history = safe_path(root, 'pipeline/case-history', must_exist=False)
    candidates = {path.name for path in cases.iterdir()} if cases.exists() else set()
    pending_path = safe_path(root, history / 'pending.json', must_exist=False)
    pending = _read(pending_path) if pending_path.exists() else {'schema': 1, 'bundles': []}
    if (pending.get('schema') != 1 or not isinstance(pending.get('bundles'), list)
            or any(not isinstance(name, str) or not BUNDLE.fullmatch(name) for name in pending['bundles'])):
        raise ValueError('invalid pending case archive index')
    # This bounded transition list recovers source-directory removal crashes
    # without enumerating or rehashing completed archive history each call.
    candidates.update(pending['bundles'])
    for name in sorted(candidates):
        if not BUNDLE.fullmatch(name):
            continue
        if int(name[7:]) >= current:
            continue
        folder = safe_path(root, cases / name, must_exist=False)
        if any(path == folder or folder in path.parents or path in folder.parents for path in protected):
            continue
        archive = safe_path(root, history / (name + '.zip'), must_exist=False)
        receipt = safe_path(root, history / (name + '.index.json'), must_exist=False)
        if receipt.exists():
            index = _read(receipt)
            if index.get('schema') != 1 or index.get('source') != folder.relative_to(root).as_posix():
                raise ValueError('invalid case archive index identity')
            if index.get('status') == 'completed':
                if folder.exists():
                    raise ValueError('retired case bundle unexpectedly reappeared')
                if name in pending['bundles']:
                    pending['bundles'].remove(name)
                    _persist(root, pending_path, pending)
                continue
            _verify_archive(root, archive, index)
        else:
            history.mkdir(parents=True, exist_ok=True)
            index = _new_index(root, folder, archive, generator_hash)
            _persist(root, receipt, index)
        if name not in pending['bundles']:
            pending['bundles'].append(name)
            _persist(root, pending_path, pending)
        files = _source_files(root, folder)
        if set(files) - set(index['files']):
            raise ValueError('unexpected files appeared in retired bundle')
        for relative, file in files.items():
            metadata = index['files'][relative]
            if file.stat().st_size != metadata['size'] or _hash(file) != metadata['sha256']:
                raise ValueError('retired bundle changed after archive')
        deferred = False
        for relative, metadata in index['files'].items():
            _relative(relative)
            file = safe_path(root, folder / relative, must_exist=False)
            if relative in index['deleted']:
                if file.exists():
                    raise ValueError('removed bundle source unexpectedly reappeared')
                continue
            for attempt in range(3):
                if _read(safe_path(root, 'state.json')) != state:
                    raise ValueError('controller state changed during case retirement')
                if _pinned(root, history_root):
                    return result
                if not file.exists():
                    break
                if file.stat().st_size != metadata['size'] or _hash(file) != metadata['sha256']:
                    raise ValueError('bundle source changed before removal')
                safe_path(root, file)
                try:
                    os.unlink(file)
                except PermissionError:
                    if attempt == 2:
                        deferred = True
                    else:
                        time.sleep(0.01 * (attempt + 1))
                else:
                    break
            if deferred:
                break
            index['deleted'].append(relative)
            result['reclaimed_bytes'] += metadata['size']
            _persist(root, receipt, index)
        if deferred:
            continue  # Durable archive/index remain pending for the next sweep.
        if folder.exists():
            directories = [path for path in folder.rglob('*') if path.is_dir()]
            for directory in sorted(directories, key=lambda path: len(path.parts), reverse=True):
                safe_path(root, directory).rmdir()
            safe_path(root, folder).rmdir()
        index['status'] = 'completed'
        _persist(root, receipt, index)
        pending['bundles'].remove(name)
        _persist(root, pending_path, pending)
        result['archived_bundles'] += 1
        result['archives'].append(str(archive))
    return result
