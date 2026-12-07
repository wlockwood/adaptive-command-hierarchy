"""Resolve nested case references through their original content hashes."""
import hashlib
import json
import ntpath
from pathlib import Path
import re
import sqlite3

from tools.audit_strategy_v3_case_archives import file_sha


def norm(value):
    return ntpath.normpath(str(value).replace('/', '\\')).casefold()


def objects(value):
    if isinstance(value, dict):
        yield value
        for child in value.values(): yield from objects(child)
    elif isinstance(value, list):
        for child in value: yield from objects(child)


def expected_hashes(value, field, reference):
    name = field.split('.', 1)[0]; wanted = norm(reference); found = set()
    for item in objects(value):
        item_path = item.get('path')
        if isinstance(item_path, str) and (norm(item_path) == wanted or norm(item_path).endswith('\\' + wanted)):
            digest = item.get('sha256')
            if isinstance(digest, str) and re.fullmatch('[a-fA-F0-9]{64}', digest): found.add(digest.lower())
        entry = item.get(name)
        if isinstance(entry, dict) and entry.get('path') == reference:
            digest = entry.get('sha256')
            if isinstance(digest, str) and re.fullmatch('[a-fA-F0-9]{64}', digest): found.add(digest.lower())
        if entry == reference:
            digest = item.get(name + '_sha256')
            if name == 'file' and not digest: digest = item.get('sha256')
            if isinstance(digest, str) and re.fullmatch('[a-fA-F0-9]{64}', digest): found.add(digest.lower())
        for key, digest in item.items():
            if (isinstance(key, str) and isinstance(digest, str) and re.fullmatch('[a-fA-F0-9]{64}', digest)
                    and (norm(key) == wanted or norm(key).endswith('\\' + wanted))):
                found.add(digest.lower())
    return found


def main():
    out = Path('E:/ach/runs/hierarchical-strategy-v3-20261206')
    source = out / 'nested-case-targets-v1.json'; report = json.loads(source.read_bytes())
    coverage_path = out / 'ach-1019-coverage-resolution-v1.json'; coverage = json.loads(coverage_path.read_bytes())
    pins = dict(json.loads((out / 'external-case-refs-audit-v2.json').read_bytes())['candidate_pins'])
    for stem in ('nested-case', 'nested-external'):
        pins.update({name: data['sha256'] for name, data in
                     json.loads((out / (stem + '-discovery-v1.json')).read_bytes())['candidates'].items()})
    for stem in ('cargo-cache', 'worktree-history', 'nested-target', 'review-target', 'review-cache'):
        for name, candidate in json.loads((out / (stem + '-discovery-v1.json')).read_bytes())['candidates'].items():
            if candidate['nested']: pins[name] = candidate['nested']['sha256']
    pending, desired, resolved, unresolved, support_pins = {}, set(), {}, {}, {}
    for name, entries in report['unresolved'].items():
        path = Path(name); content = path.read_bytes(); digest = hashlib.sha256(content).hexdigest()
        if pins.get(name) != digest: raise ValueError('nested source metadata changed')
        data = json.loads(content.decode('utf-8-sig'))
        if digest == coverage['report_sha256']:
            resolved[name] = [dict(entry, method='pinned ACH-1019 coverage receipts') for entry in entries]
            continue
        for entry in entries:
            hashes = expected_hashes(data, entry['field'], entry['reference'])
            plan_hash = data.get('plan_sha256') if isinstance(data, dict) else None
            plan = path.parent / 'plan.json'
            if not hashes and plan_hash and plan.is_file() and file_sha(plan) == plan_hash:
                hashes.update(expected_hashes(json.loads(plan.read_bytes()), entry['field'], entry['reference']))
                support_pins[str(plan)] = plan_hash
            if not hashes and entry['reference'].replace('\\', '/').startswith('examples/'):
                for ancestor in path.parents:
                    candidate = ancestor / entry['reference']
                    if candidate.is_file():
                        hashes.add(file_sha(candidate)); support_pins[str(candidate)] = file_sha(candidate); break
            record = dict(entry, expected_sha256=sorted(hashes))
            pending.setdefault(name, []).append(record); desired.update(hashes)
    found, databases = {}, {}
    for stem in ('legacy-map', 'cargo-cache', 'worktree-history', 'nested-target', 'review-target', 'review-cache'):
        dbpath = out / (stem + '-discovery-v1.sqlite'); dbhash = file_sha(dbpath); databases[str(dbpath)] = dbhash
        db = sqlite3.connect(f'file:{dbpath.as_posix()}?mode=ro', uri=True)
        for name, digest in db.execute('SELECT path,sha256 FROM files WHERE sha256 IS NOT NULL'):
            if digest in desired and digest not in found and Path(name).is_file() and file_sha(Path(name)) == digest:
                found[digest] = {'kind': 'live', 'path': name}
        db.close()
        if file_sha(dbpath) != dbhash: raise ValueError('source inventory changed')
    archive_audit = json.loads((out / 'historic-7z-reference-pass-v2.json').read_bytes())
    for name, digest in archive_audit['pins'].items():
        if not name.endswith('.manifest.json'): continue
        path = Path(name)
        if file_sha(path) != digest: raise ValueError('historical archive index changed')
        for row in json.loads(path.read_bytes()):
            if row['sha256'] in desired and row['sha256'] not in found:
                found[row['sha256']] = {'kind': 'archived', 'path': str(path), 'member': row['path']}
    for name, entries in pending.items():
        for entry in entries:
            hashes = entry['expected_sha256']
            if hashes and all(digest in found for digest in hashes):
                resolved.setdefault(name, []).append(dict(entry, method='metadata-pinned content hash'))
            else:
                unresolved.setdefault(name, []).append(entry)
    result = {'source_sha256': file_sha(source), 'coverage_sha256': file_sha(coverage_path),
              'database_pins': databases, 'support_pins': support_pins, 'content_targets': found, 'resolved': resolved,
              'unresolved': unresolved, 'inventory_complete': False}
    with (out / 'nested-case-resolutions-v2.json').open('x', encoding='utf-8') as stream:
        json.dump(result, stream, indent=2)
    print('Resolved', sum(map(len, resolved.values())), 'references by receipt or content hash;',
          sum(map(len, unresolved.values())), 'remain open', flush=True)


if __name__ == '__main__':
    main()
