"""Behavioral checks for contested Defend panel generation (synthetic fixtures only)."""
import copy
import importlib.util
import json
import math
from pathlib import Path
import re
import sys
import tempfile
import unittest
from unittest import mock

TOOLS = Path(__file__).resolve().parent
SPEC = importlib.util.spec_from_file_location('contested_panels', TOOLS / 'prepare_contested_defend_panels.py')
panels = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(panels)
ROOT = TOOLS.parent
SMALL = dict(train_cases=8, development_cases=4, final_cases=4, max_units=40)


def fixtures(folder):
    units, factions = {}, {}
    for faction, prefix in [('armada', 'arm'), ('cortex', 'cor'), ('legion', 'leg')]:
        names = []
        for role, metal, energy in [('light', 50, 300), ('medium', 200, 600), ('heavy', 800, 1200),
                                    ('scout', 30, 60), ('radar', 60, 600), ('asset', 500, 900)]:
            name = prefix + role
            mobile = role not in ('radar', 'asset')
            units[name] = {'metal_cost': metal, 'energy_cost': energy, 'is_mobile': mobile,
                'health': metal * 3, 'movement_class': 'BOT' if mobile else None,
                'radar_radius': 3500 if role == 'radar' else 0,
                'simulation': {'radius': 18 if mobile else 40, 'max_speed': 60 if mobile else 0,
                    'weapons': [{'range': 300, 'damage': 20, 'reload': 1}] if mobile else []}}
            if role in ('light', 'medium', 'heavy'):
                names.append(name)
        factions[faction] = {'combat': names, 'scouts': [prefix + 'scout'], 'radar': prefix + 'radar',
                             'asset': prefix + 'asset', 'product': prefix + 'light'}
    catalog, pools = folder / 'catalog.json', folder / 'pools.json'
    catalog.write_text(json.dumps({'unit_catalog': units}))
    pools.write_text(json.dumps({'schema_version': 1, 'factions': factions}))
    return catalog, pools, units, factions


def read(path):
    return json.loads(Path(path).read_text())


def scenarios(base, manifest):
    return [(case, read(base / case['file']), read(base / 'inputs' / case['map_file'])) for case in manifest['cases']]


def rust_block(path, header):
    text = (ROOT / path).read_text(encoding='utf-8')
    start = text.index(header)
    return text[start:text.index('\n}', start)]


def snake(name):
    return re.sub(r'(?<!^)([A-Z])', r'_\1', name).lower()


