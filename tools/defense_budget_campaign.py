"""Bounded persistent-worker defense campaign with durable per-trial receipts."""
from __future__ import annotations

from concurrent.futures import ThreadPoolExecutor
import hashlib
import json
import math
import os
from pathlib import Path
import queue
import subprocess
import threading
import time

from defense_templates import ROOT, fnv1a64, score_result, sha256, write_json
from defense_template_ladders import classify_trial, mission_passed


def line_bytes(value):
    return (json.dumps(value, sort_keys=True, separators=(',', ':'), allow_nan=False)+'\n').encode('utf-8')


def replace_json(path, value):
    path = Path(path)
    temporary = path.with_suffix(path.suffix+'.tmp')
    payload = line_bytes(value)
    for attempt in range(8):
        try:
            temporary.write_bytes(payload)
            os.replace(temporary, path)
            return
        except PermissionError as exc:
            # Retry only this idempotent metadata write, never a native trial.
            # Windows readers/scanners can temporarily deny destination rename.
            if getattr(exc, 'winerror', None) not in (5, 32, 33) or attempt == 7:
                raise
            time.sleep(.025 * (attempt + 1))


def read_records(directory):
    """Keep torn final lines as evidence; a new resume uses a new segment."""
    records = {}
    for path in sorted(Path(directory).glob('results*.jsonl')):
        lines = path.read_bytes().splitlines(keepends=True)
        for index, raw in enumerate(lines):
            try:
                record = json.loads(raw)
            except ValueError:
                if index == len(lines)-1 and not raw.endswith(b'\n'):
                    continue
                raise ValueError(f'corrupt completed result line in {path}') from None
            if record['job_id'] in records:
                raise ValueError('duplicate native result job identity')
            records[record['job_id']] = record
    return records


class CampaignLock:
    """OS-owned advisory lock; process death releases ownership automatically."""
    def __init__(self, directory):
        self.path = Path(directory)/'.campaign.lock'
        self.file = None

    def __enter__(self):
        self.file = self.path.open('a+b')
        if self.file.seek(0, 2) == 0:
            self.file.write(b'\0'); self.file.flush()
        self.file.seek(0)
        try:
            if os.name == 'nt':
                import msvcrt
                msvcrt.locking(self.file.fileno(), msvcrt.LK_NBLCK, 1)
            else:
                import fcntl
                fcntl.flock(self.file.fileno(), fcntl.LOCK_EX | fcntl.LOCK_NB)
        except OSError as exc:
            self.file.close(); self.file = None
            raise ValueError('campaign already has a live owner') from exc
        return self

    def __exit__(self, *ignored):
        if self.file is not None:
            self.file.seek(0)
            try:
                if os.name == 'nt':
                    import msvcrt
                    msvcrt.locking(self.file.fileno(), msvcrt.LK_UNLCK, 1)
                else:
                    import fcntl
                    fcntl.flock(self.file.fileno(), fcntl.LOCK_UN)
            finally:
                self.file.close(); self.file = None


def _source_hashes():
    # Resolve beside the executing module, allowing a frozen source bundle to
    # resume independently of later edits to the shared checkout.
    directory = Path(__file__).resolve().parent
    names = ['defense_budget_campaign.py', 'defense_template_ladders.py', 'defense_templates.py',
             'defense_campaign_plan.py', 'defense_budget_designs.py', 'defense_template_transfer.py',
             'defense_template_sources.py', 'defense_source_physics.py', 'movement_terrain.py']
    return {name: sha256(directory/name) for name in names if (directory/name).is_file()}


