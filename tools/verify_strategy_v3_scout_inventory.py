"""Verify the recorded v3 scout disjointness evidence before reservation.

This checks recorded prior manifests and their inputs. It does not claim to
recover native random seeds that were never recorded in historical manifests.
"""
from collections import Counter
import ast
import hashlib
import json
import os
from pathlib import Path
import sqlite3

from tools.audit_strategy_v3_case_archives import file_sha
from tools.audit_strategy_v3_large_replays import targets
from tools import strategy_v3_preregistration as prereg
from tools import strategy_v3_scout_cases as recipe


def require(condition, message):
    if not condition: raise ValueError(message)


def flatten(mapping):
    return Counter((name, entry['field'], entry['reference'])
                   for name, entries in mapping.items() for entry in entries)


def verify(root=Path('E:/ach/runs/hierarchical-strategy-v3-20261206')):
    root = Path(root).resolve(strict=True)
    def read(name): return json.loads((root / name).read_bytes())
    def digest(name): return file_sha(root / name)
    def check_pins(pins):
        for name, expected in pins.items():
            require(file_sha(Path(name)) == expected, 'pinned prior input changed: ' + name)
    preflight_path = root / 'scout-layout-preflight-v1.json'; preflight_hash = file_sha(preflight_path)
    preflight = read(preflight_path.name); cases = preflight['cases']
    dimensions = {(width, depth) for width, depth, _ in targets(root)}
    require(len(cases) == 16 and len({r['seed'] for r in cases}) == 16
            and len({r['structural_geometry_sha256'] for r in cases}) == 16,
            'scout recipes are not sixteen distinct layouts and seeds')
    require(preflight['normalizer_sha256'] == file_sha(Path(prereg.__file__))
            and preflight['recipe_sha256'] == file_sha(Path(recipe.__file__)), 'scout recipe changed')
    registry = Path('models/hierarchical/active.grounding-panels.json')
    require(preflight['registry_sha256'] == file_sha(registry), 'active registry changed')
    check_pins(preflight['source_pins'])
    prior = read('prior-metadata-pins-v3.json')
    structural = read('prior-structural-geometry-v1.json')
    registry_layouts = read('registry-structural-geometry-v1.json')
    require(structural['normalizer_sha256'] == preflight['normalizer_sha256']
            and registry_layouts['registry_sha256'] == preflight['registry_sha256']
            and registry_layouts['registry_maps'] == len(registry_layouts['structural_geometries']) == 135
            and structural['maps_checked'] == 82605, 'normalized historical layout evidence is incomplete')
    for item in (structural, registry_layouts):
        for name, expected in item['input_receipts'].items():
            require(digest(name) == expected, 'historical layout source changed')
    require(not ({r['seed'] for r in cases} & set(prior['seeds']))
            and not ({r['structural_geometry_sha256'] for r in cases} & set(structural['geometries']))
            and not ({r['structural_geometry_sha256'] for r in cases} & set(registry_layouts['structural_geometries'])),
            'scout overlaps prior manifests or registry geometry')
    registry_records = json.loads(registry.read_bytes())
    previous_seeds, previous_legacy = set(prior['seeds']), set(prior['geometries'])
    previous_structural = set(structural['geometries']) | set(registry_layouts['structural_geometries'])
    for iteration in (1, 2):
        batch = [row for row in cases if row['iteration'] == iteration]
        prereg.check_scout(batch, registry_records, previous_seeds, previous_legacy, previous_structural)
        previous_seeds.update(row['seed'] for row in batch)
        previous_legacy.update(row['map_geometry_sha256'] for row in batch)
        previous_structural.update(row['structural_geometry_sha256'] for row in batch)
    source = root / 'other-manifest-discovery-v5.sqlite'; source_hash = file_sha(source)
    snapshot = read('inventory-snapshot-check-v2.json')
    require(snapshot['source_sha256'] == source_hash and not any(snapshot[k] for k in ('added', 'changed', 'removed'))
            and snapshot['reparse_paths_match'], 'run-history snapshot changed')
    base_summary = read('other-manifest-discovery-v5.json')
    require(not base_summary['limited'] and base_summary['seen'] == snapshot['paths_checked'],
            'run-history discovery is incomplete')
    runs_root = Path('E:/ach/runs').resolve(); minibar_root = Path('D:/code/BAR/minibar').resolve()
    for name in base_summary['skipped_reparse_paths']:
        target = Path(name).resolve(strict=True)
        require((target == minibar_root or minibar_root in target.parents
                 or (runs_root in target.parents and root != target and root not in target.parents)),
                'a run-history junction points outside audited roots')
    db = sqlite3.connect(f'file:{source.as_posix()}?mode=ro', uri=True)
    total = db.execute('SELECT count(*) FROM files').fetchone()[0]
    failures = dict(db.execute('SELECT path,error FROM files WHERE error IS NOT NULL'))
    candidates = db.execute('SELECT candidate FROM files WHERE candidate IS NOT NULL').fetchall()
    skipped_nested = 0
    for (text,) in candidates:
        row = json.loads(text)
        require(not row['seed_hits'] and not row['structural_hits'], 'run-history seed or layout match')
        if row['case_count'] is not None: skipped_nested += 1
    db.close()
    require(total == snapshot['paths_checked'] and len(failures) == base_summary['failures'] == 308,
            'run-history discovery counts differ')
    nested = read('nested-case-discovery-v1.json')
    nested_db = root / 'nested-case-discovery-v1.sqlite'
    require(nested['source_sha256'] == source_hash and not nested['errors']
            and nested['files'] == total - len(failures) - skipped_nested, 'nested case discovery is incomplete')
    conn = sqlite3.connect(f'file:{nested_db.as_posix()}?mode=ro', uri=True)
    require(conn.execute('SELECT count(*) FROM files').fetchone()[0] == nested['files'],
            'nested discovery database count differs')
    rows = {name: json.loads(value) for name, value in conn.execute('SELECT path,result FROM files WHERE result IS NOT NULL')}
    metadata_values = dict(conn.execute('SELECT key,value FROM metadata'))
    require(rows == nested['candidates'] and not conn.execute('SELECT 1 FROM files WHERE error IS NOT NULL').fetchone()
            and metadata_values['source_sha256'] == source_hash
            and metadata_values['code_sha256'] == file_sha(Path('tools/audit_strategy_v3_nested_cases.py')),
            'nested discovery data or implementation changed')
    conn.close()
    large = read('large-replay-full-v1.json'); metadata = read('large-metadata-audit-v2.json')
    require(large['records'] == len(failures) and not large['seed_conflicts']
            and set(large['unresolved']) == set(metadata['resolved'])
            and not metadata['unresolved'] and not metadata['overlaps'], 'oversized prior metadata is unresolved')
    check_pins(metadata['pins'])
    legacy = read('legacy-map-discovery-v1.json')
    require(legacy['source_sha256'] == source_hash and legacy['preflight_sha256'] == preflight_hash
            and not legacy['matching_dimensions'] and set(legacy['errors']) <= set(metadata['resolved']),
            'legacy loose-map inventory is unresolved')
    replays = read('all-replay-layout-audit-v3.json')
    require(not replays['unresolved'] and replays['preflight_sha256'] == preflight_hash,
            'loose replay map evidence is unresolved')
    for name, count in (('case-archive-audit-v2.json', 167), ('additional-case-archive-audit-v1.json', 181)):
        item = read(name)
        require(not item['errors'] and not item['overlaps'] and not item.get('limited', False)
                and item['archives'] == count
                and item['preflight_sha256'] == preflight_hash, 'case archive audit is incomplete')
        check_pins(item['pins'])
    invocations = read('invocation-audit-v2.json')
    require(not invocations['unresolved'] and not invocations['overlaps']
            and invocations['preflight_sha256'] == preflight_hash
            and invocations['ancestry_sha256'] == read('case-archive-audit-v2.json')['ancestry_sha256']
            and invocations['additional_archives_sha256'] == digest('additional-case-archive-audit-v1.json'),
            'recorded prior invocation audit is incomplete')
    for name in ('shared-input-discovery-v1.json', 'minibar-junction-discovery-v1.json',
                 'repository-examples-discovery-v1.json'):
        item = read(name)
        require(not item['errors'] and item['preflight_sha256'] == preflight_hash, 'external input scan failed')
        for candidate in item['candidates'].values():
            require(not candidate['seed_hits'] and not candidate['structural_hits'], 'external input overlap')
        check_pins(item['pins'])
    external = read('nested-external-discovery-v1.json')
    require(not external['errors'], 'nested external scan failed')
    for name, expected in external['source_receipts'].items():
        require(file_sha(Path(name)) == expected, 'nested external source receipt changed')
    repository = read('repository-roots-discovery-v1.json')
    require(not repository['errors'] and not repository['legacy_matches'] and not repository['candidates']
            and repository['preflight_sha256'] == preflight_hash, 'repository or model metadata requires review')
    check_pins(repository['pins'])
    for directory in (Path('E:/ach/cache/pytest/ach'), Path('E:/ach/cache/python/ach/tools/__pycache__')):
        if directory.exists():
            require(not any(name.lower().endswith('.json') for _, _, names in os.walk(directory) for name in names),
                    'a previously excluded cache contains JSON inputs')
    cache_snapshot = read('cache-snapshot-check-v1.json')
    require(set(cache_snapshot['inventories']) == {'cargo-cache', 'worktree-history', 'nested-target', 'review-target', 'review-cache'},
            'retained cache inventories are incomplete')
    for stem, item in cache_snapshot['inventories'].items():
        require(not any(item[k] for k in ('added', 'changed', 'removed')) and item['skipped_paths_match']
                and file_sha(root / (stem + '-discovery-v1.sqlite')) == item['database_sha256'],
                'retained cache inventory changed')
        evidence = read(stem + '-discovery-v1.json')
        require(evidence['preflight_sha256'] == preflight_hash, 'cache discovery used a different preflight')
        for candidate in evidence['candidates'].values():
            base = candidate['base'] or {}
            require(not base.get('seed_hits') and not base.get('structural_hits') and not candidate['legacy'],
                    'retained cache contains a possible scout overlap')
        if stem != 'review-cache': require(not evidence['errors'], 'retained cache has unresolved records')
    review = read('review-cache-discovery-v1.json'); replay_audit = read('review-cache-replay-audit-v1.json')
    require(not replay_audit['unresolved'] and set(review['errors']) == set(replay_audit['resolved'])
            and replay_audit['review_receipt_sha256'] == digest('review-cache-discovery-v1.json')
            and replay_audit['database_sha256'] == digest('review-cache-discovery-v1.sqlite'),
            'review cache replay exceptions are unresolved')
    code = ast.parse(Path('tools/audit_strategy_v3_review_targets.py').read_text(encoding='utf-8'))
    root_sets = [set(ast.literal_eval(node)) for node in ast.walk(code) if isinstance(node, ast.Tuple)
                 and node.elts and all(isinstance(x, ast.Constant) and isinstance(x.value, str) for x in node.elts)
                 and all(str(x.value).lower().endswith('\\target') for x in node.elts)]
    require(len(root_sets) == 1 and root_sets[0] == set(review['skipped_paths']),
            'review build-target roots were not all scanned')
    require(not read('review-target-discovery-v1.json')['skipped_paths']
            and not read('nested-target-discovery-v1.json')['skipped_paths'],
            'nested build targets contain unaudited junctions')
    target_roots = {Path('E:/ach/cache/cargo/ach/target/argon-optional/commit-export/target').resolve(),
                    Path('E:/ach/worktrees/squad-deferred-runtime-20261128/target').resolve()}
    observed_targets = set()
    for stem in ('cargo-cache', 'worktree-history'):
        for name in read(stem + '-discovery-v1.json')['skipped_paths']:
            path = Path(name)
            if path.name == '.git': continue
            target = path.resolve(strict=True)
            if path.name == 'target':
                observed_targets.add(target); continue
            require(target == minibar_root or minibar_root in target.parents or runs_root in target.parents,
                    'retained cache junction points outside audited roots')
    require(observed_targets == target_roots, 'retained cache build targets were not all scanned')
    nested_targets = read('nested-case-targets-v1.json'); nested_resolution = read('nested-case-resolutions-v2.json')
    require(nested_targets['source_sha256'] == digest('nested-case-discovery-v1.json')
            and nested_targets['external_source_sha256'] == digest('nested-external-discovery-v1.json')
            and nested_targets['root_case_receipt_sha256'] == digest('external-case-refs-audit-v2.json')
            and nested_resolution['source_sha256'] == digest('nested-case-targets-v1.json')
            and not nested_resolution['unresolved']
            and flatten(nested_targets['unresolved']) == flatten(nested_resolution['resolved']),
            'nested historical references are unresolved')
    check_pins(nested_targets['cache_receipts']); check_pins(nested_targets['cache_databases'])
    check_pins(nested_targets['target_pins']); check_pins(nested_resolution['database_pins'])
    check_pins(nested_resolution['support_pins'])
    for expected, target in nested_resolution['content_targets'].items():
        if target['kind'] == 'live':
            require(file_sha(Path(target['path'])) == expected, 'resolved historical content changed')
        else:
            index = Path(target['path']); rows = json.loads(index.read_bytes())
            require(any(row['path'] == target['member'] and row['sha256'] == expected for row in rows),
                    'resolved archived content changed')
    formats = read('map-reference-formats-v1.json'); short = read('legacy-map-identity-audit-v1.json')
    require(formats['counts']['other'] == 0 and not short['unresolved']
            and short['source_sha256'] == digest('map-reference-formats-v1.json')
            and set(formats['unusual']) == set(short['resolved']), 'historical input format requires review')
    check_pins(formats['document_pins']); check_pins(formats['receipt_pins'])
    require(all(all(tuple(size) not in dimensions for size in row['dimensions'])
                for row in short['resolved'].values()), 'short historical map identity overlaps scout dimensions')
    coverage = read('ach-1019-coverage-resolution-v1.json'); check_pins(coverage['scenario_pins'])
    root_refs = read('external-case-refs-audit-v2.json')
    require(not root_refs['external_references'] and not root_refs['missing_absolute_references'],
            'historical case references escape the audited roots')
    relative = read('relative-case-refs-audit-v5.json')
    require(relative['source_sha256'] == digest('external-case-refs-audit-v2.json')
            and len(relative['unresolved']) == 1
            and flatten(root_refs['missing_relative_references']) ==
                flatten(relative['resolved']) + flatten(relative['unresolved']),
            'loose prior references require review')
    for name, rows in relative['unresolved'].items():
        require(file_sha(Path(name)) == coverage['report_sha256'] and len(rows) == len(coverage['cases']),
                'unresolved loose reference is not the pinned coverage report')
    check_pins(relative['pins'])
    old = read('historic-7z-reference-pass-v1.json'); archives = read('historic-7z-reference-pass-v2.json')
    require(not old['limited'] and not archives['limited'] and old['archives'] == archives['archives'] == 375
            and not old['overlaps'] and not archives['overlaps'] and old['errors'] == archives['errors']
            and old['pins'] == archives['pins'], 'historical archive pass changed or found overlap')
    truncated = read('ach-851-truncation-audit-v1.json'); state = read('archived-state-audit-v1.json')
    covered = {next(name for name in archives['errors'] if name.endswith('!' + row['artifact']))
               for row in truncated['resolved']}
    covered.add(next(name for name in archives['errors'] if name.endswith('!' + state['member'])))
    require(covered == set(archives['errors']) and truncated['preflight_sha256'] == state['preflight_sha256'] == preflight_hash,
            'historical archive exceptions are unresolved')
    require(any(name.endswith('ach-851.7z') and value == truncated['archive_sha256']
                for name, value in archives['pins'].items())
            and any(name.endswith('postreach-probe.7z') and value == state['archive_sha256']
                    for name, value in archives['pins'].items())
            and all(row['seed'] not in {case['seed'] for case in cases}
                    and (row['map_size']['x'], row['map_size']['z']) not in dimensions
                    for row in truncated['resolved']), 'archive exception evidence differs')
    refs1 = read('historic-7z-references-v1.json'); refs2 = read('historic-7z-references-v2.json')
    require(refs1['archive_receipt_sha256'] == digest('historic-7z-reference-pass-v1.json')
            and refs2['archive_receipt_sha256'] == digest('historic-7z-reference-pass-v2.json'), 'archive reference pass changed')
    filtered = {name: [r for r in rows if r['reference'].lower().endswith(('.json', '.zip', '.7z'))]
                for name, rows in refs2['references'].items()}
    require({name: rows for name, rows in filtered.items() if rows} == refs1['references'],
            'archive reference passes differ')
    archive_targets = read('historic-7z-reference-targets-v3.json')
    require(archive_targets['source_sha256'] == digest('historic-7z-references-v1.json')
            and archive_targets['archive_audit_sha256'] == digest('historic-7z-reference-pass-v1.json')
            and len(archive_targets['unresolved']) == 1, 'archived references remain unresolved')
    for name, rows in archive_targets['unresolved'].items():
        require(name.endswith('!ach-1019\\fixed-plan-coverage.json') and len(rows) == len(coverage['cases']),
                'unresolved archive reference differs from coverage report')
    check_pins(archive_targets['live_pins'])
    # Archive bytes and indexes are rechecked immediately before reservation.
    check_pins(archives['pins'])
    protected = read('protected-before.json')['files']; require(len(protected) == 93, 'protected list changed')
    check_pins(protected)
    require(file_sha(source) == source_hash and file_sha(registry) == preflight['registry_sha256'],
            'inventory or registry changed during verification')
    evidence_names = (
        'prior-metadata-pins-v3.json', 'prior-structural-geometry-v1.json', 'registry-structural-geometry-v1.json',
        'other-manifest-discovery-v5.json', 'inventory-snapshot-check-v2.json', 'nested-case-discovery-v1.json',
        'large-replay-full-v1.json', 'large-metadata-audit-v2.json', 'legacy-map-discovery-v1.json',
        'all-replay-layout-audit-v3.json', 'case-archive-audit-v2.json', 'additional-case-archive-audit-v1.json',
        'invocation-audit-v2.json', 'shared-input-discovery-v1.json', 'minibar-junction-discovery-v1.json',
        'repository-examples-discovery-v1.json', 'nested-external-discovery-v1.json',
        'repository-roots-discovery-v1.json', 'cache-snapshot-check-v1.json', 'review-cache-replay-audit-v1.json',
        'nested-case-targets-v1.json', 'nested-case-resolutions-v2.json', 'map-reference-formats-v1.json',
        'legacy-map-identity-audit-v1.json', 'ach-1019-coverage-resolution-v1.json',
        'external-case-refs-audit-v2.json', 'relative-case-refs-audit-v5.json',
        'historic-7z-reference-pass-v1.json', 'historic-7z-reference-pass-v2.json',
        'historic-7z-references-v1.json', 'historic-7z-references-v2.json',
        'historic-7z-reference-targets-v3.json', 'ach-851-truncation-audit-v1.json',
        'archived-state-audit-v1.json', 'protected-before.json')
    return {'schema': 'ach-strategy-v3-scout-inventory-v1', 'preflight_sha256': preflight_hash,
            'registry_sha256': preflight['registry_sha256'], 'source_database_sha256': source_hash,
            'cases': len(cases), 'protected_files': len(protected), 'evidence_pins': {name: digest(name) for name in evidence_names},
            'scope': 'recorded historical manifests and pinned inputs; unrecorded native seed derivations remain unknown'}


if __name__ == '__main__':
    print(json.dumps(verify(), indent=2), flush=True)
