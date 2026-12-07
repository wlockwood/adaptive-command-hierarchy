"""Compare other indexed historical input bundles with v3 scout identities."""
import hashlib
import json
from pathlib import Path, PurePosixPath
import posixpath
import zipfile

from tools.audit_strategy_v3_case_archives import file_sha, sha
from tools.strategy_v3_preregistration import geometry_identity


def main():
    root = Path('E:/ach/runs').resolve(); out = root / 'hierarchical-strategy-v3-20261206'
    preflight = out / 'scout-layout-preflight-v1.json'; preflight_raw = preflight.read_bytes()
    scout = json.loads(preflight_raw)['cases']; seeds = {row['seed'] for row in scout}
    layouts = {row['structural_geometry_sha256'] for row in scout}
    folders = ('hybrid-training-20261029T071530260550Z/pipeline/case-history',
               'ach-1135/native-1/pipeline/case-history', 'ach-1135/native-2/pipeline/case-history',
               'ach-1173/cohort-qualification/pipeline/case-history')
    archives = sorted(path for folder in folders for path in (root / folder).glob('bundle-*.zip'))
    pins, errors, overlaps, cases = {}, {}, [], 0
    for number, path in enumerate(archives, 1):
        try:
            path = path.resolve(strict=True)
            if root not in path.parents:
                raise ValueError('archive escapes the run root')
            index_path = path.with_suffix('.index.json'); index_raw = index_path.read_bytes()
            index = json.loads(index_raw); archive_hash = file_sha(path)
            if archive_hash != index['archive_sha256']:
                raise ValueError('archive differs from its index')
            pins[str(path)] = archive_hash; pins[str(index_path)] = sha(index_raw)
            with zipfile.ZipFile(path) as archive:
                def read(member):
                    if member not in index['files'] or archive.getinfo(member).file_size > 16 * 1024 * 1024:
                        raise ValueError(f'archive input lacks bounded indexed entry: {member}')
                    content = archive.read(member)
                    if sha(content) != index['files'][member]['sha256']:
                        raise ValueError(f'archive input differs from its index: {member}')
                    return json.loads(content)
                manifest = read('manifest.json'); rows = manifest['cases']
                if len({row['file'] for row in rows}) != len(rows):
                    raise ValueError('archive repeats a case')
                for row in rows:
                    case = read(row['file'])
                    map_name = posixpath.normpath(str(PurePosixPath(row['file']).parent / case['map_path']))
                    if (map_name.startswith('../') or not map_name.startswith('inputs/')
                            or PurePosixPath(map_name).name != row['map_file']):
                        raise ValueError('archived case map reference is invalid')
                    world = read(map_name); geometry = geometry_identity(world)
                    hits = [seed for seed in (row['generation_seed'], case['seed']) if seed in seeds]
                    if hits or geometry in layouts:
                        overlaps.append({'archive': str(path), 'case': row['file'],
                                         'seeds': hits, 'geometry_match': geometry in layouts})
                    cases += 1
        except Exception as exc:
            errors[str(path)] = str(exc)
        if number % 10 == 0:
            print('Audited', number, 'additional archives;', cases, 'cases;', len(errors), 'unresolved', flush=True)
    if preflight.read_bytes() != preflight_raw:
        raise ValueError('scout preflight changed')
    result = {'archives': len(archives), 'cases_checked': cases, 'pins': pins, 'errors': errors,
              'overlaps': overlaps, 'preflight_sha256': sha(preflight_raw), 'inventory_complete': False,
              'limitation': 'Indexed generated inputs only; actual invocation coverage is separate.'}
    with (out / 'additional-case-archive-audit-v1.json').open('x', encoding='utf-8') as stream:
        json.dump(result, stream, indent=2)
    print('Audited', len(archives), 'additional archives;', cases, 'cases;', len(errors), 'unresolved;',
          len(overlaps), 'overlaps', flush=True)


if __name__ == '__main__':
    main()
