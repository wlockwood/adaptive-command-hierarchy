"""Record what happened at the old failure site in the schema 2 control."""
import hashlib
import json
from pathlib import Path


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def main():
    root = Path('E:/ach/runs/hierarchical-strategy-v3-20261206')
    receipt_path = root / 'v3-old-placement-control/receipt.json'
    receipt = json.loads(receipt_path.read_bytes()); path = Path(receipt['result'])
    if sha(path) != receipt['result_sha256'] or receipt['sealed_calls'] != 0:
        raise ValueError('placement-control evidence changed')
    data = json.loads(path.read_bytes())
    jobs = [job for side in data['sides'] if side['side'] == 0 for job in side['jobs']
            if job.get('definition') == 'armmex'
            and job.get('requested_position') == {'x': 1408.0, 'z': 1440.0}]
    result = {'control_receipt_sha256': sha(receipt_path), 'result_sha256': sha(path),
              'target_site_jobs': jobs, 'rejected_actions': data['rejected_actions'],
              'same_placement_reproduced': any(job['state'] not in ('canceled', 'pending') for job in jobs),
              'limitation': 'Job state alone cannot identify a native placement rejection cause.'}
    with (root / 'v3-old-placement-control/site-audit-v1.json').open('x', encoding='utf-8') as stream:
        json.dump(result, stream, indent=2)
    print('Target-site jobs:', [job['state'] for job in jobs])


if __name__ == '__main__':
    main()
