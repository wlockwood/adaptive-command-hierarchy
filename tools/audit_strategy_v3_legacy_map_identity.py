"""Resolve old short map fingerprints using pinned report configurations."""
import hashlib
import json
from pathlib import Path
import subprocess

from tools.audit_strategy_v3_large_replays import targets


def objects(value):
    if isinstance(value, dict):
        yield value
        for child in value.values(): yield from objects(child)
    elif isinstance(value, list):
        for child in value: yield from objects(child)


def main():
    out = Path('E:/ach/runs/hierarchical-strategy-v3-20261206')
    source = out / 'map-reference-formats-v1.json'; raw = source.read_bytes()
    unusual = json.loads(raw)['unusual']; dimensions = {(w, d) for w, d, _ in targets(out)}
    audit = json.loads((out / 'historic-7z-reference-pass-v2.json').read_bytes())
    resolved, errors = {}, {}
    for name, entries in unusual.items():
        try:
            archive, member = name.split('!', 1)
            archive_path = Path(archive); index_path = archive_path.with_suffix('.manifest.json')
            index_raw = index_path.read_bytes()
            if hashlib.sha256(index_raw).hexdigest() != audit['pins'][str(index_path)]:
                raise ValueError('archive index changed')
            index = {row['path'].casefold(): row['sha256'] for row in json.loads(index_raw)}
            content = subprocess.check_output([r'C:\Program Files\7-Zip\7z.exe', 'x', '-so', archive, member])
            if hashlib.sha256(content).hexdigest() != index[member.casefold()]:
                raise ValueError('archived report changed')
            rows = []
            for item in objects(json.loads(content.decode('utf-8-sig'))):
                fingerprints = item.get('external_fingerprints')
                if not isinstance(fingerprints, dict) or fingerprints.get('map') != 'd27335fb5e9a7397':
                    continue
                size = item.get('configuration', {}).get('map_size', {})
                if set(size) != {'x', 'z'} or (size['x'], size['z']) in dimensions:
                    raise ValueError('historical report has missing or overlapping dimensions')
                rows.append([size['x'], size['z']])
            if len(rows) != len(entries) or any(e['reference'] != 'd27335fb5e9a7397' for e in entries):
                raise ValueError('short map identities do not all match pinned case configurations')
            resolved[name] = {'member_sha256': index[member.casefold()], 'dimensions': rows}
        except Exception as exc:
            errors[name] = str(exc)
    result = {'source_sha256': hashlib.sha256(raw).hexdigest(), 'resolved': resolved,
              'unresolved': errors, 'inventory_complete': False,
              'limitation': 'Resolves only the listed legacy report fingerprints.'}
    with (out / 'legacy-map-identity-audit-v1.json').open('x', encoding='utf-8') as stream:
        json.dump(result, stream, indent=2)
    print('Legacy identity:', len(resolved), 'reports resolved;', len(errors), 'unresolved', flush=True)


if __name__ == '__main__':
    main()
