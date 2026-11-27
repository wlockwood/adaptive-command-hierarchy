"""Seal two independent Operations layouts, four seeds, and eight matched native calls."""
from __future__ import annotations

import argparse
from dataclasses import dataclass
import importlib.util
import json
import math
from pathlib import Path

if __package__:
    from .movement_terrain import load_profiles, passability_from_height
    from .prepare_squad_grounding_panel import compact, map_geometry_sha256, retained_exposures, sha256
else:
    from movement_terrain import load_profiles, passability_from_height
    from prepare_squad_grounding_panel import compact, map_geometry_sha256, retained_exposures, sha256


ROOT = Path(__file__).absolute().parents[1]
RECIPE = ROOT / 'examples/bar-operations-delivery/build_fixtures.py'
CATALOG = ROOT / 'examples/bar-operations-delivery/transfer/inputs/catalog.json'
SCHEMA = 'ach-operations-leverage-panel-v1'
HORIZON = 9000
WINDOW_FIRST = 3330
WINDOW_LAST = 4259
SEED_BASE = 20261127070100
MARGIN = 16.0
ACTIONS = ('defer', 'defend_urgent', 'defend_secondary', 'raid_primary', 'recon')
ACTION_SLOT_FIELDS = ('present', 'actionable', 'producible_shortfall', 'net_score_tanh',
                      'required_force_scale', 'effective_eta_scale', 'time_slack_fraction',
                      'threat_or_urgency')
INPUTS = ('tick_fraction', 'available_force_scale', 'defense_priority_scale', 'raid_priority_scale',
          'active_defend_missions_scale', 'active_raid_present', 'pending_supply_requests_scale',
          'recent_delivery_arrived', 'recent_report_at_risk', 'anonymous_or_stale_contacts_scale',
          'ground_combat_producible', *(f'baseline_{action}' for action in ACTIONS),
          *(f'{action}_{field}' for action in ACTIONS[1:] for field in ACTION_SLOT_FIELDS))


@dataclass(frozen=True)
class OpeningLayout:
    name: str
    starts: tuple[tuple[int, int], ...]
    factories: tuple[tuple[int, int], ...]
    facings: tuple[str, str]
    relief: tuple[int, int, int]
    enemy_queue: tuple[int, int, int, int]
    scout_release: int | None
    hypothesis: str


LAYOUTS = (
    OpeningLayout('forked-extractors', ((752, 2928), (2816, 1328)),
                  ((1056, 2816), (2496, 1440)), ('east', 'west'),
                  (1760, 2192, 46), (3450, 3870, 4390, 3700), None,
                  'The scout discloses a live Raid before scarce early production. Two own '
                  'extractors and the industrial approach create competing defense demands.'),
    OpeningLayout('oblique-factories', ((1728, 720), (2832, 2816)),
                  ((1664, 1056), (2688, 2512)), ('south', 'north'),
                  (2240, 1904, -39), (3660, 4200, 4670, 3870), 2950,
                  'A delayed own scout reaches the opposing approach around bootstrap. A '
                  'newly disclosed Raid can compete with defense for the first funded factory work.'),
)


def actors():
    contract = dict(schema_version=1, feature_schema='ach-operations-policy-v1',
                    input_names=list(INPUTS), action_names=list(ACTIONS))
    row = len(INPUTS) + 1
    baseline_columns = [1 + INPUTS.index(f'baseline_{action}') for action in ACTIONS]
    identity = [0.0] * (row * len(ACTIONS))
    for action, column in enumerate(baseline_columns):
        identity[action * row + column] = MARGIN

    # Five tanh neurons preserve teacher logits on the native one-hot inputs.
    # The final two neurons cancel outside the window and both agree inside.
    hidden = len(ACTIONS) + 2
    output_row = hidden + 1
    output_start = row * hidden
    preference = [0.0] * (output_start + output_row * len(ACTIONS))
    for action, column in enumerate(baseline_columns):
        preference[action * row] = -8.0
        preference[action * row + column] = 16.0
        preference[output_start + action * output_row] = MARGIN / 2
        preference[output_start + action * output_row + 1 + action] = MARGIN / 2
    slope = 32.0
    lower = len(ACTIONS) * row
    upper = lower + row
    preference[lower] = -(WINDOW_FIRST - 0.5) * slope
    preference[lower + 1] = HORIZON * slope
    preference[upper] = (WINDOW_LAST + 0.5) * slope
    preference[upper + 1] = -HORIZON * slope
    raid_row = output_start + ACTIONS.index('raid_primary') * output_row
    preference[raid_row + hidden - 1:raid_row + hidden + 1] = [12.0, 12.0]
    return dict(contract, hidden=0, parameters=identity), dict(contract, hidden=hidden, parameters=preference)


def load_opening_recipe():
    spec = importlib.util.spec_from_file_location('operations_leverage_opening_recipe', RECIPE)
    recipe = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(recipe)
    return recipe


