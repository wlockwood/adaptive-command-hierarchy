"""Seal prospectively declared native panels for redundant turret spending."""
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
QUALIFICATION_SCHEMA = 'ach-quartermaster-qualification-panel-v1'
SEED_BASE = 20261127070200
SHORT_SEED_BASE = 20261127070300
QUALIFICATION_SEED_BASE = 20261127070400
WINDOW_FIRST = 4320
WINDOW_LAST = 7400
SHORT_WINDOW_LAST = 5310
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

EAST_WAVES = ('armpw', 'armwar', 'armflea', 'armflea')
SHORT_DIAGNOSTIC_LAYOUTS = (
    DefenseLayout(
        OpeningLayout('northeast-saddle', ((2928, 3072), (3488, 1392)),
                      ((2960, 2752), (3440, 1696)), ('north', 'south'),
                      (3296, 2320, 36), (4120, 5050, 7860, 8100), None,
                      'A light unit approaches the existing north tower before the delayed medium wave.'),
        (3184, 2832), EAST_WAVES,
    ),
    DefenseLayout(
        OpeningLayout('inner-shelf', ((2608, 2720), (3504, 1200)),
                      ((2672, 2448), (3440, 1520)), ('north', 'south'),
                      (3032, 2128, -35), (4060, 5110, 7920, 8160), None,
                      'An offset light approach precedes the medium wave at the covered east flank.'),
        (2880, 2512), EAST_WAVES,
    ),
)
QUALIFICATION_LAYOUTS = (
    DefenseLayout(
        OpeningLayout('north-bench', ((3152, 3088), (3600, 1456)),
                      ((3184, 2768), (3520, 1760)), ('north', 'south'),
                      (3376, 2400, 30), (4120, 5050, 7860, 8100), None,
                      'A shallow north approach to the forward tower separates a light contact from its medium follower.'),
        (3408, 2848), EAST_WAVES,
    ),
    DefenseLayout(
        OpeningLayout('midland-fold', ((2320, 2752), (3280, 1328)),
                      ((2384, 2480), (3216, 1648)), ('north', 'south'),
                      (2832, 2208, -31), (4240, 5170, 7980, 8220), None,
                      'An oblique approach crosses the tower arc at the center fold of the map.'),
        (2592, 2544), EAST_WAVES,
    ),
    DefenseLayout(
        OpeningLayout('west-step', ((912, 2496), (2816, 2400)),
                      ((1216, 2544), (2512, 2464)), ('east', 'west'),
                      (1784, 2624, 43), (4000, 4930, 7740, 7980), None,
                      'The opposing light and medium units cross a low step toward the west industrial lane.'),
        (1104, 2776), EAST_WAVES,
    ),
    DefenseLayout(
        OpeningLayout('southward-basin', ((2176, 960), (1024, 2544)),
                      ((2112, 1232), (1360, 2496)), ('south', 'east'),
                      (1704, 1792, -44), (4360, 5290, 8100, 8340), None,
                      'A south-facing tower covers the economy during a longer diagonal approach.'),
        (1904, 1168), EAST_WAVES,
    ),
)


def actors(last_tick=WINDOW_LAST):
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
        ('tick_fraction', (last_tick + 0.5) / HORIZON, -clock_slope),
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


