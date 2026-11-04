"""Defense Workshop authoring validation and finite, fresh-world evaluation.

Only server-owned bundle paths and executable commands enter native requests.
Every attempted call is durably registered before launch and never retried.
"""
from __future__ import annotations

from collections import Counter
import copy
from decimal import Decimal
import hashlib
import json
import math
import os
from pathlib import Path
import subprocess
import time

from defense_campaign_plan import (_Terrain, _snap, body_clear, bounds_overlap,
                                   footprint_bounds, stage_force, tactical_mask)
from defense_template_ladders import mission_passed


def _finite(value):
    try:
        return type(value) in (int, float) and math.isfinite(value)
    except OverflowError:
        return False


def _integer(value, low, high):
    return type(value) is int and low <= value <= high


def _bytes(value):
    return (json.dumps(value, sort_keys=True, indent=2, allow_nan=False) + '\n').encode('utf-8')


def _sha(raw):
    return hashlib.sha256(raw).hexdigest()


def _read_json(path):
    def bad(value):
        raise ValueError(f'nonfinite JSON value: {value}')
    def floating(value):
        number = float(value)
        if not math.isfinite(number):
            bad(value)
        return number
    return json.loads(Path(path).read_bytes(), parse_constant=bad, parse_float=floating)


def _write_json(path, value):
    """Create immutable evidence; never replace existing artifacts."""
    with Path(path).open('xb') as stream:
        stream.write(_bytes(value))
        stream.flush()
        os.fsync(stream.fileno())


def resource_cost(defenders, units):
    """Sum all supplied installed assets, including walls and stationary guns.

    ``units`` accepts the public palette list, an ID mapping or native catalog.
    Extractors are not supplied in ``defenders``; they are mission assets.
    """
    if isinstance(units, list):
        units = {unit['id']: unit for unit in units}
    if 'unit_catalog' in units:
        units = units['unit_catalog']
    totals = dict(metal=Decimal(0), energy=Decimal(0), build_work=Decimal(0))
    for placement in defenders:
        unit = units.get(placement['definition'])
        if unit is None:
            raise ValueError(f"unknown defense definition: {placement['definition']}")
        cost = unit.get('cost') or dict(metal=unit.get('metal_cost'), energy=unit.get('energy_cost'),
                                       build_work=unit.get('build_time'))
        for key in totals:
            value = cost.get(key)
            if not _finite(value) or value < 0:
                raise ValueError(f'finite nonnegative {key} required')
            totals[key] += Decimal(str(value))
    totals['resource_value'] = totals['metal'] + totals['energy'] / 60
    result = {key: float(value) for key, value in totals.items()}
    if not all(_finite(value) for value in result.values()):
        raise ValueError('total installed cost is not finite')
    return result


def wave_percentages(max_percent=300):
    if not _integer(max_percent, 50, 500) or max_percent % 10:
        raise ValueError('max_percent must be an integer from 50 to 500 in steps of 10')
    return list(range(50, max_percent + 1, 10))


def validate_settings(settings):
    if not isinstance(settings, dict):
        raise ValueError('settings must be an object')
    result = dict(threat='raiders', max_percent=300, seed=31, max_ticks=3600, stop_on_break=True,
                  mode='survival', approaches=None, occupation_seconds=10)
    if set(settings) - set(result):
        raise ValueError('unknown evaluation settings')
    result.update(copy.deepcopy(settings))
    wave_percentages(result['max_percent'])
    if result['threat'] not in ('raiders', 'assault', 'mixed', 'artillery'):
        raise ValueError('threat must be raiders, assault, mixed or artillery')
    if not _integer(result['seed'], 0, 2**64 - 1):
        raise ValueError('seed must be an unsigned 64-bit integer')
    if not _integer(result['max_ticks'], 1, 18000):
        raise ValueError('max_ticks must be an integer from 1 to 18000')
    if type(result['stop_on_break']) is not bool:
        raise ValueError('stop_on_break must be boolean')
    if result['mode'] not in ('survival', 'outpost'):
        raise ValueError('mode must be survival or outpost')
    if 'approaches' not in settings:
        result['approaches'] = (['registered', 'opposite', 'left', 'right']
                                if result['mode'] == 'outpost' else ['registered'])
    approaches = result['approaches']
    if (not isinstance(approaches, list) or not 1 <= len(approaches) <= 4
            or any(not isinstance(a, str) or a not in ('registered', 'opposite', 'left', 'right')
                   for a in approaches) or len(set(approaches)) != len(approaches)):
        raise ValueError('approaches must be distinct registered/opposite/left/right entries')
    if not _integer(result['occupation_seconds'], 1, 60):
        raise ValueError('occupation_seconds must be an integer from 1 to 60')
    if result['mode'] == 'outpost':
        result['stop_on_break'] = False
    return result


