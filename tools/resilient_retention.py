"""Compact retention for TERMINAL resilient fixed-PPO campaigns (ACH-1280).

This module only COMPOSES the existing retention model; it edits none of it:

* ``training_history`` supplies pins (``pins.json``/``set_pin``), canonical
  paths, the tree inventory with link/target protection, atomic JSON writes,
  PID-exit probing and the preview/apply/receipt pattern.
* ``training_retention`` supplies ``safe_path`` and the pin comparison.
* ``resilient_training_state.Journal`` supplies the hash-chained recovery
  authority, so terminal state is read through the real validator.
* ``ach_data_paths`` supplies the history/data routing (no drive letters here).

Flow: ``preview_campaign`` (dry run, writes nothing) -> a human reviews the plan
(``render_review``) -> ``apply_plan`` with the exact ``preview_sha256`` as the
acknowledgement -> optional ``restore_campaign``. ``assess_resumable`` is the
only place that may report that a campaign's bytes support a resume assertion.

Retention classes (see ``CATEGORIES``): the journal/accounting, contracts and
pins, build identity and frozen inputs, initial/selected/full-resume
checkpoints, per-lane selection history, final receipts and nominated review
replays are always retained. Only a positive, completed lane's unselected actor
snapshots, diagnostics of validated attempts, and orphan ``*.tmp`` files are
discardable (archived losslessly first). Negative/flat final comparisons,
failed or unused lanes and blocked campaigns keep every byte. Reading the final
comparison here only decides how much to PRESERVE; it never feeds training.

"Resumable" means only that the bytes and canonical path identities needed by
a native ``--gradient-resume`` are present and verified. It is not a permission
to launch: ``resilient_training.check`` still refuses terminal campaigns.
"""
from __future__ import annotations

import argparse
import contextlib
import hashlib
import json
import math
import os
from pathlib import Path
import re
import sys
import tempfile
import zipfile

import ach_data_paths as storage
from board_archives import locked_file, remove_verified
from hybrid_registry import _replace_with_retry
from resilient_training import FORMAT as CAMPAIGN_FORMAT
from resilient_training_state import Journal
from training_history import (_canonical, _digest, _files, _hash, _output_scope,
                              _pid_exited, _safe, _write, set_pin)
from training_retention import _pinned_for_root

PLAN_FORMAT = 'ach-resilient-retention-plan-v1'
INDEX_FORMAT = 'ach-resilient-retention-archive-v1'
MARKER_FORMAT = 'ach-resilient-retention-marker-v1'
MARKER = 'retention-compaction.json'
OWNER_LOCKS = ('scheduler.lock', 'guardian.lock', 'launcher.lock')
OWN_LOCK = 'retention.lock'
EMPTY_TREE = 'owned tree confirmed empty'
DIAGNOSTICS = ('stdout.log', 'stderr.log', 'activity.json')
ARCHIVE_NAME = re.compile(r'^iteration-(\d{6})(\.metadata)?\.json$')

CATEGORIES = {
    'journal_accounting': ('retain', 'hash-chained journal, status, heartbeat, guardian and health-review accounting'),
    'contracts_pins': ('retain', 'campaign manifest, contract, frozen scripts and lane manifests that bind the pins'),
    'build_identity_frozen_inputs': ('retain', 'lane frozen trainer, build receipt, catalog, panels and configuration'),
    'initial_checkpoint': ('retain', 'initial-state.json: fresh-start lineage proof'),
    'selected_policy': ('retain', 'development-selected policy, including research-only output'),
    'full_resume_checkpoint': ('retain', 'checkpoint.json: the only full optimizer/critic/RNG resume state'),
    'selection_history': ('retain', 'training.jsonl: per-lane, per-update selection and accounting history'),
    'run_reports': ('retain', 'report.json / fork-source.json run summaries'),
    'archive_metadata': ('retain', 'actor-archive metadata (policy hash, input fingerprint, build identity)'),
    'selected_actor_snapshot': ('retain', 'initial, final and best-iteration actor snapshots'),
    'final_receipts': ('retain', 'held-out final requests, results, winner and summary (complete or failed)'),
    'attempt_receipts': ('retain', 'per-attempt command, ownership, exit and journal-bound receipts'),
    'attempt_evidence_preserved': ('retain', 'logs/activity of failed, interrupted or unvalidated attempts'),
    'lane_preserved': ('retain', 'every byte of a negative/flat, failed, unused or blocked lane'),
    'nominated_review_replay': ('retain', 'operator-nominated review replay'),
    'retention_receipt': ('retain', 'compaction marker written by this tool'),
    'unclassified': ('retain', 'unknown artifact: retained fail-closed'),
    'unselected_actor_snapshot': ('discard', 'interval actor snapshot that is neither initial, final nor best; hash-bound metadata kept'),
    'validated_attempt_diagnostics': ('discard', 'stdout/stderr/activity of an attempt the journal records as validated'),
    'orphan_temp': ('discard', 'atomic-write temporary left in a quiescent terminal campaign'),
    'released_full_resume_checkpoint': ('discard', 'checkpoint.json released by explicit operator choice'),
}


def _load(path):
    return json.loads(Path(path).read_text(encoding='utf-8-sig'))


def _optional(path):
    try:
        return _load(path)
    except (OSError, ValueError):
        return None


