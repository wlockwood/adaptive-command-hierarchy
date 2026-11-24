import copy
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

TOOLS = Path(__file__).resolve().parent
if str(TOOLS) not in sys.path:
    sys.path.insert(0, str(TOOLS))

import next_training_opening as opening
import next_training_pilot as pilot
import platoon_panel_recipe as panel_recipe


def _synthetic_platoon_fixtures():
    units, factions = {}, {}
    for faction, prefix in (("armada", "arm"), ("cortex", "cor"), ("legion", "leg")):
        combat = []
        for role, metal, energy in (("light", 50, 300), ("medium", 200, 600), ("heavy", 800, 1200),
                                    ("scout", 30, 60), ("radar", 60, 600), ("asset", 500, 900)):
            name = prefix + role
            mobile = role not in ("radar", "asset")
            units[name] = {
                "metal_cost": metal, "energy_cost": energy, "is_mobile": mobile,
                "health": metal * 3, "movement_class": "BOT" if mobile else None,
                "radar_radius": 3500 if role == "radar" else 0,
                "simulation": {
                    "radius": 18 if mobile else 40, "max_speed": 60 if mobile else 0,
                    "weapons": [{"range": 300, "damage": 20, "reload": 1}] if mobile else [],
                },
            }
            if role in ("light", "medium", "heavy"):
                combat.append(name)
        factions[faction] = {
            "combat": combat, "scouts": [prefix + "scout"], "radar": prefix + "radar",
            "asset": prefix + "asset", "product": prefix + "light",
        }
    return units, factions


def _synthetic_opening_episode(behavior, *, timing_opportunities):
    decisions = 20
    rows = []
    census_rows = []
    for i in range(decisions):
        tick = 1620 + i * 90
        if i < timing_opportunities:
            if i == 0:
                mask = [True, True, False, False]
                stages = {"armmex/host_egress_allowed": 1}
            else:
                mask = [True, True, True, False]
                stages = {"armmex/host_egress_allowed": 1, "armsolar/host_egress_allowed": 1}
        else:
            mask = [True, False, False, False]
            stages = {}
        rows.append({"tick": tick, "side": 0, "behavior": behavior, "mask": mask, "action": 0})
        census_rows.append({"tick": tick, "host_status": "offer_pass_evaluated", "stages": stages})
    raw = {
        "name": "opening-test", "seed": 17, "ticks": 9000, "schema_version": 1, "rejected_actions": 0,
        "referee": {"casualties": [], "native_combat_enabled": True, "unattributed_casualties": False},
        "sides": [
            {
                "side": 0, "rejected": 0, "unresolved": 0, "jobs": [], "units": [],
                "macro_strategy": {"bootstrap_ready": True},
                "temporal": {key: 0.0 for key in opening.METRICS[:4]},
                "investment_decisions": rows,
                "investment_offer_census": {"truncated": False, "dropped_rows": 0, "rows": census_rows},
            },
            {"side": 1, "rejected": 0, "unresolved": 0, "jobs": []},
        ],
    }
    cfg = {
        "name": "opening-test", "seed": 17, "max_ticks": 9000,
        "investment_policy_per_side": [{"behavior": behavior}, None],
    }
    manifest = {"effective_plan": {"sides": [{"bootstrap_jobs": [], "required_initial_jobs": 0}] * 2}}
    return raw, cfg, manifest


