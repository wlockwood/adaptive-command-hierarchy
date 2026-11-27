"""Opt-in contested Defend panels: active attackers, pressure ratios, short engagement gaps.

Composes the unmodified ``prepare-procedural-battles.py`` (encounter/terrain/layout
construction) and ``movement_terrain.py`` (slope masks) into a NEW portable bundle
whose every episode is a learner-side Defend (side 0 owns the protected asset).
It never runs MiniBAR, never reads held-out outcomes, and writes only ``--out``.

Differences from the default procedural recipe (all opt-in, default recipe untouched):

* The raiding opponent (side 1) is configured explicitly: ``platoon_policy:
  coordinated``, ``raid_plan_mask: assault_only``, ``rally`` at the centre of its
  own spawn formation, and ``terrain_navigation: shortest`` on ridge/choke maps.
  The default recipe leaves this side on ``platoon_policy: legacy``, which the
  runtime refuses to combine with terrain navigation.
* The attacker's mobile force value is ``pressure_ratio`` times the defender's
  (``pressure_ratios`` cycles deterministically over cases).
* The gap between the two formations (initial engagement distance) is drawn from
  ``engagement_gap`` instead of the default 1024..1792 band.

The 40%-75% initial Defend win band is an OBJECTIVE of the defaults, not something
this generator measures. Only a native evaluation can confirm it.
"""
from __future__ import annotations

import argparse
from collections import Counter
import hashlib
import importlib.util
import json
import math
import random
import sys
from pathlib import Path

TOOLS = Path(__file__).resolve().parent
ROOT = TOOLS.parent
GENERATOR_VERSION = 'ach-contested-defend-v1'
SEED_DOMAIN = 'ach-contested-defend-v1'
PANELS = ('train', 'development', 'final')
PANEL_DEFAULTS = {'train': 128, 'development': 32, 'final': 32}
MAX_PANEL_CASES = 2048
MAX_ATTEMPTS = 32
MIN_PRESSURE, MAX_PRESSURE = 1.0, 4.0
DEFAULT_PRESSURE_RATIOS = (1.25, 1.5, 2.0)
GAP_BOUNDS = (256, 1792)
DEFAULT_ENGAGEMENT_GAP = (640, 1024)
UPSTREAM_GAP_CALL = (1024, 1792)  # randint arguments of the default formation gap
TARGET_WIN_BAND = (0.40, 0.75)
DEFENDER, ATTACKER = 0, 1

# Field names accepted by the runtime BotConfig (serde deny_unknown_fields). The
# test suite compares this list with crates/ach-core/src/runtime.rs when present.
BOT_CONFIG_FIELDS = frozenset((
    'doctrine', 'mission', 'target', 'region', 'rally', 'arrival_radius', 'destruction_evidence',
    'deadline', 'delivery_deadline', 'expires', 'budget', 'request_reinforcement', 'product',
    'initial_squad_size', 'cadences', 'selector', 'platoon_policy', 'combat_execution',
    'idle_arc_alignment', 'travel_prediction', 'station_ordering', 'travel_formation',
    'platoon_model', 'squad_model', 'squad_trace', 'squad_sampling_seed',
    'policy_sampling', 'policy_teacher', 'policy_teacher_rollout', 'policy_trace',
    'withdrawal_approach', 'active_defense', 'orderly_withdrawal', 'raid_plan_mask',
    'surround_transit', 'shared_fire_target', 'raid_maneuver_anchor', 'station_recovery',
    'terrain_positioning', 'terrain_station_choice', 'terrain_refusal',
    'coherent_terrain_execution', 'terrain_navigation', 'recover_progress_v1', 'terrain_route_pin',
    'terrain_selection_capture', 'terrain_headroom_capture', 'ingress_witness_capture',
    'terrain_route_model', 'maintain_target_sight', 'scouting', 'engagement_readiness',
    'policy_decision_interval'))
