"""Owned-run controls against fake children (in-process handlers and a few real owned processes)."""
import collections
import json
import threading
import time
import unittest
from pathlib import Path
from unittest import mock

import sys as _sys
from pathlib import Path as _Path
_sys.path.insert(0, str(_Path(__file__).resolve().parent))  # run from any cwd

from test_support import make, run, FakeClock, read_json, journal_rows
from opening_timing import contract, fakes
from opening_timing.engine import Campaign, COMPLETE
from opening_timing.process import FunctionRunner, OwnedRunner
from opening_timing.util import Refused, sha256_file


def slot_dir(env, slot_id):
    return env.root / 'cases' / slot_id


def slot_states(env):
    return read_json(env.root / 'terminal.json')['accounting']['by_status']


def slots_with(env, status):
    return [i for i, s in journal_rows(env.root)[-1]['state']['slots'].items() if s == status]


class Base(unittest.TestCase):
    def full(self, **kw):
        kw.setdefault('rounds', 2)
        kw.setdefault('pairs', 2)
        kw.setdefault('finals', 2)
        env = make(self, **kw)
        result, campaign = run(env)
        return env, result, campaign

    def stops(self, faults=None, prefix='FIRST_FAILURE', mutate=None, slot=None, **kw):
        env = make(self, faults=faults, mutate=mutate, **kw)
        result, campaign = run(env)
        self.assertTrue(result['status'].startswith(prefix), result['status'])
        acc = result['accounting']
        self.assertEqual(acc['charged'] + acc['retired_unlaunched'], acc['scheduled'])
        self.assertEqual((acc['refunds'], acc['retries']), (0, 0))
        self.assertTrue((env.root / 'terminal.json').is_file())
        if slot:
            self.assertEqual(result['accounting']['by_status'].get('accepted', 0) <= 6, True)
            self.assertFalse((slot_dir(env, slot) / 'accepted.json').exists(), 'invalid evidence was accepted')
        return env, result, campaign