def _real(path):
    return os.path.normcase(os.path.realpath(os.fspath(path)))


def _same_path(left, right):
    return _real(left) == _real(right)


def _within(path, parent):
    try:
        return os.path.commonpath([_real(path), _real(parent)]) == _real(parent)
    except ValueError:  # different drives
        return False


def default_history_root(repo=None):
    """History/archive routing follows the configured data root (E: style)."""
    return storage.runs_root(repo)/'training-history'


def _pinned(root, history):
    pins = Path(history)/'pins.json'
    if not pins.exists():
        return False
    return _pinned_for_root(_load(_safe(history, pins)), root)


def pin_campaign(root, history_root, pinned=True):
    """Delegates to the existing pin registry (unpinning only removes the pin)."""
    return set_pin(root, history_root, pinned)


def is_pinned(root, history_root):
    return _pinned(_safe(root, root), _safe(history_root, history_root))


# --------------------------------------------------------------------- locks

def _lock(stream):
    stream.seek(0)
    try:
        if os.name == 'nt':
            import msvcrt
            msvcrt.locking(stream.fileno(), msvcrt.LK_NBLCK, 1)
        else:
            import fcntl
            fcntl.flock(stream.fileno(), fcntl.LOCK_EX | fcntl.LOCK_NB)
    except OSError as error:
        raise ValueError('campaign lock is held: active or unknown ownership') from error


def _probe_locks(root):
    """Existing owner locks only; never creates or modifies one."""
    for name in OWNER_LOCKS:
        path = root/name
        if path.exists():
            with path.open('r+b') as stream:
                _lock(stream)


@contextlib.contextmanager
def _hold_locks(root):
    streams = []
    try:
        for name in OWNER_LOCKS:
            path = root/name
            if path.exists():
                stream = path.open('r+b')
                streams.append(stream)
                _lock(stream)
        own = (root/OWN_LOCK).open('a+b')
        streams.append(own)
        if own.seek(0, 2) == 0:
            own.write(b'\0')
            own.flush()
        _lock(own)
        yield
    finally:
        for stream in reversed(streams):
            stream.close()


# ---------------------------------------------------------------- validation

def _verify_contract(root, lenient_external=True):
    """Re-check the prepare() contract, pins and canonical path identities."""
    manifest = _load(root/'resilient-manifest.json')
    if manifest.get('format') != CAMPAIGN_FORMAT:
        raise ValueError('unsupported resilient campaign')
    contract = _load(root/'contract.json')
    expected = dict(format=CAMPAIGN_FORMAT+'-contract', manifest_sha256=_hash(root/'resilient-manifest.json'),
                    limits=manifest['limits'], final_deadline=manifest['controls']['final_deadline'])
    if contract != expected:
        raise ValueError('contract or manifest changed')
    pin_sets = [('campaign', manifest['pins'])]
    for index, lane in enumerate(manifest['lanes']):
        folder = root/'lanes'/f'lane-{index:02d}'
        if not _same_path(lane['root'], folder):
            raise ValueError('canonical path identity mismatch for lane %d: %s' % (index, lane['root']))
        if not isinstance(lane.get('manifest_sha256'), str) or _hash(folder/'manifest.json') != lane['manifest_sha256']:
            raise ValueError('lane manifest changed')
        pin_sets.append(('lane %d' % index, _load(folder/'manifest.json').get('pins', {})))
    for label, pins in pin_sets:
        for path, digest in pins.items():
            inside = _within(path, root)
            if not inside and lenient_external:
                continue  # an external pin is neither read nor touched by compaction
            if not Path(path).is_file() or _hash(path) != digest:
                raise ValueError('changed frozen input (%s): %s' % (label, path))
    return manifest


def _confirm_ownership(root, rows, locks_held):
    """Fail closed. Returns human-readable evidence for the reviewer."""
    evidence = []
    status = _optional(root/'status.json')
    if not isinstance(status, dict) or status.get('terminal') is not True:
        raise ValueError('active or unknown ownership: status.json is not terminal')
    if status.get('active_workers') != 0:
        raise ValueError('active or unknown ownership: status reports workers %r' % (status.get('active_workers'),))
    if status.get('ownership', EMPTY_TREE) != EMPTY_TREE:
        raise ValueError('active or unknown ownership: status ownership %r' % (status.get('ownership'),))
    evidence.append('status.json terminal, active_workers 0')
    if (root/'guardian-state.json').exists():
        guardian = _optional(root/'guardian-state.json')
        if (not isinstance(guardian, dict) or guardian.get('running') is not False
                or guardian.get('ownership', EMPTY_TREE) != EMPTY_TREE):
            raise ValueError('active or unknown ownership: guardian-state.json is not a clean stop')
        evidence.append('guardian-state.json running false')
    if not locks_held:
        _probe_locks(root)
    present = ', '.join(n for n in OWNER_LOCKS if (root/n).exists())
    evidence.append('owner locks acquirable: ' + (present or 'none present'))
    checked = 0
    for row in rows:
        path = Path(row['path'])
        if path.name not in ('native.json', 'owned.json'):
            continue
        exit_file = root/path.with_name('exit.json')
        code = (_optional(exit_file) or {}).get('returncode')
        if type(code) is int:
            checked += 1
            continue
        process = _optional(root/path)
        if not isinstance(process, dict) or not _pid_exited(process.get('pid')):
            raise ValueError('active or unknown ownership: process in %s has no exit proof' % row['path'])
        checked += 1
    evidence.append('%d process records have an exit receipt or an exited PID' % checked)
    return evidence


