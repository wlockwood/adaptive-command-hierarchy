"""Matched fixed-posture preference loss on identity-control observations.

Scores are ordered baseline, expand, reinforce, pressure. The baseline policy
and a fixed-posture arm can name the same action at a poll; that comparison
has no identifiable action preference and is excluded at that poll.
Terminal outcomes provide an off-policy preference proxy, not individual
action values. This initial workflow deliberately requires 16 balanced cases.
"""
import numpy as np

from tools import ach_multiregime_fit as base


def current_indices(hidden):
    rows = 4 if hidden == 0 else hidden
    return np.array([row * 26 + 18 + column for row in range(rows) for column in range(4)])


def initialize(hidden, seed):
    model = base.initialize(hidden, seed)
    model[current_indices(hidden)] = 0.0
    return model


def pairs(data):
    x, mask, scores, weight = (data[k] for k in ('x', 'mask', 'scores', 'weight'))
    n = len(x)
    if (x.shape != (n, 25) or mask.shape != (n, 4) or scores.shape != (n, 4)
            or weight.shape != (n,) or not np.isfinite(x).all() or not np.isfinite(scores).all()
            or not np.isfinite(weight).all() or np.any(weight < 0)
            or not np.all((x[:, 21:25] == 0) | (x[:, 21:25] == 1))
            or not np.all(x[:, 21:25].sum(axis=1) == 1)):
        raise ValueError('invalid matched observations')
    actions = np.column_stack((np.argmax(x[:, 21:25], axis=1), np.tile([0, 1, 2], (n, 1))))
    if mask.dtype != np.bool_ or not np.all(mask[np.arange(n), actions[:, 0]]):
        raise ValueError('baseline action must be legal in a boolean mask')
    rows, left, right, margins = [], [], [], []
    for a in range(4):
        for b in range(a + 1, 4):
            aa, bb = actions[:, a], actions[:, b]
            eligible = (aa != bb) & mask[np.arange(n), aa] & mask[np.arange(n), bb]
            ids = np.flatnonzero(eligible)
            rows.extend(ids); left.extend(aa[ids]); right.extend(bb[ids])
            margins.extend(np.tanh((scores[ids, a] - scores[ids, b]) / 10.0))
    if not rows:
        raise ValueError('no comparable legal arms')
    return tuple(np.asarray(v) for v in (rows, left, right, margins))


def pair_count(data):
    return len(pairs(data)[0])


def loss_gradient(model, data):
    rows, left, right, margin = pairs(data)
    x = data['x'].copy(); x[:, 17:21] = 0
    logits = base.logits(model, x)
    difference = (logits[rows, left] - logits[rows, right]) / 4
    target = (1 + margin) / 2
    weight = data['weight'][rows] * np.abs(margin) / 6
    loss = np.sum(weight * (np.logaddexp(0, difference) - target * difference))
    derivative = weight * (1 / (1 + np.exp(-np.clip(difference, -700, 700))) - target) / 4
    dz = np.zeros((len(x), 4))
    np.add.at(dz, (rows, left), derivative); np.add.at(dz, (rows, right), -derivative)
    a = np.column_stack((np.ones(len(x)), x))
    if len(model) == 104:
        gradient = (dz.T @ a).ravel()
    else:
        w = model[:208].reshape(8, 26); v = model[208:].reshape(4, 9)
        h = np.tanh(a @ w.T); ha = np.column_stack((np.ones(len(x)), h))
        gradient = np.concatenate(((((dz @ v[:, 1:]) * (1 - h * h)).T @ a).ravel(), (dz.T @ ha).ravel()))
    return float(loss), gradient


def loss(model, data):
    return loss_gradient(model, data)[0]


def gradient(model, initial, data, l2):
    grad = loss_gradient(model, data)[1] + l2 * (model - initial)
    grad[current_indices(0 if len(model) == 104 else 8)] = 0
    return grad


