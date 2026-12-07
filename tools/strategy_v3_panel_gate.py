"""Score already-audited v3 panels; this module never opens or authorizes one."""
import math
import statistics
from collections import Counter

from tools.strategy_v3_scout_gate import DOCTRINES, REGIMES


def _common(rows, names):
    if (len(rows) != 16 or Counter(row['regime'] for row in rows) != Counter({r: 4 for r in REGIMES})
            or any(len({row[field] for row in rows}) != 16 for field in ('case_id', 'geometry', 'seed'))):
        raise ValueError('panel requires sixteen balanced, distinct registered cases')
    for row in rows:
        if set(row['arms']) != set(names):
            raise ValueError('panel is missing or contains an unexpected arm')
        for arm in row['arms'].values():
            if any(not math.isfinite(arm[k]) for k in ('score', 'objectives', 'casualty_metal')):
                raise ValueError('panel outcome is non-finite')
    parity = all(row['identity_parity'] is True for row in rows)
    integrity = all(arm['integrity'] is True for row in rows for arm in row['arms'].values())
    baseline = [row['arms']['baseline'] for row in rows]
    learned = [row['arms']['learned'] for row in rows]
    safety = (sum(a['objectives'] for a in learned) >= sum(a['objectives'] for a in baseline)
              and sum(a['factory_survived'] is True for a in learned)
              >= sum(a['factory_survived'] is True for a in baseline)
              and sum(a['casualty_metal'] for a in learned)
              <= 1.05 * sum(a['casualty_metal'] for a in baseline) + 1e-9)
    dominant = []
    for regime in REGIMES:
        counts = Counter()
        for row in rows:
            if row['regime'] == regime:
                counts.update(row['arms']['learned']['posture_counts'])
        if counts:
            dominant.append(max(counts, key=lambda key: (counts[key], key)))
    return {'parity': parity, 'integrity': integrity, 'safety': safety,
            'adaptive': len(set(dominant)) >= 2}


def development(rows):
    result = _common(rows, ('baseline', 'identity', *DOCTRINES, 'learned'))
    fixed_means = {name: statistics.fmean(row['arms'][name]['score'] for row in rows)
                   for name in DOCTRINES}
    best = max(DOCTRINES, key=fixed_means.get)
    result.update(best_fixed=best, fixed_means=fixed_means,
                  versus_baseline=statistics.fmean(row['arms']['learned']['score'] - row['arms']['baseline']['score'] for row in rows),
                  versus_best_fixed=statistics.fmean(row['arms']['learned']['score'] - row['arms'][best]['score'] for row in rows))
    result['passed'] = (all(result[k] for k in ('parity', 'integrity', 'safety', 'adaptive'))
                        and result['versus_baseline'] >= 1 and result['versus_best_fixed'] >= 1)
    return result


def qualification(rows, best_fixed):
    if best_fixed not in DOCTRINES:
        raise ValueError('qualification requires the frozen development winner')
    result = _common(rows, ('baseline', 'identity', best_fixed, 'learned'))
    differences = [row['arms']['learned']['score'] - row['arms']['baseline']['score'] for row in rows]
    regime_means = {regime: statistics.fmean(row['arms']['learned']['score'] - row['arms']['baseline']['score']
                                            for row in rows if row['regime'] == regime) for regime in REGIMES}
    result.update(best_fixed=best_fixed, versus_baseline=statistics.fmean(differences),
                  versus_best_fixed=statistics.fmean(row['arms']['learned']['score'] - row['arms'][best_fixed]['score'] for row in rows),
                  regime_means=regime_means, win_rate=sum(value > 0 for value in differences) / len(rows))
    result['passed'] = (all(result[k] for k in ('parity', 'integrity', 'safety', 'adaptive'))
                        and result['versus_baseline'] >= .5 and result['versus_best_fixed'] > 0
                        and sum(value > 0 for value in regime_means.values()) >= 3 and result['win_rate'] >= .6)
    return result
