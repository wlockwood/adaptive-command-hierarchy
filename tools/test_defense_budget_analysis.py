"""Offline analysis contracts; no native calls or modifications to run evidence."""
import importlib.util
import json
from pathlib import Path
import tempfile
import unittest


class BudgetAnalysisTests(unittest.TestCase):
    def setUp(self):
        self.assertIsNotNone(importlib.util.find_spec('defense_budget_analysis'),
                             'offline analysis module is missing')
        import defense_budget_analysis
        self.m = defense_budget_analysis

    def fixture(self, root):
        run = root / 'run'
        worker = run / 'worker-00'
        worker.mkdir(parents=True)
        contexts = [dict(case_index=0, archetype='assault', curve_index=0,
                         level=i, seed=31 if i % 2 == 0 else 47,
                         attack_cost=dict(metal=100*(i+1), energy=600,
                                          build_work=20*(i+1), resource_value=110+100*i))
                    for i in range(4)]
        cost = dict(metal=300, energy=1200, build_work=900, resource_value=320)
        plan = dict(schema_version=1, energy_per_metal=60,
                    cases=[dict(id='neck-deny', mission='deny_region', max_ticks=900,
                                protected_nodes=[])], contexts=contexts,
                    designs=[dict(id='one-hlt', counts=dict(armhlt=1), cost=cost,
                                  out_of_core=False, match_group=[1, 2],
                                  variants={'0':dict(cost=cost, defenders=[],
                                                     template=dict(clear_gap=0))})],
                    planned_trials=8, strict_caps=dict(resource_value=1600, build_work=4500))
        (run/'plan.json').write_text(json.dumps(plan))
        (run/'receipt.json').write_text(json.dumps(dict(design_count=1, planned_calls=8)))
        records = []
        for design in (None, 0):
            for context, c in enumerate(contexts):
                broken = design is None or context == 0
                result = dict(case_id='neck-deny', seed=c['seed'], ticks=900,
                              fitness_qualified=True, breakthroughs=int(broken))
                record = dict(job_id=len(records), role='control' if design is None else 'defense',
                              design_index=design, context_index=context, worker=0,
                              call=len(records)+1, status='ok', result=result,
                              input_sha256=f'{design}-{context}', outcome='resisted')
                if design is not None:
                    record['fitness'] = dict(score=5+context)
                records.append(record)
        self.save(worker, records)
        return run, worker, records

    @staticmethod
    def save(worker, records):
        (worker/'results-00000.jsonl').write_text(''.join(json.dumps(r)+'\n' for r in records))

    def test_unknowns_cannot_be_false_resistance_and_observed_break_is_retained(self):
        with tempfile.TemporaryDirectory() as td:
            run, worker, records = self.fixture(Path(td))
            records[4]['status'] = 'unqualified'
            records[4]['result']['fitness_qualified'] = False
            records[5]['status'] = 'unqualified'
            records[5]['result']['fitness_qualified'] = False
            records[2]['status'] = 'unqualified'
            records[2]['result']['fitness_qualified'] = False
            self.save(worker, records)
            result = self.m.analyze_campaign(run)
            points = result['designs'][0]['points']
            self.assertEqual([p['outcome'] for p in points], ['unknown','unknown','unknown','resisted'])
            self.assertTrue(points[0]['observed_mission_failure'])
            self.assertEqual(result['designs'][0]['outcome_counts']['unknown'], 3)
            self.assertTrue(all(c['incomplete'] for c in result['curves']))
            self.assertEqual(result['conditional_cost_band_leaders'], [])

    def test_curves_keep_seeds_actual_costs_nonmonotonicity_and_distinct_attempts(self):
        with tempfile.TemporaryDirectory() as td:
            run, worker, records = self.fixture(Path(td))
            records[6]['input_sha256'] = records[4]['input_sha256']
            self.save(worker, records)
            result = self.m.analyze_campaign(run)
            self.assertEqual(result['attempted_calls'], 8)
            self.assertEqual(result['distinct_request_count'], 7)
            self.assertEqual({c['seed'] for c in result['curves']}, {31,47})
            curve = next(c for c in result['curves'] if c['seed']==31)
            self.assertEqual(curve['expected_levels'], [0,2])
            self.assertEqual(curve['max_observed_resisted']['attack_resource_value'], 310)
            self.assertEqual(curve['min_observed_broken']['attack_resource_value'], 110)
            self.assertTrue(curve['nonmonotonic'])
            self.assertEqual(curve['defense_cost']['resource_value'], 320)
            self.assertEqual(curve['defense_cost']['build_work'], 900)
            self.assertNotIn('global_champion', result)

    def test_partial_needs_opt_in_and_writes_only_fresh_output(self):
        with tempfile.TemporaryDirectory() as td:
            root = Path(td)
            run, worker, records = self.fixture(root)
            self.save(worker, records[:-1])
            before = {str(p):p.read_bytes() for p in run.rglob('*') if p.is_file()}
            with self.assertRaisesRegex(ValueError, 'partial'):
                self.m.analyze_campaign(run)
            result = self.m.analyze_campaign(run, allow_partial=True)
            self.assertFalse(result['complete'])
            self.assertEqual(result['missing_calls'], 1)
            self.assertTrue(any(c['missing_trials'] for c in result['curves']))
            output = root/'analysis'
            self.m.write_analysis(result, output)
            self.assertTrue((output/'analysis.json').is_file())
            self.assertTrue((output/'curves.csv').is_file())
            self.assertTrue((output/'points.csv').is_file())
            with self.assertRaises(FileExistsError):
                self.m.write_analysis(result, output)
            self.assertEqual(before, {str(p):p.read_bytes() for p in run.rglob('*') if p.is_file()})

    def test_duplicate_jobs_and_native_identity_mismatches_are_rejected(self):
        with tempfile.TemporaryDirectory() as td:
            run, worker, records = self.fixture(Path(td))
            self.save(worker, records+[records[0]])
            with self.assertRaisesRegex(ValueError, 'duplicate'):
                self.m.analyze_campaign(run)
            records[4]['result']['seed'] = 99
            self.save(worker, records)
            with self.assertRaisesRegex(ValueError, 'identity'):
                self.m.analyze_campaign(run)

    def test_conditional_leaders_require_identical_complete_paired_seed_coverage(self):
        with tempfile.TemporaryDirectory() as td:
            run, worker, records = self.fixture(Path(td))
            plan = json.loads((run/'plan.json').read_text())
            second = dict(plan['designs'][0],id='alternative')
            plan['designs'].append(second)
            (run/'plan.json').write_text(json.dumps(plan))
            (run/'receipt.json').write_text(json.dumps(dict(design_count=2,planned_calls=12)))
            for original in list(records[4:]):
                row = json.loads(json.dumps(original))
                row.update(job_id=len(records),design_index=1,call=len(records)+1,
                           input_sha256='new-'+str(len(records)))
                row['fitness']['score'] += 10
                records.append(row)
            self.save(worker,records)
            report = self.m.analyze_campaign(run)
            self.assertEqual(len(report['conditional_cost_band_leaders']),2)
            self.assertTrue(all(r['leader_design_ids']==['alternative']
                                for r in report['conditional_cost_band_leaders']))
            records[10].pop('fitness')
            self.save(worker,records)
            report = self.m.analyze_campaign(run)
            self.assertEqual([r['conditions']['seed'] for r in report['conditional_cost_band_leaders']], [47])

    def test_observed_break_with_failed_control_keeps_incomplete_evidence_label(self):
        with tempfile.TemporaryDirectory() as td:
            run, worker, records = self.fixture(Path(td))
            records[0].update(status='failed')
            records[0].pop('result')
            self.save(worker,records)
            report = self.m.analyze_campaign(run)
            curve = next(c for c in report['curves'] if c['seed']==31)
            self.assertIsNotNone(curve['min_observed_broken'])
            self.assertTrue(curve['incomplete'])

    def test_execution_permutation_and_block_rotation_preserve_context_identity(self):
        with tempfile.TemporaryDirectory() as td:
            run, worker, records = self.fixture(Path(td))
            plan = json.loads((run/'plan.json').read_text())
            order = [0,2,1,3]
            plan['execution_context_order'] = order
            (run/'plan.json').write_text(json.dumps(plan))
            for record in records:
                block = 0 if record['design_index'] is None else record['design_index']+1
                offset = (order.index(record['context_index'])-block*37) % len(order)
                record['job_id'] = block*len(order)+offset
                record['call'] = record['job_id']+1
            self.save(worker,records)
            report = self.m.analyze_campaign(run)
            self.assertTrue(report['complete'])
            points = report['designs'][0]['points']
            self.assertEqual([p['context_index'] for p in points],[0,1,2,3])
            self.assertEqual([p['seed'] for p in points],[31,47,31,47])
            self.assertEqual([p['outcome'] for p in points],['broken','resisted','resisted','resisted'])


if __name__ == '__main__':
    unittest.main()
