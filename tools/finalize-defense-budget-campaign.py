#!/usr/bin/env python3
"""Bounded local watcher, provenance audit and offline campaign completion report.

All writes belong to a fresh output directory outside the raw evidence run.
The native executable is hashed but is never invoked by this program.
"""
from __future__ import annotations

import argparse
from collections import Counter
import hashlib
import importlib
import json
import math
import os
from pathlib import Path
import shutil
import subprocess
import sys
import time

ORPHAN_REASON = 'consumed registration has no durable result; no retry'
STATUSES = ('ok', 'unqualified', 'failed', 'unknown')


def _sha(raw):
    return hashlib.sha256(raw).hexdigest()


def _file_sha(path):
    digest = hashlib.sha256()
    with Path(path).open('rb') as stream:
        for block in iter(lambda: stream.read(1024 * 1024), b''):
            digest.update(block)
    return digest.hexdigest()


def _finite(value):
    if isinstance(value, float) and not math.isfinite(value):
        raise ValueError('nonfinite JSON value in evidence')
    if isinstance(value, dict):
        for item in value.values():
            _finite(item)
    elif isinstance(value, list):
        for item in value:
            _finite(item)


def _json(raw):
    value = json.loads(raw)
    _finite(value)
    return value


def _read(path):
    return _json(Path(path).read_bytes())


def _mutable_file_mtime(path):
    """Query attributes without opening the runner's replacement destination.

    CPython's Windows MoveFileExW replacement rejects even delete-sharing
    destination handles. Monitoring must never retain a progress-file handle.
    """
    if os.name != 'nt':
        return Path(path).stat().st_mtime
    import ctypes
    from ctypes import wintypes
    class Attributes(ctypes.Structure):
        _fields_ = [('attributes', wintypes.DWORD), ('created', wintypes.FILETIME),
                    ('accessed', wintypes.FILETIME), ('modified', wintypes.FILETIME),
                    ('size_high', wintypes.DWORD), ('size_low', wintypes.DWORD)]
    kernel = ctypes.WinDLL('kernel32', use_last_error=True)
    query = kernel.GetFileAttributesExW
    query.argtypes = (wintypes.LPCWSTR, wintypes.INT, wintypes.LPVOID)
    query.restype = wintypes.BOOL
    data = Attributes()
    if not query(str(Path(path)), 0, ctypes.byref(data)):
        raise ctypes.WinError(ctypes.get_last_error())
    ticks = (data.modified.dwHighDateTime << 32) | data.modified.dwLowDateTime
    return ticks / 10000000 - 11644473600


def _progress_snapshot(path, *, stale_after_seconds, completed=None):
    progress = dict(completed=completed, active_workers=None,
        completed_source='observed complete lines in append-only worker result logs',
        runner_progress_contents_read=False)
    try:
        modified = _mutable_file_mtime(path)
        age = max(0.0, time.time() - modified)
        return progress, dict(snapshot_age_seconds=age,
            snapshot_updated_utc=time.strftime('%Y-%m-%dT%H:%M:%SZ', time.gmtime(modified)),
            stale=age > stale_after_seconds, stale_after_seconds=stale_after_seconds,
            active_workers_live_verified=False)
    except (OSError, ValueError):
        return progress, dict(snapshot_age_seconds=None, snapshot_updated_utc=None,
            stale=True, stale_after_seconds=stale_after_seconds, active_workers_live_verified=False)


class _ResultTailCounter:
    """Count only appended bytes; never open the runner's progress.json."""
    def __init__(self):
        self.files = {}

    def observe(self, run):
        for path in sorted(Path(run).glob('worker-*/results*.jsonl')):
            offset, lines = self.files.get(path, (0, 0))
            size = path.stat().st_size
            if size < offset:
                raise ValueError(f'append-only result log shrank: {path}')
            if size == offset:
                continue
            with path.open('rb') as stream:
                stream.seek(offset)
                # Use a finite size snapshot, so a busy writer cannot keep a
                # monitoring read alive by appending faster than it is read.
                remaining = size - offset
                while remaining:
                    block = stream.read(min(1024 * 1024, remaining))
                    if not block:
                        raise ValueError(f'append-only result log changed during read: {path}')
                    lines += block.count(b'\n')
                    remaining -= len(block)
            self.files[path] = (size, lines)
        return sum(lines for _, lines in self.files.values())


