"""Pin the old Scout 2 rejection without inventing a collision cause."""
import hashlib
import json
from pathlib import Path


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def main():
    root = Path('E:/ach/runs/hierarchical-strategy-multiregime-20261204/scout-iteration-2/native')
    result = root / ('scout2-fortified_front-02/matrix/scout2-fortified_front-02/'
                     'apply_pressure/native/result.json')
    raw = json.loads(result.read_bytes())
    side = next(row for row in raw['sides'] if row['side'] == 0)
    job = next(row for row in side['jobs'] if row['job'] == 22)
    events = [row['event'] for row in raw['events'] if row['side'] == 0 and row['event']['job'] == 22]
    decisions = [row for row in side['economic_decisions'] if row.get('job') == 22]
    if (raw['rejected_actions'] != 1 or job['state'] != 'rejected' or job['definition'] != 'armmex'
            or job['requested_position'] != {'x': 1408.0, 'z': 1440.0}
            or not any(row['tick'] == 7632 and row['kind'] == 'rejected' for row in events)
            or not any(row['tick'] == 7631 and row['decision'] == 'site admission: EscortedClear'
                       for row in decisions)):
        raise ValueError('old rejection differs from the pinned event record')
    replay = result.parent / 'replay.json'
    if replay.exists():
        raise ValueError('replay exists and requires a separate collision investigation')
    receipt = {'result': str(result), 'result_sha256': sha(result), 'job': job,
               'events': events, 'site_decisions': decisions,
               'cause': 'unknown: saved event has no placement reason or replay',
               'schema2_reproduction': False, 'native_games': 0, 'sealed_calls': 0}
    target = Path('E:/ach/runs/hierarchical-strategy-v3-20261206/prior-placement-rejection-v1.json')
    with target.open('x', encoding='utf-8') as stream:
        json.dump(receipt, stream, indent=2)
    print('Pinned old rejection; the saved evidence does not identify its cause.')


if __name__ == '__main__':
    main()