def _attempts(root):
    done = {}
    with (root/'journal.jsonl').open('rb') as stream:
        for line in stream:
            row = json.loads(line)
            if row.get('event') == 'attempt_finished':
                done[row['fields']['id']] = row['fields']
    return done


def _attempt_validated(fields):
    if fields.get('reason') != 'exited' or 'validation_error' in fields:
        return False
    if fields.get('kind') == 'train':
        return fields.get('action') == 'committed'
    return fields.get('validated') is True


def _archive_files(run):
    models, metadata = {}, {}
    folder = run/'actor-archive'
    if folder.is_dir():
        for path in folder.iterdir():
            match = ARCHIVE_NAME.match(path.name)
            if match:
                (metadata if match.group(2) else models)[int(match.group(1))] = path
    return models, metadata


def _lane_summary(index, lane, folder, root, blocked):
    """Classify one lane: compactable only when completed with a positive pair delta."""
    stage = lane.get('stage')
    info = dict(lane=index, stage=stage, compactable=False, selected_iterations=[])
    if blocked:
        return dict(info, outcome='blocked_campaign', reason='campaign ended blocked: %s' % blocked)
    if stage == 'unused' or (stage == 'reserve' and not lane.get('run')):
        return dict(info, outcome='unused', reason='no training artifacts were produced')
    if stage != 'completed':
        return dict(info, outcome='failed_or_incomplete', reason='lane stage %r preserves its negative/incomplete outcome' % stage)
    summary = _optional(folder/'final/summary.json')
    comparison = summary.get('comparison') if isinstance(summary, dict) else None
    if lane.get('final_failed') or not isinstance(comparison, dict) or (summary or {}).get('failed_keys'):
        return dict(info, outcome='failed_or_incomplete', reason='final pairs are incomplete or failed')
    delta = comparison.get('paired_mean_delta')
    if type(delta) not in (int, float) or not math.isfinite(delta):
        return dict(info, outcome='failed_or_incomplete', reason='final comparison is not a finite number')
    info['paired_mean_delta'] = delta
    if delta <= 0:
        return dict(info, outcome='negative_or_flat', reason='non-positive held-out paired delta is a negative study; all bytes kept')
    run = lane.get('run')
    if not run or not _within(run, folder) or not Path(run).is_dir():
        return dict(info, outcome='failed_or_incomplete', reason='lane run is missing or outside its lane root')
    checkpoint = _optional(Path(run)/'checkpoint.json')
    if not isinstance(checkpoint, dict) or type(checkpoint.get('completed_iterations')) is not int:
        return dict(info, outcome='failed_or_incomplete', reason='full-resume checkpoint is unreadable')
    models, _ = _archive_files(Path(run))
    selected = {0, checkpoint['completed_iterations']}
    if type(checkpoint.get('best_iteration')) is int:
        selected.add(checkpoint['best_iteration'])
    if models:
        selected.add(max(models))
    return dict(info, outcome='positive', compactable=True, run=str(_canonical(run)),
                selected_iterations=sorted(selected), reason='completed lane with a positive held-out paired delta')


