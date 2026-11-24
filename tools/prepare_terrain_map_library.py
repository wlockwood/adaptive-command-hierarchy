"""Generate the independent authored terrain-map library; runs no battles."""
import hashlib
import json
import math
from pathlib import Path

import movement_terrain

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / 'terrain-map-library/maps'
WIDTH, DEPTH, STEP = 6144, 3072, 64
CLASSES = ('BOT', 'bot2', 'bot3', 'sbot2', 'tank2', 'tank3')
NAMES = ('open', 'isthmus', 'hills', 'valley', 'ridge-pass', 'plateau', 'choke-narrow', 'choke-wide')


def elevation(name, x, z):
    if name == 'open':
        return 64.0
    if name == 'isthmus':
        # Two land masses joined by a central neck, water to north and south.
        half_width = 448 + 1088 * min(1, abs(x - 3072) / 2048)
        return round(max(-96, min(96, (half_width - abs(z - 1536)) * .5)), 3)
    if name == 'hills':
        return round(32 + sum(180 * math.exp(-((x-hx)**2 + (z-hz)**2) / (2 * 400**2))
                              for hx, hz in ((1536, 768), (3072, 2048), (4608, 768))), 3)
    if name == 'valley':
        return round(32 + 160 * (1 - math.exp(-((z - 1536) / 600)**2)), 3)
    if name == 'plateau':
        # Broad flat summit with a graded approach from the west.
        ramp = max(0, min(1, (x - 2048) / 768))
        edge = max(0, min(1, (z - 512) / 512, (2560 - z) / 512))
        return round(32 + 192 * ramp * edge, 3)
    if name in ('choke-narrow', 'choke-wide'):
        low, high = (1472, 1536) if name == 'choke-narrow' else (512, 2560)
        # Alternating steep nodes make the entire barrier impassable, not a
        # walkable flat summit. Its gap is flat and has exact grid-cell width.
        if 2816 <= x <= 3328 and not low <= z <= high:
            return 512.0 if (int(x / STEP) % 2) else 32.0
        return 32.0
    if name == 'ridge-pass':
        ridge = math.exp(-((x - 3072) / 200)**2)
        pass_gap = 1 - math.exp(-((z - 1536) / 280)**4)
        return round(32 + 320 * ridge * pass_gap, 3)
    raise ValueError(name)


def create(name):
    cols, rows = WIDTH // STEP + 1, DEPTH // STEP + 1
    grid = {'cols': cols, 'rows': rows, 'origin_x': 0, 'origin_z': 0,
            'step_x': STEP, 'step_z': STEP,
            'values': [elevation(name, x * STEP, z * STEP) for z in range(rows) for x in range(cols)]}
    classes = CLASSES + (('htank4',) if name in ('plateau', 'choke-narrow', 'choke-wide') else ())
    masks = movement_terrain.passability_from_height(grid, classes)
    # Ground-only approximation: conservatively block any cell touching water.
    if name == 'isthmus':
        for layer in masks:
            for z in range(rows - 1):
                for x in range(cols - 1):
                    if min(grid['values'][(z + dz) * cols + x + dx]
                           for dz in (0, 1) for dx in (0, 1)) <= 0:
                        layer['passable'][z * (cols - 1) + x] = False
    result = {'source_version': 1, 'map_name': f'ACH authored terrain library: {name}',
              'width': WIDTH, 'depth': DEPTH, 'water_level': 0, 'heights': grid,
              'passability': masks, 'metal_nodes': [], 'continuous_metal': None,
              'geothermal_nodes': [], 'static_blockers': [], 'wind_min': 0, 'wind_max': 0, 'tidal': 0}
    raw = json.dumps(result, sort_keys=True, separators=(',', ':')).encode()
    result['content_hash'] = 'authored-sha256:' + hashlib.sha256(raw).hexdigest()
    return result


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    for name in NAMES:
        path = OUT / f'{name}.json'
        if path.exists():
            raise FileExistsError(f'Refusing to overwrite {path}')
    for name in NAMES:
        (OUT / f'{name}.json').write_text(json.dumps(create(name), separators=(',', ':')) + '\n', encoding='utf-8')


if __name__ == '__main__':
    main()