def stage_approach(case, definitions, catalog, source, approach_id):
    """Stage on public terrain using bounded rotations of the registered row.

    Registered staging retains its historical no-relocation rule. Other rows
    rotate around the public goal, then search radial and lateral offsets in a
    fixed order. Neither defenses nor native outcomes influence this search.
    """
    turns = {'registered': 0, 'opposite': 2, 'left': 1, 'right': -1}
    if approach_id not in turns:
        raise ValueError('unknown public approach')
    pivot = case['attack_goal']
    def rotate(point):
        x, z = point[0] - pivot[0], point[1] - pivot[1]
        for _ in range(turns[approach_id] % 4):
            x, z = -z, x
        return [round(pivot[0] + x, 6), round(pivot[1] + z, 6)]
    nominal = [rotate(p['position']) for p in case['attackers']]
    def unavailable(message):
        error = ValueError(message)
        error.staging = dict(approach_id=approach_id, nominal_positions=nominal,
                             actual_positions=None, status='unavailable')
        raise error
    if approach_id == 'registered':
        try:
            attackers = stage_force(case, definitions, catalog, source)
        except ValueError as exc:
            unavailable(str(exc))
        return attackers, dict(approach_id=approach_id, nominal_positions=nominal,
            actual_positions=[p['position'] for p in attackers], offset=[0., 0.], search_attempts=1)
    if len(nominal) < 3:
        unavailable('three original source spawn slots are required')
    center = [sum(p[a] for p in nominal) / len(nominal) for a in (0, 1)]
    radial = [center[a] - pivot[a] for a in (0, 1)]
    distance = math.hypot(*radial)
    if distance < 1:
        unavailable('registered source direction is undefined at attack goal')
    radial = [v / distance for v in radial]
    tangent = [-radial[1], radial[0]]
    masks = {catalog['unit_catalog'][name]['movement_class']:
             tactical_mask(source, catalog['unit_catalog'][name]['movement_class'])
             for name in set(definitions)}
    # Search towards the goal before searching farther away. The same ray and
    # bounded lateral band are retained; never silently use the registered row.
    radii = [distance] + [distance - d for d in range(64, math.ceil(distance), 64)]
    radii += [distance + d for d in range(64, 513, 64)]
    lateral = [0] + [s * d for d in range(64, 257, 64) for s in (-1, 1)]
    attempts = 0
    for radius in radii:
        for side in lateral:
            attempts += 1
            offset = [radial[a] * (radius - distance) + tangent[a] * side for a in (0, 1)]
            positions = [[round(p[a] + offset[a], 6) for a in (0, 1)] for p in nominal]
            safe = True
            for name, position in zip(definitions[:3], positions):
                unit = catalog['unit_catalog'][name]
                region = case['region']
                if (all(region['min'][a] <= position[a] <= region['max'][a] for a in (0, 1))
                        or not body_clear(masks[unit['movement_class']], position, unit['simulation']['radius'])):
                    safe = False
                    break
            if not safe:
                continue
            candidate = copy.deepcopy(case)
            toward = [-radial[0], -radial[1]]
            facing = ('east' if toward[0] > 0 else 'west') if abs(toward[0]) >= abs(toward[1]) else ('south' if toward[1] > 0 else 'north')
            candidate['attackers'] = [dict(p, position=position, facing=facing)
                                      for p, position in zip(case['attackers'], positions)]
            try:
                attackers = stage_force(candidate, definitions, catalog, source)
            except ValueError:
                continue
            return attackers, dict(approach_id=approach_id, nominal_positions=nominal,
                actual_positions=[p['position'] for p in attackers],
                offset=[round(v, 6) for v in offset], search_attempts=attempts)
    unavailable(f'{approach_id}: no terrain-safe rotated staging row in the bounded public search')


