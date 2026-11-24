"""Read-only actor/episode validation and a credit-presence precheck.

The Rust learner is authoritative for the update. This module (a) validates the
four-action hidden-0 actor and every converted episode against it, (b) decides
whether any actual Sampled nonforced decision carries a nonzero paired
advantage before a learner update is spent, and (c) probes the returned actor.
It never builds episodes, calls a tool, or reproduces Adam/shuffle/epoch math.
"""
import math
from collections import Counter

from .util import need, finite, f32, f32_bits

ACTIONS = ['defer', 'mex', 'power', 'llt']
FEATURE_SCHEMA = 'ach-opening-investment-v1'
INPUT_COUNT = 51
PARAMETER_COUNT = 4 * (INPUT_COUNT + 1)
ACTOR_META = ('schema_version', 'feature_schema', 'input_names', 'action_names', 'hidden')


def model_check(model):
    """Strict hidden-0 four-action head. Returns the f32-rounded parameters."""
    need(isinstance(model, dict), 'actor must be an object')
    need(type(model.get('schema_version')) is int and model['schema_version'] == 1
         and type(model.get('hidden')) is int and model['hidden'] == 0, 'hidden0 schema1 only')
    need(model.get('feature_schema') == FEATURE_SCHEMA and model.get('action_names') == ACTIONS, 'feature/action schema')
    names = model.get('input_names')
    need(isinstance(names, list) and len(names) == INPUT_COUNT and all(isinstance(n, str) for n in names)
         and len(set(names)) == INPUT_COUNT, 'input name schema')
    parameters = model.get('parameters')
    need(isinstance(parameters, list) and len(parameters) == PARAMETER_COUNT, 'actor parameter count')
    return [f32(x) for x in parameters]  # refuses bool/str/NaN/Inf/f32 overflow


def actor_bits(model):
    model_check(model)
    return f32_bits(model['parameters'])


def same_actor(left, right):
    """Equal metadata and identical f32 bits; different decimal strings may be the same bits."""
    model_check(left)
    model_check(right)
    return all(left[k] == right[k] for k in ACTOR_META) and actor_bits(left) == actor_bits(right)


def distribution(model, inputs, mask):
    parameters = model_check(model)
    need(isinstance(inputs, list) and len(inputs) == INPUT_COUNT, 'input shape')
    need(isinstance(mask, list) and len(mask) == 4 and all(type(m) is bool for m in mask) and mask[0], 'mask shape')
    x = [f32(v) for v in inputs]
    need(all(abs(v) <= 1 for v in x), 'input range')
    logits = []
    for action in range(4):
        start = action * (INPUT_COUNT + 1)
        value = float(parameters[start])
        for j, v in enumerate(x):
            value += float(parameters[start + j + 1]) * float(v)
        logits.append(value)
    high = max(v for v, m in zip(logits, mask) if m)
    weights = [math.exp(v - high) if m else 0. for v, m in zip(logits, mask)]
    logsum = math.log(sum(weights))
    logp = [v - high - logsum if m else None for v, m in zip(logits, mask)]
    return logits, [math.exp(v) if v is not None else 0. for v in logp], logp


