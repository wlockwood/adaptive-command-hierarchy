"""Rerun four exposed legacy scenarios against the schema 3 build."""
import json
from pathlib import Path
import subprocess
import sys

from tools import ach_hierarchical_grounding as grounding


def write(path, obj):
    with path.open("xb") as stream:
        stream.write(grounding.raw(obj))


def main(root, binary):
    root = Path(root)
    previous = Path('E:/ach/runs/hierarchical-strategy-v3-20261206')
    out = root / 'legacy-controls'
    out.mkdir(exist_ok=False)
    binary = Path(binary)
    refs = []
    for case in ('two-front-dynamic-2', 'oblique-dynamic-1'):
        native = previous / 'capture-build/schema1-parity' / case / 'native'
        refs.append((case, native / 'scenario.json', native / 'result.json'))
    for case in ('scout1-greedy_eco-01', 'scout1-energy_crunch-01'):
        native = previous / 'v3-identity-exposed-controls/matrix' / case / 'baseline/native'
        refs.append((case, native / 'scenario.json', native / 'result.json'))
    cases = []
    for index, (name, scenario, reference) in enumerate(refs, 1):
        config = json.loads(scenario.read_text())
        cases.append(dict(name=name, index=index, scenario=str(scenario), scenario_sha256=grounding.sha256(scenario),
                          reference=str(reference), reference_sha256=grounding.sha256(reference),
                          map_sha256=grounding.sha256(Path(config['map_path'])),
                          catalog_sha256=grounding.sha256(Path(config['catalog_path']))))
    reg = dict(schema_version=1, calls=4, sealed_calls=0, binary=str(binary), binary_sha256=grounding.sha256(binary),
               purpose='Exposed byte-parity controls; no retries or sealed panels', cases=cases)
    prereg = out / 'preregistration.json'
    write(prereg, reg)
    for case in cases:
        result = subprocess.run([str(binary), '--preview', case['scenario']], capture_output=True, timeout=90)
        if result.returncode:
            raise RuntimeError(f"preview failed for {case['name']}: {result.stderr.decode(errors='replace')}")
    qualification = out / 'qualification.json'
    write(qualification, dict(schema_version=2, max_calls=4, max_captures=0,
                              matrix_sha256=grounding.sha256(prereg), opening_sha256=reg['binary_sha256'],
                              expectations=['Four exposed legacy byte parity controls; no retries or sealed calls']))
    results = []
    for case in cases:
        scenario = Path(case['scenario'])
        config = json.loads(scenario.read_text())
        if (grounding.sha256(binary) != reg['binary_sha256']
                or grounding.sha256(scenario) != case['scenario_sha256']
                or grounding.sha256(Path(case['reference'])) != case['reference_sha256']
                or grounding.sha256(Path(config['map_path'])) != case['map_sha256']
                or grounding.sha256(Path(config['catalog_path'])) != case['catalog_sha256']):
            raise ValueError('frozen legacy control changed')
        folder = out / f"case-{case['index']:02}"
        proc = subprocess.run([str(binary), '--scenario', str(scenario), '--out', str(folder),
                               '--qualification', str(qualification)], capture_output=True, timeout=900)
        (out / f"case-{case['index']:02}.stdout.txt").write_bytes(proc.stdout)
        (out / f"case-{case['index']:02}.stderr.txt").write_bytes(proc.stderr)
        if proc.returncode:
            raise RuntimeError(f"legacy call {case['index']} failed; no retries")
        digest = grounding.sha256(folder / 'result.json')
        results.append(dict(name=case['name'], result_sha256=digest, reference_sha256=case['reference_sha256'],
                            exact=digest == case['reference_sha256']))
        print(f"legacy control {case['index']}/4 {case['name']}: exact={results[-1]['exact']}", flush=True)
    ledger = qualification.with_suffix('.ledger.jsonl')
    if len(ledger.read_text().splitlines()) != 4:
        raise ValueError('legacy ledger differs from call allocation')
    write(out / 'receipt.json', dict(calls=4, sealed_calls=0, results=results,
                                     ledger_sha256=grounding.sha256(ledger), passed=all(row['exact'] for row in results)))


if __name__ == '__main__':
    main(sys.argv[1], sys.argv[2])
