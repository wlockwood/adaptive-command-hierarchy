"""Fresh v3 scout recipes, preserving the mandatory opening bootstrap."""
from copy import deepcopy
import math

from tools import strategy_regime_scout as previous


def scout_seed(iteration, regime, family):
    """Reserve a seed range distinct from the two already exposed scouts."""
    if iteration not in (1, 2) or regime not in previous.REGIMES or family not in ('open', 'contested-resource'):
        raise ValueError('invalid v3 scout case identity')
    return (20310107000000 + (iteration - 1) * 10000 + previous.REGIMES.index(regime) * 100
            + ('open', 'contested-resource').index(family))


def craft_case(scenario, world, regime, family, seed, iteration=1):
    if iteration not in (1, 2):
        raise ValueError('v3 scout is capped at two iterations')
    result, result_world = previous.craft_case(scenario, world, regime, family, seed, iteration=iteration)
    if regime == 'energy_crunch':
        # Scout 2 delayed the required initial solars and postponed Strategy
        # until tick ~7700. Restore the exact authored mandatory steps.
        for index, step in enumerate(scenario['plans'][0]):
            if step.get('kind') == 'build' and step.get('definition') == 'armsolar':
                result['plans'][0][index] = deepcopy(step)
        heavy = result['plans'][0].pop()
        if heavy.get('definition') != 'armwar' or heavy.get('kind') != 'produce':
            raise ValueError('energy recipe lost its paid factory workload')
        heavy.update(after=[], not_before_tick=6000, deadline_ticks=6000)
        result['multiwave']['continuations'][0].append(heavy)
    # Move one uncommitted resource site by a substantive, preregistered offset.
    # Yield-only edits do not count as fresh geometry. Never move a mandatory mex.
    mandatory = [step['position'] for plan in scenario['plans'] for step in plan
                 if step.get('kind') == 'build' and step.get('definition') == 'armmex']
    starts = [entry['position'] for entry in scenario['starts']]
    distance = lambda a, b: math.hypot(a['x'] - b['x'], a['z'] - b['z'])
    shift = 240 + 32 * previous.REGIMES.index(regime) + 64 * (iteration - 1)
    nodes = result_world['metal_nodes']
    moved = False
    for index in range(len(world['metal_nodes']) - 1, -1, -1):
        node = nodes[index]
        if any(distance(node, position) < 180 for position in mandatory + starts):
            continue
        for dx, dz in ((shift, 160), (-shift, 160), (shift, -160), (-shift, -160)):
            candidate = {'x': node['x'] + dx, 'z': node['z'] + dz}
            if (200 < candidate['x'] < result_world['width'] - 200
                    and 200 < candidate['z'] < result_world['depth'] - 200
                    and all(distance(candidate, other) > 180 for i, other in enumerate(nodes) if i != index)
                    and all(distance(candidate, position) > 240 for position in mandatory + starts)):
                node['x'], node['z'] = candidate['x'], candidate['z']
                moved = True
                break
        if moved:
            break
    if not moved:
        raise ValueError('cannot place an uncommitted resource site at the registered offset')
    return result, result_world
