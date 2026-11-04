"""Exhaustive resource-bounded defense designs; preparation only, no simulations.

The strict cohort caps metal, energy and build work separately at five HLTs.
Native unit ratios differ: a common cap is not equal spending. Match groups
bin all three normalized costs independently; retained costs and pair distances
make the residual mismatch visible. No padding, exchange rate or altered costs.
An explicitly requested exemplar envelope permits two MRPCs while labeling every
design outside the original strict caps. Barrier costs belong inside each cap.
"""
from __future__ import annotations

from decimal import Decimal, ROUND_CEILING
import math


GUN_UNITS = ('armllt', 'armbeamer', 'armhlt', 'armguard')
COST_FIELDS = dict(metal='metal_cost', energy='energy_cost', build_work='build_time')
BARRIER_VARIANTS = ((None, 0), ('armdrag', 8), ('armdrag', 16),
                    ('armfort', 8), ('armfort', 16))
# Three fixed physical spacings, not an unbounded geometry Cartesian product.
# Case anchors and facing supply the terrain-specific orientation.
LAYOUTS = (
    dict(id='packed', clear_gap=0, wall_gap=0, barrier_offset=128,
         rotation=0, anchor_offset=[0, 0]),
    dict(id='spaced', clear_gap=32, wall_gap=32, barrier_offset=128,
         rotation=0, anchor_offset=[0, 0]),
    dict(id='loose', clear_gap=96, wall_gap=96, barrier_offset=128,
         rotation=0, anchor_offset=[0, 0]),
)


def _number(value, label, positive=False):
    if isinstance(value, bool) or not isinstance(value, (int, float, Decimal)):
        raise ValueError(f'{label} must be a finite number')
    number = Decimal(str(value))
    if not number.is_finite() or number < 0 or (positive and number == 0):
        raise ValueError(f'{label} must be finite and {"positive" if positive else "nonnegative"}')
    return number


def _count(value, label, positive=False):
    if isinstance(value, bool) or not isinstance(value, int) or value < (1 if positive else 0):
        raise ValueError(f'{label} must be a {"positive" if positive else "nonnegative"} integer')
    return value


def _cost(catalog, name):
    try:
        unit = catalog['unit_catalog'][name]
    except KeyError as error:
        raise ValueError(f'missing source catalog unit: {name}') from error
    result = tuple(_number(unit.get(field), f'{name}.{field}') for field in COST_FIELDS.values())
    if not any(result):
        raise ValueError(f'{name} has zero costs in every resource and cannot bound enumeration')
    return result


def _cost_dict(values):
    return dict(zip(COST_FIELDS, (float(value) for value in values)))


def _cap_values(caps):
    if set(caps) != set(COST_FIELDS):
        raise ValueError('caps must contain exactly metal, energy and build_work')
    return tuple(_number(caps[key], f'caps.{key}', positive=True) for key in COST_FIELDS)


def budget_caps(catalog, reference_unit='armhlt', reference_count=5):
    """Raw, separate costs of the specified number of source reference units."""
    _count(reference_count, 'reference_count', positive=True)
    values = tuple(value * reference_count for value in _cost(catalog, reference_unit))
    result = _cost_dict(values)
    _cap_values(result)
    return result


def exemplar_envelope(catalog, reference_unit='armhlt', reference_count=5,
                      exemplars=None):
    """Explicit expanded caps; this is never silently used as the strict cohort.

    The default envelope contains five HLTs, ten MLTs and two MRPCs in separate
    designs, not their sum. The latter exceeds the default strict raw costs.
    """
    caps = list(_cap_values(budget_caps(catalog, reference_unit, reference_count)))
    if exemplars is None:
        exemplars = ({'armbeamer': 10}, {'armguard': 2})
    for composition in exemplars:
        total = [Decimal(0)] * len(COST_FIELDS)
        for name, count in composition.items():
            _count(count, f'exemplar {name} count')
            cost = _cost(catalog, name)
            total = [old + value * count for old, value in zip(total, cost)]
        caps = [max(cap, value) for cap, value in zip(caps, total)]
    return _cost_dict(caps)


def normalized_cost_distance(left, right, caps):
    """Maximum absolute per-resource difference, divided by the declared caps.

    This symmetric distance reports the worst mismatch without converting
    energy or build work to metal. A distance <= .1 means every resource differs
    by at most ten percent of its declared cap, not ten percent of either cost.
    """
    values = _cap_values(caps)
    return float(max(abs(_number(left[key], f'left.{key}') -
                         _number(right[key], f'right.{key}')) / cap
                     for key, cap in zip(COST_FIELDS, values)))


