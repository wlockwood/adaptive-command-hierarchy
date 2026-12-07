"""Trace filename-only ACH-1019 coverage rows to their archived receipts."""
import hashlib
import json
from pathlib import Path
import subprocess
from tools.audit_strategy_v3_case_archives import file_sha


def sha(data):
    return hashlib.sha256(data).hexdigest()


def main():
    out = Path('E:/ach/runs/hierarchical-strategy-v3-20261206')
    archive = Path('E:/ach/runs/archive-results-2026-10-26/archives/ach-1019.7z')
    index_path = archive.with_suffix('.manifest.json')
    index = {row['path'].casefold(): row['sha256'] for row in json.loads(index_path.read_bytes())}
    prior = json.loads((out / 'historic-7z-reference-pass-v1.json').read_bytes())
    if prior['pins'][str(archive)] != file_sha(archive) or prior['pins'][str(index_path)] != sha(index_path.read_bytes()):
        raise ValueError('coverage archive or index changed')
    def read(member):
        data = subprocess.check_output([r'C:\Program Files\7-Zip\7z.exe', 'x', '-so', str(archive), member])
        if sha(data) != index[member.casefold()]:
            raise ValueError('archived coverage evidence changed')
        return json.loads(data.decode('utf-8-sig'))
    report_member = r'ach-1019\fixed-plan-coverage.json'
    report = read(report_member); cases = report['cases']
    if len(cases) != 28 or len({(row['scenario'], row['seed']) for row in cases}) != 28:
        raise ValueError('coverage report does not have the expected 28 distinct rows')
    resolved, pins = [], {}
    for row in cases:
        name, seed = Path(row['scenario']).stem, row['seed']
        member = rf'ach-1019\additional-controls\regroup-{name}-{seed}-receipt.json'
        receipt = read(member); scenario = Path(receipt['scenario'])
        outcome = receipt['outcome']; control = row['actions']['regroup']
        if (scenario.name != row['scenario'] or receipt['seed'] != seed or receipt['action'] != 'regroup'
                or receipt['actual_exit_code'] != 0 or not receipt['transport_verified']
                or [outcome['success'], outcome['losses']] != control[:2]
                or sha(scenario.read_bytes()) != receipt['scenario_sha256']):
            raise ValueError('coverage row differs from its archived execution receipt')
        pins[str(scenario)] = receipt['scenario_sha256']
        resolved.append({'scenario': str(scenario), 'seed': seed, 'scenario_sha256': receipt['scenario_sha256'],
                         'receipt_member': member, 'receipt_sha256': index[member.casefold()]})
    output = {'archive_sha256': prior['pins'][str(archive)], 'index_sha256': prior['pins'][str(index_path)],
              'report_sha256': index[report_member.casefold()], 'cases': resolved, 'scenario_pins': pins,
              'inventory_complete': False,
              'limitation': 'Resolves this historical report only; does not authorize capture.'}
    with (out / 'ach-1019-coverage-resolution-v1.json').open('x', encoding='utf-8') as stream:
        json.dump(output, stream, indent=2)
    print('Resolved', len(resolved), 'coverage rows to pinned scenario and execution receipts.')


if __name__ == '__main__':
    main()
