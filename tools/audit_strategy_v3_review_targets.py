"""Discover historical inputs retained in the review-worktree build targets."""
from concurrent.futures import FIRST_COMPLETED, ThreadPoolExecutor, wait
import hashlib
import itertools
import json
import os
from pathlib import Path
import re
import sqlite3

from tools.audit_strategy_v3_case_archives import file_sha
from tools.audit_strategy_v3_large_replays import targets
from tools.audit_strategy_v3_legacy_maps import inspect as legacy_inspect
from tools.audit_strategy_v3_nested_cases import inspect as nested_inspect
from tools.strategy_v3_discover_json import inspect, reparse


def main():
    out = Path('E:/ach/runs/hierarchical-strategy-v3-20261206')
    preflight = out / 'scout-layout-preflight-v1.json'; raw = preflight.read_bytes()
    rows = json.loads(raw)['cases']; values = [str(row['seed']).encode() for row in rows]
    pattern = re.compile(rb'(?<![0-9])(?:' + b'|'.join(values) + rb')(?![0-9])')
    prefix = os.path.commonprefix(values); layouts = {row['structural_geometry_sha256'] for row in rows}
    dimensions = {(width, depth) for width, depth, _ in targets(out)}
    db = sqlite3.connect(out / 'review-target-discovery-v1.sqlite')
    db.execute('CREATE TABLE IF NOT EXISTS files(path TEXT PRIMARY KEY,size INTEGER,mtime INTEGER,sha256 TEXT,base TEXT,nested TEXT,legacy TEXT,error TEXT)')
    db.execute('CREATE TABLE IF NOT EXISTS metadata(key TEXT PRIMARY KEY,value TEXT)')
    for key, value in [('preflight_sha256', hashlib.sha256(raw).hexdigest()),
                       ('code_sha256', file_sha(Path(__file__)) )]:
        old = db.execute('SELECT value FROM metadata WHERE key=?', (key,)).fetchone()
        if old and old[0] != value: raise ValueError('review target discovery inputs changed')
        db.execute('INSERT OR REPLACE INTO metadata VALUES (?, ?)', (key, value))
    def examine(name, size, mtime):
        base, error = inspect(name, pattern, layouts, prefix)
        digest, matches, legacy_error = legacy_inspect(name, size, mtime, dimensions)
        nested, nested_error = nested_inspect(name, size, mtime)
        if base is not None and digest != base['sha256']:
            error = 'input changed between discovery passes'
        if nested is not None and digest != nested['sha256']:
            error = 'input changed between nested and legacy passes'
        return digest, base, nested, matches, [error, legacy_error, nested_error] if any((error, legacy_error, nested_error)) else None
    pending, skipped, count = {}, [], 0
    def consume(done):
        nonlocal count
        for future in done:
            name, size, mtime = pending.pop(future)
            digest, base, nested, matches, error = future.result()
            db.execute('INSERT OR REPLACE INTO files VALUES (?,?,?,?,?,?,?,?)',
                       (name, size, mtime, digest, json.dumps(base) if base is not None else None,
                        json.dumps(nested) if nested is not None else None, json.dumps(matches),
                        json.dumps(error) if error else None))
            count += 1
            if count % 1000 == 0: db.commit()
            if count % 10000 == 0: print('Review-target scan:', count, 'files', flush=True)
    def onerror(exc): raise exc
    with ThreadPoolExecutor(max_workers=4) as pool:
        for directory, children, names in itertools.chain.from_iterable(os.walk(root, followlinks=False, onerror=onerror) for root in ('E:\\ach\\cache\\agents\\ach-review\\ach-1048-aperture53-rebuilt2-20261118\\target', 'E:\\ach\\cache\\agents\\ach-review\\ach-1048-consumed2160-native-20261118\\target', 'E:\\ach\\cache\\agents\\ach-review\\ach-1048-consumed2160-native-v2-20261118\\target', 'E:\\ach\\cache\\agents\\ach-review\\ach-1048-peer-hold53-native-20261118\\target', 'E:\\ach\\cache\\agents\\ach-review\\ach-1048-slot1-routes-20261119\\target', 'E:\\ach\\cache\\agents\\ach-review\\ach-1320-feedback-check\\target', 'E:\\ach\\cache\\agents\\ach-review\\ach-1322-launch-overlay\\target', 'E:\\ach\\cache\\agents\\ach-review\\frozen-board-pursuit-v1\\target', 'E:\\ach\\cache\\agents\\ach-review\\frozen-board-pursuit-v2\\target', 'E:\\ach\\cache\\agents\\ach-review\\frozen-board-pursuit-v3\\target', 'E:\\ach\\cache\\agents\\ach-review\\frozen-board-pursuit-v4\\target', 'E:\\ach\\cache\\agents\\ach-review\\remediation-20261122\\target', 'E:\\ach\\cache\\agents\\ach-review\\terrain-ray-investigation\\target', 'E:\\ach\\cache\\agents\\ach-review\\unblock-20261113-v1\\frozen-build-v2\\target')):
            parent = Path(directory); kept = []
            for name in children:
                path = parent / name
                if name in ('.git', 'target') or reparse(path):
                    skipped.append(str(path)); continue
                kept.append(name)
            children[:] = kept
            for name in names:
                if not name.lower().endswith('.json'): continue
                path = parent / name
                if reparse(path): skipped.append(str(path)); continue
                stat = path.stat(); key = str(path)
                existing = db.execute('SELECT size,mtime FROM files WHERE path=?', (key,)).fetchone()
                if existing == (stat.st_size, stat.st_mtime_ns): continue
                pending[pool.submit(examine, key, stat.st_size, stat.st_mtime_ns)] = (key, stat.st_size, stat.st_mtime_ns)
                if len(pending) >= 256:
                    done, _ = wait(pending, return_when=FIRST_COMPLETED); consume(done)
        while pending:
            done, _ = wait(pending, return_when=FIRST_COMPLETED); consume(done)
    db.commit()
    if preflight.read_bytes() != raw: raise ValueError('scout preflight changed')
    result = {'files': db.execute('SELECT count(*) FROM files').fetchone()[0],
              'candidates': {name: {'base': json.loads(base) if base else None,
                                    'nested': json.loads(nested) if nested else None,
                                    'legacy': json.loads(legacy)}
                             for name, base, nested, legacy in db.execute(
                                 "SELECT path,base,nested,legacy FROM files WHERE base IS NOT NULL OR nested IS NOT NULL OR legacy != '[]'")},
              'errors': dict(db.execute('SELECT path,error FROM files WHERE error IS NOT NULL')),
              'skipped_paths': sorted(skipped), 'preflight_sha256': hashlib.sha256(raw).hexdigest(),
              'inventory_complete': False}
    db.close()
    with (out / 'review-target-discovery-v1.json').open('x', encoding='utf-8') as stream:
        json.dump(result, stream, indent=2)
    print('Review target:', result['files'], 'files;', len(result['candidates']), 'candidates;', len(result['errors']), 'errors', flush=True)


if __name__ == '__main__':
    main()
