"""Author and run the first preregistered eight-case Strategy scout."""
from concurrent.futures import ThreadPoolExecutor, as_completed
import argparse
import json
import os
from pathlib import Path
import subprocess
import time

from tools import ach_hierarchical_grounding as grounding
from tools import ach_multiwave_census as census
from tools import ach_multiregime_all_pairs as matched
from tools import ach_multiregime_fit as fit
from tools import ach_multiregime_strategy as panel
from tools import analyze_strategy_v2_observations as probe
from tools import strategy_regime_scout as scout
from tools.ach_hierarchical_campaign import run_command
from tools.prepare_operations_leverage_panel import validate_sites
from tools.prepare_squad_grounding_panel import compact, map_geometry_sha256
from tools.run_unfiltered_strategy_training import verify_v2_build

ROOT = Path('E:/ach/runs/hierarchical-strategy-multiregime-20261204')
OLD = Path('E:/ach/runs/hierarchical-multiregime-corrected-panels-b-20261201/inputs')
BUILD = Path('E:/ach/runs/hierarchical-multiregime-unfiltered-training-20261204')
SOURCES = {'greedy_eco': 'greedy_eco', 'fortified_front': 'delayed_heavy',
           'early_rush': 'early_rush', 'energy_crunch': 'energy_crunch'}