def _encode(value):
    return (json.dumps(value, sort_keys=True, separators=(',', ':'), allow_nan=False) + '\n').encode()


def _atomic(path, raw):
    temporary = path.with_name(path.name + '.tmp')
    for attempt in range(6):
        try:
            temporary.write_bytes(raw)
            os.replace(temporary, path)
            return
        except OSError as error:
            if getattr(error, 'winerror', None) not in (5, 32, 33) or attempt == 5:
                raise
            time.sleep(.02)


def _contained(directory, name):
    path = (directory / name).resolve()
    if Path(name).is_absolute() or not path.is_relative_to(directory):
        raise ValueError('source manifest path escapes the execution bundle')
    return path


def frozen_identity(run, execution_source, plan_path=None):
    """Verify and capture identities before waiting, and again before analysis."""
    run, source = Path(run).resolve(), Path(execution_source).resolve()
    receipt = _read(run / 'receipt.json')
    plan_path = Path(plan_path).resolve() if plan_path else run / 'plan.json'
    plan_hash = _file_sha(plan_path)
    if plan_hash != receipt.get('plan_sha256') or _file_sha(run / 'plan.json') != plan_hash:
        raise ValueError('frozen plan hash differs from campaign receipt')
    plan = _read(plan_path)
    if plan.get('schema_version') != 1 or plan.get('energy_per_metal') != 60 or receipt.get('energy_per_metal') != 60:
        raise ValueError('campaign requires schema1 and energy_per_metal=60')
    manifest_path = source / 'source.sha256.json'
    manifest = _read(manifest_path)
    if not isinstance(manifest, dict) or not manifest:
        raise ValueError('frozen execution source manifest is missing or empty')
    source_hashes = {}
    for name, expected in manifest.items():
        actual = _file_sha(_contained(source, name))
        if actual != expected:
            raise ValueError(f'frozen source changed: {name}')
        source_hashes[name] = actual
    for name, expected in receipt.get('source_sha256', {}).items():
        if source_hashes.get(name) != expected:
            raise ValueError(f'campaign receipt source mismatch: {name}')
    if not {'defense_budget_campaign.py', 'defense_campaign_plan.py'} <= set(receipt.get('source_sha256', {})):
        raise ValueError('receipt lacks frozen job mapping/request source identity')
    command = receipt.get('command', [])
    if not command or _file_sha(command[0]) != receipt.get('executable_sha256'):
        raise ValueError('frozen executable differs from campaign receipt')
    command_hashes = {}
    for path, expected in receipt.get('command_file_sha256', {}).items():
        if _file_sha(path) != expected:
            raise ValueError(f'frozen command file changed: {path}')
        command_hashes[path] = expected
    if not command_hashes:
        raise ValueError('receipt lacks command file hashes')
    inputs = {}
    for name, expected in plan.get('input_sha256', {}).items():
        path = Path(name)
        path = path if path.is_absolute() else plan_path.parent / path
        actual = _file_sha(path)
        if actual != expected:
            raise ValueError(f'frozen source/map/catalog input changed: {path}')
        inputs[str(path.resolve())] = actual
    return dict(plan_path=str(plan_path), plan_sha256=plan_hash,
        receipt_sha256=_file_sha(run / 'receipt.json'), executable_sha256=receipt['executable_sha256'],
        execution_source=str(source), source_manifest_sha256=_file_sha(manifest_path),
        source_sha256=source_hashes, command_file_sha256=command_hashes, input_sha256=inputs)


