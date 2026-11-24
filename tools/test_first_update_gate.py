#!/usr/bin/env python3
from __future__ import annotations

import math
from pathlib import Path
import sys
import unittest

TOOLS_DIR = Path(__file__).resolve().parent
if str(TOOLS_DIR) not in sys.path:
    sys.path.insert(0, str(TOOLS_DIR))

import first_update_gate as fug
import overnight_fixed_training as oft


def _make_actor(
    *,
    input_names: list[str] | None = None,
    hidden: int = 2,
    hidden_bias: float = 0.0,
    output_biases: list[float] | None = None,
    hidden_mission_raid_weights: list[float] | None = None,
) -> dict:
    names = list(input_names) if input_names is not None else list(fug.ACH_PLATOON_FEATURES_V3_NAMES)
    actions = ["direct", "screen", "pincer", "regroup"]
    biases = list(output_biases) if output_biases is not None else [0.0, 0.0, 0.0, 0.0]

    params: list[float] = []
    raid_idx = names.index("mission_raid") if "mission_raid" in names else None
    raid_w = hidden_mission_raid_weights if hidden_mission_raid_weights is not None else [0.0] * hidden
    for h in range(hidden):
        params.append(hidden_bias)
        row = [0.0] * len(names)
        if raid_idx is not None:
            row[raid_idx] = raid_w[h]
        params.extend(row)

    for a_idx in range(len(actions)):
        params.append(biases[a_idx])
        params.extend([0.0] * hidden)

    return {
        "schema_version": 1,
        "feature_schema": "ach-platoon-features-v3",
        "input_names": names,
        "action_names": actions,
        "hidden": hidden,
        "parameters": params,
    }


