"""Synthetic native-shaped evidence for outpost resource and sampled-time claims."""
import copy
import importlib.util
import unittest


def fixture():
    catalog = {'unit_catalog': {
        'raider': {'metal_cost': 100, 'energy_cost': 600, 'build_time': 40, 'simulation': {'weapons': [{}]}},
        'gun': {'metal_cost': 80, 'energy_cost': 1200, 'build_time': 60, 'simulation': {'weapons': [{}]}},
        'wall': {'metal_cost': 10, 'energy_cost': 0, 'build_time': 10, 'simulation': {'weapons': []}},
        'mex': {'metal_cost': 50, 'energy_cost': 600, 'build_time': 30, 'simulation': {'weapons': []}}}}
    request = dict(case_id='outpost', seed=31, max_ticks=600, sample_stride=30,
        attackers=[dict(definition='raider', position=[-10, 5])],
        defenders=[dict(definition='gun', position=[4, 4]), dict(definition='wall', position=[2, 2])],
        protected_nodes=[0, 1], extractor_definition='mex', attack_goal=[5, 5],
        mission={'kind': 'protect_extractors'}, region={'min': [0, 0], 'max': [10, 10]})
    def actor(entity, side, definition, position):
        return dict(entity=entity, side=side, definition=definition, position=position, health=100)
    frames = []
    for seconds in range(21):
        units = [actor(1, 1, 'raider', [5, 5] if seconds >= 5 else [-10, 5]), actor(5, 0, 'wall', [2, 2])]
        if seconds < 3: units.append(actor(2, 0, 'mex', [3, 3]))
        if seconds < 6: units.append(actor(3, 0, 'mex', [7, 7]))
        if seconds < 5: units.append(actor(4, 0, 'gun', [4, 4]))
        frames.append(dict(tick=seconds * 30, units=units))
    result = dict(fitness_qualified=True, ticks=600, attacker_losses={'metal': 0, 'energy': 0},
        extractors=[dict(node_index=0, entity=2, expected_metal_per_second=9, metal_generated=27, survived=False, productive_seconds=999),
                    dict(node_index=1, entity=3, expected_metal_per_second=1, metal_generated=6, survived=False, productive_seconds=999)], frames=frames)
    return request, result, catalog


class AssessmentTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        if importlib.util.find_spec('defense_workshop_assessment'):
            import defense_workshop_assessment
            cls.metrics = defense_workshop_assessment

    def setUp(self):
        self.assertTrue(hasattr(self, 'metrics'), 'pure outpost assessment module is required')
        self.request, self.result, self.catalog = fixture()

    def assess(self):
        return self.metrics.assess_trial(self.request, self.result, self.catalog)

    def test_richness_weighted_destruction_and_actual_income(self):
        metric = self.assess()
        self.assertEqual(metric['production']['initial_metal_per_second'], 10)
        self.assertEqual(metric['production']['metal_generated'], 33)
        self.assertEqual(metric['production']['metal_denied'], 167)
        self.assertEqual(metric['goals']['deny_50']['time_bounds'], {'lower': 2., 'upper': 3.})
        self.assertEqual(metric['goals']['destroy_extractors']['time_bounds'], {'lower': 5., 'upper': 6.})
        self.assertEqual(metric['force']['committed']['resource_value'], 110)
        self.assertEqual(metric['force']['lost']['resource_value'], 0)
        self.assertEqual(metric['force']['surviving_resource_value'], 110)

    def test_loss_energy_conversion_and_independent_work(self):
        self.result['attacker_losses'] = {'metal': 50, 'energy': 120}
        metric = self.assess()
        self.assertEqual(metric['force']['lost']['resource_value'], 52)
        self.assertEqual(metric['force']['committed']['build_work'], 40)

    def test_foothold_is_sampled_hold_after_all_assets_clear_and_ignores_wall(self):
        goal = self.assess()['goals']['foothold']
        self.assertEqual(goal['status'], 'success')
        self.assertEqual(goal['time_seconds'], 16)
        self.assertIn('sampled', self.assess()['foothold']['label'])

    def test_hold_missing_frame_or_actor_evidence_cannot_succeed(self):
        self.result['frames'] = [f for f in self.result['frames'] if f['tick'] != 300]
        self.assertNotEqual(self.assess()['goals']['foothold']['status'], 'success')
        self.result['frames'] = []
        self.assertEqual(self.assess()['goals']['foothold']['status'], 'unknown')

    def test_hold_horizon_and_reentry_reset(self):
        self.result['frames'] = self.result['frames'][:13]
        self.result['ticks'] = 360
        self.assertNotEqual(self.assess()['goals']['foothold']['status'], 'success')
        self.request, self.result, self.catalog = fixture()
        self.result['frames'][11]['units'][0]['position'] = [-10, 5]
        self.assertEqual(self.assess()['goals']['foothold']['status'], 'not_observed')

    def test_no_targets_unqualified_or_missing_income_never_frontier_success(self):
        self.result['fitness_qualified'] = False
        metric = self.assess()
        self.assertEqual(metric['goals']['destroy_extractors']['status'], 'unknown')
        self.request, self.result, self.catalog = fixture()
        self.request['protected_nodes'] = []
        self.result['extractors'] = []
        self.assertEqual(self.assess()['goals']['foothold']['status'], 'unknown')
        self.request, self.result, self.catalog = fixture()
        del self.result['extractors'][0]['expected_metal_per_second']
        self.assertEqual(self.assess()['goals']['deny_25']['status'], 'unknown')

    def test_missing_target_actor_and_survival_contradiction_cannot_create_foothold(self):
        self.result['extractors'][0]['entity'] = 999
        self.assertEqual(self.assess()['goals']['foothold']['status'], 'unknown')
        self.request, self.result, self.catalog = fixture()
        self.result['extractors'][0]['survived'] = True
        self.assertNotEqual(self.assess()['goals']['foothold']['status'], 'success')

    def test_native_loss_observations_survive_failed_control_without_profile_wins(self):
        self.result['fitness_qualified'] = False
        pair = self.metrics.assess_pair(self.request, self.result, {'status':'failed'}, self.catalog)
        self.assertEqual(pair['defended']['production']['metal_generated'], 33)
        self.assertEqual(pair['defended']['force']['committed']['resource_value'], 110)
        report = self.metrics.build_assessment([{'index':0,'assessment':pair}], defense_cost={},context={})
        self.assertEqual(report['goals']['destroy_extractors']['defended'], [])
        self.assertEqual(report['profiles'][1]['defended']['coverage']['unknown'], 1)

    def test_failed_receipts_and_truncated_horizon_never_fabricate_observation(self):
        pair = self.metrics.assess_pair(self.request, {'status':'failed','result':[]}, {}, self.catalog)
        self.assertFalse(pair['defended']['qualified'])
        self.assertIsNone(pair['defended']['force']['lost'])
        self.result['ticks'] = 900
        self.assertFalse(self.assess()['qualified'])

    def test_paired_income_requires_matching_target_richness(self):
        bare = copy.deepcopy(self.result)
        bare['extractors'][0]['expected_metal_per_second'] = 8
        pair = self.metrics.assess_pair(self.request, self.result, bare, self.catalog)
        self.assertFalse(pair['incremental']['qualified'])
        self.assertIsNone(pair['incremental']['metal_preserved'])
        report = self.metrics.build_assessment([{'index':0,'assessment':pair}],defense_cost={},context={})
        self.assertEqual(report['coverage']['both_native_qualified'], 1)
        self.assertEqual(report['coverage']['paired_qualified'], 0)

    def test_missing_goal_evidence_is_visible_in_report_coverage(self):
        pair = self.metrics.assess_pair(self.request, self.result, self.result, self.catalog)
        for side in ('defended', 'bare'):
            pair[side]['goals']['deny_25']['status'] = 'unknown'
        report = self.metrics.build_assessment([{'index':0,'assessment':pair}], defense_cost={},context={})
        self.assertEqual(report['coverage']['goals']['deny_25']['defended']['unknown'], 1)

    def test_native_neutral_corpses_preserve_timing_evidence(self):
        self.result['frames'][5]['units'].append(dict(entity=99,side=255,definition='gun_dead',position=[4,4],health=80))
        self.assertEqual(self.assess()['goals']['foothold']['status'], 'success')

    def test_reused_slot_neutral_wreck_is_distinct_from_full_entity_identity(self):
        initial_id, wreck_id = (1 << 32) | 2, (2 << 32) | 2
        self.result['extractors'][0]['entity'] = initial_id
        for frame in self.result['frames']:
            for unit in frame['units']:
                if unit['entity'] == 2:
                    unit['entity'] = initial_id
            if frame['tick'] >= 90:
                frame['units'].append(dict(entity=wreck_id,side=255,definition='mex_dead',position=[3,3],health=100))
        metric = self.assess()
        self.assertEqual(metric['goals']['deny_50']['time_bounds'], {'lower':2.,'upper':3.})
        self.assertEqual(metric['goals']['foothold']['status'], 'success')
        self.assertEqual(metric['force']['mobilized_resource_seconds']['estimate'], 2200)

    def test_extreme_frame_coordinate_is_unknown_without_overflow(self):
        self.result['frames'][5]['units'][0]['position'] = [10 ** 400, 0]
        self.assertEqual(self.assess()['goals']['foothold']['status'], 'unknown')

    def test_native_float_accumulation_tolerance_preserves_income_qualification(self):
        for ex in self.result['extractors']:
            ex['metal_generated'] = ex['expected_metal_per_second'] * 20 * (1 + 5.3e-8)
        self.assertTrue(self.assess()['production']['qualified'])

    def test_goal_confirmation_losses_exclude_later_losses_from_profile(self):
        self.result['attacker_losses'] = {'metal':100,'energy':600}
        for frame in self.result['frames']:
            if frame['tick'] >= 540:
                frame['units'] = [u for u in frame['units'] if u['entity'] != 1]
                frame['units'].append(dict(entity=(2 << 32) | 1, side=255,definition='raider_dead',position=[5,5],health=100))
        metric = self.assess()
        self.assertEqual(metric['force']['lost']['resource_value'], 110)
        self.assertEqual(metric['goals']['deny_25']['loss_resource_value'], 0)
        self.assertEqual(metric['goals']['deny_25']['loss_bounds'], {'lower':0,'upper':0})
        report = self.metrics.build_assessment([{'id':'late-loss','index':0,'assessment':{'defended':metric}}],defense_cost={},context={})
        point = report['goals']['deny_25']['defended'][0]
        self.assertEqual(point['loss_resource_value'], 0)
        self.assertEqual(point['final_loss_resource_value'], 110)
        self.assertEqual(report['profiles'][0]['defended']['status'], 'observed acceptable attack')

    def test_goal_loss_interval_retains_attrition_between_destruction_samples(self):
        self.request['attackers'].append(dict(definition='raider',position=[-10,6]))
        for frame in self.result['frames']:
            frame['units'].append(dict(entity=6,side=1,definition='raider',position=[5,5],health=100))
            if frame['tick'] >= 90:
                frame['units'] = [u for u in frame['units'] if u['entity'] != 1]
        self.result['attacker_losses'] = {'metal':100,'energy':600}
        goal = self.assess()['goals']['deny_50']
        self.assertEqual(goal['loss_bounds'], {'lower':0,'upper':110})
        self.assertEqual(goal['loss_resource_value'], 110)
        self.assertIn('confirmation', goal['loss_basis'])

    def test_missing_attacker_frame_costs_exclude_goal_frontier_with_unknown_coverage(self):
        for frame in self.result['frames']:
            for unit in frame['units']:
                if unit['entity'] == 1:
                    unit['definition'] = 'unknown-native-definition'
        metric = self.assess()
        self.assertEqual(metric['goals']['deny_25']['status'], 'success')
        self.assertIsNone(metric['goals']['deny_25']['loss_resource_value'])
        report = self.metrics.build_assessment([{'index':0,'assessment':{'defended':metric}}],defense_cost={},context={})
        self.assertEqual(report['goals']['deny_25']['defended'], [])
        self.assertEqual(report['profiles'][0]['defended']['coverage']['unknown'], 1)

    def test_surviving_extractors_do_not_supply_productive_seconds_death_times(self):
        self.result['extractors'][1]['survived'] = True
        self.result['frames'] = []
        metric = self.assess()
        self.assertEqual(metric['production']['final_lost_fraction'], .9)
        self.assertIsNone(metric['production']['extractors'][0]['death_time_bounds'])
        self.assertNotEqual(metric['goals']['deny_25']['status'], 'success')

    def test_pair_preserved_income_and_unqualified_control_separate(self):
        bare = copy.deepcopy(self.result)
        bare['extractors'][0]['metal_generated'] = 9
        pair = self.metrics.assess_pair(self.request, self.result, bare, self.catalog)
        self.assertEqual(pair['incremental']['metal_preserved'], 18)
        bare['fitness_qualified'] = False
        pair = self.metrics.assess_pair(self.request, self.result, bare, self.catalog)
        self.assertFalse(pair['incremental']['qualified'])
        self.assertIsNone(pair['incremental']['metal_preserved'])
        self.assertEqual(pair['defended']['goals']['destroy_extractors']['status'], 'success')

    def row(self, index, commitment, loss, seconds, qualified=True):
        pair = self.metrics.assess_pair(self.request, self.result, self.result, self.catalog)
        for side in ('defended', 'bare'):
            metric = pair[side]
            metric['qualified'] = qualified
            metric['attack_signature'] = str(index)
            metric['force']['committed']['resource_value'] = commitment
            metric['force']['lost']['resource_value'] = loss
            for goal in metric['goals'].values():
                goal.update(status='success' if qualified else 'unknown', time_seconds=seconds, time_bounds={'lower': seconds-1, 'upper': seconds})
                goal.update(loss_resource_value=loss,loss_bounds={'lower':loss,'upper':loss},loss_basis='sampled goal confirmation')
        return dict(id=str(index), index=index, percent=50+index*10, approach_id='registered', actual_cost=commitment, outcome='broken', qualified=qualified, paired_qualified=qualified, assessment=pair)

    def report(self, rows=None):
        return self.metrics.build_assessment(rows or [self.row(0, 110, 0, 16)], defense_cost={'resource_value':100}, context=self.context())

    def context(self):
        return dict(case_id='case',mission={'kind':'protect_extractors'},protected_nodes=[0,1],region={'min':[0,0],'max':[10,10]},map_sha256='map',catalog_sha256='catalog',executable_sha256='exe',seed=31,threat='raiders',max_ticks=600,approaches=['registered'],occupation_seconds=10)

    def test_pareto_retains_tradeoffs_excludes_unknown_and_dominated(self):
        report = self.report([self.row(0,100,20,20), self.row(1,200,0,10), self.row(2,200,30,30), self.row(3,1,0,1,False)])
        self.assertEqual([p['trial_id'] for p in report['goals']['deny_25']['defended']], ['0','1'])
        self.assertEqual(report['profiles'][0]['defended']['selected']['trial_id'], '1')
        self.assertEqual(report['profiles'][1]['defended']['selected']['trial_id'], '0')
        self.assertEqual(report['coverage']['unknown'], 1)

    def test_profile_absence_is_not_deterred(self):
        report = self.report([self.row(0,100,50,20)])
        self.assertEqual(report['profiles'][0]['defended']['status'], 'no observed acceptable attack')
        self.assertIsNone(report['profiles'][0]['defended']['selected'])

    def test_compare_strict_context_and_matching_attack_coverage(self):
        report = self.report()
        changed = copy.deepcopy(report)
        changed['defense_cost']['resource_value'] = 10
        self.assertTrue(self.metrics.compare_assessments(report,changed)['compatible'])
        for key in self.context():
            changed = copy.deepcopy(report)
            changed['context'][key] = 'different'
            comparison = self.metrics.compare_assessments(report,changed)
            self.assertFalse(comparison['compatible'], key)
            self.assertIn(key, ' '.join(comparison['reasons']))
        changed = self.report([self.row(1,200,0,10)])
        comparison = self.metrics.compare_assessments(report, changed)
        self.assertEqual(comparison['coverage']['matched'], 0)
        self.assertIsNone(comparison['aggregate_winner'])

    def test_comparison_rejects_missing_or_old_loss_method(self):
        report = self.report()
        self.assertEqual(report['method_id'], 'outpost-v1-goal-confirmation-losses')
        reference = copy.deepcopy(report)
        del reference['method_id']
        comparison = self.metrics.compare_assessments(report, reference)
        self.assertFalse(comparison['compatible'])
        self.assertIn('reassess', ' '.join(comparison['reasons']))

    def test_signature_ignores_defense_layout_but_matches_actual_staged_force(self):
        original = self.assess()['attack_signature']
        self.request['defenders'] = []
        self.assertEqual(self.assess()['attack_signature'], original)
        self.request['attackers'][0]['position'] = [-20,5]
        self.assertNotEqual(self.assess()['attack_signature'], original)

    def test_matched_comparison_deltas_require_qualified_native_evidence(self):
        report = self.report()
        reference = copy.deepcopy(report)
        reference['trials'][0]['assessment']['defended']['production']['metal_generated'] = 3
        comparison = self.metrics.compare_assessments(report, reference)
        effect = comparison['matched_attacks'][0]['effects'][0]
        self.assertEqual(effect['metal_generated_delta'], 30)
        reference['trials'][0]['assessment']['defended']['qualified'] = False
        effect = self.metrics.compare_assessments(report, reference)['matched_attacks'][0]['effects'][0]
        self.assertFalse(effect['qualified'])
        self.assertIsNone(effect['metal_generated_delta'])


if __name__ == '__main__':
    unittest.main()
