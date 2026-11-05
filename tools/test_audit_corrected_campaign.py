"""Pure tests for the ACH-1175 audit: synthetic temp campaigns, no native process, no real run."""
import json
from pathlib import Path
import tempfile
import unittest

import audit_corrected_campaign as audit


def put(path, value):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(value), encoding='utf-8')


def candidate(branch, version, scores, success):
    results = {f'case-{i:04d}': {'score': scores[i], 'success': success[i], 'requested_mission': 'raid'} for i in range(len(scores))}
    return {'id': f'{branch}{version}'.ljust(12, '0'), 'branch': branch, 'version': version, 'status': 'qualified',
            'mean_score': sum(scores) / len(scores), 'results': results, 'actor': 'missing.json'}


def registry(*candidates):
    return {'schema': 1, 'panel_ids': sorted(candidates[0]['results']), 'candidates': {c['id']: c for c in candidates}}


class Statistics(unittest.TestCase):
    def test_distribution_skips_unknown_values_and_never_invents_zero(self):
        self.assertEqual(audit.dist([]), {'count': 0})
        self.assertEqual(audit.dist([None, float('nan'), 'x']), {'count': 0})
        summary = audit.dist([1.0, None, 3.0])
        self.assertEqual((summary['count'], summary['min'], summary['max'], summary['mean']), (2, 1.0, 3.0, 2.0))

    def test_success_flips_account_for_score_movement(self):
        a = candidate('pipeline', 0, [1000.0, 5.0, 3.0], [True, False, False])
        b = candidate('pipeline', 1, [4.0, 1000.0, 3.5], [False, True, False])
        flips = audit.flip_attribution(registry(a, b))['pipeline']
        self.assertEqual(flips['total_flip_events'], 2)
        self.assertEqual(flips['cases_that_ever_flip'], 2)
        total = 996.0 + 995.0 + 0.5
        self.assertAlmostEqual(flips['share_of_absolute_score_movement_from_success_flips'], (996.0 + 995.0) / total)

    def test_paired_delta_counts_success_gained_and_lost(self):
        a = candidate('pipeline', 0, [10.0, 1000.0, 0.0], [False, True, False])
        b = candidate('pipeline', 1, [1000.0, 0.0, 0.0], [True, False, False])
        strata = {f'case-{i:04d}': {'mission': 'raid', 'army': '1-3', 'regime': 'parity'} for i in range(3)}
        result = audit.paired(registry(a, b), strata, a, b)
        self.assertEqual((result['success_gained'], result['success_lost'], result['improved'], result['worsened']), (1, 1, 1, 1))
        self.assertAlmostEqual(result['mean_delta'], (990.0 - 1000.0) / 3)
        self.assertEqual(result['by_stratum']['mission']['raid']['cases'], 3)

    def test_instability_counts_direction_reversals_on_complete_evaluations_only(self):
        points = [{'complete': True, 'mean_score': s} for s in (1, 3, 2, 4, 3)]
        points.insert(2, {'complete': False, 'mean_score': 99})
        result = audit.instability(points)
        self.assertEqual((result['evaluated'], result['direction_reversals']), (5, 3))

    def test_army_bins_and_unknown(self):
        self.assertEqual([audit.army_bin(n) for n in (1, 3, 4, 20, 21, 100, 101, None)],
                         ['1-3', '1-3', '4-20', '4-20', '21-100', '21-100', '>100', None])


class Telemetry(unittest.TestCase):
    def test_idle_fraction_uses_accounted_slot_time_only(self):
        state = {'pipeline_idle': {'slot_seconds': {'a': 30.0, 'b': 10.0}, 'busy_slot_seconds': 60.0},
                 'native_resources': {'pipeline': {'cpu_seconds': 50.0, 'wall_seconds': 100.0}, 'batch': {}}}
        result = audit.telemetry(state)
        self.assertAlmostEqual(result['pipeline_idle_fraction_of_accounted_slot_time'], 0.4)
        self.assertAlmostEqual(result['pipeline_cpu_per_wall'], 0.5)
        self.assertIsNone(result['batch_cpu_per_wall'])

    def test_missing_accounting_stays_unknown(self):
        self.assertIsNone(audit.telemetry({})['pipeline_idle_fraction_of_accounted_slot_time'])


