"""Stream indexed historical 7z inputs without restoring archived files."""
import argparse
import gzip
import hashlib
import io
import json
import os
from pathlib import Path
import re
import subprocess
import tarfile
import zipfile

from tools.audit_strategy_v3_case_archives import file_sha, sha
from tools.audit_strategy_v3_all_replays import legacy_replay_dimensions
from tools.audit_strategy_v3_large_replays import location_signature, targets
from tools.strategy_v3_legacy_map import find_matching_dimensions
from tools.strategy_v3_preregistration import geometry_identity

MAX_BUFFER = 64 * 1024 * 1024
TOOL = Path('C:/Program Files/7-Zip/7z.exe')


def large_replay_identity(head, tail):
    """Read a replay's bounded public map header or legacy root dimensions."""
    match = re.match(rb'\s*\{\s*"battlefield"\s*:\s*', head)
    if match is not None:
        battlefield, _ = json.JSONDecoder().raw_decode(head.decode('utf-8-sig'), match.end())
        if battlefield.get('schema_version') != 1:
            raise ValueError('unsupported compiled replay map')
        return 'compiled', battlefield
    if re.match(rb'\s*\{\s*"decisions"\s*:', head) is None:
        raise ValueError('unrecognized oversized replay header')
    matches = list(re.finditer(rb'(?m)^  "map_size":\s*(\{[^{}]*\}),\s*\r?\n  "name":', tail))
    schema = re.search(rb'(?m)^  "schema_version":\s*1\s*,', tail)
    if len(matches) != 1 or schema is None or not re.search(rb'\}\s*\Z', tail):
        raise ValueError('oversized legacy replay root metadata is incomplete')
    return 'legacy', {'schema_version': 1, 'map_size': json.loads(matches[0].group(1))}


