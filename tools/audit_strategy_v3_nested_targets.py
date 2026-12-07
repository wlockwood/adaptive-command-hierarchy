"""Resolve paths discovered in nested historical case metadata."""
import hashlib
import json
import ntpath
from pathlib import Path
import sqlite3
from tools.audit_strategy_v3_case_archives import file_sha


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def norm(path):
    text = str(path).replace('/', '\\')
    return ntpath.normpath(text[4:] if text.startswith('\\\\?\\') else text).casefold()


def structured_references(value):
    fields = {'map', 'map_path', 'map_file', 'scenario', 'scenario_path', 'source_study', 'file'}
    stack = [value]
    while stack:
        item = stack.pop()
        if isinstance(item, dict):
            for key, child in item.items():
                if key in fields and isinstance(child, dict):
                    path = child.get('path')
                    if isinstance(path, str) and path.lower().endswith(('.json', '.zip', '.7z')):
                        yield {'field': key + '.path', 'reference': path}
                if isinstance(child, (dict, list)):
                    stack.append(child)
        elif isinstance(item, list):
            stack.extend(item)


def main():
    out = Path('E:/ach/runs/hierarchical-strategy-v3-20261206')
    source = out / 'nested-case-discovery-v1.json'; data = json.loads(source.read_bytes())
    if data['errors']:
        raise ValueError('nested discovery has unresolved errors')
    external_source = out / 'nested-external-discovery-v1.json'
    external = json.loads(external_source.read_bytes())
    if external['errors']:
        raise ValueError('external nested discovery has unresolved errors')
    root_receipt = out / 'external-case-refs-audit-v2.json'
    root_cases = json.loads(root_receipt.read_bytes())['candidate_pins']
    candidates = dict(data['candidates'])
    for name, candidate in external['candidates'].items():
        if name in candidates and candidates[name] != candidate:
            raise ValueError('nested discovery sources disagree')
        candidates[name] = candidate
    cache_receipts, cache_databases = {}, {}
    cache_stems = ('cargo-cache', 'worktree-history', 'nested-target', 'review-target', 'review-cache')
    replay_path = out / 'review-cache-replay-audit-v1.json'
    replay = json.loads(replay_path.read_bytes())
    if replay['unresolved']:
        raise ValueError('review-cache replay audit has unresolved entries')
    for stem in cache_stems:
        receipt_path = out / (stem + '-discovery-v1.json')
        receipt = json.loads(receipt_path.read_bytes()); cache_receipts[str(receipt_path)] = sha(receipt_path)
        if receipt['preflight_sha256'] != sha(out / 'scout-layout-preflight-v1.json'):
            raise ValueError('cache discovery uses a different scout preflight')
        if receipt['errors'] and (stem != 'review-cache' or set(receipt['errors']) != set(replay['resolved'])):
            raise ValueError('cache discovery has unresolved errors')
        for name, candidate in receipt['candidates'].items():
            base = candidate['base'] or {}
            if base.get('seed_hits') or base.get('structural_hits') or candidate['legacy']:
                raise ValueError('cache contains a possible scout seed or geometry match')
            nested = candidate['nested']
            if nested:
                if name in candidates and candidates[name] != nested:
                    raise ValueError('nested case discovery receipts disagree')
                candidates[name] = nested
    for filename, digest in root_cases.items():
        if filename in candidates:
            continue
        path = Path(filename); content = path.read_bytes()
        if hashlib.sha256(content).hexdigest() != digest:
            raise ValueError('root case metadata changed')
        references = list(structured_references(json.loads(content.decode('utf-8-sig'))))
        if references:
            candidates[filename] = {'sha256': digest, 'references': references, 'structured_only': True}
    db = sqlite3.connect(f'file:{(out / "other-manifest-discovery-v5.sqlite").as_posix()}?mode=ro', uri=True)
    known = {norm(row[0]) for row in db.execute('SELECT path FROM files')}
    db.close()
    for stem in cache_stems:
        database = out / (stem + '-discovery-v1.sqlite')
        cache_databases[str(database)] = file_sha(database)
        if stem == 'review-cache' and (cache_databases[str(database)] != replay['database_sha256']
                or cache_receipts[str(out / (stem + '-discovery-v1.json'))] != replay['review_receipt_sha256']):
            raise ValueError('review replay evidence refers to a different inventory')
        db = sqlite3.connect(f'file:{database.as_posix()}?mode=ro', uri=True)
        receipt = json.loads((out / (stem + '-discovery-v1.json')).read_bytes())
        if db.execute('SELECT count(*) FROM files').fetchone()[0] != receipt['files']:
            raise ValueError('cache database and receipt differ')
        seen_candidates, seen_errors = set(), set()
        for name, base, nested, legacy, error in db.execute('SELECT path,base,nested,legacy,error FROM files'):
            known.add(norm(name))
            if base is not None or nested is not None or legacy != '[]':
                actual = {'base': json.loads(base) if base else None,
                          'nested': json.loads(nested) if nested else None, 'legacy': json.loads(legacy)}
                if receipt['candidates'].get(name) != actual:
                    raise ValueError('cache candidate differs from its discovery database')
                seen_candidates.add(name)
            if error is not None:
                if receipt['errors'].get(name) != error:
                    raise ValueError('cache error differs from its discovery database')
                seen_errors.add(name)
        if seen_candidates != set(receipt['candidates']) or seen_errors != set(receipt['errors']):
            raise ValueError('cache receipt omits database records')
        db.close()
        if file_sha(database) != cache_databases[str(database)]:
            raise ValueError('cache database changed during reference audit')
    for receipt in ('shared-input-discovery-v1.json', 'minibar-junction-discovery-v1.json',
                    'repository-examples-discovery-v1.json', 'repository-roots-discovery-v1.json'):
        known.update(norm(name) for name in json.loads((out / receipt).read_bytes())['pins'])
    audit = json.loads((out / 'historic-7z-reference-pass-v1.json').read_bytes())
    index = {}
    for name in audit['pins']:
        if not name.lower().endswith('.7z'):
            continue
        manifest = Path(name).with_suffix('.manifest.json')
        if sha(manifest) != audit['pins'][str(manifest)]:
            raise ValueError('archive index changed')
        for item in json.loads(manifest.read_bytes()):
            index.setdefault(norm(item['path']), []).append((name, item['sha256']))
    resolved, missing, pins = {}, {}, {}
    original_runs = norm('D:/code/BAR/adaptive-command-hierarchy/runs') + '\\'
    for filename, candidate in candidates.items():
        source_path = Path(filename)
        if sha(source_path) != candidate['sha256']:
            raise ValueError('nested case metadata changed')
        entries = candidate['references']
        if not candidate.get('structured_only'):
            entries += list(structured_references(json.loads(source_path.read_bytes())))
        for entry in entries:
            raw = entry['reference']; ref = norm(raw); live = []; archived = []; member = ref
            if ntpath.isabs(ref):
                if ref.startswith(original_runs):
                    suffix = ref[len(original_runs):]
                    member = suffix
                    live.append(Path('E:/ach/runs') / Path(suffix))
                    archived = index.get(suffix, [])
                else:
                    live.append(Path(raw.removeprefix('\\\\?\\')))
            else:
                for parent in (source_path.parent, source_path.parent.parent):
                    for subdir in ('', 'inputs', 'maps', 'inputs/maps'):
                        live.append(parent / subdir / raw)
            targets = ['archive:' + a + '!' + member + '#' + h for a, h in archived]
            for path in live:
                if path.is_file():
                    actual = path.resolve(strict=True)
                    if norm(actual) in known:
                        pins[str(actual)] = sha(actual); targets.append('live:' + str(actual))
            record = dict(entry, targets=targets)
            (resolved if targets else missing).setdefault(filename, []).append(record)
    result = {'source_sha256': sha(source), 'external_source_sha256': sha(external_source),
              'root_case_receipt_sha256': sha(root_receipt),
              'cache_receipts': cache_receipts, 'cache_databases': cache_databases,
              'review_replay_receipt_sha256': sha(replay_path),
              'resolved': resolved, 'unresolved': missing,
              'target_pins': pins, 'inventory_complete': False,
              'limitation': 'References outside audited roots and missing paths remain unresolved.'}
    with (out / 'nested-case-targets-v1.json').open('x', encoding='utf-8') as stream:
        json.dump(result, stream, indent=2)
    print('Resolved', sum(map(len, resolved.values())), 'nested references;',
          sum(map(len, missing.values())), 'unresolved.', flush=True)


if __name__ == '__main__':
    main()
