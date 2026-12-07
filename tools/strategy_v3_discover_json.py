"""Resumable metadata discovery for prior JSON files; never authorizes capture."""
from concurrent.futures import FIRST_COMPLETED, ThreadPoolExecutor, wait
import argparse
import hashlib
import json
import os
from pathlib import Path
import sqlite3


def inspect(path):
    try:
        data = Path(path).read_bytes()
        if b'"cases"' not in data:
            return None, None
        value = json.loads(data.decode('utf-8-sig'))
        if not isinstance(value, dict) or not isinstance(value.get('cases'), list):
            return None, None
        return {'sha256': hashlib.sha256(data).hexdigest(), 'case_count': len(value['cases']),
                'schema': str(value.get('schema', value.get('schema_version', 'unknown')))[:100]}, None
    except Exception as error:
        return None, str(error)


def reparse(path):
    return bool(getattr(os.lstat(path), 'st_file_attributes', 0) & 0x400)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--limit', type=int, default=0, help='diagnostic maximum; zero scans all files')
    args = parser.parse_args()
    if args.limit < 0:
        raise ValueError('negative discovery limit')
    root = Path('E:/ach/runs').resolve(); out = root / 'hierarchical-strategy-v3-20261206'
    metadata = out / 'prior-metadata-pins-v3.json'; metadata_bytes = metadata.read_bytes()
    known = {name.casefold() for name in json.loads(metadata_bytes)['pins']}
    db_path = out / ('other-manifest-discovery-benchmark.sqlite' if args.limit else 'other-manifest-discovery.sqlite')
    db = sqlite3.connect(db_path)
    db.execute('CREATE TABLE IF NOT EXISTS files (path TEXT PRIMARY KEY, size INTEGER, mtime INTEGER, candidate TEXT, error TEXT)')
    db.execute('CREATE TABLE IF NOT EXISTS metadata (key TEXT PRIMARY KEY, value TEXT)')
    fingerprint = hashlib.sha256(metadata_bytes).hexdigest()
    previous = db.execute("SELECT value FROM metadata WHERE key='metadata_sha256'").fetchone()
    if previous and previous[0] != fingerprint:
        raise ValueError('metadata pin snapshot changed; use a new discovery database')
    db.execute("INSERT OR REPLACE INTO metadata VALUES ('metadata_sha256', ?)", (fingerprint,))
    seen, skipped, count, pending = 0, [], 0, {}
    def consume(done):
        nonlocal count
        for future in done:
            path, size, mtime = pending.pop(future)
            candidate, error = future.result()
            db.execute('INSERT OR REPLACE INTO files VALUES (?, ?, ?, ?, ?)',
                       (path, size, mtime, json.dumps(candidate) if candidate is not None else None, error))
            count += 1
            if count % 2000 == 0:
                db.commit()
            if count % 20000 == 0:
                print('Inspected', count, 'new or changed JSON files', flush=True)
    with ThreadPoolExecutor(max_workers=4) as pool:
        for directory, children, files in os.walk(root, followlinks=False):
            parent = Path(directory); retained = []
            for name in children:
                path = parent / name
                if path == out:
                    continue
                if reparse(path):
                    skipped.append(str(path)); continue
                retained.append(name)
            children[:] = retained
            for name in files:
                if not name.lower().endswith('.json'):
                    continue
                path = parent / name; path_text = str(path)
                if path_text.casefold() in known:
                    continue
                if reparse(path):
                    skipped.append(path_text); continue
                stat = path.stat(); seen += 1
                old = db.execute('SELECT size, mtime FROM files WHERE path=?', (path_text,)).fetchone()
                if old is None or old != (stat.st_size, stat.st_mtime_ns):
                    pending[pool.submit(inspect, path_text)] = (path_text, stat.st_size, stat.st_mtime_ns)
                if len(pending) >= 256:
                    done, _ = wait(pending, return_when=FIRST_COMPLETED); consume(done)
                if args.limit and seen >= args.limit:
                    break
            if args.limit and seen >= args.limit:
                break
        while pending:
            done, _ = wait(pending, return_when=FIRST_COMPLETED); consume(done)
    db.commit()
    summary = {'seen': seen, 'examined_new_or_changed': count,
               'candidates': db.execute('SELECT count(*) FROM files WHERE candidate IS NOT NULL').fetchone()[0],
               'failures': db.execute('SELECT count(*) FROM files WHERE error IS NOT NULL').fetchone()[0],
               'skipped_reparse_paths': sorted(set(skipped)), 'limited': bool(args.limit),
               'inventory_complete': False}
    target = out / ('other-manifest-benchmark.json' if args.limit else 'other-manifest-discovery-v2.json')
    target.write_text(json.dumps(summary, indent=2), encoding='utf-8')
    print(json.dumps(summary), flush=True)
    db.close()


if __name__ == '__main__':
    main()