class StreamNative:
    def __init__(self, command, ledger, timeout, cancellation=None):
        self.command, self.ledger, self.timeout = command, ledger, timeout
        self.cancellation = cancellation
        # Importing a worker or scanning its ledger under CPU load is separate
        # from the deadline for one already-ready native trial.
        self.startup_timeout = max(10.0, float(timeout))
        self.process = self.stderr = None
        self.messages = self.reader = None

    def start(self):
        if self.cancellation is not None and self.cancellation.is_set():
            raise ValueError('campaign cancelled before worker startup')
        try:
            self.stderr = self.ledger.with_suffix('.stderr.txt').open('ab')
            self.process = subprocess.Popen(self.command+['--stream', '--ledger', str(self.ledger.resolve())],
                                            stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=self.stderr)
            if self.cancellation is not None and self.cancellation.is_set():
                raise ValueError('campaign cancelled during worker startup')
            self.messages = queue.Queue()
            process, messages = self.process, self.messages
            stdout = process.stdout

            def read():
                try:
                    while True:
                        line = stdout.readline()
                        messages.put(line)
                        if not line:
                            return
                except (OSError, ValueError):
                    messages.put(b'')
                finally:
                    try:
                        stdout.close()
                    except (OSError, ValueError):
                        pass

            self.reader = threading.Thread(target=read, daemon=True)
            self.reader.start()
            ready = self.response(self.startup_timeout)
            if self.cancellation is not None and self.cancellation.is_set():
                raise ValueError('campaign cancelled during worker startup')
            if not ready.get('ready') or not ready.get('ok'):
                raise ValueError('native stream did not confirm readiness')
            return ready
        except BaseException:
            self.close()
            raise

    def response(self, timeout=None):
        raw = self.messages.get(timeout=self.timeout if timeout is None else timeout)
        if not raw:
            raise ValueError('native stream ended without a response')
        result = json.loads(raw)
        if not isinstance(result, dict):
            raise ValueError('native stream response must be an object')
        return result

    @staticmethod
    def _kill(process):
        if process is not None:
            try:
                process.kill()
            except OSError:
                pass

    def terminate(self):
        # A captured Popen handle can only terminate this owned child, never a
        # different worker or an unrelated native campaign.
        self._kill(self.process)

    def execute(self, payload):
        if self.process is None:
            self.start()
        process = self.process
        expired = threading.Event()
        def expire():
            expired.set()
            self._kill(process)
        timer = threading.Timer(self.timeout, expire)
        timer.daemon = True
        deadline = time.monotonic()+self.timeout
        timer.start()
        try:
            process.stdin.write(payload)
            process.stdin.flush()
            remaining = deadline-time.monotonic()
            if remaining <= 0 or expired.is_set():
                raise TimeoutError('native send/response timeout')
            response = self.response(remaining)
            if expired.is_set():
                raise TimeoutError('native send/response timeout')
            return response
        finally:
            timer.cancel()

    def close(self):
        # Detach ownership first so repeated cleanup is harmless. Reap the child
        # before closing stderr: Windows retains the inherited file handle until
        # process exit, and one failed pipe close must not skip other resources.
        process, self.process = self.process, None
        stderr, self.stderr = self.stderr, None
        reader, self.reader = self.reader, None
        try:
            if process is not None:
                self._kill(process)
                process.wait(timeout=10)
        finally:
            try:
                if (reader is not None and reader is not threading.current_thread()
                        and reader.ident is not None):
                    reader.join(timeout=10)
                if process is not None:
                    for pipe in (process.stdin, process.stdout):
                        if pipe is not None:
                            try:
                                pipe.close()
                            except (OSError, ValueError):
                                pass
            finally:
                if stderr is not None:
                    stderr.close()


def _job(plan, job_id):
    size = len(plan['contexts'])
    design, context = divmod(job_id, size)
    order = plan.get('execution_context_order')
    if order is not None:
        context = order[(context + design*37) % size]
    return (None if design == 0 else design-1), context


def _summarize(plan, records, receipt):
    summaries = []
    for index, design in enumerate(plan['designs'][:receipt['design_count']]):
        selected = [r for r in records.values() if r.get('design_index') == index]
        states = {s: sum(r.get('outcome') == s for r in selected)
                  for s in ('resisted', 'broken', 'unknown', 'unchallenged')}
        fitness = [r['fitness']['score'] for r in selected if 'fitness' in r]
        points = [dict(context_index=r['context_index'], outcome=r.get('outcome'),
                       status=r['status'], worker=r['worker'], call=r['call'],
                       score=r.get('fitness', {}).get('score')) for r in selected]
        summaries.append(dict(id=design['id'], design_index=index, counts=design.get('counts'),
                              cost=design.get('cost'), match_group=design.get('match_group'),
                              out_of_core=design.get('out_of_core'), attempted_trials=len(selected),
                              expected_trials=len(plan['contexts']), outcome_counts=states,
                              qualified_fitness_trials=len(fitness),
                              mean_fitness=sum(fitness)/len(fitness) if fitness else None, points=points))
    return dict(schema_version=1, native_calls=len(records), planned_calls=receipt['planned_calls'],
                complete=len(records) == receipt['planned_calls'],
                energy_to_metal=1/60, energy_per_metal=60,
                completed_designs=sum(d['attempted_trials'] == len(plan['contexts']) for d in summaries),
                orphaned_attempts=sum(r.get('orphaned', False) for r in records.values()),
                status_counts={s: sum(r['status'] == s for r in records.values())
                               for s in ('ok', 'unqualified', 'failed', 'unknown')}, designs=summaries,
                limit='Finite declared scenarios; unknowns are not defense successes. No universal policy promotion.')