PLATOON_POLICIES = frozenset(('legacy', 'coordinated', 'direct', 'screen', 'pincer', 'regroup', 'learned'))
COMBAT_EXECUTIONS = frozenset(('historical', 'coordinated', 'synchronized'))
RAID_PLAN_MASKS = frozenset(('all', 'no_screen', 'assault_only'))
TERRAIN_NAVIGATIONS = frozenset(('off', 'shortest', 'safer', 'learned'))
TERRAIN_POSITIONINGS = frozenset(('off', 'mobility_refuge', 'tactical_high_ground'))
MISSIONS = frozenset(('hold', 'withdraw', 'delay', 'defend', 'raid'))


def _load(name, filename):
    spec = importlib.util.spec_from_file_location(name, TOOLS / filename)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


generator = _load('contested_defend_procedural', 'prepare-procedural-battles.py')
movement = _load('contested_defend_movement', 'movement_terrain.py')


def digest(data):
    return hashlib.sha256(data).hexdigest()


def case_seed(seed, partition, index, attempt=0):
    """Deterministic seed in a domain disjoint from the default procedural seeds."""
    text = f'{SEED_DOMAIN}:{seed}:{partition}:{index}:{attempt}'
    return int.from_bytes(hashlib.sha256(text.encode()).digest()[:8], 'little')


def _finite_number(value):
    return not isinstance(value, bool) and isinstance(value, (int, float)) and math.isfinite(value)


def validate_pressure_ratios(ratios):
    if isinstance(ratios, (str, bytes)) or not hasattr(ratios, '__len__') or not 1 <= len(ratios) <= 16:
        raise ValueError('pressure_ratios must be a list of 1..16 ratios')
    result = []
    for ratio in ratios:
        if not _finite_number(ratio) or not MIN_PRESSURE <= ratio <= MAX_PRESSURE:
            raise ValueError(f'pressure ratio must be finite and within {MIN_PRESSURE}..{MAX_PRESSURE}')
        result.append(float(ratio))
    return tuple(result)


def validate_engagement_gap(gap):
    try:
        low, high = gap
    except (TypeError, ValueError):
        raise ValueError('engagement_gap must be a [min, max] pair') from None
    if any(type(v) is not int for v in (low, high)) or not GAP_BOUNDS[0] <= low <= high <= GAP_BOUNDS[1]:
        raise ValueError(f'engagement_gap must be integers with {GAP_BOUNDS[0]} <= min <= max <= {GAP_BOUNDS[1]}')
    return int(low), int(high)


