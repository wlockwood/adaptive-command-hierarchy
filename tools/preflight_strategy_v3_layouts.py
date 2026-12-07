"""Compare both v3 scout recipes with pinned prior layouts without native calls.

This preflight is not a completeness proof and cannot authorize any capture.
"""
import hashlib
import json
from pathlib import Path

from tools import strategy_v3_preregistration as prereg
from tools import strategy_v3_scout_cases as recipe
from tools.prepare_operations_leverage_panel import validate_sites
from tools.prepare_squad_grounding_panel import map_geometry_sha256


def main():
    out = Path('E:/ach/runs/hierarchical-strategy-v3-20261206')
    inputs = Path('E:/ach/runs/hierarchical-multiregime-corrected-panels-b-20261201/inputs')
    manifest = inputs / 'development.json'
    raw = manifest.read_bytes()
    sources = {row['case_id']: row for row in json.loads(raw)['cases']}
    registry_path = Path('models/hierarchical/active.grounding-panels.json')
    registry_raw = registry_path.read_bytes(); registry = json.loads(registry_raw)
    prior = json.loads((out / 'prior-metadata-pins-v3.json').read_text())
    structural_path = out / 'prior-structural-geometry-v1.json'
    structural_raw = structural_path.read_bytes(); inventory = json.loads(structural_raw)
    normalizer_hash = hashlib.sha256(Path(prereg.__file__).read_bytes()).hexdigest()
    if inventory['normalizer_sha256'] != normalizer_hash:
        raise ValueError('historical layouts use a different normalizer')
    structural, seeds, legacy = set(inventory['geometries']), set(prior['seeds']), set(prior['geometries'])
    source_names = {'greedy_eco': 'greedy_eco', 'fortified_front': 'delayed_heavy',
                    'early_rush': 'early_rush', 'energy_crunch': 'energy_crunch'}
    rows = []; pins = {str(manifest): hashlib.sha256(raw).hexdigest()}
    for iteration in (1, 2):
        batch = []
        for regime in prereg.REGIMES:
            for variant, family in enumerate(prereg.FAMILIES):
                ref = sources[f'development-{source_names[regime]}-{variant + 1:02}']
                assets = {}
                for kind in ('scenario', 'map', 'catalog'):
                    path = inputs / ref[kind]; content = path.read_bytes()
                    digest = hashlib.sha256(content).hexdigest()
                    if digest != ref[kind + '_sha256']:
                        raise ValueError('source recipe asset changed')
                    pins[str(path)] = digest; assets[kind] = json.loads(content)
                seed = recipe.scout_seed(iteration, regime, family)
                scenario, world = recipe.craft_case(assets['scenario'], assets['map'], regime, family,
                                                     seed, iteration=iteration)
                validate_sites(scenario, world, assets['catalog']['unit_catalog'])
                batch.append({'case_id': f'scout{iteration}-{regime}-{variant + 1:02}',
                              'iteration': iteration, 'regime': regime, 'family': family, 'seed': seed,
                              'map_geometry_sha256': map_geometry_sha256(world),
                              'structural_geometry_sha256': prereg.geometry_identity(world)})
        prereg.check_scout(batch, registry, seeds, legacy, structural)
        for row in batch:
            seeds.add(row['seed']); legacy.add(row['map_geometry_sha256'])
            structural.add(row['structural_geometry_sha256'])
        rows.extend(batch)
    if registry_path.read_bytes() != registry_raw:
        raise ValueError('registry changed during preflight')
    receipt = {'cases': rows, 'registry_sha256': hashlib.sha256(registry_raw).hexdigest(),
               'recipe_sha256': hashlib.sha256(Path(recipe.__file__).read_bytes()).hexdigest(),
               'normalizer_sha256': normalizer_hash, 'source_pins': pins,
               'structural_inventory_sha256': hashlib.sha256(structural_raw).hexdigest(),
               'prior_inventory_complete': False, 'capture_authorized': False}
    path = out / 'scout-layout-preflight-v1.json'
    with path.open('x', encoding='utf-8') as stream:
        json.dump(receipt, stream, indent=2)
    print('Both recipes passed the partial inventory comparison; capture remains disabled.')


if __name__ == '__main__':
    main()
