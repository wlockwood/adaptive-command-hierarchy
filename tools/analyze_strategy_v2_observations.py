"""Compare v1/v2 leave-geometry-out regime probes on the same identity games."""
import argparse
import json
from pathlib import Path

from tools import ach_multiregime_all_pairs as matched
from tools import ach_multiregime_fit as fit
from tools import ach_multiregime_strategy as panel


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--manifest', required=True); parser.add_argument('--receipt', required=True)
    parser.add_argument('--out', required=True)
    parser.add_argument('--early-only-after-incomplete')
    args = parser.parse_args()
    out = Path(args.out).resolve(); root = Path('E:/ach/runs').resolve()
    if root not in out.parents or out.exists():
        raise ValueError('probe output must be a new directory under E:/ach/runs')
    windows = ((3000, 7000), (7000, 13000))
    prior = None
    if args.early_only_after_incomplete:
        prior = fit.read(args.early_only_after_incomplete)
        if (prior.get('status') != 'incomplete' or not prior.get('failures')
                or prior.get('v1_accuracy') is not None or prior.get('v2_accuracy') is not None
                or prior.get('manifest_sha256') != fit.sha(args.manifest)
                or prior.get('receipt_sha256') != fit.sha(args.receipt)):
            raise ValueError('single-window fallback requires the matching incomplete two-window probe')
        windows = ((3000, 7000),)
    out.mkdir(parents=True)
    reservation = {'manifest_sha256': fit.sha(args.manifest), 'receipt_sha256': fit.sha(args.receipt),
                   'windows': windows, 'prior_incomplete': str(Path(args.early_only_after_incomplete).resolve()) if prior else None,
                   'prior_incomplete_sha256': fit.sha(args.early_only_after_incomplete) if prior else None,
                   'case_selection': 'all 16 preregistered cases; no outcome filtering'}
    (out / 'reservation.json').write_text(json.dumps(reservation, indent=2) + '\n', encoding='utf-8')
    rows, hashes = matched.load_cases(args.manifest, args.receipt, audit_dir=out / 'audit')
    receipt = fit.read(args.receipt); v1, v2, failures = [], [], {}
    for case, _ in rows:
        result = fit.read(receipt['completed'][case['case_id']]['result'])
        raw = fit.read(result['arms']['identity']['result'])
        side = next(row for row in raw['sides'] if row['side'] == 0)
        polls = [row['policy'] for row in side['macro_strategy']['decisions'] if row.get('policy')]
        try:
            v1_summary = panel.trajectory_summary(polls, windows=windows)
            v2_summary = panel.trajectory_summary([dict(row, inputs=row['inputs_v2']) for row in polls], feature_count=32, windows=windows)
        except (KeyError, ValueError) as error:
            failures[case['case_id']] = str(error)
            continue
        common = {'regime': case['regime'], 'geometry': case['geometry']}
        v1.append({**common, 'inputs': v1_summary}); v2.append({**common, 'inputs': v2_summary})
    result = {'schema': 'ach-strategy-v2-separability-v1', 'manifest_sha256': fit.sha(args.manifest),
              'receipt_sha256': fit.sha(args.receipt), 'input_sha256': hashes, 'failures': failures,
              'windows': windows, 'reservation': str(out / 'reservation.json'),
              'reservation_sha256': fit.sha(out / 'reservation.json'),
              'protocol_note': 'The first window is used for every case after the two-window probe had no eligible late polls in three early-rush cases.' if prior else 'Two predeclared windows.'}
    if failures:
        result.update(status='incomplete', v1_accuracy=None, v2_accuracy=None)
    else:
        old = panel.regime_separability(v1); new = panel.regime_separability(v2)
        result.update(v1_accuracy=old['accuracy'], v2_accuracy=new['accuracy'], v1=old, v2=new)
        try:
            result['status'] = 'passed'
            matched.validate_v2_probe(result, result['manifest_sha256'], result['receipt_sha256'])
            matched.validate_v2_probe_protocol(result)
        except ValueError:
            result['status'] = 'no_go'
    (out / 'separability.json').write_text(json.dumps(result, indent=2) + '\n', encoding='utf-8')
    print(json.dumps({key: result[key] for key in ('status', 'v1_accuracy', 'v2_accuracy', 'failures')}, indent=2))


if __name__ == '__main__':
    main()
