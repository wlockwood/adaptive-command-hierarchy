"""Classify one large archived campaign state without parsing its outcomes."""
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess

from tools.audit_strategy_v3_case_archives import file_sha


def main():
    root = Path('E:/ach/runs/archive-results-2026-10-26/archives')
    out = Path('E:/ach/runs/hierarchical-strategy-v3-20261206')
    archive = root / 'postreach-probe.7z'; index_path = root / 'postreach-probe.manifest.json'
    verification = root / 'postreach-probe.verification.json'
    member = r'postreach-probe\minibar\.quality-work\diverse-pilot-before-compaction\runs\pilot\state.json'
    index_raw, verify_raw = index_path.read_bytes(), verification.read_bytes()
    index = {row['path'].casefold(): row for row in json.loads(index_raw)}
    if file_sha(archive) != json.loads(verify_raw)['archive_sha256']:
        raise ValueError('state archive differs from its verification receipt')
    preflight = out / 'scout-layout-preflight-v1.json'; preflight_raw = preflight.read_bytes()
    values = [str(row['seed']).encode() for row in json.loads(preflight_raw)['cases']]
    pattern = re.compile(rb'(?<![0-9])(?:' + b'|'.join(values) + rb')(?![0-9])')
    prefix = os.path.commonprefix(values)
    process = subprocess.Popen(['C:/Program Files/7-Zip/7z.exe', 'x', '-so', str(archive), member],
                               stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
    digest = hashlib.sha256(); carry = b''; head = b''; flags = set(); hits = set(); size = 0
    tokens = (b'"cases"', b'"width"', b'"depth"', b'"metal_nodes"', b'"map_size"',
              b'"metal_spots"', b'"terrain"', b'\\u')
    while block := process.stdout.read(1024 * 1024):
        if not head:
            head = block[:1024]
        size += len(block); digest.update(block); window = carry + block
        for token in tokens:
            if token in window:
                flags.add(token)
        if prefix in window:
            hits.update(int(match.group()) for match in pattern.finditer(window))
        carry = window[-128:]
    if (process.wait() != 0 or digest.hexdigest() != index[member.casefold()]['sha256']
            or size != index[member.casefold()]['bytes']):
        raise ValueError('archived state differs from its indexed member')
    if (re.match(rb'\s*\{\s*"format"\s*:\s*"minibar-campaign-state"\s*,\s*"version"\s*:\s*1\s*,', head)
            is None or flags or hits):
        raise ValueError('state contains a possible panel, embedded map, target seed, or unsupported format')
    if preflight.read_bytes() != preflight_raw:
        raise ValueError('scout preflight changed')
    receipt = {'member': member, 'member_sha256': digest.hexdigest(), 'bytes': size,
               'archive_sha256': file_sha(archive), 'index_sha256': hashlib.sha256(index_raw).hexdigest(),
               'verification_sha256': hashlib.sha256(verify_raw).hexdigest(),
               'preflight_sha256': hashlib.sha256(preflight_raw).hexdigest(),
               'classification': 'campaign state with no panel or embedded map fields',
               'inventory_complete': False}
    with (out / 'archived-state-audit-v1.json').open('x', encoding='utf-8') as stream:
        json.dump(receipt, stream, indent=2)
    print('Verified archived campaign state: no panel/map fields or scout seed matches.', flush=True)


if __name__ == '__main__':
    main()