def run_campaign(plan_path, executable, output, *, workers=16, max_calls=None, resume=False,
                 design_limit=None, timeout=180, request_builder=None):
    if isinstance(workers, bool) or not isinstance(workers, int) or not 1 <= workers <= 32:
        raise ValueError('workers must be an integer in [1,32]')
    if not isinstance(timeout, (float, int)) or not math.isfinite(timeout) or timeout <= 0:
        raise ValueError('finite positive native timeout required')
    plan_path, output = Path(plan_path).resolve(), Path(output).resolve()
    plan_bytes = plan_path.read_bytes()
    plan = json.loads(plan_bytes)
    if plan.get('schema_version') != 1 or plan.get('energy_per_metal') != 60:
        raise ValueError('campaign schema 1 and energy_per_metal=60 required')
    count = len(plan['designs']) if design_limit is None else design_limit
    if isinstance(count, bool) or not isinstance(count, int) or not 1 <= count <= len(plan['designs']):
        raise ValueError('design limit must select a nonempty prefix')
    if not plan['contexts']:
        raise ValueError('campaign needs contexts')
    order = plan.get('execution_context_order')
    if order is not None and (any(type(i) is not int for i in order)
                              or sorted(order) != list(range(len(plan['contexts'])))):
        raise ValueError('execution context order must be a complete unique permutation')
    total = (count+1) * len(plan['contexts'])
    if math.ceil(total/workers) > 100000:
        raise ValueError('worker allocation exceeds native 100000-call ledger limit')
    if max_calls is not None and (isinstance(max_calls, bool) or not isinstance(max_calls, int) or max_calls < total):
        raise ValueError(f'planned {total} native calls exceed the declared budget')
    for relative, expected in plan.get('input_sha256', {}).items():
        path = Path(relative)
        if not path.is_absolute():
            path = plan_path.parent/path
        if sha256(path) != expected:
            raise ValueError(f'prepared input changed: {relative}')
    command = [str(v) for v in executable] if isinstance(executable, (list, tuple)) else [str(Path(executable).resolve())]
    workers = min(workers, total)
    identity = dict(plan_sha256=hashlib.sha256(plan_bytes).hexdigest(), executable_sha256=sha256(command[0]),
                    workers=workers, planned_calls=total, design_count=count, energy_per_metal=60,
                    command=command, timeout=float(timeout), source_sha256=_source_hashes(),
                    command_file_sha256={str(Path(arg).resolve()): sha256(Path(arg)) for arg in command if Path(arg).is_file()})
    if not resume:
        output.mkdir(parents=True, exist_ok=False)
    with CampaignLock(output):
        return _run_locked(plan_path, plan_bytes, plan, output, command, workers, total,
                           count, identity, resume, timeout, request_builder)


