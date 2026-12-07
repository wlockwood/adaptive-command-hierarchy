"""Resolve oversized replay exceptions in relocated historical caches."""
import hashlib
import json
from pathlib import Path
import re
import sqlite3

from tools.audit_strategy_v3_7z_archives import large_replay_identity
from tools.audit_strategy_v3_all_replays import legacy_replay_dimensions
from tools.audit_strategy_v3_case_archives import file_sha
from tools.audit_strategy_v3_large_replays import location_signature, targets


def main():
    out = Path('E:/ach/runs/hierarchical-strategy-v3-20261206')
    receipt = out / 'review-cache-discovery-v1.json'; review = json.loads(receipt.read_bytes())
    database = out / 'review-cache-discovery-v1.sqlite'; db_hash = file_sha(database)
    db = sqlite3.connect(f'file:{database.as_posix()}?mode=ro', uri=True)
    rows = db.execute('SELECT path,sha256,base,error FROM files WHERE error IS NOT NULL').fetchall()
    if {name for name, *_ in rows} != set(review['errors']):
        raise ValueError('review receipt and database errors differ')
    locations = targets(out); dimensions = {(w, d) for w, d, _ in locations}
    resolved, unresolved, pins = {}, {}, {}
    for name, digest, base_text, error_text in rows:
        try:
            path = Path(name); errors = json.loads(error_text); base = json.loads(base_text) if base_text else {}
            if (path.name.casefold() != 'replay.json' or errors != ['oversize JSON requires semantic audit', None, None]
                    or base.get('seed_hits') or file_sha(path) != digest):
                raise ValueError('not a verified oversized replay or contains a scout seed')
            with path.open('rb') as stream:
                head = stream.read(8 * 1024 * 1024)
                stream.seek(max(0, path.stat().st_size - 2 * 1024 * 1024)); tail = stream.read()
            kind, identity = large_replay_identity(head, tail)
            if kind == 'compiled':
                if location_signature(identity) in locations:
                    raise ValueError('replay layout needs full comparison')
            else:
                manifest = path.parent / 'manifest.json'; value = json.loads(manifest.read_bytes())
                legacy_replay_dimensions(identity, value, dimensions); pins[str(manifest)] = file_sha(manifest)
            resolved[name] = {'sha256': digest, 'kind': kind}
        except Exception as exc:
            unresolved[name] = str(exc)
    db.close()
    if file_sha(database) != db_hash:
        raise ValueError('review discovery database changed')
    result = {'review_receipt_sha256': file_sha(receipt), 'database_sha256': db_hash,
              'resolved': resolved, 'unresolved': unresolved, 'companion_pins': pins,
              'inventory_complete': False}
    with (out / 'review-cache-replay-audit-v1.json').open('x', encoding='utf-8') as stream:
        json.dump(result, stream, indent=2)
    print('Review replay audit:', len(resolved), 'resolved;', len(unresolved), 'unresolved', flush=True)


if __name__ == '__main__':
    main()
