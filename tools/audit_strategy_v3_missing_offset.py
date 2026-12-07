"""Resolve an old missing test-map reference using its indexed archive copy."""
import hashlib
import json
from pathlib import Path
import subprocess

from tools.audit_strategy_v3_case_archives import file_sha
from tools.audit_strategy_v3_large_replays import location_signature, targets


def main():
    out = Path('E:/ach/runs/hierarchical-strategy-v3-20261206')
    root = Path('E:/ach/runs/archive-results-2026-10-26/archives'); archive = root / 'ach-1011.7z'
    manifest = root / 'ach-1011.manifest.json'; verification = root / 'ach-1011.verification.json'
    member = r'ach-1011\work\examples\selection-development\inputs\offset-cover.json'
    index_raw, verify_raw = manifest.read_bytes(), verification.read_bytes()
    index = {row['path'].casefold(): row for row in json.loads(index_raw)}
    archive_hash = file_sha(archive)
    if archive_hash != json.loads(verify_raw)['archive_sha256']:
        raise ValueError('archive changed')
    raw = subprocess.check_output(['C:/Program Files/7-Zip/7z.exe', 'x', '-so', str(archive), member])
    if hashlib.sha256(raw).hexdigest() != index[member.casefold()]['sha256']:
        raise ValueError('archived map differs from its manifest')
    fnv = 14695981039346656037
    for byte in raw:
        fnv = ((fnv ^ byte) * 1099511628211) & ((1 << 64) - 1)
    map_id = f'{fnv:016x}'; world = json.loads(raw)
    world.setdefault('metal_nodes', [])
    if location_signature(world) in targets(out):
        raise ValueError('archived test map needs a full geometry comparison')
    reports = (
        '66840-1792631823599893400', '66848-1792631224501079600',
    )
    pins, matching_cases = {}, 0
    for folder in reports:
        path = Path('E:/ach/runs/ach-1011/work/target/baseline-cli-tests') / folder / 'development/baseline-report.json'
        data = path.read_bytes(); report = json.loads(data); pins[str(path)] = hashlib.sha256(data).hexdigest()
        for case in report['cases']:
            config = case['configuration']; map_path = config.get('map_path')
            if isinstance(map_path, str) and map_path.lower().endswith('selection-development\\inputs\\offset-cover.json'):
                if (case['external_sources']['map_fingerprint'] != map_id
                        or config['map_size'] != {'x': world['width'], 'z': world['depth']}):
                    raise ValueError('test report does not bind the archived map')
                matching_cases += 1
    if matching_cases == 0:
        raise ValueError('no test cases bind the missing map')
    receipt = {'member': member, 'map_sha256': hashlib.sha256(raw).hexdigest(), 'map_fnv64': map_id,
               'archive_sha256': archive_hash, 'index_sha256': hashlib.sha256(index_raw).hexdigest(),
               'verification_sha256': hashlib.sha256(verify_raw).hexdigest(), 'report_pins': pins,
               'matching_cases': matching_cases, 'preflight_sha256': file_sha(out/'scout-layout-preflight-v1.json'),
               'inventory_complete': False}
    with (out / 'missing-offset-map-audit-v1.json').open('x', encoding='utf-8') as stream:
        json.dump(receipt, stream, indent=2)
    print('Verified archived offset-cover map against', matching_cases, 'test case references.', flush=True)


if __name__ == '__main__':
    main()
