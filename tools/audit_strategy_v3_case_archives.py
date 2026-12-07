"""Compare archived generated case bundles with v3 scout seeds and layouts.

This reads pinned input ZIPs without extracting them. It does not reconstruct
missing per-rollout seed overrides and cannot authorize any native capture.
"""
import argparse
import hashlib
import json
from pathlib import Path, PurePosixPath
import posixpath
import zipfile

from tools.strategy_v3_preregistration import geometry_identity


def sha(data):
    return hashlib.sha256(data).hexdigest()


def file_sha(path):
    digest = hashlib.sha256()
    with path.open('rb') as stream:
        for block in iter(lambda: stream.read(1024 * 1024), b''):
            digest.update(block)
    return digest.hexdigest()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--limit', type=int, default=0)
    parser.add_argument('--output', type=Path)
    args = parser.parse_args()
    if args.limit < 0:
        raise ValueError('negative archive limit')
    out = Path('E:/ach/runs/hierarchical-strategy-v3-20261206')
    ancestry = Path('E:/ach/runs/ach-1208/mini-mechanism-preview/ancestry-input-metadata.json')
    raw = ancestry.read_bytes(); source = json.loads(raw)
    preflight = out / 'scout-layout-preflight-v1.json'; preflight_raw = preflight.read_bytes()
    scout = json.loads(preflight_raw)['cases']
    seed_targets = {row['seed'] for row in scout}
    geometry_targets = {row['structural_geometry_sha256'] for row in scout}
    archive_root = Path('E:/ach/runs').resolve()
    old_root = Path('D:/code/BAR/adaptive-command-hierarchy/runs')
    bundles = source['archived_bundles'][:args.limit or None]
    pins, errors, overlaps = {}, {}, []; cases = 0
    for number, bundle in enumerate(bundles, 1):
        original = Path(bundle['archive']['path'])
        try:
            path = (archive_root / original.relative_to(old_root)).resolve(strict=True)
            if archive_root not in path.parents or file_sha(path) != bundle['archive']['sha256']:
                raise ValueError('archive differs from its ancestry pin')
            index_path = path.with_suffix('.index.json'); index_raw = index_path.read_bytes()
            index = json.loads(index_raw)
            if index['archive_sha256'] != bundle['archive']['sha256']:
                raise ValueError('archive index does not match the pinned ZIP')
            pins[str(path)] = bundle['archive']['sha256']; pins[str(index_path)] = sha(index_raw)
            by_name = {case['file']: case for case in bundle['cases']}
            if len(by_name) != len(bundle['cases']):
                raise ValueError('duplicate archived case')
            with zipfile.ZipFile(path) as archive:
                def read(member):
                    if member not in index['files']:
                        raise ValueError(f'archive entry lacks index: {member}')
                    if archive.getinfo(member).file_size > 16 * 1024 * 1024:
                        raise ValueError('archived input exceeds bounded parser size')
                    content = archive.read(member)
                    if sha(content) != index['files'][member]['sha256']:
                        raise ValueError(f'archive entry differs from its index: {member}')
                    return content
                manifest = json.loads(read('manifest.json'))
                rows = manifest['cases']
                if len(rows) != len(by_name) or {row['file'] for row in rows} != set(by_name):
                    raise ValueError('archive cases differ from ancestry metadata')
                for row in rows:
                    case_name = row['file']; expected = by_name[case_name]
                    case_raw = read(case_name)
                    if sha(case_raw) != expected['sha256']:
                        raise ValueError('archive case differs from ancestry metadata')
                    case = json.loads(case_raw)
                    if (case.get('seed') != expected['simulator_seed']
                            or row.get('generation_seed') != expected['generation_seed']):
                        raise ValueError('archive seed differs from ancestry metadata')
                    map_name = posixpath.normpath(str(PurePosixPath(case_name).parent / case['map_path']))
                    if (map_name.startswith('../') or not map_name.startswith('inputs/')
                            or PurePosixPath(map_name).name != row['map_file']):
                        raise ValueError('archived case map reference is invalid')
                    world = json.loads(read(map_name)); geometry = geometry_identity(world)
                    hits = [key for key in ('generation_seed', 'simulator_seed') if expected[key] in seed_targets]
                    if hits or geometry in geometry_targets:
                        overlaps.append({'archive': str(path), 'case': case_name,
                                         'seed_fields': hits, 'geometry_match': geometry in geometry_targets})
                    cases += 1
        except Exception as exc:
            errors[str(original)] = str(exc)
        if number % 10 == 0:
            print('Audited', number, 'archives;', cases, 'cases;', len(errors), 'unresolved', flush=True)
    if ancestry.read_bytes() != raw or preflight.read_bytes() != preflight_raw:
        raise ValueError('ancestry or scout preflight changed')
    result = {'archives': len(bundles), 'cases_checked': cases, 'pins': pins, 'errors': errors,
              'overlaps': overlaps, 'ancestry_sha256': sha(raw), 'preflight_sha256': sha(preflight_raw),
              'limited': bool(args.limit), 'inventory_complete': False,
              'limitation': 'Archived generated inputs only; missing per-rollout overrides remain unknown.'}
    output = (args.output if args.output is not None else
              out / ('case-archive-audit-benchmark.json' if args.limit else 'case-archive-audit-v1.json')).resolve()
    if out.resolve() not in output.parents:
        raise ValueError('archive audit output must be in the run directory')
    with output.open('x', encoding='utf-8') as stream:
        json.dump(result, stream, indent=2)
    print('Audited', len(bundles), 'archives;', cases, 'cases;', len(errors), 'unresolved;',
          len(overlaps), 'overlaps', flush=True)


if __name__ == '__main__':
    main()
