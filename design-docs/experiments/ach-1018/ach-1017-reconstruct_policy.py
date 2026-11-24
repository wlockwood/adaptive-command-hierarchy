"""ACH-1017: offline reconstruction of the shared platoon policy's inputs and logits
from already-captured full replays. No native episode is run.

Inputs: replay.json (referee + side-0 actor frames, decisions), the two saved models,
the tracked catalog. The reconstruction is validated by reproducing the logged plan
sequence (teacher-forced on the logged plan/stage context) before any margin is used.
"""
import json, math, sys, pathlib

import sys
sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[1]))
from _ach_paths import code_root
ROOT = code_root(__file__)
CAT = json.load(open(ROOT / 'examples/bar-diverse-platoons/inputs/catalog.json'))['unit_catalog']
MODELS = {
    'initializer': json.load(open(ROOT / 'models/platoon/safe-tempo-review-2026-10-21.json')),
    'selected': json.load(open(ROOT / 'models/platoon/diverse-review-2026-10-22.json')),
}
INPUTS = MODELS['selected']['input_names']
PLANS = ['direct', 'screen', 'pincer', 'regroup']
STAGES = ['approach', 'staging', 'commit', 'screen', 'engaged', 'assemble', 'assembled', 'withdraw', 'expired']


def prof(defn):
    u = CAT[defn]
    s = u['simulation']
    return dict(range=max([w['range'] for w in s['weapons']], default=0.0), speed=s['max_speed'])


def logits(model, x):
    H = model['hidden']; p = model['parameters']; n = len(x); off = 0; hid = []
    for _ in range(H):
        v = p[off]; off += 1
        for i in range(n):
            v += p[off] * x[i]; off += 1
        hid.append(math.tanh(v))
    out = []
    for _ in range(4):
        v = p[off]; off += 1
        for h in range(H):
            v += p[off] * hid[h]; off += 1
        out.append(v)
    return out


def frac(a, b):
    return min(1.0, max(0.0, a / max(b, 1.0)))


def live_ids(units):
    return {u['id'] for u in units if u['active'] and u['health'] > 0}


def features(tick, mission, units, contacts, squads, quality, ctx, map_size):
    x = [0.0] * 43
    x[4] = 1.0  # raid
    x[5] = 1.0  # preserve
    live = [u for u in units if u['active'] and u['health'] > 0 and u['role'] == 'combat']
    cur = [c for c in contacts if c['visibility'] in ('line_of_sight', 'radar', 'sonar')]
    profs = [prof(c['identity']) for c in cur if c.get('identity') in CAT]
    x[8] = frac(len(live), 16)
    x[9] = frac(len(cur), 16)
    x[10] = frac(len(cur) - len(profs), len(cur))
    x[11] = frac(sum(u['health'] for u in live), sum(u['max_health'] for u in live))
    ranges = [prof(u['definition'])['range'] for u in live]
    speeds = [prof(u['definition'])['speed'] for u in live]
    x[12] = frac(min(ranges) if ranges else 0.0, 512)
    x[13] = frac(max(ranges, default=0.0), 512)
    x[14] = frac(max([p['range'] for p in profs], default=0.0), 512)
    x[15] = frac(len(profs), len(cur))
    x[16] = frac(sum(speeds) / max(len(live), 1), 100)
    x[17] = frac(sum(p['speed'] for p in profs) / max(len(profs), 1), 100)
    alive = live_ids(units)
    x[18] = frac(sum(1 for ids in squads.values() if any(i in alive for i in ids)), 8)
    if live:
        cx = sum(u['position']['x'] for u in live) / len(live)
        cz = sum(u['position']['z'] for u in live) / len(live)
    else:
        cx, cz = mission['region']['center']['x'], mission['region']['center']['z']
    diag = max(math.hypot(map_size['x'], map_size['z']), 1.0)
    x[19] = frac(math.hypot(cx - mission['region']['center']['x'], cz - mission['region']['center']['z']), diag)
    x[20] = frac(math.hypot(cx - mission['rally']['x'], cz - mission['rally']['z']), diag)
    x[24] = frac(mission['deadline'] - tick, mission['deadline'] - mission['issued'])
    plan, pstart, stage, sstart = ctx
    if plan is not None:
        x[25 + plan] = 1.0
        x[29] = frac(tick - pstart, 300)
        x[42] = frac(pstart + 60 - tick, 60)
    x[30] = min(1.0, max(0.0, quality))
    reach = max(ranges + [64.0])
    x[31] = frac(sum(1 for u in live if math.hypot(u['position']['x'] - cx, u['position']['z'] - cz) <= reach), len(live))
    if stage is not None:
        x[32 + stage] = 1.0
        x[41] = frac(tick - sstart, 300)
    return x


def run(arm_dir, model_key, model=None):
    r = json.load(open(pathlib.Path(arm_dir) / 'replay.json'))
    rows = [d for d in r['decisions'] if d['side'] == 0]
    mission = rows[0]['mission']
    squads = {}
    for o in rows[0]['ownership']:
        if int(o['owner']) in (11, 12, 13, 14):
            squads.setdefault(int(o['owner']) - 10, []).append(o['unit'])
    events = []
    for d in rows:
        for e in d['events']:
            if e['event'] == 'platoon_plan':
                det = json.loads(e['detail'])
                started = det['started']
                sstarted = det['stage_started']
                started = started if isinstance(started, int) else started.get('0', started)
                sstarted = sstarted if isinstance(sstarted, int) else sstarted.get('0', sstarted)
                events.append((d['tick'], PLANS.index(det['plan']), started, STAGES.index(det['stage']), sstarted))
    exec_q = [(d['tick'], sum(s['quality'] for s in d['squads']) / len(d['squads'])) for d in rows if d['squads']]
    out = []
    model = model or (json.load(open(model_key)) if model_key.endswith('.json') else MODELS[model_key])
    ei = 0; qi = 0
    ctx = (None, 0, None, 0); q = 0.0
    for f in r['frames']:
        t = f['tick']
        while ei < len(events) and events[ei][0] < t:
            _, p, ps, s, ss = events[ei]; ctx = (p, ps, s, ss); ei += 1
        while qi < len(exec_q) and exec_q[qi][0] < t:
            q = exec_q[qi][1]; qi += 1
        if t % 6 != 0:
            continue
        a = f['actors'][0]
        x = features(t, mission, a['units'], a['contacts'], squads, q, ctx, r['map_size'])
        lg = logits(model, x)
        plan, pstart = ctx[0], ctx[1]
        mask = [True] * 4
        if plan is not None and t < pstart + 60:
            mask = [i == plan for i in range(4)]
        choice = max((i for i in range(4) if mask[i]), key=lambda i: (lg[i], -i))
        after = None
        for ev in events:
            if ev[0] <= t:
                after = ev[1]
        out.append(dict(tick=t, ctx_plan=plan, ctx_stage=ctx[2], mask=mask, logits=lg, choice=choice,
                        logged_plan=after, x=x, quality=q))
    return out


if __name__ == '__main__':
    arm_dir, model_key = sys.argv[1], sys.argv[2]
    res = run(arm_dir, model_key)
    free = [d for d in res if all(d['mask'])]
    bad = [d for d in free if d['choice'] != d['logged_plan']]
    print(arm_dir, model_key, 'decision ticks', len(res), 'unmasked', len(free), 'mismatch', len(bad))
    for d in bad[:10]:
        print('  mismatch', d['tick'], 'ctx', d['ctx_plan'], d['ctx_stage'], 'choice', d['choice'], 'logged',
              d['logged_plan'], [round(v, 3) for v in d['logits']], 'q', d['quality'])
