"""Check retained-work inventories for file additions, removals and changes."""
import json
import os
from pathlib import Path
import sqlite3

from tools.audit_strategy_v3_case_archives import file_sha
from tools.strategy_v3_discover_json import reparse


def main():
    out = Path('E:/ach/runs/hierarchical-strategy-v3-20261206')
    review = json.loads((out / 'review-cache-discovery-v1.json').read_bytes())
    sources = {
        'cargo-cache': ['E:/ach/cache/cargo/ach/target'],
        'worktree-history': ['E:/ach/worktrees', 'E:/ach/history', 'E:/ach/migration', 'E:/ach/profiles'],
        'nested-target': ['E:/ach/cache/cargo/ach/target/argon-optional/commit-export/target',
                          'E:/ach/worktrees/squad-deferred-runtime-20261128/target'],
        'review-target': review['skipped_paths'],
        'review-cache': ['E:/ach/cache/agents'],
    }
    result = {}
    def onerror(exc): raise exc
    for name, roots in sources.items():
        database = out / (name + '-discovery-v1.sqlite'); before = file_sha(database)
        db = sqlite3.connect(f'file:{database.as_posix()}?mode=ro', uri=True)
        known = {path: (size, mtime) for path, size, mtime in db.execute('SELECT path,size,mtime FROM files')}
        seen, added, changed, skipped = set(), [], [], []
        for root in roots:
            for directory, children, names in os.walk(root, followlinks=False, onerror=onerror):
                parent = Path(directory); kept = []
                for child in children:
                    path = parent / child
                    if child in ('.git', 'target') or reparse(path):
                        skipped.append(str(path)); continue
                    kept.append(child)
                children[:] = kept
                for child in names:
                    if not child.lower().endswith('.json'): continue
                    path = parent / child
                    if reparse(path): skipped.append(str(path)); continue
                    text = str(path); stat = path.stat(); seen.add(text)
                    actual = (stat.st_size, stat.st_mtime_ns)
                    if text not in known: added.append(text)
                    elif actual != known[text]: changed.append(text)
        db.close()
        if file_sha(database) != before: raise ValueError('cache database changed')
        prior = json.loads((out / (name + '-discovery-v1.json')).read_bytes())
        result[name] = {'database_sha256': before, 'paths_checked': len(seen), 'added': sorted(added),
                        'changed': sorted(changed), 'removed': sorted(set(known) - seen),
                        'skipped_paths_match': sorted(skipped) == prior['skipped_paths']}
        print(name, len(seen), 'files;', len(added), 'added;', len(changed), 'changed;',
              len(result[name]['removed']), 'removed', flush=True)
    receipt = {'inventories': result, 'inventory_complete': False,
               'limitation': 'Size and modification times detect routine changes, not adversarial replacement.'}
    with (out / 'cache-snapshot-check-v1.json').open('x', encoding='utf-8') as stream:
        json.dump(receipt, stream, indent=2)


if __name__ == '__main__':
    main()
