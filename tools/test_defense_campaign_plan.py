"""Finite campaign planning tests. These never execute a native battle."""
import importlib
import importlib.util
from pathlib import Path
import tempfile
import unittest


def catalog_fixture():
    units = {}
    costs = [('armllt', 1000, 60, 100), ('armbeamer', 2000, 60, 100),
             ('armhlt', 3000, 60, 100), ('armguard', 8000, 60, 100),
             ('armdrag', 8, 0, 10), ('armfort', 40, 500, 20),
             ('armpw', 48, 1260, 100), ('armstump', 225, 2100, 100),
             ('armart', 120, 3100, 100), ('armrock', 90, 2800, 100),
             ('armmex', 50, 500, 100)]
    for name, metal, energy, work in costs:
        mobile = name in ('armpw', 'armstump', 'armart', 'armrock')
        units[name] = dict(metal_cost=metal, energy_cost=energy, build_time=work,
            footprint=[2, 2], max_slope=1, max_water_depth=0,
            movement_class='bot2' if mobile else None,
            simulation=dict(radius=12, max_speed=30 if mobile else 0))
    return dict(unit_catalog=units)


def source_fixture():
    return dict(width=4096, depth=4096, water_level=0, static_blockers=[],
        heights=dict(cols=65, rows=65, step_x=64, step_z=64,
                     origin_x=0, origin_z=0, values=[10] * (65 * 65)),
        passability=[dict(movement_class='bot2', cols=256, rows=256,
            cell_size_x=16, cell_size_z=16, passable=[True] * (256 * 256))],
        metal_nodes=[dict(x=3000, z=2000, y=10, yield_value=1)])


def cases_fixture():
    result = []
    for map_index in range(2):
        for mission in ('protect_extractors', 'deny_region'):
            result.append(dict(id=f'map{map_index}-{mission}', family=f'map{map_index}',
                mission=mission, anchor=[2208, 2000], attack_goal=[3000, 2000],
                attackers=[dict(definition='armpw', position=[704, 1600 + i * 64], facing='east')
                           for i in range(4)], campaign_rotation=0, protected_nodes=[0],
                region=dict(min=[2800, 1600], max=[3400, 2400]),
                extractor_radius=50, seeds=[31], max_ticks=9000))
    return result