class CompleteRun(Base):
    @classmethod
    def setUpClass(cls):
        cls.env = None

    def test_complete_run_keeps_pairing_ordering_identity_and_final_isolation(self):
        env, result, campaign = self.full()
        self.assertEqual(result['status'], COMPLETE)
        self.assertEqual(result['evidence_class'], 'FAKE_CHILDREN_NOT_EVIDENCE')
        self.assertFalse(result['promotion'])
        acc = result['accounting']
        self.assertEqual((acc['scheduled'], acc['charged'], acc['accepted'], acc['retired_unlaunched'], acc['refunds'], acc['retries']),
                         (12, 12, 12, 0, 0, 0))
        self.assertEqual(acc['optimizer']['reserved'], 4)
        self.assertEqual(acc['optimizer']['completed'], 4)
        schedule = {s['id']: s for s in env.contract['schedule']}
        self.assertLessEqual((env.root / 'journal.jsonl').stat().st_size, env.contract['forecast']['journal_bytes_upper_bound'])
        rows = journal_rows(env.root)
        names = [r['event'] for r in rows]
        self.assertLess(names.index('candidate_locked'), min(i for i, r in enumerate(rows) if r['event'] == 'native_precharge'
                                                           and schedule[r['fields']['slot']]['role'] == 'final'))
        # Reserve precedes every Sampled precharge of its round.
        for r in range(2):
            reserved = [i for i, row in enumerate(rows) if row['event'] == 'optimizer_reserved' and row['fields']['round'] == r][0]
            first_sampled = min(i for i, row in enumerate(rows) if row['event'] == 'native_precharge'
                                and schedule[row['fields']['slot']]['phase'] == 'train_sampled' and schedule[row['fields']['slot']]['round'] == r)
            self.assertLess(reserved, first_sampled)
        # Canonical sample ordering and same-source pairing in the optimizer inputs.
        final_pairs = {a['pair_key'] for a in (read_json(slot_dir(env, i) / 'accepted.json') for i in schedule if schedule[i]['role'] == 'final')}
        for r in range(2):
            base = env.root / 'optimizer' / ('r%02d-update-inputs' % r)
            episodes, refs = read_json(base / 'episodes.json'), read_json(base / 'references.json')
            want = [i for i, s in schedule.items() if s['phase'] == 'train_sampled' and s['round'] == r]
            self.assertEqual([e['episode_id'] for e in episodes], want)
            self.assertEqual([e['pair_key'] for e in episodes], [x['pair_key'] for x in refs])
            self.assertFalse({e['pair_key'] for e in episodes} & final_pairs, 'a final case reached the optimizer')
            for e in episodes:
                accepted = read_json(slot_dir(env, e['episode_id']) / 'accepted.json')
                self.assertEqual(len(e['steps']), accepted['rows'])
                self.assertGreater(accepted['forced_rows'] + accepted['actor_eligible_rows'], 0)
                self.assertTrue(all(s['behavior'] == 'sampled' for s in e['steps']))
        self.assertTrue(any(sum(s['mask']) == 1 for e in episodes for s in e['steps']), 'forced rows must stay as critic data')
        # Separate physical/action seeds, same-source teacher/sampled masks, immutable actor lineage.
        initial = sha256_file(env.contract['model']['actor']['path'])
        for slot in schedule.values():
            cfg = read_json(slot_dir(env, slot['id']) / 'scenario.json')
            self.assertEqual(cfg['seed'], slot['simulator_seed'])
            self.assertEqual(cfg['investment_policy_per_side'][0]['seed'], slot['action_seed'])
        teacher, sampled = 'call-0001', 'call-0003'
        t_rows = read_json(slot_dir(env, teacher) / 'attempts' / 'evidence' / 'stdout.log')['episode']['steps']
        s_rows = read_json(slot_dir(env, sampled) / 'attempts' / 'evidence' / 'stdout.log')['episode']['steps']
        self.assertEqual([(r['tick'], r['mask'], r['inputs']) for r in t_rows], [(r['tick'], r['mask'], r['inputs']) for r in s_rows])
        self.assertEqual(read_json(slot_dir(env, teacher) / 'accepted.json')['pair_key'], read_json(slot_dir(env, sampled) / 'accepted.json')['pair_key'])
        actors = {i: read_json(slot_dir(env, i) / 'accepted.json')['actor']['sha256'] for i in schedule}
        round1 = [i for i, s in schedule.items() if s['phase'] == 'train_sampled' and s['round'] == 1]
        round0 = [i for i, s in schedule.items() if s['phase'] == 'train_sampled' and s['round'] == 0]
        self.assertEqual({actors[i] for i in round0}, {initial})
        self.assertNotIn(initial, {actors[i] for i in round1})
        greedy = [i for i, s in schedule.items() if s['phase'] == 'final_greedy']
        self.assertEqual({actors[i] for i in greedy}, {result['candidate']['actor']['sha256']})
        self.assertEqual({actors[i] for i, s in schedule.items() if s['actor_role'] == 'teacher'}, {initial})
        report = read_json(env.root / 'final-report.json')
        self.assertFalse(report['promotion'])
        self.assertEqual(len(report['pairs']), 2)

    def test_journal_is_a_verifiable_hash_chain_and_tampering_is_detected(self):
        from resilient_training_state import Journal
        env, result, _ = self.full(rounds=1, finals=1)
        Journal(env.root)  # reads and verifies
        path = env.root / 'journal.jsonl'
        data = path.read_bytes()
        path.write_bytes(data.replace(b'"attempts":3', b'"attempts":1', 1))
        with self.assertRaises(ValueError):
            Journal(env.root)

    def test_no_resume_adoption_or_second_run_on_a_used_root(self):
        env, result, _ = self.full(rounds=1, finals=1)
        again = Campaign(env.root, env.contract, env.sha, runner=FunctionRunner(fakes.inline_handler))
        with self.assertRaisesRegex(Refused, 'forbidden'):
            again.execute()

    def test_final_and_stale_actor_guards(self):
        env = make(self, rounds=2)
        campaign = Campaign(env.root, env.contract, env.sha, runner=FunctionRunner(fakes.inline_handler))
        campaign.preflight()
        schedule = env.contract['schedule']
        final_greedy = next(s for s in schedule if s['phase'] == 'final_greedy')
        with self.assertRaisesRegex(Refused, 'candidate lock'):
            campaign.actor_for(final_greedy)
        round1_sampled = next(s for s in schedule if s['phase'] == 'train_sampled' and s['round'] == 1)
        with self.assertRaisesRegex(Refused, 'stale actor'):
            campaign.actor_for(round1_sampled)


