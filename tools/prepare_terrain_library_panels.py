"""Generate balanced train/development/final panels over Codex's 8-map terrain library.

Reads ``terrain-map-library/maps/*.json`` without modifying any existing maps or tools,
recomputes passability layers for all movement classes in the supplied unit catalog,
and writes flat ``train-*.json``, ``development-*.json``, ``final-*.json`` scenarios plus
``training-config.json`` and ``manifest.json`` into a NEW ``--out`` directory.
"""
from __future__ import annotations

import argparse
from collections import Counter
import hashlib
import importlib.util
import json
import math
from pathlib import Path
import random
import sys

TOOLS = Path(__file__).resolve().parent
ROOT = TOOLS.parent
MAP_NAMES = (
    'open',
    'isthmus',
    'hills',
    'valley',
    'ridge-pass',
    'plateau',
    'choke-narrow',
    'choke-wide',
)
HIGH_CONTEST_MAPS = frozenset(('isthmus', 'ridge-pass', 'plateau', 'choke-narrow'))
RATIOS_MODERATE = (0.75, 0.95, 1.15, 1.35)
RATIOS_HIGH = (1.0, 1.25, 1.5, 1.75)
STRATA = tuple((t, m) for t in MAP_NAMES for m in ('defend', 'raid'))
DEFAULT_Z_CENTERS = (1280.0, 1536.0, 1792.0)
MAX_ATTEMPTS = 64


def _load(name, filename):
    spec = importlib.util.spec_from_file_location(name, TOOLS / filename)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


generator = _load('tlp_procedural', 'prepare-procedural-battles.py')
movement = _load('tlp_movement', 'movement_terrain.py')
contested = _load('tlp_contested', 'prepare_contested_defend_panels.py')
platoon_recipe = _load('tlp_platoon_recipe', 'platoon_panel_recipe.py')


def case_seed(seed, partition, index, attempt=0):
    token = f'ach-terrain-library-panel-v1:{seed}:{partition}:{index}:{attempt}'
    return int.from_bytes(hashlib.sha256(token.encode()).digest()[:8], 'little')


def _raw(value):
    return (json.dumps(value, sort_keys=True, indent=2, allow_nan=False) + '\n').encode('utf-8')


def prepare_library_maps(maps_dir, units):
    """Load the 8 authored maps and populate passability layers for all catalog classes."""
    classes = sorted(
        {'BOT'} | {u['movement_class'] for u in units.values() if u.get('movement_class')}
    )
    prepared = {}
    for name in MAP_NAMES:
        src = Path(maps_dir) / f'{name}.json'
        data = json.loads(src.read_text(encoding='utf-8-sig'))
        heights = data['heights']
        masks = movement.passability_from_height(heights, classes)
        if name == 'isthmus':
            vals = heights['values']
            hcols = heights['cols']
            for layer in masks:
                lcols, lrows = layer['cols'], layer['rows']
                for z in range(lrows):
                    for x in range(lcols):
                        if min(
                            vals[(z + dz) * hcols + x + dx]
                            for dz in (0, 1)
                            for dx in (0, 1)
                        ) <= 0:
                            layer['passable'][z * lcols + x] = False
        updated = dict(data)
        updated['passability'] = masks
        updated.pop('content_hash', None)
        body = json.dumps(updated, sort_keys=True, separators=(',', ':'), allow_nan=False).encode('utf-8')
        updated['content_hash'] = 'authored-sha256:' + hashlib.sha256(body).hexdigest()
        prepared[name] = updated
    return prepared