def _frozen_bindings(source):
    """Load only the hash-verified bundle, isolating any live checkout imports."""
    names = {p.stem for p in source.glob('*.py') if p.stem.isidentifier()}
    previous = {name: sys.modules.pop(name) for name in names if name in sys.modules}
    old_path = list(sys.path)
    previous_bytecode = sys.dont_write_bytecode
    sys.dont_write_bytecode = True
    sys.path.insert(0, str(source))
    try:
        runner = importlib.import_module('defense_budget_campaign')
        preparation = importlib.import_module('defense_campaign_plan')
        for name in names:
            module = sys.modules.get(name)
            if module is not None and Path(module.__file__).resolve().parent != source:
                raise ValueError(f'job reconstruction imported live source: {name}')
        return preparation.request_for_job, runner.line_bytes, runner._job
    finally:
        sys.dont_write_bytecode = previous_bytecode
        sys.path[:] = old_path
        for name in names:
            sys.modules.pop(name, None)
        sys.modules.update(previous)


def _fnv(raw):
    value = 14695981039346656037
    for byte in raw:
        value = ((value ^ byte) * 1099511628211) & 0xffffffffffffffff
    return f'fnv1a64:{value:016x}'


def _rows(path, *, tolerate_torn=False):
    raw = path.read_bytes()
    rows, torn = [], False
    lines = raw.splitlines(keepends=True)
    for index, line in enumerate(lines):
        try:
            rows.append(_json(line))
        except ValueError:
            if tolerate_torn and index == len(lines) - 1 and not line.endswith(b'\n'):
                torn = True
            else:
                raise ValueError(f'corrupt complete evidence row in {path}') from None
    return rows, _sha(raw), torn