class EvidenceControls(Base):
    def test_invalid_evidence_stops_without_acceptance_or_compaction(self):
        cases = [
            ('native', 'call-0003', 'exit1_partial', 'first native process failure'),
            ('native', 'call-0003', 'no_manifest', 'partial native output'),
            ('native', 'call-0003', 'wrong_seed', 'first evidence process failure'),
            ('native', 'call-0003', 'wrong_catalog_identity', 'first evidence process failure'),
            ('evidence', 'call-0003', 'truncate_stdout', 'malformed JSON'),
            ('evidence', 'call-0003', 'stale_actor', 'receipts differ'),
            ('evidence', 'call-0003', 'stale_index', 'stale actor update'),
            ('evidence', 'call-0003', 'wrong_pair_key', 'wrong pair key'),
            ('evidence', 'call-0003', 'wrong_reward_identity', 'wrong reward identity'),
            ('evidence', 'call-0003', 'omit_forced_row', 'omitted or added rows'),
            ('evidence', 'call-0003', 'mask_drift', 'sampled logp disagrees'),
            ('evidence', 'call-0001', 'mask_drift', 'raw/evidence row mismatch'),
            ('evidence', 'call-0003', 'teacher_label', 'never sampled data'),
            ('evidence', 'call-0001', 'omit_forced_row', 'omitted or added rows'),
            ('audit', 'call-0003', 'drop_row', 'omitted or added rows'),
            ('audit', 'call-0003', 'structural_false', 'raw audit refused'),
            ('audit', 'call-0003', 'gate_false', 'required audit gate'),
            ('audit', 'call-0003', 'different_raw_bytes', 'raw_result audit digest'),
            ('audit', 'call-0003', 'missing_raw_manifest', 'raw_manifest audit digest'),
        ]
        for tool, slot, mode, message in cases:
            with self.subTest(tool=tool, slot=slot, mode=mode):
                env, result, campaign = self.stops(faults={tool: {slot: mode}}, slot=slot)
                self.assertIn(message, result['stop'])
                directory = slot_dir(env, slot)
                self.assertFalse((directory / 'compaction.json').exists(), 'invalid raw evidence must never be compacted')
                self.assertTrue(result['accounting']['by_status'].get('failed', 0) >= 1)
                self.assertEqual(result['accounting']['optimizer']['status'] in ('settled_failed', 'not_reserved'), True)
                # No final slot was ever charged after invalid evidence.
                finals = [s['id'] for s in env.contract['schedule'] if s['role'] == 'final']
                self.assertTrue(all(read_json(env.root / 'terminal.json')['accounting']['by_status'].get('accepted', 0) < 12 for _ in finals))
                states = journal_rows(env.root)[-1]['state']['slots']
                self.assertTrue(all(states[f] == 'retired' for f in finals))

    def test_partial_native_output_is_preserved_not_adopted(self):
        env, result, _ = self.stops(faults={'native': {'call-0003': 'exit1_partial'}}, slot='call-0003')
        raw = slot_dir(env, 'call-0003') / 'result' / 'result.json'
        self.assertTrue(raw.is_file())  # partial bytes preserved for inspection
        self.assertFalse((slot_dir(env, 'call-0003') / 'raw-audit.json').exists())
        self.assertEqual(journal_rows(env.root)[-1]['state']['slots']['call-0003'], 'failed')

    def test_failed_call_after_reservation_settles_the_reservation_once_without_update(self):
        env, result, campaign = self.stops(faults={'native': {'call-0003': 'exit1_partial'}}, slot='call-0003')
        opt = result['accounting']['optimizer']
        self.assertEqual((opt['status'], opt['reserved'], opt['failed'], opt['completed']), ('settled_failed', 2, 2, 0))
        ops = collections.Counter(a[3] for a in campaign.runner.launches if len(a) > 3 and a[3] in ('reserve', 'update', 'fail'))
        self.assertEqual(ops, collections.Counter(reserve=1, fail=1))
        self.assertFalse(any('r00-update-inputs' in str(p) for p in env.root.rglob('*')))

    def test_no_automatic_retry_every_child_label_launches_once_per_slot(self):
        env, result, campaign = self.stops(faults={'evidence': {'call-0003': 'stale_actor'}}, slot='call-0003')
        counts = collections.Counter((a[a.index(flag)], a[a.index(flag) + 1]) for a in campaign.runner.launches
                                     for flag in ('--scenario', '--preview') if flag in a)
        self.assertGreaterEqual(len(counts), 8)
        self.assertTrue(all(v == 1 for v in counts.values()), counts)
        convert = [a for a in campaign.runner.launches if 'convert' in a]
        self.assertEqual(len({a[a.index('--binding') + 1] for a in convert}), len(convert))
        # a charged slot is never re-charged
        store_rows = [r for r in journal_rows(env.root) if r['event'] == 'native_precharge']
        slots = [r['fields']['slot'] for r in store_rows]
        self.assertEqual(len(slots), len(set(slots)))

    def test_teacher_rows_in_sampled_evidence_and_omitted_forced_rows_are_named(self):
        env, result, _ = self.stops(faults={'evidence': {'call-0003': 'omit_forced_row'}})
        self.assertIn('omitted', result['stop'])
        env, result, _ = self.stops(faults={'evidence': {'call-0003': 'teacher_label'}})
        self.assertIn('never sampled data', result['stop'])