def sample_pressure_match(units, pools, rng, *, own_count, own_faction, enemy_faction, max_units,
                          ratio, energy_per_metal, tolerance, min_units=1):
    """Like the default ``sample_match`` but with an explicit enemy/own value ratio."""
    validate_pressure_ratios([ratio])
    if own_count < 1 or own_count > max_units:
        raise ValueError('no feasible count/budget match within requested bounds')
    own_names = pools[own_faction]['combat']
    own_scouts = pools[own_faction].get('scouts', [])
    enemy_scouts = pools[enemy_faction].get('scouts', [])
    enemy_names = pools[enemy_faction]['combat'] + enemy_scouts
    enemy_costs = [generator.value(units[n], energy_per_metal) for n in enemy_names]
    for attempt in range(192):
        weights = [rng.uniform(.1, 1.5) for _ in own_names]
        scout_count = rng.randint(0, own_count // 10) if own_scouts else 0
        own = rng.choices(own_names, weights=weights, k=own_count - scout_count)
        if own_count >= 3 and len(set(own)) == 1:
            own[-1] = rng.choice([n for n in own_names if n != own[0]])
        own += rng.choices(own_scouts, k=scout_count)
        rng.shuffle(own)
        own_value = sum(generator.value(units[n], energy_per_metal) for n in own)
        target = own_value * ratio
        low = max(min_units, math.ceil(target * (1 - tolerance) / max(enemy_costs)))
        high = min(max_units, math.floor(target * (1 + tolerance) / min(enemy_costs)))
        if low > high:
            continue
        count = max(low, min(high, round(math.exp(rng.uniform(math.log(low), math.log(high))))))
        enemy = generator.budget_roster(units, enemy_names, count, target, rng, energy_per_metal,
                                        tolerance, enemy_scouts)
        if enemy is not None:
            return {'own': own, 'enemy': enemy, 'own_value': own_value,
                    'enemy_value': sum(generator.value(units[n], energy_per_metal) for n in enemy),
                    'target_enemy_own_ratio': float(ratio), 'budget_attempts': attempt + 1}
    raise ValueError('no feasible pressure budget match after bounded attempts')


class GapRandom(random.Random):
    """Case RNG that narrows only the encounter's formation-gap draw.

    ``encounter`` draws the gap with ``randint(1024, 1792)``. Intercepting exactly
    that call lets the unmodified encounter builder run with a configured gap while
    every other draw is untouched. ``gap_calls`` lets the caller prove the hook fired
    once, so an upstream change fails loudly instead of silently ignoring the gap.
    """

    def __init__(self, seed):
        super().__init__(seed)
        self.gap_range = None
        self.gap_calls = 0

    def randint(self, a, b):
        if (a, b) == UPSTREAM_GAP_CALL and self.gap_range is not None:
            self.gap_calls += 1
            return super().randint(*self.gap_range)
        return super().randint(a, b)


def effective_gap_range(requested, units, rosters):
    """Widen the lower bound so bodies and the differential shelf stay clear."""
    radius = max(units[n]['simulation']['radius'] for roster in rosters for n in roster)
    needed = 2 * (math.ceil(radius) + 192) + 128
    low = max(requested[0], needed)
    return low, max(requested[1], low)


def mobile_spawns(scenario, side):
    return [s for s in scenario['spawns'] if s['side'] == side and s['name'].startswith('mobile-')]


def measured_gap(scenario):
    """Closest horizontal clearance between the two mobile formations' centres."""
    return (min(s['position']['x'] for s in mobile_spawns(scenario, ATTACKER))
            - max(s['position']['x'] for s in mobile_spawns(scenario, DEFENDER)))


def formation_center(scenario, side):
    spawns = mobile_spawns(scenario, side)
    xs = [s['position']['x'] for s in spawns]
    zs = [s['position']['z'] for s in spawns]
    return {'x': round((min(xs) + max(xs)) / 2 / 16) * 16, 'z': round((min(zs) + max(zs)) / 2 / 16) * 16}


def configure_contested_bots(scenario, terrain_kind):
    """Give the raiding side an active, navigating configuration (in place)."""
    bots = scenario['bots']
    if bots[DEFENDER]['mission'] != 'defend' or bots[ATTACKER]['mission'] != 'raid':
        raise ValueError('contested panels require a side-0 Defend against a side-1 raid')
    for bot in bots:
        bot['platoon_policy'] = 'coordinated'
        bot['combat_execution'] = 'coordinated'
        if terrain_kind in ('ridge', 'choke'):
            bot['terrain_navigation'] = 'shortest'
        else:
            bot.pop('terrain_navigation', None)
    attacker = bots[ATTACKER]
    attacker['raid_plan_mask'] = 'assault_only'
    attacker['rally'] = formation_center(scenario, ATTACKER)
    return scenario


def validate_bot_config(bot):
    """Python mirror of the BotConfig/HierarchyBot::new legality rules this tool relies on."""
    unknown = set(bot) - BOT_CONFIG_FIELDS
    if unknown:
        raise ValueError(f'unknown BotConfig fields: {sorted(unknown)}')
    for key, legal in (('mission', MISSIONS), ('platoon_policy', PLATOON_POLICIES),
                       ('combat_execution', COMBAT_EXECUTIONS), ('raid_plan_mask', RAID_PLAN_MASKS),
                       ('terrain_navigation', TERRAIN_NAVIGATIONS),
                       ('terrain_positioning', TERRAIN_POSITIONINGS)):
        if key in bot and bot[key] not in legal:
            raise ValueError(f'illegal {key}: {bot[key]!r}')
    policy = bot.get('platoon_policy', 'legacy')
    execution = bot.get('combat_execution', 'coordinated')
    for key in ('terrain_navigation', 'terrain_positioning'):
        if bot.get(key, 'off') != 'off' and (policy == 'legacy' or execution == 'historical'):
            raise ValueError(f'{key} requires a non-legacy policy and coordinated engagement')
    if bot.get('terrain_navigation') == 'learned' and 'terrain_route_model' not in bot:
        raise ValueError('learned terrain navigation requires a route model')
    if bot.get('squad_sampling_seed') is not None and bot.get('squad_model') is None:
        raise ValueError('Squad sampling requires a Squad model')
    return bot


def _layer_for(terrain, movement_class):
    wanted = (movement_class or 'BOT').upper()
    for layer in terrain['passability']:
        if layer['movement_class'].upper() == wanted:
            return layer
    raise ValueError(f'terrain lacks a passability layer for {wanted}')


def footprint_passable(layer, position, radius):
    cols, rows = layer['cols'], layer['rows']
    cell_x, cell_z = layer['cell_size_x'], layer['cell_size_z']
    x0, x1 = int((position['x'] - radius) // cell_x), int((position['x'] + radius) // cell_x)
    z0, z1 = int((position['z'] - radius) // cell_z), int((position['z'] + radius) // cell_z)
    if x0 < 0 or z0 < 0 or x1 >= cols or z1 >= rows:
        return False
    return all(layer['passable'][z * cols + x] for z in range(z0, z1 + 1) for x in range(x0, x1 + 1))


def validate_case(scenario, terrain, units, *, gap_range=None):
    """Layout, radar, passability and bot checks; raises ValueError on any violation."""
    generator.validate_layout(scenario['spawns'], units, scenario['map_size'])
    spawns = {s['name']: s for s in scenario['spawns']}
    asset = spawns['protected-asset']
    if asset['side'] != DEFENDER:
        raise ValueError('protected asset must belong to the defending side')
    for side in (DEFENDER, ATTACKER):
        radar = spawns[f'radar-{side}']
        reach = units[radar['definition']].get('radar_radius', 0)
        if math.dist((radar['position']['x'], radar['position']['z']),
                     (asset['position']['x'], asset['position']['z'])) > reach:
            raise ValueError('protected asset lacks initial legal radar coverage')
    if (terrain['width'], terrain['depth']) != (scenario['map_size']['x'], scenario['map_size']['z']):
        raise ValueError('terrain and scenario dimensions differ')
    classes = [layer['movement_class'] for layer in terrain['passability']]
    if terrain['passability'] != movement.passability_from_height(terrain['heights'], classes):
        raise ValueError('passability does not match the pinned slope masks')
    for spawn in scenario['spawns']:
        unit = units[spawn['definition']]
        layer = _layer_for(terrain, unit.get('movement_class'))
        radius = unit['simulation']['radius'] if spawn['name'].startswith('mobile-') else 0
        if not footprint_passable(layer, spawn['position'], radius):
            raise ValueError(f'spawn {spawn["name"]} stands on impassable terrain')
    for bot in scenario['bots']:
        validate_bot_config(bot)
        if not footprint_passable(_layer_for(terrain, 'BOT'), bot['rally'], 0):
            raise ValueError('bot rally stands on impassable terrain')
    defender, attacker = scenario['bots'][DEFENDER], scenario['bots'][ATTACKER]
    if defender['rally'] != asset['position']:
        raise ValueError('defender rally must be the protected asset')
    if (attacker['platoon_policy'], attacker.get('raid_plan_mask')) != ('coordinated', 'assault_only'):
        raise ValueError('attacker must be coordinated with assault_only raid plans')
    if attacker['rally'] != formation_center(scenario, ATTACKER):
        raise ValueError('attacker rally must be its spawn formation centre')
    if defender.get('terrain_navigation') != attacker.get('terrain_navigation'):
        raise ValueError('terrain navigation must be identical for both sides')
    if gap_range is not None and not gap_range[0] <= measured_gap(scenario) <= gap_range[1]:
        raise ValueError('formation gap outside configured engagement gap')
    return True


def build_case(units, pools, *, seed, partition, index, ratio, gap, min_units, max_units,
               energy_per_metal, tolerance, differential_terrain):
    """Deterministically build one case; retry on infeasible draws with derived seeds."""
    last_error = None
    for attempt in range(MAX_ATTEMPTS):
        generated_seed = case_seed(seed, partition, index, attempt)
        rng = GapRandom(generated_seed)
        ours = generator.sample_size(rng, min_units, max_units, index)
        factions = [rng.choice(sorted(pools)), rng.choice(sorted(pools))]
        try:
            match = sample_pressure_match(units, pools, rng, own_count=ours, own_faction=factions[0],
                enemy_faction=factions[1], max_units=max_units, ratio=ratio,
                energy_per_metal=energy_per_metal, tolerance=tolerance, min_units=min_units)
            rng.gap_range = effective_gap_range(gap, units, [match['own'], match['enemy']])
            # An odd encounter index makes side 0 the owner/defender.
            scenario, terrain, geometry = generator.encounter(match, units, pools, factions, rng,
                2 * index + 1, generated_seed, differential_terrain=differential_terrain)
            if rng.gap_calls != 1:
                raise RuntimeError('procedural encounter no longer draws the formation gap as expected')
            configure_contested_bots(scenario, geometry['terrain'])
            validate_case(scenario, terrain, units, gap_range=rng.gap_range)
        except ValueError as error:
            last_error = error
            continue
        scenario['name'] = f'contested-defend-{generated_seed}'
        return {'scenario': scenario, 'terrain': terrain, 'geometry': geometry, 'match': match,
                'factions': factions, 'generation_seed': generated_seed, 'attempt': attempt,
                'gap_range': list(rng.gap_range)}
    raise ValueError(f'no feasible contested case for {partition}/{index} after {MAX_ATTEMPTS} attempts: {last_error}')


def isolation(exposed, final):
    """Shared generation seeds / scenario hashes between exposed and final rows."""
    seeds = {r['seed'] for r in exposed} & {r['seed'] for r in final}
    hashes = {r['sha256'] for r in exposed} & {r['sha256'] for r in final}
    return {'shared_generation_seeds': len(seeds), 'shared_scenario_sha256': len(hashes)}


def build(out, catalog_path, pools_path, *, seed=1308, train_cases=PANEL_DEFAULTS['train'],
          development_cases=PANEL_DEFAULTS['development'], final_cases=PANEL_DEFAULTS['final'],
          min_units=1, max_units=128, pressure_ratios=DEFAULT_PRESSURE_RATIOS,
          engagement_gap=DEFAULT_ENGAGEMENT_GAP, energy_per_metal=60, tolerance=.15,
          differential_terrain=True):
    out = Path(out)
    if out.exists():
        raise ValueError('refusing to overwrite existing output')
    if type(differential_terrain) is not bool:
        raise ValueError('differential_terrain must be a boolean')
    if type(seed) is not int or not 0 <= seed < 2 ** 64:
        raise ValueError('invalid generation seed')
    counts = {'train': train_cases, 'development': development_cases, 'final': final_cases}
    if any(type(n) is not int or not 0 <= n <= MAX_PANEL_CASES for n in counts.values()) or not any(counts.values()):
        raise ValueError(f'panel case counts must be integers in 0..{MAX_PANEL_CASES}, at least one non-empty')
    if type(min_units) is not int or type(max_units) is not int or not 1 <= min_units <= max_units <= 512:
        raise ValueError('unit bounds must be within 1..512')
    if not _finite_number(energy_per_metal) or energy_per_metal <= 0 or not _finite_number(tolerance) or not 0 < tolerance < .3:
        raise ValueError('invalid valuation/tolerance')
    ratios = validate_pressure_ratios(pressure_ratios)
    gap = validate_engagement_gap(engagement_gap)
    catalog = generator.read(catalog_path)
    pool_doc = generator.read(pools_path)
    units, pools = catalog['unit_catalog'], pool_doc['factions']
    generator.validate_inputs(units, pools, energy_per_metal)
    catalog_bytes, pools_bytes = Path(catalog_path).read_bytes(), Path(pools_path).read_bytes()
    files = {'inputs/catalog.json': catalog_bytes, 'inputs/faction-pools.json': pools_bytes}
    records, rows = [], {label: [] for label in PANELS}
    for partition in PANELS:
        for index in range(counts[partition]):
            ratio = ratios[index % len(ratios)]
            case = build_case(units, pools, seed=seed, partition=partition, index=index, ratio=ratio, gap=gap,
                min_units=min_units, max_units=max_units, energy_per_metal=energy_per_metal,
                tolerance=tolerance, differential_terrain=differential_terrain)
            scenario, terrain, match, geometry = case['scenario'], case['terrain'], case['match'], case['geometry']
            relative = f'{partition}/{index:04d}.json'
            map_file = f'map-{partition}-{index:04d}.json'
            scenario['map_path'] = '../inputs/' + map_file
            files[relative] = generator.raw(scenario)
            files['inputs/' + map_file] = generator.raw(terrain)
            if sum(len(data) for data in files.values()) > 256 * 2 ** 20:
                raise ValueError('generated bundle exceeds 256 MiB; use smaller independent batches')
            rows[partition].append({'seed': case['generation_seed'], 'sha256': digest(files[relative])})
            forces = []
            for roster in (match['own'], match['enemy']):
                forces.append({'units': len(roster),
                    'metal': sum(units[n]['metal_cost'] for n in roster),
                    'energy': sum(units[n]['energy_cost'] for n in roster),
                    'value': sum(generator.value(units[n], energy_per_metal) for n in roster),
                    'definitions': dict(sorted(Counter(roster).items()))})
            attacker = scenario['bots'][ATTACKER]
            records.append({'file': relative, 'map_file': map_file, 'partition': partition, 'index': index,
                'generation_seed': case['generation_seed'], 'attempt': case['attempt'],
                'factions': case['factions'], 'mobile_counts': [len(match['own']), len(match['enemy'])],
                'mobile_forces': forces, 'pressure_ratio': ratio,
                'enemy_own_value_ratio': match['enemy_value'] / match['own_value'],
                'budget_attempts': match['budget_attempts'], 'defender_side': DEFENDER,
                'engagement_gap': measured_gap(scenario), 'engagement_gap_range': case['gap_range'],
                'attacker_bot': {k: attacker[k] for k in ('platoon_policy', 'raid_plan_mask', 'rally')
                                 if k in attacker} | {'terrain_navigation': attacker.get('terrain_navigation', 'off')},
                'positive_teaching_label': False, **geometry,
                'fixed_assets_separate_from_mobile_budget': [
                    {**{k: s[k] for k in ('side', 'definition', 'name')},
                     'metal': units[s['definition']]['metal_cost'], 'energy': units[s['definition']]['energy_cost'],
                     'value': generator.value(units[s['definition']], energy_per_metal)}
                    for s in scenario['spawns'] if not s['name'].startswith('mobile-')]})
    exposed = rows['train'] + rows['development']
    overlap = {'train_development_vs_final': isolation(exposed, rows['final']),
               'train_vs_development': isolation(rows['train'], rows['development'])}
    if any(v for report in overlap.values() for v in report.values()):
        raise ValueError(f'panel isolation failed: {overlap}')
    manifest = {'schema_version': 1, 'generator_version': GENERATOR_VERSION,
        'generator_sha256': digest(Path(__file__).read_bytes()), 'python_version': sys.version.split()[0],
        'settings': {'seed': seed, 'train_cases': train_cases, 'development_cases': development_cases,
            'final_cases': final_cases, 'min_units': min_units, 'max_units': max_units,
            'pressure_ratios': list(ratios), 'engagement_gap': list(gap), 'energy_per_metal': energy_per_metal,
            'tolerance': tolerance, 'differential_terrain': differential_terrain},
        'source_sha256': {'catalog': digest(catalog_bytes), 'pools': digest(pools_bytes),
            'procedural_generator': digest(Path(generator.__file__).read_bytes()),
            'movement_helper': digest(Path(movement.__file__).read_bytes()),
            'movement_profiles': digest(generator.MOVEMENT_PROFILE.read_bytes())},
        'panels': {label: {'cases': len(rows[label]), 'generation_seeds': [r['seed'] for r in rows[label]]}
                   for label in PANELS},
        'isolation': overlap,
        'objective': {'initial_defend_win_band': list(TARGET_WIN_BAND), 'measured': False,
            'note': 'Defaults aim for a non-saturated initial Defend baseline; this generator does not measure it.'},
        'valuation': 'mobile force metal + energy / energy_per_metal; fixed economic/sensor assets listed separately',
        'scope': 'exposed sampled train/development optimization data plus an independent final panel; '
                 'no E3 opened; not positive teaching labels',
        'limitations': ['Every case is a side-0 Defend; no raid-owner episodes are generated.',
            'Pressure ratios and engagement gaps are static design inputs; no win rate is measured here.',
            'Cases with infeasible budgets or impassable spawns are redrawn from a derived deterministic seed '
            '(recorded as attempt); this slightly reshapes the size distribution.',
            'Passability uses the binary corner-slope approximation of movement_terrain.py, not Recoil terrain resampling.',
            'Ground subset only; fixed assets (radar, protected asset) are costed separately.'],
        'cases': records, 'outputs': {name: digest(data) for name, data in sorted(files.items())}}
    out.mkdir(parents=True)
    for name, data in files.items():
        path = out / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(data)
    (out / 'manifest.json').write_bytes(generator.raw(manifest))
    return manifest


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('--catalog', type=Path, required=True)
    parser.add_argument('--pools', type=Path, default=TOOLS / 'fixtures' / 'faction-pools-v1.json')
    parser.add_argument('--out', type=Path, required=True)
    parser.add_argument('--config', type=Path, help='settings JSON; explicit CLI options override it')
    parser.add_argument('--differential-terrain', action=argparse.BooleanOptionalAction, default=None)
    parser.add_argument('--pressure-ratios', type=lambda t: [float(v) for v in t.split(',')], default=None,
                        help='comma-separated enemy/own force-value ratios, e.g. 1.25,1.5,2')
    parser.add_argument('--engagement-gap', type=int, nargs=2, metavar=('MIN', 'MAX'), default=None)
    for name, kind in (('seed', int), ('train-cases', int), ('development-cases', int), ('final-cases', int),
                       ('min-units', int), ('max-units', int), ('energy-per-metal', float), ('tolerance', float)):
        parser.add_argument('--' + name, type=kind, default=None)
    args = vars(parser.parse_args())
    args['catalog_path'], args['pools_path'] = args.pop('catalog'), args.pop('pools')
    try:
        config_path = args.pop('config')
        settings = generator.read(config_path) if config_path else {}
        allowed = {'seed', 'train_cases', 'development_cases', 'final_cases', 'min_units', 'max_units',
                   'pressure_ratios', 'engagement_gap', 'energy_per_metal', 'tolerance', 'differential_terrain'}
        if not isinstance(settings, dict) or set(settings) - allowed:
            raise ValueError('unknown contested panel configuration fields')
        args = {**settings, **{k: v for k, v in args.items() if v is not None}}
        manifest = build(**args)
        print(json.dumps({'output': str(args['out']), 'cases': len(manifest['cases']),
                          'panels': {k: v['cases'] for k, v in manifest['panels'].items()}}, indent=2))
    except (ValueError, OSError, KeyError) as error:
        parser.exit(1, f'prepare-contested-defend-panels: {error}\n')


if __name__ == '__main__':
    main()