def audit_campaign(run, *, execution_source, plan_path=None, expected_identity=None):
    """Independently bind every finite registration, native claim and result."""
    run, source = Path(run).resolve(), Path(execution_source).resolve()
    identity = frozen_identity(run, source, plan_path)
    if expected_identity is not None and identity != expected_identity:
        raise ValueError('frozen campaign identity changed while waiting')
    receipt, summary = _read(run / 'receipt.json'), _read(run / 'summary.json')
    plan = _read(identity['plan_path'])
    count, workers = receipt.get('design_count'), receipt.get('workers')
    contexts, designs = plan['contexts'], plan['designs']
    if type(count) is not int or count != len(designs) or type(workers) is not int or not 1 <= workers <= 32 or not contexts:
        raise ValueError('full campaign requires every design and a finite worker allocation')
    order = plan.get('execution_context_order', list(range(len(contexts))))
    if any(type(i) is not int for i in order) or sorted(order) != list(range(len(contexts))):
        raise ValueError('execution context order is not a permutation')
    total = (count + 1) * len(contexts)
    if (receipt.get('planned_calls') != total or plan.get('planned_trials') != total
            or summary.get('complete') is not True or summary.get('native_calls') != total
            or summary.get('planned_calls') != total):
        raise ValueError('campaign is not complete at its exact registered call budget')
    request_for_job, line_bytes, job_mapping = _frozen_bindings(source)
    seen, distinct, cohort_contexts = set(), set(), [set() for _ in range(count + 1)]
    statuses, outcomes, seeds = Counter(), Counter(), Counter()
    evidence = {'receipt.json': _file_sha(run / 'receipt.json'),
                'plan.json': _file_sha(run / 'plan.json'), 'summary.json': _file_sha(run / 'summary.json')}
    claims_digest = hashlib.sha256()
    claims, abandoned, orphaned, torn_files = 0, 0, 0, []
    expected_directories = {f'worker-{worker:02}' for worker in range(workers)}
    if {p.name for p in run.glob('worker-*') if p.is_dir()} != expected_directories:
        raise ValueError('worker directories disagree with receipt allocation')
    for worker in range(workers):
        directory = run / f'worker-{worker:02}'
        allocated = len(range(worker, total, workers))
        contract_path = directory / 'ledger.contract.json'
        if allocated > 100000 or _read(contract_path) != dict(schema_version=1, max_calls=allocated):
            raise ValueError('finite worker ledger contract differs from job allocation')
        evidence[str(contract_path.relative_to(run))] = _file_sha(contract_path)
        ledger = directory / 'ledger.jsonl'
        registrations, digest, _ = _rows(ledger)
        evidence[str(ledger.relative_to(run))] = digest
        if len(registrations) != allocated:
            raise ValueError('worker registration count differs from finite contract')
        local, local_torn = {}, []
        for path in sorted(directory.glob('results*.jsonl')):
            rows, digest, torn = _rows(path, tolerate_torn=True)
            evidence[str(path.relative_to(run))] = digest
            if torn:
                local_torn.append(str(path.relative_to(run)))
            for record in rows:
                job = record.get('job_id')
                if type(job) is not int or job in local or job in seen:
                    raise ValueError('duplicate or invalid result job identity; retries are forbidden')
                local[job] = record
        local_orphans = 0
        registered_calls = set()
        for position, registration in enumerate(registrations):
            call, job = position + 1, worker + position * workers
            if (type(registration.get('call')) is not int or type(registration.get('job_id')) is not int
                    or registration.get('call') != call or registration.get('job_id') != job
                    or registration.get('recorded_before_execution') is not True):
                raise ValueError('ledger sequence/job allocation or preregistration flag differs')
            if job in seen or job not in local:
                raise ValueError('duplicate registration or missing durable result')
            registered_calls.add(call)
            design, context = job_mapping(plan, job)
            if design is not None and (type(design) is not int or not 0 <= design < count):
                raise ValueError('frozen mapper returned an invalid design')
            if type(context) is not int or not 0 <= context < len(contexts):
                raise ValueError('frozen mapper returned an invalid context')
            request = request_for_job(plan, design, context)
            payload = line_bytes(request)
            expected_hash = _sha(payload)
            if (registration.get('input_sha256') != expected_hash
                    or registration.get('input_fnv1a64') != _fnv(payload)
                    or registration.get('case_id') != request['case_id']
                    or registration.get('max_ticks') != request['max_ticks']):
                raise ValueError(f'reconstructed Config SHA/FNV/identity mismatch at job{job}')
            record = local[job]
            expected = dict(job_id=job, worker=worker, call=call, design_index=design,
                context_index=context, role='control' if design is None else 'defense',
                input_sha256=expected_hash, recorded_before_execution=True)
            if (any(record.get(k) != v for k, v in expected.items()) or record.get('status') not in STATUSES
                    or any(type(record.get(k)) is not int for k in ('job_id','worker','call','context_index'))
                    or (record.get('design_index') is not None and type(record['design_index']) is not int)):
                raise ValueError('result-registration binding differs')
            is_orphan = record.get('orphaned') is True
            if is_orphan:
                if record['status'] != 'unknown' or record.get('outcome') != 'unknown' or record.get('reason') != ORPHAN_REASON:
                    raise ValueError('unrecognized abandoned registration')
                local_orphans += 1
            claim_path = directory / f'ledger.execution-{call}.json'
            if claim_path.exists():
                raw_claim = claim_path.read_bytes()
                if _json(raw_claim) != registration:
                    raise ValueError('atomic native claim differs from preregistration')
                claims_digest.update(str(claim_path.relative_to(run)).encode() + b'\0' + raw_claim)
                claims += 1
            elif is_orphan:
                abandoned += 1
            else:
                raise ValueError('native atomic claim is missing for a non-abandoned attempt')
            if record['status'] in ('ok', 'unqualified'):
                result = record.get('result', {})
                if ((result.get('case_id'), result.get('seed'), result.get('ticks')) !=
                        (request['case_id'], request['seed'], request['max_ticks'])):
                    raise ValueError('native result identity/seed/horizon differs from reconstructed request')
                if (record['status'] == 'ok') != (result.get('fitness_qualified') is True):
                    raise ValueError('native result qualification disagrees with durable status')
            seen.add(job); distinct.add(expected_hash)
            block = 0 if design is None else design + 1
            if context in cohort_contexts[block]:
                raise ValueError('design/control has duplicate context coverage')
            cohort_contexts[block].add(context)
            statuses[record['status']] += 1
            seeds[str(request['seed'])] += 1
            if design is not None:
                outcome = record.get('outcome')
                if outcome not in ('resisted', 'broken', 'unknown', 'unchallenged'):
                    raise ValueError('defense result lacks a declared conservative outcome')
                outcomes[outcome] += 1
        if set(local) != {r['job_id'] for r in registrations}:
            raise ValueError('durable result has no local registration')
        for path in directory.glob('ledger.execution-*.json'):
            try:
                call = int(path.name[len('ledger.execution-'):-len('.json')])
            except ValueError:
                raise ValueError('unrecognized atomic claim filename') from None
            if call not in registered_calls:
                raise ValueError('atomic claim exists outside the finite ledger allocation')
        if local_torn and not local_orphans:
            raise ValueError('torn result tail is not explained by a durable known abandoned slot')
        torn_files.extend(local_torn)
        orphaned += local_orphans
    if seen != set(range(total)) or any(len(c) != len(contexts) for c in cohort_contexts):
        raise ValueError('full planned job/context coverage is incomplete')
    actual_statuses = {s: statuses[s] for s in STATUSES}
    if summary.get('status_counts') != actual_statuses or summary.get('completed_designs') != count:
        raise ValueError('published summary disagrees with independently audited result counts')
    exemplars = {}
    for label, unit, amount in [('max_llt','armllt',23),('ten_mlt','armbeamer',10),
                               ('five_hlt','armhlt',5),('two_mrpc','armguard',2)]:
        exemplars[label] = [dict(id=d['id'], cost=d.get('cost'), strict=not d.get('out_of_core', False))
            for d in designs if d.get('counts', {}).get(unit) == amount
            and sum(d.get('counts', {}).values()) == amount]
    return dict(schema_version=1, verified=True, full_campaign_complete=True, identity=identity,
        registered_attempts=total, durable_results=len(seen), distinct_request_count=len(distinct),
        claims_checked=claims, claims_digest_sha256=claims_digest.hexdigest(),
        known_abandoned_without_claim=abandoned, orphaned_attempts=orphaned,
        preserved_torn_result_tails=torn_files, no_job_retries_or_duplicate_ids=True,
        workers=workers, controls=len(cohort_contexts[0]), design_count=count,
        trials_per_design=[len(c) for c in cohort_contexts[1:]],
        all_designs_have_expected_trials=all(len(c) == len(contexts) for c in cohort_contexts[1:]),
        cohorts=dict(strict=sum(not d.get('out_of_core', False) for d in designs),
                     expanded=sum(bool(d.get('out_of_core')) for d in designs)),
        status_counts=actual_statuses, outcome_counts=dict(outcomes), seed_attempts=dict(seeds),
        energy_per_metal=60, resource_value_formula='metal + energy / 60',
        strict_caps=plan.get('strict_caps'), expanded_caps=plan.get('expanded_caps'),
        exemplars=exemplars, limitations=plan.get('limitations', []),
        evidence_sha256=evidence, summary_sha256=evidence['summary.json'])