class OptimizerControls(Base):
    def test_failed_reservation_launches_no_sampled_call(self):
        env, result, campaign = self.stops(faults={'learner': {'reserve': 'fail'}})
        states = journal_rows(env.root)[-1]['state']['slots']
        sampled = [s['id'] for s in env.contract['schedule'] if s['phase'] == 'train_sampled']
        self.assertTrue(all(states[i] == 'retired' for i in sampled))
        self.assertTrue(result['accounting']['optimizer']['status'].startswith('settlement_pending:reserve'))
        ops = collections.Counter(a[3] for a in campaign.runner.launches if len(a) > 3 and a[3] in ('reserve', 'update', 'fail'))
        self.assertEqual(ops, collections.Counter(reserve=1))

    def test_failed_update_is_never_repeated_or_adopted(self):
        env, result, campaign = self.stops(faults={'learner': {'update': 'fail'}})
        self.assertTrue(result['accounting']['optimizer']['status'].startswith('settlement_pending:update'))
        ops = collections.Counter(a[3] for a in campaign.runner.launches if len(a) > 3 and a[3] in ('reserve', 'update', 'fail'))
        self.assertEqual(ops, collections.Counter(reserve=1, update=1))
        self.assertIsNone(result['candidate'])
        states = journal_rows(env.root)[-1]['state']['slots']
        self.assertTrue(all(states[s['id']] == 'retired' for s in env.contract['schedule'] if s['role'] == 'final'))
        self.assertEqual(states['call-0003'], 'accepted')  # valid sampled evidence is preserved

    def test_different_or_malformed_float32_weights_from_the_learner_stop_the_campaign(self):
        for mode in ('bad_actor_bits', 'malformed_actor', 'wrong_budget'):
            with self.subTest(mode):
                env, result, campaign = self.stops(faults={'learner': {'update': mode}})
                self.assertIsNone(result['candidate'])
                self.assertTrue(result['accounting']['optimizer']['status'].startswith('settlement_pending:update'))

    def test_no_actor_credit_retires_the_reservation_and_never_updates(self):
        def demand(spec, work):
            spec['credit_requirements']['min_actor_samples'] = 4096
        env, result, campaign = self.stops(prefix='NO_ACTOR_CREDIT', mutate=demand)
        opt = result['accounting']['optimizer']
        self.assertEqual((opt['status'], opt['reserved'], opt['failed']), ('settled_failed', 2, 2))
        self.assertFalse(any(a[3:4] == ['update'] for a in campaign.runner.launches if len(a) > 3))
        self.assertTrue((env.root / 'round-00-credit.json').is_file())
        self.assertIsNone(result['candidate'])

    def test_update_with_no_actor_effect_locks_no_candidate(self):
        env, result, _ = self.stops(prefix='NO_ACTOR_POLICY_EFFECT', faults={'learner': {'update': 'no_change'}})
        self.assertIsNone(result['candidate'])
        self.assertEqual(result['accounting']['optimizer']['status'], 'updated')

    def test_kl_limit_breach_stops_before_any_candidate(self):
        def limit(spec, work):
            spec['credit_requirements']['max_approx_kl'] = 1e-5
        env, result, _ = self.stops(prefix='KL_LIMIT', mutate=limit)
        self.assertIsNone(result['candidate'])


