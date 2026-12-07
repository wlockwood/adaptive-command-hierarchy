"""Trace prior case metadata references that escape already-scanned roots."""
import hashlib
import json
from pathlib import Path
import sqlite3


def canonical(path):
    value = str(path).replace('/', '\\').casefold()
    return value[4:] if value.startswith('\\\\?\\') else value


def main():
    out = Path('E:/ach/runs/hierarchical-strategy-v3-20261206')
    roots = [canonical(Path(path).resolve()) + '\\' for path in
             ('E:/ach/runs', 'E:/ach/inputs', 'D:/code/BAR/adaptive-command-hierarchy/examples', 'D:/code/BAR/minibar')]
    resolution_path = out / 'missing-offset-map-audit-v1.json'; resolution_raw = resolution_path.read_bytes()
    resolution = json.loads(resolution_raw)
    db = sqlite3.connect(f'file:{(out / "other-manifest-discovery-v5.sqlite").as_posix()}?mode=ro', uri=True)
    rows = db.execute('SELECT path, candidate FROM files WHERE candidate IS NOT NULL AND error IS NULL').fetchall()
    keys = {'map', 'map_path', 'map_file', 'scenario', 'scenario_path', 'source_study', 'file'}
    external, missing, relative_missing, pins = {}, {}, {}, {}; checked = 0
    for name, candidate in rows:
        meta = json.loads(candidate)
        if meta['case_count'] is None:
            continue
        path = Path(name); raw = path.read_bytes()
        if hashlib.sha256(raw).hexdigest() != meta['sha256']:
            raise ValueError('candidate metadata changed after discovery')
        pins[str(path)] = meta['sha256']; checked += 1; stack = [json.loads(raw.decode('utf-8-sig'))]
        while stack:
            value = stack.pop()
            if isinstance(value, dict):
                for key, item in value.items():
                    if key in keys and isinstance(item, str) and item.lower().endswith(('.json', '.zip', '.7z')):
                        reference = Path(item)
                        absolute = reference.is_absolute()
                        if not absolute:
                            choices = [path.parent / reference, path.parent / 'inputs' / reference,
                                       path.parent / 'maps' / reference, path.parent.parent / reference,
                                       path.parent.parent / 'inputs' / reference]
                            references = [choice for choice in choices if choice.is_file()]
                            if not references:
                                relative_missing.setdefault(name, []).append({'field': key, 'reference': item})
                                continue
                        else:
                            references = [reference]
                        for reference in references:
                            try:
                                resolved = reference.resolve(strict=True); normalized = canonical(resolved)
                                if resolved.is_file() and not any(normalized.startswith(root) for root in roots):
                                    external.setdefault(normalized, []).append(name)
                            except OSError:
                                if absolute:
                                    missing.setdefault(canonical(item), []).append(name)
                    elif isinstance(item, (dict, list)):
                        stack.append(item)
            elif isinstance(value, list):
                stack.extend(value)
    db.close()
    known_missing = canonical(r'D:\code\BAR\adaptive-command-hierarchy\runs\ach-1011\work\examples\selection-development\inputs\offset-cover.json')
    if known_missing in missing:
        if (resolution['matching_cases'] < 1 or resolution['map_fnv64'] != 'e0ce25d5091ecd39'
                or not resolution['report_pins']
                or resolution['preflight_sha256'] != hashlib.sha256((out / 'scout-layout-preflight-v1.json').read_bytes()).hexdigest()
                or any(hashlib.sha256(Path(path).read_bytes()).hexdigest() != digest
                       for path, digest in resolution['report_pins'].items())):
            raise ValueError('missing test-map resolution is incomplete')
        resolved_missing = {known_missing: missing.pop(known_missing)}
    else:
        resolved_missing = {}
    if resolution_path.read_bytes() != resolution_raw:
        raise ValueError('missing-map evidence changed')
    result = {'candidate_files_checked': checked, 'candidate_pins': pins, 'external_references': external,
              'missing_absolute_references': missing, 'resolved_missing_references': resolved_missing,
              'missing_relative_references': relative_missing,
              'resolution_sha256': hashlib.sha256(resolution_raw).hexdigest(), 'inventory_complete': False,
              'limitation': 'Only references in discovered loose case arrays; missing relative references require separate review.'}
    with (out / 'external-case-refs-audit-v2.json').open('x', encoding='utf-8') as stream:
        json.dump(result, stream, indent=2)
    print('Checked', checked, 'case-metadata files;', len(external), 'external and', len(missing),
          'unresolved absolute references;', len(relative_missing), 'files with unresolved relative references', flush=True)


if __name__ == '__main__':
    main()