def write_json(path, data):
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open('xb') as file:
        file.write(compact(data) + b'\n')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--prepare-only', action='store_true')
    parser.add_argument('--iteration', type=int, choices=(1, 2), default=1)
    parser.add_argument('--prepared', type=Path)
    args = parser.parse_args()
    out = ROOT / (f'scout-preflight-iteration-{args.iteration}' if args.prepare_only else f'scout-iteration-{args.iteration}')
    if args.prepare_only:
        suffix = 1
        while out.exists():
            suffix += 1
            out = ROOT / f'scout-preflight-iteration-{args.iteration}-{suffix}'
    elif args.prepared is None:
        raise ValueError('execution requires the exact preflight directory')
    if args.iteration == 2:
        previous = ROOT / 'scout-iteration-1/receipt.json'
        prior = census.read(previous)
        if prior['registered'] != 48 or prior['sealed_calls'] != 0 or prior['failed']:
            raise ValueError('second calibration requires a complete first-iteration receipt')
    out.mkdir(exist_ok=False)
    preview_temp = out / 'preview-tmp'
    preview_temp.mkdir()
    preview_env = dict(os.environ, ACH_DATA_ROOT='E:/ach', TMP=str(preview_temp), TEMP=str(preview_temp),
                       TMPDIR=str(preview_temp), TEMPDIR=str(preview_temp))
    binary = Path(census.read(BUILD / 'v2-build-b/build-receipt.json')['binary']).resolve(strict=True)
    verify_v2_build(BUILD, binary)
    binary_hash = census.sha256(binary)
    rows, pins = [], {binary: binary_hash}
    source_manifest = census.read(OLD / 'development.json')
    sources = {row['case_id']: row for row in source_manifest['cases']}
    registry_path = Path('models/hierarchical/active.grounding-panels.json')
    registry = census.read(registry_path)
    seen_seeds = {seed for record in registry for seed in record.get('seeds', [])}
    seen_geometries = {geometry for record in registry for geometry in record.get('geometries', [])}
    exposed = [OLD / 'development.json', BUILD / 'inputs/training.json']
    if args.iteration == 2:
        exposed.append(ROOT / 'scout-iteration-1/inputs/scout.json')
    for path in exposed:
        for row in census.read(path)['cases']:
            seen_seeds.add(row['seed'])
            seen_geometries.add(row['map_geometry_sha256'])
        pins[path] = census.sha256(path)
    pins[registry_path] = census.sha256(registry_path)
    for index, regime in enumerate(scout.REGIMES):
        for variant, family in enumerate(('open', 'contested-resource')):
            source = sources[f"development-{SOURCES[regime]}-{variant + 1:02}"]
            assets = {kind: OLD / source[kind] for kind in ('scenario', 'map', 'catalog')}
            for kind, path in assets.items():
                if census.sha256(path) != source[kind + '_sha256']:
                    raise ValueError('source input mismatch')
                pins[path] = census.sha256(path)
            name = f'scout{args.iteration}-{regime}-{variant + 1:02}'
            seed = 20301204000000 + (args.iteration - 1) * 10000 + index * 100 + variant
            scenario, world = scout.craft_case(census.read(assets['scenario']), census.read(assets['map']),
                                                regime, family, seed, iteration=args.iteration)
            scenario['name'] = name
            world['map_name'] = name
            geometry = map_geometry_sha256(world)
            if seed in seen_seeds or geometry in seen_geometries:
                raise ValueError('scout seed or geometry has already been registered')
            seen_seeds.add(seed)
            seen_geometries.add(geometry)
            world['content_hash'] = 'authored-sha256:' + geometry
            catalog = census.read(assets['catalog'])
            validate_sites(scenario, world, catalog['unit_catalog'])
            folder = out / 'inputs' / name
            for kind, data in (('scenario', scenario), ('map', world), ('catalog', catalog)):
                write_json(folder / (kind + '.json'), data)
            row = {'case_id': name, 'regime': regime, 'family': family, 'seed': seed,
                   'map_geometry_sha256': geometry, 'split': 'scout', 'identity_sha256': source['identity_sha256']}
            for kind in ('scenario', 'map', 'catalog'):
                path = folder / (kind + '.json')
                row[kind] = f'{name}/{kind}.json'
                row[kind + '_sha256'] = census.sha256(path)
                pins[path] = census.sha256(path)
            result = subprocess.run([str(binary), '--preview', str(folder / 'scenario.json')],
                                    capture_output=True, timeout=60, env=preview_env)
            if result.returncode:
                raise ValueError(f'preview failed {name}: {result.stderr.decode(errors="replace")[:1500]}')
            row['preview_sha256'] = __import__('hashlib').sha256(result.stdout).hexdigest()
            rows.append(row)
    if len({r['map_geometry_sha256'] for r in rows}) != 8:
        raise ValueError('scout geometries are not distinct')
    if not args.prepare_only:
        prepared = census.read(args.prepared / 'inputs/scout.json')
        previous = {r['case_id']: r for r in prepared['cases']}
        fields = ('regime', 'family', 'seed', 'map_geometry_sha256', 'scenario_sha256', 'map_sha256', 'catalog_sha256')
        if (set(previous) != {r['case_id'] for r in rows}
                or any(any(previous[r['case_id']][key] != r[key] for key in fields) for r in rows)
                or census.read(args.prepared / 'reservation.json')['recipe_sha256'] != census.sha256(Path(scout.__file__))):
            raise ValueError('execution inputs differ from the previewed scout')
    manifest = out / 'inputs/scout.json'
    write_json(manifest, {'schema': 'ach-multiwave-corpus-v1', 'opening_schema': 2,
                          'max_ticks': 18000, 'diagnostic_only': True, 'cases': rows})
    cases, case_pins = census.load_corpus(manifest)
    pins.update(case_pins)
    identity = fit.export(fit.initialize(0, 0, 'v2'))
    fixed = grounding.strategy_posture_preferences(identity)
    actors = {'baseline': (None, None), 'identity': (identity, None),
              **{name: (fixed[name], None) for name in scout.POSTURES}}
    write_json(out / 'reservation.json', {'iteration': args.iteration, 'cases': sorted(cases), 'arms': list(actors),
        'calls': 48, 'manifest_sha256': census.sha256(manifest), 'binary_sha256': binary_hash,
        'recipe_sha256': census.sha256(Path(scout.__file__)), 'sealed_calls': 0,
        'protocol': 'All six arms for all eight registered cases, without filtering or replacement.'})
    if args.prepare_only:
        print('Prepared and previewed all eight cases; zero native games launched.', flush=True)
        return
    deadline = time.time() + 14400

    def execute(name):
        case = cases[name]
        folder = out / 'native' / name
        folder.mkdir(parents=True)
        temp = folder / 'tmp'
        temp.mkdir()
        env = dict(os.environ, ACH_DATA_ROOT='E:/ach', TMP=str(temp), TEMP=str(temp), TMPDIR=str(temp), TEMPDIR=str(temp))
        def launch(argv, logs):
            run_command(argv, logs, deadline, cwd=Path('D:/code/BAR/adaptive-command-hierarchy'), env=env)
        expected = {'map_path': pins[case['assets']['map']], 'catalog_path': pins[case['assets']['catalog']]}
        results, native = grounding.execute_matrix(binary, folder / 'matrix', {name: (case['scenario'], expected)},
            actors, launch, [f'Preregistered Strategy scout iteration {args.iteration}; six matched arms'],
            scenario_for_arm=grounding.strategy_arm,
            before_execution=lambda: census.verify_pins({binary: pins[binary], **{p: pins[p] for p in case['assets'].values()}}))
        path = folder / 'result.json'
        write_json(path, {'case_id': name, 'arms': results[name], 'native': native})
        return {'result': str(path), 'sha256': census.sha256(path)}

    completed, failed = {}, {}
    with ThreadPoolExecutor(max_workers=3) as pool:
        futures = {pool.submit(execute, name): name for name in sorted(cases)}
        for future in as_completed(futures):
            name = futures[future]
            try:
                completed[name] = future.result()
                print(name, 'completed', flush=True)
            except Exception as error:
                failed[name] = str(error)
                print(name, 'FAILED', error, flush=True)
            census.persist(out / 'progress.json', {'completed': completed, 'failed': failed})
    ledgers = sorted(out.glob('native/*/matrix/qualification*.ledger.jsonl'))
    registered = sum(len(path.read_bytes().splitlines()) for path in ledgers)
    census.verify_pins(pins)
    artifacts = {}
    for ref in completed.values():
        data = census.read(Path(ref['result']))
        for summary in data['arms'].values():
            result_path = Path(summary['result'])
            for path in (result_path, result_path.parent.parent / 'scenario.json'):
                artifacts[str(path)] = census.sha256(path)
    census.persist(out / 'receipt.json', {'completed': completed, 'failed': failed, 'scheduled': 48,
        'registered': registered, 'sealed_calls': 0, 'manifest_sha256': census.sha256(manifest),
        'binary_sha256': binary_hash, 'reservation_sha256': census.sha256(out / 'reservation.json'),
        'artifacts': artifacts,
        'native_ledgers': {str(path): census.sha256(path) for path in ledgers}})
    if failed or len(completed) != 8 or registered != 48:
        raise ValueError('incomplete scout: no cases may be dropped')
    results, v1, v2, observation_failures, missing_early, regime_evidence = [], [], [], {}, [], {}
    for row in rows:
        data = census.read(Path(completed[row['case_id']]['result']))
        native, reduced = {}, {}
        for arm, summary in data['arms'].items():
            native[arm] = census.read(Path(summary['result']))
            reduced[arm] = panel.native_arm(native[arm], summary, require_policy=arm != 'baseline',
                                             policy=actors[arm][0])
        parity = matched.identity_projection(native['baseline']) == matched.identity_projection(native['identity'])
        parity = parity and data['arms']['identity']['strategy_overrides'] == 0 and all(
            data['arms']['baseline'][key] == data['arms']['identity'][key] for key in matched.PARITY_FIELDS)
        results.append({'case_id': row['case_id'], 'regime': row['regime'], 'family': row['family'],
                        'identity_parity': parity, 'arms': reduced})
        side = next(side for side in native['identity']['sides'] if side['side'] == 0)
        polls = [d['policy'] for d in side['macro_strategy']['decisions'] if d.get('policy')]
        regime_evidence[row['case_id']] = scout.early_regime_evidence(row['regime'], polls, native['identity'])
        if not any(2000 <= p['tick'] < 5500 and sum(p['mask']) > 1 for p in polls):
            missing_early.append(row['case_id'])
        common = {'regime': row['regime'], 'geometry': row['map_geometry_sha256']}
        try:
            v1_summary = probe.active_prefix_summary(polls, 25)
            v2_summary = probe.active_prefix_summary([dict(p, inputs=p['inputs_v2']) for p in polls], 32)
            v1.append({**common, 'inputs': v1_summary})
            v2.append({**common, 'inputs': v2_summary})
        except (KeyError, ValueError) as error:
            observation_failures[row['case_id']] = str(error)
    oracle = scout.oracle_gate(results)
    if observation_failures:
        census.persist(out / 'gate.json', {'schema': 'ach-strategy-scout-gate-v1', 'oracle': oracle, 'observability_passed': False,
            'observation_failures': observation_failures, 'rows': results})
        print('Observation gate incomplete; no case was dropped:', observation_failures, flush=True)
        return
    old, new = probe.classify_by_geometry(v1), probe.classify_by_geometry(v2)
    early_old = probe.classify_by_geometry([dict(row, inputs=row['inputs'][:25]) for row in v1])
    early_new = probe.classify_by_geometry([dict(row, inputs=row['inputs'][:32]) for row in v2])
    passing = [k for k in ('centroid', 'logistic') if new[k]['accuracy'] >= .75 and
               (new[k]['accuracy'] >= old[k]['accuracy'] or old[k]['accuracy'] >= .75)]
    early_passing = [k for k in ('centroid', 'logistic') if early_new[k]['accuracy'] >= .75 and
                     (early_new[k]['accuracy'] >= early_old[k]['accuracy'] or early_old[k]['accuracy'] >= .75)]
    census.persist(out / 'gate.json', {'schema': 'ach-strategy-scout-gate-v1',
                                       'manifest': str(manifest), 'manifest_sha256': census.sha256(manifest),
                                       'receipt': str(out / 'receipt.json'),
                                       'receipt_sha256': census.sha256(out / 'receipt.json'),
                                       'oracle': oracle, 'v1': old, 'v2': new, 'v1_features': v1, 'v2_features': v2,
                                       'early_v1': early_old, 'early_v2': early_new,
                                       'observability_passed': bool(passing and early_passing and not missing_early
                                                                    and all(regime_evidence.values())),
                                       'regime_evidence': regime_evidence,
                                       'missing_early_free_polls': missing_early,
                                       'passing_methods': passing, 'early_passing_methods': early_passing,
                                       'rows': results})
    print(json.dumps({'oracle': oracle, 'v1': {k: v['accuracy'] for k, v in old.items()},
                      'v2': {k: v['accuracy'] for k, v in new.items()},
                      'early_v1': {k: v['accuracy'] for k, v in early_old.items()},
                      'early_v2': {k: v['accuracy'] for k, v in early_new.items()},
                      'missing_early_free_polls': missing_early,
                      'regime_evidence': regime_evidence,
                      'observability_passed': bool(passing and early_passing and not missing_early
                                                   and all(regime_evidence.values()))}, indent=2), flush=True)


if __name__ == '__main__':
    main()
