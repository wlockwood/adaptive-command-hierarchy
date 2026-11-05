"""Pure prospective fixture checks. No native execution or historical outcomes."""
import importlib.util
import copy
from pathlib import Path
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[1]
SPEC = importlib.util.spec_from_file_location("pressure_v4", ROOT / "examples/bar-opening/pressure-v4/pressure_v4.py")
v4 = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(v4)


class PressureV4(unittest.TestCase):
    def test_opponent_is_nearby_defended_economy_with_combat_not_scout_pressure(self):
        calibration = v4.case_config(None, False)
        pressure = v4.case_config(3450, False)
        v4.validate(calibration, pressure=False)
        v4.validate(pressure, pressure=True)
        units = [s['definition'] for s in pressure['plans'][1] if s['kind'] == 'produce']
        self.assertEqual(units, ['armpw', 'armpw'])
        self.assertNotIn('armflea', units)
        self.assertLess(v4.distance(v4.FORWARD, v4.ENEMY_MEX), 400)
        self.assertGreater(v4.distance(v4.FORWARD, v4.ENEMY_START), 500)
        self.assertEqual(pressure['plans'][1][6]['not_before_tick'], 3450)
        self.assertFalse(pressure['continued_production'])

    def test_risk_pair_only_changes_name_and_risk_switch(self):
        off, on = v4.case_config(3450, False), v4.case_config(3450, True)
        for c in [off, on]:
            c.pop('name')
            c['adaptive_economy'].pop('risk_priced_continuation', None)
        self.assertEqual(off, on)

    def test_preparation_is_new_directory_only_and_all_inputs_are_pinned(self):
        with tempfile.TemporaryDirectory() as tmp:
            out = Path(tmp) / 'prepared'
            m = v4.prepare(out)
            self.assertEqual(m['proposal']['world_calls'], 3)
            self.assertEqual(m['rule']['offset_ticks'], 30)
            self.assertEqual(v4.check(out), [])
            self.assertFalse((out / 'pressure-off.json').exists())
            with self.assertRaises(FileExistsError):
                v4.prepare(out)
            (out / 'inputs/map.json').write_bytes(b'{}')
            self.assertTrue(v4.check(out))

    def test_scout_or_extra_production_or_changed_home_is_rejected(self):
        for mutate in [lambda c: c['plans'][1][6].update(definition='armflea'),
                       lambda c: c.update(continued_production=True),
                       lambda c: c['plans'][1][0]['position'].update(x=3300)]:
            c = v4.case_config(3450, False)
            mutate(c)
            with self.assertRaises(ValueError):
                v4.validate(c, pressure=True)

    def test_timing_preflight_refuses_pair_after_the_calibrated_unfinished_window(self):
        result = {'sides': [{'side': 0, 'jobs': [{'definition': 'armmex',
                    'requested_position': v4.point(v4.FORWARD), 'completed_tick': 4009,
                    'activated': True, 'progress': 1.0, 'job': 9, 'project': 17, 'frame': 200}]},
                  {'side': 1, 'jobs': []}], 'construction_trace': {'events': []}}
        for tick, kind in [(3330, {'placed': {'project': 17, 'frame': 200}}),
                           (4009, {'completed': {'project': 17, 'frame': 200}}),
                           (4010, {'activated': {'frame': 200}})]:
            result['construction_trace']['events'].append(dict(side=0,event=dict(job=9,tick=tick,kind=kind)))
        prepared = v4.opponent_plan(None)
        for i, step in enumerate(prepared):
            j = dict(job=1000001+i, definition=step['definition'], requested_position=step['position'],
                     completed_tick=2000+i, activated=True, progress=1.0, project=100+i, frame=200+i)
            result['sides'][1]['jobs'].append(j)
            for tick, kind in [(1000+i, {'placed': dict(project=j['project'], frame=j['frame'])}),
                               (2000+i, {'completed': dict(project=j['project'], frame=j['frame'])}),
                               (2001+i, {'activated': dict(frame=j['frame'])})]:
                result['construction_trace']['events'].append(dict(side=1,event=dict(job=j['job'],tick=tick,kind=kind)))
        effective = {'sides': [{}, {'bootstrap_jobs': prepared}]}
        report = v4.timing_preflight(result, 3365, effective)
        self.assertTrue(report['nominal_no_assist_window_possible'])
        self.assertFalse(report['physical_pressure_proven'])
        with self.assertRaises(ValueError):
            v4.timing_preflight(result, 3990, effective)
        result['sides'][1]['jobs'].pop(0)
        with self.assertRaises(ValueError):
            v4.timing_preflight(result, 3365, effective)

    def test_release_requires_exact_matched_progress_and_no_damage(self):
        events = [{'side': 0, 'event': {'job': 9, 'tick': 3330, 'kind': {'placed': {'project': 17, 'frame': 200}}}},
                  {'side': 0, 'event': {'job': 9, 'tick': 3335, 'kind': {'progress': {'project': 17, 'progress': .1}}}}]
        result = {'name': v4.case_config(None, False)['name'], 'seed': v4.SEED, 'ticks': v4.HORIZON,
                  'rejected_actions': 0, 'referee': {'damage_events': 0},
                  'construction_trace': {'events': events, 'damage': [], 'truncated': False},
                  'sides': [{'side': 0, 'jobs': [{'job': 9, 'project': 17, 'frame': 200, 'builder': 100,
                    'definition': 'armmex', 'requested_position': v4.point(v4.FORWARD)}],
                    'units': [{'unit': 100, 'definition': 'armck'}]}, {'side': 1, 'jobs': []}]}
        self.assertEqual(v4.release_from_result(result), 3365)
        for mutate in [lambda r: r['construction_trace'].update(truncated=True),
                       lambda r: r['referee'].update(damage_events=1),
                       lambda r: r['construction_trace']['events'][1]['event']['kind']['progress'].update(project=18),
                       lambda r: r['sides'][0]['units'][0].update(definition='armcom')]:
            changed = copy.deepcopy(result)
            mutate(changed)
            with self.assertRaises(ValueError):
                v4.release_from_result(changed)


if __name__ == '__main__':
    unittest.main()