class CampaignPlanTests(unittest.TestCase):
    def setUp(self):
        self.assertIsNotNone(importlib.util.find_spec('defense_campaign_plan'),
                             'campaign preparation module is missing')
        self.m = importlib.import_module('defense_campaign_plan')

    def test_resource_levels_and_packets_have_exact_endpoints(self):
        catalog = catalog_fixture()
        levels = self.m.resource_levels(catalog)
        self.assertEqual(len(levels), 16)
        self.assertEqual(levels[0], 207)
        self.assertEqual(levels[-1], 7800)
        self.assertTrue(all(a < b for a, b in zip(levels, levels[1:])))
        for archetype in self.m.ATTACK_RECIPES:
            self.assertEqual(self.m.force_definitions(catalog, archetype, levels[0], 0), ['armpw'] * 3)
        self.assertEqual(self.m.force_definitions(catalog, 'assault', levels[-1], 15), ['armstump'] * 30)
        self.assertEqual(len(self.m.force_definitions(catalog, 'raiders', levels[-1], 15)), 113)

    def test_actual_force_cost_never_drops_below_initial_wave_or_exceeds_final_cap(self):
        catalog = catalog_fixture()
        levels = self.m.resource_levels(catalog)
        for archetype in self.m.ATTACK_RECIPES:
            actual = [self.m._cost(self.m.force_definitions(catalog, archetype, value, level),
                                   catalog)['resource_value'] for level, value in enumerate(levels)]
            with self.subTest(archetype=archetype):
                self.assertTrue(all(a <= b for a, b in zip(actual, actual[1:])), actual)
                self.assertGreaterEqual(min(actual), 207)
                self.assertLessEqual(max(actual), 7800)
        artillery = self.m.force_definitions(catalog, 'artillery', levels[1], 1)
        self.assertEqual(artillery, ['armart', 'armart'])
        self.assertGreater(self.m._cost(artillery, catalog)['resource_value'], levels[1])

    def test_nested_staging_keeps_source_wave_and_avoids_impassable_slots(self):
        source = source_fixture()
        case = cases_fixture()[0]
        # A blocked patch behind the source row must not turn into a spawn.
        mask = source['passability'][0]
        for row in range(120, 125):
            for col in range(16, 24):
                mask['passable'][row * 256 + col] = False
        force = self.m.stage_force(case, ['armpw'] * 113, catalog_fixture(), source)
        self.assertEqual(force[:3], case['attackers'][:3])
        self.assertEqual(len(force), 113)
        self.assertEqual(len({tuple(p['position']) for p in force}), 113)
        from defense_template_transfer import body_clear, tactical_mask
        tactical = tactical_mask(source, 'bot2')
        self.assertTrue(all(body_clear(tactical, p['position'], 12) for p in force))

    def test_an_unsafe_source_initial_wave_is_rejected_instead_of_relocated(self):
        source, case = source_fixture(), cases_fixture()[0]
        source['passability'][0]['passable'][100 * 256 + 44] = False
        with self.assertRaisesRegex(ValueError, 'source initial'):
            self.m.stage_force(case, ['armpw'] * 3, catalog_fixture(), source)

    def test_plan_pairs_every_design_with_256_identical_contexts(self):
        cases, catalog, source = cases_fixture(), catalog_fixture(), source_fixture()
        maps = {case['id']: source for case in cases}
        plan = self.m.build_plan(catalog, cases, maps, plan_root=Path('prepared-test'))
        self.assertEqual(plan['energy_per_metal'], 60)
        self.assertEqual(len(plan['contexts']), 256)
        self.assertEqual(plan['expected_trials_per_design'], 256)
        self.assertEqual(plan['planned_trials'], (len(plan['designs']) + 1) * 256)
        for design in plan['designs']:
            self.assertEqual(set(design['variants']), {str(i) for i in range(16)})
            for variant in design['variants'].values():
                self.assertLessEqual(variant['cost']['resource_value'], variant['caps']['resource_value'] + 1e-8)
                self.assertLessEqual(variant['cost']['build_work'], variant['caps']['build_work'])
        first = self.m.request_for_job(plan, 0, 0)
        last = self.m.request_for_job(plan, 0, 15)
        control = self.m.request_for_job(plan, None, 0)
        self.assertEqual(first['defenders'], last['defenders'])
        self.assertEqual(first['attackers'], control['attackers'])
        self.assertEqual(control['defenders'], [])
        self.assertEqual(first['seed'], 31)
        self.assertTrue(plan['campaign_attacker'])
        self.assertTrue(first['campaign_attacker'])
        self.assertTrue(first['enhanced_attacker'])
        legacy = dict(plan)
        legacy.pop('campaign_attacker')
        self.assertNotIn('campaign_attacker', self.m.request_for_job(legacy, 0, 0))
        variants = plan['designs'][0]['variants'].values()
        self.assertEqual({v['template']['clear_gap'] for v in variants}, {0, 16, 32})
        self.assertEqual({(v['template']['barrier_definition'], v['template']['wall_count'])
                          for v in variants}, {(None, 0), ('armdrag', 8), ('armdrag', 16),
                                               ('armfort', 8), ('armfort', 16)})

    def test_each_curve_interleaves_both_seeds_and_job_ids_use_actual_seed(self):
        cases, source = cases_fixture(), source_fixture()
        plan = self.m.build_plan(catalog_fixture(), cases, {c['id']: source for c in cases},
                                 plan_root=Path('prepared-test'))
        self.assertEqual(len(plan['contexts']), 256)
        for curve in range(16):
            points = [c for c in plan['contexts'] if c['curve_index'] == curve]
            self.assertEqual([c['seed'] for c in points], [31, 47] * 8)
        for index, context in enumerate(plan['contexts']):
            self.assertTrue(context['id'].endswith(f"-s{context['seed']}"))
            self.assertEqual(self.m.request_for_job(plan, None, index)['seed'], context['seed'])
        self.assertFalse(plan['seed_schedule']['both_seeds_at_each_budget'])
        self.assertEqual(plan['seed_schedule']['points_per_seed_per_curve'], 8)

    def test_rotated_grid_never_overlaps_axis_aligned_build_footprints(self):
        catalog, case = catalog_fixture(), cases_fixture()[0]
        case['campaign_rotation'] = -45
        design = dict(composition=['armllt'] * 23)
        defenders = self.m.grid_placements(design, case, catalog, clear_gap=0,
            barrier_definition='armfort', wall_count=16)
        boxes = [self.m.footprint_bounds(p, catalog) for p in defenders]
        for i, a in enumerate(boxes):
            for b in boxes[:i]:
                self.assertFalse(self.m.bounds_overlap(a, b))
        self.assertEqual(len(defenders), 39)

    def test_snapshot_output_is_immutable_and_inputs_are_hash_checked(self):
        with tempfile.TemporaryDirectory() as td:
            root = Path(td)
            frozen = root / 'map.json'
            frozen.write_text('original')
            import hashlib
            plan = dict(input_sha256={str(frozen): hashlib.sha256(b'original').hexdigest()})
            self.m.validate_plan_inputs(plan)
            frozen.write_text('changed')
            with self.assertRaisesRegex(ValueError, 'changed'):
                self.m.validate_plan_inputs(plan)
            with self.assertRaises(FileExistsError):
                self.m.prepare_campaign(root)

    def test_real_study_snapshot_preserves_maps_and_projects_source_physics(self):
        import json
        with tempfile.TemporaryDirectory() as td:
            plan = self.m.prepare_campaign(Path(td) / 'prepared')
            self.assertEqual(len(plan['designs']), 459)
            self.assertEqual(len(plan['contexts']), 256)
            self.m.validate_plan_inputs(plan)
            for ci in (0, 2):
                case = plan['cases'][ci]
                original = Path(case['source_study']).parent / 'maps/map.json'
                self.assertEqual(Path(plan['map_paths'][case['id']]).read_bytes(), original.read_bytes())
                catalog = json.loads(Path(plan['catalogs'][case['id']]).read_bytes())
                units = catalog['unit_catalog']
                self.assertEqual(len(units), 11)
                self.assertTrue(units['armdrag']['neutral'])
                self.assertEqual(units['armfort']['simulation']['collision_mid_y'], 19)
                self.assertEqual(units['armguard']['simulation']['weapons'][0]['projectile_gravity'],
                                 100 if ci == 0 else 80)
                self.assertEqual(units['armmex']['extract_range'], 90 if ci == 0 else 50)
                self.assertIn('barrier_collision_v1', catalog['required_capabilities'])


if __name__ == '__main__':
    unittest.main()
