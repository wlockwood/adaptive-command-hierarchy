"""Validate the offline policy reconstruction on every paired full replay, with
negative controls (the other model) to show the check can fail."""
import json, pathlib, sys
sys.path.insert(0, str(pathlib.Path(__file__).parent))
import reconstruct_policy as R

ROOT = R.ROOT
OLD = str(ROOT / 'models/platoon/safe-tempo-review-2026-10-21.json')
NEW = str(ROOT / 'models/platoon/diverse-review-2026-10-22.json')
G64 = str(ROOT / 'runs/ach-1007/snapshots/seed67-g064/safe-policy.json')
ARMS = {
    '1015 westbound-rocket-screen-31 initializer': ('runs/ach-1015/replays/initializer', OLD),
    '1015 westbound-rocket-screen-31 selected': ('runs/ach-1015/replays/selected', NEW),
    '1012 moderate-7 baseline (ach-1006 capture)': ('runs/ach-1006/participation1008/moderate7', OLD),
    '1012 moderate-7 candidate-g64': ('runs/ach-1012/replay-review/candidate7', G64),
    '1012 moderate-19 baseline': ('runs/ach-1012/replay-review/baseline19', OLD),
    '1012 moderate-19 candidate-g64': ('runs/ach-1012/replay-review/candidate19', G64),
}
CONTROLS = {
    'control: selected model on initializer replay': ('runs/ach-1015/replays/initializer', NEW),
    'control: initializer model on selected replay': ('runs/ach-1015/replays/selected', OLD),
    'control: g64 model on moderate-19 baseline replay': ('runs/ach-1012/replay-review/baseline19', G64),
}
summary = {}
for title, group in (('ARMS', ARMS), ('CONTROLS', CONTROLS)):
    print('==', title)
    for name, (d, m) in group.items():
        res = R.run(str(ROOT / d), m)
        free = [x for x in res if all(x['mask'])]
        bad = [x for x in free if x['choice'] != x['logged_plan']]
        switches = [x for x in free if x['ctx_plan'] is not None and x['logged_plan'] != x['ctx_plan']]
        repro = [x for x in switches if x['choice'] == x['logged_plan']]
        print(f'{name}: decision ticks {len(res)}, unmasked {len(free)}, mismatches {len(bad)}, '
              f'plan switches {len(switches)} reproduced {len(repro)}; first mismatch ticks {[x["tick"] for x in bad[:5]]}')
        summary[name] = dict(decisions=len(res), unmasked=len(free), mismatches=len(bad), switches=len(switches), reproduced=len(repro))
json.dump(summary, open(pathlib.Path(__file__).parent / 'validation.json', 'w'), indent=1)
