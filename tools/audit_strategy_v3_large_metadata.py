"""Trace oversized historical metadata to its frozen inputs without playing games."""
import hashlib
import json
from pathlib import Path
import sqlite3

from tools.audit_strategy_v3_large_replays import location_signature, targets
from tools.strategy_v3_legacy_map import find_matching_dimensions


def sha(data):
    return hashlib.sha256(data).hexdigest()


def main():
    root = Path('E:/ach/runs/hierarchical-strategy-v3-20261206'); wanted = targets(root)
    dimensions = {(width, depth) for width, depth, _ in wanted}
    prior = json.loads((root / 'large-replay-full-v1.json').read_text())
    replays = json.loads((root / 'all-replay-layout-audit-v3.json').read_text())
    if replays['unresolved']:
        raise ValueError('loose replay audit is incomplete')
    db = sqlite3.connect(f'file:{(root / "other-manifest-discovery-v5.sqlite").as_posix()}?mode=ro', uri=True)
    files = {path: json.loads(candidate) for path, candidate in
             db.execute('SELECT path, candidate FROM files WHERE error IS NOT NULL AND candidate IS NOT NULL')}
    db.close()
    archive = json.loads((root / 'historic-7z-audit-v4.json').read_text())
    truncated = json.loads((root / 'ach-851-truncation-audit-v1.json').read_text())
    state = json.loads((root / 'archived-state-audit-v1.json').read_text())
    covered = {(str(Path('E:/ach/runs/archive-results-2026-10-26/archives/ach-851.7z')).casefold(), row['artifact'])
               for row in truncated['resolved']}
    covered.add((str(Path('E:/ach/runs/archive-results-2026-10-26/archives/postreach-probe.7z')).casefold(), state['member']))
    if (archive['overlaps'] or any('!' not in name or (name.split('!', 1)[0].casefold(), name.split('!', 1)[1]) not in covered
                                   for name in archive['errors'])):
        raise ValueError('historic archive audit has unresolved inputs')
    archived_hashes = {name.casefold(): digest for name, digest in archive['pins'].items()}
    if (archived_hashes.get(str(Path('E:/ach/runs/archive-results-2026-10-26/archives/ach-851.7z')).casefold()) != truncated['archive_sha256']
            or archived_hashes.get(str(Path('E:/ach/runs/archive-results-2026-10-26/archives/postreach-probe.7z')).casefold()) != state['archive_sha256']):
        raise ValueError('archive follow-up receipts bind different archive bytes')
    invocation = json.loads((root / 'invocation-audit-v2.json').read_text())
    bundle_audit = json.loads((root / 'case-archive-audit-v2.json').read_text())
    if invocation['unresolved'] or invocation['overlaps'] or bundle_audit['errors'] or bundle_audit['overlaps']:
        raise ValueError('historical input or invocation audit is incomplete')
    baseline_ancestry = json.loads(Path('E:/ach/runs/ach-1208/mini-mechanism-preview/ancestry-input-metadata.json').read_text())
    pins, resolved, unresolved, matches = {}, {}, {}, []

    def read(path):
        path = Path(path).resolve(strict=True); data = path.read_bytes(); digest = sha(data)
        if str(path) in pins and pins[str(path)] != digest:
            raise ValueError('metadata input changed')
        pins[str(path)] = digest
        return json.loads(data.decode('utf-8-sig'))

    def verify_map(path, expected):
        path = Path(path).resolve(strict=True); data = path.read_bytes()
        if sha(data) != expected:
            raise ValueError('map differs from recorded input hash')
        pins[str(path)] = expected
        if location_signature(json.loads(data.decode('utf-8-sig'))) in wanted:
            raise ValueError('input map needs a full geometry comparison')

    def embedded(value):
        stack = [value]
        while stack:
            item = stack.pop()
            if isinstance(item, dict):
                if all(key in item for key in ('width', 'depth', 'metal_nodes')):
                    if location_signature(item) in wanted:
                        raise ValueError('embedded map needs a full geometry comparison')
                stack.extend(item.values())
            elif isinstance(item, list):
                stack.extend(item)
        if find_matching_dimensions(value, dimensions):
            raise ValueError('embedded legacy map needs a full geometry comparison')

    for name in prior['unresolved']:
        if name in replays['distinct_replay_pins']:
            continue
        try:
            path = Path(name).resolve(strict=True); raw = path.read_bytes()
            if len(raw) > 64 * 1024 * 1024 or sha(raw) != files[name]['sha256']:
                raise ValueError('oversized metadata changed or exceeds parser limit')
            value = json.loads(raw.decode('utf-8-sig')); pins[str(path)] = sha(raw); embedded(value)
            cases = value.get('cases')
            if isinstance(cases, list):
                for case in cases:
                    if not isinstance(case, dict) or not {'source_study', 'source_study_sha256', 'map'} <= case.keys():
                        raise ValueError('case list requires a separate reference audit')
                    study_path = Path(case['source_study']).resolve(strict=True)
                    if sha(study_path.read_bytes()) != case['source_study_sha256']:
                        raise ValueError('defense study differs from its case pin')
                    study = read(study_path)
                    verify_map(study_path.parent / 'maps' / case['map'], study['map_sha256'][case['map']])
                kind = 'defense case inputs'
            elif isinstance(cases, dict):
                for case in cases.values():
                    stack = [case]; references = set()
                    while stack:
                        item = stack.pop()
                        if isinstance(item, dict):
                            for key, entry in item.items():
                                if key == 'result' and isinstance(entry, str) and entry.lower().endswith('result.json'):
                                    references.add(entry)
                                else:
                                    stack.append(entry)
                        elif isinstance(item, list):
                            stack.extend(item)
                    if not references:
                        raise ValueError('report case has no traceable native result reference')
                    for reference in references:
                        native = Path(reference).resolve(strict=True).parent
                        manifest = read(native / 'manifest.json')
                        verify_map(native / manifest['frozen_inputs']['map'], manifest['effective_plan']['inputs']['map_sha256'])
                kind = 'native report inputs'
            elif path.name == 'ancestry-input-metadata.json':
                if any(value[key] != baseline_ancestry[key] for key in ('archived_bundles', 'live_manifests', 'simulator_seeds')):
                    raise ValueError('ancestry metadata differs from audited input inventory')
                kind = 'audited ancestry inventory'
            elif path.name == 'registry.json' and path.parent.name in invocation['campaigns']:
                kind = 'audited training registry'
            elif {'delete', 'preserve', 'history_root'} <= value.keys():
                kind = 'retention preview'
            elif path.parent.name == 'archive-results-2026-10-26' and ({'groups', 'cutoff_utc'} <= value.keys()
                                                                     or {'files', 'cutoff_utc'} <= value.keys()):
                kind = 'audited archive inventory'
            else:
                raise ValueError('unclassified oversized metadata')
            resolved[str(path)] = kind
        except Exception as exc:
            unresolved[name] = str(exc)
    for name, digest in pins.items():
        if sha(Path(name).read_bytes()) != digest:
            raise ValueError('traced metadata changed during audit')
    result = {'resolved': resolved, 'unresolved': unresolved, 'overlaps': matches, 'pins': pins,
              'inventory_complete': False,
              'limitation': 'Only oversized records flagged by the loose-file discovery are addressed.'}
    with (root / 'large-metadata-audit-v2.json').open('x', encoding='utf-8') as stream:
        json.dump(result, stream, indent=2)
    print('Oversized metadata:', len(resolved), 'resolved;', len(unresolved), 'unresolved', flush=True)


if __name__ == '__main__':
    main()
