"""Compare v1/v2 leave-geometry-out regime probes on the same identity games."""
import argparse
import json
import math
from pathlib import Path
import statistics
import numpy as np

from tools import ach_multiregime_all_pairs as matched
from tools import ach_multiregime_fit as fit
from tools import ach_multiregime_strategy as panel


def active_prefix_summary(polls, feature_count):
    """Summarize free polls, falling back to the available prefix per window."""
    if feature_count not in (25, 32, 37):
        raise ValueError('unsupported feature width')
    free = sorted((row for row in polls if sum(row['mask']) > 1), key=lambda row: row['tick'])
    if not free or any(len(row['inputs']) != feature_count or
                       any(type(x) not in (int, float) or not math.isfinite(x) for x in row['inputs'])
                       for row in free):
        raise ValueError('free observations must contain finite actor features')
    # Restrict normal summaries and deltas to the preregistered active prefix.
    # If no polls exist there at all, preserve the game using its available span.
    free = [row for row in free if row['tick'] < 11000] or free
    result = []
    for start, end in ((2000, 5500), (5500, 11000)):
        window = [row for row in free if start <= row['tick'] < end] or free
        result.extend(statistics.fmean(row['inputs'][i] for row in window) for i in range(feature_count))
    result.extend(free[-1]['inputs'][i] - free[0]['inputs'][i] for i in range(feature_count))
    return result


def classify_by_geometry(rows):
    """Fit scaling and each classifier inside every leave-geometry-out fold."""
    if not rows:
        raise ValueError('no observations')
    labels = sorted({row['regime'] for row in rows})
    geometries = sorted({row['geometry'] for row in rows})
    x = np.asarray([row['inputs'] for row in rows], dtype=float)
    if x.ndim != 2 or not np.isfinite(x).all() or len(labels) < 2 or len(geometries) < 2:
        raise ValueError('invalid classifier input')
    y = np.asarray([labels.index(row['regime']) for row in rows])
    predictions = {'centroid': [], 'logistic': []}
    for geometry in geometries:
        test = np.asarray([row['geometry'] == geometry for row in rows])
        train = ~test
        if set(y[train]) != set(range(len(labels))):
            raise ValueError('each training fold must contain every regime')
        mean = x[train].mean(axis=0)
        scale = x[train].std(axis=0)
        scale[scale < 1e-12] = 1.0
        train_x = (x[train] - mean) / scale
        test_x = (x[test] - mean) / scale
        centroids = np.stack([train_x[y[train] == label].mean(axis=0) for label in range(len(labels))])
        nearest = ((test_x[:, None, :] - centroids[None, :, :]) ** 2).sum(axis=2).argmin(axis=1)
        # Fixed regularization and step size, chosen before inspecting held-out labels.
        augmented = np.column_stack((train_x, np.ones(len(train_x))))
        held = np.column_stack((test_x, np.ones(len(test_x))))
        weights = np.zeros((augmented.shape[1], len(labels)))
        targets = np.eye(len(labels))[y[train]]
        step = 1.0 / (0.5 * np.linalg.norm(augmented, 2) ** 2 / len(train_x) + 0.1)
        for _ in range(1000):
            logits = augmented @ weights
            logits -= logits.max(axis=1, keepdims=True)
            probabilities = np.exp(logits)
            probabilities /= probabilities.sum(axis=1, keepdims=True)
            regularized = weights.copy()
            regularized[-1] = 0
            weights -= step * (augmented.T @ (probabilities - targets) / len(train_x) + 0.1 * regularized)
        logistic = (held @ weights).argmax(axis=1)
        for index, centroid, logit in zip(np.flatnonzero(test), nearest, logistic):
            for method, guess in (('centroid', centroid), ('logistic', logit)):
                predictions[method].append({'geometry': geometry, 'actual': rows[index]['regime'],
                                            'predicted': labels[int(guess)]})
    return {method: {'accuracy': sum(p['actual'] == p['predicted'] for p in entries) / len(entries),
                     'predictions': entries} for method, entries in predictions.items()}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--manifest', required=True); parser.add_argument('--receipt', required=True)
    parser.add_argument('--out', required=True)
    parser.add_argument('--early-only-after-incomplete')
    parser.add_argument('--active-prefix', action='store_true',
                        help='use adaptive early/mid windows and both preregistered classifiers')
    args = parser.parse_args()
    if args.active_prefix and args.early_only_after_incomplete:
        raise ValueError('active-prefix protocol cannot amend a legacy probe')
    out = Path(args.out).resolve(); root = Path('E:/ach/runs').resolve()
    if root not in out.parents or out.exists():
        raise ValueError('probe output must be a new directory under E:/ach/runs')
    windows = ((2000, 5500), (5500, 11000)) if args.active_prefix else ((3000, 7000), (7000, 13000))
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
            if args.active_prefix:
                v1_summary = active_prefix_summary(polls, 25)
                v2_summary = active_prefix_summary([dict(row, inputs=row['inputs_v2']) for row in polls], 32)
            else:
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
    if args.active_prefix:
        result['schema'] = 'ach-strategy-v2-active-prefix-separability-v1'
        result['protocol_note'] = ('All available free polls; early and mid means with full-prefix fallback; '
                                   'first-to-last delta; both classifiers standardized within each fold.')
        if failures:
            result.update(status='incomplete', v1_accuracy=None, v2_accuracy=None)
        else:
            old, new = classify_by_geometry(v1), classify_by_geometry(v2)
            passing = [method for method in ('centroid', 'logistic')
                       if new[method]['accuracy'] >= .75 and
                       (new[method]['accuracy'] >= old[method]['accuracy'] or old[method]['accuracy'] >= .75)]
            result.update(status='passed' if passing else 'no_go', v1=old, v2=new, passing_methods=passing,
                          v1_accuracy=max(v['accuracy'] for v in old.values()),
                          v2_accuracy=max(v['accuracy'] for v in new.values()))
        (out / 'separability.json').write_text(json.dumps(result, indent=2) + '\n', encoding='utf-8')
        print(json.dumps({key: result[key] for key in ('status', 'v1_accuracy', 'v2_accuracy', 'failures')}, indent=2))
        return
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
