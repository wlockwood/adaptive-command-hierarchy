"""Replay two previously exposed schema 1 cases against the v2 build."""
import json
import os
from pathlib import Path
import subprocess

from tools import ach_multiwave_census as census


def main():
    root = Path('E:/ach/runs/hierarchical-multiregime-unfiltered-training-20261204/v2-build-b')
    build = census.read(root / 'build-receipt.json'); binary = Path(build['binary']).resolve(strict=True)
    if census.sha256(binary) != build['binary_sha256']:
        raise ValueError('v2 binary differs from its build receipt')
    prior = Path('E:/ach/runs/hierarchical-multiwave-20261129/identity-parity-wave2')
    reference = census.read(prior / 'receipt.json'); out = root / 'schema1-parity'
    out.mkdir(exist_ok=False); matches = []
    for row in reference['legacy']:
        frozen = Path(row['reviewed']); scenario = prior / ('legacy-' + row['case']) / 'scenario.json'
        if census.sha256(frozen) != row['reviewed_sha256'] or census.sha256(scenario) != row['scenario']:
            raise ValueError('previously exposed schema 1 inputs changed')
        folder = out / row['case']; folder.mkdir(); native = folder / 'native'; temp = folder / 'tmp'; temp.mkdir()
        contract = folder / 'contract.json'
        census.persist(contract, {'schema_version': 2, 'max_calls': 1, 'max_captures': 0,
                                  'expectations': ['Schema 1 byte parity on a previously exposed case'],
                                  'binary': build['binary_sha256'], 'scenario': row['scenario']})
        env = dict(os.environ, ACH_DATA_ROOT='E:/ach', TMP=str(temp), TEMP=str(temp), TMPDIR=str(temp))
        with (folder / 'process.log').open('wb') as log:
            subprocess.run([str(binary), '--scenario', str(scenario), '--out', str(native), '--qualification', str(contract)],
                           env=env, stdout=log, stderr=subprocess.STDOUT, timeout=240, check=True)
        result = native / 'result.json'; actual = census.read(result)
        ledger = folder / 'contract.ledger.jsonl'; calls = [json.loads(line) for line in ledger.read_bytes().splitlines()]
        if (len(calls) != 1 or calls[0].get('recorded_before_execution') is not True
                or calls[0].get('full_capture') is not False or actual['schema_version'] != 1
                or actual['ticks'] != 9000 or census.sha256(native / 'scenario.json') != row['scenario']):
            raise ValueError('schema 1 native parity receipt is invalid')
        exact = result.read_bytes() == frozen.read_bytes()
        matches.append({'case': row['case'], 'scenario': row['scenario'], 'reference': str(frozen),
                        'reference_sha256': row['reviewed_sha256'], 'result': str(result),
                        'result_sha256': census.sha256(result), 'ledger_sha256': census.sha256(ledger), 'exact': exact})
        print(row['case'], 'byte parity', exact, flush=True)
    receipt = {'binary_sha256': build['binary_sha256'], 'legacy': matches,
               'schema1_exposed_parity_calls': len(matches), 'schema2_baseline_calls': 0,
               'sealed_qualification_calls': 0}
    census.persist(out / 'receipt.json', receipt)
    if len(matches) != 2 or not all(row['exact'] for row in matches):
        raise ValueError('v2 build failed schema 1 native byte parity')


if __name__ == '__main__':
    main()
