"""Preview the first eight v3 scout cases and seven arms without native games.

The output is a preview, not a reservation or authorization to run a scout.
"""
import hashlib
import json
import os
from pathlib import Path
import subprocess

from tools import ach_hierarchical_grounding as grounding
from tools import strategy_v3_fit_primitives as v3
from tools import strategy_v3_preregistration as prereg
from tools import strategy_v3_scout_cases as recipe
from tools.prepare_operations_leverage_panel import validate_sites
from tools.prepare_squad_grounding_panel import compact, map_geometry_sha256


def sha(path):
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


def write(path, data):
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open('xb') as stream:
        stream.write(compact(data) + b'\n')


def main():
    root = Path('E:/ach/runs/hierarchical-strategy-v3-20261206')
    inputs = Path('E:/ach/runs/hierarchical-multiregime-corrected-panels-b-20261201/inputs')
    preflight_path = root / 'scout-layout-preflight-v1.json'
    preflight = json.loads(preflight_path.read_text())
    if (preflight['capture_authorized'] is not False or preflight['prior_inventory_complete'] is not False
            or preflight['recipe_sha256'] != sha(recipe.__file__)
            or preflight['normalizer_sha256'] != sha(prereg.__file__)
            or preflight['registry_sha256'] != sha('models/hierarchical/active.grounding-panels.json')
            or preflight['structural_inventory_sha256'] != sha(root / 'prior-structural-geometry-v1.json')):
        raise ValueError('layout preview evidence changed')
    for path, digest in preflight['source_pins'].items():
        if sha(path) != digest:
            raise ValueError('scout recipe source changed')
    build = json.loads((root / 'capture-build/build-receipt.json').read_text())
    binary = Path(build['binary']).resolve(strict=True)
    if sha(binary) != build['binary_sha256'] or build['sealed_calls'] != 0:
        raise ValueError('capture build changed')
    old = json.loads((inputs / 'development.json').read_text())
    sources = {row['case_id']: row for row in old['cases']}
    source_names = {'greedy_eco': 'greedy_eco', 'fortified_front': 'delayed_heavy',
                    'early_rush': 'early_rush', 'energy_crunch': 'energy_crunch'}
    registered = {row['case_id']: row for row in preflight['cases'] if row['iteration'] == 1}
    out = root / 'v3-scout-1-preview'; out.mkdir(exist_ok=False)
    temp = out / 'tmp'; temp.mkdir()
    env = dict(os.environ, ACH_DATA_ROOT='E:/ach', TEMP=str(temp), TMP=str(temp),
               TMPDIR=str(temp), TEMPDIR=str(temp))
    identity = v3.export(v3.initialize(0, 0))
    actors = {'baseline': (None, None), 'identity': (identity, None),
              **{name: (model, None) for name, model in v3.fixed_preferences(identity).items()}}
    rows, previews = [], {}
    for regime in prereg.REGIMES:
        for variant, family in enumerate(prereg.FAMILIES):
            name = f'scout1-{regime}-{variant + 1:02}'
            source = sources[f'development-{source_names[regime]}-{variant + 1:02}']
            assets = {kind: json.loads((inputs / source[kind]).read_text())
                      for kind in ('scenario', 'map', 'catalog')}
            seed = recipe.scout_seed(1, regime, family)
            scenario, world = recipe.craft_case(assets['scenario'], assets['map'], regime, family, seed)
            row = registered[name]
            if (row['seed'] != seed or row['map_geometry_sha256'] != map_geometry_sha256(world)
                    or row['structural_geometry_sha256'] != prereg.geometry_identity(world)):
                raise ValueError('preview differs from the registered layout recipe')
            validate_sites(scenario, world, assets['catalog']['unit_catalog'])
            world['map_name'] = name; world['content_hash'] = 'authored-sha256:' + row['map_geometry_sha256']
            scenario['name'] = name
            folder = out / 'inputs' / name
            scenario['map_path'] = str((folder / 'map.json').resolve())
            scenario['catalog_path'] = str((folder / 'catalog.json').resolve())
            for kind, data in (('scenario', scenario), ('map', world), ('catalog', assets['catalog'])):
                write(folder / (kind + '.json'), data)
            manifest_row = dict(row, split='scout', identity_sha256=source['identity_sha256'])
            manifest_row.pop('iteration')
            for kind in ('scenario', 'map', 'catalog'):
                manifest_row[kind] = f'{name}/{kind}.json'
                manifest_row[kind + '_sha256'] = sha(folder / (kind + '.json'))
            rows.append(manifest_row)
            for arm, models in actors.items():
                arm_path = out / 'previews' / name / (arm + '.json')
                write(arm_path, grounding.strategy_arm(scenario, arm, models))
                result = subprocess.run([str(binary), '--preview', str(arm_path)], env=env,
                                        capture_output=True, timeout=60)
                if result.returncode:
                    raise ValueError(f'preview failed for {name} / {arm}: '
                                     + result.stderr.decode(errors='replace')[:1000])
                previews[f'{name}/{arm}'] = {'scenario_sha256': sha(arm_path),
                                             'preview_sha256': hashlib.sha256(result.stdout).hexdigest()}
    manifest_path = out / 'inputs/scout.json'
    write(manifest_path, {'schema': 'ach-multiwave-corpus-v1', 'opening_schema': 2,
                          'max_ticks': 18000, 'diagnostic_only': True, 'cases': rows})
    if len(rows) != 8 or len(previews) != 56 or sha(binary) != build['binary_sha256']:
        raise ValueError('preview matrix is incomplete or the binary changed')
    write(out / 'preview-receipt.json', {'cases': len(rows), 'arms': list(actors), 'previews': previews,
          'manifest_sha256': sha(manifest_path), 'binary_sha256': build['binary_sha256'],
          'layout_preflight_sha256': sha(preflight_path), 'native_games': 0, 'sealed_calls': 0,
          'inventory_complete': False, 'capture_authorized': False})
    print('Previewed eight cases and seven arms; zero native games launched.', flush=True)


if __name__ == '__main__':
    main()