def build_payloads(catalog_bytes, ledger_bytes, *, short_diagnostic=False, qualification=False,
                   exposed_maps=(), exposed_seeds=(), exposed_geometry=()):
    if short_diagnostic and qualification:
        raise ValueError('select either the short diagnostic or the qualification panel')
    if qualification:
        family, seed_base = QUALIFICATION_LAYOUTS, QUALIFICATION_SEED_BASE
    elif short_diagnostic:
        family, seed_base = SHORT_DIAGNOSTIC_LAYOUTS, SHORT_SEED_BASE
    else:
        family, seed_base = LAYOUTS, SEED_BASE
    last_tick = SHORT_WINDOW_LAST if short_diagnostic or qualification else WINDOW_LAST
    seeds_per_layout = 1 if qualification else 2
    maps, seeds, geometries = set(exposed_maps), set(exposed_seeds), set(exposed_geometry)
    for row in json.loads(ledger_bytes):
        maps.update(row['maps'])
        seeds.update(row['seeds'])
        geometries.update(row.get('geometries', []))
    catalog = 'transfer/inputs/catalog.json'
    units = json.loads(catalog_bytes)['unit_catalog']
    payloads = {catalog: catalog_bytes}
    actor_pins = {}
    if not qualification:
        for name, model in zip(('identity', 'preference'), actors(last_tick), strict=True):
            path = f'actors/{name}.json'
            payloads[path] = compact(model) + b'\n'
            actor_pins[name] = dict(path=path, sha256=sha256(payloads[path]))
    recipe = load_opening_recipe()
    cases, layouts = [], {}
    for index, layout in enumerate(family):
        scenario, world, evidence = author_defense(layout, recipe, units)
        name = layout.opening.name
        layouts[name] = evidence
        world_bytes = compact(world) + b'\n'
        map_hash, geography = sha256(world_bytes), map_geometry_sha256(world)
        local_seeds = [seed_base + seeds_per_layout * index + offset for offset in range(1, seeds_per_layout + 1)]
        if map_hash in maps or geography in geometries or seeds.intersection(local_seeds):
            raise ValueError(f'Quartermaster leverage layout {name} was already exposed')
        maps.add(map_hash)
        geometries.add(geography)
        seeds.update(local_seeds)
        for offset, seed in enumerate(local_seeds, 1):
            case = name if qualification else f'{name}-{offset}'
            folder = f'transfer/{case}'
            scenario_path, map_path = f'{folder}/scenario.json', f'{folder}/map.json'
            payloads[scenario_path] = compact(dict(scenario, name=f'Quartermaster leverage {case}', seed=seed)) + b'\n'
            payloads[map_path] = world_bytes
            cases.append(dict(case_id=case, layout=name, seed=seed, scenario=scenario_path,
                              scenario_sha256=sha256(payloads[scenario_path]), map=map_path,
                              map_sha256=map_hash, map_geometry_sha256=geography, catalog=catalog,
                              catalog_sha256=sha256(catalog_bytes)))
    manifest = dict(schema=QUALIFICATION_SCHEMA if qualification else SCHEMA,
                    diagnostic_only=not qualification,
                    max_native_calls=(4 if qualification else 2) * len(cases), cases=cases,
                    layouts=layouts, exposure_ledger_sha256=sha256(ledger_bytes),
                    opening_recipe_sha256=sha256(RECIPE.read_bytes()),
                    authored_turret_precedent_sha256=sha256(PRECEDENT.read_bytes()),
                    preference=dict(action='defer', teacher='llt', first_tick=WINDOW_FIRST,
                                    last_tick=last_tick, minimum_existing_llt=1,
                                    maximum_contacts_near_assets=2))
    if not qualification:
        manifest['actors'] = actor_pins
    if short_diagnostic or qualification:
        manifest['timing_basis'] = ('Both exposed East-Shelf seeds produced low-pressure LLT offers at '
                                    '4680–5130. The regressing seed offered LLT again at 6120–6660.')
    payloads['manifest.json'] = compact(manifest) + b'\n'
    return payloads


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--runs-root', required=True, type=Path)
    parser.add_argument('--exposure-ledger', required=True, type=Path)
    parser.add_argument('--out', required=True, type=Path)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument('--short-diagnostic', action='store_true', help='Seal the early-wave counterfactual panel')
    mode.add_argument('--qualification', action='store_true', help='Seal a distinct four-map native qualification panel')
    args = parser.parse_args()
    if args.out.exists():
        raise FileExistsError(f'refusing to replace existing panel directory {args.out}')
    runs = args.runs_root.resolve(strict=True)
    if not runs.is_dir():
        raise ValueError('Runs root must be a directory')
    payloads = build_payloads(CATALOG.read_bytes(), args.exposure_ledger.read_bytes(),
                              short_diagnostic=args.short_diagnostic, qualification=args.qualification,
                              **retained_exposures(runs))
    args.out.mkdir()
    for name, data in payloads.items():
        path = args.out / name
        path.parent.mkdir(parents=True, exist_ok=True)
        with path.open('xb') as stream:
            stream.write(data)
    print(f'Sealed four case-seeds in {args.out / "manifest.json"}')


if __name__ == '__main__':
    main()
