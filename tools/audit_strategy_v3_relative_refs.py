"""Resolve historical relative case references against pinned, scanned assets.

This is supporting evidence, not a complete inventory or capture permission.
"""
import collections
import hashlib
import json
from pathlib import Path
import sqlite3
from tools.strategy_v3_preregistration import _legacy_synthetic_map_bytes


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def objects(value):
    if isinstance(value, dict):
        yield value
        for child in value.values():
            yield from objects(child)
    elif isinstance(value, list):
        for child in value:
            yield from objects(child)


def main():
    out = Path('E:/ach/runs/hierarchical-strategy-v3-20261206')
    source = out / 'external-case-refs-audit-v2.json'
    metadata = json.loads(source.read_bytes())
    geometry_receipt = out / 'prior-direct-geometry-v4.json'
    geometry = json.loads(geometry_receipt.read_bytes())
    geometry_pins = geometry['map_pins']
    db = sqlite3.connect(f'file:{(out / "other-manifest-discovery-v5.sqlite").as_posix()}?mode=ro', uri=True)
    index = collections.defaultdict(list)
    for (name,) in db.execute('SELECT path FROM files WHERE error IS NULL'):
        index[Path(name).name.casefold()].append(Path(name))
    db.close()
    resolved, unresolved, pins = {}, {}, {}
    keys = {'map', 'map_path', 'map_file', 'scenario', 'scenario_path', 'source_study', 'file'}
    for name, refs in metadata['missing_relative_references'].items():
        path = Path(name)
        if digest(path) != metadata['candidate_pins'][name]:
            raise ValueError('historical metadata changed')
        data = json.loads(path.read_text(encoding='utf-8-sig'))
        needed = collections.Counter((entry['field'], entry['reference']) for entry in refs)
        for item in objects(data):
            for key in keys & item.keys():
                reference = item[key]
                if not isinstance(reference, str) or not needed[(key, reference)]:
                    continue
                needed[(key, reference)] -= 1
                candidates = index[Path(reference).name.casefold()]
                expected = item.get(key + '_sha256')
                if key == 'map' and isinstance(data.get('map_sha256'), dict):
                    expected = data['map_sha256'].get(reference, expected)
                if key == 'map' and isinstance(data.get('map_paths'), dict):
                    absolute_map = data['map_paths'].get(item.get('id'))
                    if isinstance(absolute_map, str):
                        expected = data.get('input_sha256', {}).get(absolute_map, expected)
                        prefix = 'D:/code/BAR/adaptive-command-hierarchy/runs/'
                        normalized = absolute_map.replace('\\', '/')
                        if normalized.casefold().startswith(prefix.casefold()):
                            candidates = [Path('E:/ach/runs/' + normalized[len(prefix):])]
                # A scenario and a file field often name the same asset; the
                # scenario hash is explicit evidence for the relative name.
                if key == 'file' and Path(str(item.get('scenario', ''))).name == Path(reference).name:
                    expected = item.get('scenario_sha256', expected)
                scenario = item.get('scenario')
                scenario_path = scenario.get('path') if isinstance(scenario, dict) else scenario
                if key == 'file' and isinstance(scenario_path, str) and scenario_path.replace('\\', '/').endswith(reference.replace('\\', '/')):
                    expected = (scenario.get('sha256') if isinstance(scenario, dict)
                                else item.get('scenario_sha256', item.get('sha256', expected)))
                    old_prefix = 'D:/code/BAR/adaptive-command-hierarchy/'
                    normalized = scenario_path.replace('\\', '/')
                    if normalized.casefold().startswith((old_prefix + 'runs/').casefold()):
                        candidates = [Path('E:/ach/' + normalized[len(old_prefix):])]
                    elif normalized.casefold().startswith((old_prefix + 'examples/').casefold()):
                        candidates = [Path(normalized)]
                matches = []
                immutable = data.get('immutable_sha256', {}) if isinstance(data, dict) else {}
                if not expected and isinstance(immutable, dict):
                    suffix = ('fresh/inputs/' if key == 'map_file' else 'fresh/') + reference
                    pinned = [value for prior, value in immutable.items()
                              if prior.replace('\\', '/').casefold().endswith('/' + suffix.casefold())]
                    if len(pinned) == 1:
                        expected = pinned[0]
                        specific = path.parent / suffix
                        candidates = [specific] if specific.is_file() else []
                if isinstance(expected, str) and len(expected) == 64:
                    for candidate in candidates:
                        if not candidate.is_file():
                            continue
                        actual = digest(candidate)
                        if actual == expected:
                            matches.append(str(candidate)); pins[str(candidate)] = actual
                if not matches and key == 'map':
                    candidate = path.parent / 'maps' / reference
                    if str(candidate) in geometry_pins and digest(candidate) == geometry_pins[str(candidate)]:
                        matches.append(str(candidate)); pins[str(candidate)] = geometry_pins[str(candidate)]
                    receipt_key = str(path.parent.parent / 'receipt.json') + ' / ' + reference
                    if not matches and candidate.is_file() and receipt_key in geometry['reconstructed_map_pins']:
                        recovered = _legacy_synthetic_map_bytes(candidate.read_bytes())
                        if recovered and hashlib.sha256(recovered).hexdigest() == geometry['reconstructed_map_pins'][receipt_key]:
                            matches.append(str(candidate)); pins[str(candidate)] = digest(candidate)
                    if not matches and expected:
                        reconstructed = [name for name, value in geometry['reconstructed_map_pins'].items()
                                         if value == expected and name.endswith(' / ' + reference)]
                        matches.extend('reconstructed:' + name for name in reconstructed)
                if not matches and reference.startswith('examples/'):
                    for ancestor in path.parents:
                        candidate = ancestor / reference
                        if candidate in candidates and candidate.is_file():
                            matches.append(str(candidate)); pins[str(candidate)] = digest(candidate)
                            break
                record = {'field': key, 'reference': reference, 'expected_sha256': expected,
                          'matching_paths': matches, 'basename_candidates': len(candidates)}
                (resolved if matches else unresolved).setdefault(name, []).append(record)
        if any(needed.values()):
            raise ValueError('relative reference report does not match source')
    result = {'source_sha256': digest(source), 'geometry_receipt_sha256': digest(geometry_receipt),
              'resolved': resolved, 'unresolved': unresolved,
              'pins': pins, 'inventory_complete': False,
              'limitation': 'Unresolved references and archived references remain open; this is not capture authorization.'}
    with (out / 'relative-case-refs-audit-v5.json').open('x', encoding='utf-8') as stream:
        json.dump(result, stream, indent=2)
    print('Resolved', sum(map(len, resolved.values())), 'references; unresolved',
          sum(map(len, unresolved.values())), flush=True)


if __name__ == '__main__':
    main()
