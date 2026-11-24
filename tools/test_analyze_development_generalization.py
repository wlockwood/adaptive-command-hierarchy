#!/usr/bin/env python3
"""Synthetic-fixture tests for the read-only development-generalization analysis.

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
import re
import shutil
import sys
import tempfile
import unittest

TOOLS_DIR = Path(__file__).resolve().parent
if str(TOOLS_DIR) not in sys.path:
    sys.path.insert(0, str(TOOLS_DIR))

import analyze_development_generalization as analysis

PANEL_SIZES = {"train": 4, "development": 4, "final": 4}
PANEL_SEED_BASE = {"train": 1000, "development": 2000, "final": 3000}
# Development successes per iteration out of four cases; the initial policy has two.
# Iterations 3 and 5 tie for the maximum: the strict-greater rule must keep iteration 3.
DEV_SUCCESSES = [2, 1, 3, 2, 3, 1]
INITIAL_DEV_SUCCESSES = 2
NONPRIMARY = 10.0
OLD_ROOT = "Z:\\\\old\\\\runs\\\\synthetic"


def write_json(path: Path, value) -> Path:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(value), encoding="utf-8")
    return path


def sha(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def recorded(lane: str, *parts: str) -> str:
    return OLD_ROOT + "\\\\lanes\\\\" + lane + "\\\\" + "\\\\".join(parts)


def build_fixture(root: Path, *, entropy: bool = False, tamper_best: bool = False, drop_archive: int | None = None,
                  share_dev_with_train: bool = False) -> Path:
    campaign = root / "campaign"
    lane = campaign / "lanes" / "lane-00"
    panels = lane / "frozen" / "panels"
    config = {"side": 0, "train": [], "development": []}
    scenario_paths: dict[str, list[Path]] = {}
    for panel, count in PANEL_SIZES.items():
        manifest_cases, outputs, paths = [], {}, []
        for index in range(count):
            seed = PANEL_SEED_BASE[panel] + index
            mission = "raid" if index % 2 == 0 else "defend"
            terrain = ("flat", "ridge", "choke")[index % 3]
            unit = "unit%d" % (seed % 997)
            scenario = {
                "name": "procedural-%d" % seed, "seed": seed, "max_ticks": 3000 + 100 * index,
                "bots": [{"mission": mission}, {"mission": "defend" if mission == "raid" else "raid"}],
                "map_path": "../inputs/map-train-%04d.json" % index, "spawns": [{"name": "mobile-0-0", "side": 0}],
            }
            path = write_json(panels / panel / "train" / ("%04d.json" % index), scenario)
            write_json(panels / panel / "inputs" / ("map-train-%04d.json" % index), {"content_hash": "map-%s-%d" % (panel, index)})
            paths.append(path)
            file_key = "train/%04d.json" % index
            outputs[file_key] = sha(path)
            manifest_cases.append({
                "file": file_key, "partition": "train", "terrain": terrain, "regime": "parity",
                "factions": ["armada", "cortex"], "enemy_own_value_ratio": 1.0, "generation_seed": seed,
                "mobile_counts": [1 + index, 2], "initial_squad_counts": [1, 1], "reconnaissance_counts": [0, 0],
                "mobile_forces": [{"definitions": {unit: 1 + index}, "value": 100.0 + index}, {"definitions": {"enemy": 2}, "value": 100.0}],
            })
        # One unused row, as in the real manifests.
        manifest_cases.append({**manifest_cases[0], "file": "train/%04d.json" % count, "generation_seed": PANEL_SEED_BASE[panel] + 500})
        write_json(panels / panel / "manifest.json", {
            "cases": manifest_cases, "outputs": outputs, "generator_sha256": "g" * 8,
            "settings": {"seed": PANEL_SEED_BASE[panel]},
        })
        scenario_paths[panel] = paths
    if share_dev_with_train:
        shutil.copyfile(scenario_paths["train"][0], scenario_paths["development"][0])
        manifest = json.loads((panels / "development" / "manifest.json").read_text(encoding="utf-8"))
        manifest["outputs"]["train/0000.json"] = sha(scenario_paths["development"][0])
        train_manifest = json.loads((panels / "train" / "manifest.json").read_text(encoding="utf-8"))
        manifest["cases"][0] = train_manifest["cases"][0]
        write_json(panels / "development" / "manifest.json", manifest)
    for panel in ("train", "development"):
        config[panel] = [recorded("lane-00", "frozen", "panels", panel, "train", "%04d.json" % i) for i in range(PANEL_SIZES[panel])]
    write_json(lane / "frozen" / "training-config.json", config)

    reference = [{"case_index": i, "scenario_sha256": sha(p), "seed": 1000 + i, "score": score, "ticks": 2000}
                 for i, (p, score) in enumerate(zip(scenario_paths["train"], [1020.0, 1020.0, 15.0, 1020.0]))]
    d0 = INITIAL_DEV_SUCCESSES * 250.0 + NONPRIMARY
    write_json(lane / "learning-000" / "initial-state.json", {
        "checkpoint": {"best_development_score": d0}, "initial_reference_rows_json": json.dumps(reference)})
    records, best, best_iteration = [], d0, 0
    for iteration, successes in enumerate(DEV_SUCCESSES, 1):
        score = successes * 250.0 + NONPRIMARY
        if score > best:
            best, best_iteration = score, iteration
        record = {
            "iteration": iteration, "development_score": score, "development_episodes": 4,
            "development_reward_components": {"primary": successes * 250.0, "survival": 4.0, "protected_asset": 2.0,
                                              "raid_progress": 3.0, "time_bonus": 1.0, "action_penalty": 0.0, "excess_loss_debt": 0.0},
            "train_rollout_score_before_update": 600.0 + iteration, "train_episodes": 4,
            "train_reward_components": {"primary": 500.0, "survival": 4.0, "protected_asset": 2.0, "raid_progress": 3.0, "time_bonus": 1.0},
            "actor_advantage": {"eligible": 100, "raw_positive": 30, "raw_negative": 50, "raw_zero": 20},
            "train_ticks": 4000, "development_ticks": 4000, "elapsed_seconds": 10.0,
            "phase_timings": {"rollout_seconds": 5.0, "development_seconds": 4.0},
            "best_iteration": best_iteration, "best_development_score": best,
        }
        if entropy:
            record["policy_entropy"] = 1.2
        records.append(record)
    if tamper_best:
        records[-1]["best_iteration"] = 2
    (lane / "learning-000").mkdir(parents=True, exist_ok=True)
    (lane / "learning-000" / "training.jsonl").write_text("\n".join(json.dumps(r) for r in records) + "\n", encoding="utf-8")
    for iteration in range(len(DEV_SUCCESSES) + 1):
        if iteration != drop_archive:
            write_json(lane / "learning-000" / "actor-archive" / ("iteration-%06d.json" % iteration), {"iteration": iteration})

    final_initial = [1020.0, 15.0, 1020.0, 15.0]
    final_selected = [1020.0, 1020.0, 15.0, 15.0]
    attempt = 0
    for index, path in enumerate(scenario_paths["final"]):
        for policy, score in (("initial-actor.json", final_initial[index]), ("winner.json", final_selected[index])):
            attempt += 1
            name = "a%09d" % attempt
            seed = PANEL_SEED_BASE["final"] + index
            location = recorded("lane-00", "frozen", policy) if policy == "initial-actor.json" else recorded("lane-00", "learning-000", policy)
            policy_path = write_json(analysis.rebase(campaign, location), {'fixture_policy': policy})
            write_json(lane / "final" / (name + "-request.json"), {
                "operation": "evaluate", "policy": location, "seed": seed, "side": 0,
                "scenario": recorded("lane-00", "frozen", "panels", "final", "train", "%04d.json" % index)})
            write_json(lane / "final" / (name + "-result") / "result.json", {
                "seed": seed, "side": 0, "score": score, "native_ticks": 2500, "outcome": {"losses": 0},
                'policy_sha256': sha(policy_path),
                'bundle_inputs': [{'role': 'pipeline_scenario', 'sha256': sha(path)}]})
    return campaign


def tree_state(root: Path) -> list[tuple[str, int, str]]:
    return sorted((str(p.relative_to(root)), p.stat().st_size, sha(p)) for p in root.rglob("*") if p.is_file())


class StatisticsTests(unittest.TestCase):
    def test_chi2_and_ks_known_values(self):
        from collections import Counter
        self.assertAlmostEqual(analysis.chi2_statistic(Counter({"a": 2}), Counter({"b": 2})), 4.0)
        self.assertAlmostEqual(analysis.chi2_statistic(Counter({"a": 2, "b": 2}), Counter({"a": 2, "b": 2})), 0.0)
        self.assertEqual(analysis.ks_statistic([1, 2], [3, 4]), 1.0)
        self.assertEqual(analysis.ks_statistic([1, 2], [1, 2]), 0.0)

    def test_ols_and_lag1(self):
        fit = analysis.ols([0.0, 1.0, 2.0, 3.0])
        self.assertAlmostEqual(fit["slope"], 1.0)
        self.assertAlmostEqual(fit["stderr"], 0.0)
        self.assertIsNone(analysis.ols([1.0, 2.0])["slope"])
        self.assertIsNone(analysis.lag1([1.0, 1.0, 1.0]))
        self.assertGreater(analysis.lag1([1.0, 2.0, 3.0, 4.0, 5.0]), 0.3)

    def test_permutation_p_is_seeded_and_bounded(self):
        import random
        a, b = ["x"] * 10, ["y"] * 10
        first = analysis.permutation_p(a, b, analysis.chi2_for_lists, random.Random(1), 200)
        again = analysis.permutation_p(a, b, analysis.chi2_for_lists, random.Random(1), 200)
        self.assertEqual(first, again)
        self.assertLess(first, 0.05)
        same = analysis.permutation_p(["x", "y"] * 5, ["x", "y"] * 5, analysis.chi2_for_lists, random.Random(1), 200)
        self.assertEqual(same, 1.0)
        self.assertIsNone(analysis.permutation_p(a, b, analysis.chi2_for_lists, random.Random(1), 0))

    def test_buckets(self):
        self.assertEqual([analysis.size_bucket(n) for n in (1, 2, 4, 5, 9, 10, 19, 20, 128)],
                         ["1", "2-4", "2-4", "5-9", "5-9", "10-19", "10-19", "20+", "20+"])
        self.assertEqual([analysis.squad_bucket(n) for n in (1, 2, 3, 4, 8)], ["1", "2-3", "2-3", "4+", "4+"])
        self.assertIsNone(analysis.size_bucket(None))


class FixtureTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)

    def run_analysis(self, campaign: Path, **kwargs):
        options = {"permutations": 50, "simulations": 50}
        options.update(kwargs)
        return analysis.analyze(campaign, [0], **options)

    def test_clean_fixture_is_disjoint_and_wellformed(self):
        report = self.run_analysis(build_fixture(self.root))
        shared = report["disjointness"]["cross_panel_shared"]
        for key in ("sha256", "seed", "name", "generation_seed", "fingerprint", "map_sha256", "map_content_hash"):
            self.assertEqual(shared[key], {}, key)
        lane = report["lanes"]["0"]
        self.assertEqual(lane["load_problems"], [])
        for panel, info in lane["manifest_info"].items():
            self.assertTrue(info["used_rows_are_leading_rows"], panel)
            self.assertEqual(info["unused_rows"], 1)
            self.assertEqual(info["output_hash_mismatch"], [])
        self.assertEqual(report["ancestry"]["consecutive_seed_differences"], [1000, 1000])
        self.assertEqual(report["ancestry"]["row_seed_shared_between_manifests"], 0)

    def test_shared_scenario_content_is_detected(self):
        report = self.run_analysis(build_fixture(self.root, share_dev_with_train=True))
        shared = report["disjointness"]["cross_panel_shared"]
        self.assertEqual(shared["sha256"], {"lane0:development | lane0:train": 1})
        self.assertEqual(shared["seed"], {"lane0:development | lane0:train": 1})
        self.assertEqual(shared["fingerprint"], {"lane0:development | lane0:train": 1})

    def test_recorded_paths_are_rebased_onto_the_campaign(self):
        campaign = build_fixture(self.root)
        rebased = analysis.rebase(campaign, recorded("lane-00", "frozen", "panels", "train", "train", "0001.json"))
        self.assertEqual(rebased, campaign / "lanes" / "lane-00" / "frozen" / "panels" / "train" / "train" / "0001.json")
        self.assertTrue(rebased.is_file())
        prefixed = analysis.rebase(campaign, "\\\\?\\" + recorded("lane-00", "x.json"))
        self.assertEqual(prefixed, campaign / "lanes" / "lane-00" / "x.json")

    def test_history_counts_and_selection_spike(self):
        history = self.run_analysis(build_fixture(self.root))["lanes"]["0"]["history"]
        self.assertEqual(history["selected_iteration"], 3)
        self.assertEqual(history["points_per_development_case"], 250.0)
        self.assertAlmostEqual(history["selected_minus_initial_in_cases"], 1.0)
        self.assertEqual(history["initial_development_successes_inferred"], 2.0)
        self.assertEqual(history["iterations_above_initial"], 2)
        self.assertEqual(history["iterations_equal_initial"], 2)
        self.assertEqual(history["iterations_below_initial"], 2)
        self.assertEqual(history["development_success_counts"], {"min": 1.0, "max": 3.0, "selected": 3.0})
        self.assertAlmostEqual(history["first_update_minus_initial"], 0.0)
        # Neighbours of iteration 3 inside +-1 are iterations 2 and 4: mean successes 1.5 -> 1.5*250+10.
        window = history["selection_spike"]["1"]
        self.assertAlmostEqual(window["selected_minus_neighbor_mean"], 250.0 * (3 - 1.5))
        self.assertEqual(history["problems"], [])

    def test_best_iteration_mismatch_is_reported(self):
        history = self.run_analysis(build_fixture(self.root, tamper_best=True))["lanes"]["0"]["history"]
        self.assertTrue(history["problems"])

    def test_credit_and_train_semantics_are_reported_as_recorded(self):
        history = self.run_analysis(build_fixture(self.root))["lanes"]["0"]["history"]
        credit = history["credit"]
        self.assertEqual((credit["positive"], credit["negative"], credit["zero"]), (180, 300, 120))
        self.assertAlmostEqual(credit["negative_share_of_nonzero"], 300 / 480)
        self.assertAlmostEqual(credit["zero_share"], 0.2)
        train = history["train_sampled"]
        self.assertAlmostEqual(train["slope_per_iteration"]["slope"], 1.0)
        self.assertAlmostEqual(train["initial_greedy_reference_mean"], (1020 * 3 + 15) / 4)
        self.assertIn("never compared as like for like", train["note"])

    def test_absent_fields_are_listed_and_entropy_is_honoured(self):
        absent = self.run_analysis(build_fixture(self.root))["lanes"]["0"]["history"]["recorded_fields_absent"]
        self.assertIn("policy_entropy", absent)
        self.assertIn("forced_decisions", absent)
        other = tempfile.TemporaryDirectory()
        self.addCleanup(other.cleanup)
        present = self.run_analysis(build_fixture(Path(other.name), entropy=True))["lanes"]["0"]["history"]["recorded_fields_absent"]
        self.assertNotIn("policy_entropy", present)

    def test_null_simulation_is_seeded_and_skippable(self):
        dev = [float(x) for x in (500, 600, 550, 700, 650, 600, 580, 640)]
        first = analysis.simulate_null(dev, 520.0, 300, 7)
        self.assertEqual(first, analysis.simulate_null(dev, 520.0, 300, 7))
        self.assertEqual(first["observed_best_minus_initial"], 180.0)
        self.assertGreaterEqual(first["null_best_minus_initial"]["p95"], first["null_best_minus_initial"]["median"])
        self.assertEqual(analysis.simulate_null(dev, 520.0, 0, 7), {})
        self.assertEqual(analysis.simulate_null([1.0, 2.0], 0.0, 10, 7), {})

    def test_headroom_counts_and_reference_hash_check(self):
        lane = self.run_analysis(build_fixture(self.root))["lanes"]["0"]["headroom"]
        self.assertEqual((lane["train_initial_successes"], lane["train_cases"]), (3, 4))
        self.assertEqual(lane["train_initial_by_group"]["raid"]["initial_successes"], 1)
        self.assertEqual(lane["train_initial_by_group"]["defend"]["initial_successes"], 2)
        self.assertEqual(lane["development_initial_successes_inferred"], 2.0)
        self.assertEqual(lane["problems"], [])
        campaign = build_fixture(Path(tempfile.mkdtemp(dir=self.root)))
        path = campaign / "lanes" / "lane-00" / "frozen" / "panels" / "train" / "train" / "0000.json"
        path.write_text(path.read_text(encoding="utf-8") + " ", encoding="utf-8")
        self.assertTrue(self.run_analysis(campaign)["lanes"]["0"]["headroom"]["problems"])

    def test_final_pairs_are_diagnostic_and_count_flips(self):
        diagnostic = self.run_analysis(build_fixture(self.root))["lanes"]["0"]["final_diagnostic"]
        self.assertEqual(diagnostic["pairs"], 4)
        self.assertEqual((diagnostic["initial_successes"], diagnostic["selected_successes"]), (2, 2))
        self.assertAlmostEqual(diagnostic["mean_delta"], 0.0)
        raid = diagnostic["groups"]["mission:raid"]
        self.assertEqual((raid["gained"], raid["lost"], raid["net"]), (0, 1, -1))
        defend = diagnostic["groups"]["mission:defend"]
        self.assertEqual((defend["gained"], defend["lost"], defend["net"]), (1, 0, 1))
        self.assertIn("DIAGNOSTIC ONLY", diagnostic["use"])

    def test_final_pair_requires_matching_request_seed_and_side(self):
        campaign = build_fixture(self.root)
        final = campaign/'lanes/lane-00/final'
        request_path = sorted(final.glob('a*-request.json'))[1]
        request = json.loads(request_path.read_text())
        request['seed'] += 1
        write_json(request_path, request)
        result_path = final/(request_path.name.split('-')[0]+'-result')/'result.json'
        result = json.loads(result_path.read_text()); result['seed'] = request['seed']
        write_json(result_path, result)
        pairs, problems = analysis.load_final_pairs(campaign, 0)
        self.assertEqual(len(pairs), 3)
        self.assertTrue(any('pair does not share seed and side' in p for p in problems))

    def test_final_result_hashes_must_match_frozen_policy_and_scenario(self):
        campaign = build_fixture(self.root)
        path = sorted((campaign/'lanes/lane-00/final').glob('*-result/result.json'))[0]
        result = json.loads(path.read_text());result['policy_sha256'] = '0'*64
        result['bundle_inputs'][0]['sha256'] = '1'*64
        write_json(path, result)
        _, problems = analysis.load_final_pairs(campaign, 0)
        self.assertTrue(any('policy hash differs' in p for p in problems))
        self.assertTrue(any('scenario hash differs' in p for p in problems))
        with contextlib.redirect_stdout(io.StringIO()):
            self.assertEqual(analysis.main([str(campaign), '--permutations', '0', '--simulations', '0']), 1)

    def test_initial_policy_stays_selected_when_no_update_improves(self):
        campaign = build_fixture(self.root)
        lane = analysis.load_lane(campaign, 0)
        initial = lane['initial_state']['checkpoint']['best_development_score']
        for row in lane['history']:
            row.update(development_score=initial-10., best_iteration=0, best_development_score=initial)
        value = analysis.history_analysis(lane, 0, 1)
        self.assertEqual(value['problems'], [])
        self.assertEqual(value['selected_development_score'], initial)
        self.assertEqual(value['selected_minus_initial'], 0.)
        self.assertEqual(value['selection_spike'], {})

    def test_stage1_candidate_rule_ignores_final_outcomes(self):
        campaign = build_fixture(self.root)
        first = self.run_analysis(campaign)["lanes"]["0"]["stage1_candidates"]
        tags = {c["iteration"]: c["tags"] for c in first["candidates"]}
        self.assertEqual(tags[0], ["initial"])
        self.assertIn("selected", tags[3])
        self.assertIn("latest", tags[6])
        self.assertIn("top_dev", tags[3])
        for result in (campaign / "lanes" / "lane-00" / "final").glob("*-result/result.json"):
            payload = json.loads(result.read_text(encoding="utf-8"))
            payload["score"] = 1.0
            result.write_text(json.dumps(payload), encoding="utf-8")
        again = self.run_analysis(campaign)["lanes"]["0"]["stage1_candidates"]
        self.assertEqual(first, again)

    def test_missing_archive_policy_is_reported(self):
        archive = self.run_analysis(build_fixture(self.root, drop_archive=4))["lanes"]["0"]["archive"]
        self.assertEqual(archive["missing_policy_files"], [4])
        self.assertEqual(archive["missing_count"], 1)

    def test_analysis_leaves_the_campaign_untouched(self):
        campaign = build_fixture(self.root)
        before = tree_state(campaign)
        self.run_analysis(campaign)
        buffer = io.StringIO()
        with contextlib.redirect_stdout(buffer):
            self.assertEqual(analysis.main([str(campaign), "--permutations", "20", "--simulations", "20"]), 0)
        self.assertEqual(before, tree_state(campaign))

    def test_cli_json_text_and_refusal(self):
        campaign = build_fixture(self.root)
        buffer = io.StringIO()
        with contextlib.redirect_stdout(buffer):
            self.assertEqual(analysis.main([str(campaign), "--json", "--permutations", "10", "--simulations", "10"]), 0)
        decoded = json.loads(buffer.getvalue())
        self.assertEqual(decoded["schema"], analysis.SCHEMA)
        text = io.StringIO()
        with contextlib.redirect_stdout(text):
            analysis.main([str(campaign), "--permutations", "0", "--simulations", "0"])
        self.assertIn("## Lane 0", text.getvalue())
        self.assertIn("DIAGNOSTIC", analysis.render_text(decoded).upper())
        errors = io.StringIO()
        with contextlib.redirect_stderr(errors):
            self.assertEqual(analysis.main([str(self.root / "missing")]), 2)
        self.assertIn("refused", errors.getvalue())

    def test_source_has_no_drive_literals(self):
        source = (TOOLS_DIR / "analyze_development_generalization.py").read_text(encoding="utf-8")
        self.assertIsNone(re.search(r"(?<![A-Za-z0-9_])[A-Za-z]:[\\/]", source))
        self.assertIn("ach_data_paths", source)
        self.assertNotIn("open(", source.replace('path.open("r"', "").replace('path.open("rb"', "").replace('.open("r"', ""))


if __name__ == "__main__":
    unittest.main()