def _run_locked(plan_path, plan_bytes, plan, output, command, workers, total,
                count, identity, resume, timeout, request_builder):
    if resume:
        receipt = json.loads((output/'receipt.json').read_text(encoding='utf-8'))
        if any(receipt.get(k) != v for k, v in identity.items()):
            raise ValueError('resume identity differs; use frozen plan, executable and worker allocation')
    else:
        (output/'plan.json').write_bytes(plan_bytes)
        receipt = dict(schema_version=1, **identity,
                       reset_policy='fresh_world_per_trial_immutable_input_cache_only',
                       created_utc=time.strftime('%Y-%m-%dT%H:%M:%SZ', time.gmtime()))
        write_json(output/'receipt.json', receipt)
    if request_builder is None:
        from defense_campaign_plan import request_for_job
        request_builder = request_for_job
    all_records = {}
    registrations = {}
    for worker in range(workers):
        directory = output/f'worker-{worker:02}'
        directory.mkdir(exist_ok=resume)
        ledger = directory/'ledger.jsonl'
        if not resume:
            write_json(ledger.with_suffix('.contract.json'), dict(schema_version=1,max_calls=len(range(worker,total,workers))))
        expected_contract = dict(schema_version=1,max_calls=len(range(worker,total,workers)))
        if json.loads(ledger.with_suffix('.contract.json').read_text()) != expected_contract:
            raise ValueError('worker ledger contract differs from planned allocation')
        records = read_records(directory)
        local_registrations = {}
        if ledger.exists():
            rows = [json.loads(line) for line in ledger.read_text(encoding='utf-8').splitlines()]
            for position, registration in enumerate(rows):
                job = registration.get('job_id')
                if (type(job) is not int or not 0 <= job < total
                        or registration.get('call') != position+1
                        or job != worker+position*workers
                        or registration.get('recorded_before_execution') is not True):
                    raise ValueError('invalid prior worker ledger sequence/allocation')
                if job in registrations:
                    raise ValueError('native job registered more than once')
                registrations[job] = registration
                local_registrations[job] = registration
                if job not in records:
                    design, context = _job(plan, job)
                    records[job] = dict(job_id=job, design_index=design, context_index=context, worker=worker,
                                       call=registration['call'], role='control' if design is None else 'defense',
                                       status='unknown', outcome='unknown', orphaned=True, recorded_before_execution=True,
                                       input_sha256=registration['input_sha256'],
                                       reason='consumed registration has no durable result; no retry')
                    segment = directory/f'results-orphan-{job:09}.jsonl'
                    segment.write_bytes(line_bytes(records[job]))
        for job, record in records.items():
            registration = local_registrations.get(job)
            if registration is None:
                raise ValueError('durable result lacks its local preregistration')
            design, context = _job(plan, job)
            expected = dict(job_id=job, worker=worker, call=registration['call'],
                            design_index=design, context_index=context,
                            role='control' if design is None else 'defense',
                            recorded_before_execution=True, input_sha256=registration['input_sha256'])
            if any(record.get(key) != value for key, value in expected.items()):
                raise ValueError('durable result-registration binding mismatch')
            if record.get('status') not in ('ok','unqualified','failed','unknown'):
                raise ValueError('invalid durable result registration status')
            if record['status'] in ('ok','unqualified'):
                result = record.get('result', {})
                if (result.get('case_id'),result.get('seed'),result.get('ticks')) != (
                        registration['case_id'],plan['contexts'][context]['seed'],registration['max_ticks']):
                    raise ValueError('durable native result-registration identity mismatch')
                if (record['status'] == 'ok') != (result.get('fitness_qualified') is True):
                    raise ValueError('durable qualification-registration mismatch')
        all_records.update(records)
    lock, barrier = threading.Lock(), threading.Barrier(workers)
    baselines = {r['context_index']: r for r in all_records.values() if r['role'] == 'control'}
    started, initial_count = time.monotonic(), len(all_records)
    active = set()
    cancellation = threading.Event()
    native_workers = {}

    def cancel_workers():
        with lock:
            cancellation.set()
            owned = list(native_workers.values())
        barrier.abort()
        for native in owned:
            native.terminate()

    def worker_main(worker):
        directory = output/f'worker-{worker:02}'
        ledger = directory/'ledger.jsonl'
        call = sum(r['job_id'] % workers == worker for r in registrations.values())
        native = StreamNative(command, ledger, timeout, cancellation=cancellation)
        with lock:
            native_workers[worker] = native
        segment_index = len(list(directory.glob('results*.jsonl')))
        results_path = directory/f'results-{segment_index:05}.jsonl'
        try:
            with results_path.open('xb') as results, ledger.open('ab') as preregister:
                for controls_only in (True, False):
                    for job in range(worker, total, workers):
                        if cancellation.is_set():
                            return
                        design, context_index = _job(plan, job)
                        if (design is None) != controls_only or job in all_records:
                            continue
                        context = plan['contexts'][context_index]
                        request = request_builder(plan, design, context_index)
                        payload = line_bytes(request)
                        # Native startup must finish before the first live slot
                        # is appended, otherwise it would be an abandoned slot.
                        if native.process is None:
                            ready = native.start()
                            if ready.get('consumed') != call:
                                raise ValueError('native consumed count differs from durable ledger')
                        if cancellation.is_set():
                            return
                        call += 1
                        registration = dict(call=call, job_id=job, case_id=request['case_id'],
                                            max_ticks=request['max_ticks'], input_fnv1a64=fnv1a64(payload),
                                            input_sha256=hashlib.sha256(payload).hexdigest(), recorded_before_execution=True)
                        with lock:
                            if cancellation.is_set():
                                return
                            preregister.write(line_bytes(registration)); preregister.flush(); os.fsync(preregister.fileno())
                        record = dict(job_id=job, design_index=design, context_index=context_index, worker=worker,
                                      call=call, role='control' if design is None else 'defense',
                                      input_sha256=registration['input_sha256'], recorded_before_execution=True)
                        begin = time.monotonic()
                        with lock:
                            active.add(worker)
                        try:
                            response = native.execute(payload)
                            if response.get('call') != call or response.get('case_id') != request['case_id']:
                                raise ValueError('native response identity mismatch')
                            if not response.get('ok'):
                                record.update(status='failed', reason=response.get('error', 'native failure'))
                            else:
                                result = response['result']
                                if (result.get('case_id'), result.get('seed'), result.get('ticks')) != (request['case_id'], request['seed'], request['max_ticks']):
                                    raise ValueError('native result identity/horizon mismatch')
                                record['result'] = result
                                record['status'] = 'ok' if result.get('fitness_qualified') is True else 'unqualified'
                                case = plan['cases'][context['case_index']]
                                record['mission_passed'] = mission_passed(result, case)
                        except (ValueError, KeyError, TypeError, OSError, queue.Empty) as exc:
                            record.update(status='failed', reason=f'native stream failure: {exc}')
                            native.close()
                        record['elapsed_seconds'] = time.monotonic()-begin
                        if design is not None:
                            baseline = baselines[context_index]
                            case = plan['cases'][context['case_index']]
                            record['outcome'] = classify_trial(record, baseline, case)
                            if record['status'] == baseline['status'] == 'ok':
                                try:
                                    record['fitness'] = score_result(record['result'], baseline['result'], case['mission'],
                                        dict(energy_to_metal=1/60, region_value=100, denial_value_per_second=2))
                                except (ValueError, KeyError, TypeError) as exc:
                                    record['fitness_unavailable_reason'] = str(exc)
                        results.write(line_bytes(record)); results.flush(); os.fsync(results.fileno())
                        with lock:
                            all_records[job] = record
                            if design is None:
                                baselines[context_index] = record
                            active.discard(worker)
                    if controls_only and not cancellation.is_set():
                        barrier.wait()
        except BaseException:
            cancel_workers()
            raise
        finally:
            native.close()
            with lock:
                active.discard(worker)
                native_workers.pop(worker, None)

    pool = ThreadPoolExecutor(max_workers=workers)
    stage, stage_started, stage_initial_count = None, started, initial_count
    try:
        futures = [pool.submit(worker_main, worker) for worker in range(workers)]
        while not all(future.done() for future in futures):
            for future in futures:
                if future.done():
                    future.result()
            now = time.monotonic()
            with lock:
                completed = len(all_records)
                qualified = sum(r['status'] == 'ok' for r in all_records.values())
                phase = 'controls' if len(baselines)<len(plan['contexts']) else 'defense_trials'
                if phase != stage:
                    stage, stage_started, stage_initial_count = phase, now, completed
                rate = (completed-stage_initial_count)/max(.001, now-stage_started)
                remaining = len(plan['contexts'])-len(baselines) if phase=='controls' else total-completed
                progress = dict(completed=completed, planned=total, qualified=qualified, active_workers=len(active),
                                phase=phase, fresh_calls_per_second=rate, stage_remaining=remaining,
                                stage_elapsed_seconds=now-stage_started,
                                eta_seconds=remaining/rate if rate else None)
            replace_json(output/'progress.json', progress)
            print(json.dumps(progress), flush=True)
            cancellation.wait(.1 if total<100 else 5)
        for future in futures:
            future.result()
    except BaseException:
        cancel_workers()
        raise
    finally:
        pool.shutdown(wait=True, cancel_futures=True)
    summary = _summarize(plan, all_records, receipt)
    replace_json(output/'summary.json', summary)
    replace_json(output/'progress.json', dict(completed=len(all_records),planned=total,phase='complete',active_workers=0))
    print(json.dumps({k: summary[k] for k in ['native_calls','completed_designs','status_counts','orphaned_attempts']}), flush=True)
    return summary
