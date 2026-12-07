"""Six-arm v3 preference math. This module neither loads captures nor trains."""
import math
import numpy as np

INPUTS = 37
ACTIONS = 5
ANCHORS = (21, 22, 23, 36, 24)
CURRENT = (17, 18, 19, 20, 35)


def current_indices(hidden):
    rows = ACTIONS if hidden == 0 else hidden
    return np.asarray([row * (INPUTS + 1) + 1 + column
                       for row in range(rows) for column in CURRENT], dtype=int)


def initialize(hidden, seed):
    if hidden not in (0, 16, 32):
        raise ValueError('unsupported v3 hidden width')
    width = INPUTS + 1
    if hidden == 0:
        weights = np.zeros((ACTIONS, width))
        weights[np.arange(ACTIONS), 1 + np.asarray(ANCHORS)] = 16.
        return weights.ravel()
    weights = np.zeros((hidden, width))
    weights[np.arange(ACTIONS), 1 + np.asarray(ANCHORS)] = 1.
    limit = math.sqrt(6 / (INPUTS + hidden))
    weights[5:, 1:] = np.random.default_rng(seed).uniform(-limit, limit, (hidden - 5, INPUTS))
    output = np.zeros((ACTIONS, hidden + 1))
    output[np.arange(ACTIONS), 1 + np.arange(ACTIONS)] = 16. / math.tanh(1.)
    model = np.concatenate((weights.ravel(), output.ravel()))
    model[current_indices(hidden)] = 0.
    return model


def _dimensions(model):
    if len(model) == ACTIONS * (INPUTS + 1):
        return 0
    hidden, remainder = divmod(len(model) - ACTIONS, INPUTS + 1 + ACTIONS)
    if remainder or hidden not in (16, 32):
        raise ValueError('invalid v3 model dimensions')
    return hidden


def export(model):
    from tools.ach_multiregime_strategy import STRATEGY_INPUTS_V2
    from tools.strategy_v3_scout_gate import DOCTRINES
    hidden = _dimensions(model)
    if not np.isfinite(model).all() or np.any(model[current_indices(hidden)] != 0.):
        raise ValueError('invalid v3 model or unfrozen current-state weights')
    names = (*STRATEGY_INPUTS_V2, 'visible_hostile_turrets_scale',
             'visible_hostile_mobile_combat_scale', 'visible_hostile_commander_seen',
             'current_siege_push', 'baseline_siege_push')
    return {'schema_version': 1, 'feature_schema': 'ach-strategy-policy-v3',
            'input_names': list(names), 'action_names': list(DOCTRINES),
            'hidden': hidden, 'parameters': model.tolist()}


def fixed_preferences(identity):
    from tools.strategy_v3_scout_gate import DOCTRINES
    expected = export(initialize(0, 0))
    if identity != expected:
        raise ValueError('v3 fixed arms require the exact linear identity')
    actors = {}
    for action, name in enumerate(DOCTRINES):
        parameters = identity['parameters'].copy()
        parameters[action * (INPUTS + 1)] = 64.
        actors[name] = dict(identity, parameters=parameters)
    return actors


def logits(model, x):
    hidden = _dimensions(model)
    if x.ndim != 2 or x.shape[1] != INPUTS or not np.isfinite(x).all():
        raise ValueError('invalid v3 inputs')
    a = np.column_stack((np.ones(len(x)), x))
    if hidden == 0:
        return a @ model.reshape(ACTIONS, INPUTS + 1).T
    w = model[:hidden * (INPUTS + 1)].reshape(hidden, INPUTS + 1)
    v = model[hidden * (INPUTS + 1):].reshape(ACTIONS, hidden + 1)
    return np.column_stack((np.ones(len(x)), np.tanh(a @ w.T))) @ v.T


