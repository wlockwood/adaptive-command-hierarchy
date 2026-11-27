import json
from pathlib import Path
import tempfile
import unittest

from tools.run_hierarchy_leverage import assess_leverage


class OperationsLeverageTests(unittest.TestCase):
    def test_gain_requires_verified_different_work_without_a_lost_objective(self):
        trace_name = "delivery-source-trace.json"
        policy = {"kind": "policy", "tick": 100, "fact": {
            "tick": 100, "action": 3, "teacher_action": 1, "selected_objective": 11,
            "applies_override": True, "mask": [True, True, False, True, False],
        }}
        delivery = {"kind": "admission", "tick": 110, "fact": {"job": 3, "platoon": 2}}
        objective = ["protect_until", 0, "armmex", 32.0, 32.0]
        baseline = {"score": 0.75, "successful_objectives": [objective], "casualty_metal": 0,
                    "audit": {"disposition": "verified"}, "resource_violations": [],
                    "unresolved_objective_targets": []}
        learned = dict(baseline, score=0.84)
        pairs = {"case": {"identity": baseline, "preference": learned}}
        with tempfile.TemporaryDirectory() as directory:
            out = Path(directory)
            for arm in pairs["case"]:
                (out / "case" / arm).mkdir(parents=True)
            (out / "case/identity" / trace_name).write_text(json.dumps({"events": []}))
            candidate = out / "case/preference" / trace_name
            candidate.write_text(json.dumps({"events": [policy]}))
            self.assertFalse(assess_leverage(out, pairs)["eligible"])
            candidate.write_text(json.dumps({"events": [policy, delivery]}))
            self.assertTrue(assess_leverage(out, pairs)["eligible"])
            learned["successful_objectives"] = []
            self.assertFalse(assess_leverage(out, pairs)["eligible"])

    def test_deferred_investment_trace_can_omit_its_uncommitted_job(self):
        with tempfile.TemporaryDirectory() as directory:
            out = Path(directory)
            outcomes = {}
            for arm, action, score in (("identity", 3, 1.0), ("preference", 0, 1.1)):
                folder = out / "case" / arm
                folder.mkdir(parents=True)
                (folder / "delivery-source-trace.json").write_text('{"events": []}')
                observation = dict(tick=1, action=action, teacher_action=3,
                                   mask=[True, False, False, True])
                if action == 3:
                    observation["job"] = 11
                colegal = dict(tick=2, action=1, teacher_action=1, job=12,
                               mask=[True, True, False, True])
                forced = dict(tick=3, action=0, teacher_action=0,
                              mask=[True, False, False, False])
                path = folder / "result.json"
                path.write_text(json.dumps({"sides": [
                    {"investment_decisions": [observation, colegal, forced]},
                ]}))
                outcomes[arm] = dict(score=score, successful_objectives=[], casualty_metal=0,
                                     audit={"disposition": "verified"}, resource_violations=[],
                                     unresolved_objective_targets=[], result=str(path))
            report = assess_leverage(out, {"case": outcomes}, "quartermaster")
            self.assertTrue(report["eligible"])
            evidence = report["cases"]["case"]
            self.assertIsNone(evidence["overrides"][0]["job"])
            self.assertEqual((evidence["decisions"], evidence["free_decisions"]), (3, 2))
            for arm in outcomes:
                self.assertEqual(evidence["investment_choice_coverage"][arm]["colegal_pairs"],
                                 {"mex+llt": 1})
