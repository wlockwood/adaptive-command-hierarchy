"""Attack ladder contracts; subprocess checks use a finite fake native program."""
import copy
import importlib.util
import json
from pathlib import Path
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).parent))
import defense_templates as templates


class AttackLadderTests(unittest.TestCase):
    def setUp(self):
        self.assertIsNotNone(importlib.util.find_spec('defense_template_ladders'),
                             'attack ladder implementation is missing')
        import defense_template_ladders
        self.m = defense_template_ladders
        self.catalog = json.loads((templates.ROOT / 'examples/bar-defense-templates/inputs/catalog.json').read_text())
        _, cases = templates.controlled_fixtures(self.catalog)
        self.case = copy.deepcopy(cases[1])  # flat, single extractor, denial

    def test_force_is_nested_and_expands_behind_original_spawn_row(self):
        small = self.m.build_force(self.case, ['armpw', 'armrock'], 1, row_spacing=96)
        large = self.m.build_force(self.case, ['armpw', 'armrock'], 3, row_spacing=96)
        self.assertEqual(small, large[:2])
        self.assertEqual([p['definition'] for p in large], ['armpw', 'armrock'] * 3)
        self.assertEqual([p['position'] for p in large[:4]],
                         [p['position'] for p in self.case['attackers']])
        self.assertLess(large[4]['position'][0], large[0]['position'][0])
        self.assertEqual(len({tuple(p['position']) for p in large}), len(large))
        self.assertEqual(self.case['attackers'][0]['definition'], 'armpw')
        cost = self.m.attack_cost(large, self.catalog, 0.02)
        self.assertEqual(cost['metal'], 3 * (54 + 120))
        self.assertEqual(cost['energy'], 3 * (900 + 1000))
        self.assertEqual(cost['metal_equivalent'], cost['metal'] + cost['energy'] * 0.02)

    def test_invalid_forces_and_costs_are_rejected(self):
        for packet, count, spacing in [([], 1, 96), (['armpw'], 0, 96),
                                       (['armpw'], True, 96), (['armpw'], 1, float('nan'))]:
            with self.subTest(packet=packet, count=count, spacing=spacing), self.assertRaises(ValueError):
                self.m.build_force(self.case, packet, count, row_spacing=spacing)
        bad = copy.deepcopy(self.catalog)
        bad['unit_catalog']['armrock']['metal_cost'] = -1
        with self.assertRaises(ValueError):
            self.m.attack_cost([dict(definition='armrock')], bad, 0.02)

    def test_mission_failure_is_first_extractor_loss_or_any_entry(self):
        protection = dict(self.case, mission='protect_extractors', protected_nodes=[2, 7])
        result = dict(extractors=[dict(node_index=2, survived=True), dict(node_index=7, survived=True)],
                      breakthroughs=0)
        self.assertTrue(self.m.mission_passed(result, protection))
        result['extractors'][1]['survived'] = False
        self.assertFalse(self.m.mission_passed(result, protection))
        self.assertTrue(self.m.mission_passed(result, self.case))
        result['breakthroughs'] = 1
        self.assertFalse(self.m.mission_passed(result, self.case))
        for invalid in [{}, {'breakthroughs': -1}, {'breakthroughs': False}]:
            with self.assertRaises(ValueError):
                self.m.mission_passed(invalid, self.case)
        with self.assertRaises(ValueError):
            self.m.mission_passed(dict(extractors=[]), protection)

    def test_qualification_and_unchallenged_control_cannot_earn_capacity(self):
        passed = dict(status='ok', result=dict(breakthroughs=0, fitness_qualified=True))
        broken = dict(status='ok', result=dict(breakthroughs=1, fitness_qualified=True))
        self.assertEqual(self.m.classify_trial(passed, broken, self.case), 'resisted')
        self.assertEqual(self.m.classify_trial(broken, broken, self.case), 'broken')
        self.assertEqual(self.m.classify_trial(passed, passed, self.case), 'unchallenged')
        for invalid in [dict(status='failed'), dict(status='unqualified'),
                        dict(status='ok', result=dict(breakthroughs=0, fitness_qualified=False)),
                        dict(status='ok', result={})]:
            self.assertEqual(self.m.classify_trial(invalid, broken, self.case), 'unknown')
            self.assertEqual(self.m.classify_trial(passed, invalid, self.case), 'unknown')
            self.assertEqual(self.m.classify_trial(broken, invalid, self.case), 'broken')

    def test_malformed_output_is_retained_and_derived_overflows_reject_before_execution(self):
        with tempfile.TemporaryDirectory() as directory:
            base = Path(directory)
            for index, body in enumerate(['[]', 'null', '{"fitness_qualified":NaN}', '{"value":1e999}']):
                fake = base / f'fake-{index}.py'
                fake.write_text('import sys\nfrom pathlib import Path\na=sys.argv\n'
                                f'Path(a[a.index("--out")+1]).write_text({body!r})\n')
                runner = templates.NativeRunner([sys.executable, str(fake)], base / f'run-{index}', 1)
                record = runner.evaluate(dict(case_id='x', max_ticks=30), 'malformed')
                self.assertEqual(record['status'], 'failed')
                self.assertTrue((runner.output / 'malformed.result.json').is_file())
                self.assertTrue((runner.output / 'malformed.evaluation.json').is_file())
        with self.assertRaises(ValueError):
            self.m.build_force(self.case, ['armpw'], 16, row_spacing=1e308)
        with self.assertRaises(ValueError):
            self.m.attack_cost([dict(definition='armpw')], self.catalog, 1e308)
        protection = dict(self.case, mission='protect_extractors')
        with self.assertRaises(ValueError):
            self.m.mission_passed(dict(extractors=['invalid']), protection)

    def test_capacity_uses_all_seeds_and_preserves_nonmonotonicity(self):
        waves = [dict(packet_count=n, cost=dict(metal_equivalent=n * 100),
                      trials=[dict(outcome=s) for s in states])
                 for n, states in [(1, ['resisted', 'resisted']), (2, ['resisted', 'broken']),
                                   (4, ['resisted', 'resisted']), (8, ['unknown', 'resisted'])]]
        result = self.m.summarize_ladder(waves)
        self.assertEqual(result['largest_resisted']['packet_count'], 4)
        self.assertEqual(result['cheapest_breaking']['packet_count'], 2)
        self.assertTrue(result['nonmonotonic'])
        self.assertTrue(result['incomplete'])
        self.assertFalse(result['exact_breaking_point'])
        self.assertEqual([w['outcome'] for w in result['waves']], ['resisted', 'broken', 'resisted', 'unknown'])
        only_pass = self.m.summarize_ladder(waves[:1])
        self.assertEqual(only_pass['capacity_status'], 'lower_bound_only')
        self.assertIsNone(only_pass['cheapest_breaking'])

    def fixture(self, base):
        catalog = base / 'catalog.json'
        catalog.write_bytes(templates.canonical_bytes(self.catalog))
        fixtures = base / 'fixtures'
        manifest = templates.prepare_fixtures(fixtures, catalog)
        manifest['cases'] = [self.case]
        manifest['cases'][0]['seeds'] = [31, 47]
        (fixtures / 'manifest.json').write_bytes(templates.canonical_bytes(manifest))
        fake = base / 'fake.py'
        fake.write_text('''import json, sys
from pathlib import Path
a = sys.argv
r = json.loads(Path(a[a.index('--input') + 1]).read_text())
control = not r['defenders']
broken = control or len(r['attackers']) >= 2
out = dict(case_id=r['case_id'], seed=r['seed'], ticks=r['max_ticks'], fitness_qualified=True,
           breakthroughs=int(broken), denial_seconds=0 if broken else r['max_ticks']/30,
           extractors=[dict(node_index=i, survived=not broken, metal_generated=10 if broken else 20)
                       for i in r['protected_nodes']],
           extractor_losses=dict(metal=50 if broken else 0), attacker_losses=dict(metal=0),
           defense_cost=dict(metal=85*len(r['defenders']), energy=100, build_work=200),
           energy_consumed=0)
Path(a[a.index('--out') + 1]).write_text(json.dumps(out))
''')
        return fixtures / 'manifest.json', [sys.executable, str(fake)]

    def test_runner_resets_pairs_controls_reuses_baseline_and_retains_whole_ladder(self):
        with tempfile.TemporaryDirectory() as directory:
            base = Path(directory)
            manifest, command = self.fixture(base)
            result = self.m.run_ladders(manifest, command, base / 'run', archetypes=['raiders'],
                                       counts=[1, 2, 4], template_ids=['smoke-01', 'smoke-04'],
                                       max_calls=18)
            self.assertEqual(result['native_calls'], 18)  # 3 forces * 2 seeds * (control + 2 defenses)
            self.assertEqual(len(result['ladders']), 2)
            for ladder in result['ladders']:
                self.assertEqual(ladder['largest_resisted']['packet_count'], 1)
                self.assertEqual(ladder['cheapest_breaking']['packet_count'], 2)
                self.assertEqual([w['packet_count'] for w in ladder['waves']], [1, 2, 4])
                self.assertEqual(ladder['seeds'], [31, 47])
            inputs = [json.loads(p.read_text()) for p in (base / 'run').glob('*.input.json')]
            self.assertEqual(sum(not x['defenders'] for x in inputs), 6)
            self.assertEqual({x['energy_income'] for x in inputs}, {500.0})
            self.assertEqual({x['max_ticks'] for x in inputs}, {1800})
            geometry = [x['defenders'] for x in inputs if x['defenders']]
            self.assertEqual(len({json.dumps(x, sort_keys=True) for x in geometry}), 2)
            receipt = json.loads((base / 'run/receipt.json').read_text())
            self.assertEqual(receipt['reset_policy'], 'fresh_native_world_per_trial')
            self.assertEqual(receipt['planned_upper_bound'], 18)
            self.assertEqual((base / 'run/inputs/manifest.json').read_bytes(), manifest.read_bytes())
            self.assertEqual(len((base / 'run/ledger.jsonl').read_text().splitlines()), 18)
            self.assertTrue((base / 'run/artifacts.sha256.json').is_file())

    def test_preflight_rejects_overbudget_or_unsafe_input_without_run_directory(self):
        with tempfile.TemporaryDirectory() as directory:
            base = Path(directory)
            manifest, command = self.fixture(base)
            defaults = dict(archetypes=['raiders'], counts=[1, 2], template_ids=['smoke-01'], max_calls=8)
            for override in [dict(max_calls=7), dict(counts=[2, 1]), dict(counts=[1, 1]),
                             dict(counts=[1, 200]), dict(seeds=[]), dict(seeds=[True]),
                             dict(archetypes=['unknown']), dict(template_ids=['missing']),
                             dict(case_ids=['missing']), dict(energy_to_metal=float('nan')),
                             dict(timeout=0)]:
                with self.subTest(override=override), self.assertRaises(ValueError):
                    self.m.run_ladders(manifest, command, base / 'never', **(defaults | override))
                self.assertFalse((base / 'never').exists())
            data = json.loads(manifest.read_text())
            (manifest.parent / 'maps' / data['cases'][0]['map']).write_text('{}')
            with self.assertRaises(ValueError):
                self.m.run_ladders(manifest, command, base / 'never', **defaults)
            self.assertFalse((base / 'never').exists())

    def test_qualified_break_is_retained_without_control_fitness(self):
        with tempfile.TemporaryDirectory() as directory:
            base = Path(directory)
            manifest, command = self.fixture(base)
            fake = Path(command[1])
            original = fake.read_text()
            fake.write_text(original.replace('control = not r[\'defenders\']',
                            'control = not r[\'defenders\']\nif control: sys.exit(7)'))
            result = self.m.run_ladders(manifest, command, base / 'run', archetypes=['raiders'],
                                       counts=[1, 2], template_ids=['smoke-01'], max_calls=8)
            ladder = result['ladders'][0]
            self.assertIsNone(ladder['largest_resisted'])
            self.assertEqual(ladder['cheapest_breaking']['packet_count'], 2)
            self.assertEqual([w['outcome'] for w in ladder['waves']], ['unknown', 'broken'])
            self.assertTrue(ladder['incomplete'])
            only_break = self.m.summarize_ladder(ladder['waves'][1:])
            self.assertTrue(only_break['incomplete'])
            failures = [r for r in result['records'] if r.get('outcome') == 'broken']
            self.assertEqual(len(failures), 2)
            self.assertTrue(all('fitness' not in r and r['fitness_unavailable_reason'] for r in failures))

    def test_snapshot_uses_preflight_bytes_even_if_sources_change_when_runner_starts(self):
        from unittest.mock import patch
        with tempfile.TemporaryDirectory() as directory:
            base = Path(directory)
            manifest, command = self.fixture(base)
            data = json.loads(manifest.read_text())
            paths = [manifest, Path(data['catalog_path']), manifest.parent / 'maps' / self.case['map']]
            before = [p.read_bytes() for p in paths]
            real_runner = templates.NativeRunner

            def mutate_then_start(*args, **kwargs):
                for path in paths:
                    path.write_text('{}')
                return real_runner(*args, **kwargs)

            with patch.object(self.m, 'NativeRunner', side_effect=mutate_then_start):
                self.m.run_ladders(manifest, command, base / 'run', archetypes=['raiders'],
                                   counts=[1], template_ids=['smoke-01'], max_calls=4)
            frozen = base / 'run/inputs'
            after = [(frozen / 'manifest.json').read_bytes(), (frozen / 'catalog.json').read_bytes(),
                     (frozen / 'maps' / self.case['map']).read_bytes()]
            self.assertEqual(before, after)


if __name__ == '__main__':
    unittest.main()
