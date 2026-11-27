"""Seal a four-case diagnostic of redundant turret spending in native openings."""
from __future__ import annotations

import argparse
from dataclasses import dataclass
import json
import math
from pathlib import Path

if __package__:
    from .prepare_operations_leverage_panel import (
        CATALOG, HORIZON, RECIPE, ROOT, OpeningLayout, author_layout, load_opening_recipe, validate_sites,
    )
    from .prepare_squad_grounding_panel import compact, map_geometry_sha256, retained_exposures, sha256
else:
    from prepare_operations_leverage_panel import (
        CATALOG, HORIZON, RECIPE, ROOT, OpeningLayout, author_layout, load_opening_recipe, validate_sites,
    )
    from prepare_squad_grounding_panel import compact, map_geometry_sha256, retained_exposures, sha256


SCHEMA = 'ach-quartermaster-leverage-panel-v1'
SEED_BASE = 20261127070200
WINDOW_FIRST = 4320
WINDOW_LAST = 7400
MARGIN = 16.0
HOST_DEFENSE_DISTANCE = 300.0
PRECEDENT = ROOT / 'examples/bar-opening/placement/layout0-fortress.json'
ACTIONS = ('defer', 'mex', 'power', 'llt')
OFFER_FIELDS = ('available', 'expected_return_scale', 'source_metal_scale', 'source_energy_scale',
                'travel_scale', 'escort_value_scale', 'site_risk', 'offer_count_scale')
INPUTS = (
    'tick_fraction', 'metal_stock_fraction', 'energy_stock_fraction', 'metal_income_scale',
    'energy_income_scale', 'metal_net_income_signed', 'energy_net_income_signed', 'metal_committed_scale',
    'energy_committed_scale', 'metal_authorization_scale', 'energy_authorization_scale', 'expected_wind_scale',
    'wind_allowed', 'active_builders_scale', 'idle_builders_scale', 'mex_count_scale', 'power_count_scale',
    'llt_count_scale', 'factory_count_scale', 'combat_units_scale', 'current_contacts_scale',
    'contacts_near_assets_scale', 'commander_health_fraction', *(f'baseline_{a}' for a in ACTIONS),
    *(f'{action}_{field}' for action in ACTIONS[1:] for field in OFFER_FIELDS),
)


@dataclass(frozen=True)
class DefenseLayout:
    opening: OpeningLayout
    tower: tuple[int, int]
    enemy_products: tuple[str, ...]


LAYOUTS = (
    DefenseLayout(
        OpeningLayout('southwest-crescent', ((832, 1216), (2720, 2656)),
                      ((1120, 1280), (2576, 2384)), ('east', 'north'),
                      (1760, 1816, 38), (3960, 4920, 7800, 8040), None,
                      'A fast hostile scout and a light follower give the existing forward tower separate contact windows.'),
        (1040, 1504), ('armflea', 'armpw', 'armpw', 'armflea'),
    ),
    DefenseLayout(
        OpeningLayout('east-shelf', ((2928, 2928), (3648, 1424)),
                      ((2992, 2640), (3568, 1760)), ('north', 'south'),
                      (3152, 2184, -42), (4120, 5050, 7860, 8100), None,
                      'One light attacker and a delayed medium follower approach the flank covered by the existing tower.'),
        (3192, 2712), ('armpw', 'armwar', 'armflea', 'armflea'),
    ),
)


