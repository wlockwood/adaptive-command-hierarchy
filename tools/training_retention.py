"""Opt-in, single-controller reclamation of durably consumed rollout payloads.

The controller persists ``state.retention_commits[relative_job_folder]`` with a
``disposition`` of consumed/stale before note_completed. Metadata supplies the
job id, folder, output, payloads and optional source_snapshot. Only immutable
rollout experience.json payloads are disposable; receipts and model files stay.
The append-only journal is evidence, never a substitute for a learner commit.
"""
from __future__ import annotations

import hashlib
import json
import os
from pathlib import Path
import stat
import time


def _is_reparse(path):
    info = path.lstat()
    return stat.S_ISLNK(info.st_mode) or bool(getattr(info, 'st_file_attributes', 0) & 0x400)



def _normal_path(value):
    """Use one spelling for native extended paths and ordinary Win32 paths.

    Only drive and UNC namespaces are interchangeable. Device/volume paths
    and components whose Win32 interpretation differs are never normalized.
    """
    value = os.fspath(value)
    if os.name != 'nt':
        return Path(value)
    slash = chr(92)
    value = value.replace('/', slash)
    extended = slash * 2 + '?' + slash
    device = slash * 2 + '.' + slash
    if value.startswith(device) or value.startswith(slash + '??' + slash):
        raise ValueError('device namespaces are not retention paths')
    if value.startswith(extended):
        remainder = value[len(extended):]
        if remainder[:4].lower() == 'unc' + slash:
            remainder = remainder[4:]
            if len(remainder.split(slash)) < 2 or not all(remainder.split(slash)[:2]):
                raise ValueError('incomplete extended UNC path')
            value = slash * 2 + remainder
        elif len(remainder) >= 3 and remainder[0].isalpha() and remainder[1:3] == ':' + slash:
            value = remainder
        else:
            raise ValueError('unsupported extended path namespace')
    for part in value.split(slash):
        if part and part not in ('.', '..') and part.endswith((' ', '.')):
            raise ValueError('ambiguous Windows path component')
    result = Path(value)
    if result.is_reserved() or any(':' in part for part in result.parts[1:]):
        raise ValueError('reserved Windows path or alternate data stream')
    return result


def safe_path(root, path, must_exist=True):
    """Reject traversal, external paths and links, including root ancestors."""
    root = Path(os.path.abspath(_normal_path(root)))
    path = _normal_path(path)
    if '..' in path.parts:
        raise ValueError('parent traversal is not permitted')
    target = Path(os.path.abspath(path if path.is_absolute() else root / path))
    try:
        target.relative_to(root)
    except ValueError as error:
        raise ValueError('path is outside retention root') from error
    for item in reversed((target, *target.parents)):
        if not os.path.lexists(item):continue
        try:reparse=_is_reparse(item)
        except FileNotFoundError:continue
        if reparse:
            raise ValueError('symlink/reparse path is protected: ' + str(item))
    if must_exist and not target.exists():
        raise ValueError('retention path is missing: ' + str(target))
    return target


def _read(path):
    with Path(path).open(encoding='utf-8') as stream:
        return json.load(stream)


def _digest(path):
    value = hashlib.sha256()
    with path.open('rb') as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b''):
            value.update(chunk)
    return value.hexdigest()



def _pinned_for_root(values, root):
    """Compare normalized Path identities without changing stored spellings."""
    if not isinstance(values, dict):
        raise ValueError('invalid pin registry')
    structured = 'schema' in values
    if structured:
        if values['schema'] != 1 or not isinstance(values.get('runs'), dict):
            raise ValueError('invalid pin registry')
        records = values['runs']
    else:
        records = values  # Compatibility with the original simple pin mapping.
    canonical = Path(os.path.abspath(_normal_path(root)))
    pinned = False
    for key, record in records.items():
        if not isinstance(key, str):
            raise ValueError('invalid pin path')
        candidate = _normal_path(key)
        if not candidate.is_absolute():
            raise ValueError('pin paths must be canonical absolute paths')
        if Path(os.path.abspath(candidate)) != canonical:
            continue
        if structured:
            if not isinstance(record, dict) or type(record.get('pinned')) is not bool:
                raise ValueError('invalid matched pin record')
            pinned = pinned or record['pinned']
        else:
            if type(record) is not bool:
                raise ValueError('invalid matched pin record')
            pinned = pinned or record
    return pinned


