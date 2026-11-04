"""Focused offline tests; subprocess tests use a finite fake executable, never MiniBAR."""
import importlib.util
import json
import math
from pathlib import Path
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).parent))


class DefenseTemplatesTests(unittest.TestCase):
    def test_map_specific_defender_facing_is_preserved(self):
        template = dict(id='facing', composition=['armllt'], wall_count=0, clear_gap=0,
                        wall_gap=0, barrier_offset=64, rotation=180, anchor_offset=[0, 0])
        case = dict(anchor=[100, 200], frontage=256, defender_facing='east')
        self.assertEqual(self.m.place_template(template, case, self.catalog)[0]['facing'], 'east')
        case.pop('defender_facing')
        self.assertEqual(self.m.place_template(template, case, self.catalog)[0]['facing'], 'west')

    def setUp(self):
        self.assertIsNotNone(importlib.util.find_spec('defense_templates'),
                             'defense template implementation is missing')
        import defense_templates
        self.m = defense_templates
        self.catalog = {'unit_catalog': {name: dict(footprint=[2, 2], metal_cost=cost,
                         energy_cost=100, build_time=200, extracts_metal=0.001 if name == 'armmex' else 0,
                         extract_range=500, movement_class='bot2')
                         for name, cost in [('armmex', 50), ('armllt', 85), ('armbeamer', 190),
                                            ('armhlt', 420), ('armdrag', 8), ('armpw', 54)]}}

    def test_cluster_count_and_native_income_keep_node_identity(self):
        maps, cases = self.m.controlled_fixtures(self.catalog)
        yields = {tuple(c['display_metal_per_second']) for c in cases}
        self.assertIn((1.0,), yields)
        self.assertIn((8.6, 8.6), yields)
        self.assertTrue(any(len(y) == 3 for y in yields))
        self.assertTrue(any(len(y) > 3 for y in yields))
        for case in cases:
            nodes = maps[case['map']]['metal_nodes']
            for node, expected in zip(nodes, case['display_metal_per_second']):
                self.assertAlmostEqual(node['yield_value'] * 0.001, expected)
            for a in nodes:
                for b in nodes:
                    if a is not b:
                        self.assertGreater(math.hypot(a['x']-b['x'], a['z']-b['z']), 2 * maps[case['map']]['extractor_radius'])

    def test_geometry_uses_clear_gaps_and_never_scales_to_cluster(self):
        template = dict(id='pair', composition=['armllt', 'armllt'], wall_count=0,
                        clear_gap=32, wall_gap=0, barrier_offset=64, rotation=0, anchor_offset=[0, 0])
        case = dict(anchor=[100, 200], frontage=256)
        placements = self.m.place_template(template, case, self.catalog)
        self.assertEqual([p['position'] for p in placements], [[100.0, 168.0], [100.0, 232.0]])
        template['rotation'] = 90
        rotated = self.m.place_template(template, case, self.catalog)
        self.assertAlmostEqual(rotated[0]['position'][0], 132)
        self.assertAlmostEqual(rotated[1]['position'][0], 68)

    def test_initial_choke_barrier_matches_sixteen_elmo_native_placement_blocks(self):
        _,cases=self.m.controlled_fixtures(self.catalog)
        case=next(c for c in cases if c['id']=='choke-rich-pair-deny_region')
        template=self.m.enumerate_templates()[1]
        placements=self.m.place_template(template,case,self.catalog)
        self.assertEqual(len(placements),4)
        self.assertEqual([p['position'] for p in placements],
                         [[1088.0,720.0],[1088.0,752.0],[1088.0,784.0],[1088.0,816.0]])
        self.assertEqual(case['anchor'],[1216,768])

    def test_candidates_include_zero_wall_and_each_gap(self):
        templates = self.m.enumerate_templates()
        self.assertEqual(templates[0]['id'], 'no-defense')
        self.assertEqual(templates[0]['composition'], [])
        self.assertTrue(any(t['wall_count'] and not t['composition'] for t in templates))
        self.assertEqual({t['clear_gap'] for t in templates}, {0, 32, 96})
        self.assertEqual(len({t['id'] for t in templates}), len(templates))

    def test_explicit_fortification_definition_is_not_replaced_by_teeth(self):
        import copy
        catalog=copy.deepcopy(self.catalog)
        catalog['unit_catalog']['armfort']=dict(catalog['unit_catalog']['armdrag'])
        template=dict(self.m.enumerate_templates()[1],barrier_definition='armfort')
        result=self.m.place_template(template,dict(anchor=[512,512]),catalog)
        self.assertEqual({p['definition'] for p in result},{'armfort'})

    def test_search_candidate_sampling_deduplicates_geometry_and_spreads_parameters(self):
        templates=self.m.enumerate_templates()
        selected=self.m.select_candidates(templates,24,self.catalog)
        self.assertEqual(selected,self.m.select_candidates(templates,24,self.catalog))
        self.assertEqual(selected[:12],templates[:12])
        self.assertEqual(len(selected),24)
        self.assertEqual(selected[0]['id'],'no-defense')
        self.assertEqual({t['clear_gap'] for t in selected},{0,32,96})
        self.assertTrue({-20,20}.issubset({t['rotation'] for t in selected}))
        self.assertTrue({-64,64}.issubset({t['anchor_offset'][0] for t in selected}))
        placements=[self.m.place_template(t,dict(anchor=[0,0]),self.catalog) for t in selected]
        keys=[json.dumps(sorted(p,key=lambda d:(d['definition'],d['position'])),sort_keys=True) for p in placements]
        self.assertEqual(len(keys),len(set(keys)))

    def test_incremental_score_charges_surviving_full_cost(self):
        baseline = dict(case_id='a', seed=3, extractors=[dict(metal_generated=10)],
                        extractor_losses={'metal':50}, attacker_losses={'metal':0},
                        defense_cost=dict(metal=0, energy=0, build_work=0),
                        energy_consumed=0, denial_seconds=0, breakthroughs=2)
        trial = dict(baseline, extractors=[dict(metal_generated=110)], extractor_losses={'metal':0},
                     attacker_losses={'metal':54}, defense_cost=dict(metal=85,energy=100,build_work=200),
                     energy_consumed=50, denial_seconds=10, breakthroughs=1)
        weights = dict(energy_to_metal=0.1, region_value=20, denial_value_per_second=2)
        self.assertAlmostEqual(self.m.score_result(trial, baseline, 'protect_extractors', weights)['score'], 104)
        self.assertAlmostEqual(self.m.score_result(trial, baseline, 'deny_region', weights)['score'], -6)
        with self.assertRaises(ValueError):
            self.m.score_result(dict(trial, seed=9), baseline, 'protect_extractors', weights)

    def test_missing_units_and_coarse_real_map_are_rejected(self):
        with self.assertRaises(ValueError):
            self.m.validate_catalog({'unit_catalog': {'armmex': {}}})
        with self.assertRaises(ValueError):
            self.m.validate_real_map(dict(provenance={'kind':'replay_coarse'}, heights={}, passability=[]))

    def test_complete_native_map_provenance_is_accepted_without_inventing_masks(self):
        real=dict(width=64,depth=64,heights=dict(cols=2,rows=2,values=[10,10,10,10]),
                  passability=[dict(movement_class='bot2',cols=1,rows=1,passable=[True])],
                  metal_nodes=[dict(x=32,z=32,yield_value=1000)],
                  provenance=dict(format='visigoth.native_map',format_version=1,assembler_revision=1,
                                  identity=dict(map_name='native',map_checksum='abc',game_name='BAR',
                                                game_version='x',mod_checksum='abc',engine_version='x',exporter_revision=1),
                                  extractor_radius=64,extraction_scale=0.001,
                                  movement_schema=[dict(name='bot2')]))
        self.assertIs(self.m.validate_real_map(real),real)
        real['passability']=[]
        with self.assertRaises(ValueError):
            self.m.validate_real_map(real)

    def test_whole_map_families_never_leak_between_splits(self):
        _, cases = self.m.controlled_fixtures(self.catalog)
        by_family = {}
        for case in cases:
            by_family.setdefault(case['family'], set()).add(case['split'])
        self.assertTrue(all(len(s) == 1 for s in by_family.values()))
        self.assertEqual({c['split'] for c in cases}, {'train', 'development', 'holdout'})

    def test_budget_guard_preregisters_before_subprocess_and_counts_failures(self):
        with tempfile.TemporaryDirectory() as directory:
            out = Path(directory)
            script = out / 'fake.py'
            script.write_text('import json,sys\nfrom pathlib import Path\na=sys.argv\np=Path(a[a.index("--input")+1])\nl=Path(a[a.index("--ledger")+1])\nr=json.loads(l.read_text().splitlines()[-1])\nassert r["recorded_before_execution"]\nassert r["call"]==1\nprint("retained failure",file=sys.stderr)\nsys.exit(7)\n')
            runner = self.m.NativeRunner([sys.executable, str(script)], out/'run', 1)
            self.assertEqual(json.loads((out/'run'/'ledger.contract.json').read_text())['max_calls'], 1)
            result = runner.evaluate(dict(case_id='x', max_ticks=30), 'failed')
            self.assertEqual(result['status'], 'failed')
            self.assertEqual(result['returncode'], 7)
            self.assertIn('retained failure', (out/'run'/'failed.stderr.txt').read_text())
            with self.assertRaises(ValueError):
                runner.evaluate(dict(case_id='x', max_ticks=30), 'over-budget')
            self.assertEqual(len((out/'run'/'ledger.jsonl').read_text().splitlines()), 1)
            with self.assertRaises(FileExistsError):
                self.m.NativeRunner([sys.executable, str(script)], out/'run', 1)

    def test_fnv_matches_binary_integrity_contract(self):
        self.assertEqual(self.m.fnv1a64(b'hello'), 'fnv1a64:a430d84680aabd0b')

    def test_prepared_fixture_check_is_reproducible_and_detects_tampering(self):
        with tempfile.TemporaryDirectory() as directory:
            out = Path(directory)/'fixtures'
            catalog = Path(directory)/'catalog.json'
            catalog.write_bytes(self.m.canonical_bytes(self.catalog))
            self.m.prepare_fixtures(out,catalog)
            self.assertTrue(self.m.check_fixtures(out,catalog))
            (out/'maps'/'flat-poor-single.json').write_text('{}')
            with self.assertRaises(ValueError):
                self.m.check_fixtures(out,catalog)

    def test_wall_zero_damage_is_not_penalized_beyond_its_installed_cost(self):
        baseline = dict(case_id='deny',seed=1,extractors=[],extractor_losses={'metal':0},
                        attacker_losses={'metal':0},defense_cost=dict(metal=0,energy=0,build_work=0),
                        energy_consumed=0,denial_seconds=5,breakthroughs=4)
        wall = dict(baseline,defense_cost=dict(metal=56,energy=0,build_work=1000),
                    denial_seconds=60,breakthroughs=0,damage_to_attackers=0)
        weights = dict(energy_to_metal=0.02,region_value=100,denial_value_per_second=2)
        self.assertEqual(self.m.score_result(wall,baseline,'deny_region',weights)['score'],454)
        inaccessible = dict(baseline,denial_seconds=60,breakthroughs=0)
        useless_wall = dict(inaccessible,defense_cost=wall['defense_cost'])
        self.assertEqual(self.m.score_result(useless_wall,inaccessible,'deny_region',weights)['score'],-56)

    def test_search_keeps_dev_out_of_training_and_saves_exact_inputs(self):
        with tempfile.TemporaryDirectory() as directory:
            base=Path(directory)
            catalog=base/'catalog.json'
            catalog.write_bytes(self.m.canonical_bytes(self.catalog))
            fixtures=base/'fixtures'
            manifest=self.m.prepare_fixtures(fixtures,catalog)
            # One full map family from each split, two candidates: exactly six calls.
            manifest['cases']=[next(c for c in manifest['cases'] if c['split']==split)
                               for split in ['train','development','holdout']]
            (fixtures/'manifest.json').write_bytes(self.m.canonical_bytes(manifest))
            fake=base/'native.py'
            fake.write_text('import json,sys\nfrom pathlib import Path\na=sys.argv\nr=json.loads(Path(a[a.index("--input")+1]).read_text())\nn=len(r["defenders"])\nbonus=10000 if "hill" in r["case_id"] else 0\no=dict(case_id=r["case_id"],seed=r["seed"],extractors=[dict(metal_generated=10+bonus*n)],extractor_losses=dict(metal=0),attacker_losses=dict(metal=0),defense_cost=dict(metal=56*n,energy=0,build_work=200*n),energy_consumed=0,denial_seconds=0,breakthroughs=0)\nPath(a[a.index("--out")+1]).write_text(json.dumps(o))\n')
            with self.assertRaises(ValueError):
                self.m.run_search(fixtures/'manifest.json',[sys.executable,str(fake)],base/'too-small',
                                  mode='search',max_calls=5,max_cases=1,max_candidates=2,evaluate_splits=True)
            self.assertFalse((base/'too-small').exists())
            summary=self.m.run_search(fixtures/'manifest.json',[sys.executable,str(fake)],base/'run',
                                      mode='search',max_calls=6,max_cases=1,max_candidates=2,evaluate_splits=True)
            self.assertEqual(summary['native_calls'],6)
            self.assertEqual(summary['selected_template']['id'],'no-defense')
            self.assertEqual(summary['training_ranking'][0]['mean_score'],0)
            for record in summary['records']:
                self.assertEqual(record['status'],'ok')
            self.assertEqual((base/'run'/'inputs'/'catalog.json').read_bytes(),catalog.read_bytes())
            self.assertEqual(len((base/'run'/'ledger.jsonl').read_text().splitlines()),6)

    def test_unresolved_entry_death_result_is_retained_but_cannot_rank(self):
        with tempfile.TemporaryDirectory() as directory:
            base=Path(directory)
            catalog=base/'catalog.json'
            catalog.write_bytes(self.m.canonical_bytes(self.catalog))
            fixtures=base/'fixtures'
            manifest=self.m.prepare_fixtures(fixtures,catalog)
            manifest['cases']=[next(c for c in manifest['cases'] if c['split']=='train' and c['mission']=='deny_region')]
            (fixtures/'manifest.json').write_bytes(self.m.canonical_bytes(manifest))
            fake=base/'native.py'
            fake.write_text('import json,sys\nfrom pathlib import Path\na=sys.argv\nr=json.loads(Path(a[a.index("--input")+1]).read_text())\nn=len(r["defenders"])\no=dict(case_id=r["case_id"],seed=r["seed"],extractors=[],extractor_losses=dict(metal=0),attacker_losses=dict(metal=0),defense_cost=dict(metal=0,energy=0,build_work=0),energy_consumed=0,denial_seconds=9999 if n else 0,breakthroughs=0,fitness_qualified=not bool(n),unresolved_entry_deaths=1 if n else 0)\nPath(a[a.index("--out")+1]).write_text(json.dumps(o))\n')
            summary=self.m.run_search(fixtures/'manifest.json',[sys.executable,str(fake)],base/'run',
                                      mode='search',max_calls=2,max_cases=1,max_candidates=2)
            self.assertEqual(summary['status_counts']['unqualified'],1)
            self.assertEqual([r['template_id'] for r in summary['training_ranking']],['no-defense'])
            record=next(r for r in summary['records'] if r['template_id']=='smoke-00')
            self.assertEqual(record['status'],'unqualified')
            self.assertEqual(record['result']['unresolved_entry_deaths'],1)
            self.assertNotIn('fitness',record)
            self.assertIn('reason',record)

    def test_unqualified_training_control_has_no_winner_or_heldout_calls(self):
        with tempfile.TemporaryDirectory() as directory:
            base=Path(directory)
            catalog=base/'catalog.json'
            catalog.write_bytes(self.m.canonical_bytes(self.catalog))
            fixtures=base/'fixtures'
            manifest=self.m.prepare_fixtures(fixtures,catalog)
            manifest['cases']=[next(c for c in manifest['cases'] if c['split']==split)
                               for split in ['train','development','holdout']]
            (fixtures/'manifest.json').write_bytes(self.m.canonical_bytes(manifest))
            fake=base/'native.py'
            fake.write_text('import json,sys\nfrom pathlib import Path\na=sys.argv\nr=json.loads(Path(a[a.index("--input")+1]).read_text())\nPath(a[a.index("--out")+1]).write_text(json.dumps(dict(case_id=r["case_id"],seed=r["seed"],fitness_qualified=False,unresolved_entry_deaths=1)))\n')
            summary=self.m.run_search(fixtures/'manifest.json',[sys.executable,str(fake)],base/'run',
                                      mode='search',max_calls=6,max_cases=1,max_candidates=2,evaluate_splits=True)
            self.assertIsNone(summary['selected_template'])
            self.assertEqual(summary['selected_reason'],'no candidate qualified across every training case')
            self.assertEqual(summary['native_calls'],1)
            self.assertEqual(summary['training_ranking'],[])
            self.assertTrue(summary['skipped_evaluation_reason'])
            self.assertEqual({r['split'] for r in summary['records']},{'train'})

    def test_real_like_case_without_display_yields_retains_failed_control_summary(self):
        with tempfile.TemporaryDirectory() as directory:
            base=Path(directory)
            catalog=base/'catalog.json'
            catalog.write_bytes(self.m.canonical_bytes(self.catalog))
            fixtures=base/'fixtures'
            manifest=self.m.prepare_fixtures(fixtures,catalog)
            case=next(c for c in manifest['cases'] if c['id']=='flat-rich-pair-protect_extractors')
            del case['display_metal_per_second']
            manifest['cases']=[case]
            (fixtures/'manifest.json').write_bytes(self.m.canonical_bytes(manifest))
            fake=base/'native.py'
            fake.write_text('import sys\nprint("native source rejected",file=sys.stderr)\nsys.exit(5)\n')
            summary=self.m.run_search(fixtures/'manifest.json',[sys.executable,str(fake)],base/'run',
                                      mode='search',max_calls=2,max_cases=1,max_candidates=2)
            self.assertEqual(summary['native_calls'],1)
            self.assertEqual(summary['status_counts']['failed'],1)
            self.assertIsNone(summary['selected_template'])
            self.assertEqual(summary['case_rankings'][case['id']]['display_metal_per_second'],[8.6,8.6])
            self.assertTrue((base/'run'/'summary.json').is_file())


if __name__ == '__main__':
    unittest.main()