def validate_episode(checked, case, model, actor_sha, reward_identity, behavior, scope):
    """Check one converter output against its registered call. `scope` carries
    side, horizon_ticks, decision_interval_ticks, max_steps and log_prob_tolerance."""
    need(isinstance(checked, dict) and isinstance(checked.get('episode'), dict), 'converter output shape')
    e = checked['episode']
    need(checked.get('receipts', {}).get('actor_sha256') == actor_sha, 'stale or different actor SHA in evidence')
    need(e.get('actor_update_index') == case['actor_update_index'], 'stale actor update index')
    need(e.get('pair_key') == case['pair_key'], 'wrong pair key')
    need(e.get('side') == scope['side'] and e.get('horizon_ticks') == scope['horizon_ticks']
         and e.get('decision_interval_ticks') == scope['decision_interval_ticks'], 'side/horizon/clock')
    need(e.get('feature_schema') == model['feature_schema'] and e.get('action_names') == ACTIONS, 'episode schema')
    need(e.get('reward_contract') == checked.get('reward_identity') == reward_identity and finite(e.get('reward')),
         'wrong reward identity or nonfinite reward')
    need(type(e.get('rejected_orders')) is int and e['rejected_orders'] == 0
         and type(e.get('unresolved_jobs')) is int and e['unresolved_jobs'] == 0, 'rejected/unresolved conversion')
    steps = e.get('steps')
    need(isinstance(steps, list) and 0 < len(steps) <= scope['max_steps'], 'complete bounded rows required')
    previous = -1
    for step in steps:
        need(step.get('behavior') == behavior, 'row behavior %r is not %r (Teacher/Greedy rows are never sampled data)'
             % (step.get('behavior'), behavior))
        need(step.get('side') == scope['side'], 'row side')
        tick = step.get('tick')
        need(type(tick) is int and previous < tick < scope['horizon_ticks'] and tick % scope['decision_interval_ticks'] == 0,
             'decision clock')
        previous = tick
        action = step.get('action')
        logits, _, logp = distribution(model, step.get('inputs'), step.get('mask'))
        need(type(action) is int and 0 <= action < 4 and step['mask'][action], 'masked action')
        stored = step.get('log_probability')
        need(finite(stored) and stored <= 1e-6, 'stored logp')
        if behavior == 'sampled':
            need(abs(logp[action] - f32(stored)) <= scope['log_prob_tolerance'], 'sampled logp disagrees with actor')
        if behavior == 'greedy':
            best = max(logits[i] for i in range(4) if step['mask'][i])
            need(logits[action] >= best - 1e-9, 'Greedy action is not the masked argmax of the locked candidate')
    return e


def eligible(step):
    """Actor credit exists only for actual Sampled decisions with more than one legal class."""
    return step['behavior'] == 'sampled' and sum(step['mask']) > 1


def credit_report(pairs, model, ppo, requirements, scope, reward_identity, actor_sha):
    """pairs: canonical-order list of dict(case=, sample=, teacher=) for ONE round."""
    need(pairs, 'empty round')
    grads, rows, episodes, seeds_by_pair, seen = [], [], [], {}, set()
    nonzero = False
    for item in pairs:
        case, sample, teacher = item['case'], item['sample'], item['teacher']
        need(case['behavior'] == 'sampled' and case['role'] == 'train', 'only train Sampled episodes feed credit')
        e = validate_episode(sample, case, model, actor_sha, reward_identity, 'sampled', scope)
        ref_case = dict(case, behavior='teacher', actor_update_index=0)
        baseline = validate_episode(teacher['checked'], ref_case, teacher['model'], teacher['actor_sha'],
                                    reward_identity, 'teacher', scope)
        reference = teacher['checked'].get('reference')
        need(isinstance(reference, dict), 'Teacher reference missing')
        for key in ('pair_key', 'side', 'horizon_ticks', 'decision_interval_ticks', 'reward_contract',
                    'rejected_orders', 'unresolved_jobs'):
            need(reference.get(key) == e.get(key),
                 'same-source reference mismatch: ' + key)
        need(reference.get('reward') == baseline['reward'] and finite(reference.get('reward')), 'reference reward mismatch')
        need(e['episode_id'] not in seen, 'duplicate episode')
        seen.add(e['episode_id'])
        raw = (e['reward'] - reference['reward']) / ppo['advantage_scale']
        need(math.isfinite(raw), 'nonfinite advantage')
        bound = float(f32(ppo['advantage_clip']))
        advantage = f32(max(-bound, min(bound, raw)))
        count = 0
        histogram, masks = Counter(), Counter()
        for step in e['steps']:
            histogram[ACTIONS[step['action']]] += 1
            masks[''.join('1' if m else '0' for m in step['mask'])] += 1
            can = eligible(step)
            rows.append(dict(episode=e['episode_id'], tick=step['tick'], actor_eligible=can,
                             forced=sum(step['mask']) <= 1, behavior=step['behavior']))
            if not can:
                continue  # forced/non-sampled rows stay critic evidence only
            count += 1
            seeds_by_pair[e['pair_key']] = case['simulator_seed']
            nonzero |= advantage != 0
            _, probs, logp = distribution(model, step['inputs'], step['mask'])
            action = step['action']
            ratio = math.exp(logp[action] - f32(step['log_probability']))
            clip = f32(ppo['clip'])
            clipped = max(1 - clip, min(1 + clip, ratio))
            factor = 0. if clipped * advantage < ratio * advantage else -float(advantage) * ratio
            gradient = []
            for j in range(4):
                delta = factor * ((1. if j == action else 0.) - probs[j]) if step['mask'][j] else 0.
                gradient.extend([f32(delta)] + [f32(delta * f32(v)) for v in step['inputs']])
            grads.append(gradient)
        episodes.append(dict(slot=case['slot'], episode=e['episode_id'], pair_key=e['pair_key'],
                             physical_seed=case['simulator_seed'], rows=len(e['steps']), actor_samples=count,
                             reward=e['reward'], reference_reward=reference['reward'],
                             paired_delta=e['reward'] - reference['reward'], scaled_advantage=raw,
                             clipped_f32_advantage=advantage, actions=dict(histogram), masks=dict(masks)))
    aggregate = [f32(sum(float(g[j]) for g in grads) / len(grads)) for j in range(PARAMETER_COUNT)] if grads else [0.] * PARAMETER_COUNT
    norm = math.sqrt(sum(float(g) * float(g) for g in aggregate))
    reasons = []
    if len(grads) < requirements['min_actor_samples']:
        reasons.append('too_few_actor_samples')
    if len(seeds_by_pair) < requirements['min_pair_keys']:
        reasons.append('too_few_pair_keys')
    if len(set(seeds_by_pair.values())) < requirements['min_physical_seeds']:
        reasons.append('too_few_physical_seeds')
    if not nonzero:
        reasons.append('zero_advantage')
    if not norm > 0:
        reasons.append('zero_gradient')
    return dict(status='NO_ACTOR_CREDIT' if reasons else 'CREDIT_PRESENT', credit_present=not reasons,
                reasons=reasons, actor_samples=len(grads), pair_keys=sorted(seeds_by_pair),
                physical_seeds=sorted(set(seeds_by_pair.values())), any_nonzero_advantage=nonzero,
                first_batch_gradient_norm=norm, episodes=episodes, rows=rows,
                scope='Presence precheck only: no Adam/shuffle/epoch reproduction; the Rust learner is authoritative.')