def protected_paths(root, state):
    """Collect only live references, never walk the historical job tree."""
    paths = set()
    canonical_root = Path(os.path.abspath(_normal_path(root)))
    def visit(value):
        if isinstance(value, dict):
            for item in value.values():
                visit(item)
        elif isinstance(value, (list, tuple)):
            for item in value:
                visit(item)
        elif isinstance(value, (str, Path)):
            candidate = _normal_path(value)
            if candidate.is_absolute() or '/' in str(value) or '\\' in str(value):
                if candidate.is_absolute():
                    try:
                        candidate.relative_to(canonical_root)
                    except ValueError:
                        return  # External inputs cannot name an in-root payload.
                paths.add(safe_path(canonical_root, candidate, must_exist=False))
    for key in ('active', 'pipeline', 'ready', 'updating', 'pending', 'recovery', 'retry', 'requests', 'pins'):
        visit(state.get(key))
    return paths


class LiveRetention:
    """Durable eligible queue; initialize once, then update incrementally."""
    def __init__(self, root, config):
        self.root = safe_path(root, root)
        if config.get('schema_version', config.get('schema')) != 1:
            raise ValueError('unsupported retention schema')
        self.soft_bytes = config['soft_bytes']
        self.hard_bytes = config['hard_bytes']
        if (type(self.soft_bytes) is not int or type(self.hard_bytes) is not int
                or not 0 <= self.soft_bytes <= self.hard_bytes):
            raise ValueError('invalid retention byte budgets')
        history = Path(os.path.abspath(config['history_root']))
        self.history_root = safe_path(history, history, must_exist=False)
        self.journal = safe_path(self.root, 'retention/journal.jsonl', must_exist=False)
        self.journal.parent.mkdir(parents=True, exist_ok=True)
        self.entries = {}
        self.pending = {}
        self.resolved = set()
        self._pending_bytes = 0
        self.deleted = set()
        self.failures = set()
        if self.journal.exists():
            with self.journal.open('rb+') as stream:
                while True:
                    offset = stream.tell()
                    line = stream.readline()
                    if not line:
                        break
                    if not line.endswith(b'\n'):
                        # A killed append may leave only its final line incomplete.
                        # No complete durable record is removed.
                        stream.seek(offset)
                        stream.truncate()
                        stream.flush()
                        os.fsync(stream.fileno())
                        break
                    self._accept(json.loads(line))
        self._reclaimed = sum(self.entries[key]['size'] for key in self.deleted)

    def _accept(self, event):
        key = event['path']
        safe_path(self.root, key, must_exist=False)
        if event['event'] == 'intent':
            if key in self.entries and self.entries[key] != event:
                raise ValueError('conflicting retention intent')
            if key not in self.entries:
                self.entries[key] = event
                self.pending[key] = event
                self._pending_bytes += event['size']
        elif event['event'] == 'deleted':
            if key not in self.entries:
                raise ValueError('completion without retention intent')
            if key not in self.deleted:
                self.deleted.add(key)
                self.pending.pop(key)
                self._pending_bytes -= self.entries[key]['size']
                self.resolved.add(self.entries[key]['source_job'])
        else:
            raise ValueError('unknown retention journal event')

    def _append(self, event):
        safe_path(self.root, self.journal, must_exist=False)
        with self.journal.open('a', encoding='utf-8', newline='\n') as stream:
            stream.write(json.dumps(event, sort_keys=True, allow_nan=False) + '\n')
            stream.flush()
            os.fsync(stream.fileno())
        self._accept(event)

    def _durable_state(self, state):
        durable = _read(safe_path(self.root, 'state.json'))
        if durable != state:
            raise ValueError('controller state must be durably saved before retention')
        # The controller acknowledges completed records by pruning this map.
        # Keep notifications bounded rather than sorting all historical jobs.
        self.resolved.intersection_update(durable.get('retention_commits', {}))
        return durable

    def _pinned(self):
        pins = safe_path(self.history_root, 'pins.json', must_exist=False)
        if not pins.exists():
            return False
        return _pinned_for_root(_read(pins), self.root)

    def _authority(self, folder, output, job_id):
        start_path = safe_path(self.root, folder / 'start-process.json')
        receipt_path = safe_path(self.root, folder / 'final-process.json')
        result_path = safe_path(self.root, output / 'result.json')
        start, receipt, result = (_read(path) for path in (start_path, receipt_path, result_path))
        if (type(start.get('pid')) is not int or receipt.get('pid') != start['pid']
                or type(receipt.get('actual_exit_code')) is not int
                or receipt.get('exit_observation') != 'owned Popen.wait() return value'):
            raise ValueError('disposal needs matching authoritative terminal process receipt')
        if (result.get('schema_version') != 1 or result.get('operation') != 'rollout'
                or result.get('job_id') != job_id):
            raise ValueError('disposal needs matching rollout result metadata')
        return dict(start_sha256=_digest(start_path), receipt_sha256=_digest(receipt_path),
                    result_sha256=_digest(result_path))

    def note_completed(self, meta, state):
        durable = self._durable_state(state)
        folder = safe_path(self.root, meta['folder'])
        output = safe_path(self.root, meta.get('output', folder / 'output'))
        job_id = meta.get('id', folder.name)
        job = str(folder.relative_to(self.root))
        disposition = meta.get('disposition')
        commit = durable.get('retention_commits', {}).get(job)
        if disposition not in ('consumed', 'stale') or not commit or commit.get('disposition') != disposition:
            raise ValueError('disposal needs a durable consumed/stale commit')
        if self._pinned():
            return self.summary()
        authority = self._authority(folder, output, job_id)
        protected = protected_paths(self.root, durable)
        for value in meta['payloads']:
            path = safe_path(self.root, value, must_exist=False)
            if path != output / 'experience.json':
                raise ValueError('only rollout experience payloads are disposable')
            key = str(path.relative_to(self.root))
            if key in self.entries:
                continue
            if any(path == ref or ref in path.parents for ref in protected):
                continue
            if not path.is_file():
                raise ValueError('unrecorded missing rollout payload')
            info = path.stat()
            self._append(dict(event='intent', path=key, size=info.st_size, sha256=_digest(path),
                              source_job=job, job_id=job_id, output=str(output.relative_to(self.root)),
                              source_snapshot=meta.get('source_snapshot'), reason=disposition,
                              authority=authority))
        return self.summary()

    def sweep(self, state, force=False):
        durable = self._durable_state(state)
        if self._pinned():
            return self.summary()
        protected = protected_paths(self.root, durable)
        if not force and self.summary()['retained_bytes'] < self.soft_bytes:
            return self.summary()
        for key, entry in list(self.pending.items()):
            path = safe_path(self.root, key, must_exist=False)
            if any(path == ref or ref in path.parents for ref in protected):
                continue
            commit = durable.get('retention_commits', {}).get(entry['source_job'])
            if not commit or commit.get('disposition') != entry['reason']:
                raise ValueError('durable disposal commit changed')
            authority = self._authority(safe_path(self.root, entry['source_job']),
                                        safe_path(self.root, entry['output']), entry['job_id'])
            if authority != entry['authority']:
                raise ValueError('process/result authority changed since retention intent')
            if path.exists():
                if path.stat().st_size != entry['size'] or _digest(path) != entry['sha256']:
                    raise ValueError('payload changed since retention intent')
                for attempt in range(3):
                    try:
                        # Revalidate every ancestor immediately before each mutation.
                        safe_path(self.root, path)
                        self._durable_state(state)
                        if path.stat().st_size != entry['size'] or _digest(path) != entry['sha256']:
                            raise ValueError('payload changed during deletion retry')
                        if self._pinned():
                            return self.summary()
                        os.unlink(path)
                        break
                    except PermissionError:
                        if attempt == 2:
                            self.failures.add(key)
                        else:
                            time.sleep(0.01 * (attempt + 1))
                if path.exists():
                    continue
            self._append(dict(event='deleted', path=key))
            self._reclaimed += entry['size']
            self.failures.discard(key)
        return self.summary()

    def summary(self):
        retained = self._pending_bytes
        return dict(retained_bytes=retained, eligible_bytes=retained, reclaimed_bytes=self._reclaimed,
                    pending_delete_failures=len(self.failures), pending_files=len(self.entries) - len(self.deleted),
                    remaining_budget_bytes=max(0, self.hard_bytes - retained), pinned=self._pinned(),
                    resolved_commits=sorted(self.resolved))
