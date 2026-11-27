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