def probe(before, after, sampled, receipt, credit, expected_update_index, expected_budget):
    """Compare actual parameters and distributions after a learner update."""
    a, b = model_check(before), model_check(after)
    need(all(before[k] == after[k] for k in ACTOR_META), 'actor head schema changed')
    need(receipt.get('command') == 'update' and receipt.get('update_index') == expected_update_index,
         'unexpected learner update index')
    need(receipt.get('budget') == expected_budget, 'optimizer budget mismatch')
    report = receipt.get('report')
    need(isinstance(report, dict) and report.get('actor_samples') == credit['actor_samples'], 'actual actor sample count')
    steps = report.get('actor_optimizer_steps')
    need(type(steps) is int and steps >= 1, 'no actual actor optimizer step')
    changed = f32_bits(a) != f32_bits(b)
    need(type(report.get('actor_changed')) is bool and report['actor_changed'] == changed,
         'learner receipt disagrees with actual parameters')
    deltas = [float(y) - float(x) for x, y in zip(a, b)]
    states, effect = [], False
    for checked in sampled:
        for step in checked['episode']['steps']:
            if not eligible(step):
                continue
            _, p_old, _ = distribution(before, step['inputs'], step['mask'])
            _, p_new, _ = distribution(after, step['inputs'], step['mask'])
            kl = sum(p * math.log(p / q) for p, q, m in zip(p_old, p_new, step['mask']) if m and p > 0 and q > 0)
            need(kl >= -1e-12, 'negative distribution KL')
            delta = max(abs(x - y) for x, y in zip(p_old, p_new))
            effect |= delta > 0
            states.append(dict(episode=checked['episode']['episode_id'], tick=step['tick'], exact_masked_kl=max(0., kl),
                               max_probability_delta=delta))
    return dict(actor_parameters_changed=changed, actor_parameter_delta_l2=math.sqrt(sum(d * d for d in deltas)),
                actual_policy_effect=effect, mechanism_established=bool(credit['credit_present'] and changed and effect),
                max_state_kl=max([s['exact_masked_kl'] for s in states] or [0.]), states=states,
                scope='Reward-gradient and actor-head effect only; no held-out utility or promotion claim.')
