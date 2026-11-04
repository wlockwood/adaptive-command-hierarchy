"""Prepare a finite, frozen defense budget campaign; never execute native code."""
from __future__ import annotations

import copy
from decimal import Decimal, ROUND_CEILING
import hashlib
import json
import math
from pathlib import Path
import tempfile

import defense_budget_designs as budget_designs
from defense_template_sources import DEFAULT_UNITS, ROOT, export_catalog
from defense_template_transfer import body_clear, tactical_mask

ENERGY_PER_METAL = 60
ATTACK_RECIPES = {'raiders': ('armpw',), 'assault': ('armstump',),
                  'artillery': ('armart',), 'mixed': ('armpw', 'armrock')}
DEFAULT_MANIFESTS = (
    ROOT / 'runs/defense-template-map-import/supreme-isthmus-five-minute/manifest.json',
    ROOT / 'runs/defense-template-map-import/all-that-glitters-open-five-minute/manifest.json')
GAPS = (0, 16, 32)


def _bytes(value):
    return (json.dumps(value, indent=2, sort_keys=True, allow_nan=False) + '\n').encode()


def _sha(raw):
    return hashlib.sha256(raw).hexdigest()


def _cost(names, catalog):
    units = catalog['unit_catalog']
    result = {label: sum(Decimal(str(units[n][field])) for n in names)
              for label, field in budget_designs.COST_FIELDS.items()}
    result['resource_value'] = result['metal'] + result['energy'] / ENERGY_PER_METAL
    return {k: float(v) for k, v in result.items()}


def resource_levels(catalog):
    """Sixteen smooth log-spaced resource budgets with source-derived endpoints."""
    start = _cost(['armpw'] * 3, catalog)['resource_value']
    end = _cost(['armstump'] * 30, catalog)['resource_value']
    if not 0 < start < end:
        raise ValueError('attack endpoints must be finite, positive and increasing')
    levels = [start * (end / start) ** (i / 15) for i in range(16)]
    levels[0], levels[-1] = start, end
    return levels


