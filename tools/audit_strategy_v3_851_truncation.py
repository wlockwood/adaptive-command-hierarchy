"""Resolve three disk-full archive artifacts through their frozen input scripts."""
import hashlib
import json
from pathlib import Path
import subprocess

from tools.audit_strategy_v3_large_replays import targets
from tools.audit_strategy_v3_case_archives import file_sha


def main():
    out = Path('E:/ach/runs/hierarchical-strategy-v3-20261206')
    root = Path('E:/ach/runs/archive-results-2026-10-26/archives')
    archive = root / 'ach-851.7z'; index_path = root / 'ach-851.manifest.json'
    verification_path = root / 'ach-851.verification.json'
    index_raw, verify_raw = index_path.read_bytes(), verification_path.read_bytes()
    index = {row['path'].casefold(): row for row in json.loads(index_raw)}
    if file_sha(archive) != json.loads(verify_raw)['archive_sha256']:
        raise ValueError('ach-851 archive changed')
    tool = Path('C:/Program Files/7-Zip/7z.exe'); pins = {}
    def read(member):
        raw = subprocess.check_output([str(tool), 'x', '-so', str(archive), member])
        digest = hashlib.sha256(raw).hexdigest()
        if digest != index[member.casefold()]['sha256']:
            raise ValueError('archived artifact differs from its manifest')
        pins[member] = digest
        return raw
    source = "src=root/'examples/bar-formation-combat/development/raid-ringed-nest.json'"
    for script in ('pilot-user-candidate.py', 'pilot-cooperative.py'):
        text = read('ach-851\\' + script).decode()
        if source not in text or 'for seed in [31,43]' not in text or "scenario=outroot/f'{mode}-line{int(line)}.json'" not in text:
            raise ValueError('frozen pilot does not establish the expected scenario and seed recipe')
    dimensions = {(width, depth) for width, depth, _ in targets(out)}
    scout_seeds = {row['seed'] for row in json.loads((out / 'scout-layout-preflight-v1.json').read_text())['cases']}
    cases = [('nominal-line1-43', 'manifest.json'), ('turn-aware-line0-31', 'manifest.json'),
             ('nominal-line1-31', 'replay.json')]
    resolved = []
    for case, broken in cases:
        prefix, seed_text = case.rsplit('-', 1); seed = int(seed_text)
        failed = 'ach-851\\user-candidate\\' + case + '\\' + broken
        log = 'ach-851\\user-candidate\\' + case + '.log'
        broken_raw, log_raw = read(failed), read(log)
        if b'There is not enough space on the disk' not in log_raw:
            raise ValueError('truncated artifact lacks the recorded disk-full failure')
        try:
            json.loads(broken_raw)
        except json.JSONDecodeError:
            pass
        else:
            raise ValueError('expected truncated JSON artifact')
        user_case = 'ach-851\\user-candidate\\' + prefix + '.json'
        peer_case = 'ach-851\\cooperative\\' + prefix + '.json'
        user_raw, peer_raw = read(user_case), read(peer_case)
        if user_raw != peer_raw:
            raise ValueError('peer did not use the identical scenario input')
        scenario = json.loads(user_raw)
        companion = json.loads(read('ach-851\\cooperative\\' + case + '\\manifest.json'))
        size = scenario['map_size']
        if companion['configuration']['map_size'] != size or (size['x'], size['z']) in dimensions or seed in scout_seeds:
            raise ValueError('historical scenario is not independently distinct')
        resolved.append({'artifact': failed, 'seed': seed, 'map_size': size,
                         'matching_scenario_sha256': hashlib.sha256(user_raw).hexdigest()})
    result = {'resolved': resolved, 'archive_sha256': file_sha(archive),
              'index_sha256': hashlib.sha256(index_raw).hexdigest(),
              'verification_sha256': hashlib.sha256(verify_raw).hexdigest(), 'member_pins': pins,
              'preflight_sha256': file_sha(out / 'scout-layout-preflight-v1.json'),
              'inventory_complete': False}
    with (out / 'ach-851-truncation-audit-v1.json').open('x', encoding='utf-8') as stream:
        json.dump(result, stream, indent=2)
    print('Resolved', len(resolved), 'disk-full artifacts using indexed matching scenario inputs.', flush=True)


if __name__ == '__main__':
    main()
