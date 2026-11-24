"""Contract / prepare / check controls. Nothing here launches a process."""
import copy
import json
import subprocess
import unittest
from pathlib import Path
from unittest import mock

import sys as _sys
from pathlib import Path as _Path
_sys.path.insert(0, str(_Path(__file__).resolve().parent))  # run from any cwd

from test_support import make  # (also fixes sys.path)
from opening_timing import contract, credit
from opening_timing.clock import iso_after
from opening_timing.util import Refused, read_json

HERE = Path(__file__).resolve().parent


class PrepareChecksLaunchNothing(unittest.TestCase):
    def test_audit_helper_drift_is_refused_even_when_main_script_is_unchanged(self):
        from opening_timing.util import pin
        env = make(self, spec_only=True)
        helper = env.work / "audit_helper.py"
        helper.write_text("# sealed helper", encoding="utf-8")
        env.spec["audit"]["proposal_base"]["helpers"] = {"example": pin(helper)}
        out = env.work / "campaign"
        report = contract.prepare(env.spec, out, now=env.now)
        helper.write_text("# changed helper", encoding="utf-8")
        with self.assertRaisesRegex(Refused, "pin drift: audit_helper.py"):
            contract.check(out, report["contract"]["sha256"], now=env.now)

    def test_prepare_and_check_never_create_a_process(self):
        env = make(self, spec_only=True)
        with mock.patch.object(subprocess, 'Popen', side_effect=AssertionError('process launched')):
            out = env.work / 'campaign'
            report = contract.prepare(env.spec, out, now=env.now)
            checked = contract.check(out, report['contract']['sha256'], now=env.now)
        self.assertEqual(report['status'], 'PREPARED_NOT_AUTHORIZED')
        self.assertEqual(checked['launched_processes'], 0)
        self.assertEqual(sorted(p.name for p in out.iterdir()), ['PREPARED.json', 'contract.json'])
        self.assertEqual(checked['native_calls'], 6)

    def test_prepared_package_cannot_be_reused_or_edited_in_place(self):
        env = make(self, spec_only=True)
        out = env.work / 'campaign'
        report = contract.prepare(env.spec, out, now=env.now)
        with self.assertRaises(Refused):
            contract.prepare(env.spec, out, now=env.now)
        (out / 'contract.json').write_text((out / 'contract.json').read_text() + ' ')
        with self.assertRaisesRegex(Refused, 'digest'):
            contract.check(out, report['contract']['sha256'], now=env.now)

    def test_example_native_spec_has_exactly_the_explicit_fields(self):
        spec = read_json(HERE / 'fixtures' / 'example-spec-native.json')
        contract._check_spec(spec)
        self.assertEqual(set(spec), set(contract.TOP_SPEC))
        self.assertEqual(spec['mode'], 'native')


