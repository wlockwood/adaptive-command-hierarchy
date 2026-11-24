#!/usr/bin/env python3
"""Synthetic-fixture tests for the read-only regression diagnosis helper.

Every fixture is built in a temporary folder from authored numbers; no real or
historical campaign is read.
"""
from __future__ import annotations

import contextlib
import hashlib
import io
import json
import os
from pathlib import Path
import sys
import tempfile
import unittest
from unittest import mock

TOOLS_DIR = Path(__file__).resolve().parent
if str(TOOLS_DIR) not in sys.path:
    sys.path.insert(0, str(TOOLS_DIR))

import diagnose_overnight_regressions as diagnosis

INPUTS = ["a", "b", "c"]
ACTIONS = ["direct", "screen", "pincer", "regroup"]
HIDDEN = 2
# hidden * (inputs + 1) + actions * (hidden + 1)
PARAMETERS = HIDDEN * (len(INPUTS) + 1) + len(ACTIONS) * (HIDDEN + 1)


def write(path: Path, value, *, raw: bytes | None = None) -> Path:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(raw if raw is not None else json.dumps(value).encode("utf-8"))
    return path


def sha(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def policy(offset: float) -> dict:
    return {
        "schema_version": 1,
        "feature_schema": "synthetic",
        "input_names": INPUTS,
        "action_names": ACTIONS,
        "hidden": HIDDEN,
        "parameters": [round(offset + 0.01 * index, 4) for index in range(PARAMETERS)],
    }


def catalog() -> dict:
    weapon = {"range": 600.0, "damage": 250.0, "burst": 1, "projectiles": 1, "reload": 3.0}
    return {
        "unit_catalog": {
            "hound": {"human_name": "Test Hound", "health": 1200.0, "is_builder": False,
                      "simulation": {"max_speed": 69, "weapons": [weapon]}},
            "lab": {"human_name": "Test Lab", "health": 3000.0, "is_builder": True, "simulation": {"max_speed": 0, "weapons": []}},
            "guard": {"human_name": "Test Guard", "health": 700.0, "is_builder": False,
                      "simulation": {"max_speed": 50, "weapons": [weapon]}},
            "radar": {"human_name": "Test Radar", "health": 100.0, "is_builder": False, "simulation": {"max_speed": 0, "weapons": []}},
        }
    }


def scenario(mission: str, name: str) -> dict:
    asset_side = 1 if mission == "raid" else 0
    asset = {"x": 2000, "z": 500}
    spawns = [
        {"definition": "hound", "name": "mobile-0-0", "position": {"x": 100.0, "z": 500.0}, "side": 0},
        {"definition": "guard", "name": "mobile-1-0", "position": {"x": 1800.0, "z": 500.0}, "side": 1},
        {"definition": "lab", "name": "protected-asset", "position": asset, "side": asset_side},
        {"definition": "radar", "name": "radar-0", "position": {"x": 0, "z": 0}, "side": 0},
    ]
    bot = {"mission": mission, "deadline": 3000, "expires": 3030, "initial_squad_size": 1,
           "platoon_policy": "coordinated", "product": "hound", "rally": asset}
    other = dict(bot, mission="defend" if mission == "raid" else "raid", platoon_policy="legacy")
    return {"name": name, "catalog_path": "../inputs/catalog.json", "map_size": {"x": 4000, "z": 1000},
            "max_ticks": 3000, "spawns": spawns, "bots": [bot, other], "scout_assignments": [[], []],
            "sensors": [{"sight": 0}, {"sight": 0}]}


def combat(initial_metal: float, lost_fraction: float) -> dict:
    return {"initial": {"metal": initial_metal, "energy": 0.0},
            "lost": {"metal": initial_metal * lost_fraction, "energy": 0.0},
            "surviving": {"metal": initial_metal * (1 - lost_fraction), "energy": 0.0},
            "minimum_initial_unit_value": initial_metal}


def raid_outcome(success: bool, damage: float, lost_fraction: float, reason: str) -> dict:
    return {"mission": "raid", "success": success, "actor_completed": success,
            "actor_status": "completed" if success else "failed", "actor_reason": reason,
            "combat_value": combat(300.0, lost_fraction), "losses": int(lost_fraction),
            "raid_target_damage_fraction": damage,
            "economy": {"idle_builder_seconds": 0.0}}


def defend_outcome(success: bool, health: float, idle_seconds: float) -> dict:
    return {"mission": "defend", "success": success, "actor_completed": success,
            "actor_status": "completed" if success else "failed",
            "actor_reason": "objective_met" if success else "target_lost",
            "combat_value": combat(200.0, 0.0 if success else 1.0), "losses": 0 if success else 1,
            "protected_target_health_fraction": health,
            "economy": {"idle_builder_seconds": idle_seconds}}


def build_campaign(root: Path, *, recorded_prefix: str = "Z:\\gone") -> Path:
    """One lane, three final cases: raid regression, shared raid win, defend regression."""
    campaign = root / "campaign"
    lane = campaign / "lanes" / "lane-00"
    panel = lane / "frozen" / "panels" / "final"
    write(panel / "inputs" / "catalog.json", catalog())
    initial = write(lane / "frozen" / "initial-actor.json", policy(0.0))
    selected = write(lane / "final" / "winner.json", policy(0.5))
    cases = [
        (0, "raid", 0, raid_outcome(True, 1.0, 0.0, "objective_met"), 1000 + 12 + 20 + 3.0 * (1 - 900 / 3000) - 0.06, 900,
         raid_outcome(False, 0.5, 1.0, "lost_force"), 0.0 + 10 - 0.06, 3000),
        (1, "raid", 1, raid_outcome(True, 1.0, 0.0, "objective_met"), 1000 + 12 + 20 + 3.0 * (1 - 600 / 3000) - 0.06, 600,
         raid_outcome(True, 1.0, 0.0, "objective_met"), 1000 + 12 + 20 + 3.0 * (1 - 1000 / 3000) - 0.06, 1000),
        (2, "defend", 2, defend_outcome(True, 1.0, 100.0), 1000 + 12 + 8 - 0.04, 3000,
         defend_outcome(False, 0.0, 49.8), 0.0 - 0.03, 1500),
    ]
    attempt = 100
    for index, mission, seed, win, win_score, win_ticks, lose, lose_score, lose_ticks in cases:
        path = write(panel / "train" / ("%04d.json" % index), scenario(mission, "case-%d" % index))
        for kind, policy_path, outcome, score, ticks in (
            ("initial", initial, win, win_score, win_ticks),
            ("selected", selected, lose, lose_score, lose_ticks),
        ):
            attempt += 1
            name = "a%09d" % attempt
            recorded_policy = recorded_prefix + "\\lanes\\lane-00\\" + (
                "frozen\\initial-actor.json" if kind == "initial" else "final\\winner.json")
            recorded_scenario = recorded_prefix + "\\lanes\\lane-00\\frozen\\panels\\final\\train\\%04d.json" % index
            write(lane / "final" / (name + "-request.json"),
                  {"operation": "evaluate", "policy": recorded_policy, "scenario": recorded_scenario,
                   "seed": seed, "side": 0, "schema_version": 1})
            write(lane / "final" / (name + "-result") / "result.json",
                  {"native_ticks": ticks, "outcome": outcome, "policy_sha256": sha(policy_path),
                   "score": score, "seed": seed, "side": 0, "success": outcome["success"],
                   "bundle_inputs": [{"role": "pipeline_scenario", "sha256": sha(path)}]})
    rows = []
    for iteration, (score, rate) in enumerate([(600.0, 0.5), (700.0, 0.75), (650.0, 0.5)], start=1):
        rows.append({"iteration": iteration, "development_score": score, "development_success_rate": rate,
                     "development_episodes": 4, "best_iteration": 2})
    write(lane / "learning-000" / "training.jsonl", None,
          raw=("\n".join(json.dumps(row) for row in rows) + "\n").encode("utf-8"))
    # Same parameters, different bytes: archive and winner may differ in formatting.
    write(lane / "learning-000" / "actor-archive" / "iteration-000002.json", None,
          raw=json.dumps(policy(0.5), indent=2).encode("utf-8"))
    return campaign


def tree_digest(root: Path) -> dict[str, str]:
    return {str(path.relative_to(root)): sha(path) for path in sorted(root.rglob("*")) if path.is_file()}


class DiagnosisTests(unittest.TestCase):
    def setUp(self) -> None:
        self._temp = tempfile.TemporaryDirectory()
        self.addCleanup(self._temp.cleanup)
        self.root = Path(self._temp.name)
        self.campaign = build_campaign(self.root)

    def test_pairs_join_and_regressions_are_found_through_rebased_paths(self) -> None:
        report = diagnosis.diagnose(self.campaign)
        lane = report["lanes"][0]
        self.assertEqual(lane["integrity_problems"], [])
        self.assertEqual(lane["pairs"], 3)
        self.assertEqual([case["index"] for case in lane["regressions"]], [0, 2])
        self.assertEqual(lane["failure_to_success"], 0)
        self.assertEqual(report["native_calls_launched"], 0)
        self.assertEqual([item["tick_delta"] for item in lane["raid_wins_kept"]], [400])

    def test_scenario_facts_expose_mission_criteria_and_rally_semantics(self) -> None:
        raid, defend = diagnosis.diagnose(self.campaign)["lanes"][0]["regressions"]
        self.assertEqual(raid["mission"], "raid")
        self.assertTrue(raid["facts"]["rally_equals_asset_position"])
        self.assertFalse(raid["facts"]["asset_owner_is_controlled_side"])
        self.assertTrue(defend["facts"]["asset_owner_is_controlled_side"])
        self.assertEqual(raid["facts"]["mobile_units"], {"0": 1, "1": 1})
        self.assertEqual(raid["facts"]["definitions"]["hound"]["weapons"][0]["nominal_dps"], 250.0 / 3.0)
        self.assertEqual(raid["facts"]["controlled_bot"]["deadline"], 3000)
        self.assertNotIn("_catalog", raid["facts"])

    def test_score_reconstruction_recovers_action_penalty_and_components(self) -> None:
        raid, defend = diagnosis.diagnose(self.campaign)["lanes"][0]["regressions"]
        for side in ("initial", "selected"):
            self.assertTrue(raid[side]["reconstruction"]["residual_in_bounds"])
            self.assertAlmostEqual(raid[side]["reconstruction"]["implied_actions"], 60.0, places=3)
        failed = raid["selected"]["reconstruction"]
        self.assertFalse(failed["qualified"])
        self.assertAlmostEqual(failed["raid_progress"], 10.0)
        self.assertAlmostEqual(failed["lost_value_fraction"], 1.0)
        self.assertAlmostEqual(defend["initial"]["reconstruction"]["protected_asset"], 8.0)
        self.assertAlmostEqual(defend["initial"]["reconstruction"]["implied_actions"], 40.0, places=3)
        self.assertAlmostEqual(defend["selected"]["reconstruction"]["implied_actions"], 30.0, places=3)

    def test_unresolvable_penalty_is_reported_not_invented(self) -> None:
        outcome = raid_outcome(False, 0.1, 0.0, "evidence_unavailable")
        outcome["combat_value"] = {"initial": {"metal": 100000.0, "energy": 0.0}, "lost": {"metal": 0.0, "energy": 0.0},
                                   "surviving": {"metal": 100000.0, "energy": 0.0}, "minimum_initial_unit_value": 10.0}
        bot = {"mission": "raid", "deadline": 3000, "expires": 3030}
        result = {"outcome": outcome, "native_ticks": 3000, "score": 14.0}
        rebuilt = diagnosis.reconstruct_score(result, bot)
        self.assertFalse(rebuilt["action_penalty_resolvable"])
        self.assertIsNone(rebuilt["implied_actions"])
        self.assertFalse(rebuilt["action_cap_reached"])

    def test_asset_alive_ticks_is_inferred_only_for_a_sole_builder_asset(self) -> None:
        raid, defend = diagnosis.diagnose(self.campaign)["lanes"][0]["regressions"]
        self.assertAlmostEqual(defend["derived"]["selected_asset_alive_ticks"]["ticks"], 1494.0)
        self.assertAlmostEqual(defend["derived"]["initial_asset_alive_ticks"]["ticks"], 3000.0)
        self.assertIsNone(raid["derived"]["selected_asset_alive_ticks"])
        volleys = raid["derived"]["selected_single_unit_volleys"]
        self.assertEqual(volleys["volleys_needed_nominal"], 12)
        self.assertAlmostEqual(volleys["volleys_implied_by_damage"], 0.5 * 3000.0 / 250.0)

    def test_hash_or_identity_drift_is_an_integrity_problem(self) -> None:
        results = sorted((self.campaign / "lanes" / "lane-00" / "final").glob("a*-result/result.json"))
        data = json.loads(results[0].read_text())
        data["policy_sha256"] = "0" * 64
        data["bundle_inputs"][0]["sha256"] = "1" * 64
        results[0].write_text(json.dumps(data))
        lane = diagnosis.diagnose(self.campaign)["lanes"][0]
        text = "\n".join(lane["integrity_problems"])
        self.assertIn("policy hash differs", text)
        self.assertIn("scenario hash differs", text)
        with contextlib.redirect_stdout(io.StringIO()):
            self.assertEqual(diagnosis.main([str(self.campaign)]), 1)

    def test_same_basename_different_scenario_bytes_cannot_form_a_pair(self) -> None:
        final = self.campaign / 'lanes/lane-00/final'
        request_path = sorted(final.glob('a*-request.json'))[1]
        request = json.loads(request_path.read_text())
        original = diagnosis.rebase(self.campaign, request['scenario'])
        changed = json.loads(original.read_text())
        changed['seed'] = 99999
        other = write(self.root / 'other' / original.name, changed)
        request['scenario'] = str(other)
        request_path.write_text(json.dumps(request))
        attempt = request_path.name.split('-')[0]
        result_path = final / (attempt + '-result') / 'result.json'
        result = json.loads(result_path.read_text())
        result['bundle_inputs'][0]['sha256'] = sha(other)
        result_path.write_text(json.dumps(result))
        pairs, problems = diagnosis.load_pairs(self.campaign, 0)
        self.assertEqual(len(pairs), 2)
        self.assertTrue(any('pair does not share scenario content' in p for p in problems))

    def test_incomplete_pair_and_unknown_policy_are_reported(self) -> None:
        final = self.campaign / "lanes" / "lane-00" / "final"
        victim = sorted(final.glob("a*-request.json"))[-1]
        data = json.loads(victim.read_text())
        data["policy"] = "Z:\\gone\\lanes\\lane-00\\final\\other.json"
        victim.write_text(json.dumps(data))
        problems = diagnosis.diagnose(self.campaign)["lanes"][0]["integrity_problems"]
        self.assertTrue(any("unrecognized policy file other.json" in item for item in problems))
        self.assertTrue(any("incomplete pair" in item for item in problems))

    def test_policy_delta_probe_and_selection_curve(self) -> None:
        lane = diagnosis.diagnose(self.campaign)["lanes"][0]
        delta = lane["policy_delta"]
        self.assertEqual(delta["parameters"], PARAMETERS)
        self.assertAlmostEqual(delta["max_abs_delta"], 0.5, places=6)
        self.assertEqual({item["action"] for item in delta["outputs"]}, set(ACTIONS))
        curve = lane["selection_curve"]
        self.assertEqual((curve["selected_iteration"], curve["selected_successes"]), (2, 3))
        self.assertEqual(curve["scores_above_selected"], 0)
        self.assertEqual(curve["success_count_histogram"], {2: 2, 3: 1})
        self.assertEqual(lane["archive"], {"checked": True, "iteration": 2, "parameters_equal": True, "file_bytes_equal": False})
        initial = policy(0.0)
        selected = policy(0.5)
        result = diagnosis.probe(initial, selected, "authored", {"a": 1.0, "c": 0.5})
        self.assertEqual(result["evidence_class"], "synthetic_probe_not_recorded_input")
        self.assertEqual(len(result["initial_logits"]), 4)
        self.assertGreaterEqual(result["initial_margin"], 0.0)
        with self.assertRaises(diagnosis.DiagnosisError):
            diagnosis.probe(initial, selected, "bad", {"missing": 1.0})
        with self.assertRaises(diagnosis.DiagnosisError):
            diagnosis.policy_delta(initial, dict(selected, input_names=["x", "y", "z"]))

    def test_logits_match_a_hand_computed_network(self) -> None:
        tiny = {"input_names": ["x"], "action_names": ["p", "q"], "hidden": 1, "parameters": [0.0, 1.0, 0.5, 2.0, 0.0, -1.0]}
        # hidden = tanh(0 + 1 * 0.5); p = 0.5 + 2 * hidden; q = 0 - hidden.
        import math
        hidden = math.tanh(0.5)
        values = diagnosis.logits(tiny, {"x": 0.5})
        self.assertAlmostEqual(values[0], 0.5 + 2.0 * hidden)
        self.assertAlmostEqual(values[1], -hidden)

    def test_diagnosis_is_read_only_and_cli_prints_to_stdout_only(self) -> None:
        before = tree_digest(self.root)
        stdout = io.StringIO()
        with contextlib.redirect_stdout(stdout):
            self.assertEqual(diagnosis.main([str(self.campaign), "--lane", "0"]), 0)
        summary = stdout.getvalue()
        self.assertIn("index 0 raid", summary)
        self.assertIn("index 2 defend", summary)
        stdout = io.StringIO()
        with contextlib.redirect_stdout(stdout):
            self.assertEqual(diagnosis.main([str(self.campaign), "--json"]), 0)
        self.assertEqual(json.loads(stdout.getvalue())["schema"], diagnosis.SCHEMA)
        self.assertEqual(tree_digest(self.root), before)

    def test_cli_refuses_a_campaign_without_final_results(self) -> None:
        empty = self.root / "empty"
        empty.mkdir()
        with contextlib.redirect_stderr(io.StringIO()):
            self.assertEqual(diagnosis.main([str(empty)]), 2)

    def test_campaign_names_resolve_through_configured_storage(self) -> None:
        repo = self.root / "code"
        data = self.root / "data"
        write(repo / ".ach-storage.json", {"schema": 1, "code_root": str(repo), "data_root": str(data)})
        clean = {key: value for key, value in os.environ.items() if key not in ("ACH_DATA_ROOT", "ACH_CODE_ROOT")}
        with mock.patch.dict(os.environ, clean, clear=True):
            self.assertEqual(diagnosis.campaign_path("named-run", repo), data.resolve() / "runs" / "named-run")
            absolute = self.root / "elsewhere"
            self.assertEqual(diagnosis.campaign_path(str(absolute), repo), absolute)


if __name__ == "__main__":
    unittest.main()
