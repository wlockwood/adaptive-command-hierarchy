"""Participation / spacing / witness checks from a full replay.json (no projectile attribution).

participation: units with a living enemy inside their own weapon range for >=1 frame but zero shots.
spacing:       minimum live own-combat center spacing and pair-frames below 48 / 96.
witness:       at the tick the enemy factory's health reaches zero, is any live own combat unit
               within its catalog sight of the factory (event-time LOS proxy)?
"""
import itertools, json, math, sys
from pathlib import Path

import sys
sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from _ach_paths import code_root
ROOT = code_root(__file__)
CAT = json.loads((ROOT / 'examples/bar-headroom-platoons/inputs/catalog.json').read_text(encoding='utf-8'))['unit_catalog']


def analyze(replay_path):
    r = json.loads(Path(replay_path).read_text(encoding='utf-8'))
    frames = r['frames']
    shots, opportunity, first_seen = {}, {}, {}
    min_spacing, below48, below96 = (10 ** 9, None), 0, 0
    witness = None
    prev_factory_alive = True
    last_factory = None
    for f in frames:
        t = f['tick']
        units = f['referee']['units']
        own = [u for u in units if u['side'] == 0 and u['health'] > 0 and u['role'] == 'combat']
        enemy = [u for u in units if u['side'] == 1 and u['health'] > 0]
        for u in units:
            if u['side'] == 0 and u['role'] == 'combat':
                shots[u['id']] = max(shots.get(u['id'], 0), sum(u.get('shots_fired', [])))
                first_seen.setdefault(u['id'], u['definition'])
        for u in own:
            for e in enemy:
                if math.hypot(u['position']['x'] - e['position']['x'], u['position']['z'] - e['position']['z']) <= u['range']:
                    opportunity[u['id']] = opportunity.get(u['id'], 0) + 1
                    break
        for a, b in itertools.combinations([u for u in own if u['definition'] != 'armflea'], 2):
            d = math.hypot(a['position']['x'] - b['position']['x'], a['position']['z'] - b['position']['z'])
            if d < min_spacing[0]:
                min_spacing = (d, t)
            below48 += d < 48
            below96 += d < 96
        factory = [u for u in units if u['side'] == 1 and u['definition'] == 'armlab']
        alive = bool(factory) and factory[0]['health'] > 0
        if factory:
            last_factory = factory[0]['position']
        if prev_factory_alive and not alive and witness is None:
            fp = last_factory
            near = [(u['definition'], round(math.hypot(u['position']['x'] - fp['x'], u['position']['z'] - fp['z']), 1),
                     CAT[u['definition']]['sight_distance']) for u in own]
            witness = dict(tick=t, any_in_sight=any(d <= s for _, d, s in near), units=near)
        prev_factory_alive = alive
    zero_shot = [(first_seen[i], opportunity[i]) for i in opportunity if shots.get(i, 0) == 0]
    return dict(final_tick=r['final_tick'], min_spacing=[round(min_spacing[0], 1), min_spacing[1]],
                pair_frames_below_48=below48, pair_frames_below_96=below96,
                zero_shot_units_with_opportunity=zero_shot, witness=witness,
                units_total=len(first_seen), units_never_in_range=len([i for i in first_seen if i not in opportunity]))


if __name__ == '__main__':
    print(json.dumps(analyze(sys.argv[1]), indent=1))
