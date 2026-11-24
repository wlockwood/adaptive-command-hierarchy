"""Pure credit / episode validation controls (no files, no processes)."""
import copy
import random
import unittest

import sys as _sys
from pathlib import Path as _Path
_sys.path.insert(0, str(_Path(__file__).resolve().parent))  # run from any cwd

from test_support import fakes  # noqa: F401  (fixes sys.path)
from opening_timing import credit
from opening_timing.util import Refused

SCOPE = dict(side=0, horizon_ticks=900, decision_interval_ticks=90, max_steps=256, log_prob_tolerance=1e-4)
PPO = dict(advantage_scale=1., advantage_clip=5., clip=.2)
REQ = dict(min_actor_samples=1, min_pair_keys=2, min_physical_seeds=2, max_approx_kl=None)
REWARD = 'ach-opening-reward:' + 'a' * 64
ACTOR_SHA = 'b' * 64


def step(model, behavior, tick, mask, rng, action=None):
    inputs = [fakes.f32(rng.uniform(-1, 1)) for _ in range(51)]
    logits, probs, logp = credit.distribution(model, inputs, mask)
    legal = [i for i in range(4) if mask[i]]
    if action is None:
        action = max(legal, key=lambda i: logits[i]) if behavior == 'greedy' else legal[-1]
    return dict(side=0, tick=tick, inputs=inputs, mask=mask, action=action, log_probability=logp[action], behavior=behavior)


def episode(model, behavior, pair_key, reward, *, seed=1, masks=None, update_index=0, actor_sha=ACTOR_SHA, name='e'):
    rng = random.Random(seed)
    masks = masks or [[True, True, True, False], [True, False, False, False], [True, True, False, True]]
    steps = [step(model, behavior, 90 * (i + 1), m, rng) for i, m in enumerate(masks)]
    ep = dict(episode_id=name, pair_key=pair_key, side=0, horizon_ticks=900, decision_interval_ticks=90, actor_update_index=update_index,
              feature_schema='ach-opening-investment-v1', action_names=credit.ACTIONS, reward_contract=REWARD, reward=reward,
              rejected_orders=0, unresolved_jobs=0, steps=steps)
    reference = None
    if behavior == 'teacher':
        reference = dict(pair_key=pair_key, side=0, horizon_ticks=900, decision_interval_ticks=90, reward_contract=REWARD,
                         reward=reward, rejected_orders=0, unresolved_jobs=0)
    return dict(episode=ep, reference=reference, receipts=dict(actor_sha256=actor_sha), reward_identity=REWARD)


