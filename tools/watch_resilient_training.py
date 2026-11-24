#!/usr/bin/env python3
"""Read-only terminal monitor for resilient fixed-PPO campaigns (ACH-1275).

It explains what a campaign directory RECORDS; it never launches, signals,
repairs, locks, compacts or writes anything. Every file is opened for reading
only (no lock files are taken and no process is probed). Missing, unreadable or
stale data is reported as "Unknown" rather than guessed. Worker counts are the
numbers a trainer reported; nothing here infers CPU utilization from worker
occupancy or timestamps, and a fresh heartbeat is never reported as "healthy".

Sources, all inside one campaign directory (writers: resilient_training_*.py):
  journal.jsonl            checksummed accounting authority (Journal in resilient_training_state)
  status.json              Scheduler.summary(), refreshed about every ten awake seconds
  scheduler-heartbeat.json pid / loop_sequence / loop_awake / utc / terminal
  guardian-state.json      guardian recovery record; guardian-events.jsonl its event log
  resilient-manifest.json  frozen controls, limits and absolute cutoffs
  attempts/<id>/activity.json  trainer activity for one pending attempt
  lanes/lane-NN/final/summary.json  per-lane final-pair summary (presence only)

Examples:
  python -B tools/watch_resilient_training.py --campaign E:/ach/runs/resilient-20261112T1200 --json
  python -B tools/watch_resilient_training.py --latest --polls 20 --interval 60 --quiet-interval 600
"""
from __future__ import annotations

import argparse
import datetime as dt
import hashlib
import importlib.util
import json
import math
import os
from pathlib import Path
import sys
import time

SCHEMA = 'ach-resilient-campaign-monitor-v1'
UNKNOWN = 'Unknown'
DEFAULT_LEASE = 60.0
MAX_JSON_BYTES = 256 * 2**20
NORMAL_STOPS = ('iteration_cap', 'training_deadline', 'three_identical_archived_actors', None)
FINAL_STAGES = ('ready_final', 'final', 'completed')
ENDED_STAGES = ('completed', 'failed', 'unused')
NOTICE = ('State describes recorded evidence only. A fresh heartbeat shows that the scheduler '
          'finished a loop turn, not that learning is progressing; follow next_check.')


# ---------------------------------------------------------------- helpers
def number(value):
    if isinstance(value, bool) or not isinstance(value, (int, float)):
        return None
    return value if math.isfinite(value) else None


def count(value):
    return value if type(value) is int and value >= 0 else None


def parse_utc(text):
    if not isinstance(text, str):
        return None
    try:
        value = dt.datetime.fromisoformat(text.replace('Z', '+00:00'))
    except ValueError:
        return None
    if value.tzinfo is None:
        return None
    return value.timestamp()


def iso(epoch):
    value = number(epoch)
    if value is None:
        return UNKNOWN
    try:
        return dt.datetime.fromtimestamp(value, dt.timezone.utc).isoformat()
    except (OverflowError, OSError, ValueError):
        return UNKNOWN


def age_of(epoch, now):
    """Wall-clock age; None when unusable (missing or future by more than 5 s)."""
    if epoch is None:
        return None
    age = now - epoch
    if age < -5:
        return None
    return max(0.0, age)


def encoded(value):
    return json.dumps(value, sort_keys=True, separators=(',', ':'), allow_nan=False).encode()


def load_json(path, sleep=time.sleep):
    """(object, problem). Read-only; short bounded retry for transient Windows denials."""
    path = Path(path)
    try:
        size = path.stat().st_size
    except FileNotFoundError:
        return None, 'missing'
    except OSError as error:
        return None, 'unreadable:' + type(error).__name__
    if size > MAX_JSON_BYTES:
        return None, 'too_large'
    data = None
    for attempt in range(3):
        try:
            data = path.read_bytes()
            break
        except FileNotFoundError:
            return None, 'missing'
        except OSError as error:
            problem = 'unreadable:' + type(error).__name__
            if attempt < 2:
                sleep(0.05)
    if data is None:
        return None, problem
    try:
        value = json.loads(data.decode('utf-8-sig'))
    except (ValueError, UnicodeDecodeError):
        return None, 'invalid_json'
    if not isinstance(value, dict):
        return None, 'not_an_object'
    return value, None


def last_jsonl_row(path):
    """Newest complete JSON-object line in a log, reading only its final 64 KiB."""
    try:
        with Path(path).open('rb') as stream:
            size = stream.seek(0, 2)
            start = max(0, size - 65536)
            stream.seek(start)
            lines = stream.read().split(b'\n')
    except OSError:
        return None
    lines = lines[:-1]  # the final element is an unterminated (possibly torn) fragment or empty
    if start:
        lines = lines[1:]  # first line may be cut mid-row
    for data in reversed(lines):
        try:
            row = json.loads(data.decode('utf-8-sig'))
        except (ValueError, UnicodeDecodeError):
            continue
        if isinstance(row, dict):
            return row
    return None


