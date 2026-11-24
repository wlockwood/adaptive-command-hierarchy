"""Bounded local resource-claim registry for admission across training profiles (ACH-1278).

What this is
    A cooperative, single-host registry of *declared* capacity claims. Before a profile
    launches a campaign it asks ``ClaimService.admit`` for a claim describing

    * a declared worker ceiling (the most native workers the campaign may run at once),
    * remaining output reservations per path (bytes the campaign may still write),
    * optional shared frozen files (counted ONCE per key however many claims name them),
    * owner identity (pid + process start token + host + per-claim secret).

    Admission refuses when the sum of every other valid claim plus the request would exceed the
    declared host worker ceiling, or would not fit in the *measured* free space of a volume above
    its floor. Release removes the claim and writes a release receipt.

Capacity reservation versus measured CPU utilization
    A claim is a promise recorded on disk. The registry never samples CPU load, never measures how
    busy a claimed worker actually is, and never throttles anything. An idle campaign still holds its
    declared workers; a busy one that is not claimed is invisible here. Disk is the exception:
    free bytes ARE measured at admission time (``shutil.disk_usage``), but only to check that the sum of
    declared remaining reservations still fits; reservations of other claims are subtracted because
    their remaining bytes are not yet on disk. Treat the result as an admission gate, not a
    utilization meter. Callers that bypass the registry (direct ``prepare``/``run``, other tools)
    are not counted; it is cooperative, not an enforcement boundary.

Safety rules
    * Claims never expire. An old timestamp, a missing heartbeat, or a reused PID never frees a claim.
    * The registry has no process-control code at all: it never stops, signals or suspends a process.
    * Release and renewal need the per-claim secret held by the claimant, not a PID match.
    * A claim whose owner is gone, reused-PID or unknowable keeps counting until an operator
      reclaims it with an explicit, recorded attestation (a live owner can never be reclaimed).
    * A damaged claim file, unknown format or mismatched name makes the whole registry ambiguous:
      admission refuses (fail closed) and nothing is deleted or repaired.
    * Operator overrides are typed, bounded (25% of the worker ceiling, 50% of the free floor), applied
      only to the extent needed, never override identity/ownership/shared-key/duplicate refusals, never
      allow reserved bytes to exceed measured free space, and are written into the claim and receipt.

Storage
    ``default_registry_root`` routes through ``ach_data_paths``; nothing here names a drive. The only
    filesystem writes are inside the registry folder (``claims/``, ``receipts/``, ``registry.lock``).
    Locking and atomic writes reuse ``resilient_training_state.OutputLock`` and
    ``overnight_fixed_training.persist``; process start identity reuses
    ``resilient_training_process.creation_identity`` on Windows.

Integration point
    ``resilient_training.launch_profile`` (see ``agent-board/ACH-1278-launcher-hook.patch``): after the
    profile report is ready and under ``launch.lock``, wrap the campaign in ``ClaimService.hold`` so a
    refused claim creates no campaign directory and the claim is released when the launcher exits.
"""
from __future__ import annotations

import contextlib
import dataclasses
import hashlib
import os
import platform
from pathlib import Path
import re
import secrets
import shutil
import sys
import time
import uuid

import ach_data_paths as storage
from overnight_fixed_training import MAX_WORKERS, persist, read, stamp
from resilient_training_state import OutputLock

CLAIM_FORMAT = 'ach-training-resource-claim-v1'
RECEIPT_FORMAT = 'ach-training-resource-release-v1'
GIB = 2**30
DEFAULT_MIN_FREE_BYTES = 10*GIB       # mirrors the resilient campaign manifest's min_free_bytes
MAX_RESERVATION_BYTES = 1024*GIB      # mirrors the campaign's --output-gib upper bound
WORKER_OVERRIDE_DIVISOR = 4           # an override may add at most ceiling//4 workers
FLOOR_OVERRIDE_DIVISOR = 2            # an override may relax the free floor by at most floor//2
_ID = re.compile(r'[0-9a-f]{32}\Z')
_HASH = re.compile(r'[0-9a-f]{64}\Z')


class RegistryError(RuntimeError):
    """Registry cannot be trusted or locked; fail closed."""


class RegistryBusy(RegistryError):
    pass


class ClaimRefused(ValueError):
    """Admission was refused (raised by ``hold``; ``admit`` returns a Decision instead)."""


class ClaimOwnershipError(ValueError):
    """The caller does not hold authority over this claim."""