class Optimizer:
    def __init__(self, data, hidden, seed, l2, learning_rate):
        self.data = data; self.l2 = l2; self.learning_rate = learning_rate
        self.model = initialize(hidden, seed); self.initial = self.model.copy()
        self.m = np.zeros_like(self.model); self.v = np.zeros_like(self.model); self.steps = 0

    def step(self):
        self.steps += 1; step = self.steps
        grad = gradient(self.model, self.initial, self.data, self.l2)
        self.m = 0.9 * self.m + 0.1 * grad; self.v = 0.999 * self.v + 0.001 * grad * grad
        self.model -= self.learning_rate * (self.m / (1 - 0.9 ** step)) / (np.sqrt(self.v / (1 - 0.999 ** step)) + 1e-8)


def fit(data, hidden, seed, epochs, l2, learning_rate):
    optimizer = Optimizer(data, hidden, seed, l2, learning_rate)
    for _ in range(epochs):
        optimizer.step()
    return optimizer.model


def dataset(rows):
    if not rows or any(not examples for _, examples in rows):
        raise ValueError('each matched case needs identity-control free polls')
    x, mask, scores, weights = [], [], [], []
    for _, examples in rows:
        case_x, case_mask, case_scores = [], [], []
        for xx, mm, ss in examples:
            if len(mm) != 4 or any(not isinstance(value, (bool, np.bool_)) for value in mm):
                raise ValueError('action masks must contain four booleans')
            x.append(xx); mask.append(mm); scores.append(ss); weights.append(1 / (len(rows) * len(examples)))
            case_x.append(xx); case_mask.append(mm); case_scores.append(ss)
        pairs({'x': np.asarray(case_x, dtype=float), 'mask': np.asarray(case_mask, dtype=bool),
               'scores': np.asarray(case_scores, dtype=float), 'weight': np.ones(len(examples))})
    return {'x': np.asarray(x, dtype=float), 'mask': np.asarray(mask, dtype=bool),
            'scores': np.asarray(scores, dtype=float), 'weight': np.asarray(weights)}


def cross_validate(rows, hidden, seed, max_epochs, patience, interval=10,
                   l2_values=(0.001, 0.01, 0.05, 0.2), learning_rates=(0.01, 0.03)):
    folds = base.grouped_folds([case for case, _ in rows])
    splits = [(dataset([row for row in rows if row[0]['geometry'] not in fold]),
               dataset([row for row in rows if row[0]['geometry'] in fold])) for fold in folds]
    grid = []
    for l2 in l2_values:
        for rate in learning_rates:
            optimizers = [Optimizer(train, hidden, seed, l2, rate) for train, _ in splits]
            best = float('inf'); chosen = 0; stale = 0; curve = []
            for epoch in range(max_epochs + 1):
                if epoch % interval == 0:
                    values = [loss(opt.model, valid) for opt, (_, valid) in zip(optimizers, splits)]
                    mean = float(np.mean(values)); curve.append({'epoch': epoch, 'fold_losses': values, 'mean_loss': mean})
                    if mean < best - 1e-9:
                        best = mean; chosen = epoch; stale = 0
                    else:
                        stale += interval
                    if stale >= patience:
                        break
                if epoch < max_epochs:
                    for opt in optimizers:
                        opt.step()
            grid.append({'l2': l2, 'learning_rate': rate, 'chosen_epoch': chosen,
                         'stopping_epoch': curve[-1]['epoch'], 'best_loss': best, 'curve': curve})
    selected = min(grid, key=lambda row: row['best_loss'])
    return {'fold_geometries': [sorted(fold) for fold in folds], 'grid': grid,
            'selected': {key: selected[key] for key in ('l2', 'learning_rate', 'chosen_epoch', 'stopping_epoch', 'best_loss')},
            'interior_minimum': 0 < selected['chosen_epoch'] < selected['stopping_epoch'] < max_epochs}