def validate_library_case(scenario, terrain, units):
    """Validate layout, footprints, radar reach, and BotConfig without overriding isthmus masks."""
    generator.validate_layout(scenario['spawns'], units, scenario['map_size'])
    if (terrain['width'], terrain['depth']) != (scenario['map_size']['x'], scenario['map_size']['z']):
        raise ValueError('terrain and scenario map dimensions differ')
    spawns = {s['name']: s for s in scenario['spawns']}
    asset = spawns['protected-asset']
    bot_layer = contested._layer_for(terrain, 'BOT')
    for spawn in scenario['spawns']:
        unit = units[spawn['definition']]
        layer = contested._layer_for(terrain, unit.get('movement_class'))
        radius = unit['simulation']['radius'] if spawn['name'].startswith('mobile-') else 0
        if not contested.footprint_passable(layer, spawn['position'], radius):
            raise ValueError(f'spawn {spawn["name"]} stands on impassable terrain')
    for side in (0, 1):
        radar = spawns[f'radar-{side}']
        reach = units[radar['definition']].get('radar_radius', 0)
        if math.dist(
            (radar['position']['x'], radar['position']['z']),
            (asset['position']['x'], asset['position']['z']),
        ) > reach:
            raise ValueError(f'radar-{side} cannot reach protected-asset')
    for bot in scenario['bots']:
        contested.validate_bot_config(bot)
        if not contested.footprint_passable(bot_layer, bot['rally'], 0):
            raise ValueError('bot rally stands on impassable terrain')
    return True


