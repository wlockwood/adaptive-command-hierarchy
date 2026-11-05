"""Pending cohort inputs survive GC and drift cannot reach a native child."""
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import test_hybrid_cohort as cohorts
import test_training_case_cache as cache


class CohortIntegrity(unittest.TestCase):
    def test_pending_cohort_case_and_map_cannot_be_archived(self):
        fixture = cache.CaseCacheTests()
        fixture.setUp()
        try:
            case = fixture.bundle/'train/0000.json'
            fixture.state['pipeline']['cohort'] = {'members': [{'scenario': str(case)}]}
            fixture.save()
            result = fixture.run_cache()
            self.assertEqual(result['archived_bundles'], 0)
            self.assertTrue(case.exists())
            self.assertTrue((fixture.bundle/'inputs/map.json').exists())
        finally:
            fixture.doCleanups()

    def test_changed_declared_scenario_refuses_before_child_launch(self):
        with tempfile.TemporaryDirectory() as tmp, patch.object(cohorts.h, 'OwnedTask') as child:
            controller = cohorts.CohortControllerTests().controller(tmp)
            controller.open_cohort()
            member = controller.pipeline.state['cohort']['members'][0]
            Path(member['scenario']).write_text('{"name":"changed"}')
            with self.assertRaisesRegex(ValueError, 'changed|hash'):
                controller.schedule_pipeline()
            child.assert_not_called()

    def test_changed_map_and_catalog_are_bound_with_the_scenario(self):
        with tempfile.TemporaryDirectory() as tmp, patch.object(cohorts.h, 'OwnedTask') as child:
            controller = cohorts.CohortControllerTests().controller(tmp)
            root = Path(tmp)
            mapping = root/'map.json'; mapping.write_text('{"height":1}')
            catalog = root/'catalog.json'; catalog.write_text('{"cost":1}')
            scenario = root/'scenario.json'
            scenario.write_text(json.dumps({'map_path':'map.json','catalog_path':'catalog.json'}))
            controller.next_case = lambda: (str(scenario), 7)
            controller.open_cohort()
            member = controller.pipeline.state['cohort']['members'][0]
            self.assertEqual(set(member['input_sha256']), {str(scenario), str(mapping), str(catalog)})
            mapping.write_text('{"height":2}')
            with self.assertRaisesRegex(ValueError, 'changed|hash'):
                controller.schedule_pipeline()
            child.assert_not_called()

    def test_member_attempt_budget_is_not_overridden_by_legacy_failure_streak(self):
        with tempfile.TemporaryDirectory() as tmp:
            controller = cohorts.CohortControllerTests().controller(tmp, n=4, max_attempts=2)
            controller.open_cohort()
            for index, member in enumerate(controller.pipeline.state['cohort']['members'][:3]):
                job = f'failed-{index}'
                controller.pipeline.launch_member(member['member_id'], job, 0)
                controller.failed({'id':job,'branch':'pipeline','kind':'rollout'},
                                  {'status':'exited','actual_exit_code':1})
            self.assertNotIn('pipeline', controller.state['disabled'])
            self.assertEqual(controller.pipeline.state['cohort']['status'], 'collecting')
            self.assertEqual(controller.pipeline.state['cohort']['progress']['c000000-m000']['status'], 'pending')


if __name__ == '__main__':
    unittest.main()