def force_definitions(catalog, archetype, resource_budget, level):
    if archetype not in ATTACK_RECIPES or type(level) is not int or not 0 <= level < 16:
        raise ValueError('known attack archetype and level0..15 required')
    if not math.isfinite(resource_budget) or resource_budget <= 0:
        raise ValueError('attack resource budget must be finite and positive')
    if level == 0:
        return ['armpw'] * 3
    packet = ATTACK_RECIPES[archetype]
    # Integer numerator arithmetic preserves endpoint inclusivity (30 tanks).
    units = catalog['unit_catalog']
    numerator = sum(Decimal(str(units[n]['metal_cost'])) * ENERGY_PER_METAL +
                    Decimal(str(units[n]['energy_cost'])) for n in packet)
    count = int((Decimal(str(resource_budget)) * ENERGY_PER_METAL + Decimal('0.00000001')) // numerator)
    initial_numerator = sum(Decimal(str(units['armpw']['metal_cost'])) * ENERGY_PER_METAL +
                            Decimal(str(units['armpw']['energy_cost'])) for _ in range(3))
    minimum_count = int((initial_numerator / numerator).to_integral_value(rounding=ROUND_CEILING))
    count = max(minimum_count, count)
    if count < 1 or count * len(packet) > 512:
        raise ValueError('attack budget requires1..512 units; no packet is silently padded')
    return list(packet) * count


def stage_force(case, definitions, catalog, source):
    """Nested terrain-safe source-row/grid prefixes; no per-design adaptation.

    Keep the original four source slots first. Additional candidates occupy
    public48-elmo lateral/64-elmo rear rows and skip unsafe terrain/overlap.
    """
    original = case['attackers']
    if len(original) < 3:
        raise ValueError('three original source spawn slots are required')
    points = [p['position'] for p in original]
    center = [sum(p[a] for p in points) / len(points) for a in (0, 1)]
    tangent = [points[-1][a] - points[0][a] for a in (0, 1)]
    length = math.hypot(*tangent)
    if length < 1:
        raise ValueError('source row must have a nonzero frontage')
    tangent = [v / length for v in tangent]
    forward = [tangent[1], -tangent[0]]
    if sum(forward[a] * (case['anchor'][a] - center[a]) for a in (0, 1)) < 0:
        forward = [-v for v in forward]
    candidates = [list(p) for p in points]
    # Bounded public search. Twenty-one columns span960 elmos; rows extend
    # rearward only. Unsafe slots are disclosed by their selected grid indices.
    lateral = [0] + [signed * i for i in range(1, 11) for signed in (-1, 1)]
    candidates.extend([[round(center[a] + tangent[a] * col * 48 - forward[a] * row * 64, 6)
                        for a in (0, 1)] for row in range(33) for col in lateral])
    masks, placed = {}, []
    initial_radii = []
    for index, name in enumerate(definitions[:3]):
        unit = catalog['unit_catalog'][name]
        movement_class, radius = unit['movement_class'], unit['simulation']['radius']
        if movement_class not in masks:
            masks[movement_class] = tactical_mask(source, movement_class)
        position, region = points[index], case['region']
        if (not body_clear(masks[movement_class], position, radius)
                or all(region['min'][a] <= position[a] <= region['max'][a] for a in (0, 1))
                or any(math.dist(position, points[j]) < radius + old_radius + .01
                       for j, old_radius in enumerate(initial_radii))):
            raise ValueError(f"{case['id']}: source initial spawn slot{index} is unsafe; no relocation permitted")
        initial_radii.append(radius)
    cursor = 0
    for name in definitions:
        unit = catalog['unit_catalog'][name]
        radius = unit['simulation']['radius']
        movement_class = unit['movement_class']
        if movement_class not in masks:
            masks[movement_class] = tactical_mask(source, movement_class)
        accepted = None
        while cursor < len(candidates):
            position = candidates[cursor]
            cursor += 1
            region = case['region']
            if all(region['min'][a] <= position[a] <= region['max'][a] for a in (0, 1)):
                continue
            if not body_clear(masks[movement_class], position, radius):
                continue
            if any(math.dist(position, p['position']) < radius + old_radius + .01
                   for p, old_radius in placed):
                continue
            accepted = dict(definition=name, position=position,
                            facing=original[0].get('facing', 'east'))
            break
        if accepted is None:
            raise ValueError(f"{case['id']}: insufficient terrain-safe staging slots for {len(definitions)} units")
        placed.append((accepted, radius))
    return [p for p, _ in placed]


def _snap(value, footprint):
    return math.floor(value / 16) * 16 + 8 if footprint % 2 else math.floor((value + 8) / 16) * 16


def footprint_bounds(placement, catalog):
    widths = list(catalog['unit_catalog'][placement['definition']]['footprint'])
    if placement.get('facing', 'west') in ('east', 'west'):
        widths.reverse()
    x, z = placement['position']
    return (x - widths[0] * 8, z - widths[1] * 8,
            x + widths[0] * 8, z + widths[1] * 8)


def bounds_overlap(a, b):
    return a[0] < b[2] - 1e-6 and a[2] > b[0] + 1e-6 and a[1] < b[3] - 1e-6 and a[3] > b[1] + 1e-6


def grid_placements(design, case, catalog, *, clear_gap, barrier_definition=None,
                    wall_count=0, anchor_offset=(0, 0)):
    """Five-column compact grid; rotation affects positions, not build footprints."""
    composition = design['composition']
    rotation = case.get('campaign_rotation', 0)
    angle = math.radians(rotation)
    largest = max(max(catalog['unit_catalog'][n]['footprint']) * 16 for n in composition)
    diagonal = abs(rotation) % 90 > 1e-6
    # Axis-aligned buildings on a diagonal grid need extra separation after
    # snapping. A rotated row of touching footprints would overlap illegally.
    base_pitch = math.ceil((largest * math.sqrt(2) + 16) / 16) * 16 if diagonal else largest
    pitch = base_pitch + clear_gap
    local = []
    for row in range(math.ceil(len(composition) / 5)):
        chunk = composition[row * 5:(row + 1) * 5]
        local.extend((name, row * pitch, (col - (len(chunk) - 1) / 2) * pitch)
                     for col, name in enumerate(chunk))
    if wall_count:
        wall_width = max(catalog['unit_catalog'][barrier_definition]['footprint']) * 16
        wall_pitch = math.ceil((wall_width * math.sqrt(2) + 16) / 16) * 16 if diagonal else wall_width
        wall_pitch += clear_gap
        local.extend((barrier_definition, -(base_pitch + 64), (i - (wall_count - 1) / 2) * wall_pitch)
                     for i in range(wall_count))
    facing = case.get('defender_facing', 'west')
    result = []
    for name, longitudinal, lateral in local:
        unit = catalog['unit_catalog'][name]
        position = [case['anchor'][0] + anchor_offset[0] + longitudinal * math.cos(angle) - lateral * math.sin(angle),
                    case['anchor'][1] + anchor_offset[1] + longitudinal * math.sin(angle) + lateral * math.cos(angle)]
        footprint = unit['footprint'][::-1] if facing in ('east', 'west') else unit['footprint']
        position = [_snap(position[a], footprint[a]) for a in (0, 1)]
        result.append(dict(definition=name, position=position, facing=facing))
    return result


class _Terrain:
    def __init__(self, source):
        self.source, self.grid = source, source['heights']
        self.cache = {}

    def height(self, x, z):
        g = self.grid
        fx = min(max((x - g.get('origin_x', 0)) / g['step_x'], 0), g['cols'] - 1)
        fz = min(max((z - g.get('origin_z', 0)) / g['step_z'], 0), g['rows'] - 1)
        x0, z0 = int(fx), int(fz)
        x1, z1 = min(x0 + 1, g['cols'] - 1), min(z0 + 1, g['rows'] - 1)
        tx, tz, values = fx - x0, fz - z0, g['values']
        a = values[z0 * g['cols'] + x0] * (1 - tx) + values[z0 * g['cols'] + x1] * tx
        b = values[z1 * g['cols'] + x0] * (1 - tx) + values[z1 * g['cols'] + x1] * tx
        return a * (1 - tz) + b * tz

    def building_legal(self, placement, catalog):
        key = (placement['definition'], tuple(placement['position']), placement.get('facing'))
        if key in self.cache:
            return self.cache[key]
        a, b, c, d = footprint_bounds(placement, catalog)
        unit, source = catalog['unit_catalog'][placement['definition']], self.source
        legal = a >= 0 and b >= 0 and c <= source['width'] and d <= source['depth']
        if legal:
            heights = [self.height(x + 8, z + 8) for z in range(int(b), int(d), 16)
                       for x in range(int(a), int(c), 16)]
            slope = (max(heights) - min(heights)) / math.hypot(c - a, d - b)
            water = source.get('water_level', 0) - self.height(*placement['position'])
            legal = ((unit.get('max_slope') is None or slope <= unit['max_slope'] + 1e-6)
                and (unit.get('min_water_depth') is None or water >= unit['min_water_depth'] - 1e-6)
                and (unit.get('max_water_depth') is None or water <= unit['max_water_depth'] + 1e-6))
        self.cache[key] = legal
        return legal


def _find_geometry(design, case, catalog, terrain, variant):
    nodes = terrain.source['metal_nodes']
    mex_bounds = [footprint_bounds(dict(definition='armmex', facing='west',
        position=[_snap(nodes[i]['x'], catalog['unit_catalog']['armmex']['footprint'][0]),
                  _snap(nodes[i]['z'], catalog['unit_catalog']['armmex']['footprint'][1])]), catalog)
                  for i in case['protected_nodes']]
    offsets = [(0, 0)] + [(x * radius, z * radius) for radius in range(64, 513, 64)
        for x, z in ((-1, 0), (0, -1), (0, 1), (1, 0), (-1, -1), (-1, 1), (1, -1), (1, 1))]
    for offset in offsets:
        placements = grid_placements(design, case, catalog, anchor_offset=offset, **variant)
        boxes = [footprint_bounds(p, catalog) for p in placements]
        if any(bounds_overlap(a, b) for i, a in enumerate(boxes) for b in boxes[:i] + mex_bounds):
            continue
        if all(terrain.building_legal(p, catalog) for p in placements):
            return placements, list(offset)
    raise ValueError(f"{case['id']}: no public terrain/footprint placement within512 elmos for {design['id']} {variant}")


def build_plan(catalog, cases, maps, *, plan_root, catalogs=None, map_paths=None):
    """Build the finite job matrix using preloaded immutable source inputs."""
    if len(cases) != 4 or {c['mission'] for c in cases} != {'protect_extractors', 'deny_region'}:
        raise ValueError('campaign requires two maps with both explicit missions (four cases)')
    root = Path(plan_root).resolve()
    catalogs = catalogs or {c['id']: str(root / c['family'] / 'catalog.json') for c in cases}
    map_paths = map_paths or {c['id']: str(root / c['family'] / 'map.json') for c in cases}
    strict = budget_designs.equivalent_caps(catalog)
    expanded = budget_designs.equivalent_caps(catalog, include_exemplars=True)
    designs = budget_designs.enumerate_equivalent_compositions(catalog, caps=expanded,
                                                              barrier_variants=((None, 0),))
    levels, contexts, terrains = resource_levels(catalog), [], {}
    for ci, case in enumerate(cases):
        source = maps[case['id']]
        if source.get('static_blockers'):
            raise ValueError('campaign staging currently requires explicitly empty source static_blockers')
        terrains.setdefault(id(source), _Terrain(source))
        for ai, archetype in enumerate(ATTACK_RECIPES):
            largest = force_definitions(catalog, archetype, levels[-1], 15)
            staging = stage_force(case, largest, catalog, source)
            for level, resources in enumerate(levels):
                definitions = force_definitions(catalog, archetype, resources, level)
                # Wave zero always uses the original three Pawn slots, even
                # when a later curve uses a larger-bodied attacker type.
                attackers = (stage_force(case, definitions, catalog, source) if level == 0 else
                    [dict(copy.deepcopy(slot), definition=name) for slot, name in zip(staging, definitions)])
                actual_cost = _cost(definitions, catalog)
                seed = (31, 47)[level % 2]
                contexts.append(dict(id=f"{case['id']}-{archetype}-{level:02}-s{seed}", case_index=ci,
                    curve_index=ci * 4 + ai, archetype=archetype, level=level, seed=seed,
                    resource_budget=resources, attackers=attackers,
                    attack_cost=actual_cost,
                    advisory_budget_overshoot=max(0.0, actual_cost['resource_value'] - resources)))
    geometry_cache = {}
    for design in designs:
        design['strict'] = not design['out_of_core']
        applicable = strict if design['strict'] else expanded
        variants = []
        for barrier, count in budget_designs.BARRIER_VARIANTS:
            names = design['composition'] + ([barrier] * count if barrier else [])
            cost = _cost(names, catalog)
            if cost['resource_value'] <= applicable['resource_value'] + 1e-8 and cost['build_work'] <= applicable['build_work']:
                variants.extend((dict(clear_gap=gap, barrier_definition=barrier, wall_count=count), cost)
                                for gap in GAPS)
        design['variants'] = {}
        for curve in range(16):
            case = cases[curve // 4]
            variant, cost = variants[curve % len(variants)]
            source = maps[case['id']]
            key = (design['id'], id(source), tuple(case['anchor']), case.get('campaign_rotation', 0),
                   variant['clear_gap'], variant['barrier_definition'], variant['wall_count'])
            if key not in geometry_cache:
                geometry_cache[key] = _find_geometry(design, case, catalog, terrains[id(source)], variant)
            placements, offset = geometry_cache[key]
            design['variants'][str(curve)] = dict(defenders=copy.deepcopy(placements), cost=cost,
                caps=applicable, strict=design['strict'], anchor_offset=offset,
                template=dict(variant, rotation=case.get('campaign_rotation', 0), columns=5))
        design['feasible_variant_count'] = len(variants)
    return dict(schema_version=1, format='ach.defense_budget_campaign', energy_per_metal=60,
        plan_root=str(root), catalogs=catalogs, map_paths=map_paths, cases=copy.deepcopy(cases),
        strict_caps=strict, expanded_caps=expanded, designs=designs, contexts=contexts,
        expected_trials_per_design=256, planned_trials=(len(designs) + 1) * 256,
        curve_count=16, resource_levels=levels, seeds=[31, 47], max_entities=512,
        seed_schedule=dict(kind='interleaved_by_level', seeds=[31, 47],
            points_per_seed_per_curve=8, both_seeds_at_each_budget=False,
            note='Each16-point curve alternates seeds31/47 by level. Each seed has8 distinct budget points; both seeds are not tested at every budget. Capacity summaries must retain per-seed evidence.'),
        campaign_attacker=True,
        attack_packet_policy='Initial wave is exactly3Pawns; later packet counts are max(ceil(initial resource value/packet value), floor(advisory budget/packet value)). Actual costs can exceed early advisory budgets; final costs do not exceed the30-tank endpoint.',
        source_geometry_policy=dict(gun_columns=5, clear_gaps=list(GAPS),
            source_row_prefix=3, staging_lateral_spacing=48, staging_rear_spacing=64,
            anchor_search_limit=512, adjustments='preparation only, fixed for every force level in a curve'),
        limitations=['Source footprint/slope preflight uses unquantized source heights; native placement remains authoritative.',
            'Archive movement approximation remains source-labeled; no native map capture or route success is inferred.',
            'Each geometry is fixed within its force curve; geometry is deliberately varied between curves.',
            'No-defense controls are shared across all base gun compositions.'], native_calls=0)


def request_for_job(plan, design_index_or_None, context_index):
    context = plan['contexts'][context_index]
    case = plan['cases'][context['case_index']]
    mission = dict(kind=case['mission'])
    if case['mission'] == 'deny_region':
        mission.update(copy.deepcopy(case['region']))
    defenders = [] if design_index_or_None is None else plan['designs'][design_index_or_None]['variants'][str(context['curve_index'])]['defenders']
    request = dict(schema_version=1, case_id=case['id'], map_path=plan['map_paths'][case['id']],
        catalog_path=plan['catalogs'][case['id']], max_ticks=case['max_ticks'], seed=context['seed'],
        movement_class='bot2', energy_income=500.0, sample_stride=0,
        extractor_definition='armmex', extractor_radius=case['extractor_radius'],
        protected_nodes=list(case['protected_nodes']), defenders=copy.deepcopy(defenders),
        attackers=copy.deepcopy(context['attackers']), attack_goal=list(case['attack_goal']),
        mission=mission, enhanced_attacker=bool(case.get('enhanced_attacker', True)))
    # Older frozen plans omit this field and retain their original payloads.
    if plan.get('campaign_attacker', False):
        request.update(campaign_attacker=True, enhanced_attacker=True)
    return request


def validate_plan_inputs(plan):
    for path, expected in plan['input_sha256'].items():
        if _sha(Path(path).read_bytes()) != expected:
            raise ValueError(f'prepared input changed: {path}')
    return True


def prepare_campaign(output, *, manifests=None, bar_root=None, scripts=None):
    """Freeze source maps/catalogs and the complete explicit finite job plan."""
    output = Path(output).resolve()
    if output.exists():
        raise FileExistsError('campaign output must be a fresh directory')
    manifests = tuple(DEFAULT_MANIFESTS if manifests is None else map(Path, manifests))
    if len(manifests) != 2:
        raise ValueError('exactly two source map study manifests are required')
    from defense_template_archive import project_catalog_for_map
    loaded, cases, maps = [], [], {}
    for index, path in enumerate(manifests):
        raw = path.read_bytes()
        manifest = json.loads(raw)
        selected = manifest['cases']
        if len(selected) != 2 or {c['mission'] for c in selected} != {'protect_extractors', 'deny_region'}:
            raise ValueError('each source map study must supply both missions exactly once')
        map_name = selected[0]['map']
        if any(c['map'] != map_name for c in selected) or Path(map_name).name != map_name:
            raise ValueError('source study requires one plain map filename')
        source_bytes = (path.parent / 'maps' / map_name).read_bytes()
        if _sha(source_bytes) != manifest['map_sha256'][map_name]:
            raise ValueError('source study map hash changed')
        source = json.loads(source_bytes)
        metadata = source.get('ach_provenance', source.get('provenance', {}))
        if metadata.get('gravity') not in (80, 100):
            raise ValueError('preferred source study gravity must be explicitly80 or100')
        rotation = -45 if metadata['gravity'] == 100 else 0
        for case in selected:
            case = copy.deepcopy(case)
            case.update(campaign_rotation=rotation, source_study=str(path.resolve()),
                        source_study_sha256=_sha(raw))
            cases.append(case)
            maps[case['id']] = source
        loaded.append((path, raw, source_bytes, source, selected))
    if len({c['id'] for c in cases}) != 4:
        raise ValueError('source case identities must be distinct')
    output.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix='defense-campaign-prep-', dir=output.parent) as temporary:
        staging = Path(temporary)
        radius = loaded[0][3]['continuous_metal']['extractor_radius']
        exported = export_catalog(staging / 'source', bar_root=bar_root, scripts=scripts,
            extractor_radius=radius, radius_provenance='explicit first frozen study radius; each map gets a recorded projection',
            units=tuple(dict.fromkeys((*DEFAULT_UNITS, 'armguard', 'armfort'))), qualified_physics=True)
        catalogs, map_paths, hashes, projections = {}, {}, {}, {}
        for index, (path, raw, source_bytes, source, selected) in enumerate(loaded):
            relative = Path('inputs') / f'map-{index}'
            folder = staging / relative
            folder.mkdir(parents=True)
            (folder / 'study-manifest.json').write_bytes(raw)
            (folder / 'map.json').write_bytes(source_bytes)
            projected, projection = project_catalog_for_map(exported['catalog'], source,
                **({'bar_root': bar_root} if bar_root else {}))
            (folder / 'catalog.json').write_bytes(_bytes(projected))
            (folder / 'catalog-projection.json').write_bytes(_bytes(projection))
            projections[str(index)] = projection
            for case in selected:
                catalogs[case['id']] = str(output / relative / 'catalog.json')
                map_paths[case['id']] = str(output / relative / 'map.json')
        plan = build_plan(exported['catalog'], cases, maps, plan_root=output,
                          catalogs=catalogs, map_paths=map_paths)
        for path in staging.rglob('*'):
            if path.is_file():
                hashes[str(output / path.relative_to(staging))] = _sha(path.read_bytes())
        plan.update(input_sha256=hashes, map_projections=projections,
            source_catalog_provenance_path=str(output / 'source/provenance.json'),
            preparation_sha256={str(p): _sha(p.read_bytes()) for p in
                (Path(__file__), ROOT / 'tools/defense_budget_designs.py',
                 ROOT / 'tools/defense_template_archive.py')})
        (staging / 'plan.json').write_bytes(_bytes(plan))
        # Atomic fresh-directory rename keeps a failed preparation unpublished.
        if output.exists():
            raise FileExistsError('campaign output appeared during preparation')
        staging.rename(output)
    return plan
