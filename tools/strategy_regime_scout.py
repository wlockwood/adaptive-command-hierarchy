"""Preregistered multi-regime scout gate, independent of fitted policies."""
import math
import statistics
from copy import deepcopy

REGIMES = ('greedy_eco', 'fortified_front', 'early_rush', 'energy_crunch')
POSTURES = ('expand_economy', 'reinforce_defense', 'apply_pressure', 'recover_energy')
ARMS = ('baseline', 'identity', *POSTURES)


def early_regime_evidence(regime, polls, raw):
    """Require actor-visible regime evidence at the times set by the protocol."""
    free = [p for p in polls if sum(p['mask']) > 1]
    if regime == 'energy_crunch':
        # Stock scaling is tanh(stock/2000), with mandated starting stock 1000.
        return any(p['tick'] <= 3500 and p['inputs'][3] < 0
                   and p['inputs'][2] < math.tanh(.5) for p in free)
    if regime == 'early_rush':
        # The aggregate combat count includes the armed enemy commander and
        # cannot establish that an incoming mobile attacker was observed.
        return False
    if regime == 'greedy_eco':
        return any(p['tick'] < 7000 and p['inputs_v2'][29] > 0 for p in free)
    if regime == 'fortified_front':
        # Even after a turret completes, the aggregate combat count can refer
        # only to the armed commander; identity-bearing legal evidence is needed.
        return False
    raise ValueError('unsupported regime')


def craft_case(scenario, world, regime, family, seed, iteration=1):
    """Create one scout case from an exposed opening, with explicit treatment changes."""
    if regime not in REGIMES or family not in ('open', 'contested-resource') or iteration not in (1, 2):
        raise ValueError('unsupported scout regime or family')
    scenario, world = deepcopy(scenario), deepcopy(world)
    scenario['seed'] = seed
    own, enemy = (entry['position'] for entry in scenario['starts'])
    # Resource topology is the physical family difference: the second family
    # adds an accessible central resource cluster contested by both sides.
    if family == 'contested-resource':
        midx, midz = (own['x'] + enemy['x']) / 2, (own['z'] + enemy['z']) / 2
        added = 0
        for dx, dz in ((0, 0), (0, 256), (0, -256), (256, 0), (-256, 0), (256, 256), (-256, -256)):
            x, z = midx + dx, midz + dz
            if (200 < x < world['width'] - 200 and 200 < z < world['depth'] - 200
                    and all((n['x'] - x)**2 + (n['z'] - z)**2 > 180**2 for n in world['metal_nodes'])
                    and all((s['position']['x'] - x)**2 + (s['position']['z'] - z)**2 > 240**2
                            for s in scenario['starts'])):
                world['metal_nodes'].append({'x': x, 'z': z, 'y': world['metal_nodes'][0]['y'], 'yield_value': 3000.0})
                added += 1
                if added == 2:
                    break
        if added != 2:
            raise ValueError('could not place contested resources')
    else:
        # A fresh map identity, without claiming a coordinate shift is a family.
        world['metal_nodes'][0]['yield_value'] += 17.0
    if iteration == 2:
        world['metal_nodes'][0]['yield_value'] += 37.0
    opponent = scenario['plans'][1]
    production = [step for step in opponent if step['kind'] == 'produce']
    if regime == 'greedy_eco':
        for step in production:
            step['not_before_tick'] = max(9000, step.get('not_before_tick', 0))
    elif regime == 'early_rush':
        first = min(step.get('not_before_tick', 0) for step in production)
        for step in production:
            step['not_before_tick'] = max(0, step.get('not_before_tick', 0) - first + (3200 if iteration == 2 else 2500))
    elif regime == 'energy_crunch':
        # Schema 2 mandates a 1000/1000 commander start; create the energy
        # shortage through real, paid factory work rather than invalid stocks.
        factory = next(step for step in scenario['plans'][0] if step['definition'] == 'armlab')
        scenario['plans'][0].append({'kind': 'produce', 'definition': 'armwar',
            'position': deepcopy(factory['position']), 'facing': factory['facing'],
            'producer_definition': 'armlab', 'after': [2], 'not_before_tick': 2200,
            'deadline_ticks': 9000})
        if iteration == 2:
            for step in scenario['plans'][0]:
                if step['kind'] == 'build' and step['definition'] == 'armsolar':
                    step['not_before_tick'] = max(step.get('not_before_tick', 0), 6000)
        world['wind_min'] = world['wind_max'] = 0
    else:
        # Physically built turret screen: no hidden or pre-spawned enemy units.
        dx, dz = own['x'] - enemy['x'], own['z'] - enemy['z']
        distance = math.hypot(dx, dz)
        px, pz = -dz / distance, dx / distance
        for offset in (-130, 130):
            front = min(0.4 * distance, 750) if iteration == 2 else 370
            x = enemy['x'] + front * dx / distance + offset * px
            z = enemy['z'] + front * dz / distance + offset * pz
            opponent.append({'kind': 'build', 'definition': 'armllt', 'position': {'x': x, 'z': z},
                             'facing': opponent[0]['facing'], 'producer_definition': 'armcom',
                             'after': [1], 'deadline_ticks': 9000})
        for step in production:
            step['not_before_tick'] = max(7000, step.get('not_before_tick', 0))
    return scenario, world


