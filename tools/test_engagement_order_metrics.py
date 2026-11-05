"""Focused offline tests. Run: python -B -m unittest discover -s tools -p test_engagement_order_metrics.py"""
import importlib.util
from pathlib import Path
import unittest

SPEC = importlib.util.spec_from_file_location("metrics", Path(__file__).with_name("engagement-order-metrics.py"))
metrics = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(metrics)

CATALOG = {"pawn": {"metal_cost": 54.0}, "rock": {"metal_cost": 120.0}, "foe": {"metal_cost": 10.0}}


def unit(uid, definition, x, rng, shots=0, health=100.0):
    return dict(id=uid, definition=definition, health=health, range=rng, shots_fired=[shots],
                position={"x": x, "z": 0.0})


def frame(own, foes):
    return {"actors": [{"side": 0, "units": own}, {"side": 1, "units": foes}]}


def replay(frames, losses=0):
    return {"frames": frames, "final_tick": len(frames) - 1,
            "summary": {"outcomes": [{"side": 0, "success": True, "losses": losses}]}}


class EngagementOrderMetrics(unittest.TestCase):
    def test_short_unit_exposed_before_long_fire_and_death_are_counted(self):
        foe = unit("f", "foe", 200.0, 100.0)
        frames = [
            frame([unit("p", "pawn", 0.0, 180.0), unit("r", "rock", -500.0, 475.0)], [foe]),
            frame([unit("p", "pawn", 150.0, 180.0), unit("r", "rock", -400.0, 475.0)], [foe]),
            frame([unit("p", "pawn", 150.0, 180.0), unit("r", "rock", -300.0, 475.0)], [foe]),
            frame([unit("r", "rock", -200.0, 475.0, shots=1)], [foe]),
        ]
        out = metrics.analyze(replay(frames, losses=1), CATALOG)
        self.assertEqual(out["first_long_fire"], 3)
        self.assertEqual(out["first_short_exposure"], 1)
        self.assertEqual(out["short_exposed_ticks_before_long_fire"], 2)
        self.assertEqual(out["metal_lost"], 54.0)
        self.assertEqual(out["units"]["p"]["died"], 3)
        self.assertIsNone(out["units"]["r"]["died"])

    def test_missing_cost_leaves_metal_unknown_not_zero(self):
        frames = [frame([unit("x", "mystery", 0.0, 10.0)], []), frame([], [])]
        self.assertIsNone(metrics.analyze(replay(frames), {})["metal_lost"])

    def test_no_long_range_fire_counts_all_short_exposure(self):
        foe = unit("f", "foe", 100.0, 150.0)
        frames = [frame([unit("p", "pawn", 0.0, 180.0)], [foe])] * 3
        out = metrics.analyze(replay(frames), CATALOG)
        self.assertIsNone(out["first_long_fire"])
        self.assertEqual(out["short_exposed_ticks_before_long_fire"], 3)


if __name__ == "__main__":
    unittest.main()
