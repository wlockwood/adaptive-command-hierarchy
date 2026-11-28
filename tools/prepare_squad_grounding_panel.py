"""Author a sealed four-mission MiniBAR panel without simulating any arm."""

import argparse
from dataclasses import dataclass
import hashlib
import json
import math
from pathlib import Path

if __package__:
    from . import movement_terrain
else:
    import movement_terrain


ROOT = Path(__file__).resolve().parents[1]
CATALOG = ROOT / 'examples/bar-formation-curriculum/inputs/catalog.json'
SCHEMA = 'ach-squad-grounding-panel-v1'
SEED_BASE = 20261127141000
SELECTION_INTERVAL = 15
ITERATIONS = range(1, 6)
GROUND_CLASSES = ('BOT', 'bot2', 'bot3', 'tank2')


@dataclass(frozen=True)
class Layout:
    mission: str
    size: tuple[int, int]
    # Offsets from the contact area's center, in spawn order.
    own: tuple[tuple[int, int], ...]
    enemy: tuple[tuple[int, int], ...]
    asset: tuple[int, int] | None
    relief: tuple[int, int, int]
    deadline: int


LAYOUTS = (
    Layout('raid', (2304, 1664), ((-95, -135), (-123, 10), (-208, -76), (-224, 125)),
           ((60, -98), (128, 16), (108, 137), (210, -130)), (216, 75), (132, -96, 52), 1770),
    Layout('defend', (2176, 1920), ((-45, -138), (92, -63), (-106, 95), (11, 117)),
           ((226, -103), (169, 35), (263, 123), (330, -31)), (0, 0), (175, 120, 48), 1470),
    Layout('hold', (2048, 1536), ((-115, -18), (21, 4), (-126, 115), (118, 121)),
           ((-128, -174), (17, -163), (144, -135), (80, -259)), None, (-100, -132, 44), 1350),
    Layout('delay', (2560, 1792), ((42, 8), (112, 120), (165, -92), (217, 37)),
           ((-85, -120), (-121, 24), (-43, 138), (-205, 102)), None, (-96, 104, 60), 1590),
)
ROSTERS = (('armpw', 'armwar', 'armflash', 'armrock'),
           ('armwar', 'armpw', 'armrock', 'armflash'))


def compact(value):
    return json.dumps(value, sort_keys=True, separators=(',', ':'), allow_nan=False).encode()


def sha256(data):
    return hashlib.sha256(data).hexdigest()


def map_geometry_sha256(world):
    return sha256(compact({key: value for key, value in world.items()
                           if key not in {'map_name', 'content_hash'}}))


def terrain(layout, iteration, size):
    step = 64
    width, depth = size
    cols, rows = width // step + 1, depth // step + 1
    x, z, height = layout.relief
    ridge_x = width / 2 + x + 52 * (iteration - 1)
    ridge_z = depth / 2 + z - 36 * (iteration - 1)
    height += 8 * (iteration - 1)

    def elevation(col, row):
        # A gradual, asymmetric rise spans the fighting area and a flank.
        u = (col * step - ridge_x) / 280
        v = (row * step - ridge_z) / 365
        return round(36 + height * math.exp(-(u * u + v * v)), 3)

    heights = {'cols': cols, 'rows': rows, 'origin_x': 0, 'origin_z': 0,
               'step_x': step, 'step_z': step,
               'values': [elevation(col, row) for row in range(rows) for col in range(cols)]}
    passability = movement_terrain.passability_from_height(heights, GROUND_CLASSES)
    if any(not all(layer['passable']) for layer in passability):
        raise ValueError(f'authored {layout.mission} terrain blocks a declared movement class')
    world = {'source_version': 1, 'map_name': f'Squad qualification {iteration} {layout.mission}',
             'width': width, 'depth': depth, 'water_level': 0, 'heights': heights,
             'passability': passability, 'metal_nodes': [], 'continuous_metal': None,
             'geothermal_nodes': [], 'static_blockers': [], 'wind_min': 0, 'wind_max': 0,
             'tidal': 0}
    world['content_hash'] = f'authored-sha256:{map_geometry_sha256(world)}'
    return world


