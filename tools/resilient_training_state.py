"""Single-writer, append-only recovery authority for fresh resilient campaigns."""
from __future__ import annotations

import copy
import hashlib
import json
import os
from pathlib import Path
import sys

from overnight_fixed_training import persist, stamp


def encoded(value):
    return json.dumps(value, sort_keys=True, separators=(',', ':'), allow_nan=False).encode()


class OutputLock:
    def __init__(self, path):
        self.file = Path(path).open('a+b')
        try:
            if self.file.seek(0, 2) == 0:
                self.file.write(b'\0')
                self.file.flush()
            self.file.seek(0)
            if sys.platform == 'win32':
                import msvcrt
                msvcrt.locking(self.file.fileno(), msvcrt.LK_NBLCK, 1)
            else:
                import fcntl
                fcntl.flock(self.file.fileno(), fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BaseException:
            self.file.close()
            raise

    def close(self):
        self.file.close()

    def __enter__(self):
        return self

    def __exit__(self, *_):
        self.close()


class Journal:
    """Caller holds scheduler.lock. Incomplete appends fail closed, without repair."""
    def __init__(self, root):
        self.path = Path(root)/'journal.jsonl'
        self.previous = '0'*64
        self.sequence = 0
        self.state = None
        if self.path.exists():
            with self.path.open('rb') as stream:
                for data in stream:
                    try:
                        if not data.endswith(b'\n'):
                            raise ValueError('torn append')
                        row = json.loads(data)
                        digest = row.pop('sha256')
                        if (hashlib.sha256(encoded(row)).hexdigest() != digest
                                or row['previous'] != self.previous
                                or row['sequence'] != self.sequence + 1):
                            raise ValueError('invalid chain')
                        self._counters(row['state'])
                        self.previous, self.sequence = digest, row['sequence']
                        self.state = row['state']
                    except (KeyError, TypeError, ValueError) as error:
                        raise ValueError('ambiguous recovery journal; preserve and inspect') from error

    def _counters(self, value):
        for name in ('attempts', 'episodes', 'training_attempts', 'training_episodes'):
            number = value.get(name, 0)
            if type(number) is not int or number < 0:
                raise ValueError('invalid journal counter')
            if self.state and number < self.state.get(name, 0):
                raise ValueError('journal counters decreased')

    def commit(self, value, event, **fields):
        self._counters(value)
        row = dict(sequence=self.sequence+1, previous=self.previous,
                   event=event, utc=stamp(), fields=fields, state=value)
        digest = hashlib.sha256(encoded(row)).hexdigest()
        row['sha256'] = digest
        with self.path.open('ab') as stream:
            stream.write(encoded(row)+b'\n')
            stream.flush()
            os.fsync(stream.fileno())
        self.previous, self.sequence = digest, self.sequence+1
        self.state = copy.deepcopy(value)


def reserve(value, job, limits):
    """Mutate only after every limit passes; caller journals before Popen."""
    episodes = job['episodes']
    if type(episodes) is not int or episodes < 1 or job['kind'] not in ('train', 'final'):
        raise ValueError('invalid charge')
    if not isinstance(job['id'], str) or job['id'] <= value.get('last_attempt_id', ''):
        raise ValueError('native attempt identities must increase strictly')
    updates = dict(attempts=value.get('attempts', 0)+1,
                   episodes=value.get('episodes', 0)+episodes)
    if job['kind'] == 'train':
        updates.update(training_attempts=value.get('training_attempts', 0)+1,
                       training_episodes=value.get('training_episodes', 0)+episodes)
    if any(number > limits.get(name, float('inf')) for name, number in updates.items()):
        raise ValueError('prospective native budget exhausted')
    value.update(updates)
    value['last_attempt_id'] = job['id']
    value.setdefault('pending', {})[job['id']] = copy.deepcopy(job)
