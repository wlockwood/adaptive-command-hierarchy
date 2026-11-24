#!/usr/bin/env python3
from __future__ import annotations

from pathlib import Path
import sys
import unittest

TOOLS_DIR = Path(__file__).resolve().parent
if str(TOOLS_DIR) not in sys.path:
    sys.path.insert(0, str(TOOLS_DIR))

import resilient_checkpoint_selection as rcs


def _row(iteration: int, score: float, raid_progress: float = 4.0) -> dict:
    return {
        "iteration": iteration,
        "development_score": score,
        "development_reward_components": {"raid_progress": raid_progress},
    }


class ResilientCheckpointSelectionTests(unittest.TestCase):
    def test_select_from_history_rejects_isolated_one_step_spike_and_keeps_initial(self):
        # Simulate Lane 2 style single-step spike at iteration 20 (+65 on 1 iter, 0 average gain around it).
        rows = [_row(i, 642.0) for i in range(1, 31)]
        rows[19] = _row(20, 707.0)  # index 19 -> iteration 20

        res = rcs.select_from_history(rows, initial_score=641.87, window=5, min_gain=31.25, archive_interval=10)
        self.assertEqual(res["selected_iteration"], 0)
        self.assertEqual(res["selected_policy"], "initial")
        self.assertEqual(res["naive_best_iteration"], 20)
        self.assertEqual(res["rejection_reason"], "isolated_spike_below_neighborhood_floor")

    def test_select_from_history_accepts_sustained_plateau_above_min_gain(self):
        rows = [_row(i, 642.0) for i in range(1, 15)]
        rows.extend(_row(i, 705.0, raid_progress=5.5) for i in range(15, 26))
        rows.extend(_row(i, 660.0) for i in range(26, 31))

        res = rcs.select_from_history(
            rows,
            initial_score=641.87,
            window=5,
            min_gain=31.25,
            archive_interval=10,
            initial_raid_progress=4.0,
        )
        self.assertEqual(res["selected_iteration"], 20)
        self.assertEqual(res["selected_policy"], "iteration-000020")
        self.assertIsNone(res["rejection_reason"])
        self.assertEqual(res["passing_count"], 1)
        self.assertGreaterEqual(res["selected_neighborhood_mean"], 641.87 + 0.5 * 31.25)

    def test_select_from_history_rejects_raid_progress_regression(self):
        rows = [_row(i, 710.0, raid_progress=2.0) for i in range(1, 26)]
        res = rcs.select_from_history(
            rows,
            initial_score=640.0,
            window=5,
            min_gain=31.25,
            archive_interval=10,
            initial_raid_progress=4.0,
        )
        self.assertEqual(res["selected_iteration"], 0)
        self.assertEqual(res["selected_policy"], "initial")
        self.assertEqual(res["rejection_reason"], "raid_progress_regression")

    def test_select_stratified_panel_r1_enforces_se_floor_and_mission_guards(self):
        initial = [
            {"case": "r0", "mission": "raid", "score": 10.0, "success": False},
            {"case": "r1", "mission": "raid", "score": 10.0, "success": False},
            {"case": "r2", "mission": "raid", "score": 1020.0, "success": True},
            {"case": "r3", "mission": "raid", "score": 10.0, "success": False},
            {"case": "d0", "mission": "defend", "score": 1020.0, "success": True},
            {"case": "d1", "mission": "defend", "score": 1020.0, "success": True},
            {"case": "d2", "mission": "defend", "score": 1020.0, "success": True},
            {"case": "d3", "mission": "defend", "score": 1020.0, "success": True},
        ]
        # Candidate A: noisy high mean driven by 2 huge wins and 1 raid regression -> high SE (fails z >= 2.87 AND raid_net_wins = 0 or negative).
        cand_noisy = [
            {"case": "r0", "mission": "raid", "score": 1020.0, "success": True},
            {"case": "r1", "mission": "raid", "score": -200.0, "success": False},
            {"case": "r2", "mission": "raid", "score": 10.0, "success": False},  # lost raid!
            {"case": "r3", "mission": "raid", "score": 1020.0, "success": True},
            {"case": "d0", "mission": "defend", "score": 1020.0, "success": True},
            {"case": "d1", "mission": "defend", "score": 1020.0, "success": True},
            {"case": "d2", "mission": "defend", "score": 1020.0, "success": True},
            {"case": "d3", "mission": "defend", "score": 1020.0, "success": True},
        ]
        # Candidate B: sacrifices 2 defend wins to buy raid gains -> fails defend_net_wins >= -1.
        cand_sacrifices_defend = [
            {"case": "r0", "mission": "raid", "score": 1020.0, "success": True},
            {"case": "r1", "mission": "raid", "score": 1020.0, "success": True},
            {"case": "r2", "mission": "raid", "score": 1020.0, "success": True},
            {"case": "r3", "mission": "raid", "score": 1020.0, "success": True},
            {"case": "d0", "mission": "defend", "score": 10.0, "success": False},
            {"case": "d1", "mission": "defend", "score": 10.0, "success": False},
            {"case": "d2", "mission": "defend", "score": 1020.0, "success": True},
            {"case": "d3", "mission": "defend", "score": 1020.0, "success": True},
        ]
        rejected = rcs.select_stratified_panel_r1(
            initial,
            {"noisy": cand_noisy, "defend_breaker": cand_sacrifices_defend},
        )
        self.assertEqual(rejected["selected"], "initial")
        self.assertFalse(rejected["promoted"])
        self.assertIn("below_se_z_floor", rejected["candidates"]["noisy"]["rejection_reasons"])
        self.assertIn("defend_net_wins_below_minus_1", rejected["candidates"]["defend_breaker"]["rejection_reasons"])

        # Candidate C: consistent +95..+100 score gain across every case (small SE -> z >= 2.87) and positive raid net wins.
        cand_consistent = [
            {"case": "r0", "mission": "raid", "score": 110.0, "success": True},
            {"case": "r1", "mission": "raid", "score": 105.0, "success": True},
            {"case": "r2", "mission": "raid", "score": 1115.0, "success": True},
            {"case": "r3", "mission": "raid", "score": 110.0, "success": True},
            {"case": "d0", "mission": "defend", "score": 1115.0, "success": True},
            {"case": "d1", "mission": "defend", "score": 1120.0, "success": True},
            {"case": "d2", "mission": "defend", "score": 1115.0, "success": True},
            {"case": "d3", "mission": "defend", "score": 1120.0, "success": True},
        ]
        accepted = rcs.select_stratified_panel_r1(
            initial,
            {"noisy": cand_noisy, "consistent": cand_consistent},
        )
        self.assertEqual(accepted["selected"], "consistent")
        self.assertTrue(accepted["promoted"])
        self.assertGreaterEqual(accepted["candidates"]["consistent"]["z_stat"], 2.87)
        self.assertEqual(accepted["candidates"]["consistent"]["raid_net_wins"], 3)
        self.assertEqual(accepted["candidates"]["consistent"]["defend_net_wins"], 0)

    def test_evaluate_campaign_finals_r1_scores_completed_lanes(self):
        import json
        import tempfile
        from overnight_fixed_training import persist
        from test_analyze_resilient_training import _build_synthetic_campaign

        with tempfile.TemporaryDirectory() as tmp:
            paths = _build_synthetic_campaign(Path(tmp), final_cases=3, include_retired_lane=False, include_reserve_lane=False)
            # Attach mission tags to raw final results: 2 raid (f->s, t->t) + 1 defend (t->f).
            # Mean delta is +1.0 with SE > 0.7 -> fails z >= 2.87, so R1 rejects promotion cleanly.
            missions = {"a000000001": "raid", "a000000002": "raid", "a000000003": "raid", "a000000004": "raid", "a000000005": "defend", "a000000006": "defend"}
            for aid, mission in missions.items():
                res_path = paths["final0"] / f"{aid}-result" / "result.json"
                res = json.loads(res_path.read_text(encoding="utf-8"))
                res["outcome"] = {"mission": mission, "losses": 0}
                persist(res_path, res)

            r1_res = rcs.evaluate_campaign_finals_r1(paths["campaign"])
            self.assertTrue(r1_res["available"])
            self.assertEqual(r1_res["promoted_lanes"], [])
            lane0 = r1_res["lanes"]["lane-00"]
            self.assertFalse(lane0["promoted"])
            self.assertEqual(lane0["selected"], "initial")
            self.assertAlmostEqual(lane0["mean_delta"], 1.0, places=6)
            self.assertEqual(lane0["raid_net_wins"], 1)
            self.assertEqual(lane0["defend_net_wins"], -1)
            self.assertIn("below_se_z_floor", lane0["rejection_reasons"])


if __name__ == "__main__":
    unittest.main()
