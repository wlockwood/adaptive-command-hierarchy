"""Final scoped diagnostic preparation only; no simulator invocation."""
import copy
import importlib.util
from pathlib import Path
import tempfile
import unittest

ROOT=Path(__file__).resolve().parents[1]
spec=importlib.util.spec_from_file_location('pressure_v7',ROOT/'examples/bar-opening/pressure-v7/pressure_v7.py')
v7=importlib.util.module_from_spec(spec);spec.loader.exec_module(v7)

class ScopedDiagnostic(unittest.TestCase):
    def test_only_economy_scope_and_diagnostic_identity_change(self):
        for release,risk in [(None,False),(2710,False),(2710,True)]:
            before=v7.v6.case_config(release,risk);after=v7.case_config(release,risk)
            self.assertNotIn('adaptive_economy',after)
            self.assertEqual(after['adaptive_economy_per_side'],[before['adaptive_economy'],None])
            self.assertIn('pressure-v7 scoped-diagnostic',after['name'])
            after['name']=before['name'];after['adaptive_economy']=after.pop('adaptive_economy_per_side')[0]
            self.assertEqual(after,before)
        self.assertEqual(v7.RULE,v7.v6.RULE)
        self.assertEqual(v7.map_config(),v7.v6.map_config())

    def test_risk_pair_only_changes_name_and_side_zero_risk_flag(self):
        off,on=v7.case_config(2710,False),v7.case_config(2710,True)
        for c in [off,on]:
            v7.validate(c,pressure=True);c.pop('name')
            c['adaptive_economy_per_side'][0].pop('risk_priced_continuation',None)
        self.assertEqual(off,on)

    def test_invalid_scope_combinations_are_refused(self):
        for mutate in [lambda c:c.update(adaptive_economy=None),
                       lambda c:c['adaptive_economy_per_side'].__setitem__(1,copy.deepcopy(c['adaptive_economy_per_side'][0])),
                       lambda c:c.update(operations=False),
                       lambda c:c.update(investment_policy={}),
                       lambda c:c['builder_scheduling'].update(incremental_extractors={})]:
            c=v7.case_config(2710,False);mutate(c)
            with self.assertRaises(ValueError):v7.validate(c,pressure=True)

    def test_new_preparation_pins_all_family_ancestors(self):
        with tempfile.TemporaryDirectory() as tmp:
            out=Path(tmp)/'prepared';m=v7.prepare(out)
            self.assertEqual(m['format'],'pressure-v7-registration')
            self.assertEqual(v7.check(out),[])
            self.assertIn(str(Path(v7.v6.__file__).resolve()),[p['path'] for p in m['source_pins']])
            self.assertEqual(v7.read(out/'inputs/map.json'),v7.v6.map_config())
            with self.assertRaises(FileExistsError):v7.prepare(out)

if __name__=='__main__':unittest.main()
