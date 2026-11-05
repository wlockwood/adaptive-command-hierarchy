"""Focused offline tests. Run: python -B -m unittest discover -s tools -p test_audit_tactical_service.py"""
import copy
import importlib.util
from pathlib import Path
import unittest

SPEC = importlib.util.spec_from_file_location("audit", Path(__file__).with_name("audit-tactical-service.py"))
audit = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(audit)


def unit(uid="a", side=0, **kw):
    return dict(id=uid, side=side, definition="test", health=10, max_health=10,
                range=10, position={"x": 0, "z": 0}, **kw)


def frame(tick, units, contacts=()):
    return {"tick": tick, "referee": {"units": units},
            "actors": [{"side": 0, "contacts": list(contacts),
                        "units": [u for u in units if u["side"] == 0]}]}


def replay(frames):
    return {"frames": frames, "sample_stride": 1, "ticks_per_second": 30}


CATALOG = {"test": {"metal_cost": 0, "energy_cost": 300}}


class ScorecardTests(unittest.TestCase):
    def test_resource_vectors_zero_and_missing_are_distinct(self):
        self.assertEqual(audit.cost_vector("test", CATALOG), {"metal": 0, "energy": 300})
        self.assertEqual(audit.cost_vector("unknown", CATALOG), {"metal": None, "energy": None})
        self.assertEqual(audit.sum_costs([{"metal": 0, "energy": None}]),
                         {"metal": 0, "energy": None})

    def test_no_damage_or_observer_attribution_from_hp_and_shots(self):
        enemy = unit("b", 1, shots_fired=[0])
        damaged = copy.deepcopy(enemy)
        damaged["health"] = 2
        result = audit.analyze(replay([frame(0, [unit(shots_fired=[0]), enemy]),
                                       frame(1, [unit(shots_fired=[1]), damaged])]), CATALOG)
        self.assertIsNone(result["unavailable"]["per_unit_inflicted_resource_damage"])
        self.assertIsNone(result["unavailable"]["per_observer_marginal_information"])
        self.assertEqual(result["units"][0]["launches"][0]["count"], 1)
        self.assertNotIn("victim", result["units"][0]["launches"][0])

    def test_sampled_launch_is_bracket_not_exact_and_no_startup_credit(self):
        result = audit.analyze(replay([frame(0, [unit(shots_fired=[5])]),
                                       frame(10, [unit(shots_fired=[8])])]), CATALOG)
        launch = result["units"][0]["launches"][0]
        self.assertEqual(launch, {"after_tick": 0, "by_tick": 10, "exact_tick": None,
                                  "weapon": 0, "count": 3})
        self.assertIsNone(result["launch_participation"]["same_tick_pairs"])

    def test_missing_counter_breaks_attribution_chain(self):
        result = audit.analyze(replay([frame(0, [unit(shots_fired=[0])]),
                                       frame(1, [unit()]),
                                       frame(2, [unit(shots_fired=[2])])]), CATALOG)
        self.assertEqual(result["units"][0]["launches"], [])
        self.assertEqual(result["units"][0]["counter_missing_samples"], 1)
        self.assertIsNone(result["units"][0]["observed_launch_count"])

    def test_roster_removal_costs_once_and_records_sampling_bound(self):
        result = audit.analyze(replay([frame(0, [unit()]), frame(4, []), frame(8, [])]), CATALOG)
        self.assertEqual(result["resource_roster"]["removed_cost"], {"metal": 0, "energy": 300})
        self.assertEqual(result["units"][0]["first_absent"], {"after_tick": 0, "by_tick": 4})

    def test_contact_memory_is_not_los_and_gap_is_not_continuity(self):
        contact = {"id": "b", "visibility": "line_of_sight"}
        memory = {"id": "b", "visibility": "remembered"}
        result = audit.analyze(replay([frame(0, [], [contact]), frame(1, [], [contact]),
                                       frame(3, [], [contact]), frame(4, [], [memory])]), CATALOG)
        c = result["shared_contacts"]["contacts"][0]
        self.assertEqual(c["los_intervals"], [[0, 1], [3, 3]])
        self.assertEqual(c["los_samples"], 3)
        self.assertEqual(c["first_los_tick"], 0)
        self.assertEqual(c["states"]["remembered"], [[4, 4]])

    def test_actual_same_tick_and_window_participation(self):
        units0 = [unit("a", shots_fired=[0]), unit("c", shots_fired=[0])]
        units1 = [unit("a", shots_fired=[1]), unit("c", shots_fired=[1])]
        result = audit.analyze(replay([frame(0, units0), frame(1, units1)]), CATALOG)
        self.assertEqual(result["launch_participation"]["same_tick_pairs"],
                         [{"units": ["a", "c"], "ticks": [1]}])
        self.assertEqual(result["launch_participation"]["windows"][0]["units"], ["a", "c"])

    def test_missing_referee_is_not_empty_roster_or_zero_loss(self):
        result = audit.analyze(replay([frame(0, [unit()]), {"tick": 1}]), CATALOG)
        self.assertIsNone(result["resource_roster"]["removed_cost"])
        self.assertIsNone(result["units"][0]["removed_at_end"])
        self.assertIsNone(result["shared_contacts"]["frames_without_los"])

    def test_invalid_ticks_rejected(self):
        with self.assertRaises(ValueError):
            audit.analyze(replay([frame(1, []), frame(1, [])]), CATALOG)

    def test_survivor_health_is_reported_without_pricing_damage_as_spending(self):
        survivor = unit(shots_fired=[0])
        survivor["health"] = 1
        result = audit.analyze(replay([frame(0, [unit(shots_fired=[0])]),
                                       frame(1, [survivor])]), CATALOG)
        self.assertEqual(result["units"][0]["final_health"], 1)
        self.assertEqual(result["units"][0]["final_health_fraction"], 0.1)
        self.assertEqual(result["resource_roster"]["removed_cost"], {"metal": 0, "energy": 0})

    def test_counter_reset_not_launch_and_later_known_delta_remains_lower_bound(self):
        result = audit.analyze(replay([frame(0, [unit(shots_fired=[5])]),
                                       frame(1, [unit(shots_fired=[0])]),
                                       frame(2, [unit(shots_fired=[1])])]), CATALOG)
        self.assertEqual(result["units"][0]["counter_discontinuities"], 1)
        self.assertIsNone(result["units"][0]["observed_launch_count"])
        self.assertEqual(result["units"][0]["known_launch_count_lower_bound"], 1)
        self.assertFalse(result["launch_participation"]["exact_timing_complete"])

    def test_launch_before_support_is_measured_without_calling_it_a_hit(self):
        result = audit.analyze(replay([
            frame(0, [unit("a", shots_fired=[0]), unit("c", shots_fired=[0])]),
            frame(1, [unit("a", shots_fired=[1]), unit("c", shots_fired=[0])]),
            frame(2, [unit("a", shots_fired=[1]), unit("c", shots_fired=[1])])]), CATALOG)
        self.assertEqual(result["launch_participation"]["launches_before_other_first_launch"],
                         [{"unit": "a", "other_unit": "c", "other_first_launch_tick": 2,
                           "launch_count_before": 1, "first_launch_tick": 1,
                           "last_launch_tick_before": 1}])

    def test_retained_candidate_facts_and_attribution_limits(self):
        import json
        root = Path(__file__).resolve().parents[1]
        path = root / "runs/ach-1030/candidate/replay.json"
        if not path.exists():
            self.skipTest("Retained captures are optional local analysis artifacts")
        with path.open(encoding="utf-8") as handle:
            capture = json.load(handle)
        with (root / "examples/bar-extended-platoons/inputs/catalog.json").open(encoding="utf-8") as handle:
            catalog = json.load(handle)["unit_catalog"]
        result = audit.analyze(capture, catalog)
        units = {u["definition"]: u for u in result["units"]}
        self.assertEqual([e["exact_tick"] for e in units["armflea"]["launches"]], [97, 115, 133])
        self.assertEqual(units["armpw"]["first_absent"]["by_tick"], 568)
        self.assertEqual([units[k]["launches"][0]["exact_tick"] for k in
                          ["armpw", "armflash", "armrock", "armwar"]], [509, 509, 624, 881])
        self.assertEqual(result["resource_roster"]["removed_cost"], {"metal": 185, "energy": 2100})
        self.assertAlmostEqual(units["armwar"]["final_health"], 20.827045440673828)
        pawn = next(c for c in result["shared_contacts"]["contacts"] if c["id"] == "4294967300")
        self.assertIn([67, 258], pawn["los_intervals"])
        self.assertTrue(all(v is None for v in result["unavailable"].values()))


if __name__ == "__main__":
    unittest.main()