class ExplicitInputsOnly(unittest.TestCase):
    def prepare_with(self, mutate):
        env = make(self, spec_only=True)
        mutate(env.spec, env.work)
        return contract.prepare(env.spec, env.work / 'campaign', now=env.now)

    def test_every_top_level_and_limit_field_is_required(self):
        for key in contract.TOP_SPEC:
            with self.subTest(missing=key):
                with self.assertRaises(Refused):
                    self.prepare_with(lambda s, w, k=key: s.pop(k))
        for key in contract.LIMIT_KEYS:
            with self.subTest(limit=key):
                with self.assertRaises(Refused):
                    self.prepare_with(lambda s, w, k=key: s['limits'].pop(k))

    def test_ppo_and_reward_files_must_state_epochs_advantages_and_every_coefficient(self):
        for filename, key in (('ppo.json', 'epochs'), ('ppo.json', 'advantage_scale'), ('reward.json', 'unassigned_weight')):
            with self.subTest(key=key):
                env = make(self, spec_only=True)
                path = env.work / 'fixture' / filename
                value = json.loads(path.read_text())
                del value[key]
                path.write_text(json.dumps(value))
                with self.assertRaises(Refused):
                    contract.prepare(env.spec, env.work / 'campaign', now=env.now)

    def test_limits_must_equal_the_exact_finite_schedule(self):
        for key, value in (('max_native_calls', 99), ('max_updates', 5), ('max_learning_episodes', 7)):
            with self.subTest(key=key):
                with self.assertRaisesRegex(Refused, 'must equal'):
                    self.prepare_with(lambda s, w, k=key, v=value: s['limits'].__setitem__(k, v))

    def test_tampered_schedule_is_detected(self):
        env = make(self)
        tampered = copy.deepcopy(env.contract)
        tampered['schedule'][0]['simulator_seed'] += 1
        with self.assertRaisesRegex(Refused, 'schedule'):
            contract.validate_contract(tampered, now=env.now)

    def test_teacher_cache_is_a_disabled_gated_extension_point(self):
        with self.assertRaisesRegex(Refused, 'disabled extension point'):
            self.prepare_with(lambda s, w: s.__setitem__('reference_cache', dict(enabled=True, proof=None)))
        with self.assertRaisesRegex(Refused, 'disabled extension point'):
            self.prepare_with(lambda s, w: s.__setitem__('reference_cache', dict(enabled=False, proof='x')))

    def test_only_the_predeclared_final_checkpoint_rule_exists(self):
        with self.assertRaises(Refused):
            self.prepare_with(lambda s, w: s.__setitem__('candidate_rule', 'best_monitoring'))


class SeedsAreSeparateStreams(unittest.TestCase):
    def prepare_with(self, mutate):
        env = make(self, spec_only=True, rounds=2)
        mutate(env.spec)
        return contract.prepare(env.spec, env.work / 'campaign', now=env.now)

    def test_action_seed_may_not_equal_a_physical_seed(self):
        with self.assertRaisesRegex(Refused, 'separate'):
            self.prepare_with(lambda s: s['rounds'][0]['pairs'][0].__setitem__('action_seed', s['rounds'][1]['pairs'][0]['simulator_seed']))

    def test_duplicate_action_seeds_and_repeated_physical_pairs_refused(self):
        with self.assertRaisesRegex(Refused, 'unique'):
            self.prepare_with(lambda s: s['rounds'][0]['pairs'][1].__setitem__('action_seed', s['rounds'][0]['pairs'][0]['action_seed']))
        with self.assertRaisesRegex(Refused, 'repeated'):
            self.prepare_with(lambda s: s['rounds'][1]['pairs'][0].update(simulator_seed=s['rounds'][0]['pairs'][0]['simulator_seed'],
                                                                           template=s['rounds'][0]['pairs'][0]['template']))

    def test_final_seeds_never_overlap_training(self):
        with self.assertRaisesRegex(Refused, 'overlap'):
            self.prepare_with(lambda s: s['final'][0].__setitem__('simulator_seed', s['rounds'][0]['pairs'][0]['simulator_seed']))

    def test_teacher_greedy_action_seed_cannot_collide(self):
        with self.assertRaises(Refused):
            self.prepare_with(lambda s: s.__setitem__('non_sampled_action_seed', s['rounds'][0]['pairs'][0]['simulator_seed']))


