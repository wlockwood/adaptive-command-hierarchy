"""ACH-1018 plan-selection remediation: DAgger distillation of hindsight-best plans.

Why: the qualified warm start was built from a Direct-teacher imitation and its Pincer logit sits
~2.3 below Direct on average, so neither a sigma=0.01 ES step nor any other tiny perturbation can
ever select Pincer. This fits the same 43-input/hidden-8/4-action network to per-scenario
hindsight labels from the TRAINING partition only (arm per scenario = best of W, scripted
Coordinated, Direct, Pincer under W's per-case loss caps), with W-regularisation and DAgger rollouts.
Selection uses only the DEV partition. R2 is never read.
"""
import json, sys, time
from pathlib import Path
import numpy as np
sys.path.insert(0, str(Path(__file__).parent))
import evalkit as E

OUT = Path(__file__).parent / 'distill'
OUT.mkdir(exist_ok=True)
H = 8
TRAIN_PARTS = ['d2_train', 'guard_train']
DEV_PARTS = ['d2_dev', 'guard_dev']
ALL = E.cells(TRAIN_PARTS + DEV_PARTS)
TRAIN = [c for c in ALL if c[0] in TRAIN_PARTS]
DEV = [c for c in ALL if c[0] in DEV_PARTS]
dl = {E.case_name(p, s): E.deadline_of(p) for _, p, s in ALL}
W = json.loads(E.W_PATH.read_text(encoding='utf-8'))
W_PARAMS = np.array(W['parameters'], dtype=np.float64)


def unpack(p):
    o = 0
    W1 = np.zeros((H, 43)); b1 = np.zeros(H)
    for h in range(H):
        b1[h] = p[o]; o += 1
        W1[h] = p[o:o + 43]; o += 43
    W2 = np.zeros((4, H)); b2 = np.zeros(4)
    for k in range(4):
        b2[k] = p[o]; o += 1
        W2[k] = p[o:o + H]; o += H
    return W1, b1, W2, b2


def pack(W1, b1, W2, b2):
    out = []
    for h in range(H):
        out.append(b1[h]); out.extend(W1[h])
    for k in range(4):
        out.append(b2[k]); out.extend(W2[k])
    return np.array(out)


def forward(p, X):
    W1, b1, W2, b2 = unpack(p)
    hid = np.tanh(X @ W1.T + b1)
    return hid @ W2.T + b2, hid


def collect(dest):
    rows = []
    for line in open(dest / 'decisions.jsonl', encoding='utf-8'):
        d = json.loads(line)
        if d['side'] != 0:
            continue
        for e in d['events']:
            if e['event'] == 'platoon_policy':
                t = json.loads(e['detail'])
                rows.append(dict(tick=t['tick'], x=t['inputs'], mask=t['mask'], teacher=t['teacher_action']))
    return rows


def rollouts(model_path, cells):
    jobs = [dict(model=model_path, path=p, seed=s, partition=part, trace=True, collect=collect) for part, p, s in cells]
    return E.run_jobs(jobs, workers=12)


def family(case):
    return case.rsplit('-', 1)[0]


def choose_labels(base, caps):
    """Per training family: best of W / coordinated / direct / pincer under W caps (all seeds pass)."""
    labels = {}
    fams = sorted({family(E.case_name(p, s)) for _, p, s in TRAIN})
    for fam in fams:
        cases = [E.case_name(p, s) for _, p, s in TRAIN if family(E.case_name(p, s)) == fam]
        mission = next(r['mission'] for r in base['W'] if r['case'] == cases[0])
        if mission != 'raid':
            labels[fam] = 'W'
            continue
        score = {}
        for arm in ('W', 'coordinated', 'direct', 'pincer'):
            rows = {r['case']: r for r in base[arm]}
            ok = all(E.gates_ok(rows[c], dl[c]) and rows[c]['losses'] <= max(caps[c], 0) for c in cases)
            if arm == 'W':
                wcase_ok = [E.gates_ok(rows[c], dl[c]) for c in cases]
                ok = all(wcase_ok) and ok
            if ok:
                score[arm] = sum(rows[c]['tick'] for c in cases)
        if 'W' not in score:
            # W fails here: pick the best passing arm, else keep W
            labels[fam] = min(score, key=score.get) if score else 'W'
        else:
            labels[fam] = min(score, key=lambda a: (score[a], a != 'W'))
    return labels