def _classify(rel, row, ctx):
    """Return (action, category, reason) for one relative posix path."""
    parts = rel.split('/')
    name = parts[-1]
    if rel == MARKER:
        return 'retain', 'retention_receipt', 'written by this tool'
    if rel in ctx['nominated']:
        return 'retain', 'nominated_review_replay', 'nominated for review by the operator'
    owner = None
    if parts[0] == 'lanes' and len(parts) >= 3:
        owner = ctx['dirs'].get(parts[1])
    elif parts[0] == 'attempts' and len(parts) == 3 and ctx['attempts'].get(parts[1]):
        owner = ctx['lanes'].get(ctx['attempts'][parts[1]]['lane'])
    if name.endswith('.tmp'):
        if ctx['any_compactable'] and (owner is None or owner['compactable']):
            return 'discard', 'orphan_temp', 'atomic-write temporary in a quiescent terminal campaign'
        return 'retain', 'lane_preserved', 'temporary kept: its lane (or the whole campaign) is preserved'
    if rel in ('journal.jsonl', 'status.json', 'health-reviews.jsonl', 'scheduler-heartbeat.json',
               'guardian-state.json', 'guardian-events.jsonl') or parts[0] in ('scheduler-attempts', 'launcher-attempt'):
        return 'retain', 'journal_accounting', 'recovery authority and accounting'
    if rel in ('resilient-manifest.json', 'contract.json') or parts[0] == 'frozen':
        return 'retain', 'contracts_pins', 'contract / pinned frozen script'
    if parts[0] == 'attempts' and len(parts) == 3:
        fields = ctx['attempts'].get(parts[1])
        lane = ctx['lanes'].get(fields['lane']) if fields else None
        if name in DIAGNOSTICS:
            if fields and lane and lane['compactable'] and _attempt_validated(fields):
                return 'discard', 'validated_attempt_diagnostics', 'journal records this attempt as validated'
            return 'retain', 'attempt_evidence_preserved', 'attempt is failed, interrupted, unvalidated or in a preserved lane'
        return 'retain', 'attempt_receipts', 'attempt receipt'
    if parts[0] == 'lanes' and len(parts) >= 3:
        lane = ctx['dirs'].get(parts[1])
        if lane is None:
            return 'retain', 'unclassified', 'lane directory without a journal lane'
        if not lane['compactable']:
            return 'retain', 'lane_preserved', lane['reason']
        section = parts[2]
        if section == 'frozen':
            return 'retain', 'build_identity_frozen_inputs', 'build identity and frozen inputs'
        if len(parts) == 3 and section in ('manifest.json', 'headroom-gate.json'):
            return 'retain', 'contracts_pins', 'lane contract / gate proof'
        if section == 'final':
            return 'retain', 'final_receipts', 'held-out final evidence'
        run = Path(lane['run']).name
        if section == run and len(parts) >= 4:
            leaf = parts[3]
            if len(parts) == 4:
                table = {'initial-state.json': 'initial_checkpoint', 'best-policy.json': 'selected_policy',
                         'research-best-policy.json': 'selected_policy',
                         'training.jsonl': 'selection_history', 'report.json': 'run_reports',
                         'fork-source.json': 'run_reports'}
                if leaf == 'checkpoint.json':
                    if ctx['release_full_resume']:
                        return 'discard', 'released_full_resume_checkpoint', 'operator released the full-resume checkpoint'
                    return 'retain', 'full_resume_checkpoint', CATEGORIES['full_resume_checkpoint'][1]
                if leaf in table:
                    return 'retain', table[leaf], CATEGORIES[table[leaf]][1]
            elif len(parts) == 5 and leaf == 'actor-archive':
                match = ARCHIVE_NAME.match(name)
                if match and match.group(2):
                    return 'retain', 'archive_metadata', CATEGORIES['archive_metadata'][1]
                if match:
                    iteration = int(match.group(1))
                    if iteration in lane['selected_iterations']:
                        return 'retain', 'selected_actor_snapshot', 'initial, final or best iteration'
                    if lane['verified_models'].get(iteration) is True:
                        return 'discard', 'unselected_actor_snapshot', 'hash matches its retained metadata'
                    return 'retain', 'archive_metadata', 'snapshot lacks verified metadata; kept'
    return 'retain', 'unclassified', 'not recognised as safely discardable'


def _verify_models(lane):
    run = Path(lane['run'])
    models, metadata = _archive_files(run)
    verified = {}
    for iteration, path in models.items():
        meta = _optional(metadata[iteration]) if iteration in metadata else None
        verified[iteration] = bool(isinstance(meta, dict) and meta.get('iteration') == iteration
                                   and meta.get('policy_sha256') == _hash(path))
    return verified


def _within_options(root, history, repo, allow_external):
    if _within(history, root) or _within(root, history):
        raise ValueError('history and campaign roots must be separate')
    data = storage.configured_data_root(repo)
    route = dict(configured=data is not None, data_root=str(data) if data else None,
                 campaign_on_data_root=bool(data) and _within(root, data),
                 history_on_data_root=bool(data) and _within(history, data))
    if data is not None and not route['history_on_data_root'] and not allow_external:
        raise ValueError('archive history must be routed under the configured data root: ' + str(data))
    return route


def _evaluate(root, history_root, nominations=(), release_full_resume=False, repo=None,
              allow_external_history=False, locks_held=False):
    root = _safe(root, root)
    history = _safe(history_root, history_root)
    route = _within_options(root, history, repo, allow_external_history)
    _output_scope(root)
    marker = _optional(root/MARKER)
    if marker is not None and marker.get('status') != 'restored':
        raise ValueError('campaign is already compacted (marker status %r)' % (marker.get('status'),))
    if _pinned(root, history):
        raise ValueError('campaign is pinned')
    manifest = _verify_contract(root)
    journal = Journal(root)
    state = journal.state
    if not state or state.get('terminal') is not True or state.get('pending'):
        raise ValueError('campaign is not terminal in its recovery journal')
    if len(state['lanes']) != len(manifest['lanes']):
        raise ValueError('journal and manifest lane counts differ')
    rows = [row for row in _files(root) if not row['path'].endswith('.lock')]
    ownership = _confirm_ownership(root, rows, locks_held)
    present = {row['path'] for row in rows}
    nominated = []
    for value in nominations:
        rel = Path(value).as_posix()
        if Path(value).is_absolute() or '..' in Path(value).parts or rel not in present:
            raise ValueError('nominated review replay is not a file in the campaign: ' + str(value))
        nominated.append(rel)
    nominated = sorted(set(nominated))
    blocked = state.get('blocked')
    lanes, dirs = {}, {}
    for index, lane in enumerate(state['lanes']):
        folder = root/'lanes'/f'lane-{index:02d}'
        info = _lane_summary(index, lane, folder, root, blocked)
        if info['compactable']:
            info['verified_models'] = _verify_models(info)
        lanes[index] = info
        dirs[f'lane-{index:02d}'] = info
    ctx = dict(attempts=_attempts(root), lanes=lanes, dirs=dirs, nominated=set(nominated),
               any_compactable=any(info['compactable'] for info in lanes.values()),
               release_full_resume=bool(release_full_resume))
    files, categories = [], {}
    for row in rows:
        action, category, reason = _classify(row['path'], row, ctx)
        entry = dict(row, action=action, category=category)
        if action == 'discard':
            entry['sha256'] = _hash(root/row['path'])
            entry['reason'] = reason
        files.append(entry)
        bucket = categories.setdefault(category, dict(action=action, files=0, bytes=0, rule=CATEGORIES[category][1]))
        bucket['files'] += 1
        bucket['bytes'] += row['size']
    discard = [entry for entry in files if entry['action'] == 'discard']
    plan = dict(schema=1, format=PLAN_FORMAT, root=str(root), history_root=str(history), routing=route,
                options=dict(release_full_resume=bool(release_full_resume)), nominations=nominated,
                ownership=ownership,
                authority_sha256={name: _hash(root/name) for name in
                                  ('journal.jsonl', 'status.json', 'resilient-manifest.json', 'contract.json')},
                lanes=[{k: v for k, v in lanes[i].items() if k not in ('verified_models', 'run')} for i in sorted(lanes)],
                categories=categories, files=files,
                estimated_reclaimed_bytes=sum(entry['size'] for entry in discard),
                retained_bytes=sum(entry['size'] for entry in files if entry['action'] == 'retain'),
                discard_count=len(discard),
                resumable_after_apply=False if discard else None,
                transition='archive discardable bytes losslessly, then remove them; a compacted campaign is '
                           'not asserted resumable until restore_campaign() verifies every byte and path identity')
    plan['preview_sha256'] = _digest(plan)
    return plan