class CutoffsAndLimits(unittest.TestCase):
    def prepare_with(self, mutate, now=None):
        env = make(self, spec_only=True)
        mutate(env.spec)
        return contract.prepare(env.spec, env.work / 'campaign', now=env.now if now is None else now)

    def test_cutoffs_need_offsets_future_and_order(self):
        with self.assertRaisesRegex(Refused, 'offset'):
            self.prepare_with(lambda s: s['deadlines'].__setitem__('train_cutoff', '2030-01-01T00:00:00'))
        with self.assertRaisesRegex(Refused, 'ordered'):
            self.prepare_with(lambda s: s['deadlines'].update(train_cutoff=iso_after(500), final_cutoff=iso_after(100)))
        with self.assertRaisesRegex(Refused, 'future'):
            self.prepare_with(lambda s: s['deadlines'].update(train_cutoff=iso_after(-5), final_cutoff=iso_after(10)))
        with self.assertRaisesRegex(Refused, 'seven days'):
            self.prepare_with(lambda s: s['deadlines'].update(final_cutoff=iso_after(8 * 86400)))

    def test_check_refuses_an_expired_contract(self):
        env = make(self)
        with self.assertRaisesRegex(Refused, 'future'):
            contract.check(env.root, env.sha, now=env.now + 10 * 3600)

    def test_storage_forecast_never_assumes_unknowns_are_small(self):
        with self.assertRaisesRegex(Refused, 'forecast'):
            self.prepare_with(lambda s: s['limits'].__setitem__('window_bytes', s['limits']['case_bytes'] * 2))

    def test_ledger_cap_must_cover_the_whole_state_journal_forecast(self):
        with self.assertRaisesRegex(Refused, 'forecast'):
            self.prepare_with(lambda s: s['limits'].__setitem__('ledger_bytes', 20000))

    def test_worker_bound_and_retention_references(self):
        with self.assertRaises(Refused):
            self.prepare_with(lambda s: s['limits'].__setitem__('workers', 99))
        with self.assertRaises(Refused):
            self.prepare_with(lambda s: s['retention'].__setitem__('diagnostic_slots', [999]))
        with self.assertRaises(Refused):
            self.prepare_with(lambda s: s['retention'].__setitem__('pinned_case_ids', ['call-9999']))

    def test_free_space_floor_is_checked_without_launching(self):
        env = make(self)
        with mock.patch('shutil.disk_usage', return_value=mock.Mock(free=1024)):
            with self.assertRaisesRegex(Refused, 'free space'):
                contract.check(env.root, env.sha, now=env.now)


