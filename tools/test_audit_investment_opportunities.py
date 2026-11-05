import importlib.util
from pathlib import Path
import unittest

SPEC = importlib.util.spec_from_file_location("investment_audit", Path(__file__).with_name("audit-investment-opportunities.py"))
audit = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(audit)


def episode(mask=(True, True, True, False)):
    return dict(rows=[dict(tick=i * 90, mask=list(mask), action=next((i for i in range(1, 4) if mask[i]), 0)) for i in range(20)],
                native_rejections=0, rejected_jobs=0, unresolved_jobs=0,
                census_truncated=False, census_dropped_rows=0)


class CoverageTests(unittest.TestCase):
    def test_reference_zero_choices_does_not_fail_opportunity_targets(self):
        data = {name: episode() for name in audit.OPPORTUNITIES}
        data["local-pressure"] = episode((True, True, False, True))
        data["normal-baseline"] = episode((True, False, False, False))
        self.assertEqual(audit.evaluate(data)["verdict"], "PASS")

    def test_missing_family_rows_or_failure_fields_fail_closed(self):
        data = {name: episode() for name in audit.OPPORTUNITIES}
        self.assertEqual(audit.evaluate(data)["verdict"], "FAIL")
        data["normal-baseline"] = episode()
        data["energy-deficit"]["rows"] = []
        self.assertEqual(audit.evaluate(data)["verdict"], "FAIL")
        del data["builders-vacancy"]["unresolved_jobs"]
        with self.assertRaises(ValueError):
            audit.evaluate(data)

    def test_same_tick_distinct_passes_join_in_order_without_inflating_choices(self):
        census = [dict(tick=90, host_status="off_cadence", stages={}),
                  dict(tick=90, host_status="offer_pass_evaluated", stages={"armmex/host_egress_allowed": 2}),
                  dict(tick=90, host_status="offer_pass_evaluated", stages={"armsolar/host_egress_allowed": 1})]
        rows = [dict(tick=90, mask=[True, True, False, False]),
                dict(tick=90, mask=[True, False, True, False])]
        audit.verify_mask_census(rows, census)
        rows[1]["mask"] = [True, True, False, False]
        with self.assertRaises(ValueError):
            audit.verify_mask_census(rows, census)

    def test_native_lowercase_completion_requires_frame_and_activation(self):
        job = dict(state="completed", progress=1, activated=True, completed_tick=90,
                   frame=9, job=1, definition="armmex", first_income_tick=91,
                   generated=dict(metal=1, energy=0))
        self.assertEqual(len(audit.completed_jobs([job])), 1)
        job["frame"] = None
        with self.assertRaises(ValueError):
            audit.completed_jobs([job])

    def test_historical_completed_activated_product_remains_after_loss(self):
        job = dict(state="lost", progress=1, activated=True, completed_tick=90,
                   frame=9, job=1, definition="armmex", first_income_tick=91,
                   generated=dict(metal=3, energy=0))
        rows = audit.completed_jobs([job])
        self.assertEqual(len(rows), 1)
        self.assertEqual(rows[0]["final_state"], "lost")
        job.update(completed_tick=None, activated=False, progress=0.5)
        self.assertEqual(audit.completed_jobs([job]), [])

    def test_actual_masks_only_and_truncation_refuses_conversion(self):
        data = {name: episode() for name in audit.FAMILIES}
        data["local-pressure"] = episode((True, True, False, True))
        data["energy-deficit"]["rows"] = [dict(tick=i * 90, mask=[True, True, False, False], action=1) for i in range(20)]
        self.assertEqual(audit.evaluate(data)["verdict"], "FAIL")
        data["energy-deficit"] = episode()
        data["builders-vacancy"]["census_dropped_rows"] = 1
        self.assertEqual(audit.evaluate(data)["verdict"], "FAIL")


if __name__ == "__main__":
    unittest.main()