def preview_campaign(root, history_root=None, nominations=(), release_full_resume=False, repo=None,
                     allow_external_history=False):
    """Dry run: reads and hashes, writes nothing, takes no lock."""
    history_root = default_history_root(repo) if history_root is None else history_root
    return _evaluate(root, history_root, nominations, release_full_resume, repo, allow_external_history)


def render_review(plan):
    """Plain-text review of exactly what a plan retains and discards."""
    lines = ['ACH-1280 resilient retention plan %s' % plan['preview_sha256'],
             'campaign: %s' % plan['root'], 'history:  %s' % plan['history_root'],
             'routing:  %s' % json.dumps(plan['routing'], sort_keys=True), 'ownership evidence:']
    lines += ['  - ' + item for item in plan['ownership']]
    lines.append('lanes:')
    for lane in plan['lanes']:
        lines.append('  lane %02d stage=%s outcome=%s compactable=%s: %s' % (
            lane['lane'], lane['stage'], lane['outcome'], lane['compactable'], lane['reason']))
    lines.append('categories (action, files, bytes):')
    for name, bucket in sorted(plan['categories'].items(), key=lambda item: (item[1]['action'], item[0])):
        lines.append('  %-8s %-34s %6d %12d  %s' % (bucket['action'], name, bucket['files'], bucket['bytes'], bucket['rule']))
    lines.append('discard %d files, estimated reclaim %d bytes; retained %d bytes' % (
        plan['discard_count'], plan['estimated_reclaimed_bytes'], plan['retained_bytes']))
    lines.append('nominated replays: %s' % (', '.join(plan['nominations']) or 'none'))
    lines.append('resumable after apply: %s' % ('NO (non-resumable until verified restore)' if plan['discard_count'] else 'unchanged (nothing to compact)'))
    lines.append('apply requires: --ack %s' % plan['preview_sha256'])
    return '\n'.join(lines)


# ------------------------------------------------------------------ archive

def _archive_dir(root, history, plan_sha):
    identity = hashlib.sha256(os.path.normcase(str(root)).encode()).hexdigest()[:24]
    return history/'resilient-campaigns'/identity/plan_sha[:16]


def _stream_hash(stream, sink=None):
    digest = hashlib.sha256()
    size = 0
    for block in iter(lambda: stream.read(1024*1024), b''):
        digest.update(block)
        size += len(block)
        if sink is not None:
            sink.write(block)
    return digest.hexdigest(), size


def _write_archive(root, archive, discard):
    archive.mkdir(parents=True, exist_ok=True)
    target = archive/'payload.zip'
    fd, name = tempfile.mkstemp(dir=archive, prefix='.payload-')
    os.close(fd)
    try:
        with zipfile.ZipFile(name, 'w', zipfile.ZIP_DEFLATED, allowZip64=True) as bundle:
            for entry in discard:
                info = zipfile.ZipInfo(entry['path'], date_time=(1980, 1, 1, 0, 0, 0))
                info.compress_type = zipfile.ZIP_DEFLATED
                with (root/entry['path']).open('rb') as source, bundle.open(info, 'w', force_zip64=True) as sink:
                    digest, size = _stream_hash(source, sink)
                if digest != entry['sha256'] or size != entry['size']:
                    raise ValueError('source changed while archiving: ' + entry['path'])
        with open(name, 'r+b') as stream:
            os.fsync(stream.fileno())
        _replace_with_retry(name, target)
    finally:
        if os.path.exists(name):
            os.unlink(name)
    return target


