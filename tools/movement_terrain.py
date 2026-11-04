"""Portable binary slope masks from pinned BAR ground movement classes.

The height grid contains nodes; each output cell spans four adjacent nodes.
This conservative corner-gradient approximation does not model Recoil's terrain
resampling, slope speed changes, water rules, footprint clearance, or blockers.
"""
import json
import math
from pathlib import Path


def _number(value, label):
    if isinstance(value, bool) or not isinstance(value, (int, float)) or not math.isfinite(value):
        raise ValueError(f'{label} must be a finite number')
    return value


def _profile(profile, label):
    if not isinstance(profile, dict):
        raise ValueError(f'{label} must be a movement profile')
    scalar = _number(profile.get('maxslope_scalar'), f'{label}.maxslope_scalar')
    if not 0 <= scalar <= 1:
        raise ValueError(f'{label}.maxslope_scalar must be in [0, 1]')
    return scalar


def load_profiles(path=None):
    """Load self-contained, uppercase-keyed class records; no BAR checkout needed."""
    source = Path(path) if path is not None else Path(__file__).parent / 'fixtures' / 'bar-ground-movement-v1.json'
    with source.open(encoding='utf-8') as stream:
        fixture = json.load(stream)
    if fixture.get('schema_version') != 1 or not isinstance(fixture.get('profiles'), dict):
        raise ValueError('unsupported movement profile fixture')
    result = {}
    for label, profile in fixture['profiles'].items():
        if not isinstance(label, str) or not label or label.upper() in result:
            raise ValueError('movement classes must have unique nonempty names')
        _profile(profile, label)
        result[label.upper()] = profile
    return result


def passability_from_height(heights, classes, profiles=None):
    """Return MovementLayer JSON records preserving the requested class labels.

    Input must be a finite, zero-origin node grid with positive physical spacing.
    Unknown classes are rejected rather than inferred from prefixes or unit stats.
    """
    if not isinstance(heights, dict):
        raise ValueError('heights must be a node grid')
    cols, rows = heights.get('cols'), heights.get('rows')
    if any(isinstance(v, bool) or not isinstance(v, int) or v < 2 for v in (cols, rows)):
        raise ValueError('height cols and rows must be integers at least 2')
    for key in ('origin_x', 'origin_z'):
        if _number(heights.get(key), key) != 0:
            raise ValueError('height node grid origin must be zero')
    step_x = _number(heights.get('step_x'), 'step_x')
    step_z = _number(heights.get('step_z'), 'step_z')
    if step_x <= 0 or step_z <= 0:
        raise ValueError('height grid spacing must be positive')
    values = heights.get('values')
    if not isinstance(values, (list, tuple)) or len(values) != cols * rows:
        raise ValueError('height values must match node grid dimensions')
    for value in values:
        _number(value, 'height')
    if isinstance(classes, str):
        raise ValueError('classes must be a collection of class labels')
    profiles = load_profiles() if profiles is None else profiles
    normalized = {label.upper(): profile for label, profile in profiles.items()}
    requested = []
    for label in classes:
        if not isinstance(label, str) or label.upper() not in normalized:
            raise ValueError(f'unknown ground movement class: {label!r}')
        requested.append((label, _profile(normalized[label.upper()], label)))
    requested.sort(key=lambda item: item[0])
    slopes = []
    for z in range(rows - 1):
        for x in range(cols - 1):
            a, b = values[z * cols + x:z * cols + x + 2]
            c, d = values[(z + 1) * cols + x:(z + 1) * cols + x + 2]
            gx = max(abs(b - a), abs(d - c)) / step_x
            gz = max(abs(c - a), abs(d - b)) / step_z
            # Largest of the four corner gradients, expressed as 1-cos(angle).
            slopes.append(1 - 1 / math.hypot(1, gx, gz))
    return [dict(movement_class=label, cols=cols - 1, rows=rows - 1,
                 cell_size_x=step_x, cell_size_z=step_z,
                 passable=[slope <= limit for slope in slopes])
            for label, limit in requested]
