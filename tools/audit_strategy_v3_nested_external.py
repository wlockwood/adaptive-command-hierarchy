"""Check nested case lists in the separately pinned shared-input roots."""
from concurrent.futures import ThreadPoolExecutor
import hashlib
import json
from pathlib import Path

from tools.audit_strategy_v3_nested_cases import inspect
from tools.audit_strategy_v3_case_archives import file_sha


def main():
    out = Path('E:/ach/runs/hierarchical-strategy-v3-20261206')
    receipts = [out / name for name in ('shared-input-discovery-v1.json',
                'minibar-junction-discovery-v1.json', 'repository-examples-discovery-v1.json')]
    pins, receipt_pins = {}, {}
    for path in receipts:
        content = path.read_bytes(); receipt_pins[str(path)] = hashlib.sha256(content).hexdigest()
        for name, digest in json.loads(content)['pins'].items():
            if name in pins and pins[name] != digest:
                raise ValueError('external discovery receipts disagree')
            pins[name] = digest
    def check(item):
        name, expected = item; path = Path(name); stat = path.stat()
        # Verify every source pin, even if the document contains no case list.
        digest = file_sha(path)
        if digest != expected:
            return name, None, 'source file differs from its discovery pin'
        result, error = inspect(name, stat.st_size, stat.st_mtime_ns)
        if result is not None and result['sha256'] != expected:
            return name, None, 'source file changed during nested scan'
        return name, result, error
    candidates, errors = {}, {}
    with ThreadPoolExecutor(max_workers=4) as pool:
        for number, (name, result, error) in enumerate(pool.map(check, pins.items()), 1):
            if result is not None: candidates[name] = result
            if error is not None: errors[name] = error
            if number % 2000 == 0: print('Checked', number, 'external files', flush=True)
    result = {'files': len(pins), 'candidates': candidates, 'errors': errors,
              'source_receipts': receipt_pins, 'inventory_complete': False}
    with (out / 'nested-external-discovery-v1.json').open('x', encoding='utf-8') as stream:
        json.dump(result, stream, indent=2)
    print('External nested scan:', len(pins), 'files,', len(candidates), 'candidates,', len(errors), 'errors')


if __name__ == '__main__':
    main()