class OrderingAndAccounting(Base):
    def test_concurrent_completion_order_never_changes_canonical_sample_order(self):
        holder = {}

        def accepted(slot):
            path = holder['env'].root / 'journal.jsonl'
            return path.exists() and ('"event":"slot_accepted"' in (text := path.read_text()) and
                                      any('"slot_accepted"' in line and ('"slot":"%s"' % slot) in line for line in text.splitlines()))

        def handler(argv, folder, abort):
            # each pair's first converter step is held until its successor is durably accepted: guaranteed out-of-order completion.
            text = ' '.join(str(a) for a in argv)
            held = next((later for earlier, later in (('call-0001', 'call-0002'), ('call-0003', 'call-0004')) if earlier in text), None)
            if 'convert' in argv and held:
                deadline = time.time() + 30
                while not accepted(held):
                    if time.time() > deadline:
                        return 1, 'deadlock'
                    time.sleep(0.01)
            return fakes.inline_handler(argv, folder, abort)

        env = make(self, rounds=1, pairs=2, finals=1, workers=2)
        holder['env'] = env
        result, campaign = run(env, handler=handler)
        self.assertEqual(result['status'], COMPLETE)
        order = journal_rows(env.root)[-1]['state']['accepted_order']
        self.assertLess(order.index('call-0002'), order.index('call-0001'), 'children really completed out of order')
        self.assertLess(order.index('call-0004'), order.index('call-0003'), 'sampled children really completed out of order')
        episodes = read_json(env.root / 'optimizer' / 'r00-update-inputs' / 'episodes.json')
        self.assertEqual([e['episode_id'] for e in episodes], ['call-0003', 'call-0004'])
        refs = read_json(env.root / 'optimizer' / 'r00-update-inputs' / 'references.json')
        self.assertEqual([e['pair_key'] for e in episodes], [r['pair_key'] for r in refs])
        precharges = [r['fields']['slot'] for r in journal_rows(env.root) if r['event'] == 'native_precharge']
        self.assertEqual(precharges, sorted(precharges), 'precharge must follow canonical slot order')

    def test_workers_bound_is_respected(self):
        active = [0, 0]
        lock = threading.Lock()

        def handler(argv, folder, abort):
            native = '--scenario' in argv
            if native:
                with lock:
                    active[0] += 1
                    active[1] = max(active[1], active[0])
                time.sleep(0.2)
            try:
                return fakes.inline_handler(argv, folder, abort)
            finally:
                if native:
                    with lock:
                        active[0] -= 1

        env = make(self, rounds=1, pairs=4, finals=1, workers=3)
        result, _ = run(env, handler=handler)
        self.assertEqual(result['status'], COMPLETE)
        self.assertLessEqual(active[1], 3)
        self.assertGreaterEqual(active[1], 2)

    def test_first_failure_interrupts_siblings_and_retires_unlaunched_slots(self):
        env, result, _ = self.stops(faults={'native': {'call-0001': 'exit1_partial'}}, rounds=1, pairs=3, finals=1, workers=2)
        states = journal_rows(env.root)[-1]['state']['slots']
        self.assertEqual(states['call-0001'], 'failed')
        self.assertTrue(all(states[s['id']] == 'retired' for s in env.contract['schedule'] if s['role'] == 'final'))
        self.assertEqual(result['accounting']['optimizer']['status'], 'not_reserved')