def _report(state, run, source, progress=None, verification=None, reason=None, progress_metadata=None):
    if state == 'complete':
        v = verification
        lines = ['Campaign complete; provenance audit and offline analysis finished.', '',
            f"{v['registered_attempts']:,} registered attempts; {v['distinct_request_count']:,} distinct reconstructed requests.",
            f"{v['design_count']} designs each have {v['trials_per_design'][0]} actual trials; {v['controls']} shared controls.",
            f"Cohorts: {v['cohorts']['strict']} strict, {v['cohorts']['expanded']} expanded.",
            f"Native atomic claims checked: {v['claims_checked']:,}; known abandoned slots without claims: {v['known_abandoned_without_claim']}.",
            'Resource value is metal + energy / 60. Raw metal, energy and build work remain separate in the analysis.', '',
            f"Status counts: {json.dumps(v['status_counts'], sort_keys=True)}",
            f"Outcome counts: {json.dumps(v['outcome_counts'], sort_keys=True)}", '',
            '[Verification](verification.json) · [Offline analysis](analysis/analysis.json) · [Response curves](analysis/curves.csv)', '',
            'Exemplars: 23 LLT, 10 MLT, 5 HLT and 2 MRPC are identified in verification.json and offline analysis.', '',
            'Limits: unknowns remain unknown; repeated requests are disclosed separately from attempted trials. '
            'Seeds have interleaved budgets, rather than both seeds at each budget. Geometry varies between declared curves. '
            'Finite scenario results do not establish a universal champion or BAR/Recoil parity.']
    else:
        metadata = progress_metadata or {}
        heading = ('Progress stale / campaign not complete.' if metadata.get('stale') else
                   'Monitoring / campaign not complete.')
        lines = [heading if state in ('waiting', 'auditing', 'analyzing') else 'Needs attention / not complete.', '',
            f'State: {state}.', f'Reason: {reason or "Waiting for the complete registered campaign summary."}', '',
            f'Raw run: `{run}`', f'Frozen execution source: `{source}`',
            f'Live progress: `{run / "progress.json"}`', '',
            f'Observed result rows: {json.dumps(progress or {}, sort_keys=True)}',
            f'Runner progress-file timestamp/staleness: {json.dumps(metadata, sort_keys=True)}',
            'Runner progress contents are not opened. Current worker process liveness is not verified; active_workers is unknown.', '',
            'Completion is published only after exact call-budget coverage, provenance audit and successful offline analysis.']
    return ('\n'.join(lines) + '\n').encode()