class NextTrainingPilotTests(unittest.TestCase):
    def test_platoon_preparation_refuses_unqualified_pipeline_before_writes(self):
        with tempfile.TemporaryDirectory() as temp:
            directory = Path(temp)
            with self.assertRaisesRegex(ValueError, 'pipeline initialization'):
                pilot.prepare_platoon(directory, 1)
            self.assertEqual(list(directory.iterdir()), [])

    def test_platoon_baseline_screen_has_no_optimizer_budget(self):
        result = subprocess.run(
            [sys.executable, str(Path(pilot.__file__)), "--lane", "platoon", "--platoon-baseline-screen"],
            text=True, capture_output=True, check=True,
        )
        self.assertEqual(json.loads(result.stdout)["lanes"]["platoon"],
                         {"max_native_calls": 64, "max_updates": 0})
        ratios = pilot.platoon_case_ratios("raid", "ridge", baseline_screen=True)
        self.assertEqual(ratios, (0.6, 0.85, 1.2, 1.75) * 2)

    def test_default_command_only_prints_plan_and_does_not_create_output(self):
        with tempfile.TemporaryDirectory() as scratch:
            out = Path(scratch) / 'new'
            result = subprocess.run([sys.executable, str(Path(pilot.__file__)), '--out', str(out)],
                                    text=True, capture_output=True, check=True)
            plan = json.loads(result.stdout)
            self.assertEqual({k: v['max_native_calls'] for k, v in plan['lanes'].items()},
                             {'opening': 12, 'route': 8, 'platoon': 64})
            self.assertFalse(out.exists())

    def test_route_arms_differ_only_in_selector_and_model(self):
        base = {'bots': [{'terrain_route_pin': 'shortest'}, {'mission': 'hold'}], 'seed': 17}
        model = {'input_names': ['feature'], 'weights': [1.25], 'bias': -0.5}
        baseline, learned = pilot.route_arms(base, pilot.route_dense_model(model))
        self.assertEqual(learned['bots'][0]['terrain_route_model']['parameters'], [0, 0, -0.5, 1.25])
        self.assertNotIn('terrain_route_pin', baseline['bots'][0])
        other = copy.deepcopy(learned)
        other['bots'][0].pop('terrain_route_model')
        other['bots'][0]['terrain_navigation'] = 'safer'
        self.assertEqual(baseline, other)
        self.assertEqual(base['bots'][0]['terrain_route_pin'], 'shortest')

    def test_all_lane_run_without_opening_review_cannot_start_a_partial_run(self):
        with tempfile.TemporaryDirectory() as scratch:
            out = Path(scratch) / 'new'
            result = subprocess.run([sys.executable, str(Path(pilot.__file__)), '--run', '--out', str(out)],
                                    text=True, capture_output=True)
            self.assertNotEqual(result.returncode, 0)
            self.assertIn('--opening-review', result.stderr)
            self.assertFalse(out.exists())

    def test_raid_progress_preserves_the_existing_development_reward_units(self):
        results = [
            {'requested_mission': 'raid', 'outcome': {'mission': 'raid', 'raid_target_damage_fraction': .75}},
            {'requested_mission': 'raid', 'outcome': {'mission': 'withdraw', 'raid_target_damage_fraction': .75}},
            {'requested_mission': 'defend', 'outcome': {'mission': 'defend'}},
        ]
        self.assertEqual(pilot.mean_raid_progress(results), 5.0)

    def test_route_selection_joins_string_proposal_id_to_native_integer(self):
        with tempfile.TemporaryDirectory() as scratch:
            out = Path(scratch)
            pilot.write(out / 'capture.json', {'complete': True, 'terminal_tick': 2,
                        'consumed_catalog_sha256': 'catalog', 'consumed_map_sha256': 'map'})
            pilot.write(out / 'input.json', {'scenario_sha256': 'scenario'})
            pilot.write(out / 'reward.json', {'raw_score': 1.0})
            pilot.write(out / 'terminal-state.json', {'summary': {'seed': 5, 'ticks': 2, 'rejected': 0,
                        'outcomes': [{'side': 0, 'success': True, 'losses': 0}]},
                        'objective_success_ticks': [2]})
            trace = [
                {'kind': 'decision', 'native_sequences': [[17, 2]], 'producer': {'selections': [
                    {'mask': [True, True], 'candidates_distinct': True, 'proposal_id': '17'}]}},
                {'kind': 'native_results', 'results': [{'proposal': 17, 'accepted': True}]},
            ]
            (out / 'route-trace.jsonl').write_text(''.join(json.dumps(row) + '\n' for row in trace))
            row = {'seed': 5, 'max_ticks': 2, 'map': {'sha256': 'map'}, 'safer': {'sha256': 'scenario'}}
            selection = pilot.read_route(out, row, {'sha256': 'catalog'}, 'safer')['first_choice']
            self.assertEqual(selection['native_sequence'], 2)
            self.assertTrue(selection['native_accepted'])

    def test_single_legal_action_is_forced_defer_even_with_lots_of_rows(self):
        forced = {'mask': [True, False, False, False]}
        multi = {'mask': [True, True, False, True]}
        coverage = pilot.opening_coverage([forced] * 20 + [multi] * 3)
        self.assertEqual(coverage, {'decisions': 23, 'timing_opportunities': 3,
                                    'multiclass_opportunities': 3, 'forced_defer': 20, 'passed': False})

    def test_platoon_panel_requires_activity_and_outcome_variation(self):
        case = {'mission': 'defend', 'terrain': 'ridge', 'initial_success': True,
                'target_damage': 0.0, 'losses': 0}
        self.assertFalse(pilot.audit_panels({'train': [case] * 2, 'development': [case] * 2})['passed'])

    def test_audit_opening_paid_choice_coverage_scopes_by_behavior(self):
        raw, cfg, manifest = _synthetic_opening_episode("teacher", timing_opportunities=5)
        teacher_report = opening.audit_opening(raw, cfg, manifest, pilot.opening_coverage)
        self.assertFalse(teacher_report["coverage"]["passed"])
        self.assertFalse(teacher_report["outcome_gates"]["paid_choice_coverage"])

        raw, cfg, manifest = _synthetic_opening_episode("sampled", timing_opportunities=5)
        sampled_report = opening.audit_opening(raw, cfg, manifest, pilot.opening_coverage)
        self.assertFalse(sampled_report["coverage"]["passed"])
        self.assertTrue(sampled_report["outcome_gates"]["paid_choice_coverage"])

        raw, cfg, manifest = _synthetic_opening_episode("sampled", timing_opportunities=0)
        sampled_forced = opening.audit_opening(raw, cfg, manifest, pilot.opening_coverage)
        self.assertFalse(sampled_forced["outcome_gates"]["paid_choice_coverage"])

        raw, cfg, manifest = _synthetic_opening_episode("greedy", timing_opportunities=0)
        greedy_report = opening.audit_opening(raw, cfg, manifest, pilot.opening_coverage)
        self.assertTrue(greedy_report["outcome_gates"]["paid_choice_coverage"])

    def test_platoon_ratio_schedule_and_sub_parity_case_builder(self):
        self.assertEqual(set(pilot.PLATOON_RATIOS), set(pilot.PLATOON_STRATA))
        for stratum, rungs in pilot.PLATOON_RATIOS.items():
            self.assertEqual(len(rungs), pilot.PLATOON_CASES_PER_STRATUM, stratum)
            if stratum[1] == "flat":
                self.assertLess(min(rungs), 1.0)
                self.assertGreater(max(rungs), 1.0)
        self.assertEqual(pilot.PLATOON_MAX_NATIVE_CALLS, 64)

        units, factions = _synthetic_platoon_fixtures()
        for ratio, index in ((0.65, 2), (1.5, 1)):
            case = pilot.build_platoon_case(
                units, factions, seed=91, partition="train", index=index, ratio=ratio,
                gap=(640, 1024), min_units=2, max_units=32, energy_per_metal=60,
                tolerance=0.15, differential_terrain=True,
            )
            self.assertTrue(pilot.contested.validate_case(
                case["scenario"], case["terrain"], units, gap_range=tuple(case["gap_range"])))
            match = case["match"]
            self.assertEqual(match["target_enemy_own_ratio"], ratio)
            actual = match["enemy_value"] / match["own_value"]
            low = ratio / (1.0 + 0.15) if ratio < 1.0 else ratio * (1.0 - 0.15)
            high = ratio / (1.0 - 0.15) if ratio < 1.0 else ratio * (1.0 + 0.15)
            self.assertGreaterEqual(actual, low - 1e-8)
            self.assertLessEqual(actual, high + 1e-8)
            own_prefix = case["factions"][0][:3]
            enemy_prefix = case["factions"][1][:3]
            self.assertTrue(all(name.startswith(own_prefix) for name in match["own"]))
            self.assertTrue(all(name.startswith(enemy_prefix) for name in match["enemy"]))

        for bad in (0.2, -1.0, float("nan"), True):
            with self.assertRaises(ValueError):
                pilot.build_platoon_case(
                    units, factions, seed=91, partition="train", index=0, ratio=bad,
                    gap=(640, 1024), min_units=2, max_units=32, energy_per_metal=60,
                    tolerance=0.15, differential_terrain=True,
                )

    def test_opening_summarize_rounds_aggregates_signs_and_probes(self):
        with tempfile.TemporaryDirectory() as scratch:
            root = Path(scratch)
            pilot.write(root / "round-00-credit.json", {
                "actor_samples": 11,
                "first_batch_gradient_norm": 0.42,
                "episodes": [
                    {"paired_delta": -0.3},
                    {"paired_delta": 0.5},
                    {"paired_delta": 0.0},
                ],
            })
            pilot.write(root / "round-00-probe.json", {
                "actor_parameter_delta_l2": 0.015,
                "max_state_kl": 0.002,
                "mechanism_established": True,
            })
            summary = opening.summarize_rounds(root, 2)
            self.assertEqual(len(summary), 1)
            row = summary[0]
            self.assertEqual(row["round"], 0)
            self.assertEqual(row["actor_samples"], 11)
            self.assertEqual((row["positive_episodes"], row["negative_episodes"], row["neutral_episodes"]), (1, 1, 1))
            self.assertAlmostEqual(row["mean_paired_delta"], (0.5 - 0.3) / 3.0)
            self.assertEqual((row["min_paired_delta"], row["max_paired_delta"]), (-0.3, 0.5))
            self.assertEqual(row["first_batch_gradient_norm"], 0.42)
            self.assertEqual(row["actor_parameter_delta_l2"], 0.015)
            self.assertEqual(row["max_state_kl"], 0.002)
            self.assertTrue(row["mechanism_established"])

    def test_prepare_route_varies_deadlines_starts_and_guard_positions(self):
        with tempfile.TemporaryDirectory() as scratch:
            base = Path(scratch)
            routes = base / "routes"
            src = routes / "successor-v2"
            dev = routes / "source-assisted-development-v2"
            out = base / "out"
            src.mkdir(parents=True)
            dev.mkdir(parents=True)
            out.mkdir()
            pilot.write(src / "catalog.json", {})
            pilot.write(src / "map.json", {
                "map_name": "base",
                "passability": [{"movement_class": "htank4", "cols": 68, "rows": 32, "passable": [False] * (68 * 32)}],
            })
            pilot.write(src / "pinned_shortest.json", {
                "max_ticks": 12000,
                "bots": [
                    {"terrain_route_pin": "shortest", "deadline": 12000, "expires": 12030},
                    {"rally": {"x": 2336, "z": 1888}, "deadline": 12000, "expires": 12030},
                ],
                "spawns": [
                    {"name": "mobile-0-0", "definition": "armmanni", "position": {"x": 512, "z": 256}},
                    {"name": "radar-2", "definition": "corrad", "position": {"x": 2336, "z": 1392}},
                    {"name": "guard-0", "definition": "armguard", "position": {"x": 2176, "z": 1888}},
                    {"name": "guard-1", "definition": "armguard", "position": {"x": 2496, "z": 1888}},
                ],
            })
            freeze_path = base / "freeze.json"
            weights = [0.0] * 31
            pilot.write(freeze_path, {
                "weights": weights, "bias": -0.1,
                "used_development_rows": 0, "used_held_out_rows": 0, "used_negative_controls": 0,
            })
            pilot.write(dev / "train-linear-model.json", {
                "trained_split": "train", "frozen_before_development": True,
                "input_names": [f"f{i}" for i in range(31)], "weights": weights, "bias": -0.1,
                "freeze_receipt": {"path": "freeze.json", "sha256": pilot.sha(freeze_path)},
            })
            orig_root, orig_routes, orig_binary = pilot.ROOT, pilot.ROUTES, pilot.binary
            try:
                pilot.ROOT, pilot.ROUTES = base, routes
                pilot.binary = lambda name: {"path": str(base / (name + ".exe")), "sha256": "0" * 64}
                prepared = pilot.prepare_route(out, 12345)
            finally:
                pilot.ROOT, pilot.ROUTES, pilot.binary = orig_root, orig_routes, orig_binary
            self.assertEqual(prepared["max_native_calls"], 8)
            signatures = set()
            for row in prepared["cases"]:
                safer = pilot.read(row["safer"]["path"])
                learned = pilot.read(row["learned"]["path"])
                mobile_x = next(s["position"]["x"] for s in safer["spawns"] if s["name"] == "mobile-0-0")
                guard_x = next(s["position"]["x"] for s in safer["spawns"] if s["name"] == "guard-0")
                signatures.add((safer["max_ticks"], mobile_x, guard_x))
                self.assertEqual(safer["bots"][0]["deadline"], safer["max_ticks"])
                self.assertEqual(safer["bots"][0]["expires"], safer["max_ticks"] + 30)
                learned_copy = copy.deepcopy(learned)
                learned_copy["bots"][0].pop("terrain_route_model")
                learned_copy["bots"][0]["terrain_navigation"] = "safer"
                self.assertEqual(safer, learned_copy)
            self.assertEqual(len(signatures), 4)

    def test_platoon_panel_recipe_build_panel_is_balanced_and_unique(self):
        units, factions = _synthetic_platoon_fixtures()
        with tempfile.TemporaryDirectory() as scratch:
            base = Path(scratch)
            catalog = base / "catalog.json"
            pools = base / "pools.json"
            catalog.write_text(json.dumps({"unit_catalog": units}), encoding="utf-8")
            pools.write_text(json.dumps({"schema_version": 1, "factions": factions}), encoding="utf-8")
            out = base / "panel"
            manifest = panel_recipe.build_panel(out, catalog, pools, seed=777, count=16, partition="train")
            self.assertEqual(manifest["generator_version"], "ach-platoon-contested-balanced-v1")
            self.assertEqual(manifest["panel_recipe"], "contested_balanced")
            self.assertEqual(len(manifest["cases"]), 16)
            counts = {}
            seeds = set()
            for row in manifest["cases"]:
                key = (row["mission"], row["terrain"])
                counts[key] = counts.get(key, 0) + 1
                seeds.add(row["generation_seed"])
                self.assertLessEqual(row["max_ticks"], 7800)
                self.assertGreater(row["max_ticks"], 0)
                self.assertTrue((out / row["file"]).is_file())
                self.assertTrue((out / "inputs" / row["map_file"]).is_file())
            self.assertEqual(counts, {s: 4 for s in panel_recipe.PLATOON_STRATA})
            self.assertEqual(len(seeds), 16)
            saved = json.loads((out / "manifest.json").read_text(encoding="utf-8"))
            self.assertEqual(saved, manifest)
            with self.assertRaises(ValueError):
                panel_recipe.build_panel(out, catalog, pools, seed=777, count=4, partition="train")


if __name__ == '__main__':
    unittest.main()
