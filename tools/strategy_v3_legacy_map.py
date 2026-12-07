"""Conservative identification of legacy map fixtures by their dimensions."""
import math


def dimensions(value):
    if not isinstance(value, dict) or not all(key in value for key in ('map_size', 'metal_spots', 'terrain')):
        return None
    if not isinstance(value['metal_spots'], list) or not isinstance(value['terrain'], dict):
        raise ValueError('invalid legacy map structure')
    size = value['map_size']
    if isinstance(size, list) and len(size) == 2:
        width, depth = size
    elif isinstance(size, dict) and 'x' in size and 'z' in size:
        width, depth = size['x'], size['z']
    else:
        raise ValueError('invalid legacy map dimensions')
    if any(type(x) not in (int, float) or not math.isfinite(x) or x <= 0 for x in (width, depth)):
        raise ValueError('invalid legacy map dimensions')
    return width, depth


def find_matching_dimensions(value, target_dimensions):
    """Return matching dimensions; callers must resolve their full geometry."""
    found = set(); stack = [value]
    while stack:
        item = stack.pop()
        if isinstance(item, dict):
            size = dimensions(item)
            if size in target_dimensions:
                found.add(size)
            stack.extend(item.values())
        elif isinstance(item, list):
            stack.extend(item)
    return found