class DeadlinesAndResources(Base):
    def test_deadline_crossing_during_durable_precharge_launches_nothing_and_keeps_the_charge(self):
        from resilient_training_state import Journal
        clock = FakeClock()
        env = make(self, rounds=1, pairs=2, finals=1, workers=1, now=clock.t)
        original = Journal.commit

        def commit(journal, value, event, **fields):
            result = original(journal, value, event, **fields)
            if event == 'native_precharge' and fields.get('slot') == 'call-0002':
                clock.advance(4000)  # crosses train_cutoff (3600 s) while the durable append runs
            return result

        runner = FunctionRunner(fakes.inline_handler, wall=clock)
        with mock.patch.object(Journal, 'commit', commit):
            result, campaign = run(env, wall=clock, runner=runner)
        self.assertTrue(result['status'].startswith('DEADLINE_CROSSED_DURING_PRECHARGE:call-0002'), result['status'])
        acc = result['accounting']
        self.assertEqual((acc['charged'], acc['accepted'], acc['not_started_deadline']), (2, 1, 1))
        self.assertEqual(acc['charged'] + acc['retired_unlaunched'], acc['scheduled'])
        self.assertFalse(any('call-0002' in ' '.join(a) for a in runner.launches), 'a child launched after the cutoff')
        directory = slot_dir(env, 'call-0002')
        self.assertTrue((directory / 'precharge.json').is_file())
        self.assertEqual(json.loads((directory / 'precharge.json').read_text())['no_refund'], True)
        self.assertFalse((directory / 'attempts').exists() and any((directory / 'attempts').iterdir()))
        self.assertEqual(acc['optimizer']['status'], 'not_reserved')

    def test_cutoff_crossed_while_preparing_the_next_charge_is_also_refused(self):
        clock = FakeClock()
        env = make(self, rounds=1, pairs=2, finals=1, workers=1, now=clock.t)
        runner = FunctionRunner(fakes.inline_handler, wall=clock)
        clock.advance(4000)  # already past train cutoff before the first precharge decision
        with self.assertRaisesRegex(Refused, 'future'):
            run(env, wall=clock, runner=runner)  # preflight: cutoffs must be in the future at launch
        self.assertEqual(runner.launches, [])
        self.assertFalse((env.root / 'journal.jsonl').exists())

    def test_durable_precharge_failure_stays_spent_and_launches_nothing(self):
        from resilient_training_state import Journal
        env = make(self, rounds=1, pairs=2, finals=1, workers=1)
        original = Journal.commit

        def commit(journal, value, event, **fields):
            if event == 'native_precharge' and fields.get('slot') == 'call-0001':
                raise OSError('disk full while appending the precharge')
            return original(journal, value, event, **fields)

        runner = FunctionRunner(fakes.inline_handler)
        with mock.patch.object(Journal, 'commit', commit):
            result, _ = run(env, runner=runner)
        self.assertTrue(result['status'].startswith('PRECHARGE_FAILED:call-0001'), result['status'])
        self.assertEqual(result['accounting']['charged'], 1)
        self.assertEqual(result['accounting']['accepted'], 0)
        self.assertEqual(runner.launches, [])

    def test_exhausted_prospective_budget_refuses_before_launch(self):
        from resilient_training_state import reserve
        with self.assertRaises(ValueError):
            reserve(dict(attempts=1, episodes=1), dict(id='call-0002', kind='train', episodes=1), dict(attempts=1, episodes=1))
        with self.assertRaises(ValueError):  # identities must strictly increase
            reserve(dict(last_attempt_id='call-0002'), dict(id='call-0001', kind='train', episodes=1), dict(attempts=9))

    def test_free_space_floor_stops_mid_run_without_retry(self):
        env = make(self, rounds=1, pairs=2, finals=1, workers=1)
        calls = [0]

        def free():
            calls[0] += 1
            return 10 ** 12 if calls[0] < 60 else 0

        campaign = Campaign(env.root, env.contract, env.sha, runner=FunctionRunner(fakes.inline_handler), free=free)
        result = campaign.execute()
        self.assertTrue(result['status'].startswith('FIRST_FAILURE'), result['status'])
        self.assertIn('free', result['stop'])
        self.assertTrue(result['accounting']['accepted'] < 6)

    def test_free_space_floor_refuses_at_preflight_with_no_output(self):
        env = make(self, rounds=1, pairs=2, finals=1)
        campaign = Campaign(env.root, env.contract, env.sha, runner=FunctionRunner(fakes.inline_handler), free=lambda: 0)
        with self.assertRaisesRegex(Refused, 'free space'):
            campaign.execute()
        self.assertFalse((env.root / 'journal.jsonl').exists())

    def test_child_byte_cap_stops_the_native_call(self):
        def small(spec, work):
            spec['limits']['child_bytes'] = 50000
        env, result, _ = self.stops(mutate=small, slot='call-0001')
        self.assertIn('byte_cap', result['stop'])