def make_dataset(roll_rows, labels):
    X, Y, M, Wt = [], [], [], []
    for row in roll_rows:
        fam = family(row['case'])
        arm = labels[fam]
        dec = [d for d in row['decisions'] if all(d['mask'])]
        for d in dec:
            x = np.array(d['x'], dtype=np.float64)
            if arm == 'W':
                lg, _ = forward(W_PARAMS, x[None])
                y = int(lg[0].argmax())
            elif arm == 'direct':
                y = 0
            elif arm == 'pincer':
                y = 2
            else:
                y = int(d['teacher'])
            X.append(x); Y.append(y); Wt.append(1.0 / max(len(dec), 1))
    return np.array(X), np.array(Y), np.array(Wt)


def train(X, Y, Wt, init, steps=3000, lam=1e-3, lr=5e-3, seed=0):
    p = init.copy()
    m = np.zeros_like(p); v = np.zeros_like(p)
    n = len(X)
    Wn = Wt / Wt.sum()
    onehot = np.eye(4)[Y]
    for t in range(1, steps + 1):
        W1, b1, W2, b2 = unpack(p)
        hid = np.tanh(X @ W1.T + b1)
        lg = hid @ W2.T + b2
        lg -= lg.max(1, keepdims=True)
        pr = np.exp(lg); pr /= pr.sum(1, keepdims=True)
        d_lg = (pr - onehot) * Wn[:, None]
        gW2 = d_lg.T @ hid; gb2 = d_lg.sum(0)
        d_hid = (d_lg @ W2) * (1 - hid ** 2)
        gW1 = d_hid.T @ X; gb1 = d_hid.sum(0)
        g = pack(gW1, gb1, gW2, gb2) + 2 * lam * (p - init)
        m = 0.9 * m + 0.1 * g; v = 0.999 * v + 0.001 * g * g
        p = p - lr * (m / (1 - 0.9 ** t)) / (np.sqrt(v / (1 - 0.999 ** t)) + 1e-8)
    lg, _ = forward(p, X)
    acc = (lg.argmax(1) == Y).mean()
    ce = float(-np.log(np.exp(lg - lg.max(1, keepdims=True))[np.arange(n), Y] / np.exp(lg - lg.max(1, keepdims=True)).sum(1) + 1e-12) @ Wn)
    return p, acc, ce


def save_model(params, path):
    m = dict(W)
    m['parameters'] = [float(np.float32(x)) for x in params]
    Path(path).write_text(json.dumps(m), encoding='utf-8')


def run_dagger(lam, rounds, labels, tag):
    agg_rows, cur, out = [], E.W_PATH, []
    for rnd in range(rounds):
        agg_rows += rollouts(cur, TRAIN)
        X, Y, Wt = make_dataset(agg_rows, labels)
        p, acc, ce = train(X, Y, Wt, W_PARAMS, lam=lam)
        path = OUT / f'student_{tag}_r{rnd}.json'
        save_model(p, path)
        out.append(path)
        cur = path
        print(f'  lam {lam:g} round {rnd}: rows {len(X)} acc {acc:.3f}', flush=True)
    return out


if __name__ == '__main__':
    t0 = time.monotonic()
    base = json.load(open(Path(__file__).parent / 'phase1' / 'baselines.json'))
    caps = {r['case']: r['losses'] for r in base['W']}
    labels = choose_labels(base, caps)
    json.dump(labels, open(OUT / 'labels.json', 'w'), indent=1)
    students = []
    for lam in (1e-3, 1e-2, 1e-1, 1.0, 10.0):
        students += run_dagger(lam, 4, labels, f'lam{lam:g}')
    result = {}
    for path in students:
        rows = E.run_jobs([dict(model=path, path=pp, seed=s, partition=part) for part, pp, s in ALL])
        trk = E.constraint_key([r for r in rows if r['partition'] in TRAIN_PARTS], caps, dl)
        dvk = E.constraint_key([r for r in rows if r['partition'] in DEV_PARTS], caps, dl)
        result[path.name] = dict(train_key=trk, dev_key=dvk, rows=rows)
        print(path.name.ljust(26), 'train key', trk, 'dev key', dvk, flush=True)
    json.dump(result, open(OUT / 'student_eval_sweep.json', 'w'))
    print('seconds', round(time.monotonic() - t0))