def affordable_force(packet, target_cost, catalog):
    """Return ordered definition IDs and actual cost for floor(target/packet).

    No minimum packet is inserted: an unaffordable packet returns an empty force.
    A force exceeding the native 512 entity limit is an explicit error.
    """
    if not isinstance(packet, list) or not packet or len(packet) > 512:
        raise ValueError('recipe must be a nonempty packet of at most 512 units')
    if not _finite(target_cost) or target_cost < 0:
        raise ValueError('attack target must be finite and nonnegative')
    source = catalog['unit_catalog']
    numerator = Decimal(0)
    for name in packet:
        if not isinstance(name, str) or name not in source:
            raise ValueError('recipe references an unknown native definition')
        unit = source[name]
        for key in ('metal_cost', 'energy_cost', 'build_time'):
            if not _finite(unit.get(key)) or unit[key] < 0:
                raise ValueError('attack definitions require finite nonnegative costs')
        numerator += Decimal(str(unit['metal_cost'])) * 60 + Decimal(str(unit['energy_cost']))
    if numerator <= 0:
        raise ValueError('attack packet must have positive resource value')
    count = int((Decimal(str(target_cost)) * 60) // numerator)
    if count * len(packet) > 512:
        raise ValueError('affordable attack exceeds the native 512 entity limit')
    definitions = packet * count
    cost = resource_cost([dict(definition=name) for name in definitions], catalog)
    # Decimal arithmetic above floors the exact public target. This assertion
    # also guards any future cost-schema conversion changes.
    if cost['resource_value'] > target_cost:
        raise ValueError('actual attack resource value exceeds target')
    return definitions, cost


def _point(point):
    return isinstance(point, list) and len(point) == 2 and all(_finite(v) for v in point)


def _case(bundle, case_id):
    return next((case for case in bundle['cases'] if case['id'] == case_id), None)


def _input_bytes(metadata):
    map_raw = Path(metadata['path']).read_bytes()
    catalog_raw = Path(metadata['catalog_path']).read_bytes()
    expected_map = metadata.get('map_sha256', metadata.get('sha256', metadata.get('source_sha256')))
    for label, raw, expected in (('map', map_raw, expected_map),
                                 ('catalog', catalog_raw, metadata.get('catalog_sha256'))):
        if expected is not None and _sha(raw) != expected:
            raise ValueError(f'prepared {label} input hash changed')
    return map_raw, catalog_raw


class _WorkshopTerrain(_Terrain):
    """Source-height preflight with native clamped water depth semantics."""
    def building_legal(self, placement, catalog):
        a, b, c, d = footprint_bounds(placement, catalog)
        if a < 0 or b < 0 or c > self.source['width'] or d > self.source['depth']:
            return False
        unit = catalog['unit_catalog'][placement['definition']]
        heights = [self.height(x + 8, z + 8) for z in range(int(b), int(d), 16)
                   for x in range(int(a), int(c), 16)]
        difference = max(heights) - min(heights)
        slope = difference / math.hypot(c - a, d - b)
        water = max(0., self.source.get('water_level', 0) - self.height(*placement['position']))
        return ((unit.get('max_slope') is None or slope <= unit['max_slope'] + 1e-6)
            and (unit.get('max_height_diff') is None or difference <= unit['max_height_diff'] + 1e-6)
            and (unit.get('min_water_depth') is None or water >= unit['min_water_depth'] - 1e-6)
            and (unit.get('max_water_depth') is None or water <= unit['max_water_depth'] + 1e-6))


def validate_layout(layout, bundle):
    """Return {valid,layout,cost,errors,warnings}, never mutate caller data.

    Native 16-elmo footprint snapping is returned in the normalized layout.
    Terrain preflight uses source heights; native placement remains authoritative.
    """
    errors, warnings = [], []
    normalized = copy.deepcopy(layout)
    empty_cost = dict(metal=0., energy=0., build_work=0., resource_value=0.)
    cost = empty_cost
    def reject(message):
        errors.append(message)
    def response():
        return dict(valid=not errors, layout=normalized, cost=cost, errors=errors, warnings=warnings)
    if not isinstance(normalized, dict):
        reject('layout must be an object')
        return response()
    allowed = {'schema_version', 'case_id', 'faction', 'name', 'notes', 'defenders',
               'protected_nodes', 'region', 'budget'}
    if set(normalized) - allowed:
        reject('layout contains unknown fields')
    if type(normalized.get('schema_version')) is not int or normalized['schema_version'] != 1:
        reject('layout schema_version must be 1')
    case = _case(bundle, normalized.get('case_id'))
    if case is None:
        reject('unknown case_id')
        return response()
    faction = normalized.get('faction')
    if faction not in ('armada', 'cortex') or faction not in bundle['extractors']:
        reject('unknown or unavailable faction')
        return response()
    for key, limit in (('name', 160), ('notes', 8000)):
        normalized.setdefault(key, '' if key == 'notes' else 'Untitled layout')
        if not isinstance(normalized[key], str) or len(normalized[key]) > limit:
            reject(f'{key} must be text of at most {limit} characters')
    defenders = normalized.get('defenders')
    if not isinstance(defenders, list) or len(defenders) > 256:
        reject('defenders must be a list of at most 256 placements')
        return response()
    metadata = bundle['maps'][case['map_id']]
    map_raw, catalog_raw = _input_bytes(metadata)
    source, catalog = json.loads(map_raw), json.loads(catalog_raw)
    units = {unit['id']: unit for unit in bundle['units']}
    width, depth = source['width'], source['depth']
    nodes = normalized.setdefault('protected_nodes', copy.deepcopy(case['protected_nodes']))
    if (not isinstance(nodes, list) or len(nodes) > 64
            or any(not _integer(index, 0, len(source['metal_nodes']) - 1) for index in nodes)
            or len(set(nodes)) != len(nodes)):
        reject('protected_nodes must contain distinct legal map node indices (at most 64)')
        nodes = []
    if case['mission'] == 'protect_extractors' and not nodes:
        reject('extractor protection requires at least one protected node')
    region = normalized.setdefault('region', copy.deepcopy(case['region']))
    legal_region = (isinstance(region, dict) and set(region) == {'min', 'max'}
        and _point(region['min']) and _point(region['max'])
        and all(0 <= region['min'][a] < region['max'][a] <= (width, depth)[a] for a in (0, 1)))
    if not legal_region:
        reject('region must have positive area inside map boundaries')
    elif case['mission'] == 'deny_region' and any(
            all(region['min'][a] <= p['position'][a] <= region['max'][a] for a in (0, 1))
            for p in case['attackers']):
        reject('attackers must begin outside the denial region')
    cap = normalized.setdefault('budget', copy.deepcopy(case['budget']))
    if (not isinstance(cap, dict) or set(cap) != {'resource_value', 'build_work'}
            or any(not _finite(cap[k]) or cap[k] < 0 or cap[k] > case['budget'][k]
                   for k in ('resource_value', 'build_work'))):
        reject('budget requires finite nonnegative resource_value and build_work within case caps')
        cap = case['budget']
    boxes = []
    extractor = catalog['unit_catalog'][bundle['extractors'][faction]]
    footprint = extractor['footprint'][::-1]  # Native extractor facing is west.
    for index in nodes:
        node = source['metal_nodes'][index]
        position = [_snap(node['x'], footprint[0]), _snap(node['z'], footprint[1])]
        placement = dict(definition=bundle['extractors'][faction], position=position, facing='west')
        box = footprint_bounds(placement, catalog)
        if any(bounds_overlap(box, old) for old, _ in boxes):
            reject('protected extractor footprints overlap')
        if not _WorkshopTerrain(source).building_legal(placement, catalog):
            reject(f'protected node {index} has an illegal extractor footprint')
        boxes.append((box, f'extractor node {index}'))
    terrain = _WorkshopTerrain(source)
    known = []
    for index, placement in enumerate(defenders):
        label = f'defender {index + 1}'
        if not isinstance(placement, dict) or set(placement) - {'definition', 'position', 'facing'}:
            reject(f'{label}: placement requires only definition, position, facing')
            continue
        definition = placement.get('definition')
        unit = units.get(definition) if isinstance(definition, str) else None
        if unit is None or unit['faction'] != faction:
            reject(f'{label}: definition must belong to the selected faction palette')
            continue
        if not _point(placement.get('position')):
            reject(f'{label}: position must contain two finite numbers')
            continue
        facing = placement.setdefault('facing', 'west')
        if facing not in ('west', 'east', 'north', 'south'):
            reject(f'{label}: facing must be west, east, north or south')
            continue
        footprint = unit['footprint'][::-1] if facing in ('west', 'east') else unit['footprint']
        snapped = [_snap(placement['position'][a], footprint[a]) for a in (0, 1)]
        if snapped != placement['position']:
            warnings.append(f'{label}: snapped to the native 16-elmo build grid')
        placement['position'] = snapped
        box = footprint_bounds(placement, catalog)
        if not terrain.building_legal(placement, catalog):
            reject(f'{label}: footprint violates map boundary, slope or water-depth limits')
        for old, old_label in boxes:
            if bounds_overlap(box, old):
                reject(f'{label}: footprint overlaps {old_label}')
        boxes.append((box, label))
        known.append(placement)
    try:
        cost = resource_cost(known, units)
        for key in ('resource_value', 'build_work'):
            if cost[key] > cap[key] + 1e-7:
                reject(f'installed {key} exceeds layout budget')
    except ValueError as exc:
        reject(str(exc))
    warnings.append('Source terrain and nominal ranges are approximations; native placement and mission qualification remain authoritative.')
    if not defenders:
        warnings.append('Empty draft can be saved; place a defense before evaluation.')
    return response()


def classify_pair(record, control, case):
    """A qualified loss establishes a break; resistance needs the paired control."""
    result = record.get('result')
    if record.get('status') != 'ok' or not isinstance(result, dict) or result.get('fitness_qualified') is not True:
        return 'unknown', False, 'defense native result is missing, interrupted or unqualified'
    try:
        def passed_mission(result):
            if case['mission'] == 'deny_region':
                if not _integer(result.get('breakthroughs'), 0, 512):
                    raise ValueError('native result lacks a valid region entry count')
                return result['breakthroughs'] == 0
            return mission_passed(result, case)
        passed = passed_mission(record['result'])
        if not passed:
            return 'broken', True, 'qualified defense mission break observed'
        control_result = control.get('result')
        if (control.get('status') != 'ok' or not isinstance(control_result, dict)
                or control_result.get('fitness_qualified') is not True):
            return 'unknown', False, 'paired no-defense control is missing, interrupted or unqualified'
        control_passed = passed_mission(control['result'])
    except (ValueError, KeyError, TypeError) as exc:
        return 'unknown', False, f'incomplete mission evidence: {exc}'
    if control_passed:
        return 'unknown', False, 'no-defense control did not break the mission within the horizon'
    return 'resisted', True, 'mission survived a force that broke the paired no-defense control'


def _cancelled(cancel):
    return bool(cancel.is_set() if hasattr(cancel, 'is_set') else cancel() if callable(cancel) else False)


class _Runner:
    def __init__(self, executable, output, max_calls, timeout=180):
        self.command = [str(v) for v in executable] if isinstance(executable, (list, tuple)) else [str(executable)]
        self.output = Path(output).resolve()
        self.output.mkdir(parents=True, exist_ok=True)
        self.ledger = self.output / 'ledger.jsonl'
        self.calls, self.max_calls, self.timeout = 0, max_calls, timeout
        _write_json(self.ledger.with_suffix('.contract.json'), dict(schema_version=1, max_calls=max_calls))

    def evaluate(self, request, label, cancel):
        if self.calls >= self.max_calls:
            raise ValueError('finite native budget exhausted')
        if not label or Path(label).name != label:
            raise ValueError('native label must be a plain filename stem')
        if _cancelled(cancel):
            return dict(status='cancelled', reason='cancelled before native registration')
        input_path, result_path = self.output / f'{label}.input.json', self.output / f'{label}.result.json'
        raw = _bytes(request)
        with input_path.open('xb') as stream:
            stream.write(raw)
            stream.flush()
            os.fsync(stream.fileno())
        h = 0xcbf29ce484222325
        for byte in raw:
            h = ((h ^ byte) * 0x100000001b3) & ((1 << 64) - 1)
        self.calls += 1
        registration = dict(call=self.calls, case_id=request['case_id'], max_ticks=request['max_ticks'],
            input_sha256=_sha(raw), input_fnv1a64=f'fnv1a64:{h:016x}', recorded_before_execution=True,
            label=label)
        with self.ledger.open('a', encoding='utf-8') as stream:
            stream.write(json.dumps(registration, sort_keys=True) + '\n')
            stream.flush()
            os.fsync(stream.fileno())
        start = time.monotonic()
        record = dict(call=self.calls, label=label, status='failed', input_sha256=registration['input_sha256'])
        process = None
        with (self.output / f'{label}.stdout.txt').open('xb') as stdout, (self.output / f'{label}.stderr.txt').open('xb') as stderr:
            try:
                process = subprocess.Popen(self.command + ['--input', str(input_path), '--out', str(result_path),
                    '--ledger', str(self.ledger)], stdout=stdout, stderr=stderr,
                    creationflags=getattr(subprocess, 'CREATE_NO_WINDOW', 0))
                while process.poll() is None:
                    if _cancelled(cancel) or time.monotonic() - start >= self.timeout:
                        record.update(status='cancelled' if _cancelled(cancel) else 'failed',
                                      reason='cancelled owned native child' if _cancelled(cancel) else 'native timeout; slot remains spent')
                        process.terminate()
                        try:
                            process.wait(timeout=3)
                        except subprocess.TimeoutExpired:
                            process.kill()
                            process.wait()
                        break
                    time.sleep(.05)
                else:
                    if process.returncode == 0 and result_path.exists():
                        result = _read_json(result_path)
                        if (not isinstance(result, dict) or result.get('schema_version') != 1
                                or result.get('case_id') != request['case_id'] or result.get('seed') != request.get('seed')
                                or not _integer(result.get('ticks'), 0, request['max_ticks'])):
                            raise ValueError('native result identity or horizon mismatch')
                        record.update(status='ok', result=result)
                    else:
                        record['reason'] = 'native call failed; inspect stderr and native execution claim'
                record['returncode'] = process.returncode
            except (OSError, ValueError) as exc:
                record['reason'] = str(exc)
            finally:
                if process is not None and process.poll() is None:
                    process.kill()
                    process.wait()
        record['elapsed_seconds'] = time.monotonic() - start
        if result_path.exists():
            record['result_sha256'] = _sha(result_path.read_bytes())
        # The native output is retained separately, so receipts stay compact.
        _write_json(self.output / f'{label}.evaluation.json', {k: v for k, v in record.items() if k != 'result'})
        return record


def run_evaluation(layout, settings, bundle, executable, output, cancel=None, on_wave=None):
    """Evaluate into a fresh directory and return a durable summary.

    ``cancel`` is a threading.Event or zero-argument predicate. ``on_wave(wave)``
    receives a detached copy after that wave's evidence is written. Each level
    spends at most two native calls, including its own no-defense control.
    """
    bundle = copy.deepcopy(bundle)
    settings = validate_settings(settings)
    checked = validate_layout(layout, bundle)
    if not checked['valid']:
        raise ValueError('; '.join(checked['errors']))
    layout = checked['layout']
    if not layout['defenders']:
        raise ValueError('empty draft cannot be evaluated')
    case = copy.deepcopy(_case(bundle, layout['case_id']))
    case.update(protected_nodes=layout['protected_nodes'], region=layout['region'])
    metadata = bundle['maps'][case['map_id']]
    # Read once, hash and copy exactly these bytes before native invocation.
    map_raw, catalog_raw = _input_bytes(metadata)
    source, catalog = json.loads(map_raw), json.loads(catalog_raw)
    recipe = copy.deepcopy(bundle['recipes'][layout['faction']][settings['threat']])
    percentages = wave_percentages(settings['max_percent'])
    output = Path(output).resolve()
    output.mkdir(parents=True, exist_ok=False)
    inputs = output / 'inputs'
    inputs.mkdir()
    (inputs / 'map.json').write_bytes(map_raw)
    (inputs / 'catalog.json').write_bytes(catalog_raw)
    layout_sha = _sha(_bytes(layout))
    hashes = dict(map=_sha(map_raw), catalog=_sha(catalog_raw), bundle=_sha(_bytes(bundle)))
    command = [str(v) for v in executable] if isinstance(executable, (list, tuple)) else [str(executable)]
    source_command = list(command)
    executable_raw = Path(command[0]).read_bytes() if Path(command[0]).is_file() else None
    executable_sha = _sha(executable_raw) if executable_raw is not None else None
    # Production takes one trusted native executable. Use a private byte copy
    # for every wave so replacing the original cannot mix native versions.
    if len(command) == 1 and executable_raw is not None:
        native_path = inputs / ('native-evaluator' + Path(command[0]).suffix)
        with native_path.open('xb') as stream:
            stream.write(executable_raw)
            stream.flush()
            os.fsync(stream.fileno())
        if os.name != 'nt':
            native_path.chmod(0o700)
        command = [str(native_path)]
    max_calls = 2 * len(percentages) * len(settings['approaches'])
    assessment_context = dict(case_id=case['id'], mission=case['mission'],
        protected_nodes=copy.deepcopy(case['protected_nodes']), region=copy.deepcopy(case['region']),
        map_sha256=hashes['map'], catalog_sha256=hashes['catalog'],
        executable_sha256=executable_sha, seed=settings['seed'], threat=settings['threat'],
        max_ticks=settings['max_ticks'], approaches=copy.deepcopy(settings['approaches']),
        occupation_seconds=settings['occupation_seconds'])
    preregistration = dict(schema_version=1, layout=layout, layout_sha256=layout_sha, settings=settings,
        case=case, map_id=case['map_id'], recipe=recipe, input_sha256=hashes,
        executable=command, source_executable=source_command,
        executable_sha256=executable_sha, max_native_calls=max_calls,
        percentages=percentages, approaches=settings['approaches'], assessment_context=assessment_context,
        fresh_world_per_call=True, paired_control_per_wave=True,
        attack_policy='floor affordable integer packets; no overspend or automatic minimum force',
        outcome_policy='qualified defense mission loss is broken; resistance requires qualified failing paired control; surviving control is unknown',
        replay_stride=max(1, math.ceil(settings['max_ticks'] / 120)),
        limitations=checked['warnings'])
    _write_json(output / 'preregistration.json', preregistration)
    runner = _Runner(command, output, max_calls)
    summary = dict(schema_version=1, status='complete', waves=[], layout=layout, settings=settings,
        cost=checked['cost'], native_calls=0, max_native_calls=max_calls,
        layout_sha256=layout_sha, input_sha256=hashes, stop_reason='ceiling', map_id=case['map_id'])
    try:
        trials = [(approach, level_index, percent) for approach in settings['approaches']
                  for level_index, percent in enumerate(percentages)]
        for index, (approach_id, level_index, percent) in enumerate(trials):
            if _cancelled(cancel):
                summary.update(status='cancelled', stop_reason='cancelled')
                break
            target = float(Decimal(str(checked['cost']['resource_value'])) * percent / 100)
            wave = dict(id=f'wave-{index:03d}', index=index, level_index=level_index,
                        approach_id=approach_id, percent=percent, target_cost=target, actual_cost=0., attackers=[],
                        outcome='unknown', qualified=False, paired_qualified=False, metrics={},
                        assessment=dict(status='unavailable', reason='native pair has not been observed'))
            try:
                definitions, actual = affordable_force(recipe, target, catalog)
                wave.update(actual_cost=actual['resource_value'],
                            attackers=[dict(definition=n, count=c) for n, c in Counter(definitions).items()],
                            attack_cost=actual)
                if not definitions:
                    wave.update(outcome='unaffordable', reason='target cannot afford one complete recipe packet')
                    wave['assessment']['reason'] = wave['reason']
                else:
                    if len(definitions) + len(layout['defenders']) + len(case['protected_nodes']) > 512:
                        raise ValueError('affordable force plus installed assets exceeds native 512 entity limit')
                    attackers, staging = stage_approach(case, definitions, catalog, source, approach_id)
                    wave['staging'] = staging
                    mission = dict(kind=case['mission'])
                    if case['mission'] == 'deny_region':
                        mission.update(copy.deepcopy(case['region']))
                    request = dict(schema_version=1, case_id=case['id'],
                        map_path=str(inputs / 'map.json'), catalog_path=str(inputs / 'catalog.json'),
                        max_ticks=settings['max_ticks'], seed=settings['seed'], movement_class='bot2',
                        energy_income=500., sample_stride=preregistration['replay_stride'],
                        extractor_definition=bundle['extractors'][layout['faction']],
                        extractor_radius=case['extractor_radius'], protected_nodes=case['protected_nodes'],
                        defenders=copy.deepcopy(layout['defenders']), attackers=attackers,
                        attack_goal=case['attack_goal'], mission=mission, enhanced_attacker=True,
                        campaign_attacker=True)
                    label = f'wave-{index:03d}'
                    record = runner.evaluate(request, label, cancel)
                    control_request = copy.deepcopy(request)
                    control_request['defenders'] = []
                    control = runner.evaluate(control_request, label + '-control', cancel)
                    # Pass receipts, not merely raw results, so missing/failed
                    # native calls cannot become qualified assessment successes.
                    from defense_workshop_assessment import assess_pair
                    assessment_request = dict(request, region=copy.deepcopy(case['region']))
                    try:
                        wave['assessment'] = assess_pair(assessment_request, record, control, catalog,
                            hold_seconds=settings['occupation_seconds'])
                        wave['attack_signature'] = wave['assessment']['defended']['attack_signature']
                    except (ValueError, KeyError, TypeError) as exc:
                        wave['assessment'] = dict(status='unavailable', reason=str(exc))
                    outcome, qualified, reason = classify_pair(record, control, case)
                    wave.update(outcome=outcome, qualified=qualified, reason=reason,
                        paired_qualified=all(r.get('status') == 'ok' and
                            r.get('result', {}).get('fitness_qualified') is True for r in (record, control)),
                        request_file=f'{label}.input.json', result_file=f'{label}.result.json',
                        control_request_file=f'{label}-control.input.json',
                        control_result_file=f'{label}-control.result.json',
                        defense_status=record['status'], control_status=control['status'],
                        metrics={k: v for k, v in record.get('result', {}).items() if k != 'frames'},
                        control_metrics={k: v for k, v in control.get('result', {}).items() if k != 'frames'})
            except (ValueError, KeyError, TypeError) as exc:
                wave.update(reason=str(exc))
                if hasattr(exc, 'staging'):
                    wave['staging'] = exc.staging
                if wave['assessment'].get('status') == 'unavailable':
                    wave['assessment']['reason'] = str(exc)
            wave['native_calls_consumed'] = runner.calls - summary['native_calls']
            summary['native_calls'] = runner.calls
            _write_json(output / f'wave-{index:03d}.json', wave)
            summary['waves'].append(wave)
            if on_wave is not None:
                on_wave(copy.deepcopy(wave))
            if _cancelled(cancel):
                summary.update(status='cancelled', stop_reason='cancelled')
                break
            if wave['outcome'] == 'broken' and wave['qualified'] and settings['stop_on_break']:
                summary['stop_reason'] = 'breaking_point'
                break
    except Exception as exc:
        summary.update(status='failed', stop_reason='error', error=str(exc))
        raise
    finally:
        summary['native_calls'] = runner.calls
        if settings['mode'] == 'outpost':
            from defense_workshop_assessment import build_assessment
            summary['assessment'] = build_assessment(summary['waves'],
                defense_cost=checked['cost'], context=assessment_context)
        _write_json(output / 'summary.json', summary)
    return summary


def load_replay(output, index):
    """Load only predetermined evidence names; no browser-supplied paths."""
    if not _integer(index, 0, 183):
        raise ValueError('wave index must be an integer from 0 to 183')
    output = Path(output)
    preregistration = _read_json(output / 'preregistration.json')
    settings = validate_settings(preregistration.get('settings', {}))
    max_waves = len(wave_percentages(settings['max_percent'])) * len(settings['approaches'])
    if index >= max_waves:
        raise ValueError('wave index exceeds preregistered evaluation range')
    wave = _read_json(output / f'wave-{index:03d}.json')
    if 'request_file' not in wave:
        raise ValueError('wave has no native replay (unaffordable or staging failed)')
    label = f'wave-{index:03d}'
    return dict(request=_read_json(output / f'{label}.input.json'),
                result=_read_json(output / f'{label}.result.json'),
                map_id=preregistration['map_id'])