def pairs(data):
    x, mask, scores, weight = (data[k] for k in ('x', 'mask', 'scores', 'weight'))
    n = len(x)
    anchors = x[:, ANCHORS] if x.shape == (n, INPUTS) else np.empty((0, 0))
    if (x.shape != (n, INPUTS) or mask.shape != (n, ACTIONS) or mask.dtype != np.bool_
            or scores.shape != (n, ACTIONS + 1) or weight.shape != (n,)
            or not np.isfinite(x).all() or not np.isfinite(scores).all()
            or not np.isfinite(weight).all() or np.any(weight < 0)
            or not np.all((anchors == 0) | (anchors == 1))
            or not np.all(anchors.sum(axis=1) == 1)):
        raise ValueError('invalid v3 matched observations')
    baseline = anchors.argmax(axis=1)
    if not mask[np.arange(n), baseline].all():
        raise ValueError('baseline action must be legal')
    actions = np.column_stack((baseline, np.tile(np.arange(ACTIONS), (n, 1))))
    rows, left, right, margins = [], [], [], []
    for a in range(ACTIONS + 1):
        for b in range(a + 1, ACTIONS + 1):
            aa, bb = actions[:, a], actions[:, b]
            ids = np.flatnonzero((aa != bb) & mask[np.arange(n), aa] & mask[np.arange(n), bb])
            rows.extend(ids); left.extend(aa[ids]); right.extend(bb[ids])
            margins.extend(np.tanh((scores[ids, a] - scores[ids, b]) / 10.))
    if not rows:
        raise ValueError('no comparable legal arms')
    return tuple(np.asarray(v) for v in (rows, left, right, margins))


def loss_gradient(model, data):
    rows, left, right, margin = pairs(data)
    x = data['x'].copy(); x[:, CURRENT] = 0.
    z = logits(model, x)
    difference = (z[rows, left] - z[rows, right]) / 4.
    target = (1. + margin) / 2.
    weight = data['weight'][rows] * np.abs(margin) / 6.
    loss = np.sum(weight * (np.logaddexp(0., difference) - target * difference))
    derivative = weight * (1. / (1. + np.exp(-np.clip(difference, -700, 700))) - target) / 4.
    dz = np.zeros((len(x), ACTIONS))
    np.add.at(dz, (rows, left), derivative); np.add.at(dz, (rows, right), -derivative)
    a = np.column_stack((np.ones(len(x)), x))
    hidden = _dimensions(model)
    if hidden == 0:
        grad = (dz.T @ a).ravel()
    else:
        w = model[:hidden * (INPUTS + 1)].reshape(hidden, INPUTS + 1)
        v = model[hidden * (INPUTS + 1):].reshape(ACTIONS, hidden + 1)
        h = np.tanh(a @ w.T)
        grad = np.concatenate(((((dz @ v[:, 1:]) * (1 - h * h)).T @ a).ravel(),
                               (dz.T @ np.column_stack((np.ones(len(x)), h))).ravel()))
    return float(loss), grad


def gradient(model, initial, data, l2):
    grad = loss_gradient(model, data)[1] + l2 * (model - initial)
    grad[current_indices(_dimensions(model))] = 0.
    return grad


def dataset(rows):
    if not rows or any(not examples for _, examples in rows):
        raise ValueError('every case requires identity-control free polls')
    x, mask, scores, weight = [], [], [], []
    for _, examples in rows:
        case_x, case_mask, case_scores = [], [], []
        for features, legal, outcomes in examples:
            if len(legal) != ACTIONS or any(not isinstance(v, (bool, np.bool_)) for v in legal):
                raise ValueError('v3 mask requires five booleans')
            x.append(features); mask.append(legal); scores.append(outcomes)
            case_x.append(features); case_mask.append(legal); case_scores.append(outcomes)
            weight.append(1. / (len(rows) * len(examples)))
        pairs({'x': np.asarray(case_x, dtype=float), 'mask': np.asarray(case_mask, dtype=bool),
               'scores': np.asarray(case_scores, dtype=float), 'weight': np.ones(len(examples))})
    result = {'x': np.asarray(x, dtype=float), 'mask': np.asarray(mask, dtype=bool),
              'scores': np.asarray(scores, dtype=float), 'weight': np.asarray(weight)}
    pairs(result)
    return result


