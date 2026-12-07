"""Resumable metadata discovery for prior JSON files; never authorizes capture."""
from concurrent.futures import FIRST_COMPLETED, ThreadPoolExecutor, wait
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import sqlite3

from tools import strategy_v3_preregistration as prereg

geometry_identity = prereg.geometry_identity

MAX_PARSE_BYTES = 8 * 1024 * 1024


def inspect(path, seed_pattern, layout_targets, seed_prefix=b''):
    try:
        with Path(path).open('rb') as stream:
            data = stream.read(MAX_PARSE_BYTES + 1)
            if len(data) > MAX_PARSE_BYTES:
                # Bound memory while still examining the complete file for
                # target seeds and possible case/layout metadata. Files that
                # might contain relevant structures need a separate audit.
                digest = hashlib.sha256(); hits = set(); flags = set(); carry = b''
                while data:
                    digest.update(data); window = carry + data
                    if not seed_prefix or seed_prefix in window:
                        hits.update(int(match.group()) for match in seed_pattern.finditer(window))
                    for token in (b'"cases"', b'"width"', b'"depth"', b'"metal_nodes"', b'\\u'):
                        if token in window:
                            flags.add(token)
                    carry = window[-128:]
                    data = stream.read(1024 * 1024)
                possible = (b'"cases"' in flags or b'\\u' in flags
                            or {b'"width"', b'"depth"', b'"metal_nodes"'} <= flags)
                if possible:
                    return {'sha256': digest.hexdigest(), 'case_count': None, 'schema': 'oversize',
                            'seed_hits': sorted(hits), 'structural_hits': []}, 'oversize JSON requires semantic audit'
                if hits:
                    return {'sha256': digest.hexdigest(), 'case_count': None, 'schema': 'unknown',
                            'seed_hits': sorted(hits), 'structural_hits': []}, None
                return None, None
        seeds = (sorted({int(match.group()) for match in seed_pattern.finditer(data)})
                 if not seed_prefix or seed_prefix in data else [])
        may_have_layout = ((b'"width"' in data and b'"depth"' in data and b'"metal_nodes"' in data)
                           or b'\\u' in data)
        may_have_cases = b'"cases"' in data or b'\\u' in data
        if not seeds and not may_have_layout and not may_have_cases:
            return None, None
        value = json.loads(data.decode('utf-8-sig'))
        matches = set(); stack = [value] if may_have_layout else []
        while stack:
            item = stack.pop()
            if isinstance(item, dict):
                if all(key in item for key in ('width', 'depth', 'metal_nodes')):
                    geometry = geometry_identity(item)
                    if geometry in layout_targets:
                        matches.add(geometry)
                stack.extend(item.values())
            elif isinstance(item, list):
                stack.extend(item)
        cases = value.get('cases') if isinstance(value, dict) else None
        if not isinstance(cases, list) and not seeds and not matches:
            return None, None
        return {'sha256': hashlib.sha256(data).hexdigest(),
                'case_count': len(cases) if isinstance(cases, list) else None,
                'schema': str(value.get('schema', value.get('schema_version', 'unknown')))[:100]
                          if isinstance(value, dict) else 'unknown',
                'seed_hits': seeds, 'structural_hits': sorted(matches)}, None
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
    preflight = out / 'scout-layout-preflight-v1.json'; preflight_bytes = preflight.read_bytes()
    rows = json.loads(preflight_bytes)['cases']
    if len(rows) != 16 or len({row['seed'] for row in rows}) != 16:
        raise ValueError('invalid scout seed preflight')
    seed_values = [str(row['seed']).encode() for row in rows]
    seed_prefix = os.path.commonprefix(seed_values)
    seed_pattern = re.compile(rb'(?<![0-9])(?:' + b'|'.join(seed_values)
                              + rb')(?![0-9])')
    layout_targets = {row['structural_geometry_sha256'] for row in rows}
    db_path = out / ('other-manifest-discovery-v5-benchmark.sqlite' if args.limit else 'other-manifest-discovery-v5.sqlite')
    db = sqlite3.connect(db_path)
    db.execute('CREATE TABLE IF NOT EXISTS files (path TEXT PRIMARY KEY, size INTEGER, mtime INTEGER, candidate TEXT, error TEXT)')
    db.execute('CREATE TABLE IF NOT EXISTS metadata (key TEXT PRIMARY KEY, value TEXT)')
    fingerprint = hashlib.sha256(metadata_bytes).hexdigest()
    previous = db.execute("SELECT value FROM metadata WHERE key='metadata_sha256'").fetchone()
    if previous and previous[0] != fingerprint:
        raise ValueError('metadata pin snapshot changed; use a new discovery database')
    db.execute("INSERT OR REPLACE INTO metadata VALUES ('metadata_sha256', ?)", (fingerprint,))
    preflight_digest = hashlib.sha256(preflight_bytes).hexdigest()
    previous_preflight = db.execute("SELECT value FROM metadata WHERE key='preflight_sha256'").fetchone()
    if previous_preflight and previous_preflight[0] != preflight_digest:
        raise ValueError('scout preflight changed; use a new discovery database')
    db.execute("INSERT OR REPLACE INTO metadata VALUES ('preflight_sha256', ?)", (preflight_digest,))
    code_digest = hashlib.sha256(Path(__file__).read_bytes() + Path(prereg.__file__).read_bytes()).hexdigest()
    previous_code = db.execute("SELECT value FROM metadata WHERE key='code_sha256'").fetchone()
    if previous_code and previous_code[0] != code_digest:
        raise ValueError('discovery code changed; use a new discovery database')
    db.execute("INSERT OR REPLACE INTO metadata VALUES ('code_sha256', ?)", (code_digest,))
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
                if reparse(path):
                    skipped.append(path_text); continue
                stat = path.stat(); seen += 1
                old = db.execute('SELECT size, mtime FROM files WHERE path=?', (path_text,)).fetchone()
                if old is None or old != (stat.st_size, stat.st_mtime_ns):
                    pending[pool.submit(inspect, path_text, seed_pattern, layout_targets, seed_prefix)] = (path_text, stat.st_size, stat.st_mtime_ns)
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
    target = out / ('other-manifest-v5-benchmark.json' if args.limit else 'other-manifest-discovery-v5.json')
    target.write_text(json.dumps(summary, indent=2), encoding='utf-8')
    print(json.dumps(summary), flush=True)
    db.close()


if __name__ == '__main__':
    main()