def _verify_archive(archive, index):
    target = archive/'payload.zip'
    if not target.is_file() or _hash(target) != index['archive_sha256']:
        raise ValueError('archive payload is missing or changed')
    expected = {entry['path']: entry for entry in index['files']}
    try:
        with zipfile.ZipFile(target) as bundle:
            if set(bundle.namelist()) != set(expected):
                raise ValueError('archive members differ from the plan')
            for name, entry in expected.items():
                with bundle.open(name) as stream:
                    digest, size = _stream_hash(stream)
                if digest != entry['sha256'] or size != entry['size']:
                    raise ValueError('archive member failed verification: ' + name)
    except (zipfile.BadZipFile, OSError) as error:
        raise ValueError('archive payload is unreadable: ' + str(error)) from error


def _marker(root, history, plan, archive, status):
    return dict(schema=1, format=MARKER_FORMAT, status=status, root=str(root), history_root=str(history),
                archive=str(archive), plan_sha256=plan['preview_sha256'], resumable=False,
                files=plan['discard_count'], note='compacted campaigns are never asserted resumable; '
                'only restore_campaign()/assess_resumable() may restore that claim')


def _verify_sources(root, plan):
    """Current tree must equal the plan, except planned-discard files already removed."""
    current = {row['path']: row for row in _files(root) if not row['path'].endswith('.lock') and row['path'] != MARKER}
    planned = {row['path']: row for row in plan['files'] if row['path'] != MARKER}
    extra = sorted(set(current) - set(planned))
    if extra:
        raise ValueError('campaign changed since plan; unexpected file: ' + extra[0])
    for rel, row in planned.items():
        seen = current.get(rel)
        if seen is None:
            if row['action'] != 'discard':
                raise ValueError('campaign changed since plan; retained file missing: ' + rel)
            continue
        if seen['size'] != row['size'] or seen['mtime_ns'] != row['mtime_ns']:
            raise ValueError('campaign changed since plan: ' + rel)
        if row['action'] == 'discard' and _hash(root/rel) != row['sha256']:
            raise ValueError('source bytes changed since plan: ' + rel)


def _remove(path, size, digest):
    # Hash and mark deletion through the same Windows write/rename-protected
    # handle. A preceding path hash is insufficient against concurrent edits.
    remove_verified(path, size, digest)


def _same_volume(first, second):
    try:
        return os.stat(first).st_dev == os.stat(second).st_dev
    except OSError:
        return None


def apply_plan(plan, history_root, acknowledged_sha256, repo=None, allow_external_history=False):
    """Apply one reviewed plan. Idempotent; a partial run is resumed by re-calling."""
    history = _safe(history_root, history_root)
    root = _safe(plan['root'], plan['root'])
    unsigned = {k: v for k, v in plan.items() if k != 'preview_sha256'}
    if _digest(unsigned) != plan.get('preview_sha256') or plan.get('format') != PLAN_FORMAT:
        raise ValueError('plan was changed')
    if acknowledged_sha256 != plan['preview_sha256']:
        raise ValueError('plan was not acknowledged: pass the reviewed preview_sha256')
    if str(history) != plan['history_root']:
        raise ValueError('history root differs from plan')
    discard = [entry for entry in plan['files'] if entry['action'] == 'discard']
    if not discard:
        return dict(status='nothing_to_compact', root=str(root), reclaimed_bytes=0, resumable_supported=None)
    archive = _archive_dir(root, history, plan['preview_sha256'])
    index_path = archive/'index.json'
    if _pinned(root, history):
        raise ValueError('campaign is pinned')
    if sys.platform != 'win32':
        raise ValueError('safe compaction requires Windows file-sharing locks; originals retained')
    with _hold_locks(root), contextlib.ExitStack() as protected:
        if _pinned(root, history):
            raise ValueError('campaign is pinned')
        marker = _optional(root/MARKER)
        applied = False
        if index_path.exists():
            protected.enter_context(locked_file(archive/'payload.zip'))
            index = _load(_safe(history, index_path))
            if (index.get('plan_sha256') != plan['preview_sha256'] or not _same_path(index.get('root', ''), root)
                    or index.get('format') != INDEX_FORMAT or _load(_safe(history, archive/'plan.json')) != plan):
                raise ValueError('conflicting archive transition')
            if marker is not None and marker.get('plan_sha256') != plan['preview_sha256'] and marker.get('status') != 'restored':
                raise ValueError('conflicting compaction marker')
            _evaluate_quiescent(root, history, plan)
            _verify_sources(root, plan)
            applied = index.get('status') == 'complete'
        else:
            current = _evaluate(root, history, plan['nominations'], plan['options']['release_full_resume'],
                                repo, allow_external_history, locks_held=True)
            if current != plan:
                raise ValueError('campaign changed since plan')
            payload = _write_archive(root, archive, discard)
            protected.enter_context(locked_file(payload))
            index = dict(schema=1, format=INDEX_FORMAT, status='archived', root=str(root), plan_sha256=plan['preview_sha256'],
                         files=[{k: e[k] for k in ('path', 'size', 'sha256', 'category', 'reason')} for e in discard],
                         archive='payload.zip', archive_sha256=_hash(payload), archive_bytes=payload.stat().st_size,
                         reclaimed_bytes=plan['estimated_reclaimed_bytes'], delete_pending=True)
            _verify_archive(archive, index)
            _write(archive/'plan.json', plan)
            _write(index_path, index)
        _verify_archive(archive, index)
        if marker is None or marker.get('status') == 'restored' or marker.get('plan_sha256') != plan['preview_sha256']:
            _write(root/MARKER, _marker(root, history, plan, archive, 'pending'))
        if not applied:
            for entry in discard:
                path = _safe(root, root/entry['path'])
                if not path.exists():
                    continue
                if _pinned(root, history):
                    raise ValueError('campaign became pinned')
                info = path.stat()
                if info.st_size != entry['size'] or info.st_mtime_ns != entry['mtime_ns'] or _hash(path) != entry['sha256']:
                    raise ValueError('source changed during compaction: ' + entry['path'])
                try:
                    _remove(path, entry['size'], entry['sha256'])
                except OSError as error:
                    index['pending_error'] = dict(path=entry['path'], error=str(error), retry='re-run apply with the same plan')
                    _write(index_path, index)
                    raise
            index.pop('pending_error', None)
            index.update(status='complete', delete_pending=False)
            _write(index_path, index)
            _write(root/MARKER, _marker(root, history, plan, archive, 'compacted'))
    return dict(status='compacted', already_applied=applied, root=str(root), archive=str(archive),
                files_removed=len(discard), reclaimed_bytes=index['reclaimed_bytes'], archive_bytes=index['archive_bytes'],
                archive_on_same_volume=_same_volume(root, archive), resumable_supported=False)