def author_layout(layout, recipe, units):
    scenario, world, design = recipe.inputs(
        layout.name, 0, layout.starts, layout.factories, layout.facings, 60,
        [0, 1, 2], layout.enemy_queue[0], 'ExpandEconomy', None,
    )
    if scenario['max_ticks'] != HORIZON:
        raise ValueError('authored opening duration differs from the actor clock')
    produced = [step for step in scenario['plans'][1] if step['kind'] == 'produce']
    for step, earliest in zip(produced, layout.enemy_queue, strict=True):
        step['not_before_tick'] = earliest
    if layout.scout_release is not None:
        scenario['plans'][0][design['scout_plan_index']]['not_before_tick'] = layout.scout_release

    # Movement geometry is authored from scratch. Keep the planned economy
    # pockets level so initial extraction and buildings use the checked-in recipe.
    heights = world['heights']
    cols, rows = heights['cols'], heights['rows']
    step_x, step_z = heights['step_x'], heights['step_z']
    center_x, center_z, relief = layout.relief
    protected_sites = [entry['position'] for entry in scenario['starts']]
    protected_sites.extend(step['position'] for plan in scenario['plans'] for step in plan if step['kind'] == 'build')

    def elevation(col, row):
        x, z = col * step_x, row * step_z
        if any((x - site['x'])**2 + (z - site['z'])**2 <= 380**2 for site in protected_sites):
            return 60.0
        distance = ((x - center_x) / 720)**2 + ((z - center_z) / 540)**2
        return round(60 + relief * math.exp(-distance), 4)

    heights['values'] = [elevation(col, row) for row in range(rows) for col in range(cols)]
    classes = sorted({'BOT', *(layer['movement_class'] for layer in world['passability'])})
    profiles = load_profiles()
    # BAR's COMMANDERBOT and BOT both use the DIFFICULT dry-ground slope.
    profiles['COMMANDERBOT'] = profiles['BOT']
    world['passability'] = passability_from_height(heights, classes, profiles)
    if not all(all(layer['passable']) for layer in world['passability']):
        raise ValueError(f'{layout.name} terrain blocks an opening movement class')
    world['map_name'] = f'Operations leverage {layout.name}'
    world['content_hash'] = 'authored-sha256:' + map_geometry_sha256(world)
    validate_sites(scenario, world, units)
    return scenario, world


def validate_sites(scenario, world, units):
    sites = []
    for entry in [*scenario['starts'], *(step for plan in scenario['plans'] for step in plan if step['kind'] == 'build')]:
        profile = units[entry['definition']]
        x, z = (entry['position'][key] for key in ('x', 'z'))
        radius = profile['simulation']['radius']
        if not (radius <= x <= world['width'] - radius and radius <= z <= world['depth'] - radius):
            raise ValueError(f'opening build or start outside map: {entry}')
        if any(math.hypot(x - xx, z - zz) < radius + other for xx, zz, other in sites):
            raise ValueError(f'overlapping authored opening placement: {entry}')
        sites.append((x, z, radius))


def build_payloads(catalog_bytes, ledger_bytes, *, exposed_maps=(), exposed_seeds=(), exposed_geometry=()):
    maps, seeds, geometries = set(exposed_maps), set(exposed_seeds), set(exposed_geometry)
    for row in json.loads(ledger_bytes):
        maps.update(row['maps'])
        seeds.update(row['seeds'])
        geometries.update(row.get('geometries', []))
    catalog = 'transfer/inputs/catalog.json'
    catalog_sha256 = sha256(catalog_bytes)
    units = json.loads(catalog_bytes)['unit_catalog']
    payloads = {catalog: catalog_bytes}
    actor_pins = {}
    for name, actor in zip(('identity', 'preference'), actors(), strict=True):
        path = f'actors/{name}.json'
        payloads[path] = compact(actor) + b'\n'
        actor_pins[name] = dict(path=path, sha256=sha256(payloads[path]))

    cases = []
    recipe = load_opening_recipe()
    for index, layout in enumerate(LAYOUTS):
        scenario, world = author_layout(layout, recipe, units)
        world_bytes = compact(world) + b'\n'
        map_hash, geography = sha256(world_bytes), map_geometry_sha256(world)
        pair_seeds = [SEED_BASE + 2 * index + offset for offset in (1, 2)]
        if map_hash in maps or geography in geometries or seeds.intersection(pair_seeds):
            raise ValueError(f'Operations leverage layout {layout.name} was already exposed')
        maps.add(map_hash)
        geometries.add(geography)
        seeds.update(pair_seeds)
        for offset, seed in enumerate(pair_seeds, 1):
            case = f'{layout.name}-{offset}'
            base = f'transfer/{case}'
            scenario_path, map_path = f'{base}/scenario.json', f'{base}/map.json'
            payloads[scenario_path] = compact(dict(scenario, name=f'Operations leverage {case}', seed=seed)) + b'\n'
            payloads[map_path] = world_bytes
            cases.append(dict(case_id=case, layout=layout.name, seed=seed, scenario=scenario_path,
                              scenario_sha256=sha256(payloads[scenario_path]), map=map_path,
                              map_sha256=map_hash, map_geometry_sha256=geography, catalog=catalog,
                              catalog_sha256=catalog_sha256))
    manifest = dict(
        schema=SCHEMA, diagnostic_only=True, max_native_calls=2 * len(cases), cases=cases,
        actors=actor_pins, preference=dict(action='raid_primary', first_tick=WINDOW_FIRST, last_tick=WINDOW_LAST,
                                          rationale='Seal a short window around audited first funded admissions at ticks 3502–3515.'),
        layouts={layout.name: layout.hypothesis for layout in LAYOUTS},
        exposure_ledger_sha256=sha256(ledger_bytes), opening_recipe_sha256=sha256(RECIPE.read_bytes()),
    )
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
    payloads = build_payloads(CATALOG.read_bytes(), args.exposure_ledger.read_bytes(),
                              **retained_exposures(runs))
    args.out.mkdir()
    # Publish the seal after all referenced files have been written.
    for relative, data in payloads.items():
        path = args.out / relative
        path.parent.mkdir(parents=True, exist_ok=True)
        with path.open('xb') as stream:
            stream.write(data)
    print(f'Sealed four diagnostic case-seeds in {args.out / "manifest.json"}')


if __name__ == '__main__':
    main()
