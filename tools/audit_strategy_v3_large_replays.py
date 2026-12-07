"""Audit oversized replay map headers; unresolved records remain blocking."""
import argparse
import hashlib
import json
import math
from pathlib import Path
import re
import sqlite3

from tools import strategy_v3_preregistration as prereg
from tools import strategy_v3_scout_cases as recipe


def sha(path):
    digest = hashlib.sha256()
    with Path(path).open('rb') as stream:
        for block in iter(lambda: stream.read(1024 * 1024), b''):
            digest.update(block)
    return digest.hexdigest()


def location_signature(world):
    """Different dimensions or metal-site positions prove layouts differ."""
    nodes = world['metal_nodes']
    if not isinstance(nodes, list):
        raise ValueError('map resource sites are not a list')
    values = [world['width'], world['depth'], *(value for node in nodes for value in (node['x'], node['z']))]
    if any(type(value) not in (int, float) or not math.isfinite(value) for value in values):
        raise ValueError('map location contains an invalid coordinate')
    return (world['width'], world['depth'], tuple(sorted((node['x'], node['z']) for node in nodes)))


def targets(out):
    preflight = json.loads((out / 'scout-layout-preflight-v1.json').read_text())
    for name, digest in preflight['source_pins'].items():
        if sha(name) != digest:
            raise ValueError('scout recipe source changed')
    if preflight['recipe_sha256'] != sha(recipe.__file__) or preflight['normalizer_sha256'] != sha(prereg.__file__):
        raise ValueError('scout recipe or normalizer changed')
    old = Path('E:/ach/runs/hierarchical-multiregime-corrected-panels-b-20261201/inputs')
    sources = {row['case_id']: row for row in json.loads((old / 'development.json').read_text())['cases']}
    source_names = {'greedy_eco': 'greedy_eco', 'fortified_front': 'delayed_heavy',
                    'early_rush': 'early_rush', 'energy_crunch': 'energy_crunch'}
    result = set()
    for row in preflight['cases']:
        regime, family, iteration = row['regime'], row['family'], row['iteration']
        variant = prereg.FAMILIES.index(family) + 1
        source = sources[f'development-{source_names[regime]}-{variant:02}']
        scenario = json.loads((old / source['scenario']).read_text())
        world = json.loads((old / source['map']).read_text())
        seed = recipe.scout_seed(iteration, regime, family)
        _, world = recipe.craft_case(scenario, world, regime, family, seed, iteration=iteration)
        if seed != row['seed'] or prereg.geometry_identity(world) != row['structural_geometry_sha256']:
            raise ValueError('scout layout differs from preflight')
        result.add(location_signature(world))
    if len(result) != 16:
        raise ValueError('scout location signatures are not distinct')
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--database', required=True, type=Path)
    parser.add_argument('--output', required=True, type=Path)
    args = parser.parse_args()
    root = Path('E:/ach/runs/hierarchical-strategy-v3-20261206').resolve()
    database = args.database.resolve(strict=True); output = args.output.resolve()
    if root not in database.parents or root not in output.parents or output.exists():
        raise ValueError('expected a prior discovery database and a fresh run-directory output')
    wanted = targets(root); db = sqlite3.connect(f'file:{database}?mode=ro', uri=True)
    rows = db.execute('SELECT path, candidate, error FROM files WHERE error IS NOT NULL').fetchall()
    distinct, unresolved, conflicts = {}, {}, {}
    for index, (name, candidate_text, error) in enumerate(rows, 1):
        candidate = json.loads(candidate_text) if candidate_text else {}
        if candidate.get('seed_hits'):
            conflicts[name] = candidate['seed_hits']
        try:
            path = Path(name)
            if error != 'oversize JSON requires semantic audit' or path.name.lower() != 'replay.json':
                raise ValueError('not a recognized oversized replay')
            if sha(path) != candidate['sha256']:
                raise ValueError('replay changed since discovery')
            with path.open('r', encoding='utf-8-sig') as stream:
                head = stream.read(8 * 1024 * 1024)
            match = re.match(r'\s*\{\s*"battlefield"\s*:\s*', head)
            if match is None:
                raise ValueError('replay battlefield is not the first bounded header')
            battlefield, _ = json.JSONDecoder().raw_decode(head, match.end())
            if battlefield.get('schema_version') != 1 or location_signature(battlefield) in wanted:
                raise ValueError('replay layout needs full comparison')
            distinct[name] = candidate['sha256']
        except Exception as exc:
            unresolved[name] = str(exc)
        if index % 50 == 0:
            print('Audited', index, 'oversized records;', len(unresolved), 'unresolved', flush=True)
    db.close()
    result = {'records': len(rows), 'distinct_replay_pins': distinct, 'unresolved': unresolved,
              'seed_conflicts': conflicts, 'database': str(database), 'inventory_complete': False}
    with output.open('x', encoding='utf-8') as stream:
        json.dump(result, stream, indent=2)
    print('Audited', len(rows), 'oversized records;', len(unresolved), 'unresolved;', len(conflicts), 'seed conflicts', flush=True)


if __name__ == '__main__':
    main()
