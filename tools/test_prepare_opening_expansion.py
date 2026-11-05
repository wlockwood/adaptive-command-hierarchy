import importlib.util, pathlib, unittest
ROOT=pathlib.Path(__file__).resolve().parents[1]
spec=importlib.util.spec_from_file_location('opening_expansion',ROOT/'tools/prepare-opening-expansion.py')
class ExpansionBundleTests(unittest.TestCase):
 def test_prospective_bundle_has_matched_arms_and_real_commander_starts(self):
  module=importlib.util.module_from_spec(spec);spec.loader.exec_module(module);bundle=module.build()
  self.assertEqual(len(bundle['scenarios']),6)
  for layout in ['open','ridge']:
   arms=[s for s in bundle['scenarios'] if s['layout']==layout]
   self.assertEqual(len(arms),3)
   starts=[s['config']['starts'] for s in arms];self.assertTrue(all(x==starts[0] for x in starts))
   for s in arms:self.assertEqual(s['config']['starting_resources'],{'metal':1000,'energy':1000})
   self.assertGreater(len(bundle['maps'][layout]['metal_nodes']),6)
 def test_slope_masks_and_explicit_priority_limits_do_not_use_elevation_threshold(self):
  module=importlib.util.module_from_spec(spec);spec.loader.exec_module(module);bundle=module.build()
  ridge=bundle['maps']['ridge'];self.assertGreater(max(ridge['heights']['values']),10)
  self.assertTrue(any(not all(layer['passable']) for layer in ridge['passability']))
  for s in bundle['scenarios']:
   if s['arm']!='baseline':
    self.assertTrue(s['config']['adaptive_economy']['temporary_priority'])
    self.assertNotIn('reserve_ready_steps',s['config']['builder_scheduling'])