def actors():
    contract = dict(schema_version=1, feature_schema='ach-opening-investment-v1',
                    input_names=list(INPUTS), action_names=list(ACTIONS))
    row = len(INPUTS) + 1
    baseline = [1 + INPUTS.index(f'baseline_{action}') for action in ACTIONS]
    identity = [0.0] * (row * len(ACTIONS))
    for action, col in enumerate(baseline):
        identity[action * row + col] = MARGIN

    # Half-tick/time and half-count thresholds separate the discrete values
    # the host actually provides. These inputs reveal no opponent positions.
    clock_slope = 32.0 * HORIZON
    one_tower = 1 / 9
    two_contacts, three_contacts = 2 / 10, 3 / 11
    gates = (
        ('baseline_llt', 0.5, 16.0),
        ('tick_fraction', (WINDOW_FIRST - 0.5) / HORIZON, clock_slope),
        ('tick_fraction', (WINDOW_LAST + 0.5) / HORIZON, -clock_slope),
        ('llt_count_scale', one_tower / 2, 256.0),
        ('contacts_near_assets_scale', one_tower / 2, 256.0),
        ('contacts_near_assets_scale', (two_contacts + three_contacts) / 2, -256.0),
    )
    hidden = len(ACTIONS) + len(gates)
    output_width = hidden + 1
    output_start = row * hidden
    preference = [0.0] * (output_start + output_width * len(ACTIONS))
    for action, col in enumerate(baseline):
        preference[action * row] = -8.0
        preference[action * row + col] = 16.0
        output = output_start + action * output_width
        preference[output] = MARGIN / 2
        preference[output + 1 + action] = MARGIN / 2
    for index, (field, threshold, slope) in enumerate(gates, len(ACTIONS)):
        offset = row * index
        preference[offset] = -threshold * slope
        preference[offset + 1 + INPUTS.index(field)] = slope
        preference[output_start + 1 + index] = 24.0
    # Defer can beat the LLT teacher only when every gate is on. Under the
    # native contract, a defer teacher means no other class is legal.
    preference[output_start] -= 24.0 * (len(gates) - 1)
    return dict(contract, hidden=0, parameters=identity), dict(contract, hidden=hidden, parameters=preference)


def author_defense(layout, recipe, units):
    scenario, world = author_layout(layout.opening, recipe, units)
    own, enemy = scenario['plans']
    # Openings spawn only commanders. The shared mandatory build is bound
    # between the two nominal own extractors and the factory, before pressure.
    own.insert(2, dict(kind='build', definition='armllt', position=recipe.point(layout.tower),
                       facing=layout.opening.facings[0], deadline_ticks=HORIZON,
                       producer_definition='armcom', after=[1]))
    for step in own[3:]:
        step['after'] = [dep + 1 if dep >= 2 else dep for dep in step['after']]
    own[3]['after'] = [2]
    for step, product in zip((step for step in enemy if step['kind'] == 'produce'),
                             layout.enemy_products, strict=True):
        step['definition'] = product
    scenario['preserve_authored_extractors'] = True
    # Consume the remaining slot only by observing a newly legal LLT.
    scenario['adaptive_economy_per_side'][0].update(max_defenses=2)
    scenario['capture_investment_site_witnesses'] = True
    world['map_name'] = f'Quartermaster leverage {layout.opening.name}'
    world['content_hash'] = 'authored-sha256:' + map_geometry_sha256(world)
    validate_sites(scenario, world, units)

    assets = [step for step in own if step['definition'] in ('armmex', 'armlab')]
    distances = {str(own.index(asset)): math.dist(layout.tower, (asset['position']['x'], asset['position']['z']))
                 for asset in assets}
    turret = units['armllt']
    reach = max(weapon['range'] for weapon in turret['simulation']['weapons'])
    if any(distance >= reach for distance in distances.values()) or max(distances.values()) <= HOST_DEFENSE_DISTANCE:
        raise ValueError(f'{layout.opening.name} does not cover all assets while leaving a legal additional LLT candidate')
    if 'armllt' not in units['armcom']['build_options']:
        raise ValueError('the authored commander cannot build the mandatory LLT')
    for product in layout.enemy_products[:2]:
        if max(weapon['range'] for weapon in units[product]['simulation']['weapons']) >= reach:
            raise ValueError(f'{product} outranges the existing tower')
    evidence = dict(hypothesis=layout.opening.hypothesis, mandatory_turret_plan_index=2,
                    early_enemy_roles=list(layout.enemy_products[:2]),
                    enemy_earliest_start_ticks=list(layout.opening.enemy_queue),
                    distances_to_own_plan_assets=distances, host_defense_distance=HOST_DEFENSE_DISTANCE,
                    nominal_turret_range=reach,
                    turret_cost=dict(metal=turret['metal_cost'], energy=turret['energy_cost']),
                    pawn_cost=dict(metal=units['armpw']['metal_cost'], energy=units['armpw']['energy_cost']))
    return scenario, world, evidence


