"""Prepare/check prospective matched route-arm inputs; audit evidence without native execution.

Outputs are proposals, never authorization. Compact final_issued proves core
authorization only: current transport lacks native ACK/movement receipts, so it
cannot by itself pass this tool's execution gate. No optimizer or subprocess.
"""
from __future__ import annotations
import argparse
import hashlib
import json
import math
from pathlib import Path

ARMS = ('off', 'pinned_shortest', 'pinned_safer', 'gated_safer')
SCHEMA = 'ach-route-arm-readiness-v1'
SOURCE_FILES = (
    'crates/ach-core/src/terrain_navigation.rs',
    'crates/ach-core/src/terrain_choice_capture.rs',
    'crates/ach-core/src/terrain_choice_facts.rs',
    'crates/ach-core/src/terrain_station_capture.rs',
    'crates/ach-core/src/static_footprint.rs',
    'crates/ach-core/src/runtime.rs', 'crates/ach-minibar/src/runner.rs',
    'crates/ach-minibar/src/observation.rs', 'tools/terrain_route_readiness.py',
)


def raw(value):
    return (json.dumps(value, indent=2, sort_keys=True, allow_nan=False)+'\n').encode()


def digest(data):
    return hashlib.sha256(data).hexdigest()


def contained(root, name):
    root = root.resolve()
    path = (root/name).resolve()
    if not path.is_relative_to(root) or path == root:
        raise ValueError('path outside bundle: '+str(name))
    return path


def prepare(root, manifest_path, case_ids, out, budget_id):
    if out.exists():
        raise ValueError('output already exists')
    if not case_ids or len(set(case_ids)) != len(case_ids):
        raise ValueError('empty or duplicate case IDs')
    if not budget_id or any(x in budget_id for x in ('/', '\\', '..')):
        raise ValueError('budget ID must be a new explicit label')
    manifest = json.loads(manifest_path.read_text())
    cases = {x['id']: x for x in manifest['cases']}
    selected = [cases[x] for x in case_ids]
    if any(x['split'] == 'assessment' for x in selected):
        raise ValueError('assessment is reserved until selector freeze')
    files, calls = {}, []
    for case in selected:
        if case['admission']['problems']:
            raise ValueError('case admission failed: '+case['id'])
        source = contained(manifest_path.parent, case['file'])
        if digest(source.read_bytes()) != manifest['outputs'][case['file']]:
            raise ValueError('scenario does not match manifest')
        config = json.loads(source.read_text())
        if not isinstance(config['max_ticks'], int) or not 0 < config['max_ticks'] <= 100_000:
            raise ValueError('finite horizon required')
        for key in ('catalog_path', 'map_path'):
            path = (source.parent/config[key]).resolve()
            rel = path.relative_to(manifest_path.parent.resolve()).as_posix()
            data = path.read_bytes()
            if digest(data) != manifest['outputs'][rel]:
                raise ValueError('input does not match manifest: '+rel)
            files[rel] = data
            config[key] = '../'+rel
        # Preserve seed, opponent, missions, mechanics and horizon. Only side0
        # intervention differs; every pin is on the same Safer refresh schedule.
        for arm in ARMS:
            variant = json.loads(json.dumps(config))
            bot = variant['bots'][0]
            for key in ('terrain_route_pin', 'terrain_selection_capture', 'terrain_route_model',
                        'terrain_station_choice', 'terrain_navigation'):
                bot.pop(key, None)
            if arm != 'off':
                bot.update(terrain_navigation='safer', terrain_selection_capture=True)
            if arm.startswith('pinned_'):
                bot['terrain_route_pin'] = arm.removeprefix('pinned_')
            name = f"cases/{case['id']}-{arm}.json"
            files[name] = raw(variant)
            calls.append(dict(call_id=f"{case['id']}/{arm}", case=case['id'], arm=arm,
                              split=case['split'], ancestry=case['ancestry'], seed=config['seed'],
                              file=name, max_ticks=config['max_ticks'], twin_of=None))
        for arm in ('pinned_shortest', 'pinned_safer'):
            original = next(x for x in calls if x['case'] == case['id'] and x['arm'] == arm)
            calls.append(dict(original, call_id=original['call_id']+'/twin', twin_of=original['call_id']))
    contract = dict(schema=SCHEMA, status='PROPOSED_NOT_AUTHORIZED', budget_id=budget_id,
        maximum_native_calls=len(calls), retries=0, automatic_promotion=False,
        execution_output='native-results', build_sha256=None, calls=calls,
        manifest_sha256=digest(manifest_path.read_bytes()),
        source_sha256={p: digest((root/p).read_bytes()) for p in SOURCE_FILES},
        outputs={p: digest(v) for p, v in sorted(files.items())}, minimum_effect=0.10,
        reservations=['Root must freeze executable and authorize a NEW finite budget.',
          'No old native48/70/102/131 budget is reusable.',
          'Core final_issued is not native ACK, movement, arrival or objective success.',
          'Pins affect every controlled mover; these are whole-arm interventions, not one-unit credit.',
          'Public static blockers unavailable; catalog rectangles do not prove complete world clearance.',
          'No sensor/fire gain, group-width/staging, refusal ACK, headroom or learning qualification.'])
    out.mkdir(parents=True)
    for name, data in files.items():
        path = contained(out, name)
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(data)
    (out/'contract.json').write_bytes(raw(contract))
    return contract