def _freeze_analysis(script, destination):
    destination.mkdir()
    paths = [script]
    helper = script.with_name('defense_budget_analysis.py')
    if helper.is_file():
        paths.append(helper)
    hashes = {}
    for path in paths:
        target = destination / path.name
        shutil.copyfile(path, target)
        hashes[path.name] = _file_sha(target)
    _atomic(destination / 'source.sha256.json', _encode(hashes))
    return destination / script.name, hashes


def finalize(run, output, *, execution_source, analysis_script, plan_path=None,
             once=False, timeout_seconds=43200, poll_seconds=10, analysis_timeout=3600):
    run, output, source = Path(run).resolve(), Path(output).resolve(), Path(execution_source).resolve()
    if output == run or output.is_relative_to(run):
        raise ValueError('finalizer output must be outside the frozen raw run')
    if not all(isinstance(v, (float,int)) and not isinstance(v,bool) and math.isfinite(v) and v > 0
               for v in (timeout_seconds, poll_seconds, analysis_timeout)) or poll_seconds > 60:
        raise ValueError('positive finite timeouts and poll interval <=60seconds required')
    output.mkdir(parents=True, exist_ok=False)
    started = time.monotonic()
    result_counter = _ResultTailCounter()

    def publish(state, *, complete=False, reason=None, verification=None):
        progress_path = run / 'progress.json'
        completed = result_counter.observe(run)
        progress, progress_metadata = _progress_snapshot(progress_path,
            stale_after_seconds=max(60.0, poll_seconds * 6), completed=completed)
        status = dict(schema_version=1,state=state,complete=complete,reason=reason,
            run=str(run),execution_source=str(source),elapsed_seconds=time.monotonic()-started,
            timeout_seconds=timeout_seconds,progress=progress,progress_metadata=progress_metadata,
            watcher_pid=os.getpid(),runner_liveness='unverified',
            updated_utc=time.strftime('%Y-%m-%dT%H:%M:%SZ',time.gmtime()))
        _atomic(output / 'status.json', _encode(status))
        _atomic(output / 'completion-report.md', _report(state,run,source,progress,verification,reason,progress_metadata))
        return status

    publish('waiting')
    try:
        identity = frozen_identity(run, source, plan_path)
        _atomic(output / 'frozen-identity.json', _encode(identity))
        while True:
            summary_path = run / 'summary.json'
            summary = _read(summary_path) if summary_path.exists() else {}
            receipt = _read(run / 'receipt.json')
            if (summary.get('complete') is True and
                    summary.get('native_calls') == summary.get('planned_calls') == receipt.get('planned_calls')):
                break
            elapsed = time.monotonic() - started
            if once or elapsed >= timeout_seconds:
                return publish('needs_attention', reason='Campaign is not complete; one-shot check ended.' if once
                    else 'Bounded local wait timed out; campaign completion has not been established.')
            publish('waiting')
            time.sleep(min(poll_seconds, max(.001, timeout_seconds-elapsed)))
        publish('auditing')
        verification = audit_campaign(run, execution_source=source, plan_path=plan_path,
                                      expected_identity=identity)
        _atomic(output / 'verification.json', _encode(verification))
        if frozen_identity(run, source, plan_path) != identity:
            raise ValueError('frozen identity changed after audit')
        frozen_script, analysis_hashes = _freeze_analysis(Path(analysis_script).resolve(), output/'analysis-source')
        publish('analyzing')
        command = [sys.executable, '-B', str(frozen_script), str(run), '--output', str(output/'analysis'),
                   '--plan', identity['plan_path'], '--plot']
        with (output/'analysis.stdout.txt').open('wb') as stdout, (output/'analysis.stderr.txt').open('wb') as stderr:
            result = subprocess.run(command, stdout=stdout, stderr=stderr, timeout=analysis_timeout, check=False)
        if result.returncode != 0:
            raise ValueError(f'offline analysis exited{result.returncode}; inspect analysis.stderr.txt')
        analysis = _read(output / 'analysis/analysis.json')
        if analysis.get('complete') is not True or analysis.get('full_campaign_complete') is not True:
            raise ValueError('offline analysis did not confirm complete full-campaign coverage')
        analysis_expected = dict(attempted_calls=verification['registered_attempts'],
            planned_calls=verification['registered_attempts'],
            distinct_request_count=verification['distinct_request_count'],
            selected_design_count=verification['design_count'], plan_sha256=identity['plan_sha256'],
            native_executable_sha256=identity['executable_sha256'], receipt_sha256=identity['receipt_sha256'])
        if any(analysis.get(k) != v for k, v in analysis_expected.items()):
            raise ValueError('offline analysis counts/source identities disagree with audited evidence')
        analyzed_statuses = {s: analysis.get('status_counts', {}).get(s, 0) for s in STATUSES}
        expected_results = {name: digest for name, digest in verification['evidence_sha256'].items()
                            if Path(name).name.startswith('results')}
        if analyzed_statuses != verification['status_counts'] or analysis.get('result_file_sha256') != expected_results:
            raise ValueError('offline analysis status/result-file evidence differs from audit')
        if frozen_identity(run, source, plan_path) != identity:
            raise ValueError('frozen identity changed during offline analysis')
        for relative, expected in verification['evidence_sha256'].items():
            if _file_sha(run/relative) != expected:
                raise ValueError(f'raw evidence changed during analysis: {relative}')
        verification.update(analysis_source_sha256=analysis_hashes,
            analysis_sha256=_file_sha(output/'analysis/analysis.json'),
            finalized_utc=time.strftime('%Y-%m-%dT%H:%M:%SZ',time.gmtime()))
        _atomic(output/'verification.json',_encode(verification))
        return publish('complete', complete=True, verification=verification)
    except Exception as exc:
        _atomic(output/'verification-failure.json',_encode(dict(verified=False,error=str(exc),
            error_type=type(exc).__name__)))
        return publish('needs_attention', reason=f'{type(exc).__name__}: {exc}')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('run', type=Path)
    parser.add_argument('--output', type=Path, required=True, help='Fresh finalizer directory outside raw run')
    parser.add_argument('--execution-source', type=Path, required=True)
    parser.add_argument('--analysis-script', type=Path, required=True)
    parser.add_argument('--plan', type=Path)
    parser.add_argument('--once', action='store_true', help='One completion check; never wait or execute native code')
    parser.add_argument('--timeout-hours', type=float, default=12)
    parser.add_argument('--poll-seconds', type=float, default=10)
    parser.add_argument('--analysis-timeout-seconds', type=float, default=3600)
    args = parser.parse_args()
    result = finalize(args.run,args.output,execution_source=args.execution_source,
        analysis_script=args.analysis_script,plan_path=args.plan,once=args.once,
        timeout_seconds=args.timeout_hours*3600,poll_seconds=args.poll_seconds,
        analysis_timeout=args.analysis_timeout_seconds)
    print(json.dumps(result,sort_keys=True),flush=True)
    return 0 if result['complete'] else 2


if __name__ == '__main__':
    raise SystemExit(main())