def _text(value, label, maximum=200):
    if not isinstance(value, str) or not value.strip() or len(value) > maximum or not value.isprintable():
        raise ValueError('invalid '+label)
    return value


def _count(value, label, low, high):
    if type(value) is not int or not low <= value <= high:
        raise ValueError('invalid '+label)
    return value


@dataclasses.dataclass(frozen=True)
class Policy:
    """Declared (not measured) host limits that every admission is checked against."""
    worker_ceiling: int
    min_free_bytes: int = DEFAULT_MIN_FREE_BYTES

    def __post_init__(self):
        _count(self.worker_ceiling, 'worker ceiling', 1, MAX_WORKERS)
        _count(self.min_free_bytes, 'free-space floor', 0, 2**50)

    @classmethod
    def for_host(cls):
        """Convenience default: one declared worker per logical CPU. It is a declaration, not a measurement."""
        return cls(min(os.cpu_count() or 1, MAX_WORKERS))

    def override_bounds(self):
        return dict(extra_workers=self.worker_ceiling//WORKER_OVERRIDE_DIVISOR,
                    relax_free_bytes=self.min_free_bytes//FLOOR_OVERRIDE_DIVISOR)


@dataclasses.dataclass(frozen=True)
class OutputReservation:
    path: object
    remaining_bytes: int


@dataclasses.dataclass(frozen=True)
class SharedFile:
    """A file stored physically ONCE and referenced by several claims; ``key`` is its identity."""
    key: str
    path: object
    bytes: int


@dataclasses.dataclass(frozen=True)
class ClaimRequest:
    profile: str
    campaign: str
    workers: int
    outputs: tuple = ()
    shared: tuple = ()


@dataclasses.dataclass(frozen=True)
class OperatorOverride:
    """Explicit, bounded relaxation of the host-level worker ceiling and/or free-space floor."""
    operator: str
    reason: str
    extra_workers: int = 0
    relax_free_bytes: int = 0

    def __post_init__(self):
        _text(self.operator, 'operator', 80)
        if len(_text(self.reason, 'reason', 400).strip()) < 10:
            raise ValueError('override reason must explain itself (10+ characters)')
        _count(self.extra_workers, 'extra workers', 0, MAX_WORKERS)
        _count(self.relax_free_bytes, 'relaxed bytes', 0, 2**50)
        if not self.extra_workers and not self.relax_free_bytes:
            raise ValueError('override requests nothing')


@dataclasses.dataclass(frozen=True)
class Attestation:
    """Operator statement required to reclaim a claim whose owner is not provably live."""
    operator: str
    reason: str
    confirmed_no_workers: bool
    accept_unproven_owner: bool = False

    def __post_init__(self):
        _text(self.operator, 'operator', 80)
        if len(_text(self.reason, 'reason', 400).strip()) < 10:
            raise ValueError('attestation reason must explain itself (10+ characters)')


@dataclasses.dataclass(frozen=True)
class Claim:
    """Handle returned to the claimant; ``secret`` is the only authority to release or renew."""
    claim_id: str
    secret: str = dataclasses.field(repr=False)
    record: dict = dataclasses.field(repr=False, compare=False)


@dataclasses.dataclass(frozen=True)
class Decision:
    admitted: bool
    reasons: tuple
    claim: object = None
    overrides_applied: tuple = ()
    accounting: dict = dataclasses.field(default_factory=dict)


# --- storage and process identity -------------------------------------------------------------

def default_registry_root(repo=None):
    """Shared by all profiles on this host; routed through ACH storage configuration, never created here."""
    return storage.profiles_root(repo)/'resource-claims'


def nearest_existing(path):
    path = Path(path).resolve()
    while not path.exists() and path != path.parent:
        path = path.parent
    return path


def volume_identity(path):
    """Stable device identity of the volume that holds (or would hold) ``path``."""
    anchor = nearest_existing(path)
    device = anchor.stat().st_dev
    if type(device) is not int or device == 0:
        raise ValueError('volume identity unavailable for '+str(anchor))
    return 'dev-%x' % device


def measured_free_bytes(_volume, path):
    return shutil.disk_usage(nearest_existing(path)).free


def _inspect_pid(pid):
    """Return ('present', start_token) | ('gone', None) | ('unknown', None). Never touches the process."""
    if type(pid) is not int or pid <= 0:
        return 'unknown', None
    if sys.platform == 'win32':
        import ctypes
        from ctypes import wintypes as w
        from resilient_training_process import creation_identity
        kernel = ctypes.WinDLL('kernel32', use_last_error=True)
        kernel.OpenProcess.argtypes = [w.DWORD, w.BOOL, w.DWORD]
        kernel.OpenProcess.restype = w.HANDLE
        kernel.GetExitCodeProcess.argtypes = [w.HANDLE, ctypes.POINTER(w.DWORD)]
        kernel.GetExitCodeProcess.restype = w.BOOL
        kernel.CloseHandle.argtypes = [w.HANDLE]
        handle = kernel.OpenProcess(0x1000, False, pid)  # PROCESS_QUERY_LIMITED_INFORMATION
        if not handle:
            return ('gone', None) if ctypes.get_last_error() == 87 else ('unknown', None)
        try:
            code = w.DWORD()
            if not kernel.GetExitCodeProcess(handle, ctypes.byref(code)):
                return 'unknown', None
            if code.value != 259:  # STILL_ACTIVE: a lingering handle elsewhere must not look alive
                return 'gone', None
            return 'present', creation_identity(handle)
        except OSError:
            return 'unknown', None
        finally:
            kernel.CloseHandle(handle)
    if sys.platform.startswith('linux'):
        try:
            text = Path('/proc/%d/stat' % pid).read_text()
            fields = text[text.rindex(')')+2:].split()
            return ('gone', None) if fields[0] == 'Z' else ('present', int(fields[19]))
        except (FileNotFoundError, ProcessLookupError):
            return 'gone', None
        except (OSError, ValueError, IndexError):
            return 'unknown', None
    return 'unknown', None


def owner_of_pid(pid, host=None):
    state, token = _inspect_pid(pid)
    return dict(pid=pid, start_token=token if state == 'present' else None,
                host=host or platform.node(), instance=uuid.uuid4().hex)


def probe_owner(owner, host=None):
    """'live' | 'gone' | 'reused' | 'unknown'. 'live' needs matching pid AND start token on this host."""
    if owner.get('host') != (host or platform.node()):
        return 'unknown'
    state, token = _inspect_pid(owner.get('pid'))
    if state != 'present':
        return state
    if owner.get('start_token') is None or token is None:
        return 'unknown'
    return 'live' if token == owner['start_token'] else 'reused'


# --- record validation ------------------------------------------------------------------------

def _validate_record(data, name):
    try:
        return _check_record(data, name)
    except (KeyError, TypeError, AttributeError) as error:
        raise ValueError('malformed claim: '+repr(error)) from error


def _check_record(data, name):
    if not isinstance(data, dict) or data.get('format') != CLAIM_FORMAT:
        raise ValueError('unsupported claim format')
    claim_id = data.get('claim_id')
    if not isinstance(claim_id, str) or not _ID.match(claim_id) or name != claim_id+'.json':
        raise ValueError('claim identity does not match its file')
    _text(data['profile'], 'profile')
    _text(data['campaign'], 'campaign')
    _count(data['workers'], 'workers', 1, MAX_WORKERS)
    if not isinstance(data['secret_sha256'], str) or not _HASH.match(data['secret_sha256']):
        raise ValueError('invalid secret digest')
    for row in data['outputs']:
        _text(row['path'], 'output path', 4096)
        _text(row['volume'], 'output volume')
        _count(row['remaining_bytes'], 'remaining bytes', 0, MAX_RESERVATION_BYTES)
        _count(row['initial_bytes'], 'initial bytes', row['remaining_bytes'], MAX_RESERVATION_BYTES)
    for row in data['shared']:
        _text(row['key'], 'shared key')
        _text(row['volume'], 'shared volume')
        _text(row['path'], 'shared path', 4096)
        _count(row['bytes'], 'shared bytes', 0, MAX_RESERVATION_BYTES)
    owner = data['owner']
    _count(owner['pid'], 'owner pid', 0, 2**32)
    if owner['start_token'] is not None:
        _count(owner['start_token'], 'owner start token', 0, 2**64)
    _text(owner['host'], 'owner host')
    _text(owner['instance'], 'owner instance')
    if not isinstance(data['overrides'], list):
        raise ValueError('invalid overrides')
    return data


def _digest(secret):
    return hashlib.sha256(secret.encode()).hexdigest()


class ClaimService:
    """Admission and release over one registry folder. Safe for concurrent processes."""

    def __init__(self, root, policy, *, volume_of=volume_identity, free_bytes=measured_free_bytes,
                 probe=probe_owner, owner=None, lock_timeout=10.0, host=None):
        self.root = Path(root)
        self.policy = policy
        self.volume_of = volume_of
        self.free_bytes = free_bytes
        self.probe = probe
        self.owner = owner
        self.lock_timeout = lock_timeout
        self.host = host or platform.node()
        self.claims_dir = self.root/'claims'
        self.receipts_dir = self.root/'receipts'

    # -- locking and loading
    @contextlib.contextmanager
    def _locked(self):
        for folder in (self.claims_dir, self.receipts_dir):
            folder.mkdir(parents=True, exist_ok=True)
        deadline = time.monotonic()+self.lock_timeout
        while True:
            try:
                lock = OutputLock(self.root/'registry.lock')
                break
            except OSError as error:
                if time.monotonic() >= deadline:
                    raise RegistryBusy('registry lock busy; refusing') from error
                time.sleep(.02)
        try:
            yield
        finally:
            lock.close()

    def _load(self):
        claims, problems, leftovers = {}, [], []
        for path in sorted(self.claims_dir.iterdir()) if self.claims_dir.exists() else ():
            if path.name.endswith('.tmp'):
                leftovers.append(path.name)  # an unpublished write; it never granted anything
                continue
            try:
                record = _validate_record(read(path), path.name)
                claims[record['claim_id']] = record
            except (OSError, ValueError, KeyError, TypeError, AttributeError) as error:
                problems.append(path.name+': '+str(error))
        return claims, problems, leftovers

    def _normalise(self, request):
        if not isinstance(request, ClaimRequest):
            raise ValueError('request must be a ClaimRequest')
        _text(request.profile, 'profile')
        _text(request.campaign, 'campaign')
        _count(request.workers, 'workers', 1, MAX_WORKERS)
        outputs, shared, seen = [], [], set()
        for item in request.outputs:
            _count(item.remaining_bytes, 'remaining bytes', 0, MAX_RESERVATION_BYTES)
            path = str(Path(item.path).resolve())
            if path in seen:
                raise ValueError('duplicate output path')
            seen.add(path)
            outputs.append(dict(path=path, remaining_bytes=item.remaining_bytes))
        keys = {}
        for item in request.shared:
            _text(item.key, 'shared key')
            _count(item.bytes, 'shared bytes', 0, MAX_RESERVATION_BYTES)
            row = dict(key=item.key, path=str(Path(item.path).resolve()), bytes=item.bytes)
            if keys.setdefault(item.key, row['bytes']) != row['bytes']:
                raise ValueError('shared key declared with two sizes')
            if any(r['key'] == item.key for r in shared):
                continue
            shared.append(row)
        return outputs, shared

    # -- admission
    def admit(self, request, override=None):
        outputs, shared = self._normalise(request)
        if override is not None and not isinstance(override, OperatorOverride):
            raise ValueError('override must be an OperatorOverride')
        try:
            for row in outputs+shared:
                row['volume'] = self.volume_of(row['path'])
        except (OSError, ValueError) as error:
            return Decision(False, ('cannot identify volume, refusing: '+str(error),))
        try:
            with self._locked():
                return self._admit_locked(request, outputs, shared, override)
        except RegistryError as error:
            return Decision(False, (str(error),))
        except OSError as error:
            return Decision(False, ('registry write failed, no claim granted: '+str(error),))

    def _admit_locked(self, request, outputs, shared, override):
        claims, problems, _ = self._load()
        if problems:
            return Decision(False, ('claim registry is ambiguous; preserve and inspect, nothing was changed: '
                                    +'; '.join(problems),))
        ceiling, floor = self.policy.worker_ceiling, self.policy.min_free_bytes
        bounds = self.policy.override_bounds()
        reasons, applied = [], []
        if override is not None and (override.extra_workers > bounds['extra_workers']
                                     or override.relax_free_bytes > bounds['relax_free_bytes']):
            reasons.append('operator override exceeds its bounds %s; refusing rather than clamping' % bounds)
        for record in claims.values():
            if record['profile'] == request.profile:
                reasons.append('profile already holds claim '+record['claim_id'])
        known = {}
        for record in claims.values():
            for row in record['shared']:
                known[row['key']] = (row['volume'], row['bytes'])
        for row in shared:
            if known.get(row['key'], (row['volume'], row['bytes'])) != (row['volume'], row['bytes']):
                reasons.append('shared key %s conflicts with an existing claim' % row['key'])
        others = sum(record['workers'] for record in claims.values())
        over = others+request.workers-ceiling
        accounting = dict(workers=dict(ceiling=ceiling, others=others, requested=request.workers,
                                       over=max(0, over)), volumes={})
        if over > 0:
            granted = override.extra_workers if override else 0
            if override and granted >= over and granted <= bounds['extra_workers']:
                applied.append(dict(kind='extra_workers', needed=over, requested=granted,
                                    bound=bounds['extra_workers'], operator=override.operator,
                                    reason=override.reason))
            else:
                reasons.append('declared worker capacity exceeded: %d claimed by others + %d requested > ceiling %d'
                               % (others, request.workers, ceiling))
        by_volume = {}
        for row in outputs:
            by_volume.setdefault(row['volume'], dict(path=row['path'], mine=0, shared=[]))['mine'] += row['remaining_bytes']
        for row in shared:
            by_volume.setdefault(row['volume'], dict(path=row['path'], mine=0, shared=[]))['shared'].append(row)
        for volume, mine in sorted(by_volume.items()):
            private = sum(r['remaining_bytes'] for c in claims.values() for r in c['outputs'] if r['volume'] == volume)
            keys = {}
            for c in claims.values():
                keys.update({r['key']: r['bytes'] for r in c['shared'] if r['volume'] == volume})
            before = sum(keys.values())
            keys.update({r['key']: r['bytes'] for r in mine['shared']})  # same key counts once
            shared_total = sum(keys.values())
            needed = private+mine['mine']+shared_total
            added = mine['mine']+shared_total-before
            try:
                free = self.free_bytes(volume, mine['path'])
            except OSError as error:
                reasons.append('cannot measure free space on '+volume+': '+str(error))
                continue
            row = dict(free=free, floor=floor, others_private=private, shared_before=before, shared_after=shared_total,
                       requested_private=mine['mine'], required=needed+floor, ok=True)
            accounting['volumes'][volume] = row
            if added <= 0 or needed+floor <= free:
                continue
            row['ok'] = False
            shortfall = needed+floor-free
            if needed > free:
                reasons.append('insufficient free disk on %s: %d reserved bytes exceed %d free' % (volume, needed, free))
            elif override and override.relax_free_bytes >= shortfall and override.relax_free_bytes <= bounds['relax_free_bytes']:
                row['ok'] = True
                applied.append(dict(kind='relax_free_bytes', volume=volume, needed=shortfall,
                                    requested=override.relax_free_bytes, bound=bounds['relax_free_bytes'],
                                    operator=override.operator, reason=override.reason))
            else:
                reasons.append('insufficient free disk on %s: %d reserved + %d floor > %d free'
                               % (volume, needed, floor, free))
        if reasons:
            return Decision(False, tuple(reasons), accounting=accounting)
        secret = secrets.token_hex(32)
        owner = dict(self.owner or owner_of_pid(os.getpid(), self.host))
        record = dict(format=CLAIM_FORMAT, claim_id=uuid.uuid4().hex, secret_sha256=_digest(secret),
                      profile=request.profile, campaign=request.campaign, workers=request.workers,
                      outputs=[dict(row, initial_bytes=row['remaining_bytes']) for row in outputs],
                      shared=shared, owner=owner, created_utc=stamp(), heartbeat_utc=stamp(),
                      admitted_under=dict(worker_ceiling=ceiling, min_free_bytes=floor),
                      overrides=applied,
                      override_request=None if override is None else dataclasses.asdict(override))
        persist(self.claims_dir/(record['claim_id']+'.json'), record)
        return Decision(True, ('admitted',), Claim(record['claim_id'], secret, record), tuple(applied), accounting)

    @contextlib.contextmanager
    def hold(self, request, override=None, *, release_when=None):
        """Admit and release after the caller proves cleanup, when supplied.

        Worker-owning callers must provide ``release_when`` and return exactly
        True only after their owned tree is confirmed empty. False, unknown or
        a callback failure retains the claim for explicit operator recovery.
        Capacity-only callers without workers may omit the predicate.
        """
        if release_when is not None and not callable(release_when):
            raise ValueError('release_when must be a cleanup confirmation callback')
        decision = self.admit(request, override)
        if not decision.admitted:
            raise ClaimRefused('resource admission refused: '+'; '.join(decision.reasons))
        try:
            yield decision
        finally:
            if release_when is None or release_when() is True:
                self.release(decision.claim)

    # -- renewal, release, reclaim
    def update_remaining(self, claim, remaining):
        """Lower declared remaining bytes ({path: bytes}); raising a reservation needs a new admission."""
        with self._locked():
            record = self._owned(claim)
            rows = {row['path']: row for row in record['outputs']}
            for path, value in remaining.items():
                row = rows.get(str(Path(path).resolve()))
                if row is None:
                    raise ValueError('unknown output path')
                _count(value, 'remaining bytes', 0, row['remaining_bytes'])
                row['remaining_bytes'] = value
            record['heartbeat_utc'] = stamp()  # informational only; never grants or revokes authority
            persist(self.claims_dir/(record['claim_id']+'.json'), record)
            return record

    def _owned(self, claim):
        path = self.claims_dir/(claim.claim_id+'.json')
        if not path.is_file():
            raise ClaimOwnershipError('claim is not active')
        record = _validate_record(read(path), path.name)
        if not secrets.compare_digest(record['secret_sha256'], _digest(claim.secret)):
            raise ClaimOwnershipError('claim secret does not match; a matching PID is not authority')
        return record

    def release(self, claim):
        """Owner release: remove the claim and publish a receipt. Idempotent after success."""
        with self._locked():
            path = self.claims_dir/(claim.claim_id+'.json')
            receipt_path = self.receipts_dir/(claim.claim_id+'.json')
            if not path.exists() and receipt_path.is_file():
                receipt = read(receipt_path)
                if receipt.get('secret_sha256') == _digest(claim.secret):
                    return receipt
                raise ClaimOwnershipError('claim secret does not match the receipt')
            record = self._owned(claim)
            return self._finish(record, 'owner', None)

    def reclaim(self, claim_id, attestation):
        """Operator removal of a claim whose owner is not live. Never signals or stops any process."""
        if not isinstance(attestation, Attestation):
            raise ValueError('reclaim requires an Attestation')
        with self._locked():
            path = self.claims_dir/(claim_id+'.json')
            if not _ID.match(claim_id) or not path.is_file():
                raise ClaimOwnershipError('claim is not active')
            record = _validate_record(read(path), path.name)
            state = self.probe(record['owner'], self.host)
            if state == 'live':
                raise ClaimOwnershipError('owner is live; a live claim cannot be reclaimed')
            if not attestation.confirmed_no_workers:
                raise ClaimOwnershipError('reclaim requires the operator to confirm no residual workers')
            if state in ('unknown', 'reused') and not attestation.accept_unproven_owner:
                raise ClaimOwnershipError('owner state is '+state+'; reclaim requires accept_unproven_owner')
            return self._finish(record, 'operator_reclaim', dict(dataclasses.asdict(attestation), owner_state=state))

    def _finish(self, record, method, attestation):
        receipt_path = self.receipts_dir/(record['claim_id']+'.json')
        if receipt_path.is_file():
            receipt = read(receipt_path)  # a crash after the receipt, before removal: keep the first receipt
        else:
            receipt = dict(format=RECEIPT_FORMAT, claim_id=record['claim_id'], secret_sha256=record['secret_sha256'],
                           profile=record['profile'], campaign=record['campaign'], workers=record['workers'],
                           outputs=record['outputs'], shared=record['shared'], owner=record['owner'],
                           overrides=record['overrides'], created_utc=record['created_utc'],
                           released_utc=stamp(), method=method, attestation=attestation)
            persist(receipt_path, receipt)
        (self.claims_dir/(record['claim_id']+'.json')).unlink()
        return receipt

    def inspect(self):
        """Read-only view (still takes the lock briefly) with live ownership classification."""
        with self._locked():
            claims, problems, leftovers = self._load()
        rows = [dict(claim_id=c['claim_id'], profile=c['profile'], campaign=c['campaign'], workers=c['workers'],
                     owner_state=self.probe(c['owner'], self.host), outputs=c['outputs'], shared=c['shared'],
                     overrides=c['overrides'], created_utc=c['created_utc']) for c in claims.values()]
        return dict(claims=sorted(rows, key=lambda r: r['claim_id']), problems=problems, leftovers=leftovers,
                    workers_claimed=sum(r['workers'] for r in rows))
