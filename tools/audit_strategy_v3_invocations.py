"""Audit retained historical request sequences against v3 scout identities.

This checks recorded inputs only. It cannot establish unrecorded native seed
derivations or authorize a scout or training run.
"""
import argparse
import hashlib
import json
from pathlib import Path
import re
import zipfile

from tools.strategy_v3_preregistration import geometry_identity


def sha(data):
    return hashlib.sha256(data).hexdigest()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--output', type=Path)
    args = parser.parse_args()
    root = Path('E:/ach/runs').resolve(); out = root / 'hierarchical-strategy-v3-20261206'
    preflight_path = out / 'scout-layout-preflight-v1.json'; preflight_raw = preflight_path.read_bytes()
    scout = json.loads(preflight_raw)['cases']; seeds = {row['seed'] for row in scout}
    geometries = {row['structural_geometry_sha256'] for row in scout}
    ancestry_path = root / 'ach-1208/mini-mechanism-preview/ancestry-input-metadata.json'
    ancestry_raw = ancestry_path.read_bytes(); ancestry = json.loads(ancestry_raw)
    archived = {}
    for bundle in ancestry['archived_bundles']:
        archive = Path(bundle['archive']['path'])
        for case in bundle['cases']:
            path = archive.parent.parent / 'cases' / archive.stem / Path(case['file'])
            archived[str(path).casefold()] = case
    old_root = Path('D:/code/BAR/adaptive-command-hierarchy/runs')
    additional_path = out / 'additional-case-archive-audit-v1.json'
    additional_raw = additional_path.read_bytes(); additional = json.loads(additional_raw)
    if additional['errors'] or additional['overlaps'] or additional['preflight_sha256'] != sha(preflight_raw):
        raise ValueError('additional archive audit is incomplete or conflicting')
    for name, digest in additional['pins'].items():
        archive_path = Path(name)
        if archive_path.suffix.lower() != '.zip':
            continue
        if sha(archive_path.read_bytes()) != digest:
            raise ValueError('additional archive changed')
        index_path = archive_path.with_suffix('.index.json'); index_raw = index_path.read_bytes()
        if sha(index_raw) != additional['pins'][str(index_path)]:
            raise ValueError('additional archive index changed')
        index = json.loads(index_raw)
        with zipfile.ZipFile(archive_path) as archive:
            manifest_raw = archive.read('manifest.json')
        if sha(manifest_raw) != index['files']['manifest.json']['sha256']:
            raise ValueError('additional archive manifest changed')
        original = old_root / archive_path.relative_to(root)
        for row in json.loads(manifest_raw)['cases']:
            path = original.parent.parent / 'cases' / original.stem / Path(row['file'])
            archived[str(path).casefold()] = row
    campaigns = ('hybrid-training-20261027T060951418299Z', 'hybrid-training-20261028T045757038550Z',
                 'hybrid-training-20261029T071530260550Z', 'hybrid-training-20261030T055956484738Z',
                 'hybrid-training-20261031T064441800615Z', 'ach-1135/native-1', 'ach-1135/native-2',
                 'ach-1173/cohort-qualification')
    pins, failures, overlaps, reports, scenario_cache = {}, {}, [], {}, {}

    def read(path):
        path = Path(path).resolve(strict=True)
        if root not in path.parents:
            raise ValueError('invocation asset escapes the run root')
        content = path.read_bytes(); digest = sha(content)
        if str(path) in pins and pins[str(path)] != digest:
            raise ValueError('invocation asset changed during audit')
        pins[str(path)] = digest
        return json.loads(content.decode('utf-8-sig'))

    def integer_hits(value):
        stack = [value]; hits = set()
        while stack:
            item = stack.pop()
            if type(item) is int and item in seeds:
                hits.add(item)
            elif isinstance(item, dict):
                stack.extend(item.values())
            elif isinstance(item, list):
                stack.extend(item)
        return sorted(hits)

    def scenario(raw_path):
        old_path = Path(raw_path)
        key = str(old_path).casefold()
        if key in scenario_cache:
            return scenario_cache[key]
        try:
            path = root / old_path.relative_to(old_root)
        except ValueError:
            raise ValueError('scenario does not belong to the retained run root')
        if not path.is_file():
            if str(old_path).casefold() not in archived:
                raise ValueError('scenario is neither retained nor in audited archive metadata')
            scenario_cache[key] = 'archived'
            return 'archived'
        path = path.resolve(strict=True); case = read(path)
        map_ref = case.get('map_path')
        if not isinstance(map_ref, str):
            raise ValueError('retained scenario lacks a map reference')
        map_path = Path(map_ref)
        if not map_path.is_absolute():
            map_path = path.parent / map_path
        world = read(map_path)
        if geometry_identity(world) in geometries:
            overlaps.append({'path': str(map_path), 'kind': 'physical_layout'})
        hits = integer_hits(case)
        if hits:
            overlaps.append({'path': str(path), 'kind': 'seed', 'values': hits})
        scenario_cache[key] = 'live'
        return 'live'

    for name in campaigns:
        campaign = root / name; state_path = campaign / 'state.json'; state = read(state_path)
        paths = list((campaign / 'requests').glob('*.json'))
        batches = list((campaign / 'jobs').glob('batch-batch-*'))
        pattern = re.compile(r'-(\d{8})$')
        try:
            requests_by_id = {int(pattern.search(path.stem).group(1)): path for path in paths}
            batches_by_id = {int(pattern.search(path.name).group(1)): path for path in batches}
            if (len(requests_by_id) != len(paths) or len(batches_by_id) != len(batches)
                    or set(requests_by_id) & set(batches_by_id)
                    or set(requests_by_id) | set(batches_by_id) != set(range(state['sequence']))
                    or state.get('stage') != 'stopped'):
                raise ValueError('request and batch sequences do not cover the stopped campaign')
        except Exception as exc:
            failures[name] = str(exc); continue
        counts = {'requests': len(paths), 'batch_jobs': len(batches), 'live_scenarios': 0,
                  'archived_scenarios': 0, 'scenario_references': 0,
                  'active_records_at_stop': len(state.get('active', {})), 'active_terminations_verified': 0}
        for job_id in state.get('active', {}):
            try:
                final = read(campaign / 'jobs' / job_id / 'final-process.json')
                if (final.get('exit_observation') != 'owned Popen.wait() return value'
                        or type(final.get('actual_exit_code')) is not int
                        or not isinstance(final.get('finished_utc'), str)):
                    raise ValueError('missing recorded owned-process termination')
                counts['active_terminations_verified'] += 1
            except Exception as exc:
                failures[name + '/active_at_stop/' + job_id] = str(exc)
        for index, path in sorted(requests_by_id.items()):
            try:
                request = read(path); hits = integer_hits(request)
                if hits:
                    overlaps.append({'path': str(path), 'kind': 'recorded_request_integer', 'values': hits})
                if request.get('scenario') is not None:
                    category = scenario(request['scenario']); counts[category + '_scenarios'] += 1
                    counts['scenario_references'] += 1
            except Exception as exc:
                failures[str(path)] = str(exc)
        for index, folder in sorted(batches_by_id.items()):
            try:
                launch = read(folder / 'prelaunch.json'); command = launch['command']
                config_raw = Path(command[command.index('--gradient-config') + 1])
                config_path = root / config_raw.relative_to(old_root)
                config = read(config_path); hits = integer_hits(config)
                if hits:
                    overlaps.append({'path': str(config_path), 'kind': 'batch_config_integer', 'values': hits})
                for field in ('train', 'development'):
                    for path in config[field]:
                        category = scenario(path); counts[category + '_scenarios'] += 1
                        counts['scenario_references'] += 1
            except Exception as exc:
                failures[str(folder)] = str(exc)
        if read(state_path) != state:
            raise ValueError('campaign state changed during invocation audit')
        reports[name] = counts
        print(name, counts, 'unresolved', len(failures), 'overlaps', len(overlaps), flush=True)
    if (preflight_path.read_bytes() != preflight_raw or ancestry_path.read_bytes() != ancestry_raw
            or additional_path.read_bytes() != additional_raw):
        raise ValueError('preflight or archive metadata changed')
    for path, digest in pins.items():
        if sha(Path(path).read_bytes()) != digest:
            raise ValueError(f'invocation evidence changed: {path}')
    output = (args.output if args.output is not None else out / 'invocation-audit-v1.json').resolve()
    if out not in output.parents:
        raise ValueError('invocation audit output must be in the run directory')
    with output.open('x', encoding='utf-8') as stream:
        json.dump({'campaigns': reports, 'pins': pins, 'unresolved': failures, 'overlaps': overlaps,
                   'preflight_sha256': sha(preflight_raw), 'ancestry_sha256': sha(ancestry_raw),
                   'additional_archives_sha256': sha(additional_raw),
                   'inventory_complete': False,
                   'limitation': 'Recorded requests and batch inputs only; unrecorded native seed derivations remain unknown.'},
                  stream, indent=2)
    print('Invocation audit finished:', len(failures), 'unresolved;', len(overlaps), 'overlaps', flush=True)


if __name__ == '__main__':
    main()
