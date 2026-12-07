"""Find map references that need handling beyond JSON source layouts."""
import hashlib
import json
from pathlib import Path
import re


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def map_references(value):
    keys = {'map', 'map_path', 'map_file', 'scenario', 'scenario_path', 'source_study', 'file'}; stack = [value]
    while stack:
        item = stack.pop()
        if isinstance(item, dict):
            for key, child in item.items():
                if key in keys:
                    path = child.get('path') if isinstance(child, dict) else child
                    if isinstance(path, str): yield key, path
                if isinstance(child, (dict, list)): stack.append(child)
        elif isinstance(item, list):
            stack.extend(item)


def category(value):
    if re.fullmatch('[0-9a-fA-F]{64}', value): return 'hash'
    suffix = Path(value).suffix.casefold()
    if suffix == '.json': return 'json'
    if not suffix and not any(c in value for c in ('/', '\\', ':')): return 'symbolic'
    return 'other'


def main():
    out = Path('E:/ach/runs/hierarchical-strategy-v3-20261206')
    root_receipt = out / 'external-case-refs-audit-v2.json'
    nested_receipts = [out / name for name in ('nested-case-discovery-v1.json', 'nested-external-discovery-v1.json')]
    cache_receipts = [out / (name + '-discovery-v1.json') for name in
                      ('cargo-cache', 'worktree-history', 'nested-target', 'review-target', 'review-cache')]
    pins = dict(json.loads(root_receipt.read_bytes())['candidate_pins']); receipt_pins = {str(root_receipt): sha(root_receipt)}
    for path in nested_receipts:
        value = json.loads(path.read_bytes()); receipt_pins[str(path)] = sha(path)
        if value['errors']: raise ValueError('nested discovery errors remain')
        pins.update({name: candidate['sha256'] for name, candidate in value['candidates'].items()})
    for path in cache_receipts:
        value = json.loads(path.read_bytes()); receipt_pins[str(path)] = sha(path)
        for name, candidate in value['candidates'].items():
            record = candidate['nested'] or candidate['base']
            if record and record.get('sha256') and (candidate['nested'] or record.get('case_count') is not None):
                pins[name] = record['sha256']
    counts, unusual = {'json': 0, 'hash': 0, 'symbolic': 0, 'other': 0}, {}
    for name, digest in pins.items():
        path = Path(name); raw = path.read_bytes()
        if hashlib.sha256(raw).hexdigest() != digest: raise ValueError('case metadata changed')
        for key, reference in map_references(json.loads(raw.decode('utf-8-sig'))):
            kind = category(reference); counts[kind] += 1
            if kind == 'other' or (kind == 'symbolic' and key in ('map', 'map_path', 'map_file')):
                unusual.setdefault(name, []).append({'field': key, 'reference': reference, 'kind': kind})
    archived = out / 'historic-7z-references-v2.json'; records = json.loads(archived.read_bytes())
    receipt_pins[str(archived)] = sha(archived)
    for name, entries in records['references'].items():
        for entry in entries:
            kind = category(entry['reference']); counts[kind] += 1
            if kind == 'other' or (kind == 'symbolic' and entry['field'] in ('map', 'map_path', 'map_file')):
                unusual.setdefault(name, []).append(dict(entry, kind=kind))
    result = {'document_pins': pins, 'receipt_pins': receipt_pins, 'counts': counts,
              'unusual': unusual, 'inventory_complete': False,
              'limitation': 'Unusual map references need explicit provenance and format review.'}
    with (out / 'map-reference-formats-v1.json').open('x', encoding='utf-8') as stream:
        json.dump(result, stream, indent=2)
    print('Map and archived input references:', counts, 'in', len(unusual), 'documents needing review', flush=True)


if __name__ == '__main__':
    main()
