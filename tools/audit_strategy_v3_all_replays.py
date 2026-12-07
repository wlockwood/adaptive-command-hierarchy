"""Compare every discovered loose replay's map header with v3 scout layouts."""
import hashlib
import json
from pathlib import Path
import re
import sqlite3

from tools.audit_strategy_v3_large_replays import location_signature, targets


def legacy_replay_dimensions(replay, manifest, target_dimensions):
    """A legacy replay and its configuration must agree on distinct dimensions."""
    size = replay.get('map_size'); config = manifest.get('configuration', {})
    if (replay.get('schema_version') != 1 or not isinstance(size, dict)
            or size != config.get('map_size') or 'x' not in size or 'z' not in size
            or (size['x'], size['z']) in target_dimensions):
        raise ValueError('legacy replay map dimensions are not independently distinct')
    location_signature({'width': size['x'], 'depth': size['z'], 'metal_nodes': []})


def empty_test_fixture(replay, result, checks):
    return (replay.get('schema_version') == 1 and replay.get('capture_mode') == 'live_native_pass'
            and replay.get('opening') == {} and replay.get('frames') == []
            and result.get('sides') == [] and result.get('referee') == {}
            and str(result.get('seed')) == str(replay.get('seed'))
            and result.get('ticks') == replay.get('final_tick') and checks.get('native_calls') == 0)


def main():
    root = Path('E:/ach/runs/hierarchical-strategy-v3-20261206')
    preflight = root / 'scout-layout-preflight-v1.json'; preflight_raw = preflight.read_bytes()
    database = root / 'other-manifest-discovery-v5.sqlite'
    db = sqlite3.connect(f'file:{database.as_posix()}?mode=ro', uri=True)
    rows = db.execute("SELECT path, size, mtime FROM files WHERE lower(path) LIKE '%\\replay.json'").fetchall()
    wanted = targets(root); dimensions = {(width, depth) for width, depth, _ in wanted}
    distinct, unresolved, manifest_pins, nonphysical_fixtures = {}, {}, {}, []
    for index, (name, size, mtime) in enumerate(rows, 1):
        path = Path(name)
        try:
            stat = path.stat()
            if (stat.st_size, stat.st_mtime_ns) != (size, mtime):
                raise ValueError('replay changed since discovery')
            digest = hashlib.sha256()
            with path.open('rb') as stream:
                head = stream.read(64 * 1024 * 1024); digest.update(head)
                for block in iter(lambda: stream.read(1024 * 1024), b''):
                    digest.update(block)
            match = re.match(rb'\s*\{\s*"battlefield"\s*:\s*', head)
            if match is None:
                if size == 0:
                    manifest_path = path.parent / 'manifest.json'; manifest_raw = manifest_path.read_bytes()
                    manifest = json.loads(manifest_raw); map_path = path.parent / manifest['frozen_inputs']['map']
                    map_raw = map_path.read_bytes()
                    if hashlib.sha256(map_raw).hexdigest() != manifest['effective_plan']['inputs']['map_sha256']:
                        raise ValueError('empty replay native map differs from its manifest')
                    if location_signature(json.loads(map_raw)) in wanted:
                        raise ValueError('empty replay native map needs a full comparison')
                    manifest_pins[str(manifest_path)] = hashlib.sha256(manifest_raw).hexdigest()
                    manifest_pins[str(map_path)] = hashlib.sha256(map_raw).hexdigest()
                else:
                    if size > len(head):
                        raise ValueError('legacy replay exceeds the bounded parser limit')
                    replay = json.loads(head.decode('utf-8-sig'))
                    manifest_path = path.parent / 'manifest.json'
                    if manifest_path.is_file():
                        manifest_raw = manifest_path.read_bytes()
                        legacy_replay_dimensions(replay, json.loads(manifest_raw), dimensions)
                        manifest_pins[str(manifest_path)] = hashlib.sha256(manifest_raw).hexdigest()
                    else:
                        result_path = path.parent / 'result.json'; checks_path = path.parent.parent / 'checks.json'
                        result_raw, checks_raw = result_path.read_bytes(), checks_path.read_bytes()
                        if not empty_test_fixture(replay, json.loads(result_raw), json.loads(checks_raw)):
                            raise ValueError('replay has no verifiable map or nonphysical fixture evidence')
                        nonphysical_fixtures.append(name)
                        manifest_pins[str(result_path)] = hashlib.sha256(result_raw).hexdigest()
                        manifest_pins[str(checks_path)] = hashlib.sha256(checks_raw).hexdigest()
            else:
                battlefield, _ = json.JSONDecoder().raw_decode(head.decode('utf-8-sig'), match.end())
                if battlefield.get('schema_version') != 1 or location_signature(battlefield) in wanted:
                    raise ValueError('replay needs a full geometry comparison')
            if (path.stat().st_size, path.stat().st_mtime_ns) != (size, mtime):
                raise ValueError('replay changed during audit')
            distinct[name] = digest.hexdigest()
        except Exception as exc:
            unresolved[name] = str(exc)
        if index % 100 == 0:
            print('Audited', index, 'replay headers;', len(unresolved), 'unresolved', flush=True)
    db.close()
    if preflight.read_bytes() != preflight_raw:
        raise ValueError('scout preflight changed')
    output = root / 'all-replay-layout-audit-v3.json'
    with output.open('x', encoding='utf-8') as stream:
        json.dump({'records': len(rows), 'distinct_replay_pins': distinct, 'manifest_pins': manifest_pins,
                   'unresolved': unresolved, 'nonphysical_fixtures': nonphysical_fixtures,
                   'preflight_sha256': hashlib.sha256(preflight_raw).hexdigest(),
                   'inventory_complete': False}, stream, indent=2)
    print('Audited', len(rows), 'replay headers;', len(unresolved), 'unresolved', flush=True)


if __name__ == '__main__':
    main()
