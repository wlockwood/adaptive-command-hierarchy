"""Detect added, removed, or changed loose JSON since the discovery snapshot."""
import hashlib
import argparse
import json
import os
from pathlib import Path
import sqlite3

from tools.strategy_v3_discover_json import reparse
from tools.audit_strategy_v3_case_archives import file_sha


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--output', default='inventory-snapshot-check-v1.json')
    args = parser.parse_args()
    if Path(args.output).name != args.output or not args.output.endswith('.json'):
        raise ValueError('output must be a JSON filename in the run directory')
    root = Path('E:/ach/runs').resolve(); out = root / 'hierarchical-strategy-v3-20261206'
    source = out / 'other-manifest-discovery-v5.sqlite'; before = file_sha(source)
    db = sqlite3.connect(f'file:{source.as_posix()}?mode=ro', uri=True)
    known = {name: (size, mtime) for name, size, mtime in db.execute('SELECT path,size,mtime FROM files')}
    seen, added, changed, skipped = set(), [], [], []
    def onerror(exc):
        raise exc
    for directory, children, files in os.walk(root, followlinks=False, onerror=onerror):
        parent = Path(directory); kept = []
        for name in children:
            path = parent / name
            if path == out:
                continue
            if reparse(path):
                skipped.append(str(path)); continue
            kept.append(name)
        children[:] = kept
        for name in files:
            if not name.lower().endswith('.json'):
                continue
            path = parent / name
            if reparse(path):
                skipped.append(str(path)); continue
            text = str(path); stat = path.stat(); seen.add(text)
            actual = (stat.st_size, stat.st_mtime_ns)
            if text not in known:
                added.append(text)
            elif actual != known[text]:
                changed.append(text)
        if len(seen) and len(seen) % 100000 == 0:
            print('Checked', len(seen), 'snapshot paths', flush=True)
    db.close()
    if file_sha(source) != before:
        raise ValueError('source database changed during snapshot check')
    prior = json.loads((out / 'other-manifest-discovery-v5.json').read_bytes())
    result = {'source_sha256': before, 'paths_checked': len(seen), 'added': sorted(added),
              'changed': sorted(changed), 'removed': sorted(set(known) - seen),
              'reparse_paths': sorted(set(skipped)),
              'reparse_paths_match': sorted(set(skipped)) == prior['skipped_reparse_paths'],
              'inventory_complete': False,
              'limitation': 'Size and modification time detect routine changes; this is not a content rehash.'}
    with (out / args.output).open('x', encoding='utf-8') as stream:
        json.dump(result, stream, indent=2)
    print('Snapshot:', len(added), 'added,', len(changed), 'changed,', len(result['removed']), 'removed', flush=True)


if __name__ == '__main__':
    main()