def build_payloads(catalog_bytes, ledger_bytes, *, exposed_maps=(), exposed_seeds=(), exposed_geometry=()):
    maps, seeds, geometries = set(exposed_maps), set(exposed_seeds), set(exposed_geometry)
    for row in json.loads(ledger_bytes):
        maps.update(row['maps'])
        seeds.update(row['seeds'])
        geometries.update(row.get('geometries', []))
    catalog = 'transfer/inputs/catalog.json'
    units = json.loads(catalog_bytes)['unit_catalog']
    payloads = {catalog: catalog_bytes}
    actor_pins = {}
    for name, model in zip(('identity', 'preference'), actors(), strict=True):
        path = f'actors/{name}.json'
        payloads[path] = compact(model) + b'\n'
        actor_pins[name] = dict(path=path, sha256=sha256(payloads[path]))
    recipe = load_opening_recipe()
    cases, layouts = [], {}
    for index, layout in enumerate(LAYOUTS):
        scenario, world, evidence = author_defense(layout, recipe, units)
        name = layout.opening.name
        layouts[name] = evidence
        world_bytes = compact(world) + b'\n'
        map_hash, geography = sha256(world_bytes), map_geometry_sha256(world)
        pair = [SEED_BASE + 2 * index + offset for offset in (1, 2)]
        if map_hash in maps or geography in geometries or seeds.intersection(pair):
            raise ValueError(f'Quartermaster leverage layout {name} was already exposed')
        maps.add(map_hash)
        geometries.add(geography)
        seeds.update(pair)
        for offset, seed in enumerate(pair, 1):
            case = f'{name}-{offset}'
            folder = f'transfer/{case}'
            scenario_path, map_path = f'{folder}/scenario.json', f'{folder}/map.json'
            payloads[scenario_path] = compact(dict(scenario, name=f'Quartermaster leverage {case}', seed=seed)) + b'\n'
            payloads[map_path] = world_bytes
            cases.append(dict(case_id=case, layout=name, seed=seed, scenario=scenario_path,
                              scenario_sha256=sha256(payloads[scenario_path]), map=map_path,
                              map_sha256=map_hash, map_geometry_sha256=geography, catalog=catalog,
                              catalog_sha256=sha256(catalog_bytes)))
    manifest = dict(schema=SCHEMA, diagnostic_only=True, max_native_calls=2 * len(cases), cases=cases,
                    actors=actor_pins, layouts=layouts, exposure_ledger_sha256=sha256(ledger_bytes),
                    opening_recipe_sha256=sha256(RECIPE.read_bytes()),
                    authored_turret_precedent_sha256=sha256(PRECEDENT.read_bytes()),
                    preference=dict(action='defer', teacher='llt', first_tick=WINDOW_FIRST,
                                    last_tick=WINDOW_LAST, minimum_existing_llt=1,
                                    maximum_contacts_near_assets=2))
    payloads['manifest.json'] = compact(manifest) + b'\n'
    return payloads


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--runs-root', required=True, type=Path)
    parser.add_argument('--exposure-ledger', required=True, type=Path)
    parser.add_argument('--out', required=True, type=Path)
    args = parser.parse_args()
    if args.out.exists():
        raise FileExistsError(f'refusing to replace existing panel directory {args.out}')
    runs = args.runs_root.resolve(strict=True)
    if not runs.is_dir():
        raise ValueError('Runs root must be a directory')
    payloads = build_payloads(CATALOG.read_bytes(), args.exposure_ledger.read_bytes(), **retained_exposures(runs))
    args.out.mkdir()
    for name, data in payloads.items():
        path = args.out / name
        path.parent.mkdir(parents=True, exist_ok=True)
        with path.open('xb') as stream:
            stream.write(data)
    print(f'Sealed four diagnostic case-seeds in {args.out / "manifest.json"}')


if __name__ == '__main__':
    main()
