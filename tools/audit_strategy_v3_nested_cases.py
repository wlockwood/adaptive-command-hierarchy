"""Find nested case lists missed by the historical root-only JSON scan."""
from concurrent.futures import ThreadPoolExecutor, wait, FIRST_COMPLETED
import hashlib
import json
from pathlib import Path
import sqlite3

from tools.audit_strategy_v3_case_archives import file_sha

MAX_PARSE = 8 * 1024 * 1024
FIELDS = {'map', 'map_path', 'map_file', 'scenario', 'scenario_path', 'source_study', 'file'}


def inspect(name, size, mtime):
    try:
        path = Path(name); before = path.stat()
        if (before.st_size, before.st_mtime_ns) != (size, mtime):
            raise ValueError('file changed after original discovery')
        with path.open('rb') as stream:
            data = stream.read(MAX_PARSE + 1)
        if len(data) > MAX_PARSE:
            # The original complete streaming pass already flags oversized
            # files containing cases or escaped JSON keys for separate audit.
            return None, None
        if b'"cases"' not in data and b'\\u' not in data:
            return None, None
        value = json.loads(data.decode('utf-8-sig')); stack = [value]; total = 0; refs = []
        while stack:
            item = stack.pop()
            if isinstance(item, dict):
                if isinstance(item.get('cases'), list):
                    total += len(item['cases'])
                for key, child in item.items():
                    if key in FIELDS and isinstance(child, str) and child.lower().endswith(('.json', '.zip', '.7z')):
                        refs.append({'field': key, 'reference': child})
                    if isinstance(child, (dict, list)):
                        stack.append(child)
            elif isinstance(item, list):
                stack.extend(item)
        after = path.stat()
        if (after.st_size, after.st_mtime_ns) != (size, mtime):
            raise ValueError('file changed during nested scan')
        if not total:
            return None, None
        return {'sha256': hashlib.sha256(data).hexdigest(), 'nested_cases': total, 'references': refs}, None
    except Exception as exc:
        return None, str(exc)


def main():
    out = Path('E:/ach/runs/hierarchical-strategy-v3-20261206')
    source = out / 'other-manifest-discovery-v5.sqlite'; source_sha = file_sha(source)
    old = sqlite3.connect(f'file:{source.as_posix()}?mode=ro', uri=True)
    db = sqlite3.connect(out / 'nested-case-discovery-v1.sqlite')
    db.execute('CREATE TABLE IF NOT EXISTS files(path TEXT PRIMARY KEY, result TEXT, error TEXT)')
    db.execute('CREATE TABLE IF NOT EXISTS metadata(key TEXT PRIMARY KEY, value TEXT)')
    for key, value in [('source_sha256', source_sha), ('code_sha256', file_sha(Path(__file__)) )]:
        prev = db.execute('SELECT value FROM metadata WHERE key=?', (key,)).fetchone()
        if prev and prev[0] != value:
            raise ValueError('nested discovery source or code changed')
        db.execute('INSERT OR REPLACE INTO metadata VALUES (?, ?)', (key, value))
    count = 0; pending = {}
    def consume(done):
        nonlocal count
        for future in done:
            name = pending.pop(future); result, error = future.result()
            db.execute('INSERT INTO files VALUES (?, ?, ?)',
                       (name, json.dumps(result) if result is not None else None, error))
            count += 1
            if count % 2000 == 0: db.commit()
            if count % 20000 == 0: print('Nested-case scan:', count, 'files', flush=True)
    with ThreadPoolExecutor(max_workers=4) as pool:
        for name, size, mtime, candidate in old.execute('SELECT path,size,mtime,candidate FROM files WHERE error IS NULL'):
            if candidate is not None and json.loads(candidate)['case_count'] is not None:
                continue  # Already traversed by the reference audit.
            if db.execute('SELECT 1 FROM files WHERE path=?', (name,)).fetchone():
                continue
            pending[pool.submit(inspect, name, size, mtime)] = name
            if len(pending) >= 256:
                done, _ = wait(pending, return_when=FIRST_COMPLETED); consume(done)
        while pending:
            done, _ = wait(pending, return_when=FIRST_COMPLETED); consume(done)
    db.commit(); old.close()
    if file_sha(source) != source_sha:
        raise ValueError('original discovery database changed')
    result = {'files': db.execute('SELECT count(*) FROM files').fetchone()[0],
              'candidates': dict(db.execute('SELECT path,result FROM files WHERE result IS NOT NULL')),
              'errors': dict(db.execute('SELECT path,error FROM files WHERE error IS NOT NULL')),
              'source_sha256': source_sha, 'inventory_complete': False}
    result['candidates'] = {key: json.loads(value) for key, value in result['candidates'].items()}
    db.close()
    with (out / 'nested-case-discovery-v1.json').open('x', encoding='utf-8') as stream:
        json.dump(result, stream, indent=2)
    print('Nested discovery complete:', result['files'], 'files,', len(result['candidates']),
          'candidate documents,', len(result['errors']), 'errors', flush=True)


if __name__ == '__main__':
    main()