def inspect_json(data, name, seeds, layouts, locations):
    seed_hits = sorted({int(m.group()) for m in seeds.finditer(data)})
    possible = ((b'"width"' in data and b'"depth"' in data and b'"metal_nodes"' in data)
                or (b'"map_size"' in data and b'"metal_spots"' in data and b'"terrain"' in data)
                or b'\\u' in data)
    if not possible:
        return seed_hits, []
    if len(data) > 16 * 1024 * 1024:
        raise ValueError('JSON exceeds bounded semantic parser limit')
    value = json.loads(data.decode('utf-8-sig')); stack = [value]; matches = []
    if find_matching_dimensions(value, {(width, depth) for width, depth, _ in locations}):
        raise ValueError('legacy map dimensions match a scout; full geometry comparison required')
    while stack:
        item = stack.pop()
        if isinstance(item, dict):
            if all(k in item for k in ('width', 'depth', 'metal_nodes')):
                if geometry_identity(item) in layouts:
                    matches.append(name)
            stack.extend(item.values())
        elif isinstance(item, list):
            stack.extend(item)
    return seed_hits, matches


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--limit', type=int, default=0)
    parser.add_argument('--output', type=Path)
    args = parser.parse_args()
    if args.limit < 0:
        raise ValueError('negative archive limit')
    out = Path('E:/ach/runs/hierarchical-strategy-v3-20261206')
    root = Path('E:/ach/runs/archive-results-2026-10-26/archives')
    preflight = out / 'scout-layout-preflight-v1.json'; preflight_raw = preflight.read_bytes()
    rows = json.loads(preflight_raw)['cases']; values = [str(row['seed']).encode() for row in rows]
    seed_pattern = re.compile(rb'(?<![0-9])(?:' + b'|'.join(values) + rb')(?![0-9])')
    seed_prefix = os.path.commonprefix(values); layouts = {row['structural_geometry_sha256'] for row in rows}
    locations = targets(out); archives = sorted(root.glob('*.7z')); archives = archives[:args.limit or None]
    errors, overlaps, pins, counters = {}, [], {}, {'members': 0, 'json': 0, 'nested': 0}

    companion_manifests, legacy_replays = {}, []

    def inspect_bytes(data, name):
        if name.lower().endswith('.json'):
            counters['json'] += 1
            if name.lower().endswith('manifest.json'):
                value = json.loads(data.decode('utf-8-sig'))
                companion_manifests[str(Path(name).parent).casefold()] = value
            if name.lower().endswith('replay.json'):
                if len(data) > 16 * 1024 * 1024:
                    raise ValueError('replay exceeds bounded semantic parser limit')
                replay = json.loads(data.decode('utf-8-sig'))
                battlefield = replay.get('battlefield') if isinstance(replay, dict) else None
                if battlefield is not None:
                    if battlefield.get('schema_version') != 1 or location_signature(battlefield) in locations:
                        raise ValueError('compiled replay map requires full comparison')
                elif isinstance(replay, dict) and 'map_size' in replay:
                    legacy_replays.append((name, {'schema_version': replay.get('schema_version'),
                                                  'map_size': replay['map_size']}))
                else:
                    raise ValueError('replay has no supported map identity')
                hits = sorted({int(match.group()) for match in seed_pattern.finditer(data)})
                if hits:
                    overlaps.append({'path': name, 'seeds': hits, 'layout_match': False})
                return
            hits, matches = inspect_json(data, name, seed_pattern, layouts, locations)
            if hits or matches:
                overlaps.append({'path': name, 'seeds': hits, 'layout_match': bool(matches)})
        elif name.lower().endswith('.zip'):
            counters['nested'] += 1
            with zipfile.ZipFile(io.BytesIO(data)) as nested:
                for info in nested.infolist():
                    if info.is_dir():
                        continue
                    child = name + '!' + info.filename
                    if info.filename.lower().endswith('.json'):
                        if info.file_size > MAX_BUFFER:
                            errors[child] = 'nested JSON exceeds bounded parser limit'
                        else:
                            inspect_bytes(nested.read(info), child)
                    elif info.filename.lower().endswith(('.zip', '.7z', '.gz')):
                        errors[child] = 'nested archive requires separate audit'
        elif name.lower().endswith('.gz'):
            counters['nested'] += 1
            with gzip.GzipFile(fileobj=io.BytesIO(data)) as stream:
                expanded = stream.read(MAX_BUFFER + 1)
            if len(expanded) > MAX_BUFFER:
                errors[name] = 'gzip input exceeds bounded parser limit'; return
            if name.lower().endswith('.jsonl.gz'):
                for number, line in enumerate(expanded.splitlines(), 1):
                    if line.strip():
                        inspect_bytes(line, name + f'!line-{number}.json')
                return
            try:
                archive = tarfile.open(fileobj=io.BytesIO(expanded), mode='r:')
            except tarfile.TarError:
                errors[name] = 'gzip content is not a recognized tar archive'; return
            with archive:
                for item in archive:
                    if not item.isfile():
                        continue
                    child = name + '!' + item.name
                    if item.name.lower().endswith('.json'):
                        if item.size > MAX_BUFFER:
                            errors[child] = 'nested JSON exceeds bounded parser limit'
                        else:
                            inspect_bytes(archive.extractfile(item).read(), child)
                    elif item.name.lower().endswith(('.zip', '.7z', '.gz')):
                        errors[child] = 'nested archive requires separate audit'

    for number, archive in enumerate(archives, 1):
        process = None
        companion_manifests.clear(); legacy_replays.clear()
        try:
            manifest = root / (archive.stem + '.manifest.json')
            verification = root / (archive.stem + '.verification.json')
            manifest_raw = manifest.read_bytes(); verify_raw = verification.read_bytes()
            index = {row['path'].casefold(): row for row in json.loads(manifest_raw)}
            archive_hash = file_sha(archive)
            if archive_hash != json.loads(verify_raw)['archive_sha256']:
                raise ValueError('archive differs from its verification receipt')
            pins[str(archive)] = archive_hash; pins[str(manifest)] = sha(manifest_raw); pins[str(verification)] = sha(verify_raw)
            command = [str(TOOL), 'l', '-slt', '-ba', '-r', str(archive), '*.json', '*.zip', '*.gz']
            listing = subprocess.check_output(command, encoding='utf-8', errors='strict')
            entries = []
            for block in listing.replace('\r\n', '\n').split('\n\n'):
                fields = dict(line.split(' = ', 1) for line in block.splitlines() if ' = ' in line)
                name = fields.get('Path', '')
                if name.lower().endswith(('.json', '.zip', '.gz')):
                    entries.append((name, int(fields['Size'])))
            expected = {key for key in index if key.endswith(('.json', '.zip', '.gz'))}
            if len(entries) != len(expected) or {name.casefold() for name, _ in entries} != expected:
                raise ValueError('archive listing differs from its manifest')
            process = subprocess.Popen([str(TOOL), 'x', '-so', '-r', str(archive), '*.json', '*.zip', '*.gz'],
                                       stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
            for name, size in entries:
                row = index[name.casefold()]
                if size != row['bytes']:
                    raise ValueError('archive member size differs from its manifest')
                remaining = size; digest = hashlib.sha256(); head = bytearray(); hits = set(); carry = b''; tail = b''
                while remaining:
                    block = process.stdout.read(min(1024 * 1024, remaining))
                    if not block:
                        raise ValueError('archive stream ended early')
                    remaining -= len(block); digest.update(block)
                    window = carry + block
                    if seed_prefix in window:
                        hits.update(int(match.group()) for match in seed_pattern.finditer(window))
                    carry = window[-128:]
                    if name.lower().endswith('replay.json') and size > 16 * 1024 * 1024:
                        tail = (tail + block)[-2 * 1024 * 1024:]
                    if len(head) < MAX_BUFFER:
                        head.extend(block[:MAX_BUFFER - len(head)])
                if digest.hexdigest() != row['sha256']:
                    raise ValueError('archive member differs from its manifest hash')
                counters['members'] += 1; label = str(archive) + '!' + name
                if hits:
                    overlaps.append({'path': label, 'seeds': sorted(hits), 'layout_match': False})
                try:
                    if name.lower().endswith('replay.json') and size > 16 * 1024 * 1024:
                        kind, identity = large_replay_identity(head, tail)
                        if kind == 'compiled':
                            if location_signature(identity) in locations:
                                raise ValueError('oversized replay needs full geometry comparison')
                        else:
                            legacy_replays.append((label, identity))
                        counters['json'] += 1
                    elif size <= MAX_BUFFER:
                        inspect_bytes(bytes(head), label)
                    else:
                        raise ValueError('oversized archived member requires separate audit')
                except Exception as exc:
                    errors[label] = str(exc)
            if process.stdout.read(1) or process.wait() != 0:
                raise ValueError('archive stream contains unexpected data or failed')
            dimensions = {(width, depth) for width, depth, _ in locations}
            for name, replay in legacy_replays:
                try:
                    manifest = companion_manifests[str(Path(name).parent).casefold()]
                    legacy_replay_dimensions(replay, manifest, dimensions)
                except Exception as exc:
                    errors[name] = str(exc)
        except Exception as exc:
            errors[str(archive)] = str(exc)
            if process is not None and process.poll() is None:
                process.kill(); process.wait()
        if number % 10 == 0:
            print('Audited', number, '7z archives;', counters['members'], 'members;', len(errors), 'unresolved', flush=True)
    if preflight.read_bytes() != preflight_raw:
        raise ValueError('scout preflight changed')
    result = {'archives': len(archives), **counters, 'pins': pins, 'errors': errors, 'overlaps': overlaps,
              'preflight_sha256': sha(preflight_raw), 'tool_sha256': file_sha(TOOL),
              'limited': bool(args.limit), 'inventory_complete': False,
              'limitation': 'Only indexed JSON and nested ZIP/gzip inputs; unrecognized archives remain unresolved.'}
    target = (args.output if args.output is not None else
              out / ('historic-7z-audit-benchmark.json' if args.limit else 'historic-7z-audit-v4.json')).resolve()
    if out.resolve() not in target.parents:
        raise ValueError('archive audit output must be in the run directory')
    with target.open('x', encoding='utf-8') as stream:
        json.dump(result, stream, indent=2)
    print('Audited', len(archives), '7z archives;', counters['members'], 'members;', len(errors),
          'unresolved;', len(overlaps), 'overlaps', flush=True)


if __name__ == '__main__':
    main()