def check(bundle, source_root=None):
    contract = json.loads((bundle/'contract.json').read_text())
    problems = []
    if contract.get('schema') != SCHEMA or contract.get('status') != 'PROPOSED_NOT_AUTHORIZED':
        problems.append('invalid prospective contract identity')
    if len(contract['calls']) != contract['maximum_native_calls']:
        problems.append('call cap mismatch')
    ids = [x['call_id'] for x in contract['calls']]
    if len(set(ids)) != len(ids): problems.append('duplicate call IDs')
    for name, expected in contract['outputs'].items():
        try:
            if digest(contained(bundle, name).read_bytes()) != expected:
                problems.append('hash mismatch: '+name)
        except (ValueError, OSError) as error:
            problems.append(str(error))
    for call in contract['calls']:
        try:
            config = json.loads(contained(bundle, call['file']).read_text())
            bot, arm = config['bots'][0], call['arm']
            if arm not in ARMS:
                problems.append('unknown arm: '+str(arm)); continue
            expected_pin = arm.removeprefix('pinned_') if arm.startswith('pinned_') else 'off'
            if bot.get('terrain_route_pin', 'off') != expected_pin:
                problems.append('pin mismatch: '+call['call_id'])
            if bot.get('terrain_navigation', 'off') != ('off' if arm == 'off' else 'safer'):
                problems.append('refresh schedule mismatch: '+call['call_id'])
            if bot.get('terrain_selection_capture', False) != (arm != 'off'):
                problems.append('capture mismatch: '+call['call_id'])
            if config['seed'] != call['seed'] or config['max_ticks'] != call['max_ticks']:
                problems.append('seed/horizon mismatch: '+call['call_id'])
            if call['file'] not in contract['outputs']:
                problems.append('unhashed config: '+call['file'])
            for key in ('catalog_path', 'map_path'):
                dependency = (contained(bundle, call['file']).parent/config[key]).resolve()
                if not dependency.is_relative_to(bundle.resolve()):
                    raise ValueError('input path outside bundle')
                if dependency.relative_to(bundle.resolve()).as_posix() not in contract['outputs']:
                    problems.append('unhashed input: '+key)
        except (OSError, ValueError, KeyError, IndexError, TypeError) as error:
            problems.append('invalid config: '+str(error))
    if source_root is not None:
        for name, expected in contract['source_sha256'].items():
            try:
                if digest(contained(source_root, name).read_bytes()) != expected:
                    problems.append('source drift: '+name)
            except (OSError, ValueError) as error:
                problems.append(str(error))
    if contained(bundle, contract['execution_output']).exists():
        problems.append('prospective native output already exists')
    return problems