class FirstUpdateGateTests(unittest.TestCase):
    def test_forward_logits_and_near_tied_margin_detection(self):
        # 2 inputs, 1 hidden unit, 4 actions: verify exact tanh MLP evaluation and near-tie margin.
        names = ["mission_raid", "mission_defend"]
        actor_init = _make_actor(
            input_names=names,
            hidden=1,
            hidden_bias=0.0,
            output_biases=[0.05, 0.04, -0.10, -0.20],
            hidden_mission_raid_weights=[1.0],
        )
        # Put weight 0.2 from hidden_0 -> screen logit (action index 1).
        # Parameter layout: [h0_bias, h0_w0, h0_w1] (len 3), then 4 * [out_bias, out_h0].
        actor_init["parameters"][3 + 2 * 1 + 1] = 0.0  # direct=+0.05, screen=+0.04 on any input

        # Tiny update shifts screen bias from +0.04 to +0.07 -> flips greedy choice!
        actor_upd = _make_actor(
            input_names=names,
            hidden=1,
            hidden_bias=0.0,
            output_biases=[0.05, 0.07, -0.10, -0.20],
            hidden_mission_raid_weights=[1.0],
        )
        # Verify exact hidden tanh math when output weight is nonzero.
        actor_with_w = dict(actor_init, parameters=list(actor_init["parameters"]))
        actor_with_w["parameters"][3 + 0 * 2 + 1] = 0.5  # direct weight on h0
        logits = fug.forward_logits(actor_with_w, [1.0, 0.0])
        expected_direct = 0.05 + 0.5 * math.tanh(1.0)
        self.assertAlmostEqual(logits[0], expected_direct, places=6)

        probe_res = fug.evaluate_actor_probes(actor_init, actor_upd, near_tie_threshold=0.15)
        self.assertEqual(probe_res["summary"]["probe_count"], 5)
        self.assertEqual(probe_res["summary"]["near_tied_probe_count"], 5)
        self.assertAlmostEqual(probe_res["summary"]["min_initial_margin"], 0.01, places=6)
        self.assertEqual(probe_res["summary"]["greedy_flip_count"], 5)
        self.assertEqual(probe_res["probes"]["raid_multi_squad"]["initial_greedy_action"], "direct")
        self.assertEqual(probe_res["probes"]["raid_multi_squad"]["updated_greedy_action"], "screen")

    def test_assault_only_mask_eliminates_raid_non_assault_probability_and_single_squad_pincer(self):
        actor_init = _make_actor(output_biases=[0.05, 0.04, 0.02, 0.03])
        actor_upd = _make_actor(output_biases=[0.06, 0.04, 0.02, 0.03])

        probe_res = fug.evaluate_actor_probes(actor_init, actor_upd)
        summary = probe_res["summary"]
        self.assertGreater(summary["mean_raid_non_assault_prob_all"], 0.4)
        self.assertGreater(summary["mean_raid_non_assault_prob_no_screen"], 0.2)
        self.assertLess(summary["mean_raid_non_assault_prob_no_screen"], summary["mean_raid_non_assault_prob_all"])
        self.assertAlmostEqual(summary["mean_raid_non_assault_prob_assault_only"], 0.0, places=9)

        single = probe_res["probes"]["raid_single_squad"]
        self.assertEqual(single["assault_only_initial_greedy"], "direct")
        self.assertAlmostEqual(single["assault_only_initial_margin"], 0.0, places=9)
        probs_single = fug.masked_probabilities(single["initial_logits"], [True, False, False, False])
        self.assertEqual(probs_single, [1.0, 0.0, 0.0, 0.0])

    def test_first_update_gate_rejects_sharp_dev_regression_that_mechanical_headroom_passed(self):
        actor_init = _make_actor(output_biases=[0.05, 0.04, 0.01, 0.02])
        actor_upd = _make_actor(output_biases=[0.02, 0.08, 0.01, 0.03])
        initial_state = {
            "checkpoint": {
                "actor": actor_init,
                "actor_optimizer": {"step": 0},
                "best_development_score": 800.816,
                "best_train_rollout_score_before_update": 665.284,
                "development_reward_components": {"raid_progress": 5.2},
            }
        }
        checkpoint_1 = {
            "actor": actor_upd,
            "actor_optimizer": {"step": 1},
            "completed_iterations": 1,
        }
        row_1 = {
            "iteration": 1,
            "actor_advantage": {"eligible": 14432, "raw_nonzero": 11172, "raw_positive": 4260, "raw_negative": 6912},
            "development_score": 609.506,
            "development_success_rate": 0.59375,
            "train_rollout_score_before_update": 641.232,
            "development_reward_components": {"raid_progress": 1.875},
        }

        # Un-guarded mechanical headroom still passes (only checked nonzero credit + params changed).
        self.assertTrue(oft.headroom(initial_state["checkpoint"], checkpoint_1, row_1)["passed"])

        # Behavioral first-update gate catches the dev regression and raid_progress drop.
        gate = fug.evaluate_first_update(initial_state, checkpoint_1, row_1, max_dev_score_drop=31.25)
        self.assertFalse(gate["behavioral_gate_passed"])
        self.assertTrue(gate["checks"]["mechanical_headroom"])
        self.assertFalse(gate["checks"]["development_non_regression"])
        self.assertFalse(gate["checks"]["raid_progress_non_regression"])
        self.assertAlmostEqual(gate["dev_score_delta"], -191.31, places=2)
        self.assertAlmostEqual(gate["raid_progress_delta"], -3.325, places=3)

    def test_first_update_gate_passes_when_update_preserves_or_improves_dev_score(self):
        actor_init = _make_actor(output_biases=[0.5, -0.1, 0.1, -0.2])
        actor_upd = _make_actor(output_biases=[0.6, -0.2, 0.2, -0.3])
        initial_state = {
            "checkpoint": {
                "actor": actor_init,
                "actor_optimizer": {"step": 0},
                "best_development_score": 800.0,
                "best_development_success_rate": 0.78125,
                "best_train_rollout_score_before_update": 790.0,
                "development_reward_components": {"raid_progress": 5.0},
            }
        }
        checkpoint_1 = {
            "actor": actor_upd,
            "actor_optimizer": {"step": 1},
            "completed_iterations": 1,
        }
        row_1 = {
            "iteration": 1,
            "actor_advantage": {"eligible": 1000, "raw_nonzero": 800, "raw_positive": 500, "raw_negative": 300},
            "development_score": 825.0,
            "development_success_rate": 0.8125,
            "train_rollout_score_before_update": 805.0,
            "development_reward_components": {"raid_progress": 5.4},
        }

        gate = fug.evaluate_first_update(initial_state, checkpoint_1, row_1, max_dev_score_drop=31.25)
        self.assertTrue(gate["behavioral_gate_passed"])
        self.assertTrue(all(gate["checks"].values()))
        self.assertAlmostEqual(gate["dev_score_delta"], 25.0, places=6)
        self.assertAlmostEqual(gate["dev_success_delta"], 0.03125, places=6)
        self.assertAlmostEqual(gate["sampled_vs_greedy_train_delta"], 15.0, places=6)
        self.assertAlmostEqual(gate["raid_progress_delta"], 0.4, places=6)
        self.assertAlmostEqual(gate["positive_credit_share"], 0.625, places=6)


if __name__ == "__main__":
    unittest.main()