def _build_encounter(
    *,
    terrain_name,
    terrain,
    defender_west,
    match,
    units,
    pools,
    factions,
    rng,
    generated_seed,
):
    rosters = [match['own'], match['enemy']]  # index 0 = side-0 defend before raid flip
    width, depth = terrain['width'], terrain['depth']
    size = {'x': width, 'z': depth}
    max_radius = max(units[n]['simulation']['radius'] for roster in rosters for n in roster)
    spacing = max(96, math.ceil((2 * max_radius + 32) / 16) * 16, rng.choice([112, 128, 144]))
    dims = []
    for roster in rosters:
        columns = max(1, math.ceil(math.sqrt(len(roster) / 2)))
        rows = math.ceil(len(roster) / columns)
        dims.append(((columns - 1) * spacing, (rows - 1) * spacing, columns))

    z_center = 1536.0 if terrain_name == 'isthmus' else rng.choice(DEFAULT_Z_CENTERS)
    west_x = rng.uniform(1536.0, 2048.0)
    east_x = rng.uniform(4096.0, 4608.0)
    if defender_west:
        centers = [(west_x, z_center), (east_x, z_center)]
    else:
        centers = [(east_x, z_center), (west_x, z_center)]

    # Clamp X centers so both formations stay comfortably inside map bounds and outside [2600, 3544].
    margin_asset = 448.0
    adjusted = []
    for side_idx, (cx, cz) in enumerate(centers):
        w_half = dims[side_idx][0] / 2.0
        is_west = cx < 3072.0
        min_cx = (margin_asset + w_half + 128.0) if (is_west and side_idx == 0) else (w_half + 256.0)
        max_cx = (width - margin_asset - w_half - 128.0) if (not is_west and side_idx == 0) else (width - w_half - 256.0)
        if is_west:
            cx = min(max(cx, min_cx), 2560.0 - w_half)
        else:
            cx = max(min(cx, max_cx), 3584.0 + w_half)
        adjusted.append((round(cx / 16.0) * 16.0, round(cz / 16.0) * 16.0))
    centers = adjusted

    spawns = []
    for side_idx, roster in enumerate(rosters):
        w, d, columns = dims[side_idx]
        cx, cz = centers[side_idx]
        for i, name in enumerate(roster):
            spawns.append({
                'definition': name,
                'side': side_idx,
                'name': f'mobile-{side_idx}-{i}',
                'position': {
                    'x': round(cx - w / 2.0 + (i % columns) * spacing, 4),
                    'z': round(cz - d / 2.0 + (i // columns) * spacing, 4),
                },
            })

    def_sign = -1.0 if defender_west else 1.0
    asset_x = round((centers[0][0] + def_sign * (dims[0][0] / 2.0 + 384.0)) / 16.0) * 16.0
    asset = {'x': asset_x, 'z': centers[0][1]}
    spawns.append({
        'definition': pools[factions[0]]['asset'],
        'side': 0,
        'name': 'protected-asset',
        'position': asset,
    })
    for side_idx in (0, 1):
        radar_z = asset['z'] + (320.0 if side_idx else -320.0)
        spawns.append({
            'definition': pools[factions[side_idx]]['radar'],
            'side': side_idx,
            'name': f'radar-{side_idx}',
            'position': {'x': asset['x'], 'z': radar_z},
        })

    slowest = min(units[n]['simulation']['max_speed'] for roster in rosters for n in roster)
    distance = max(
        math.hypot(s['position']['x'] - asset['x'], s['position']['z'] - asset['z'])
        for s in spawns
        if s['name'].startswith('mobile-')
    )
    horizon = min(9000, math.ceil((2.0 * distance / slowest + 60.0) / 10.0) * 300)
    energy_allowance = generator.weapon_energy_allowance(spawns, units, horizon)
    energy_bank = max(100000, math.ceil(max(energy_allowance) / 1000.0) * 1000)

    bots = []
    scout_assignments = []
    for side_idx in (0, 1):
        scouts = [
            s for s in spawns
            if s['side'] == side_idx and s['definition'] in pools[factions[side_idx]].get('scouts', [])
        ]
        attached = len(rosters[side_idx]) - len(scouts)
        scout_assignments.append([
            {'name': s['name'], 'job': 'reconnaissance', 'from': 0, 'until': horizon}
            for s in scouts
        ])
        rally = (
            asset
            if side_idx == 0
            else {'x': round(centers[1][0] / 16.0) * 16.0, 'z': round(centers[1][1] / 16.0) * 16.0}
        )
        bot = {
            'mission': 'defend' if side_idx == 0 else 'raid',
            'rally': rally,
            'region': {'center': {'x': width / 2.0, 'z': depth / 2.0}, 'radius': math.hypot(width, depth) / 2.0 + 64.0},
            'deadline': horizon,
            'expires': horizon + 30,
            'cadences': {'execution': 15},
            'combat_execution': 'coordinated',
            'platoon_policy': 'coordinated',
            'initial_squad_size': rng.randint(1, max(1, min(attached, 12))),
            'request_reinforcement': False,
            'product': pools[factions[side_idx]]['product'],
            'destruction_evidence': 'witnessed',
            'station_recovery': 'supported',
            'surround_transit': 'separated',
        }
        if side_idx == 1:
            bot['raid_plan_mask'] = 'assault_only'
        if terrain_name != 'open':
            bot['terrain_navigation'] = 'shortest'
            if side_idx == 0:
                bot['terrain_positioning'] = 'tactical_high_ground'
        if scouts:
            bot['scouting'] = {'policy': 'evasive', 'seed': generated_seed}
        bots.append(bot)

    scenario = {
        'schema_version': 1,
        'name': f'terrain-lib-{terrain_name}-{generated_seed}',
        'seed': generated_seed,
        'map_size': size,
        'max_ticks': horizon,
        'catalog_path': 'inputs/catalog.json',
        'map_path': f'inputs/map-{terrain_name}.json',
        'spawns': spawns,
        'mission_targets': ['protected-asset', 'protected-asset'],
        'bots': bots,
        'scout_assignments': scout_assignments,
        'starting_resources': {'metal': 0, 'energy': energy_bank},
        'base_storage': {'metal': 1000, 'energy': energy_bank},
        'sensors': [{'sight': 0, 'radar': 0, 'error': 8}, {'sight': 0, 'radar': 0, 'error': 8}],
    }
    return scenario


def build_case(
    units,
    pools,
    maps,
    *,
    seed,
    partition,
    index,
    terrain_name,
    mission,
    ratio,
    defender_west,
    min_units=4,
    max_units=18,
    energy_per_metal=60.0,
    tolerance=0.15,
):
    last_error = None
    for attempt in range(MAX_ATTEMPTS):
        generated_seed = case_seed(seed, partition, index, attempt)
        rng = random.Random(generated_seed)
        ours = min_units + ((index + attempt) % max(1, (max_units - min_units + 1)))
        factions = [rng.choice(sorted(pools)), rng.choice(sorted(pools))]
        try:
            if ratio >= 1.0:
                match = contested.sample_pressure_match(
                    units, pools, rng, own_count=ours, own_faction=factions[0], enemy_faction=factions[1],
                    max_units=max_units, ratio=ratio, energy_per_metal=energy_per_metal,
                    tolerance=tolerance, min_units=min_units,
                )
            else:
                inv = contested.sample_pressure_match(
                    units, pools, rng, own_count=ours, own_faction=factions[1], enemy_faction=factions[0],
                    max_units=max_units, ratio=1.0 / ratio, energy_per_metal=energy_per_metal,
                    tolerance=tolerance, min_units=min_units,
                )
                match = {
                    'own': inv['enemy'],
                    'enemy': inv['own'],
                    'own_value': inv['enemy_value'],
                    'enemy_value': inv['own_value'],
                    'target_enemy_own_ratio': float(ratio),
                    'budget_attempts': inv['budget_attempts'],
                }
            scenario = _build_encounter(
                terrain_name=terrain_name,
                terrain=maps[terrain_name],
                defender_west=defender_west,
                match=match,
                units=units,
                pools=pools,
                factions=factions,
                rng=rng,
                generated_seed=generated_seed,
            )
            if mission == 'raid':
                platoon_recipe.apply_raid_perspective(scenario)
            validate_library_case(scenario, maps[terrain_name], units)
            return {
                'scenario': scenario,
                'match': match,
                'factions': factions,
                'generation_seed': generated_seed,
                'attempt': attempt,
                'terrain': terrain_name,
                'mission': mission,
                'ratio': ratio,
                'defender_side': 1 if mission == 'raid' else 0,
                'defender_west': defender_west,
            }
        except ValueError as err:
            last_error = err
            continue
    raise ValueError(
        f'could not construct {partition}/{index} ({terrain_name}/{mission}, ratio={ratio}) after {MAX_ATTEMPTS} attempts: {last_error}'
    )


def build_panel(
    out,
    *,
    catalog_path,
    pools_path,
    maps_dir,
    train_cases=128,
    development_cases=64,
    final_cases=64,
    seed=20261122,
    workers=24,
    iterations=40,
    min_units=4,
    max_units=18,
    energy_per_metal=60.0,
    tolerance=0.15,
):
    out = Path(out)
    if out.exists():
        raise ValueError(f'refusing to overwrite existing output {out}')
    counts = {'train': train_cases, 'development': development_cases, 'final': final_cases}
    if any(type(v) is not int or v < 0 for v in counts.values()) or sum(counts.values()) < 1:
        raise ValueError('partition counts must be non-negative integers with non-zero sum')
    if train_cases < 1 or development_cases < 1:
        raise ValueError('train and development must each have at least one scenario for training-config.json')
    if type(workers) is not int or not 1 <= workers <= 64:
        raise ValueError('workers must be 1..=64')
    if type(iterations) is not int or not 2 <= iterations <= 10000:
        raise ValueError('iterations must be 2..=10000')

    catalog_bytes = Path(catalog_path).read_bytes()
    pools_bytes = Path(pools_path).read_bytes()
    units = json.loads(catalog_bytes.decode('utf-8-sig'))['unit_catalog']
    pools = json.loads(pools_bytes.decode('utf-8-sig'))['factions']
    generator.validate_inputs(units, pools, energy_per_metal)

    maps = prepare_library_maps(maps_dir, units)
    files = {
        'inputs/catalog.json': catalog_bytes,
        'inputs/faction-pools.json': pools_bytes,
    }
    for map_name, map_obj in maps.items():
        files[f'inputs/map-{map_name}.json'] = _raw(map_obj)

    records = []
    partition_files = {k: [] for k in ('train', 'development', 'final')}
    all_seeds = set()

    for partition in ('train', 'development', 'final'):
        count = counts[partition]
        digits = max(3, len(str(max(0, count - 1))))
        for i in range(count):
            stratum_idx = i % len(STRATA)
            cycle = i // len(STRATA)
            terrain_name, mission = STRATA[stratum_idx]
            rungs = RATIOS_HIGH if terrain_name in HIGH_CONTEST_MAPS else RATIOS_MODERATE
            ratio = rungs[cycle % len(rungs)]
            defender_west = ((cycle + (1 if partition == 'development' else 0)) % 2) == 0
            built = build_case(
                units,
                pools,
                maps,
                seed=seed,
                partition=partition,
                index=i,
                terrain_name=terrain_name,
                mission=mission,
                ratio=ratio,
                defender_west=defender_west,
                min_units=min_units,
                max_units=max_units,
                energy_per_metal=energy_per_metal,
                tolerance=tolerance,
            )
            if built['generation_seed'] in all_seeds:
                raise ValueError('duplicate generation seed across partitions')
            all_seeds.add(built['generation_seed'])
            rel = f'{partition}-{i:0{digits}d}.json'
            files[rel] = _raw(built['scenario'])
            partition_files[partition].append(rel)
            records.append({
                'file': rel,
                'partition': partition,
                'index': i,
                'terrain': terrain_name,
                'mission': mission,
                'defender_side': built['defender_side'],
                'defender_west': defender_west,
                'ratio': ratio,
                'generation_seed': built['generation_seed'],
                'attempt': built['attempt'],
                'max_ticks': built['scenario']['max_ticks'],
                'factions': built['factions'],
                'mobile_counts': [len(built['match']['own']), len(built['match']['enemy'])],
            })

    training_config = {
        'schema_version': 1,
        'algorithm': 'ppo',
        'train': partition_files['train'],
        'development': partition_files['development'],
        'seeds': [7],
        'development_seeds': [11],
        'side': 0,
        'workers': workers,
        'seed': 1,
        'hidden': 64,
        'iterations': iterations,
        'epochs': 4,
        'batch_size': 64,
        'learning_rate': 0.003,
        'learning_rate_final': 0.0005,
        'learning_rate_decay_iterations': iterations,
        'critic_learning_rate': 0.003,
        'clip': 0.2,
        'entropy': 0.02,
        'gamma': 0.99,
        'gae_lambda': 0.95,
        'teacher': 'coordinated',
        'diagnostics': True,
        'reward_profile': 'resource_value_v3',
        'research_only': True,
        'actor_advantage_baseline': 'group_relative',
        'actor_archive_interval': 5,
        'scripted_baselines': False,
        'parallel_evaluation': True,
        'policy_decision_interval': 120,
        'step_reward_mode': 'combat_shaped_v1',
        'episode_weighted_loss': True,
        'rollouts_per_case': 4,
        'selection_window': 3,
        'feature_schema': 'v4',
    }
    files['training-config.json'] = _raw(training_config)

    manifest = {
        'schema_version': 1,
        'generator_version': 'ach-terrain-library-panels-v1',
        'generator_sha256': hashlib.sha256(Path(__file__).read_bytes()).hexdigest(),
        'settings': {
            'seed': seed,
            'train': train_cases,
            'development': development_cases,
            'final': final_cases,
            'workers': workers,
            'iterations': iterations,
            'min_units': min_units,
            'max_units': max_units,
            'energy_per_metal': energy_per_metal,
            'tolerance': tolerance,
        },
        'strata_counts': dict(Counter(f'{r["partition"]}:{r["terrain"]}/{r["mission"]}' for r in records)),
        'cases': records,
    }
    files['manifest.json'] = _raw(manifest)

    out.mkdir(parents=True)
    for rel, data in files.items():
        dest = out / rel
        dest.parent.mkdir(parents=True, exist_ok=True)
        dest.write_bytes(data)
    return manifest


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--out', type=Path, required=True)
    parser.add_argument(
        '--catalog',
        type=Path,
        default=ROOT / '.review' / 'overnight-20261121' / 'broad-panels' / 'catalog.json',
    )
    parser.add_argument('--pools', type=Path, default=TOOLS / 'fixtures' / 'faction-pools-v1.json')
    parser.add_argument('--maps-dir', type=Path, default=ROOT / 'terrain-map-library' / 'maps')
    parser.add_argument('--train', type=int, default=128)
    parser.add_argument('--development', type=int, default=64)
    parser.add_argument('--final', type=int, default=64)
    parser.add_argument('--seed', type=int, default=20261122)
    parser.add_argument('--workers', type=int, default=24)
    parser.add_argument('--iterations', type=int, default=40)
    args = parser.parse_args()
    manifest = build_panel(
        args.out,
        catalog_path=args.catalog,
        pools_path=args.pools,
        maps_dir=args.maps_dir,
        train_cases=args.train,
        development_cases=args.development,
        final_cases=args.final,
        seed=args.seed,
        workers=args.workers,
        iterations=args.iterations,
    )
    print(
        json.dumps(
            {
                'output': str(args.out),
                'cases': len(manifest['cases']),
                'train': args.train,
                'development': args.development,
                'final': args.final,
            },
            indent=2,
        )
    )


if __name__ == '__main__':
    main()