def audit(contract, rows):
    """Fail closed on current compact rows; no inferred native movement receipts.

    The receipt gate deliberately stays unavailable until a separately versioned
    native ACK/application transport is integrated and reviewed. Caller supplied
    booleans or synthetic receipts cannot turn it green.
    """
    blockers, seen, builds = [], {}, set()
    expected = {x['call_id']: x for x in contract['calls']}
    for row in rows:
        key = row.get('call_id')
        if key not in expected:
            blockers.append('unexpected call: '+str(key)); continue
        if key in seen:
            blockers.append('duplicate call: '+key); continue
        seen[key] = row
        call = expected[key]
        if row.get('status') != 'exited': blockers.append('incomplete call: '+key)
        if row.get('config_sha256') != contract['outputs'][call['file']]:
            blockers.append('config identity mismatch: '+key)
        build = row.get('build_sha256')
        if not isinstance(build, str) or len(build) != 64 or any(c not in '0123456789abcdef' for c in build):
            blockers.append('missing build identity: '+key)
        else: builds.add(build)
        score = row.get('score')
        if isinstance(score, bool) or not isinstance(score, (int, float)) or not math.isfinite(score):
            blockers.append('missing finite outcome score: '+key)
        selections = row.get('route_selections', [])
        selection_ids = set()
        for compact in selections:
            s = compact.get('selection', {})
            mask, hashes, action = s.get('mask', []), s.get('polyline_hashes', []), s.get('applied_action')
            if s.get('schema') != 'ach-route-selection-capture-v1':
                blockers.append('selection schema: '+key)
            inputs = s.get('inputs', [])
            if len(inputs) != 31 or any(isinstance(x, bool) or not isinstance(x, (int, float)) or not math.isfinite(x) for x in inputs):
                blockers.append('selection feature shape: '+key)
            if len(mask) != 2 or any(type(x) is not bool for x in mask) or type(action) is not int or action not in (0, 1) or not mask[action]:
                blockers.append('masked or missing action: '+key)
            distinct = len(hashes) == 2 and all(x is not None for x in hashes) and hashes[0] != hashes[1] and mask == [True, True]
            if bool(s.get('candidates_distinct')) != distinct:
                blockers.append('candidate geometry distinction mismatch: '+key)
            ident = (compact.get('side'), s.get('selection_id'))
            if ident in selection_ids: blockers.append('duplicate selection identity: '+key)
            selection_ids.add(ident)
        if call['arm'].startswith('pinned_') and not selections:
            blockers.append('missing pinned execution selections: '+key)
    for key in expected.keys()-seen.keys(): blockers.append('missing call: '+key)
    if len(builds) > 1: blockers.append('mixed build identities')
    if contract.get('build_sha256') is None:
        blockers.append('prospective executable not frozen/authorized')
    elif builds != {contract['build_sha256']}:
        blockers.append('build does not match frozen contract')
    for call in contract['calls']:
        original = call.get('twin_of')
        if original and original in seen and call['call_id'] in seen:
            a, b = seen[original], seen[call['call_id']]
            fields = ('final_state_hash', 'score', 'success', 'ticks', 'route_selections')
            if any(a.get(f) is None or a.get(f) != b.get(f) for f in fields):
                blockers.append('determinism twin mismatch: '+call['call_id'])
    blockers.append('native execution ACK/application/observed movement transport unavailable; final_issued is authorization only')
    return dict(schema=SCHEMA, expected_calls=len(expected), observed_calls=len(rows),
                missing_calls=sorted(expected.keys()-seen.keys()), blockers=blockers,
                eligible_for_headroom=False, headroom=None,
                outcome_rows_preserved=len(seen), native_calls_executed_by_tool=0)


def main():
    parser = argparse.ArgumentParser(description=__doc__.split('\n')[0])
    sub = parser.add_subparsers(dest='action', required=True)
    p = sub.add_parser('prepare')
    p.add_argument('--manifest', type=Path, required=True)
    p.add_argument('--cases', nargs='+', required=True)
    p.add_argument('--out', type=Path, required=True)
    p.add_argument('--budget-id', required=True)
    p = sub.add_parser('check'); p.add_argument('bundle', type=Path); p.add_argument('--source-root', type=Path)
    p = sub.add_parser('audit'); p.add_argument('bundle', type=Path); p.add_argument('--rows', type=Path, required=True)
    args = parser.parse_args()
    try:
        if args.action == 'prepare':
            c = prepare(Path(__file__).resolve().parents[1], args.manifest.resolve(), args.cases, args.out.resolve(), args.budget_id)
            result = dict(status=c['status'], maximum_native_calls=c['maximum_native_calls'])
        elif args.action == 'check': result = dict(problems=check(args.bundle, args.source_root))
        else:
            problems = check(args.bundle)
            if problems: raise ValueError('; '.join(problems))
            result = audit(json.loads((args.bundle/'contract.json').read_text()), json.loads(args.rows.read_text()))
        print(json.dumps(result, indent=2))
        return 3 if result.get('problems') or result.get('eligible_for_headroom') is False else 0
    except (ValueError, KeyError, OSError) as error:
        parser.exit(1, str(error)+'\n')


if __name__ == '__main__':
    raise SystemExit(main())