class Optimizer:
    def __init__(self, data, hidden, seed, l2, learning_rate):
        self.data, self.l2, self.learning_rate = data, l2, learning_rate
        self.model = initialize(hidden, seed); self.initial = self.model.copy()
        self.m = np.zeros_like(self.model); self.v = np.zeros_like(self.model); self.steps = 0

    def step(self):
        self.steps += 1
        grad = gradient(self.model, self.initial, self.data, self.l2)
        self.m = .9 * self.m + .1 * grad; self.v = .999 * self.v + .001 * grad * grad
        self.model -= self.learning_rate * (self.m / (1 - .9 ** self.steps)) / (
            np.sqrt(self.v / (1 - .999 ** self.steps)) + 1e-8)


def cross_validate(rows, hidden, seed, max_epochs, patience, interval=10,
                   l2_values=(.001, .01, .05, .2), learning_rates=(.01, .03)):
    """Run geometry-grouped CV on already authorized and audited examples."""
    from tools.ach_multiregime_fit import grouped_folds
    if hidden not in (0, 16, 32) or max_epochs < 1 or patience < 1 or interval < 1:
        raise ValueError('invalid bounded v3 CV configuration')
    folds = grouped_folds([case for case, _ in rows])
    splits = [(dataset([row for row in rows if row[0]['geometry'] not in fold]),
               dataset([row for row in rows if row[0]['geometry'] in fold])) for fold in folds]
    grid = []
    for l2 in l2_values:
        for rate in learning_rates:
            optimizers = [Optimizer(train, hidden, seed, l2, rate) for train, _ in splits]
            best, chosen, stale, curve = float('inf'), 0, 0, []
            for epoch in range(max_epochs + 1):
                if epoch % interval == 0:
                    losses = [loss_gradient(opt.model, valid)[0] for opt, (_, valid) in zip(optimizers, splits)]
                    mean = float(np.mean(losses))
                    curve.append({'epoch': epoch, 'fold_losses': losses, 'mean_loss': mean})
                    if mean < best - 1e-9:
                        best, chosen, stale = mean, epoch, 0
                    else:
                        stale += interval
                    if stale >= patience:
                        break
                if epoch < max_epochs:
                    for optimizer in optimizers:
                        optimizer.step()
            grid.append({'l2': l2, 'learning_rate': rate, 'chosen_epoch': chosen,
                         'stopping_epoch': curve[-1]['epoch'], 'best_loss': best, 'curve': curve})
    selected = min(grid, key=lambda row: row['best_loss'])
    return {'fold_geometries': [sorted(fold) for fold in folds], 'grid': grid,
            'selected': {key: selected[key] for key in
                         ('l2', 'learning_rate', 'chosen_epoch', 'stopping_epoch', 'best_loss')}}


def select_architecture(rows, seed, max_epochs, patience, interval=10,
                        l2_values=(.001, .01, .05, .2), learning_rates=(.01, .03)):
    """Choose one CV winner across exactly the three preregistered widths."""
    architectures = {hidden: cross_validate(rows, hidden, seed, max_epochs, patience, interval,
                                             l2_values, learning_rates)
                     for hidden in (0, 16, 32)}
    winner = min(architectures, key=lambda hidden: architectures[hidden]['selected']['best_loss'])
    return {'architectures': architectures, 'selected_hidden': winner}


def fit_selected(rows, selection, seed):
    """Fit only the CV winner on audited training examples and export it."""
    architectures = selection['architectures']
    if set(architectures) != {0, 16, 32}:
        raise ValueError('selection must contain all three v3 architectures')
    winner = min(architectures, key=lambda hidden: architectures[hidden]['selected']['best_loss'])
    if selection['selected_hidden'] != winner:
        raise ValueError('selected architecture does not match cross-validation')
    chosen = architectures[winner]['selected']
    epochs, l2, rate = chosen['chosen_epoch'], chosen['l2'], chosen['learning_rate']
    if (type(epochs) is not int or epochs < 0 or l2 not in (.001, .01, .05, .2)
            or rate not in (.01, .03)):
        raise ValueError('invalid selected training settings')
    optimizer = Optimizer(dataset(rows), winner, seed, l2, rate)
    for _ in range(epochs):
        optimizer.step()
    return export(optimizer.model)