def storage_module():
    """Load tools/ach_data_paths.py next to this file, whatever sys.path looks like."""
    path = Path(__file__).resolve().with_name('ach_data_paths.py')
    spec = importlib.util.spec_from_file_location('_watch_ach_data_paths', path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def campaign_candidates(runs_root):
    """Campaign directories under a runs root, newest first. Listing and reading only."""
    runs_root = Path(runs_root)
    found = []
    try:
        names = sorted(p for p in runs_root.iterdir() if p.is_dir() and p.name.startswith('resilient-'))
    except OSError:
        return []
    for folder in names:
        manifest, problem = load_json(folder / 'resilient-manifest.json')
        if problem:
            continue
        created = parse_utc(manifest.get('created_utc'))
        found.append((created if created is not None else 0.0, folder.name, folder))
    found.sort(key=lambda item: (item[0], item[1]), reverse=True)
    return [item[2] for item in found]


# ---------------------------------------------------------------- journal
class JournalReader:
    """Incremental, read-only verifier of journal.jsonl (same chain rules as Journal)."""

    def __init__(self, path):
        self.path = Path(path)
        self.reset()

    def reset(self):
        self.offset = 0
        self.previous = '0' * 64
        self.sequence = 0
        self.state = None
        self.last_event = self.last_utc = None
        self.last_commit_utc = None
        self.lane_commit_utc = {}
        self.total_commit = 0
        self.lane_commit = {}
        self.error = None
        self.error_size = None
        self.torn = False

    def scan(self):
        try:
            size = self.path.stat().st_size
        except FileNotFoundError:
            self.reset()
            return 'absent'
        except OSError:
            return 'unreadable'
        if self.error is not None and size == self.error_size:
            return 'invalid'
        if size < self.offset or self.error is not None:
            self.reset()
        try:
            with self.path.open('rb') as stream:
                stream.seek(self.offset)
                self.torn = False
                while True:
                    data = stream.readline()
                    if not data:
                        break
                    if not data.endswith(b'\n'):
                        self.torn = True  # may be an append in flight; never repaired here
                        break
                    try:
                        self._accept(data)
                    except (KeyError, TypeError, ValueError, AttributeError) as error:
                        self.error = 'row %d: %s' % (self.sequence + 1, error)
                        self.error_size = size
                        return 'invalid'
                    self.offset += len(data)
        except OSError:
            return 'unreadable'
        return 'ok' if self.sequence else 'empty'

    def _accept(self, data):
        row = json.loads(data)
        digest = row.pop('sha256')
        if (hashlib.sha256(encoded(row)).hexdigest() != digest or row['previous'] != self.previous
                or row['sequence'] != self.sequence + 1):
            raise ValueError('invalid chain')
        state = row['state']
        for name in ('attempts', 'episodes', 'training_attempts', 'training_episodes'):
            value = state.get(name, 0)
            if type(value) is not int or value < 0:
                raise ValueError('invalid counter')
            if self.state and value < self.state.get(name, 0):
                raise ValueError('counters decreased')
        lanes = state.get('lanes', [])
        commits = {i: lane.get('last_commit', 0) for i, lane in enumerate(lanes)}
        if any(type(v) is not int for v in commits.values()):
            raise ValueError('invalid lane commit')
        for index, value in commits.items():
            if value > self.lane_commit.get(index, 0):
                self.lane_commit_utc[index] = row.get('utc')
        total = sum(commits.values())
        if total > self.total_commit:
            self.last_commit_utc = row.get('utc')
        self.total_commit, self.lane_commit = total, commits
        self.previous, self.sequence, self.state = digest, row['sequence'], state
        self.last_event, self.last_utc = row.get('event'), row.get('utc')


# ---------------------------------------------------------------- observation
class Observer:
    """Builds snapshots of one campaign directory; holds only in-memory poll state."""

    def __init__(self, root, clock=time.time, sleep=time.sleep):
        self.root = Path(root)
        self.clock, self.sleep = clock, sleep
        self.journal = JournalReader(self.root / 'journal.jsonl')
        self.polls = 0
        self.first_epoch = None
        self.last_advance_epoch = None
        self.baseline = None

    # -- individual sources ------------------------------------------------
    def source(self, name, now):
        value, problem = load_json(self.root / name, self.sleep)
        record = dict(file=name, status='ok' if problem is None else problem)
        if value is not None:
            epoch = parse_utc(value.get('utc'))
            record['utc'] = iso(epoch)
            age = age_of(epoch, now)
            record['age_seconds'] = round(age, 1) if age is not None else UNKNOWN
        return value, record, (parse_utc(value.get('utc')) if value else None)

    def activity(self, attempt, now):
        if not isinstance(attempt, str) or not attempt.replace('-', '').replace('_', '').isalnum():
            return UNKNOWN
        path = self.root / 'attempts' / attempt / 'activity.json'
        value, problem = load_json(path, self.sleep)
        if problem:
            return UNKNOWN
        result = {}
        for key in ('phase',):
            result[key] = value.get(key) if isinstance(value.get(key), str) else UNKNOWN
        for key in ('finished_episodes', 'total_episodes', 'native_ticks', 'active_workers'):
            result[key] = count(value.get(key)) if count(value.get(key)) is not None else UNKNOWN
        try:
            result['file_age_seconds'] = round(max(0.0, now - path.stat().st_mtime), 1)
        except OSError:
            result['file_age_seconds'] = UNKNOWN
        return result

    # -- main entry --------------------------------------------------------
    def observe(self):
        now = self.clock()
        self.polls += 1
        if self.first_epoch is None:
            self.first_epoch = now
        if not self.root.is_dir():
            return self.empty(now, 'campaign_directory_missing')

        manifest, manifest_rec, _ = self.source('resilient-manifest.json', now)
        status, status_rec, status_epoch = self.source('status.json', now)
        beat, beat_rec, beat_epoch = self.source('scheduler-heartbeat.json', now)
        guard, guard_rec, guard_epoch = self.source('guardian-state.json', now)
        chain = self.journal.scan()
        journal_rec = dict(file='journal.jsonl', status=chain, rows=self.journal.sequence,
                           last_event=self.journal.last_event or UNKNOWN,
                           last_utc=self.journal.last_utc or UNKNOWN)
        if self.journal.error:
            journal_rec['error'] = self.journal.error
        event = last_jsonl_row(self.root / 'guardian-events.jsonl')
        sources = {'journal': journal_rec, 'status': status_rec, 'heartbeat': beat_rec,
                   'guardian_state': guard_rec, 'manifest': manifest_rec}
        warnings = []

        def warn(code, text):
            warnings.append(dict(code=code, text=text))

        if self.journal.torn:
            warn('journal_torn_tail', 'journal.jsonl ends with an unterminated row; it may be an append '
                 'in flight. Verified rows only are used; nothing is repaired.')

        state = self.journal.state if chain == 'ok' else None
        controls = (manifest or {}).get('controls') if isinstance((manifest or {}).get('controls'), dict) else {}
        limits = (manifest or {}).get('limits') if isinstance((manifest or {}).get('limits'), dict) else {}
        lease = number(controls.get('lease_seconds'))
        lease_source = 'manifest' if lease else 'assumed_default'
        lease = float(lease) if lease else DEFAULT_LEASE
        stall = number(controls.get('stall_seconds'))

        # lanes: journal state is the authority; status.json is a lagging copy.
        lane_rows = state.get('lanes') if state and isinstance(state.get('lanes'), list) else None
        lane_source = 'journal'
        if lane_rows is None and status and isinstance(status.get('lanes'), list):
            lane_rows, lane_source = status['lanes'], 'status'
        lane_rows = [row if isinstance(row, dict) else {} for row in (lane_rows or [])]

        terminal_votes = {}
        if state is not None:
            terminal_votes['journal'] = bool(state.get('terminal'))
        if status is not None:
            terminal_votes['status'] = bool(status.get('terminal'))
        if beat is not None:
            terminal_votes['heartbeat'] = bool(beat.get('terminal'))
        if guard is not None and 'terminal' in guard:
            terminal_votes['guardian'] = bool(guard.get('terminal'))
        terminal = any(terminal_votes.values())
        if terminal and not all(terminal_votes.values()):
            warn('terminal_flags_disagree', 'Terminal flags differ between sources: %s. The guardian can '
                 'publish a terminal block without a journal row; treating the campaign as terminal.'
                 % ', '.join('%s=%s' % kv for kv in sorted(terminal_votes.items())))
        blocked = next((v for v in (state and state.get('blocked'), status and status.get('blocked'),
                                    guard and guard.get('blocked')) if v), None)
        ownership_unknown = any(isinstance(d, dict) and d.get('ownership') == 'unknown' for d in (status, guard))

        # ----- counters (kept distinct) -----
        committed_updates = committed_episodes = None
        if lane_rows and lane_source == 'journal':
            committed_updates = sum(row.get('last_commit', 0) for row in lane_rows)
            committed_episodes = sum((row.get('snapshot') or {}).get('completed_episodes', 0) or 0
                                     for row in lane_rows)
            counter_source = 'journal'
        elif status:
            committed_updates = count(status.get('completed_updates'))
            committed_episodes = count(status.get('committed_episodes'))
            counter_source = 'status'
        else:
            counter_source = None
        charged = {}
        for name in ('attempts', 'episodes', 'training_attempts', 'training_episodes'):
            value = count(state.get(name, 0)) if state else None
            if value is None and name in ('attempts', 'episodes') and status:
                value = count(status.get('charged_' + name))
            charged[name] = value if value is not None else UNKNOWN
        remaining = {}
        for name, value in charged.items():
            limit = count(limits.get(name))
            remaining[name] = limit - value if limit is not None and value != UNKNOWN else UNKNOWN
        pending = state.get('pending') if state and isinstance(state.get('pending'), dict) else {}
        pending_episodes = sum(count(job.get('episodes')) or 0 for job in pending.values()
                               if isinstance(job, dict))
        counters = dict(
            committed_updates=dict(value=UNKNOWN if committed_updates is None else committed_updates,
                                   source=counter_source or UNKNOWN,
                                   meaning='sum of lane last_commit (updates in committed checkpoints)'),
            committed_episodes=dict(value=UNKNOWN if committed_episodes is None else committed_episodes,
                                    source=counter_source or UNKNOWN,
                                    meaning='sum of lane checkpoint completed_episodes (includes startup)'),
            charged=dict(charged, source='journal' if state else ('status' if status else UNKNOWN),
                         meaning='allowance spent when an attempt was reserved, including failed work'),
            limits={k: (count(limits.get(k)) if count(limits.get(k)) is not None else UNKNOWN)
                    for k in charged},
            remaining_allowance=remaining,
            pending_attempts=len(pending) if state else UNKNOWN,
            pending_reserved_episodes=pending_episodes if state else UNKNOWN)
        if state and status and status_epoch is not None and self.journal.last_utc:
            journal_epoch = parse_utc(self.journal.last_utc)
            if journal_epoch is not None and status_epoch >= journal_epoch:
                for name in ('attempts', 'episodes'):
                    reported = count(status.get('charged_' + name))
                    if reported is not None and reported != charged[name]:
                        warn('status_journal_mismatch', 'status.json is newer than the journal but its charged_%s '
                             '(%s) differs from the journal (%s). The journal is authoritative.'
                             % (name, reported, charged[name]))

        # ----- freshness -----
        hb_age = age_of(beat_epoch, now)
        st_age = age_of(status_epoch, now)
        if beat is None or hb_age is None:
            verdict, why = UNKNOWN, 'heartbeat_unavailable_or_unparsable'
        elif hb_age > lease:
            verdict, why = 'stale', 'heartbeat_older_than_lease'
        elif st_age is not None and st_age > max(lease, 30.0):
            verdict, why = 'stale', 'status_older_than_allowed'
        else:
            verdict, why = 'fresh', 'heartbeat_within_lease'
        freshness = dict(verdict=verdict, reason=why, lease_seconds=lease, lease_source=lease_source,
                         heartbeat_age_seconds=UNKNOWN if hb_age is None else round(hb_age, 1),
                         status_age_seconds=UNKNOWN if st_age is None else round(st_age, 1),
                         scheduler_pid=beat.get('pid') if beat and count(beat.get('pid')) is not None else UNKNOWN,
                         loop_sequence=count(beat.get('loop_sequence')) if beat and count(beat.get('loop_sequence')) is not None else UNKNOWN,
                         note='ages are wall-clock; a system sleep inflates them. Fresh means the scheduler '
                              'completed a loop turn, nothing more.')
        if verdict == 'stale' and hb_age is not None and hb_age > 10 * lease:
            warn('long_silence', 'The last heartbeat is more than ten leases old; the scheduler or the whole '
                 'machine may have been down or asleep.')

        # ----- guardian / recovery -----
        guard_age = age_of(guard_epoch, now)
        guardian = dict(present=guard is not None,
                        recoveries=count(guard.get('recoveries')) if guard and count(guard.get('recoveries')) is not None else UNKNOWN,
                        running=guard.get('running') if guard and isinstance(guard.get('running'), bool) else UNKNOWN,
                        next_action=guard.get('next_action') if guard and isinstance(guard.get('next_action'), str) else UNKNOWN,
                        reason=guard.get('reason') if guard and guard.get('reason') is not None else None,
                        age_seconds=UNKNOWN if guard_age is None else round(guard_age, 1),
                        last_event=(dict(utc=event.get('utc'), reason=event.get('reason'),
                                         recoveries=event.get('recoveries'), cleanup=event.get('cleanup'))
                                    if event else None))
        guardian_recovering = bool(guard and guard.get('next_action') == 'recover_scheduler'
                                   and guard.get('running') is False and not guard.get('terminal')
                                   and guard_age is not None and guard_age <= lease + 30)
        lanes_recovering = [i for i, row in enumerate(lane_rows) if row.get('stage') == 'recovering']
        recovery = dict(
            lane_recoveries_total=sum(count(row.get('recoveries')) or 0 for row in lane_rows) if lane_rows else UNKNOWN,
            lane_recovery_limit=count(controls.get('recoveries')) if count(controls.get('recoveries')) is not None else UNKNOWN,
            consecutive_failure_limit=count(controls.get('consecutive_recoveries')) if count(controls.get('consecutive_recoveries')) is not None else UNKNOWN,
            lanes_in_recovery=lanes_recovering, guardian=guardian,
            guardian_scheduler_recovery_limit=count(controls.get('scheduler_recoveries')) if count(controls.get('scheduler_recoveries')) is not None else UNKNOWN,
            last_error=(state or status or {}).get('last_error'))

        # ----- cutoffs -----
        cutoffs = {}
        for name in ('train', 'final'):
            deadline = number(controls.get(name + '_deadline'))
            source = 'manifest'
            if deadline is None and status:
                deadline, source = number(status.get(name + '_deadline')), 'status'
            elif deadline is not None and status and number(status.get(name + '_deadline')) not in (None, deadline):
                warn('cutoff_mismatch', '%s cutoff differs between manifest and status.json; the manifest '
                     'is frozen and wins.' % name)
            cutoffs[name] = dict(utc=iso(deadline), source=source if deadline is not None else UNKNOWN,
                                 seconds_remaining=UNKNOWN if deadline is None else round(deadline - now, 1),
                                 passed=UNKNOWN if deadline is None else now >= deadline)
        cutoffs['note'] = ('absolute wall-clock times; system sleep consumes them. Training stops at the '
                           'train cutoff; finals must finish by the final cutoff.')

        # ----- lanes and final pairs -----
        final_cases = count(controls.get('final_cases'))
        expected_keys = ([f'final-{label}-{i:02d}' for label in ('initial', 'winner') for i in range(final_cases)]
                         if final_cases is not None else None)
        pending_by_lane = {}
        for identity, job in sorted(pending.items()):
            if isinstance(job, dict):
                pending_by_lane.setdefault(job.get('lane'), []).append(identity)
        lanes = []
        final_status_list = []
        for index, row in enumerate(lane_rows):
            stage = row.get('stage') if isinstance(row.get('stage'), str) else UNKNOWN
            results = row.get('final_results') if isinstance(row.get('final_results'), dict) else None
            failed_keys = row.get('final_failed') if isinstance(row.get('final_failed'), list) else []
            applicable = stage in FINAL_STAGES or bool(results) or bool(failed_keys)
            summary_path = self.root / 'lanes' / f'lane-{index:02d}' / 'final' / 'summary.json'
            summary, summary_problem = load_json(summary_path, self.sleep)
            if not applicable:
                final = dict(status='not_reached', complete_pairs=0, expected_pairs=final_cases if final_cases is not None else UNKNOWN)
            elif results is None or expected_keys is None:
                final = dict(status=UNKNOWN, complete_pairs=UNKNOWN,
                             expected_pairs=final_cases if final_cases is not None else UNKNOWN,
                             failed_keys=failed_keys,
                             reason='journal lane results or manifest final_cases unavailable')
            else:
                have = set(results)
                done = sum(1 for i in range(final_cases) if f'final-initial-{i:02d}' in have
                           and f'final-winner-{i:02d}' in have)
                missing = [k for k in expected_keys if k not in have]
                final = dict(status='complete' if not missing and not failed_keys else 'incomplete',
                             complete_pairs=done, expected_pairs=final_cases,
                             missing_keys=missing, failed_keys=failed_keys)
            final['summary_present'] = summary is not None
            final['comparison_present'] = bool(summary and summary.get('comparison') is not None)
            if (final['status'] == 'complete' and not final['comparison_present'] and stage == 'completed'):
                warn('summary_missing', 'lane %d is completed in the journal but final/summary.json has no '
                     'comparison (%s).' % (index, summary_problem or 'comparison null'))
            final_status_list.append(final['status'])
            lanes.append(dict(
                index=index, stage=stage,
                committed_updates=count(row.get('last_commit')) if count(row.get('last_commit')) is not None else UNKNOWN,
                committed_episodes=(row['snapshot']['completed_episodes']
                                    if isinstance(row.get('snapshot'), dict)
                                    and count(row['snapshot'].get('completed_episodes')) is not None
                                    else 0 if row.get('snapshot') == {} else UNKNOWN),
                consecutive_failures=row.get('failures', UNKNOWN), recoveries=row.get('recoveries', UNKNOWN),
                headroom_gate=row.get('gate', UNKNOWN), training_reason=row.get('training_reason'),
                last_commit_utc=self.journal.lane_commit_utc.get(index) if lane_source == 'journal' else None,
                pending_attempts=pending_by_lane.get(index, []), final=final))
        statuses = set(final_status_list)
        if not lanes:
            final_pairs = dict(status=UNKNOWN)
        elif 'incomplete' in statuses:
            final_pairs = dict(status='incomplete')
        elif UNKNOWN in statuses:
            final_pairs = dict(status=UNKNOWN)
        elif 'complete' in statuses:
            final_pairs = dict(status='complete' if statuses <= {'complete', 'not_reached'} else 'incomplete')
        else:
            final_pairs = dict(status='not_reached')
        final_pairs.update(expected_pairs_per_lane=final_cases if final_cases is not None else UNKNOWN,
                           lanes_complete=sum(1 for s in final_status_list if s == 'complete'),
                           lanes_incomplete=sum(1 for s in final_status_list if s == 'incomplete'),
                           note='complete means every initial/winner pair for the lane is journaled with no '
                                'failed keys. It says nothing about the scores.')

        # ----- attempts, workers and progress evidence -----
        reported = {}
        if status and isinstance(status.get('running'), list):
            reported = {r.get('attempt'): r for r in status['running'] if isinstance(r, dict)}
        attempts = []
        for identity, job in sorted(pending.items()):
            if not isinstance(job, dict):
                continue
            controller = reported.get(identity)
            attempts.append(dict(
                attempt=identity, lane=job.get('lane', UNKNOWN), kind=job.get('kind', UNKNOWN),
                final_key=job.get('final_key'), charged_episodes=count(job.get('episodes')) or UNKNOWN,
                deadline_utc=iso(job.get('deadline')), from_commit=job.get('from_commit'), target=job.get('target'),
                activity=self.activity(identity, now),
                controller_reported=({k: controller.get(k) for k in (
                    'phase', 'finished_episodes', 'total_episodes', 'active_workers', 'unchanged_awake_seconds')}
                    if controller else UNKNOWN)))
        reserved = count(controls.get('workers'))
        if reserved is None and status:
            reserved = count(status.get('reserved_workers'))
        active_reported = count(status.get('active_workers')) if status else None
        workers_fresh = verdict == 'fresh' or terminal
        workers = dict(
            active=active_reported if (active_reported is not None and workers_fresh) else UNKNOWN,
            last_reported_active=active_reported if active_reported is not None else UNKNOWN,
            reserved=UNKNOWN if reserved is None else reserved,
            source='status.json (trainer-reported activity at status time)',
            note='reserved is allocation, active is what the trainer reported. Neither is CPU utilization.')
        stalls = [number(r.get('unchanged_awake_seconds')) for r in reported.values()
                  if number(r.get('unchanged_awake_seconds')) is not None]
        commit_age = None
        commit_epoch = parse_utc(self.journal.last_commit_utc) if chain == 'ok' else None
        if commit_epoch is not None:
            commit_age = max(0.0, now - commit_epoch)
        progress = dict(
            last_durable_commit_utc=iso(commit_epoch) if commit_epoch is not None else UNKNOWN,
            last_durable_commit_age_seconds=UNKNOWN if commit_age is None else round(commit_age, 1),
            last_journal_event=self.journal.last_event or UNKNOWN, last_journal_utc=self.journal.last_utc or UNKNOWN,
            controller_reported_unchanged_awake_seconds=max(stalls) if stalls else UNKNOWN,
            controller_reported_as_of=iso(status_epoch) if status_epoch is not None else UNKNOWN,
            stall_limit_seconds=stall if stall is not None else UNKNOWN)
        progress['note'] = ('durable commit = newest journal row in which committed updates rose; '
                            'unchanged seconds are awake seconds the scheduler counted without work, as of '
                            'status time.')
        # in-session observation of change between polls
        marker = dict(updates=committed_updates or 0, episodes=committed_episodes or 0,
                      activity={a['attempt']: (a['activity'].get('finished_episodes'), a['activity'].get('native_ticks'))
                                for a in attempts if isinstance(a['activity'], dict)})
        if self.baseline is not None and self.advanced(self.baseline, marker):
            self.last_advance_epoch = now
        self.baseline = marker
        if self.polls == 1:
            observed = dict(mode='single_observation', note='progress between observations is Unknown until '
                            'a second poll; use --polls to watch for change')
        else:
            since = (now - self.last_advance_epoch) if self.last_advance_epoch is not None else None
            observed = dict(mode='polling', polls=self.polls,
                            session_seconds=round(now - self.first_epoch, 1),
                            last_advance_utc=iso(self.last_advance_epoch) if since is not None else None,
                            seconds_since_advance=round(since, 1) if since is not None else None,
                            note='advance = committed updates/episodes or a pending attempt activity counter rose')
        progress['observed_in_session'] = observed
        if (not terminal and verdict == 'fresh' and stall is not None and self.polls > 1
                and now - (self.last_advance_epoch or self.first_epoch) >= stall):
            warn('no_observed_advance', 'No committed or activity counter rose during %.0f s of observation '
                 '(stall allowance %.0f s awake). The heartbeat alone does not show work.'
                 % (now - (self.last_advance_epoch or self.first_epoch), stall))
        if (not terminal and verdict == 'fresh' and stall and stalls and max(stalls) >= 0.5 * stall):
            warn('attempt_near_stall', 'The scheduler counted %.0f awake seconds without work on an attempt '
                 '(allowance %.0f s) as of the last status.' % (max(stalls), stall))

        # ----- classification -----
        reasons = []
        paused = any(isinstance(d, dict) and (d.get('paused') is True or d.get('control_state') == 'paused')
                     for d in (status, beat, guard))
        completion_ok = bool(lane_rows) and not blocked and any(r.get('stage') == 'completed' for r in lane_rows) \
            and all(r.get('stage') != 'failed' and r.get('training_reason') in NORMAL_STOPS for r in lane_rows)
        if chain in ('invalid', 'unreadable'):
            st = 'unknown'
            reasons.append(('journal_unverifiable', 'journal.jsonl is %s (%s). It is preserved untouched; '
                            'recorded counters cannot be trusted.' % (chain, self.journal.error or 'read error')))
        elif state is None and status is None and beat is None and guard is None:
            st = 'unknown'
            reasons.append(('no_evidence', 'No journal, status, heartbeat or guardian record could be read.'))
        elif terminal:
            if blocked:
                st = 'failed'
                reasons.append(('blocked', 'campaign is terminal and blocked: %s' % blocked))
            elif ownership_unknown:
                st = 'failed'
                reasons.append(('ownership_unknown', 'terminal record says process-tree cleanup is unknown'))
            elif state is None:
                st = 'terminal_unverified'
                reasons.append(('journal_unavailable', 'terminal flag seen, but the journal is unavailable so '
                                'lanes and final pairs cannot be checked'))
            elif final_pairs['status'] == 'incomplete':
                st = 'terminal_incomplete_final'
                reasons.append(('final_pairs_incomplete', 'terminal, but paired final evaluation is incomplete'))
            elif completion_ok and final_pairs['status'] == 'complete':
                st = 'terminal_complete'
                reasons.append(('completion_rule', 'terminal; normal stops and complete final pairs '
                                '(mirrors completion_code; says nothing about quality)'))
            elif final_pairs['status'] == UNKNOWN:
                st = 'terminal_unverified'
                reasons.append(('final_pairs_unknown', 'terminal, but final-pair completeness is Unknown'))
            else:
                st = 'failed'
                reasons.append(('lanes_not_normal', 'terminal without the normal completion rule '
                                '(failed lane, abnormal stop or no completed lane)'))
        elif paused and verdict == 'fresh':
            st = 'paused'
            reasons.append(('explicit_pause', 'a fresh record explicitly declares paused'))
        elif guardian_recovering:
            st = 'recovering'
            reasons.append(('guardian_recovering', 'guardian is between scheduler attempts (recover_scheduler)'))
        elif verdict == 'stale':
            st = 'stale'
            reasons.append((why, 'liveness records are older than the %.0f s lease' % lease))
            if paused:
                reasons.append(('pause_claim_stale', 'a pause is declared but its record is not fresh'))
        elif verdict == UNKNOWN:
            st = 'unknown'
            reasons.append((why, 'liveness cannot be established'))
        elif lanes_recovering:
            st = 'recovering'
            reasons.append(('lane_recovering', 'lane(s) %s are retrying after a failed attempt' % lanes_recovering))
        elif lane_rows and all(r.get('stage') in ('failed', 'unused') for r in lane_rows):
            st = 'failed'
            reasons.append(('all_lanes_failed', 'every lane has failed or is unused; awaiting terminal'))
        else:
            st = 'active'
            reasons.append(('controller_reports_running', 'fresh heartbeat/status and a non-terminal journal; '
                            'progress is not verified by this'))
        if paused and st != 'paused':
            warn('pause_claim_ignored', 'a pause flag is present but was not accepted as the campaign state')
        if not terminal and verdict == 'stale' and hb_age is not None and guard and guard.get('running') is not True:
            warn('guardian_not_running', 'guardian-state.json does not say it is running; the guardian does '
                 'not relaunch itself after a crash or reboot.')

        next_check = self.next_check(st, dict(
            attempts=attempts, stall=stall, blocked=blocked, lanes=lanes,
            freshness=freshness, recovery=recovery, lease=lease))

        return dict(
            schema=SCHEMA, event='snapshot', read_only=True, notice=NOTICE,
            observed_utc=iso(now), observed_epoch=round(now, 3),
            campaign=dict(root=str(self.root), state=st, terminal=terminal, blocked=blocked,
                          reasons=[dict(code=c, text=t) for c, t in reasons],
                          started_utc=iso(state.get('started_wall')) if state and number(state.get('started_wall')) is not None else UNKNOWN,
                          promotion=False,
                          pause_representation='explicit paused/control_state flag accepted only from a fresh record; '
                                               'current resilient writers do not emit one'),
            sources=sources, freshness=freshness, counters=counters, workers=workers, lanes=lanes,
            attempts=attempts, progress=progress, recovery=recovery, cutoffs=cutoffs,
            final_pairs=final_pairs,
            controller_next_action=(status or {}).get('next_action') if status and isinstance(status.get('next_action'), str) else UNKNOWN,
            next_check=next_check, warnings=warnings)

    @staticmethod
    def advanced(before, after):
        if after['updates'] > before['updates'] or after['episodes'] > before['episodes']:
            return True
        for attempt, values in after['activity'].items():
            old = before['activity'].get(attempt)
            if old is None:
                continue
            for a, b in zip(values, old):
                if isinstance(a, int) and isinstance(b, int) and a > b:
                    return True
        return False

    def empty(self, now, code):
        return dict(schema=SCHEMA, event='snapshot', read_only=True, notice=NOTICE,
                    observed_utc=iso(now), observed_epoch=round(now, 3),
                    campaign=dict(root=str(self.root), state='unknown', terminal=UNKNOWN, blocked=UNKNOWN,
                                  reasons=[dict(code=code, text='the campaign directory cannot be read')]),
                    warnings=[],
                    next_check=dict(code='locate_campaign', text='Confirm the path (use --latest to list the '
                                    'newest campaign under the configured runs root); nothing was read.'))

    @staticmethod
    def next_check(state, c):
        stall = c['stall']
        stall_text = ('%.0f s' % stall) if stall else 'the stall allowance'
        if state == 'terminal_complete':
            return dict(code='review_terminal_evidence', text='Read each lane final/summary.json and the '
                        'journal. A terminal exit is not evidence of learning benefit, and nothing is promoted.')
        if state == 'terminal_incomplete_final':
            lanes = [l['index'] for l in c['lanes'] if l['final']['status'] == 'incomplete']
            return dict(code='inspect_incomplete_finals', text='Inspect missing/failed final keys for lane(s) %s '
                        'in journal.jsonl and attempts/*/receipt.json. Do not relaunch or repair this directory; '
                        'prepare a NEW package if more evaluation is needed.' % lanes)
        if state == 'terminal_unverified':
            return dict(code='find_journal', text='Locate and verify journal.jsonl (terminal state alone cannot '
                        'show final pairs). Do not rebuild or edit it.')
        if state == 'failed':
            why = ('blocked reason: %s. ' % c['blocked']) if c['blocked'] else ''
            return dict(code='inspect_preserved_evidence', text=why + 'Read guardian-events.jsonl, the newest '
                        'attempts/*/receipt.json and journal last_error. Preserve the ledger, lock and status '
                        'files; if ownership is unknown, inspect the process tree by hand before any relaunch.')
        if state == 'stale':
            pid = c['freshness']['scheduler_pid']
            return dict(code='verify_processes', text='Check by hand (OS process list) whether scheduler pid %s '
                        'and the guardian are alive with the recorded creation time, then re-run this monitor. '
                        'The guardian does not relaunch itself after a crash or reboot; wall-clock ages also '
                        'grow during system sleep. This monitor takes no action.' % pid)
        if state == 'recovering':
            rec = c['recovery']
            return dict(code='confirm_recovery_commits', text='Re-run in about one lease (%.0f s). Confirm the '
                        'recovered scheduler publishes a fresh heartbeat AND committed updates or an attempt '
                        'activity counter rise; check recoveries (%s of limit %s) are not climbing without a new '
                        'commit.' % (c['lease'], rec['lane_recoveries_total'], rec['lane_recovery_limit']))
        if state == 'paused':
            return dict(code='confirm_pause_is_intended', text='Confirm the pause was requested, and that '
                        'the cutoffs still leave time (absolute cutoffs keep running during a pause).')
        if state == 'unknown':
            return dict(code='restore_visibility', text='Check the directory path and that status.json, '
                        'scheduler-heartbeat.json and journal.jsonl exist and are readable, then re-run. '
                        'Do not assume the campaign is running or stopped.')
        attempts = [a for a in c['attempts'] if isinstance(a['controller_reported'], dict)]
        slowest = max(attempts, key=lambda a: number(a['controller_reported'].get('unchanged_awake_seconds')) or 0,
                      default=None)
        target = ''
        if slowest is not None:
            target = (' Start with attempts/%s/activity.json (lane %s, phase %s).'
                      % (slowest['attempt'], slowest['lane'], slowest['controller_reported'].get('phase')))
        return dict(code='confirm_counters_advance',
                    text='A fresh heartbeat is not evidence of progress. Re-run in about one minute and confirm '
                         'committed updates or an attempt finished_episodes count rose; if neither moves for '
                         '%s, check the attempt activity file and the scheduler/guardian processes.%s'
                         % (stall_text, target))


# ---------------------------------------------------------------- change detection and rendering
def signature(snap):
    """Everything that is a meaningful change; ages, sequence numbers and clocks are excluded."""
    campaign = snap.get('campaign', {})
    return json.dumps(dict(
        state=campaign.get('state'), terminal=campaign.get('terminal'), blocked=campaign.get('blocked'),
        reasons=[r['code'] for r in campaign.get('reasons', [])],
        counters=snap.get('counters'),
        workers_active=snap.get('workers', {}).get('active'),
        lanes=[(l['index'], l['stage'], l['committed_updates'], l['committed_episodes'], l['recoveries'],
                l['consecutive_failures'], l['final']['status'], l['final']['complete_pairs'],
                tuple(l['pending_attempts'])) for l in snap.get('lanes', [])],
        attempts=[(a['attempt'], a['activity'].get('phase') if isinstance(a['activity'], dict) else None,
                   a['activity'].get('finished_episodes') if isinstance(a['activity'], dict) else None)
                  for a in snap.get('attempts', [])],
        guardian=(snap.get('recovery') or {}).get('guardian', {}).get('recoveries'),
        guardian_action=(snap.get('recovery') or {}).get('guardian', {}).get('next_action'),
        final=(snap.get('final_pairs') or {}).get('status'),
        warnings=sorted(w['code'] for w in snap.get('warnings', [])),
        next_check=snap.get('next_check', {}).get('code'),
        freshness=(snap.get('freshness') or {}).get('verdict'),
        journal=(snap.get('sources') or {}).get('journal', {}).get('rows')), sort_keys=True, default=str)


def duration(seconds):
    if not isinstance(seconds, (int, float)):
        return UNKNOWN
    sign = '-' if seconds < 0 else ''
    seconds = int(abs(seconds))
    days, rest = divmod(seconds, 86400)
    hours, rest = divmod(rest, 3600)
    minutes, secs = divmod(rest, 60)
    parts = ([f'{days}d'] if days else []) + ([f'{hours}h'] if hours or days else []) + [f'{minutes}m{secs:02d}s']
    return sign + ' '.join(parts)


def render_text(snap):
    c = snap['campaign']
    lines = ['%s  campaign %s' % (snap['observed_utc'], c['root']),
             'STATE: %s%s' % (c['state'], '' if not c.get('reasons') else ' (' + '; '.join(
                 r['code'] for r in c['reasons']) + ')')]
    for reason in c.get('reasons', []):
        lines.append('  - ' + reason['text'])
    if 'counters' in snap:
        k, f = snap['counters'], snap['freshness']
        ch = k['charged']
        lines += [
            'Liveness: heartbeat %s (age %s s, lease %.0f s), status age %s s; pid %s loop %s' % (
                f['verdict'], f['heartbeat_age_seconds'], f['lease_seconds'], f['status_age_seconds'],
                f['scheduler_pid'], f['loop_sequence']),
            'Committed: %s updates, %s episodes (source %s)' % (
                k['committed_updates']['value'], k['committed_episodes']['value'], k['committed_updates']['source']),
            'Charged allowance: attempts %s, episodes %s, training attempts %s, training episodes %s; '
            'pending attempts %s (%s reserved episodes)' % (
                ch['attempts'], ch['episodes'], ch['training_attempts'], ch['training_episodes'],
                k['pending_attempts'], k['pending_reserved_episodes']),
            'Allowance remaining: %s' % ', '.join('%s=%s' % kv for kv in k['remaining_allowance'].items()),
            'Workers: active %s (last reported %s) of %s reserved; trainer-reported, not CPU use' % (
                snap['workers']['active'], snap['workers']['last_reported_active'], snap['workers']['reserved'])]
        p = snap['progress']
        lines.append('Last real progress: durable commit %s (age %s s); controller unchanged %s awake s as of %s' % (
            p['last_durable_commit_utc'], p['last_durable_commit_age_seconds'],
            p['controller_reported_unchanged_awake_seconds'], p['controller_reported_as_of']))
        o = p['observed_in_session']
        lines.append('Observed here: %s' % (o['note'] if o['mode'] == 'single_observation' else
                     'poll %s, last advance %s, %s s since' % (o['polls'], o['last_advance_utc'],
                                                              o['seconds_since_advance'])))
        r = snap['recovery']
        lines.append('Recovery: lane recoveries %s (limit %s), lanes recovering %s; guardian recoveries %s '
                     '(running %s, next %s)' % (r['lane_recoveries_total'], r['lane_recovery_limit'],
                                               r['lanes_in_recovery'], r['guardian']['recoveries'],
                                               r['guardian']['running'], r['guardian']['next_action']))
        for lane in snap['lanes']:
            fin = lane['final']
            lines.append('  lane %d %-10s updates %s episodes %s fails %s recoveries %s final %s %s/%s pending %s' % (
                lane['index'], lane['stage'], lane['committed_updates'], lane['committed_episodes'],
                lane['consecutive_failures'], lane['recoveries'], fin['status'], fin['complete_pairs'],
                fin['expected_pairs'], lane['pending_attempts'] or '-'))
        for a in snap['attempts']:
            act = a['activity']
            lines.append('  attempt %s lane %s %s activity %s' % (a['attempt'], a['lane'], a['kind'],
                         UNKNOWN if not isinstance(act, dict) else '%s %s/%s episodes, %s ticks, %s workers, '
                         'file age %s s' % (act['phase'], act['finished_episodes'], act['total_episodes'],
                                            act['native_ticks'], act['active_workers'], act['file_age_seconds'])))
        cut = snap['cutoffs']
        lines.append('Cutoffs: train %s (%s left), final %s (%s left)' % (
            cut['train']['utc'], duration(cut['train']['seconds_remaining']), cut['final']['utc'],
            duration(cut['final']['seconds_remaining'])))
        lines.append('Final pairs: %s (%s lanes complete, %s incomplete; %s per lane)' % (
            snap['final_pairs']['status'], snap['final_pairs']['lanes_complete'],
            snap['final_pairs']['lanes_incomplete'], snap['final_pairs']['expected_pairs_per_lane']))
        lines.append('Controller says: %s' % snap['controller_next_action'])
    for warning in snap.get('warnings', []):
        lines.append('WARNING %s: %s' % (warning['code'], warning['text']))
    lines.append('NEXT CHECK [%s]: %s' % (snap['next_check']['code'], snap['next_check']['text']))
    return '\n'.join(lines)


def run(observer, *, polls=1, interval=30.0, max_seconds=None, quiet_interval=0.0, as_json=False,
        out=None, sleep=time.sleep, monotonic=time.monotonic):
    """Emit the first snapshot, then only meaningful changes (plus optional quiet heartbeats)."""
    out = out or sys.stdout
    started = monotonic()
    last_sig, last_emit, unchanged_since = None, None, None
    emitted = 0
    for poll in range(polls):
        snap = observer.observe()
        sig = signature(snap)
        now = monotonic()
        if last_sig is None or sig != last_sig:
            snap['event'] = 'snapshot' if last_sig is None else 'change'
            text = json.dumps(snap, indent=2 if polls == 1 else None, sort_keys=False) if as_json else render_text(snap)
            print(text, file=out, flush=True)
            last_sig, last_emit, unchanged_since = sig, now, snap['observed_utc']
            emitted += 1
        elif quiet_interval and now - last_emit >= quiet_interval:
            brief = dict(schema=SCHEMA, event='unchanged', observed_utc=snap['observed_utc'],
                         unchanged_since_utc=unchanged_since, state=snap['campaign']['state'],
                         progress_observed_in_session=snap['progress']['observed_in_session'],
                         next_check=snap['next_check'])
            if as_json:
                print(json.dumps(brief), file=out, flush=True)
            else:
                print('%s  no meaningful change since %s; state %s; last advance %s. NEXT CHECK [%s]: %s' % (
                    brief['observed_utc'], unchanged_since, brief['state'],
                    brief['progress_observed_in_session'].get('last_advance_utc', 'not observed'),
                    brief['next_check']['code'], brief['next_check']['text']), file=out, flush=True)
            last_emit = now
        if poll + 1 >= polls or (max_seconds is not None and now - started + interval > max_seconds):
            break
        sleep(interval)
    return emitted


def parse_arguments(argv):
    parser = argparse.ArgumentParser(
        description='Read-only monitor for resilient training campaigns. It never launches, signals, '
                    'repairs or compacts anything and writes no files.')
    where = parser.add_mutually_exclusive_group(required=True)
    where.add_argument('--campaign', type=Path, help='campaign directory (contains journal.jsonl, status.json)')
    where.add_argument('--latest', action='store_true',
                       help='newest resilient-* campaign under the configured runs root (tools/ach_data_paths.py)')
    parser.add_argument('--runs-root', type=Path, help='override the runs root used by --latest')
    parser.add_argument('--json', action='store_true', help='JSON output (one object per emission)')
    parser.add_argument('--polls', type=int, default=1, help='snapshots to take, 1 = single snapshot (default)')
    parser.add_argument('--interval', type=float, default=30.0, help='seconds between polls (>= 1)')
    parser.add_argument('--max-seconds', type=float, help='stop polling after about this many seconds')
    parser.add_argument('--quiet-interval', type=float, default=0.0,
                        help='when polling, print a one-line unchanged notice at most this often (0 = silent)')
    args = parser.parse_args(argv)
    if not 1 <= args.polls <= 100000:
        parser.error('--polls must be between 1 and 100000')
    if args.polls > 1 and not 1 <= args.interval <= 86400:
        parser.error('--interval must be between 1 and 86400 seconds')
    if args.max_seconds is not None and not 0 < args.max_seconds <= 7 * 86400:
        parser.error('--max-seconds must be between 0 and 604800')
    if not 0 <= args.quiet_interval <= 7 * 86400:
        parser.error('--quiet-interval must be between 0 and 604800')
    return args


def main(argv=None, out=None, err=None):
    args = parse_arguments(argv)
    err = err or sys.stderr
    if args.latest:
        root = args.runs_root or storage_module().runs_root()
        found = campaign_candidates(root)
        if not found:
            print('no resilient-* campaign with resilient-manifest.json under %s' % root, file=err)
            return 2
        campaign = found[0]
    else:
        campaign = args.campaign
    if not Path(campaign).is_dir():
        print('campaign directory not found: %s' % campaign, file=err)
        return 2
    run(Observer(campaign), polls=args.polls, interval=args.interval, max_seconds=args.max_seconds,
        quiet_interval=args.quiet_interval, as_json=args.json, out=out)
    return 0


if __name__ == '__main__':
    raise SystemExit(main())
