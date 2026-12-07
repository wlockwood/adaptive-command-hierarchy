"""Inspect repository-local and relocated model JSON outside the run tree."""
import hashlib
import json
import os
from pathlib import Path
import re

from tools.audit_strategy_v3_case_archives import file_sha
from tools.audit_strategy_v3_large_replays import targets
from tools.audit_strategy_v3_legacy_maps import inspect as legacy_inspect
from tools.audit_strategy_v3_nested_cases import inspect as nested_inspect
from tools.strategy_v3_discover_json import inspect, reparse


def main():
    out = Path('E:/ach/runs/hierarchical-strategy-v3-20261206')
    preflight = out / 'scout-layout-preflight-v1.json'; raw = preflight.read_bytes()
    rows = json.loads(raw)['cases']; seeds = [str(row['seed']).encode() for row in rows]
    seed_pattern = re.compile(rb'(?<![0-9])(?:' + b'|'.join(seeds) + rb')(?![0-9])')
    prefix = os.path.commonprefix(seeds); layouts = {row['structural_geometry_sha256'] for row in rows}
    dimensions = {(width, depth) for width, depth, _ in targets(out)}
    roots = [Path('D:/code/BAR/adaptive-command-hierarchy'), Path('E:/ach/models')]
    pins, candidates, errors, legacy_matches, skipped = {}, {}, {}, {}, []
    def onerror(exc): raise exc
    for root in roots:
        for directory, children, names in os.walk(root, followlinks=False, onerror=onerror):
            parent = Path(directory); kept = []
            for name in children:
                path = parent / name
                if name in ('.git', '.codex', '.agents') or reparse(path):
                    skipped.append({'path': str(path), 'target': str(path.resolve())}); continue
                kept.append(name)
            children[:] = kept
            for name in names:
                if not name.lower().endswith('.json'): continue
                path = parent / name
                if reparse(path):
                    skipped.append({'path': str(path), 'target': str(path.resolve())}); continue
                stat = path.stat(); digest = file_sha(path); pins[str(path)] = digest
                entry, error = inspect(str(path), seed_pattern, layouts, prefix)
                _, matches, legacy_error = legacy_inspect(str(path), stat.st_size, stat.st_mtime_ns,
                                                          dimensions, digest)
                nested, nested_error = nested_inspect(str(path), stat.st_size, stat.st_mtime_ns)
                if file_sha(path) != digest: raise ValueError('repository input changed during audit')
                if entry is not None or nested is not None:
                    candidates[str(path)] = {'base': entry, 'nested': nested}
                if matches: legacy_matches[str(path)] = matches
                if error or legacy_error or nested_error:
                    errors[str(path)] = [error, legacy_error, nested_error]
    receipt = {'roots': [str(root) for root in roots], 'preflight_sha256': hashlib.sha256(raw).hexdigest(),
               'pins': pins, 'candidates': candidates, 'errors': errors, 'legacy_matches': legacy_matches,
               'skipped_paths': skipped, 'inventory_complete': False,
               'limitation': 'Skipped reparse targets require independent coverage.'}
    with (out / 'repository-roots-discovery-v1.json').open('x', encoding='utf-8') as stream:
        json.dump(receipt, stream, indent=2)
    print('Repository and model JSON:', len(pins), 'files;', len(errors), 'errors;',
          len(legacy_matches), 'legacy dimension matches', flush=True)


if __name__ == '__main__':
    main()