def enumerate_compositions(catalog, gun_units=GUN_UNITS, *, reference_unit='armhlt',
                           reference_count=5, barrier_variants=BARRIER_VARIANTS,
                           caps=None, match_step=.1):
    """Return every nonempty feasible integer gun mix for every barrier variant.

    Decimal arithmetic preserves exact inclusive boundaries for JSON numbers.
    Each gun must consume some resource, and all three reference caps must be
    positive. Distinct variants and gun names are required, keeping IDs unique.
    A match group has three independent ceil(utilization / match_step) bins;
    sharing a group bounds absolute normalized mismatch in every resource.
    Groups are approximate comparison cohorts, not assertions of equal costs.
    """
    gun_units = tuple(gun_units)
    if not gun_units or len(set(gun_units)) != len(gun_units):
        raise ValueError('gun_units must contain distinct source unit names')
    gun_costs = [_cost(catalog, name) for name in gun_units]
    strict_caps = budget_caps(catalog, reference_unit, reference_count)
    strict = _cap_values(strict_caps)
    effective = _cap_values(strict_caps if caps is None else caps)
    step = _number(match_step, 'match_step', positive=True)
    if step > 1:
        raise ValueError('match_step must be <= 1')
    barriers = []
    seen = set()
    for name, count in barrier_variants:
        _count(count, 'barrier count')
        if (count == 0) != (name is None):
            raise ValueError('zero barriers use (None, 0); positive barriers require a unit name')
        if (name, count) in seen:
            raise ValueError('barrier variants must be distinct')
        seen.add((name, count))
        cost = (Decimal(0),) * len(COST_FIELDS) if name is None else _cost(catalog, name)
        barriers.append((name, count, tuple(value * count for value in cost)))
    designs = []

    def visit(index, counts, used, barrier_name, barrier_count):
        if index < len(gun_units):
            cost = gun_costs[index]
            maximum = min(int((cap - spent) // value)
                          for cap, spent, value in zip(effective, used, cost) if value > 0)
            for count in range(maximum + 1):
                visit(index + 1, counts + [count],
                      tuple(spent + value * count for spent, value in zip(used, cost)),
                      barrier_name, barrier_count)
            return
        if not any(counts):
            return
        utilization = tuple(value / cap for value, cap in zip(used, effective))
        identity = '-'.join(f'{name}{count}' for name, count in zip(gun_units, counts))
        identity += f'-{barrier_name or "bare"}{barrier_count}'
        designs.append(dict(
            id=identity, counts=dict(zip(gun_units, counts)),
            composition=[name for name, count in zip(gun_units, counts) for _ in range(count)],
            barrier_definition=barrier_name, wall_count=barrier_count,
            cost=_cost_dict(used), caps=_cost_dict(effective), strict_caps=strict_caps.copy(),
            out_of_core=any(value > cap for value, cap in zip(used, strict)),
            utilization=_cost_dict(utilization),
            match_group=[int((value / step).to_integral_value(rounding=ROUND_CEILING))
                         for value in utilization],
            cap_distance=float(max(1 - value for value in utilization))))

    for name, count, barrier_cost in barriers:
        if all(spent <= cap for spent, cap in zip(barrier_cost, effective)):
            visit(0, [], barrier_cost, name, count)
    return designs


def enumerate_budget_templates(catalog, *, designs=None, layouts=None, **composition_options):
    """Expand all designs into a bounded set of explicit place_template inputs.

    Default expansion is at most three layouts per design. Spacing variants
    without two guns or barriers are deduplicated, retaining one singleton.
    Rotations are offsets from each case's eventual chosen approach direction.
    No case limits or runtime sampling can silently drop a composition here.
    """
    if designs is None:
        designs = enumerate_compositions(catalog, **composition_options)
    elif composition_options:
        raise ValueError('provide designs or composition options, not both')
    layouts = list(LAYOUTS if layouts is None else layouts)
    if not layouts:
        raise ValueError('at least one explicit layout is required')
    templates = []
    identities = set()
    for design in designs:
        seen = set()
        for layout in layouts:
            for field in ('clear_gap', 'wall_gap', 'barrier_offset'):
                _number(layout[field], f'layout.{field}')
            angle = layout['rotation']
            anchor = layout['anchor_offset']
            if (isinstance(angle, bool) or not isinstance(angle, (int, float))
                    or not math.isfinite(angle) or len(anchor) != 2
                    or any(isinstance(v, bool) or not isinstance(v, (int, float))
                           or not math.isfinite(v) for v in anchor)):
                raise ValueError('layout must have a finite rotation and two finite anchor offsets')
            key = (layout['clear_gap'] if len(design['composition']) > 1 else 0,
                   layout['wall_gap'] if design['wall_count'] > 1 else 0,
                   layout['barrier_offset'] if design['wall_count'] else 0,
                   angle, tuple(anchor))
            if key in seen:
                continue
            seen.add(key)
            identity = f'{design["id"]}-{layout["id"]}'
            if identity in identities:
                raise ValueError('design and layout IDs must produce unique template IDs')
            identities.add(identity)
            templates.append(dict(
                id=identity, composition=list(design['composition']),
                barrier_definition=design['barrier_definition'], wall_count=design['wall_count'],
                clear_gap=layout['clear_gap'], wall_gap=layout['wall_gap'],
                barrier_offset=layout['barrier_offset'], rotation=angle,
                anchor_offset=list(anchor), budget_design=design))
    return templates


def equivalent_caps(catalog, *, energy_per_metal=60, reference_count=5, include_exemplars=False):
    """Converter-valued resources plus independent work, retaining raw costs.

    The numerator M*60+E avoids rounding away the five-HLT equality boundary.
    """
    divisor = _number(energy_per_metal, 'energy_per_metal', positive=True)
    _count(reference_count, 'reference_count', positive=True)
    metal, energy, work = _cost(catalog, 'armhlt')
    numerator = (metal * divisor + energy) * reference_count
    work *= reference_count
    if include_exemplars:
        for name, count in [('armbeamer', 10), ('armguard', 2)]:
            m, e, w = _cost(catalog, name)
            numerator = max(numerator, (m * divisor + e) * count)
            work = max(work, w * count)
    return dict(resource_numerator=float(numerator), resource_value=float(numerator / divisor),
                build_work=float(work), energy_per_metal=float(divisor))


def enumerate_equivalent_compositions(catalog, gun_units=GUN_UNITS, *, caps=None,
                                     energy_per_metal=60, reference_count=5,
                                     barrier_variants=BARRIER_VARIANTS, match_step=.1):
    """All integer designs within M+E/60 and work, permitting resource tradeoffs.

    Legacy raw-cap enumeration remains available for older prepared experiments.
    This converter-valued contract is used by the new campaign.
    """
    strict = equivalent_caps(catalog, energy_per_metal=energy_per_metal, reference_count=reference_count)
    caps = strict if caps is None else caps
    divisor = _number(energy_per_metal, 'energy_per_metal', positive=True)
    if _number(caps['energy_per_metal'], 'caps.energy_per_metal', positive=True) != divisor:
        raise ValueError('caps and enumeration energy conversion differ')
    numerator = _number(caps['resource_numerator'], 'resource_numerator', positive=True)
    work = _number(caps['build_work'], 'build_work', positive=True)
    # Individual bounds cannot exclude a valid convertible mix; the weighted
    # test below is the actual resource constraint.
    raw_caps = dict(metal=float(numerator / divisor), energy=float(numerator), build_work=float(work))
    designs = enumerate_compositions(catalog, gun_units, caps=raw_caps,
                                     reference_count=reference_count, barrier_variants=barrier_variants,
                                     match_step=match_step)
    result = []
    step = _number(match_step, 'match_step', positive=True)
    for design in designs:
        cost = design['cost']
        weighted = _number(cost['metal'], 'metal') * divisor + _number(cost['energy'], 'energy')
        if weighted > numerator:
            continue
        design['cost'] = dict(cost, resource_value=float(weighted / divisor))
        design['caps'] = dict(caps)
        design['strict_caps'] = strict
        design['energy_per_metal'] = float(divisor)
        design['out_of_core'] = (weighted > _number(strict['resource_numerator'], 'strict resource')
                                 or _number(cost['build_work'], 'work') > _number(strict['build_work'], 'strict work'))
        utilization = dict(resource_value=float(weighted / numerator), build_work=float(_number(cost['build_work'], 'work') / work))
        design['utilization'] = utilization
        design['match_group'] = [int((_number(v, k) / step).to_integral_value(rounding=ROUND_CEILING))
                                 for k, v in utilization.items()]
        design['cap_distance'] = max(1-v for v in utilization.values())
        result.append(design)
    return result
