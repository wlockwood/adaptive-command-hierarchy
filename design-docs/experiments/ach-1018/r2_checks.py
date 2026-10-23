"""Full captures (12 total: W, S, P on four R2 cells) for participation / spacing / witness checks."""
import json, shutil, subprocess, sys
from pathlib import Path
sys.path.insert(0, str(Path(__file__).parent))
import evalkit as E, checks
r2 = {E.case_name(p, s): (p, s) for _, p, s in E.cells(['r2'])}
cells = ['raid-twin-rocket-lateral-north-409', 'raid-artillery-visible-start-409', 'raid-dual-guard-moderate-409', 'raid-split-start-lag-long-401']
arms = {'W': E.W_PATH, 'S': E.S_PATH, 'P': Path(__file__).parent / 'P.json'}
out = {}
for c in cells:
    p, s = r2[c]
    for arm, model in arms.items():
        dest = E.SCRATCH / f'cap-{arm}-{c}'
        shutil.rmtree(dest, ignore_errors=True)
        proc = subprocess.run([str(E.RUNNER), '--scenario', str(p), '--seed', str(s), '--platoon-model', str(model), '--learner-side', '0', '--evidence', 'full', '--out', str(dest)], cwd=E.ROOT, capture_output=True, text=True)
        assert proc.returncode == 0, proc.stderr[-300:]
        summ = json.loads((dest / 'summary.json').read_text())
        own = next(o for o in summ['outcomes'] if o['side'] == 0)
        res = checks.analyze(dest / 'replay.json')
        res.update(goal=own['success'], actor=own['actor_status'], losses=own['losses'], ticks=summ['ticks'])
        out[f'{arm}|{c}'] = res
        shutil.rmtree(dest, ignore_errors=True)
        w = res['witness']
        print(arm, c[:40].ljust(40), 'ticks', res['ticks'], 'L', res['losses'], 'actor', res['actor'], 'minsp', res['min_spacing'][0], 'pf<48', res['pair_frames_below_48'], 'pf<96', res['pair_frames_below_96'],
              'zero-shot', res['zero_shot_units_with_opportunity'], 'never-in-range', res['units_never_in_range'], 'witness', (w['any_in_sight'], [(d, x) for d, x, _ in w['units']][:6]) if w else None)
json.dump(out, open(Path(__file__).parent / 'r2' / 'checks.json', 'w'), indent=1)