class CohortIntegrity(unittest.TestCase):
    def campaign(self, base, drop_member=False, reuse_seed=False, leave_discard=0):
        run = Path(base) / 'run'
        snapshots = {0: 'snap0', 1: 'snap1'}
        all_used = []
        for index in (0, 1):
            members = [{'index': m, 'member_id': f'c{index:06d}-m{m:03d}', 'scenario': f'x/s{index}{m}.json',
                        'seed': 1000 * index + m, 'sampler_seed': 7000 * index + m} for m in range(2)]
            put(run / 'pipeline' / 'cohorts' / f'cohort-{index:06d}.json',
                {'index': index, 'members': members, 'parent': {'snapshot': snapshots[index], 'snapshot_sha256': f'h{index}'}})
            used = []
            for m, member in enumerate(members):
                job = f'pipeline-rollout-{index * 10 + m:08d}'
                seed = member['seed'] if not (reuse_seed and index == 1 and m == 1) else members[0]['seed']
                put(run / 'requests' / f'{job}.json', {'seed': seed, 'sampler_seed': member['sampler_seed'] if seed == member['seed'] else members[0]['sampler_seed'],
                                                        'scenario': member['scenario'], 'snapshot': snapshots[index], 'job_id': job})
                used.append(job)
            if drop_member and index == 1:
                used = used[:1]
            all_used = all_used + used
            put(run / 'jobs' / f'pipeline-update-{index:08d}' / 'output' / 'result.json',
                {'model_version': index + 1, 'accepted_episodes': len(used)})
            put(run / 'jobs' / f'pipeline-update-{index:08d}' / 'output' / 'checkpoint.json',
                {'used_job_ids': list(all_used), 'parent_snapshot_sha256': f'h{index}', 'model_version': index + 1})
        return run, {'pipeline': {'discarded_experiences': leave_discard}}

    def test_clean_cumulative_lineage_is_two_full_cohorts(self):
        with tempfile.TemporaryDirectory() as base:
            run, state = self.campaign(base)
            result = audit.cohort_integrity(run, {}, state)
            self.assertTrue(result['ok'], result['findings'])
            self.assertEqual((result['fully_consumed_cohorts'], result['consumed_sizes']['max']), (2, 2))

    def test_short_cohort_is_reported(self):
        with tempfile.TemporaryDirectory() as base:
            run, state = self.campaign(base, drop_member=True)
            result = audit.cohort_integrity(run, {}, state)
            self.assertFalse(result['ok'])
            self.assertTrue([f for f in result['findings'] if 'declared member set' in f['problem']])

    def test_member_consumed_twice_is_reported(self):
        with tempfile.TemporaryDirectory() as base:
            run, state = self.campaign(base, reuse_seed=True)
            result = audit.cohort_integrity(run, {}, state)
            self.assertFalse(result['ok'])
            self.assertTrue([f for f in result['findings'] if 'twice' in f['problem'] or 'declared member set' in f['problem']])

    def test_a_recorded_discard_fails_the_audit(self):
        with tempfile.TemporaryDirectory() as base:
            run, state = self.campaign(base, leave_discard=3)
            self.assertFalse(audit.cohort_integrity(run, {}, state)['ok'])


class ReadOnly(unittest.TestCase):
    def test_cli_writes_only_the_requested_output(self):
        source = Path(audit.__file__).read_text(encoding='utf-8')
        for forbidden in ('subprocess', 'shutil.rmtree', 'os.remove', '.unlink(', 'write_bytes('):
            self.assertNotIn(forbidden, source)
        self.assertEqual(source.count('.write_text('), 1)


if __name__ == '__main__':
    unittest.main()
