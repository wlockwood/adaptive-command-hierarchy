"""Plan-switch table with reconstructed logit margins for every paired full replay."""
import sys, statistics, pathlib
sys.path.insert(0, str(pathlib.Path(__file__).parent))
import reconstruct_policy as R

ROOT = R.ROOT
OLD = str(ROOT / 'models/platoon/safe-tempo-review-2026-10-21.json')
NEW = str(ROOT / 'models/platoon/diverse-review-2026-10-22.json')
G64 = str(ROOT / 'runs/ach-1007/snapshots/seed67-g064/safe-policy.json')
ARMS = [
    ('wb31 initializer', 'runs/ach-1015/replays/initializer', OLD),
    ('wb31 selected', 'runs/ach-1015/replays/selected', NEW),
    ('moderate7 baseline', 'runs/ach-1006/participation1008/moderate7', OLD),
    ('moderate7 g64', 'runs/ach-1012/replay-review/candidate7', G64),
    ('moderate19 baseline', 'runs/ach-1012/replay-review/baseline19', OLD),
    ('moderate19 g64', 'runs/ach-1012/replay-review/candidate19', G64),
]
PL = ['direct', 'screen', 'pincer', 'regroup']
for name, d, m in ARMS:
    res = R.run(str(ROOT / d), m)
    print('==', name)
    for i, x in enumerate(res):
        if x['ctx_plan'] is not None and all(x['mask']) and x['logged_plan'] != x['ctx_plan']:
            p = res[i - 1]
            print(f"  t{x['tick']}: {PL[x['ctx_plan']]}->{PL[x['logged_plan']]} stage-before={R.STAGES[x['ctx_stage']]} "
                  f"gap(screen-direct) prev {p['logits'][1]-p['logits'][0]:+.3f} now {x['logits'][1]-x['logits'][0]:+.3f} "
                  f"quality={x['quality']:.2f}")
    free = [x for x in res if all(x['mask'])]
    gaps = [abs(x['logits'][1] - x['logits'][0]) for x in free if x['ctx_plan'] == 0]
    print(f"  Direct-plan unmasked decisions {len(gaps)}: |screen-direct|<0.05 in {sum(g < 0.05 for g in gaps)}; "
          f"pincer/regroup chosen {sum(1 for x in free if x['choice'] in (2, 3))}")