def oracle_gate(rows):
    """Score all eight declared scout cases; never drop a failed case."""
    if (len(rows) != 8 or len({r['case_id'] for r in rows}) != 8
            or {r['regime'] for r in rows} != set(REGIMES)
            or any(sum(r['regime'] == regime for r in rows) != 2 for regime in REGIMES)
            or len({r['family'] for r in rows}) < 2):
        raise ValueError('scout requires eight distinct balanced cases and two terrain families')
    if any(set(r['arms']) != set(ARMS) for r in rows):
        raise ValueError('scout requires all six matched arms')
    for row in rows:
        for arm in row['arms'].values():
            if not math.isfinite(arm['score']) or not math.isfinite(arm['objectives']):
                raise ValueError('scout outcomes must be finite')
    winners, regime_deltas = {}, {}
    for regime in REGIMES:
        cases = [r for r in rows if r['regime'] == regime]
        means = {arm: statistics.fmean(r['arms'][arm]['score'] for r in cases)
                 for arm in ('baseline', *POSTURES)}
        winners[regime] = max(means, key=means.get)
        regime_deltas[regime] = means['apply_pressure'] - means['baseline']
    fixed_means = {arm: statistics.fmean(r['arms'][arm]['score'] for r in rows) for arm in POSTURES}
    best_fixed = max(fixed_means, key=fixed_means.get)
    baseline = statistics.fmean(r['arms']['baseline']['score'] for r in rows)
    oracle = statistics.fmean(r['arms'][winners[r['regime']]]['score'] for r in rows)
    objectives = sum(r['arms'][winners[r['regime']]]['objectives'] for r in rows)
    baseline_objectives = sum(r['arms']['baseline']['objectives'] for r in rows)
    integrity = all(r['identity_parity'] and all(a['integrity'] for a in r['arms'].values()) for r in rows)
    result = {'integrity': integrity, 'winners': winners, 'pressure_delta_by_regime': regime_deltas,
              'best_fixed': best_fixed, 'fixed_means': fixed_means,
              'oracle_vs_best_fixed': oracle - fixed_means[best_fixed],
              'oracle_vs_baseline': oracle - baseline, 'oracle_objectives': objectives,
              'baseline_objectives': baseline_objectives}
    distinct = set(winners.values())
    diverse = len(distinct) >= 3 or len(distinct & set(POSTURES)) >= 2
    result['passed'] = bool(integrity and diverse
                            and sum(v < -1 for v in regime_deltas.values()) >= 2
                            and result['oracle_vs_best_fixed'] >= 4
                            and result['oracle_vs_baseline'] >= 5 and objectives >= baseline_objectives)
    return result