class RootReview(Base):
    def native_env(self):
        return make(self, rounds=1, pairs=2, finals=1, mutate=lambda s, w: s.__setitem__('mode', 'native'))

    def test_native_mode_needs_a_receipt_binding_this_exact_contract(self):
        env = self.native_env()
        runner = FunctionRunner(fakes.inline_handler)
        with self.assertRaisesRegex(Refused, 'Root review receipt'):
            Campaign(env.root, env.contract, env.sha, runner=runner).execute()
        wrong = env.work / 'receipt.json'
        wrong.write_text(json.dumps(dict(decision=contract.REVIEW_DECISION, study=env.contract['study'], contract_sha256='0' * 64)))
        with self.assertRaisesRegex(Refused, 'does not bind'):
            Campaign(env.root, env.contract, env.sha, runner=runner, review=wrong).execute()
        self.assertEqual(runner.launches, [])
        self.assertFalse((env.root / 'journal.jsonl').exists())

    def test_bound_receipt_allows_the_run_and_the_result_is_not_labelled_fake(self):
        env = self.native_env()
        receipt = env.work / 'receipt.json'
        receipt.write_text(json.dumps(dict(decision=contract.REVIEW_DECISION, study=env.contract['study'], contract_sha256=env.sha)))
        result = Campaign(env.root, env.contract, env.sha, runner=FunctionRunner(fakes.inline_handler), review=receipt).execute()
        self.assertEqual(result['status'], COMPLETE)
        self.assertNotIn('evidence_class', result)


class RealOwnedProcesses(Base):
    def test_owned_process_trees_complete_a_fake_run(self):
        env = make(self, rounds=1, pairs=2, finals=1, workers=2)
        runner = OwnedRunner()
        result, _ = run(env, runner=runner)
        self.assertEqual(result['status'], COMPLETE, result)
        self.assertEqual(result['runner'], 'owned_process_trees')
        for sub in sorted((env.root / 'cases' / 'call-0001' / 'attempts').glob('*.result.json')):
            self.assertTrue(read_json(sub)['tree_terminal'])

    def test_settlement_after_first_failure_is_not_killed_by_the_abort_that_stopped_the_campaign(self):
        env = make(self, rounds=1, pairs=2, finals=1, workers=1, faults={'native': {'call-0003': 'exit1_partial'}})
        result, _ = run(env, runner=OwnedRunner())
        opt = result['accounting']['optimizer']
        self.assertEqual((opt['status'], opt['reserved'], opt['failed']), ('settled_failed', 2, 2))
        record = read_json(env.root / 'optimizer' / 'r00-fail' / 'attempt.result.json')
        self.assertEqual(record['status'], 'exited')
        self.assertTrue(record['tree_terminal'])

    def test_hung_native_child_is_killed_at_its_awake_allowance_and_not_retried(self):
        def short(spec, work):
            spec['limits']['native_seconds'] = 1
        env = make(self, rounds=1, pairs=2, finals=1, workers=1, faults={'native': {'call-0001': 'hang'}}, mutate=short)
        runner = OwnedRunner()
        result, _ = run(env, runner=runner)
        self.assertIn('awake_allowance', result['stop'])
        record = read_json(env.root / 'cases' / 'call-0001' / 'attempts' / 'native.result.json')
        self.assertEqual(record['status'], 'awake_allowance')
        self.assertTrue(record['tree_terminal'])
        pid = read_json(env.root / 'cases' / 'call-0001' / 'attempts' / 'native' / 'owned.json')['pid']
        self.assertEqual(sum(1 for a in runner.launches if '--scenario' in a), 1)
        self.assertFalse(self.alive(pid))
        self.assertFalse((env.root / 'cases' / 'call-0001' / 'compaction.json').exists())

    @staticmethod
    def alive(pid):
        import subprocess
        import sys
        if sys.platform == 'win32':
            out = subprocess.run(['tasklist', '/FI', 'PID eq %d' % pid], capture_output=True, text=True).stdout
            return str(pid) in out
        import os
        try:
            os.kill(pid, 0)
            return True
        except OSError:
            return False

    def test_owned_runner_maps_an_expired_cutoff_inside_launch_to_not_started(self):
        import sys
        import tempfile
        with tempfile.TemporaryDirectory() as tmp:
            marker = Path(tmp) / 'ran'
            runner = OwnedRunner(wall=lambda: 0.)  # pre-checks think it is early; the owned wrapper sees real time
            result = runner.run([sys.executable, '-c', 'open(%r,"w").write("x")' % str(marker)], Path(tmp) / 'job', cwd=tmp,
                                wall_deadline=time.time() - 1, awake_seconds=5, byte_limit=10 ** 6, measure=lambda: 0,
                                min_free_bytes=0, free_bytes=lambda: 10 ** 12)
            self.assertEqual(result['status'], 'not_started_deadline')
            self.assertFalse(result['started'])
            self.assertFalse(marker.exists())


if __name__ == '__main__':
    unittest.main()
