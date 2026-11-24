"""Typed consumption checks for opening actors serialized through f32 JSON values."""
import copy
import math
import struct


def _bits(value):
    if type(value) not in (int, float) or not math.isfinite(value):
        raise ValueError('actor parameter must be a finite number')
    try:
        return struct.pack('<f', value)
    except (OverflowError, struct.error) as error:
        raise ValueError('actor parameter exceeds finite f32') from error


def normalize_consumed_actor_parameters(expected, actual):
    """Normalize only proved-equal DensePolicy f32 parameters for strict comparison.

    Callers must still run their complete consumed-config validator on the
    returned copy. No metadata, other scalar, asset path or policy row is
    normalized. Native JSON Value serialization can widen an f32 to f64;
    different decimal strings can therefore identify exactly the same bits.
    """
    result = copy.deepcopy(actual)
    paths = [('investment_policy',), ('investment_policy_per_side', 0),
             ('investment_policy_per_side', 1)]
    for path in paths:
        wanted = expected
        try:
            for part in path:
                wanted = wanted[part]
        except (KeyError, IndexError, TypeError):
            continue  # The complete caller validator handles absent/default fields.
        if wanted is None:
            continue
        if isinstance(wanted, dict) and wanted.get('model') is None:
            continue  # Teacher configuration can legitimately omit its optional actor.
        try:
            consumed = result
            for part in path:
                consumed = consumed[part]
            before = wanted['model']['parameters']
            after = consumed['model']['parameters']
        except (KeyError, IndexError, TypeError) as error:
            raise ValueError('consumed actor/model parameters missing') from error
        if not isinstance(before, list) or not isinstance(after, list) or len(before) != len(after):
            raise ValueError('consumed actor parameter count differs')
        for index, (a, b) in enumerate(zip(before, after)):
            if _bits(a) != _bits(b):
                raise ValueError('consumed actor f32 parameter drift at ' + str(path) + '[' + str(index) + ']')
        consumed['model']['parameters'] = list(before)
    return result
