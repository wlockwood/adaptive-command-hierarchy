"""Find loose legacy-format maps that could overlap the v3 scout layouts."""
from concurrent.futures import FIRST_COMPLETED, ThreadPoolExecutor, wait
import hashlib
import json
import os
from pathlib import Path
import sqlite3

from tools.audit_strategy_v3_case_archives import file_sha
from tools.audit_strategy_v3_large_replays import targets
from tools.strategy_v3_legacy_map import find_matching_dimensions

LIMIT = 16 * 1024 * 1024


def inspect(path, size, mtime, dimensions, expected_hash=None):
    try:
        path = Path(path); before = path.stat()
        if (before.st_size, before.st_mtime_ns) != (size, mtime):
            raise ValueError('file changed after prior discovery')
        digest = hashlib.sha256(); flags = set(); carry = b''; collected = bytearray()
        with path.open('rb') as stream:
            for block in iter(lambda: stream.read(1024 * 1024), b''):
                digest.update(block); window = carry + block
                for token in (b'"map_size"', b'"metal_spots"', b'"terrain"', b'\\u'):
                    if token in window:
                        flags.add(token)
                carry = window[-128:]
                if len(collected) <= LIMIT:
                    collected.extend(block[:LIMIT + 1 - len(collected)])
        actual = digest.hexdigest(); after = path.stat()
        if (after.st_size, after.st_mtime_ns) != (size, mtime) or expected_hash and actual != expected_hash:
            raise ValueError('file changed during legacy-map audit')
        possible = b'\\u' in flags or {b'"map_size"', b'"metal_spots"', b'"terrain"'} <= flags
        if not possible:
            return actual, [], None
        if size > LIMIT:
            return actual, [], 'oversized file may contain a legacy map'
        value = json.loads(bytes(collected).decode('utf-8-sig'))
        matches = find_matching_dimensions(value, dimensions)
        return actual, sorted(matches), None
    except Exception as exc:
        return None, [], str(exc)


def main():
    out = Path('E:/ach/runs/hierarchical-strategy-v3-20261206'); preflight = out / 'scout-layout-preflight-v1.json'
    preflight_hash = hashlib.sha256(preflight.read_bytes()).hexdigest()
    dimensions = {(width, depth) for width, depth, _ in targets(out)}
    source = out / 'other-manifest-discovery-v5.sqlite'
    source_hash = file_sha(source)
    previous = sqlite3.connect(f'file:{source.as_posix()}?mode=ro', uri=True)
    output_db = out / 'legacy-map-discovery-v1.sqlite'; db = sqlite3.connect(output_db)
    db.execute('CREATE TABLE IF NOT EXISTS files (path TEXT PRIMARY KEY, size INTEGER, mtime INTEGER, sha256 TEXT, matches TEXT, error TEXT)')
    db.execute('CREATE TABLE IF NOT EXISTS metadata (key TEXT PRIMARY KEY, value TEXT)')
    for key, value in (('source_sha256', source_hash), ('preflight_sha256', preflight_hash),
                       ('code_sha256', hashlib.sha256(Path(__file__).read_bytes()).hexdigest())):
        old = db.execute('SELECT value FROM metadata WHERE key=?', (key,)).fetchone()
        if old and old[0] != value:
            raise ValueError('legacy discovery inputs changed; use a new database')
        db.execute('INSERT OR REPLACE INTO metadata VALUES (?, ?)', (key, value))
    pending, count = {}, 0
    def consume(done):
        nonlocal count
        for future in done:
            path, size, mtime = pending.pop(future); digest, matches, error = future.result()
            db.execute('INSERT OR REPLACE INTO files VALUES (?, ?, ?, ?, ?, ?)',
                       (path, size, mtime, digest, json.dumps(matches), error))
            count += 1
            if count % 2000 == 0:
                db.commit()
            if count % 20000 == 0:
                print('Checked', count, 'loose legacy-map candidates', flush=True)
    with ThreadPoolExecutor(max_workers=4) as pool:
        sources = [previous.execute('SELECT path, size, mtime FROM files')]
        external = {}
        for filename in ('shared-input-discovery-v1.json', 'minibar-junction-discovery-v1.json'):
            external.update(json.loads((out / filename).read_text())['pins'])
        sources.append(((name, Path(name).stat().st_size, Path(name).stat().st_mtime_ns) for name in external))
        for entries in sources:
            for path, size, mtime in entries:
                old = db.execute('SELECT size, mtime FROM files WHERE path=?', (path,)).fetchone()
                if old == (size, mtime):
                    continue
                pending[pool.submit(inspect, path, size, mtime, dimensions, external.get(path))] = (path, size, mtime)
                if len(pending) >= 256:
                    done, _ = wait(pending, return_when=FIRST_COMPLETED); consume(done)
        while pending:
            done, _ = wait(pending, return_when=FIRST_COMPLETED); consume(done)
    db.commit(); previous.close()
    if file_sha(source) != source_hash or hashlib.sha256(preflight.read_bytes()).hexdigest() != preflight_hash:
        raise ValueError('legacy discovery source changed')
    matches = {path: json.loads(value) for path, value in db.execute("SELECT path, matches FROM files WHERE matches != '[]'")}
    errors = dict(db.execute('SELECT path, error FROM files WHERE error IS NOT NULL'))
    total = db.execute('SELECT count(*) FROM files').fetchone()[0]
    db.close()
    result = {'files': total, 'matching_dimensions': matches, 'errors': errors,
              'source_sha256': source_hash, 'preflight_sha256': preflight_hash,
              'inventory_complete': False}
    with (out / 'legacy-map-discovery-v1.json').open('x', encoding='utf-8') as stream:
        json.dump(result, stream, indent=2)
    print('Legacy-map discovery:', total, 'files;', len(matches), 'dimension matches;', len(errors), 'unresolved', flush=True)


if __name__ == '__main__':
    main()