class IdentityJoins(unittest.TestCase):
    def prepare_with(self, mutate):
        env = make(self, spec_only=True)
        mutate(env.spec, env.work)
        return contract.prepare(env.spec, env.work / 'campaign', now=env.now)

    def rewrite(self, work, name, edit):
        path = work / 'fixture' / (name + '.json')
        value = json.loads(path.read_text())
        edit(value)
        path.write_text(json.dumps(value))

    def test_checkpoint_must_be_fresh_with_exact_budget(self):
        with self.assertRaisesRegex(Refused, 'fresh'):
            self.prepare_with(lambda s, w: self.rewrite(w, 'checkpoint', lambda v: v['budget'].update(reserved=1)))
        with self.assertRaisesRegex(Refused, 'fresh'):
            self.prepare_with(lambda s, w: self.rewrite(w, 'checkpoint', lambda v: v.update(updates=1)))
        with self.assertRaisesRegex(Refused, 'declared learning-episode budget'):
            self.prepare_with(lambda s, w: self.rewrite(w, 'checkpoint', lambda v: v['budget'].update(max_episodes=99)))

    def test_checkpoint_actor_must_match_registered_actor_by_f32_bits(self):
        def different(v):
            v['actor']['parameters'][3] = v['actor']['parameters'][3] + 1e-3
        with self.assertRaisesRegex(Refused, 'f32 bits'):
            self.prepare_with(lambda s, w: self.rewrite(w, 'checkpoint', different))

    def test_equal_f32_bits_with_different_decimal_text_is_the_same_actor(self):
        env = make(self, spec_only=True)
        actor = json.loads((env.work / 'fixture' / 'actor.json').read_text())
        wide = copy.deepcopy(actor)
        wide['parameters'] = [x * (1 + 1e-10) for x in actor['parameters']]  # different decimal text, same f32 bits
        self.assertNotEqual(wide['parameters'], actor['parameters'])
        self.assertTrue(credit.same_actor(actor, wide))
        near = copy.deepcopy(actor)
        near['parameters'][5] = float(near['parameters'][5]) * (1 + 1e-6)  # differs in f32 bits
        self.assertFalse(credit.same_actor(actor, near))

    def test_malformed_actor_weights_refused(self):
        env = make(self, spec_only=True)
        actor = json.loads((env.work / 'fixture' / 'actor.json').read_text())
        for label, edit in (('nan', lambda p: p.__setitem__(1, float('nan'))), ('inf', lambda p: p.__setitem__(1, float('inf'))),
                            ('string', lambda p: p.__setitem__(1, '0.1')), ('bool', lambda p: p.__setitem__(1, True)),
                            ('f32_overflow', lambda p: p.__setitem__(1, 1e39)), ('short', lambda p: p.pop()),
                            ('long', lambda p: p.append(0.))):
            with self.subTest(label):
                bad = copy.deepcopy(actor)
                edit(bad['parameters'])
                with self.assertRaises(Refused):
                    credit.model_check(bad)
        bad = copy.deepcopy(actor)
        bad['action_names'] = ['defer', 'power', 'mex', 'llt']
        with self.assertRaises(Refused):
            credit.model_check(bad)

    def test_nonfinite_json_text_and_duplicate_keys_refused_on_read(self):
        env = make(self, spec_only=True)
        path = env.work / 'fixture' / 'actor.json'
        path.write_text('{"parameters": [NaN]}')
        with self.assertRaises(Refused):
            read_json(path)
        path.write_text('{"a": 1, "a": 2}')
        with self.assertRaisesRegex(Refused, 'duplicate'):
            read_json(path)

    def test_reward_identity_must_bind_ppo_config(self):
        with self.assertRaises(Refused):
            self.prepare_with(lambda s, w: s['model'].__setitem__('reward_identity', 'ach-opening-reward:' + '0' * 64))

    def test_template_must_leave_candidate_unbound_and_match_horizon_and_scoring(self):
        def edit(name, fn):
            return lambda s, w: self.rewrite_template(w, fn)
        with self.assertRaises(Refused):
            self.prepare_with(lambda s, w: self.rewrite_template(w, lambda c: c['investment_policy_per_side'].__setitem__(0, dict(behavior='teacher'))))
        with self.assertRaises(Refused):
            self.prepare_with(lambda s, w: self.rewrite_template(w, lambda c: c.__setitem__('max_ticks', 450)))
        with self.assertRaises(Refused):
            self.prepare_with(lambda s, w: self.rewrite_template(w, lambda c: c.__setitem__('temporal_scoring', dict(weight=2))))

    def rewrite_template(self, work, fn):
        path = work / 'fixture' / 'D-A-scenario.json'
        value = json.loads(path.read_text())
        fn(value)
        path.write_text(json.dumps(value))

    def test_pin_drift_after_prepare_is_refused(self):
        env = make(self)
        path = Path(env.contract['model']['reward']['path'])
        path.write_text(path.read_text() + ' ')
        with self.assertRaisesRegex(Refused, 'pin drift'):
            contract.check(env.root, env.sha, now=env.now)

    def test_fake_mode_requires_the_checked_in_fake_tools(self):
        def swap(s, w):
            other = w / 'tools' / 'other.py'
            other.write_text('print(1)\n')
            s['tools']['native']['path'] = str(other)
        with self.assertRaisesRegex(Refused, 'fake'):
            self.prepare_with(swap)

    def test_native_source_identities_must_be_the_five_supplied_ones(self):
        with self.assertRaisesRegex(Refused, 'source_identities'):
            self.prepare_with(lambda s, w: s['source_identities'].pop('native_map_identity'))
        with self.assertRaisesRegex(Refused, 'source_identities'):
            self.prepare_with(lambda s, w: s['source_identities'].__setitem__('catalog_identity', 'fnv1a64:1'))


if __name__ == '__main__':
    unittest.main()