def _evaluate_quiescent(root, history, plan):
    """Retry path: terminal journal, ownership and pins are re-proved without a full re-plan."""
    if _pinned(root, history):
        raise ValueError('campaign is pinned')
    _verify_contract(root)
    state = Journal(root).state
    if not state or state.get('terminal') is not True or state.get('pending'):
        raise ValueError('campaign is not terminal in its recovery journal')
    for name, digest in plan['authority_sha256'].items():
        if _hash(root/name) != digest:
            raise ValueError('campaign authority changed since plan: ' + name)
    _confirm_ownership(root, [r for r in _files(root) if not r['path'].endswith('.lock')], True)


# ------------------------------------------------------------------ restore

def _marker_context(root, history_root):
    root = _safe(root, root)
    history = _safe(history_root, history_root)
    marker = _optional(root/MARKER)
    if not isinstance(marker, dict) or marker.get('format') != MARKER_FORMAT:
        raise ValueError('campaign has no retention marker')
    if not _same_path(marker['root'], root):
        raise ValueError('canonical path identity changed: marker names ' + marker['root'])
    archive = _archive_dir(root, history, marker['plan_sha256'])
    if not _same_path(marker['archive'], archive):
        raise ValueError('archive location differs from the marker')
    index = _load(_safe(history, archive/'index.json'))
    plan = _load(_safe(history, archive/'plan.json'))
    unsigned = {k: v for k, v in plan.items() if k != 'preview_sha256'}
    if (_digest(unsigned) != plan['preview_sha256'] or plan['preview_sha256'] != marker['plan_sha256']
            or index.get('plan_sha256') != plan['preview_sha256'] or not _same_path(plan['root'], root)):
        raise ValueError('archive plan identity changed')
    return root, history, marker, archive, index, plan


def restore_campaign(root, history_root):
    """Verified, non-overwriting restore of every archived byte; then re-assess resumability."""
    root, history, marker, archive, index, plan = _marker_context(root, history_root)
    with _hold_locks(root), locked_file(archive/'payload.zip'):
        _confirm_ownership(root, [r for r in _files(root) if not r['path'].endswith('.lock')], True)
        _verify_archive(archive, index)
        restored = present = 0
        todo = []
        for entry in index['files']:
            path = _safe(root, root/entry['path'])
            if path.exists():
                if _hash(path) != entry['sha256']:
                    raise ValueError('refusing to overwrite a different file: ' + entry['path'])
                present += 1
            else:
                todo.append((entry, path))
        with zipfile.ZipFile(archive/'payload.zip') as bundle:
            for entry, path in todo:
                path.parent.mkdir(parents=True, exist_ok=True)
                fd, name = tempfile.mkstemp(dir=path.parent, prefix='.restore-')
                try:
                    with os.fdopen(fd, 'wb') as sink, bundle.open(entry['path']) as source:
                        digest, size = _stream_hash(source, sink)
                        sink.flush()
                        os.fsync(sink.fileno())
                    if digest != entry['sha256'] or size != entry['size']:
                        raise ValueError('restored bytes failed verification: ' + entry['path'])
                    # Atomic create-only publication: a concurrent creator wins
                    # and is preserved, even after the earlier existence check.
                    os.link(name, path)
                finally:
                    if os.path.exists(name):
                        os.unlink(name)
                restored += 1
        for entry in index['files']:
            if _hash(_safe(root, root/entry['path'])) != entry['sha256']:
                raise ValueError('post-restore verification failed: ' + entry['path'])
        index.update(status='restored')
        _write(archive/'index.json', index)
        verdict = assess_resumable(root, history, _restoring=True)
        _write(root/MARKER, dict(marker, status='restored', resumable=verdict['resumable_supported'],
                                 note='all archived bytes were restored and hash-verified; resumable reflects assess_resumable'))
    return dict(restored=restored, already_present=present, resumable_supported=verdict['resumable_supported'],
                reasons=verdict['reasons'])