class ContestedDefend(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.base = Path(self.tmp.name)
        self.catalog, self.pools, self.units, self.factions = fixtures(self.base)

    def build(self, name, **kwargs):
        return panels.build(self.base / name, self.catalog, self.pools, **{**SMALL, **kwargs})

    def test_builds_are_byte_reproducible_and_seed_sensitive(self):
        a, b, c = self.build('a', seed=5), self.build('b', seed=5), self.build('c', seed=6)
        self.assertEqual(a, b)
        self.assertNotEqual(a['cases'], c['cases'])
        for relative in a['outputs']:
            self.assertEqual((self.base / 'a' / relative).read_bytes(), (self.base / 'b' / relative).read_bytes())
        self.assertEqual(len(a['cases']), 16)
        self.assertEqual({case['partition'] for case in a['cases']}, set(panels.PANELS))
        self.assertTrue(all(case['positive_teaching_label'] is False for case in a['cases']))

    def test_partitions_are_seed_isolated_and_independent_of_each_other(self):
        self.assertEqual(panels.case_seed(9, 'train', 0), panels.case_seed(9, 'train', 0))
        self.assertEqual(len({panels.case_seed(9, p, i) for p in panels.PANELS for i in range(50)}), 150)
        self.assertNotEqual(panels.case_seed(9, 'train', 0, 0), panels.case_seed(9, 'train', 0, 1))
        # Seeds must not coincide with the default procedural domain.
        self.assertNotEqual(panels.case_seed(9, 'train', 0), panels.generator.case_seed(9, 'train', 0))
        manifest = self.build('full', seed=11)
        by_partition = {p: [c for c in manifest['cases'] if c['partition'] == p] for p in panels.PANELS}
        seeds = {p: {c['generation_seed'] for c in rows} for p, rows in by_partition.items()}
        self.assertEqual(seeds['train'] & seeds['final'], set())
        self.assertEqual(seeds['development'] & seeds['final'], set())
        self.assertEqual(seeds['train'] & seeds['development'], set())
        hashes = {p: {panels.digest((self.base / 'full' / c['file']).read_bytes()) for c in rows}
                  for p, rows in by_partition.items()}
        self.assertEqual((hashes['train'] | hashes['development']) & hashes['final'], set())
        self.assertEqual(manifest['isolation']['train_development_vs_final'],
                         {'shared_generation_seeds': 0, 'shared_scenario_sha256': 0})
        # Changing another panel's size leaves this panel byte-identical.
        self.build('other', seed=11, final_cases=2, development_cases=6)
        for index in range(SMALL['train_cases']):
            relative = f'train/{index:04d}.json'
            self.assertEqual((self.base / 'full' / relative).read_bytes(), (self.base / 'other' / relative).read_bytes())
        # Final-only bundles reproduce the final panel of the full bundle.
        self.build('final-only', seed=11, train_cases=0, development_cases=0)
        for index in range(SMALL['final_cases']):
            relative = f'final/{index:04d}.json'
            self.assertEqual((self.base / 'full' / relative).read_bytes(),
                             (self.base / 'final-only' / relative).read_bytes())

    def test_isolation_detects_overlap(self):
        exposed = [{'seed': 1, 'sha256': 'a'}, {'seed': 2, 'sha256': 'b'}]
        self.assertEqual(panels.isolation(exposed, [{'seed': 3, 'sha256': 'c'}]),
                         {'shared_generation_seeds': 0, 'shared_scenario_sha256': 0})
        self.assertEqual(panels.isolation(exposed, [{'seed': 2, 'sha256': 'z'}, {'seed': 9, 'sha256': 'a'}]),
                         {'shared_generation_seeds': 1, 'shared_scenario_sha256': 1})
        with mock.patch.object(panels, 'case_seed', side_effect=lambda seed, partition, index, attempt=0: index):
            with self.assertRaisesRegex(ValueError, 'isolation'):
                self.build('collide', seed=3)
        self.assertFalse((self.base / 'collide').exists())

    def test_attacker_is_active_and_both_bots_are_legal_runtime_configs(self):
        manifest = self.build('bots', seed=21, train_cases=16, development_cases=0, final_cases=0)
        kinds = set()
        for case, scenario, terrain in scenarios(self.base / 'bots', manifest):
            defender, attacker = scenario['bots']
            kinds.add(case['terrain'])
            self.assertEqual((defender['mission'], attacker['mission']), ('defend', 'raid'))
            asset = next(s['position'] for s in scenario['spawns'] if s['name'] == 'protected-asset')
            self.assertEqual(next(s['side'] for s in scenario['spawns'] if s['name'] == 'protected-asset'), 0)
            self.assertEqual(defender['rally'], asset)
            self.assertEqual(attacker['platoon_policy'], 'coordinated')
            self.assertEqual(attacker['raid_plan_mask'], 'assault_only')
            self.assertEqual(attacker['combat_execution'], 'coordinated')
            self.assertEqual(attacker['rally'], panels.formation_center(scenario, 1))
            self.assertNotEqual(attacker['rally'], asset)
            for bot in scenario['bots']:
                panels.validate_bot_config(bot)
                self.assertEqual(bot['terrain_navigation'] if 'terrain_navigation' in bot else 'off',
                                 'shortest' if case['terrain'] in ('ridge', 'choke') else 'off')
            self.assertEqual(defender['platoon_policy'], 'coordinated')
            self.assertEqual(defender['terrain_positioning'], 'tactical_high_ground')
            self.assertNotIn('terrain_positioning', attacker)
            self.assertEqual(case['attacker_bot']['terrain_navigation'], attacker.get('terrain_navigation', 'off'))
        self.assertGreaterEqual(len(kinds), 2)

    def test_bot_validator_mirrors_runtime_rejections(self):
        good = {'mission': 'raid', 'platoon_policy': 'coordinated', 'terrain_navigation': 'shortest',
                'raid_plan_mask': 'assault_only', 'combat_execution': 'coordinated'}
        panels.validate_bot_config(good)
        for patch in [{'platoon_policy': 'legacy'}, {'combat_execution': 'historical'},
                      {'terrain_navigation': 'sideways'}, {'raid_plan_mask': 'nope'},
                      {'bogus_field': 1}, {'terrain_navigation': 'learned'}, {'squad_sampling_seed': 7}]:
            with self.assertRaises(ValueError, msg=str(patch)):
                panels.validate_bot_config({**good, **patch})

    def test_validator_vocabulary_matches_rust_runtime_source_when_available(self):
        runtime = ROOT / 'crates/ach-core/src/runtime.rs'
        if not runtime.exists():
            self.skipTest('runtime source not in this checkout')
        fields = set(re.findall(r'^\s+pub (\w+):', rust_block('crates/ach-core/src/runtime.rs',
                                                               'pub struct BotConfig {'), re.M))
        self.assertEqual(fields, set(panels.BOT_CONFIG_FIELDS))
        for path, name, legal in [('runtime.rs', 'PlatoonPolicy', panels.PLATOON_POLICIES),
                                  ('runtime.rs', 'CombatExecution', panels.COMBAT_EXECUTIONS),
                                  ('runtime.rs', 'RaidPlanMask', panels.RAID_PLAN_MASKS),
                                  ('terrain_navigation.rs', 'TerrainNavigation', panels.TERRAIN_NAVIGATIONS),
                                  ('terrain_positioning.rs', 'TerrainPositioning', panels.TERRAIN_POSITIONINGS),
                                  ('contracts.rs', 'MissionKind', panels.MISSIONS)]:
            body = rust_block('crates/ach-core/src/' + path, f'pub enum {name} {{')
            variants = {snake(v) for v in re.findall(r'^\s+([A-Z]\w*),?\s*$', body, re.M)}
            self.assertEqual(variants, set(legal), name)

    def test_pressure_ratio_bounds_cycle_and_value_targets(self):
        for bad in [[], [0.99], [4.01], [float('nan')], [float('inf')], [True], ['2'], '1.5', [1.2] * 17, None]:
            with self.assertRaises(ValueError, msg=str(bad)):
                panels.validate_pressure_ratios(bad)
            with self.assertRaises(ValueError):
                self.build('bad', pressure_ratios=bad)
            self.assertFalse((self.base / 'bad').exists())
        self.assertEqual(panels.validate_pressure_ratios([1, 4.0]), (1.0, 4.0))
        ratios = (1.25, 2.0, 3.0)
        manifest = self.build('ratios', seed=31, pressure_ratios=ratios, train_cases=9, development_cases=0, final_cases=0)
        for case in manifest['cases']:
            self.assertEqual(case['pressure_ratio'], ratios[case['index'] % 3])
            self.assertLessEqual(abs(case['enemy_own_value_ratio'] / case['pressure_ratio'] - 1), .15 + 1e-8)
            own, enemy = case['mobile_forces']
            self.assertAlmostEqual(case['enemy_own_value_ratio'], enemy['value'] / own['value'])
            self.assertTrue(all(name.startswith(case['factions'][1][:3]) for name in enemy['definitions']))
        mean = lambda r: sum(c['enemy_own_value_ratio'] for c in manifest['cases'] if c['pressure_ratio'] == r)
        self.assertLess(mean(1.25) / 3, mean(2.0) / 3)
        self.assertLess(mean(2.0) / 3, mean(3.0) / 3)

    def test_sample_pressure_match_is_cost_based_and_rejects_bad_requests(self):
        import random
        for seed in range(10):
            result = panels.sample_pressure_match(self.units, self.factions, random.Random(seed), own_count=6,
                own_faction='armada', enemy_faction='cortex', max_units=64, ratio=1.8, energy_per_metal=60, tolerance=.15)
            self.assertEqual(len(result['own']), 6)
            self.assertTrue(all(n.startswith('arm') for n in result['own']))
            self.assertTrue(all(n.startswith('cor') for n in result['enemy']))
            self.assertLessEqual(abs(result['enemy_value'] / result['own_value'] / 1.8 - 1), .15 + 1e-8)
        with self.assertRaises(ValueError):
            panels.sample_pressure_match(self.units, self.factions, random.Random(1), own_count=65,
                own_faction='armada', enemy_faction='cortex', max_units=64, ratio=1.5, energy_per_metal=60, tolerance=.15)
        with self.assertRaises(ValueError):
            panels.sample_pressure_match(self.units, self.factions, random.Random(1), own_count=6,
                own_faction='armada', enemy_faction='cortex', max_units=64, ratio=.5, energy_per_metal=60, tolerance=.15)

    def test_engagement_gap_is_configured_validated_and_shorter_than_default(self):
        for bad in [(100, 500), (700, 600), (640, 2000), (640.5, 900), 'ab', None, (640,)]:
            with self.assertRaises(ValueError, msg=str(bad)):
                panels.validate_engagement_gap(bad)
        self.assertEqual(panels.validate_engagement_gap([640, 1024]), (640, 1024))
        manifest = self.build('gap', seed=41, engagement_gap=(700, 800), train_cases=12, development_cases=0, final_cases=0)
        self.assertLess(panels.DEFAULT_ENGAGEMENT_GAP[1], 1792)
        for case, scenario, _ in scenarios(self.base / 'gap', manifest):
            self.assertGreaterEqual(case['engagement_gap'], 700)
            self.assertLessEqual(case['engagement_gap'], 800)
            self.assertEqual(case['engagement_gap'], panels.measured_gap(scenario))
        wide = self.build('wide', seed=41, engagement_gap=(1400, 1700), train_cases=12, development_cases=0, final_cases=0)
        self.assertGreater(min(c['engagement_gap'] for c in wide['cases']), max(c['engagement_gap'] for c in manifest['cases']))

    def test_gap_hook_only_intercepts_formation_gap_and_fails_loudly_if_unused(self):
        rng = panels.GapRandom(3)
        rng.gap_range = (700, 710)
        self.assertTrue(700 <= rng.randint(*panels.UPSTREAM_GAP_CALL) <= 710)
        self.assertEqual(rng.gap_calls, 1)
        self.assertTrue(1 <= rng.randint(1, 5) <= 5)
        self.assertEqual(rng.gap_calls, 1)
        with mock.patch.object(panels, 'UPSTREAM_GAP_CALL', (1, 2)):
            with self.assertRaises(RuntimeError):
                self.build('hook', seed=2)
        self.assertFalse((self.base / 'hook').exists())

    def test_effective_gap_clears_large_bodies(self):
        units = {'big': {'simulation': {'radius': 120}}, 'small': {'simulation': {'radius': 10}}}
        self.assertEqual(panels.effective_gap_range((640, 1024), units, [['small'], ['small']]), (640, 1024))
        low, high = panels.effective_gap_range((640, 1024), units, [['small'], ['big']])
        self.assertEqual(low, 2 * (120 + 192) + 128)
        self.assertGreaterEqual(high, low)

    def test_every_case_passes_layout_radar_and_passability_checks(self):
        manifest = self.build('layout', seed=51, train_cases=20, development_cases=4, final_cases=4)
        movement_layers = panels.movement.passability_from_height
        for case, scenario, terrain in scenarios(self.base / 'layout', manifest):
            self.assertTrue(panels.validate_case(scenario, terrain, self.units, gap_range=case['engagement_gap_range']))
            panels.generator.validate_layout(scenario['spawns'], self.units, scenario['map_size'])
            classes = [layer['movement_class'] for layer in terrain['passability']]
            self.assertEqual(terrain['passability'], movement_layers(terrain['heights'], classes))
            mask = terrain['passability'][0]
            for spawn in scenario['spawns']:
                x, z = int(spawn['position']['x'] // 128), int(spawn['position']['z'] // 128)
                self.assertTrue(mask['passable'][z * mask['cols'] + x])
            radars = {s['name']: s for s in scenario['spawns'] if s['name'].startswith('radar-')}
            asset = next(s for s in scenario['spawns'] if s['name'] == 'protected-asset')['position']
            for radar in radars.values():
                self.assertLessEqual(math.dist((radar['position']['x'], radar['position']['z']),
                                               (asset['x'], asset['z'])), 3500)
            self.assertEqual(scenario['max_ticks'], scenario['bots'][0]['deadline'])
            self.assertEqual(scenario['mission_targets'], ['protected-asset', 'protected-asset'])

    def test_validate_case_rejects_broken_layouts(self):
        manifest = self.build('neg', seed=61, train_cases=4, development_cases=0, final_cases=0)
        case, scenario, terrain = scenarios(self.base / 'neg', manifest)[0]

        def check(mutate, pattern):
            s, t = copy.deepcopy(scenario), copy.deepcopy(terrain)
            mutate(s, t)
            with self.assertRaisesRegex(ValueError, pattern):
                panels.validate_case(s, t, self.units)

        def cliff(s, t):
            spawn = mobile = panels.mobile_spawns(s, 1)[0]['position']
            grid = t['heights']
            for dz in (0, 1):
                for dx in (0, 1):
                    node = (int(mobile['z'] // 128) + dz) * grid['cols'] + int(mobile['x'] // 128) + dx
                    grid['values'][node] += 5000
            t['passability'] = panels.movement.passability_from_height(grid, [l['movement_class'] for l in t['passability']])
        check(cliff, 'impassable')
        check(lambda s, t: s['spawns'][0]['position'].update(x=-5), 'outside')
        check(lambda s, t: next(x for x in s['spawns'] if x['name'] == 'radar-1')['position'].update(z=1e6),
              'outside|radar')
        check(lambda s, t: s['bots'][1].update(platoon_policy='legacy'), 'non-legacy|coordinated')
        check(lambda s, t: s['bots'][1].pop('raid_plan_mask'), 'assault_only')
        check(lambda s, t: s['bots'][1].update(rally={'x': 0.0, 'z': 0.0}), 'rally')
        check(lambda s, t: s['bots'][0].update(rally={'x': 1.0, 'z': 1.0}), 'rally|defender')
        check(lambda s, t: s['bots'][0].update(terrain_navigation='shortest') if 'terrain_navigation' not in s['bots'][0]
              else s['bots'][0].pop('terrain_navigation'), 'identical')
        check(lambda s, t: t['passability'][0]['passable'].__setitem__(0, not t['passability'][0]['passable'][0]),
              'pinned slope')
        with self.assertRaisesRegex(ValueError, 'gap'):
            panels.validate_case(scenario, terrain, self.units, gap_range=(0, 1))

    def test_infeasible_draw_retries_with_derived_deterministic_seed(self):
        real = panels.generator.encounter
        calls = []

        def flaky(*args, **kwargs):
            calls.append(1)
            if len(calls) == 1:
                raise ValueError('synthetic infeasible layout')
            return real(*args, **kwargs)
        with mock.patch.object(panels.generator, 'encounter', flaky):
            kwargs = dict(seed=71, partition='train', index=0, ratio=1.5, gap=(640, 1024), min_units=1, max_units=40,
                          energy_per_metal=60, tolerance=.15, differential_terrain=True)
            first = panels.build_case(self.units, self.factions, **kwargs)
        self.assertEqual(first['attempt'], 1)
        self.assertEqual(first['generation_seed'], panels.case_seed(71, 'train', 0, 1))
        calls.clear()
        with mock.patch.object(panels.generator, 'encounter', flaky):
            again = panels.build_case(self.units, self.factions, **kwargs)
        self.assertEqual(first['scenario'], again['scenario'])
        with mock.patch.object(panels.generator, 'encounter', side_effect=ValueError('always')):
            with self.assertRaisesRegex(ValueError, 'no feasible contested case'):
                panels.build_case(self.units, self.factions, **kwargs)

    def test_default_procedural_generator_is_not_modified_or_replaced(self):
        source = TOOLS / 'prepare-procedural-battles.py'
        movement = TOOLS / 'movement_terrain.py'
        before = (source.read_bytes(), movement.read_bytes())
        self.build('compose', seed=81)
        self.assertEqual(before, (source.read_bytes(), movement.read_bytes()))
        manifest = read(self.base / 'compose' / 'manifest.json')
        self.assertEqual(manifest['source_sha256']['procedural_generator'], panels.digest(before[0]))
        self.assertEqual(manifest['source_sha256']['movement_helper'], panels.digest(before[1]))
        self.assertEqual(manifest['generator_sha256'], panels.digest(Path(panels.__file__).read_bytes()))
        self.assertIs(manifest['objective']['measured'], False)
        self.assertEqual(manifest['objective']['initial_defend_win_band'], [0.4, 0.75])
        # The unmodified default generator still builds under its own contract.
        default = panels.generator.build(self.base / 'default', self.catalog, self.pools, seed=81, cases=8, max_units=40)
        self.assertEqual(default['generator_version'], 'ach-procedural-ground-v3-slope')
        self.assertNotIn('contested', json.dumps(default['settings']))

    def test_invalid_settings_and_existing_output_fail_before_mutation(self):
        for kwargs in [{'seed': -1}, {'seed': 2 ** 64}, {'train_cases': -1}, {'train_cases': 2049},
                       {'train_cases': 0, 'development_cases': 0, 'final_cases': 0}, {'min_units': 0},
                       {'max_units': 513}, {'min_units': 9, 'max_units': 3}, {'energy_per_metal': 0},
                       {'tolerance': float('nan')}, {'tolerance': .3}, {'differential_terrain': 'yes'},
                       {'engagement_gap': (10, 20)}]:
            with self.assertRaises(ValueError, msg=str(kwargs)):
                self.build('invalid', **kwargs)
            self.assertFalse((self.base / 'invalid').exists())
        with self.assertRaisesRegex(ValueError, 'overwrite'):
            panels.build(self.base, self.catalog, self.pools, **SMALL)
        data = json.loads(self.pools.read_text())
        data['factions']['armada']['combat'].append('corlight')
        self.pools.write_text(json.dumps(data))
        with self.assertRaisesRegex(ValueError, 'faction'):
            self.build('wrong')
        self.assertFalse((self.base / 'wrong').exists())

    def test_cli_builds_bundle_and_reports_errors(self):
        out = self.base / 'cli'
        argv = ['prog', '--catalog', str(self.catalog), '--pools', str(self.pools), '--out', str(out), '--seed', '5',
                '--train-cases', '4', '--development-cases', '0', '--final-cases', '2', '--max-units', '30',
                '--pressure-ratios', '1.5,2', '--engagement-gap', '640', '900']
        with mock.patch.object(sys, 'argv', argv):
            panels.main()
        manifest = read(out / 'manifest.json')
        self.assertEqual(manifest['settings']['pressure_ratios'], [1.5, 2.0])
        self.assertEqual(manifest['settings']['engagement_gap'], [640, 900])
        self.assertEqual(len(manifest['cases']), 6)
        with mock.patch.object(sys, 'argv', argv):
            with self.assertRaises(SystemExit) as raised:
                panels.main()
        self.assertEqual(raised.exception.code, 1)


if __name__ == '__main__':
    unittest.main()
