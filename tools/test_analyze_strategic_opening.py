"""Synthetic evidence only, with no native calls or engine imports."""
import copy
import importlib.util
from pathlib import Path
import unittest

SPEC = importlib.util.spec_from_file_location("macro_analysis", Path(__file__).with_name("analyze-strategic-opening.py"))
analysis = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(analysis)


class Analysis(unittest.TestCase):
    def fixture(self):
        unit = lambda i, definition: dict(id=str(i), side=0, active=True, health=100, definition=definition, position=dict(x=100, z=100))
        child = lambda i, kind: dict(platoon=str(i), decision=dict(mission=dict(id=str(i), revision=1, kind=kind, priority=70, issued=0, expires=9000, target="99"), reports=[], ownership=[]))
        catalog = {"armwar": dict(simulation=dict(weapons=[dict(damage=55)])),
                   "armflea": dict(simulation=dict(weapons=[dict(damage=10)]))}
        replay = dict(frames=[dict(tick=150, actors=[dict(side=0, units=[unit(1, "armwar"), unit(2, "armwar")], contacts=[])])],
            decisions=[dict(tick=150, side=0, team=dict(platoons=[child(1, "defend"), child(2, "raid")],
                assignments=[dict(unit="1", platoon="1", state="assigned"), dict(unit="2", platoon="2", state="assigned")]))])
        return catalog, replay

    def test_requires_live_owned_damaging_members_of_two_actual_missions(self):
        catalog, replay = self.fixture()
        result = analysis.concurrency(replay, catalog)
        self.assertEqual(result["status"], "observed_members")
        self.assertEqual(len(result["witnesses"]), 1)
        self.assertFalse(result["witnesses"][0]["missions"][1]["target_currently_identified"])
        replay["decisions"][0]["team"]["assignments"] = []
        self.assertEqual(analysis.concurrency(replay, catalog)["status"], "not_observed")

    def test_scout_dead_inactive_and_missing_snapshot_cannot_prove_concurrency(self):
        catalog, replay = self.fixture()
        for change in (dict(definition="armflea"), dict(health=0), dict(active=False)):
            altered = copy.deepcopy(replay)
            altered["frames"][0]["actors"][0]["units"][1].update(change)
            self.assertEqual(analysis.concurrency(altered, catalog)["status"], "not_observed")
        replay["frames"][0]["tick"] = 151
        self.assertEqual(analysis.concurrency(replay, catalog)["same_tick_records_examined"], 0)
        self.assertEqual(analysis.concurrency(None, catalog)["status"], "unknown")

    def test_metadata_comparison_reports_real_key_change(self):
        catalog, replay = self.fixture()
        next_frame = copy.deepcopy(replay["frames"][0]); next_frame["tick"] = 300
        next_record = copy.deepcopy(replay["decisions"][0]); next_record["tick"] = 300
        next_record["team"]["platoons"][0]["decision"]["mission"].update(priority=100, revision=2)
        replay["frames"].append(next_frame); replay["decisions"].append(next_record)
        event = analysis.concurrency(replay, catalog)["metadata_changes"][0]
        self.assertFalse(event["same_key"])
        self.assertTrue(event["same_members"])

    def test_eligible_permission_and_unmatched_dispatch_are_not_native_completion(self):
        money = dict(metal=0, energy=0)
        result = dict(ticks=9000, sides=[dict(side=0, jobs=[], economy=dict(metal_spent=0, energy_spent=0),
            macro_strategy=dict(decisions=[], admissions=[dict(phase="eligible", tick=10, job=1, definition="armwar", category="military", outcome={"admitted": {"epoch": 1}}),
                dict(phase="dispatched", tick=11, job=2, definition="armwar", category="military", outcome={"admitted": {"epoch": 1}})]))])
        preview = dict(sides=[dict(required_initial_jobs=0, host_jobs=[])])
        summary = analysis.summarize(result, preview, {"armwar": dict(is_building=False)})
        self.assertEqual(summary["discretionary_dispatched_rows"], 1)
        self.assertEqual(summary["unmatched_dispatches"], 1)
        self.assertEqual(summary["completed_jobs"], 0)
        self.assertEqual(summary["engine_factory_released_products"], 0)
        self.assertIsNone(summary["dispatch_rows"][0]["actual_spent"])


if __name__ == "__main__":
    unittest.main()