def _lane_byte_problems(index, lane, folder):
    problems = []
    run = Path(lane['run']) if lane.get('run') else None
    if run is None:
        return problems
    label = 'lane %d' % index
    if not _within(run, folder):
        return [label + ': run is outside its canonical lane root']
    checkpoint = _optional(run/'checkpoint.json')
    if not isinstance(checkpoint, dict) or type(checkpoint.get('completed_iterations')) is not int:
        return [label + ': full-resume checkpoint is missing or invalid']
    selected_policy = ('research-best-policy.json' if (checkpoint.get('config') or {}).get('research_only') is True
                       else 'best-policy.json')
    for name in ('initial-state.json', selected_policy):
        if not (run/name).is_file():
            problems.append('%s: %s is missing' % (label, name))
    models, metadata = _archive_files(run)
    if set(models) != set(metadata):
        problems.append(label + ': actor archive models and metadata differ')
    interval = (checkpoint.get('config') or {}).get('actor_archive_interval', 0)
    if type(interval) is int and interval > 0:
        want = {0} | set(range(interval, checkpoint['completed_iterations']+1, interval))
        if checkpoint['completed_iterations'] == (checkpoint.get('config') or {}).get('iterations'):
            want.add(checkpoint['completed_iterations'])
        if not want <= set(models):
            problems.append(label + ': actor archive misses iterations %s' % sorted(want - set(models)))
    for iteration, path in models.items():
        meta = _optional(metadata[iteration]) if iteration in metadata else None
        if not isinstance(meta, dict) or meta.get('policy_sha256') != _hash(path):
            problems.append('%s: actor snapshot %d does not match its metadata' % (label, iteration))
    return problems


def assess_resumable(root, history_root=None, _restoring=False):
    """May the campaign's BYTES and canonical paths support a resume assertion?

    Never trusts a marker: it recomputes contracts, pins, lane identities, every
    archived byte and the native resume prerequisites from disk.
    """
    root = _safe(root, root)
    reasons = []
    marker = _optional(root/MARKER)
    compacted = marker is not None
    if marker is not None and not _restoring:
        if marker.get('status') != 'restored':
            reasons.append('compacted (marker status %r): discarded bytes are not present' % (marker.get('status'),))
        else:
            try:
                where = history_root if history_root is not None else marker['history_root']
                _, _, _, archive, index, _ = _marker_context(root, where)
                _verify_archive(archive, index)
                for entry in index['files']:
                    path = root/entry['path']
                    if not path.is_file() or _hash(path) != entry['sha256']:
                        reasons.append('archived file is not restored: ' + entry['path'])
            except (ValueError, OSError, KeyError) as error:
                reasons.append('cannot verify restoration: ' + str(error))
    try:
        manifest = _verify_contract(root, lenient_external=False)
        state = Journal(root).state
        if not state or state.get('terminal') is not True:
            reasons.append('journal is not terminal')
        else:
            for index, lane in enumerate(state['lanes']):
                reasons += _lane_byte_problems(index, lane, root/'lanes'/f'lane-{index:02d}')
            if len(state['lanes']) != len(manifest['lanes']):
                reasons.append('journal and manifest lane counts differ')
    except (ValueError, OSError, KeyError, TypeError) as error:
        reasons.append(str(error))
    return dict(compacted=compacted, resumable_supported=not reasons, reasons=reasons,
                scope='byte and path-identity support only; not a launch permission')


def tree_bytes(root):
    return sum(row['size'] for row in _files(_safe(root, root)))


# ---------------------------------------------------------------------- CLI

def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.split('\n')[0])
    sub = parser.add_subparsers(dest='mode', required=True)
    for name in ('plan', 'apply', 'restore', 'pin', 'unpin', 'assess'):
        command = sub.add_parser(name)
        command.add_argument('--repo', type=Path, help='checkout used for ach_data_paths routing')
        command.add_argument('--history-root', type=Path)
        if name != 'apply':
            command.add_argument('--root', type=Path, required=True)
        if name == 'plan':
            command.add_argument('--nominate', action='append', default=[], help='campaign-relative review replay to keep')
            command.add_argument('--release-full-resume', action='store_true')
            command.add_argument('--out', type=Path, help='write the reviewable plan JSON here (outside the campaign)')
        if name == 'apply':
            command.add_argument('--plan', type=Path, required=True)
            command.add_argument('--ack', required=True, help='the reviewed preview_sha256')
    args = parser.parse_args(argv)
    history = args.history_root or default_history_root(args.repo)
    try:
        if args.mode == 'plan':
            plan = preview_campaign(args.root, history, args.nominate, args.release_full_resume, args.repo)
            if args.out:
                _write(args.out, plan)
            print(render_review(plan))
        elif args.mode == 'apply':
            print(json.dumps(apply_plan(_load(args.plan), history, args.ack, args.repo), indent=2))
        elif args.mode == 'restore':
            print(json.dumps(restore_campaign(args.root, history), indent=2))
        elif args.mode == 'assess':
            print(json.dumps(assess_resumable(args.root, history), indent=2))
        else:
            print(json.dumps(pin_campaign(args.root, history, args.mode == 'pin')))
    except (ValueError, OSError, KeyError) as error:
        print('resilient retention refused: ' + str(error), file=sys.stderr)
        return 2
    return 0


if __name__ == '__main__':
    raise SystemExit(main())
