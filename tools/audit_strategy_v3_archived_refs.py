"""Collect references from historical archived case manifests, fail closed.

This wraps the existing hash-verified streaming 7z audit. It does not authorize
capture: references and oversized metadata still need independent resolution.
"""
import hashlib
import argparse
import json
from pathlib import Path
import sys

from tools import audit_strategy_v3_7z_archives as archive


def objects(value):
    if isinstance(value, dict):
        yield value
        for child in value.values():
            yield from objects(child)
    elif isinstance(value, list):
        for child in value:
            yield from objects(child)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--limit', type=int, default=0)
    args = parser.parse_args()
    if args.limit < 0:
        raise ValueError('negative archive limit')
    out = Path('E:/ach/runs/hierarchical-strategy-v3-20261206')
    original = archive.inspect_json
    references, too_large, checked = {}, [], 0
    fields = {'map', 'map_path', 'map_file', 'scenario', 'scenario_path', 'source_study', 'file'}

    def inspect(data, name, seeds, layouts, locations):
        nonlocal checked
        result = original(data, name, seeds, layouts, locations)
        if b'"cases"' not in data and b'\\u' not in data:
            return result
        if len(data) > 16 * 1024 * 1024:
            too_large.append(name)
            return result
        value = json.loads(data.decode('utf-8-sig'))
        if not any(isinstance(item.get('cases'), list) for item in objects(value)):
            return result
        checked += 1
        for item in objects(value):
            for field in fields & item.keys():
                ref = item[field]
                if isinstance(ref, str) and ref.lower().endswith(('.json', '.zip', '.7z')):
                    references.setdefault(name, []).append({'field': field, 'reference': ref})
        return result

    archive.inspect_json = inspect
    suffix = f'benchmark-{args.limit}' if args.limit else 'v1'
    target = out / f'historic-7z-reference-pass-{suffix}.json'
    sys.argv = [sys.argv[0], '--output', str(target)]
    if args.limit:
        sys.argv.extend(['--limit', str(args.limit)])
    archive.main()
    receipt = {'archive_receipt_sha256': hashlib.sha256(target.read_bytes()).hexdigest(),
               'auditor_sha256': archive.file_sha(Path(__file__)),
               'case_documents_checked': checked, 'references': references,
               'oversized_case_documents': too_large, 'inventory_complete': False,
               'limitation': 'References have not yet been resolved; large and replay inputs need separate review.'}
    with (out / f'historic-7z-references-{suffix}.json').open('x', encoding='utf-8') as stream:
        json.dump(receipt, stream, indent=2)
    print('Archived case documents:', checked, 'with', len(references), 'reference-bearing files', flush=True)


if __name__ == '__main__':
    main()