def encounter(layout, iteration, seed, size, units):
    mission = layout.mission
    width, depth = size
    center = (width / 2 - 32 * (iteration - 1), depth / 2 + 24 * (iteration - 1))

    def point(offset):
        x, z = offset
        if iteration == 4:
            x, z = -z, x
        elif iteration == 5:
            x, z = -x, -z
        return {'x': center[0] + x, 'z': center[1] + z}

    def separate(spawns):
        for index, spawn in enumerate(spawns):
            unit = units[spawn['definition']]
            radius = unit['simulation']['radius']
            position = spawn['position']
            if not (radius + 32 <= position['x'] <= width - radius - 32
                    and radius + 32 <= position['z'] <= depth - radius - 32):
                raise ValueError(f'authored {mission} spawn outside map inset')
            movement = unit.get('movement_class')
            if movement and movement not in GROUND_CLASSES:
                raise ValueError(f'authored {mission} has undeclared movement class {movement}')
            for other in spawns[index + 1:]:
                clearance = math.dist(tuple(position.values()), tuple(other['position'].values()))
                if clearance < radius + units[other['definition']]['simulation']['radius'] + 24:
                    raise ValueError(f'authored {mission} spawns overlap their clearance')

    spawns = []
    for side, offsets in enumerate((layout.own, layout.enemy)):
        # Cycle through the three offsets that keep the unrotated spawns clear.
        shift = side * ((iteration - 1) % 3)
        for definition, (x, z) in zip(ROSTERS[side], offsets, strict=True):
            spawns.append(dict(definition=definition, side=side,
                               position=point((x + 18 * shift, z - 14 * shift))))
    asset_name = None
    if layout.asset is not None:
        asset_name = 'mission-lab'
        spawns.append(dict(definition='armlab', side=int(mission == 'raid'),
                           position=point(layout.asset), name=asset_name))
    separate(spawns)
    # The native external-terrain adapter requires the movement region to
    # cover its entire map. Occupation still requires no live enemy combat
    # units in the region and a surviving friendly combat unit.
    radius = math.ceil(max(math.dist(center, (x, z)) for x in (0, width) for z in (0, depth))) + 1
    bots = []
    for side, kind in enumerate((mission, 'defend' if mission == 'raid' else 'raid')):
        # In an occupation engagement the side-1 rally is the contested post.
        rally = layout.asset if asset_name and kind == 'defend' else (0, 0)
        bot = dict(mission=kind, rally=point(rally), region=dict(center=point((0, 0)), radius=radius),
                   deadline=layout.deadline, expires=layout.deadline + 30, product='armpw',
                   initial_squad_size=2, combat_execution='coordinated', request_reinforcement=False,
                   cadences=dict(execution=15, squad=SELECTION_INTERVAL),
                   destruction_evidence='witnessed', station_recovery='supported',
                   surround_transit='separated')
        if kind == 'delay':
            bot['doctrine'] = 'sacrifice'
        if side == 0 and kind == 'raid':
            bot['raid_plan_mask'] = 'assault_only'
        bots.append(bot)
    return dict(schema_version=1, name=f'squad-qualification-{iteration}-{mission}', seed=seed,
                map_size=dict(x=width, z=depth), max_ticks=layout.deadline + 30,
                map_path='map.json', catalog_path='../inputs/catalog.json', spawns=spawns,
                mission_targets=[asset_name, asset_name], bots=bots,
                starting_resources=dict(metal=0, energy=100000),
                base_storage=dict(metal=1000, energy=100000),
                sensors=[dict(sight=0, radar=0, error=8) for _ in range(2)])


