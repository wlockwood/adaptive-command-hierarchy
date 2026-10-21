#!/usr/bin/env python3
"""Audit sampled alive-unit spacing, near-goal motion and physical turret yaw.

Examples:
  python tools/audit-combat-replay.py --run runs/example --catalog inputs/catalog.json --out audit.json
  python tools/audit-combat-replay.py --replay replay.json --yaw-limit armart=90 --self-check

All measurements are observer-only. No command, barrel direction or health
change is treated as evidence that a particular unit fired.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import math
from collections import Counter, defaultdict
from pathlib import Path


def point(value):
    if isinstance(value, dict):
        return float(value['x']), float(value.get('z', value.get('y', 0)))
    return float(value[0]), float(value[1])


def angle_delta(a, b):
    return (b - a + math.pi) % (2 * math.pi) - math.pi


def stats(values):
    values = sorted(values)
    def percentile(fraction):
        index = (len(values) - 1) * fraction
        lower = int(index)
        return values[lower] + (values[min(lower + 1, len(values) - 1)] - values[lower]) * (index - lower)
    return None if not values else {
        'count': len(values), 'min': values[0], 'p10': percentile(.1),
        'median': percentile(.5), 'p90': percentile(.9), 'max': values[-1],
        'mean': sum(values) / len(values),
    }


def maximum_disk_occupancy(positions, radius):
    """Exact center-only maximum coverage; pair boundary intersections suffice.

    A graph of pair distances <= 2R is insufficient: a triangle can have three
    short edges and still fail to fit inside a radius-R circle.
    """
    if not positions:
        return 0
    if radius == 0:
        return max(Counter(positions).values())
    candidates = list(positions)
    for i, a in enumerate(positions):
        for b in positions[i + 1:]:
            distance = math.dist(a, b)
            if not 0 < distance <= 2 * radius:
                continue
            mid = ((a[0] + b[0]) / 2, (a[1] + b[1]) / 2)
            height = math.sqrt(max(0, radius * radius - distance * distance / 4))
            offset = (-(b[1] - a[1]) / distance * height, (b[0] - a[0]) / distance * height)
            candidates.extend([(mid[0] + offset[0], mid[1] + offset[1]),
                               (mid[0] - offset[0], mid[1] - offset[1])])
    return max(sum(math.dist(center, p) <= radius + 1e-7 for p in positions) for center in candidates)


def unit_rows(frame):
    if 'referee' in frame:
        return frame['referee'].get('units', [])
    if 'units' in frame:
        return frame['units']
    return [dict(unit, side=actor['side']) for actor in frame.get('actors', [])
            for unit in actor.get('units', [])]


def definition_name(unit):
    return str(unit.get('definition', unit.get('name', unit.get('unit_type', 'unknown'))))


def weapons(entry):
    return entry.get('simulation', {}).get('weapons', entry.get('weapons', []))


def alive_combat(unit, catalog, include_noncombat):
    if unit.get('alive') is False or float(unit.get('health', unit.get('hp', 1))) <= 0:
        return False
    if include_noncombat:
        return True
    if 'role' in unit:
        return unit['role'] == 'combat'
    entry = catalog.get(definition_name(unit), {})
    if entry:
        return any(float(w.get('range', 0)) > 0 and float(w.get('damage', 0)) > 0
                   and not w.get('is_shield', False) for w in weapons(entry))
    # Native trace-only files may omit role/catalog. Do not silently label their
    # population combat-only; the report explicitly records this fallback.
    return float(unit.get('range', 1)) > 0


def goals_from_decisions(decisions, side):
    changes = []
    for decision in decisions:
        if int(decision.get('side', side)) != side:
            continue
        tick = int(decision['tick'])
        for proposal in decision.get('issued', []):
            command = proposal.get('command', {})
            kind = command.get('kind')
            if kind == 'combat_intent':
                destination = command.get('destination')
                changes.append((tick, str(command['unit']), point(destination) if destination is not None else None))
            # CancelOrders retains the last station as an analytical reference:
            # drifting/orbiting after the controller says stop is what we measure.
        for event in decision.get('events', []):
            if event.get('event') != 'combat_positioning':
                continue
            detail = event.get('detail', {})
            if isinstance(detail, str):
                try:
                    detail = json.loads(detail)
                except json.JSONDecodeError:
                    continue
            if not isinstance(detail, dict):
                continue
            # New controllers can arrive and issue CancelOrders immediately,
            # without ever issuing a Move to that station. Use their explicit
            # station report instead of silently dropping these arrivals.
            for uid, destination in detail.get('stations', []):
                changes.append((tick, str(uid), point(destination)))
            for uid in detail.get('blocked_units', []):
                changes.append((tick, str(uid), None))
    return sorted(changes, key=lambda row: row[0])


def analyze(replay, decisions, catalog, yaw_overrides, *, spacing=80, aoe_radius=37.5,
            near_goal_radius=24, goal_change_epsilon=4, turn_threshold_degrees=.25,
            include_noncombat=False, side_filter=None, until_tick=None):
    world = replay.get('world', replay)
    frames = sorted(world.get('frames', []), key=lambda f: int(f['tick']))
    full_last_tick = int(frames[-1]['tick']) if frames else None
    if until_tick is not None:
        frames = [f for f in frames if int(f['tick']) <= until_tick]
    if not frames:
        raise ValueError('replay contains no frames (expected frames or world.frames)')
    tps = float(replay.get('ticks_per_second', world.get('ticks_per_second', 30)))
    if not math.isfinite(tps) or tps <= 0:
        raise ValueError('ticks_per_second must be finite and positive')
    if any(int(b['tick']) <= int(a['tick']) for a, b in zip(frames, frames[1:])):
        raise ValueError('frame ticks must be unique and strictly increasing')
    sides = sorted({int(u.get('side', u.get('team', 0))) for f in frames for u in unit_rows(f)})
    sides = [side_filter] if side_filter is not None else [s for s in sides if s < 2]
    result = {'schema_version': 1, 'name': replay.get('name'), 'frames': len(frames),
              'full_recorded_last_tick': full_last_tick, 'requested_until_tick': until_tick,
              'first_tick': int(frames[0]['tick']), 'last_tick': int(frames[-1]['tick']),
              'ticks_per_second': tps, 'sides': {}, 'definitions': {
                  'population': 'health > 0 and alive != false; combat role where exported, catalog combat weapons otherwise; unknown role/catalog falls back to positive or missing range',
                  'include_noncombat': include_noncombat,
                  'spacing_threshold': spacing, 'aoe_radius': aoe_radius,
                  'aoe': 'maximum alive unit centers covered by one radius-R disk, exact over sampled positions; ignores collision radius, vertical geometry, damage and obstruction',
                  'seconds': 'sampled intervals use the preceding frame state; no interpolation or proof of continuous exposure',
                  'near_goal': 'first sampled distance <= near_goal_radius from explicit combat_positioning station where exported, otherwise issued CombatIntent destination; accumulate until goal moves > goal_change_epsilon or is cleared; CancelOrders retains reference',
                  'near_goal_radius': near_goal_radius, 'goal_change_epsilon': goal_change_epsilon,
                  'turn_threshold_degrees_per_sample': turn_threshold_degrees,
                  'yaw': 'absolute wrapped actual weapon-heading minus hull-heading compared with explicit script yaw halfwidth; firing cones never imply physical limits',
                  'yaw_overrides_degrees': yaw_overrides,
                  'limitations': ['sampled path/turn sums are lower bounds and can alias turns between frames',
                                  'station reports are preferred when available; older replays only expose issued command goals',
                                  'near-goal distance and hull-turn metrics are separate from firing participation',
                                  'AoE center geometry is an exposure indicator, not predicted damage'],
              }}
    for side in sides:
        nearest, frame_minima, close_pairs, cluster_counts = [], [], [], []
        neighbor_seconds = exposure_seconds = frame_seconds = 0.0
        alive_unit_seconds = 0.0
        population = Counter()
        unknown_role_ids = set()
        all_unit_ids = set()
        per_unit = defaultdict(lambda: {'near_goal_episodes': 0, 'post_near_goal_path_distance': 0.0,
            'post_near_goal_sampled_seconds': 0.0, 'post_near_goal_hull_turn_degrees': 0.0,
            'post_near_goal_turning_seconds': 0.0, 'post_near_goal_turn_in_place_seconds': 0.0,
            'post_near_goal_max_goal_distance': 0.0})
        goals, near_started, previous = {}, {}, {}
        goal_changes = goals_from_decisions(decisions, side)
        change_index = 0
        yaw_units = defaultdict(lambda: {'samples': 0, 'violating_samples': 0,
            'violating_sampled_seconds': 0.0, 'maximum_abs_relative_yaw_degrees': 0.0,
            'maximum_excess_degrees': 0.0})
        yaw_missing = Counter()
        firing = {}
        worst_spacing = []
        for frame_index, frame in enumerate(frames):
            tick = int(frame['tick'])
            dt = ((int(frames[frame_index + 1]['tick']) - tick) / tps
                  if frame_index + 1 < len(frames) else 0.0)
            while change_index < len(goal_changes) and goal_changes[change_index][0] <= tick:
                _, uid, goal = goal_changes[change_index]
                if goal is None or goals.get(uid) is None or math.dist(goals[uid], goal) > goal_change_epsilon:
                    near_started.pop(uid, None)
                    goals[uid] = goal
                change_index += 1
            units = [u for u in unit_rows(frame) if int(u.get('side', u.get('team', 0))) == side
                     and alive_combat(u, catalog, include_noncombat)]
            positions = [point(u['position']) for u in units]
            population[len(units)] += 1
            alive_unit_seconds += len(units) * dt
            for unit in units:
                uid = str(unit['id'])
                all_unit_ids.add(uid)
                if 'role' not in unit and definition_name(unit) not in catalog:
                    unknown_role_ids.add(uid)
            if len(positions) >= 2:
                distances = [min(math.dist(p, q) for j, q in enumerate(positions) if j != i)
                             for i, p in enumerate(positions)]
                nearest.extend(distances)
                frame_minima.append(min(distances))
                pairs = sum(math.dist(a, b) < spacing for i, a in enumerate(positions) for b in positions[i+1:])
                close_pairs.append(pairs)
                neighbor_seconds += sum(d < spacing for d in distances) * dt
                worst_spacing.append((min(distances), tick, pairs))
            cluster = maximum_disk_occupancy(positions, aoe_radius)
            cluster_counts.append(cluster)
            exposure_seconds += (cluster >= 2) * dt
            frame_seconds += dt
            current = {}
            for unit in units:
                uid = str(unit['id'])
                p = point(unit['position'])
                heading = unit.get('heading')
                goal = goals.get(uid)
                prior = previous.get(uid)
                metrics = per_unit[uid]
                metrics['definition'] = definition_name(unit)
                counters = unit.get('shots_fired')
                if isinstance(counters, list) and counters:
                    row = firing.setdefault(uid, {'definition': definition_name(unit),
                        'observed_launch_events': 0, 'samples': 0, 'counter_resets': 0,
                        'first_observed_tick': tick, 'last_observed_tick': tick,
                        'first_counters': list(counters), 'last_counters': list(counters)})
                    if row['samples']:
                        if len(row['last_counters']) != len(counters):
                            row['counter_resets'] += 1
                        else:
                            for before, after in zip(row['last_counters'], counters):
                                if after >= before:
                                    row['observed_launch_events'] += after - before
                                else:
                                    row['counter_resets'] += 1
                    row['samples'] += 1
                    row['last_observed_tick'] = tick
                    row['last_counters'] = list(counters)
                if uid in near_started and prior and prior['goal'] == goal and goal is not None:
                    elapsed = (tick - prior['tick']) / tps
                    traveled = math.dist(prior['position'], p)
                    metrics['post_near_goal_path_distance'] += traveled
                    metrics['post_near_goal_sampled_seconds'] += elapsed
                    metrics['post_near_goal_max_goal_distance'] = max(metrics['post_near_goal_max_goal_distance'], math.dist(p, goal))
                    if heading is not None and prior['heading'] is not None:
                        turn = abs(math.degrees(angle_delta(float(prior['heading']), float(heading))))
                        metrics['post_near_goal_hull_turn_degrees'] += turn
                        if turn >= turn_threshold_degrees:
                            metrics['post_near_goal_turning_seconds'] += elapsed
                            if traveled <= 0.5:
                                metrics['post_near_goal_turn_in_place_seconds'] += elapsed
                if goal is not None and uid not in near_started and math.dist(p, goal) <= near_goal_radius:
                    near_started[uid] = tick
                    metrics['near_goal_episodes'] += 1
                    metrics['post_near_goal_max_goal_distance'] = max(metrics['post_near_goal_max_goal_distance'], math.dist(p, goal))
                current[uid] = {'tick': tick, 'position': p, 'heading': heading, 'goal': goal}
                mounts = weapons(catalog.get(definition_name(unit), {}))
                headings = unit.get('weapon_headings')
                if headings is None:
                    eligible = next((i for i, w in enumerate(mounts) if w.get('turret', True)
                                     and not w.get('manual_fire') and not w.get('is_shield') and not w.get('interceptor')), 0)
                    headings = [None] * (eligible + 1)
                    headings[eligible] = unit.get('weapon_heading')
                for mount_index, weapon_heading in enumerate(headings):
                    limit = yaw_overrides.get(definition_name(unit))
                    if limit is None and mount_index < len(mounts):
                        limit = mounts[mount_index].get('turret_yaw_limit_degrees')
                    if limit is None:
                        continue
                    if heading is None or weapon_heading is None:
                        yaw_missing[uid] += 1
                        continue
                    relative = abs(math.degrees(angle_delta(float(heading), float(weapon_heading))))
                    excess = max(0.0, relative - float(limit))
                    row = yaw_units[f'{uid}:{mount_index}']
                    row['definition'] = definition_name(unit)
                    row['limit_degrees'] = float(limit)
                    row['samples'] += 1
                    row['maximum_abs_relative_yaw_degrees'] = max(row['maximum_abs_relative_yaw_degrees'], relative)
                    row['maximum_excess_degrees'] = max(row['maximum_excess_degrees'], excess)
                    if excess > 0.001:
                        row['violating_samples'] += 1
                        row['violating_sampled_seconds'] += dt
            previous = current
        result['sides'][str(side)] = {
            'units_observed': len(all_unit_ids), 'unknown_role_population_ids': sorted(unknown_role_ids),
            'alive_unit_sampled_seconds': alive_unit_seconds,
            'alive_population_by_frame': dict(sorted(population.items())),
            'nearest_neighbor_center_distance': stats(nearest), 'minimum_pair_distance_by_frame': stats(frame_minima),
            'pairs_below_spacing_by_frame': stats(close_pairs),
            'unit_sampled_seconds_with_neighbor_below_spacing': neighbor_seconds,
            'worst_spacing_samples': [{'tick': t, 'minimum_pair_distance': d, 'close_pairs': p}
                                      for d, t, p in sorted(worst_spacing)[:10]],
            'aoe': {'maximum_centers_in_one_disk': max(cluster_counts), 'disk_occupancy_by_frame': dict(Counter(cluster_counts)),
                    'frames_with_multi_unit_disk': sum(c >= 2 for c in cluster_counts),
                    'sampled_seconds_with_multi_unit_disk': exposure_seconds,
                    'sampled_seconds': frame_seconds},
            'post_near_goal': {'per_unit': dict(per_unit), 'aggregate': {
                key: sum(row[key] for row in per_unit.values()) for key in [
                    'near_goal_episodes', 'post_near_goal_path_distance', 'post_near_goal_sampled_seconds',
                    'post_near_goal_hull_turn_degrees', 'post_near_goal_turning_seconds',
                    'post_near_goal_turn_in_place_seconds']}},
            'physical_yaw': {'per_mount': dict(yaw_units), 'missing_heading_samples_by_unit': dict(yaw_missing),
                             'violating_samples': sum(v['violating_samples'] for v in yaw_units.values()),
                             'violating_sampled_seconds': sum(v['violating_sampled_seconds'] for v in yaw_units.values())},
            'firing_participation': ({'available': True, 'source': 'ReplayUnit.shots_fired per-mount cumulative native launch-event counters',
                'semantics': 'one event increments shot_sequence once; a burst can launch several events and one event can emit multiple projectiles/damage pulses',
                'limitations': 'positive differences between retained snapshots only; pre-first-snapshot events and launches after last snapshot before death/removal cannot be recovered; counter resets are reported',
                'units_with_counter_samples': len(firing),
                'units_with_observed_launches': sum(v['observed_launch_events'] > 0 for v in firing.values()),
                'observed_launch_events': sum(v['observed_launch_events'] for v in firing.values()),
                'per_unit': firing} if firing else {'available': False,
                'reason': 'No explicit per-unit shots_fired launch counters are exported in this replay. Commands, aim headings, proximity and health deltas cannot attribute shots.'}),
        }
    return result


def self_check():
    assert maximum_disk_occupancy([(0, 0), (1.8, 0), (.9, 1.8 * math.sqrt(3) / 2)], 1) == 2
    assert maximum_disk_occupancy([(-1, 0), (0, 0), (1, 0)], 1) == 3
    def unit(uid, x, health=100, heading=0, weapon_heading=0):
        return {'id': str(uid), 'side': 0, 'role': 'combat', 'definition': 'test',
                'position': [x, 0], 'health': health, 'heading': heading, 'weapon_heading': weapon_heading}
    replay = {'ticks_per_second': 1, 'world': {'frames': [
        {'tick': 0, 'units': [unit(1, 0), unit(2, 3), unit(3, 1, health=0)]},
        {'tick': 1, 'units': [unit(1, 0, heading=math.pi, weapon_heading=0), unit(2, 3)]},
        {'tick': 2, 'units': [unit(1, 5, heading=-math.pi + .01, weapon_heading=math.pi), unit(2, 8)]},
    ]}}
    decisions = [{'tick': 0, 'side': 0, 'issued': [{'command': {'kind': 'combat_intent', 'unit': 1,
                  'destination': {'x': 0, 'z': 0}}}]}]
    report = analyze(replay, decisions, {}, {'test': 90}, aoe_radius=2)
    side = report['sides']['0']
    assert side['units_observed'] == 2
    assert side['nearest_neighbor_center_distance']['min'] == 3
    assert side['aoe']['maximum_centers_in_one_disk'] == 2
    assert side['physical_yaw']['violating_samples'] == 1
    assert side['physical_yaw']['violating_sampled_seconds'] == 1
    assert side['post_near_goal']['per_unit']['1']['post_near_goal_path_distance'] == 5
    assert side['post_near_goal']['per_unit']['1']['near_goal_episodes'] == 1
    assert not side['firing_participation']['available']
    for index, frame in enumerate(replay['world']['frames']):
        frame['units'][0]['shots_fired'] = [index * 2]
    counted = analyze(replay, decisions, {}, {'test': 90})['sides']['0']['firing_participation']
    assert counted['available'] and counted['observed_launch_events'] == 4
    assert counted['units_with_observed_launches'] == 1
    station_only = [{'tick': 0, 'side': 0, 'events': [{'event': 'combat_positioning',
                     'detail': json.dumps({'stations': [['1', {'x': 0, 'z': 0}]], 'blocked_units': []})}]}]
    station_report = analyze(replay, station_only, {}, {})['sides']['0']
    assert station_report['post_near_goal']['per_unit']['1']['near_goal_episodes'] == 1
    assert station_report['post_near_goal']['per_unit']['1']['post_near_goal_path_distance'] == 5
    null_then_station = [
        {'tick': 0, 'side': 0, 'issued': [{'command': {'kind': 'combat_intent', 'unit': 1, 'destination': None}}]},
        {'tick': 1, 'side': 0, 'issued': [{'command': {'kind': 'combat_intent', 'unit': 1, 'destination': [0, 0]}}]},
    ]
    resumed = analyze(replay, null_then_station, {}, {})['sides']['0']['post_near_goal']['per_unit']['1']
    assert resumed['near_goal_episodes'] == 1 and resumed['post_near_goal_path_distance'] == 5
    cut = analyze(replay, decisions, {}, {}, until_tick=1)
    assert cut['last_tick'] == 1 and cut['full_recorded_last_tick'] == 2
    assert cut['sides']['0']['post_near_goal']['per_unit']['1']['post_near_goal_path_distance'] == 0


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--run', type=Path)
    parser.add_argument('--replay', type=Path)
    parser.add_argument('--decisions', type=Path)
    parser.add_argument('--catalog', type=Path)
    parser.add_argument('--out', type=Path, help='new JSON output path; refuses overwrite')
    parser.add_argument('--side', type=int, choices=[0, 1])
    parser.add_argument('--until-tick', type=int, help='include frames at/before this tick for matched-horizon comparisons')
    parser.add_argument('--spacing', type=float, default=80)
    parser.add_argument('--aoe-radius', type=float, default=37.5)
    parser.add_argument('--near-goal-radius', type=float, default=24)
    parser.add_argument('--goal-change-epsilon', type=float, default=4)
    parser.add_argument('--yaw-limit', action='append', default=[], metavar='UNIT=DEGREES',
                        help='explicit source-backed physical halfwidth override; never inferred from firing cone')
    parser.add_argument('--include-noncombat', action='store_true')
    parser.add_argument('--self-check', action='store_true')
    args = parser.parse_args()
    if args.self_check:
        self_check()
        if not args.run and not args.replay:
            print('synthetic checks passed')
            return
    replay_path = args.replay or (args.run / 'replay.json' if args.run else None)
    if replay_path is None:
        parser.error('--run or --replay is required')
    for name in ['spacing', 'aoe_radius', 'near_goal_radius', 'goal_change_epsilon']:
        value = getattr(args, name)
        if not math.isfinite(value) or value < 0:
            parser.error(f'--{name.replace("_", "-")} must be finite and nonnegative')
    overrides = {}
    for item in args.yaw_limit:
        name, value = item.split('=', 1)
        value = float(value)
        if not name or not math.isfinite(value) or not 0 <= value <= 180:
            parser.error('--yaw-limit requires UNIT=DEGREES with halfwidth in [0,180]')
        overrides[name] = value
    replay = json.loads(replay_path.read_text(encoding='utf-8-sig'))
    decision_path = args.decisions or (args.run / 'decisions.jsonl' if args.run else None)
    if decision_path and decision_path.exists():
        decisions = [json.loads(line) for line in decision_path.read_text(encoding='utf-8-sig').splitlines() if line.strip()]
    else:
        decisions = replay.get('decisions', [])
    catalog = {}
    if args.catalog:
        document = json.loads(args.catalog.read_text(encoding='utf-8-sig'))
        catalog = document.get('unit_catalog', document.get('units', document))
    report = analyze(replay, decisions, catalog, overrides, spacing=args.spacing, aoe_radius=args.aoe_radius,
                     near_goal_radius=args.near_goal_radius, goal_change_epsilon=args.goal_change_epsilon,
                     include_noncombat=args.include_noncombat, side_filter=args.side, until_tick=args.until_tick)
    report['provenance'] = {str(path): {'sha256': hashlib.sha256(path.read_bytes()).hexdigest()}
                            for path in [replay_path, decision_path, args.catalog]
                            if path is not None and path.exists()}
    report['provenance']['analyzer_sha256'] = hashlib.sha256(Path(__file__).read_bytes()).hexdigest()
    encoded = json.dumps(report, indent=2, sort_keys=True, allow_nan=False) + '\n'
    if args.out:
        args.out.parent.mkdir(parents=True, exist_ok=True)
        with args.out.open('x', encoding='utf-8', newline='\n') as handle:
            handle.write(encoded)
        print(f'wrote {args.out}')
    else:
        print(encoded, end='')


if __name__ == '__main__':
    main()