class EpisodeValidation(unittest.TestCase):
    def setUp(self):
        self.model = fakes.fixture_actor()
        self.case = dict(pair_key='k', actor_update_index=0)

    def check(self, checked, behavior='sampled', case=None):
        return credit.validate_episode(checked, case or self.case, self.model, ACTOR_SHA, REWARD, behavior, SCOPE)

    def test_valid_sampled_episode_passes(self):
        self.check(episode(self.model, 'sampled', 'k', 2.))

    def test_stale_actor_wrong_pair_reward_and_clock_refused(self):
        base = episode(self.model, 'sampled', 'k', 2.)
        for label, edit, message in (
                ('stale actor sha', lambda c: c['receipts'].__setitem__('actor_sha256', 'c' * 64), 'stale or different actor'),
                ('stale index', lambda c: c['episode'].__setitem__('actor_update_index', 3), 'stale actor update'),
                ('pair', lambda c: c['episode'].__setitem__('pair_key', 'other'), 'pair key'),
                ('reward id', lambda c: c['episode'].__setitem__('reward_contract', 'ach-opening-reward:x'), 'reward identity'),
                ('nan reward', lambda c: c['episode'].__setitem__('reward', float('nan')), 'reward'),
                ('none reward', lambda c: c['episode'].__setitem__('reward', None), 'reward'),
                ('rejected', lambda c: c['episode'].__setitem__('rejected_orders', 1), 'rejected'),
                ('unresolved', lambda c: c['episode'].__setitem__('unresolved_jobs', 1), 'rejected'),
                ('horizon', lambda c: c['episode'].__setitem__('horizon_ticks', 9000), 'side/horizon'),
                ('tick order', lambda c: c['episode']['steps'][1].__setitem__('tick', 90), 'decision clock'),
                ('off interval', lambda c: c['episode']['steps'][1].__setitem__('tick', 181), 'decision clock'),
                ('side', lambda c: c['episode']['steps'][0].__setitem__('side', 1), 'row side'),
                ('empty', lambda c: c['episode'].__setitem__('steps', []), 'rows required')):
            with self.subTest(label):
                broken = copy.deepcopy(base)
                edit(broken)
                with self.assertRaisesRegex(Refused, message):
                    self.check(broken)

    def test_teacher_or_greedy_rows_are_never_sampled_data(self):
        for behavior in ('teacher', 'greedy'):
            with self.subTest(behavior):
                with self.assertRaisesRegex(Refused, 'never sampled data'):
                    self.check(episode(self.model, behavior, 'k', 1.))
        mixed = episode(self.model, 'sampled', 'k', 1.)
        mixed['episode']['steps'][1]['behavior'] = 'teacher'
        with self.assertRaisesRegex(Refused, 'never sampled data'):
            self.check(mixed)

    def test_illegal_action_and_logp_disagreement_refused(self):
        bad = episode(self.model, 'sampled', 'k', 1.)
        bad['episode']['steps'][1]['action'] = 2  # forced row: only defer legal
        with self.assertRaisesRegex(Refused, 'masked action'):
            self.check(bad)
        bad = episode(self.model, 'sampled', 'k', 1.)
        bad['episode']['steps'][0]['log_probability'] -= 0.01
        with self.assertRaisesRegex(Refused, 'logp'):
            self.check(bad)

    def test_greedy_must_be_the_masked_argmax_of_the_locked_candidate(self):
        good = episode(self.model, 'greedy', 'k', 1.)
        self.check(good, 'greedy')
        bad = copy.deepcopy(good)
        row = bad['episode']['steps'][0]
        legal = [i for i in range(4) if row['mask'][i]]
        row['action'] = min(legal, key=lambda i: credit.distribution(self.model, row['inputs'], row['mask'])[0][i])
        with self.assertRaisesRegex(Refused, 'argmax'):
            self.check(bad, 'greedy')

    def test_input_range_and_mask_shape_refused(self):
        bad = episode(self.model, 'sampled', 'k', 1.)
        bad['episode']['steps'][0]['inputs'][0] = 2.
        with self.assertRaises(Refused):
            self.check(bad)
        bad = episode(self.model, 'sampled', 'k', 1.)
        bad['episode']['steps'][0]['mask'] = [False, True, True, False]
        with self.assertRaises(Refused):
            self.check(bad)


