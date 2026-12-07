"""Score the preregistered v3 scout; this module does not authorize captures."""
import math
import statistics

REGIMES = ('greedy_eco', 'fortified_front', 'early_rush', 'energy_crunch')
FAMILIES = ('open', 'contested-resource')
DOCTRINES = ('eco_boom', 'fortify_defense', 'raider_pressure', 'siege_push', 'energy_stabilize')
ARMS = ('baseline', 'identity', *DOCTRINES)


def oracle_gate(rows):
    """Evaluate every matched arm, keeping all eight cases in the result."""
    if (len(rows) != 8 or len({row['case_id'] for row in rows}) != 8
            or {(row['regime'], row['family']) for row in rows}
            != {(regime, family) for regime in REGIMES for family in FAMILIES}):
        raise ValueError('scout must contain one case per regime and terrain family')
    for row in rows:
        if set(row['arms']) != set(ARMS):
            raise ValueError('scout requires all seven matched arms')
        for arm in row['arms'].values():
            if not math.isfinite(arm['score']) or not math.isfinite(arm['objectives']):
                raise ValueError('scout outcomes must be finite')
    winners, pressure_deltas, pressure_gaps = {}, {}, {}
    for regime in REGIMES:
        cases = [row for row in rows if row['regime'] == regime]
        means = {arm: statistics.fmean(row['arms'][arm]['score'] for row in cases)
                 for arm in ('baseline', *DOCTRINES)}
        winners[regime] = max(DOCTRINES, key=means.get)
        pressure_deltas[regime] = means['raider_pressure'] - means['baseline']
        pressure_gaps[regime] = means[winners[regime]] - means['raider_pressure']
    fixed_means = {arm: statistics.fmean(row['arms'][arm]['score'] for row in rows)
                   for arm in DOCTRINES}
    best_fixed = max(DOCTRINES, key=fixed_means.get)
    oracle = statistics.fmean(row['arms'][winners[row['regime']]]['score'] for row in rows)
    baseline = statistics.fmean(row['arms']['baseline']['score'] for row in rows)
    objectives = sum(row['arms'][winners[row['regime']]]['objectives'] for row in rows)
    baseline_objectives = sum(row['arms']['baseline']['objectives'] for row in rows)
    integrity = all(row['identity_parity'] is True
                    and all(arm['integrity'] is True for arm in row['arms'].values()) for row in rows)
    result = {'integrity': integrity, 'winners': winners, 'best_fixed': best_fixed,
              'fixed_means': fixed_means, 'pressure_delta_by_regime': pressure_deltas,
              'pressure_gap_by_regime': pressure_gaps,
              'oracle_vs_best_fixed': oracle - fixed_means[best_fixed],
              'oracle_vs_baseline': oracle - baseline,
              'oracle_objectives': objectives, 'baseline_objectives': baseline_objectives}
    result['passed'] = bool(integrity and len(set(winners.values())) >= 3
                            and sum(pressure_deltas[r] < -1 or pressure_gaps[r] >= 4
                                    for r in REGIMES) >= 2
                            and result['oracle_vs_best_fixed'] >= 4
                            and result['oracle_vs_baseline'] >= 5
                            and objectives >= baseline_objectives)
    return result