def build_payloads(catalog_bytes, actor_path, actor_bytes, ledger_bytes, iteration,
                   *, exposed_maps=(), exposed_seeds=(), exposed_geometry=()):
    if type(iteration) is not int or iteration not in ITERATIONS:
        raise ValueError('Squad grounding iteration must be between 1 and 5')
    if json.loads(actor_bytes).get('feature_schema') != 'ach-platoon-features-v4':
        raise ValueError('Squad grounding requires a frozen Platoon V4 actor')
    units = json.loads(catalog_bytes)['unit_catalog']
    maps, seeds, geometries = set(exposed_maps), set(exposed_seeds), set(exposed_geometry)
    for row in json.loads(ledger_bytes):
        maps.update(row['maps'])
        seeds.update(row['seeds'])
        geometries.update(row.get('geometries', []))
    catalog_path = 'inputs/catalog.json'
    catalog_sha256 = sha256(catalog_bytes)
    payloads = {catalog_path: catalog_bytes}
    cases = []
    for index, layout in enumerate(LAYOUTS):
        case_seeds = [SEED_BASE + 100 * (iteration - 1) + 2 * index + offset for offset in (1, 2)]
        width, depth = layout.size
        size = (width + 64 * (iteration - 1), depth + 128 * (iteration - 1))
        world = terrain(layout, iteration, size)
        world_bytes = compact(world) + b'\n'
        map_sha256 = sha256(world_bytes)
        geometry_sha = map_geometry_sha256(world)
        if map_sha256 in maps or geometry_sha in geometries or seeds.intersection(case_seeds):
            raise ValueError(f'Squad qualification {iteration} {layout.mission} was already exposed')
        maps.add(map_sha256)
        geometries.add(geometry_sha)
        seeds.update(case_seeds)
        scenario = encounter(layout, iteration, case_seeds[0], size, units)
        scenario_bytes = compact(scenario) + b'\n'
        scenario_path = f'{layout.mission}/scenario.json'
        map_path = f'{layout.mission}/map.json'
        payloads[scenario_path] = scenario_bytes
        payloads[map_path] = world_bytes
        cases.append(dict(mission=layout.mission, seeds=case_seeds, scenario=scenario_path,
                          scenario_sha256=sha256(scenario_bytes), map=map_path, map_sha256=map_sha256,
                          map_geometry_sha256=geometry_sha, catalog=catalog_path,
                          catalog_sha256=catalog_sha256))
    manifest = dict(schema=SCHEMA, squad_selection_interval=SELECTION_INTERVAL,
                    platoon_actor=actor_path, platoon_actor_sha256=sha256(actor_bytes),
                    exposure_ledger_sha256=sha256(ledger_bytes), cases=cases)
    payloads['manifest.json'] = compact(manifest) + b'\n'
    return payloads


def retained_exposures(runs):
    """Check previously exercised native cases and retained report identity pins."""
    maps, seeds, geometries, read_paths = set(), set(), set(), set()

    def collect(value):
        if isinstance(value, list):
            for entry in value:
                collect(entry)
        elif isinstance(value, dict):
            for key, entry in value.items():
                if key in ('seed', 'source_seed') and type(entry) is int:
                    seeds.add(entry)
                if key == 'seeds' and isinstance(entry, list):
                    seeds.update(seed for seed in entry if type(seed) is int)
                if key in ('map_sha256', 'source_map_sha256') and isinstance(entry, str):
                    maps.add(entry)
                if key == 'map_geometry_sha256' and isinstance(entry, str):
                    geometries.add(entry)
                collect(entry)

    ignored = {'source', 'build', 'capsule', 'build-source', 'clips'}
    for run in runs.glob('hierarchical-*'):
        if not run.is_dir():
            continue
        for file in run.rglob('scenario.json'):
            if ignored.intersection(file.relative_to(run).parts):
                continue
            data = json.loads(file.read_bytes())
            collect(data)
            if not isinstance(data.get('map_path'), str):
                continue
            path = (file.parent / data['map_path']).resolve()
            if path in read_paths or not path.is_file():
                continue
            read_paths.add(path)
            raw = path.read_bytes()
            maps.add(sha256(raw))
            world = json.loads(raw)
            if 'heights' in world:
                geometries.add(map_geometry_sha256(world))
        for relative in ('manifest.json', 'grounding.json', 'results.json', 'fit/training.json'):
            file = run / relative
            if file.is_file():
                collect(json.loads(file.read_bytes()))
    return dict(exposed_maps=maps, exposed_seeds=seeds, exposed_geometry=geometries)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--catalog', type=Path, default=CATALOG)
    parser.add_argument('--platoon', type=Path, required=True)
    parser.add_argument('--exposure-ledger', type=Path, required=True)
    parser.add_argument('--runs-root', type=Path, required=True)
    parser.add_argument('--out', type=Path, required=True)
    parser.add_argument('--iteration', type=int, choices=ITERATIONS, default=1)
    args = parser.parse_args()
    actor = args.platoon.resolve(strict=True)
    runs = args.runs_root.resolve(strict=True)
    if not runs.is_dir():
        raise ValueError('Runs root must be a directory')
    if args.out.exists():
        raise FileExistsError(f'refusing to replace existing panel directory {args.out}')
    exposures = retained_exposures(runs)
    payloads = build_payloads(args.catalog.read_bytes(), actor.as_posix(), actor.read_bytes(),
                              args.exposure_ledger.read_bytes(), args.iteration, **exposures)
    args.out.mkdir()
    # The manifest is written last. An interrupted authoring run cannot leave a valid lock.
    for name, data in payloads.items():
        file = args.out / name
        file.parent.mkdir(exist_ok=True)
        with file.open('xb') as stream:
            stream.write(data)
    print(f'Sealed 8 fresh cases in {args.out / "manifest.json"}')


if __name__ == '__main__':
    main()