class CreditPresence(unittest.TestCase):
    def setUp(self):
        self.model = fakes.fixture_actor()

    def pair(self, i, sample_reward, ref_reward, masks=None, seed_phys=None):
        key = 'pair%d' % i
        case = dict(slot=10 + i, id='call-%04d' % (10 + i), behavior='sampled', role='train', pair_key=key, actor_update_index=0,
                    simulator_seed=seed_phys if seed_phys is not None else 100 + i)
        sample = episode(self.model, 'sampled', key, sample_reward, seed=i, masks=masks, name='s%d' % i)
        teacher = episode(self.model, 'teacher', key, ref_reward, seed=i, masks=masks, name='t%d' % i)
        return dict(case=case, sample=sample, teacher=dict(checked=teacher, model=self.model, actor_sha=ACTOR_SHA))

    def report(self, pairs, req=REQ):
        return credit.credit_report(pairs, self.model, PPO, req, SCOPE, REWARD, ACTOR_SHA)

    def test_nonforced_sampled_rows_receive_credit_and_forced_rows_do_not(self):
        report = self.report([self.pair(1, 3., 1.), self.pair(2, 0., 2.)])
        self.assertTrue(report['credit_present'], report['reasons'])
        # masks [3 legal, forced, 3 legal] -> exactly 2 eligible rows per episode
        self.assertEqual([e['actor_samples'] for e in report['episodes']], [2, 2])
        self.assertEqual(sum(1 for r in report['rows'] if r['forced']), 2)
        self.assertTrue(all(not r['actor_eligible'] for r in report['rows'] if r['forced']))
        self.assertEqual(report['actor_samples'], 4)

    def test_no_credit_when_every_row_is_forced(self):
        forced = [[True, False, False, False]] * 3
        report = self.report([self.pair(1, 3., 1., forced), self.pair(2, 0., 2., forced)])
        self.assertFalse(report['credit_present'])
        self.assertIn('too_few_actor_samples', report['reasons'])

    def test_no_credit_when_all_advantages_are_zero(self):
        report = self.report([self.pair(1, 1., 1.), self.pair(2, 2., 2.)])
        self.assertFalse(report['credit_present'])
        self.assertIn('zero_advantage', report['reasons'])

    def test_credit_needs_distinct_pairs_and_physical_seeds(self):
        report = self.report([self.pair(1, 3., 1., seed_phys=5), self.pair(2, 0., 2., seed_phys=5)])
        self.assertIn('too_few_physical_seeds', report['reasons'])
        report = self.report([self.pair(1, 3., 1.)])
        self.assertIn('too_few_pair_keys', report['reasons'])

    def test_reference_from_a_different_source_pair_is_refused(self):
        item = self.pair(1, 3., 1.)
        item['teacher']['checked']['reference']['pair_key'] = 'elsewhere'
        item['teacher']['checked']['episode']['pair_key'] = 'elsewhere'
        with self.assertRaises(Refused):
            self.report([item, self.pair(2, 0., 2.)])

    def test_reference_reward_must_match_teacher_episode(self):
        item = self.pair(1, 3., 1.)
        item['teacher']['checked']['reference']['reward'] = 9.
        with self.assertRaisesRegex(Refused, 'reference reward'):
            self.report([item, self.pair(2, 0., 2.)])

    def test_only_train_sampled_cases_can_feed_credit(self):
        item = self.pair(1, 3., 1.)
        item['case']['role'] = 'final'
        with self.assertRaisesRegex(Refused, 'train Sampled'):
            self.report([item, self.pair(2, 0., 2.)])
        item = self.pair(1, 3., 1.)
        item['case']['behavior'] = 'greedy'
        with self.assertRaisesRegex(Refused, 'train Sampled'):
            self.report([item, self.pair(2, 0., 2.)])

    def test_advantage_clip_and_scale_follow_the_explicit_ppo_inputs(self):
        report = credit.credit_report([self.pair(1, 100., 1.), self.pair(2, 0., 2.)], self.model, dict(PPO, advantage_scale=2.),
                                      REQ, SCOPE, REWARD, ACTOR_SHA)
        first = report['episodes'][0]
        self.assertAlmostEqual(first['scaled_advantage'], 49.5)
        self.assertEqual(first['clipped_f32_advantage'], 5.0)


class Probe(unittest.TestCase):
    def test_probe_requires_actual_parameter_change_and_policy_effect(self):
        model = fakes.fixture_actor()
        after = copy.deepcopy(model)
        after['parameters'][104] += 0.5
        checked = [episode(model, 'sampled', 'k', 1.)]
        budget = dict(max_learning_episodes=1, reserved=1, completed=1, failed=0, outstanding=0)
        receipt = dict(command='update', update_index=1, budget=budget,
                       report=dict(actor_samples=2, actor_optimizer_steps=1, actor_changed=True))
        report = dict(actor_samples=2, credit_present=True)
        result = credit.probe(model, after, checked, receipt, report, 1, budget)
        self.assertTrue(result['mechanism_established'])
        unchanged = credit.probe(model, copy.deepcopy(model), checked, dict(receipt, report=dict(receipt['report'], actor_changed=False)),
                                 report, 1, budget)
        self.assertFalse(unchanged['mechanism_established'])
        with self.assertRaisesRegex(Refused, 'disagrees'):
            credit.probe(model, copy.deepcopy(model), checked, receipt, report, 1, budget)  # receipt claims a change that did not occur
        with self.assertRaisesRegex(Refused, 'budget'):
            credit.probe(model, after, checked, receipt, report, 1, dict(budget, completed=0))


if __name__ == '__main__':
    unittest.main()
