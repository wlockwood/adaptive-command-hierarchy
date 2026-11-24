"""Single-writer campaign state: hash-chained fsynced journal, durable precharge, terminal accounting.

Reuses the reviewed `resilient_training_state` Journal (checksummed append-only
rows, torn appends fail closed, counters may never decrease), its OutputLock and
its strictly increasing prospective `reserve`. There is no resume: an existing
journal refuses the run, because automatic retry/adoption of spent attempts is
forbidden.
"""
import threading
import time
from collections import Counter
from pathlib import Path

from .util import Refused, need, publish, write_new


class AlreadyStopped(Refused):
    """Another worker already stopped the campaign; this slot was never charged."""


class PrechargeFailed(Refused):
    """The durable precharge could not be committed. The attempt stays spent; nothing launched."""


class Store:
    def __init__(self, root, contract, contract_sha, wall=time.time):
        from resilient_training_state import Journal, OutputLock
        self.root = Path(root)
        self.contract = contract
        self.wall = wall
        self.lock = threading.RLock()
        need(not (self.root / 'journal.jsonl').exists() and not (self.root / 'terminal.json').exists(),
             'existing journal/terminal: automatic resume, retry or adoption is forbidden; prepare a new campaign')
        self.output_lock = OutputLock(self.root / 'scheduler.lock')
        try:
            self.journal = Journal(self.root)
        except BaseException:
            self.output_lock.close()
            raise
        slots = contract['schedule']
        train = sum(1 for s in slots if s['role'] == 'train')
        self.limits = dict(attempts=len(slots), episodes=len(slots), training_attempts=train, training_episodes=train)
        self.slots = {s['id']: s for s in slots}
        self.state = dict(attempts=0, episodes=0, training_attempts=0, training_episodes=0, last_attempt_id='', pending={},
                          phase='created', stop=None, contract_sha256=contract_sha,
                          slots={s['id']: 'pending' for s in slots}, accepted_order=[],
                          optimizer=dict(status='not_reserved', checkpoint=None, actor=None, update_index=0,
                                         reserved=0, completed=0, failed=0, operations=[]),
                          compaction=dict(compacted=0, raw_retained=0, raw_holds=0, bytes_discarded=0),
                          candidate=None, status_errors=0)
        self.commit('campaign_created', contract_sha256=contract_sha, mode=contract['mode'])

    # ------------------------------------------------------------ commits
    def commit(self, event, **fields):
        """Append one whole-state row (fsynced). The row is the atomic unit; there is no partial state."""
        with self.lock:
            path = self.root / 'journal.jsonl'
            if event != 'terminal' and path.exists():
                need(path.stat().st_size <= self.contract['limits']['ledger_bytes'] - 16384, 'ledger byte cap/terminal reserve')
            self.journal.commit(self.state, event, **fields)
            try:
                publish(self.root / 'status.json', dict(event=event, **self.summary()))
            except OSError:
                self.state['status_errors'] += 1  # informational file only; the journal is the authority

    def summary(self):
        s = self.state
        return dict(phase=s['phase'], stop=s['stop'], attempts=s['attempts'], accepted=len(s['accepted_order']),
                    optimizer=s['optimizer']['status'], update_index=s['optimizer']['update_index'])

    def set_phase(self, phase, **fields):
        with self.lock:
            self.state['phase'] = phase
            self.commit('phase', phase=phase, **fields)

    def stop(self, reason, **fields):
        """Record the FIRST stop reason; later failures only mark their own slots."""
        with self.lock:
            if self.state['stop'] is None:
                self.state['stop'] = reason
                try:
                    self.commit('stop', reason=reason, **fields)
                except BaseException:
                    pass  # terminal accounting is built from memory and written separately
            return self.state['stop']

    @property
    def stopped(self):
        return self.state['stop'] is not None

    # ---------------------------------------------------------- precharge
    def precharge(self, slot, wall_deadline, payload):
        """Charge, then make the charge durable, THEN re-check the cutoff. Returns 'launch' or
        'not_started_deadline'. A cutoff crossed while the durable write ran leaves the attempt
        spent (no refund) and launches nothing."""
        from resilient_training_state import reserve
        with self.lock:
            if self.state['stop'] is not None:
                raise AlreadyStopped('campaign already stopped; no further launch')
            need(self.state['slots'][slot['id']] == 'pending', 'slot already charged: no automatic retry')
            job = dict(id=slot['id'], kind='train' if slot['role'] == 'train' else 'final', episodes=1, phase=slot['phase'])
            try:
                reserve(self.state, job, self.limits)
            except ValueError as error:
                raise Refused(str(error)) from error
            self.state['slots'][slot['id']] = 'charged'
            try:
                write_new(Path(payload['directory']) / 'precharge.json', dict(slot=slot, no_refund=True, **payload['record']))
                self.commit('native_precharge', slot=slot['id'], phase=slot['phase'])
            except BaseException as error:
                self.state['slots'][slot['id']] = 'charged_precharge_uncommitted'
                raise PrechargeFailed('durable precharge failed (attempt remains spent): ' + repr(error)[:300]) from error
            if self.wall() >= wall_deadline:
                self.mark(slot['id'], 'not_started_deadline', started=False)
                return 'not_started_deadline'
            return 'launch'

    def mark(self, slot_id, status, **fields):
        with self.lock:
            self.state['slots'][slot_id] = status
            self.state['pending'].pop(slot_id, None)
            if status == 'accepted':
                self.state['accepted_order'].append(slot_id)
            self.commit('slot_' + status, slot=slot_id, **fields)

    # ------------------------------------------------------- accounting
    def accounting(self):
        with self.lock:
            counts = Counter(self.state['slots'].values())
            total = len(self.state['slots'])
            charged = self.state['attempts']
            accepted = counts['accepted']
            return dict(scheduled=total, charged=charged, accepted=accepted, spent_not_accepted=charged - accepted,
                        not_started_deadline=counts['not_started_deadline'], retired_unlaunched=counts['pending'] + counts['retired'],
                        by_status=dict(counts), refunds=0, retries=0,
                        optimizer=dict(self.state['optimizer']), compaction=dict(self.state['compaction']))

    def terminal(self, status, extra):
        """Retire everything unlaunched, write terminal.json (exclusive) and the final journal row."""
        with self.lock:
            for slot_id, value in self.state['slots'].items():
                if value == 'pending':
                    self.state['slots'][slot_id] = 'retired'
            account = self.accounting()
            if account['charged'] + account['retired_unlaunched'] != account['scheduled']:
                status = 'ACCOUNTING_INCONSISTENT:' + status
            result = dict(status=status, stop=self.state['stop'], accounting=account, promotion=False,
                          scope='Narrow fixed MEX/Power opening timing campaign; no broad LLT/finance or production claim.',
                          mode=self.contract['mode'], contract_sha256=self.state['contract_sha256'],
                          candidate=self.state['candidate'], **extra)
            if self.contract['mode'] == 'fake':
                result['evidence_class'] = 'FAKE_CHILDREN_NOT_EVIDENCE'
            write_new(self.root / 'terminal.json', result)
            self.state['phase'] = 'terminal'
            try:
                self.commit('terminal', status=status)
            except BaseException as error:
                result['terminal_journal_error'] = repr(error)[:300]
            return result

    def close(self):
        self.output_lock.close()
