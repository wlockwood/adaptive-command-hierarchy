#!/usr/bin/env python3
from __future__ import annotations

import contextlib
import io
import json
from pathlib import Path
import sys
import tempfile
import unittest

TOOLS_DIR = Path(__file__).resolve().parent
if str(TOOLS_DIR) not in sys.path:
    sys.path.insert(0, str(TOOLS_DIR))

import analyze_resilient_training as analyzer
from overnight_fixed_training import persist, sha
from resilient_training_state import Journal


def _actor(values: list[float]) -> dict:
    return {"schema_version": 1, "parameters": list(values)}


def _build_synthetic_campaign(
    root: Path,
    *,
    terminal: bool = True,
    final_cases: int = 3,
    include_retired_lane: bool = True,
    include_reserve_lane: bool = True,
) -> dict[str, Path]:
    """Build a small, self-contained synthetic resilient campaign fixture."""
    campaign = root / "campaign"
    campaign.mkdir(parents=True, exist_ok=True)

    trainer = campaign / "trainer.fake"
    trainer.write_bytes(b"fake-trainer-binary-v1")
    trainer_sha = sha(trainer)

    cfg = campaign / "train-config.toml"
    cfg.write_text("iterations = 4\n", encoding="utf-8")
    cfg_sha = sha(cfg)

    scenarios: list[dict] = []
    scen_dir = campaign / "scenarios"
    scen_dir.mkdir(exist_ok=True)
    for i in range(final_cases):
        sp = scen_dir / f"final-{i:02d}.json"
        persist(sp, {"case": i, "difficulty": i + 1})
        scenarios.append({"path": str(sp), "sha256": sha(sp), "seed": 1000 + i})

    build_identity = {
        "target": "x86_64-pc-windows-msvc",
        "git_sha": "deadbeef1234",
        "stage": "train",
    }

    lanes_manifest = []
    lanes_state = []

    # Lane 0: Completed lane with valid initial, dev-selected best_actor, winner, and raw paired finals.
    lane0_dir = campaign / "lanes" / "lane-00"
    lane0_dir.mkdir(parents=True)
    init0_path = lane0_dir / "initial-actor.json"
    init0_actor = _actor([0.1, 0.2, 0.3])
    persist(init0_path, init0_actor)

    run0 = lane0_dir / "learning-000"
    run0.mkdir()
    persist(
        run0 / "initial-state.json",
        {
            "checkpoint": {"actor": init0_actor},
            "config_source_sha256": cfg_sha,
            "executable_sha256": trainer_sha,
        },
    )
    best0_actor = _actor([0.4, 0.5, 0.6])
    latest0_actor = _actor([0.35, 0.45, 0.55])
    persist(
        run0 / "checkpoint.json",
        {
            "completed_iterations": 4,
            "completed_episodes": 40,
            "native_ticks": 12000,
            "actor": latest0_actor,
            "best_actor": best0_actor,
            "best_iteration": 3,
            "best_development_score": 12.5,
            "build_identity": {"target": "x86_64-pc-windows-msvc", "git_sha": "deadbeef1234"},
        },
    )

    final0_dir = lane0_dir / "final"
    final0_dir.mkdir()
    winner0_path = final0_dir / "winner.json"
    persist(winner0_path, best0_actor)
    winner0_sha = sha(winner0_path)
    init0_sha = sha(init0_path)

    # Create final request + raw result artifacts without explicit "key" (matches native ach-train.exe).
    init_scores = [1.0, 2.0, 3.0]
    win_scores = [2.5, 4.0, 2.5]  # deltas: +1.5, +2.0, -0.5 -> 2 gains, 1 regression
    init_succ = [False, True, True]
    win_succ = [True, True, False]  # 1 f->s, 1 s->f

    final_results_map = {}
    summary_rows = []
    attempt_num = 1
    for i in range(final_cases):
        for arm, pol_path, pol_sha, sc, ok in (
            ("initial", init0_path, init0_sha, init_scores[i], init_succ[i]),
            ("winner", winner0_path, winner0_sha, win_scores[i], win_succ[i]),
        ):
            key = f"final-{arm}-{i:02d}"
            aid = f"a{attempt_num:09d}"
            attempt_num += 1
            persist(
                final0_dir / f"{aid}-request.json",
                {
                    "schema_version": 1,
                    "operation": "evaluate",
                    "policy": str(pol_path),
                    "scenario": scenarios[i]["path"],
                    "seed": scenarios[i]["seed"],
                    "side": 0,
                },
            )
            res_out = final0_dir / f"{aid}-result"
            res_out.mkdir()
            persist(
                res_out / "result.json",
                {
                    "operation": "evaluate",
                    "outcome_valid": True,
                    "resource_valid": True,
                    "policy_sha256": pol_sha,
                    "seed": scenarios[i]["seed"],
                    "side": 0,
                    "score": sc,
                    "success": ok,
                    "bundle_inputs": [
                        {"role": "pipeline_scenario", "sha256": scenarios[i]["sha256"]},
                    ],
                },
            )
            att_dir = campaign / "attempts" / aid
            att_dir.mkdir(parents=True, exist_ok=True)
            persist(att_dir / "receipt.json", {"attempt": aid, "validated": True, "action": "final"})
            row = {"key": key, "score": sc, "success": ok}
            final_results_map[key] = row
            summary_rows.append(row)

    persist(
        final0_dir / "summary.json",
        {"results": summary_rows, "failed_keys": [], "promotion": False},
    )
    persist(
        lane0_dir / "manifest.json",
        {
            "lane": 0,
            "trainer": str(trainer),
            "config": str(cfg),
            "initial_policy": str(init0_path),
            "build_identity": build_identity,
            "panels": {"final": scenarios},
            "accounting": {"gate": 10},
        },
    )
    lanes_manifest.append({"lane": 0, "root": str(lane0_dir)})
    lanes_state.append(
        {
            "stage": "completed",
            "gate": True,
            "training_reason": "iteration_cap",
            "run": str(run0),
            "startups": 1,
            "recoveries": 0,
            "failures": 0,
            "last_commit": 4,
            "snapshot": {"completed_episodes": 40, "native_ticks": 12000},
            "winner_sha256": winner0_sha,
            "final_results": final_results_map,
            "final_failed": [],
        }
    )

    if include_retired_lane:
        lane1_dir = campaign / "lanes" / "lane-01"
        lane1_dir.mkdir(parents=True)
        init1_path = lane1_dir / "initial-actor.json"
        persist(init1_path, _actor([0.2, 0.2, 0.2]))
        run1 = lane1_dir / "learning-000"
        run1.mkdir()
        persist(
            run1 / "initial-state.json",
            {
                "checkpoint": {"actor": _actor([0.2, 0.2, 0.2])},
                "config_source_sha256": cfg_sha,
                "executable_sha256": trainer_sha,
            },
        )
        persist(
            run1 / "checkpoint.json",
            {
                "completed_iterations": 1,
                "completed_episodes": 10,
                "native_ticks": 2500,
                "actor": _actor([0.21, 0.2, 0.2]),
                "best_actor": _actor([0.21, 0.2, 0.2]),
                "best_iteration": 1,
                "best_development_score": 0.5,
                "build_identity": {"target": "x86_64-pc-windows-msvc", "git_sha": "deadbeef1234"},
            },
        )
        persist(
            lane1_dir / "manifest.json",
            {
                "lane": 1,
                "trainer": str(trainer),
                "config": str(cfg),
                "initial_policy": str(init1_path),
                "build_identity": build_identity,
                "panels": {"final": scenarios},
            },
        )
        lanes_manifest.append({"lane": 1, "root": str(lane1_dir)})
        lanes_state.append(
            {
                "stage": "failed",
                "gate": False,
                "training_reason": "headroom_gate_failed",
                "run": str(run1),
                "startups": 1,
                "recoveries": 0,
                "failures": 0,
                "last_commit": 1,
                "snapshot": {"completed_episodes": 10, "native_ticks": 2500},
                "final_results": {},
                "final_failed": [],
            }
        )

    if include_reserve_lane:
        lane_idx = len(lanes_manifest)
        lane_r = campaign / "lanes" / f"lane-{lane_idx:02d}"
        lane_r.mkdir(parents=True)
        init_r = lane_r / "initial-actor.json"
        persist(init_r, _actor([0.9, 0.9, 0.9]))
        persist(
            lane_r / "manifest.json",
            {
                "lane": lane_idx,
                "trainer": str(trainer),
                "config": str(cfg),
                "initial_policy": str(init_r),
                "build_identity": build_identity,
                "panels": {"final": scenarios},
            },
        )
        lanes_manifest.append({"lane": lane_idx, "root": str(lane_r)})
        lanes_state.append(
            {
                "stage": "reserve",
                "gate": None,
                "training_reason": None,
                "run": None,
                "startups": 0,
                "recoveries": 0,
                "failures": 0,
                "last_commit": 0,
                "snapshot": {},
                "final_results": {},
                "final_failed": [],
            }
        )

    # Also include 2 training attempt receipts (1 committed, 1 retried with 10 uncommitted episodes).
    train_att_dir = campaign / "attempts" / "a000000000"
    train_att_dir.mkdir(parents=True, exist_ok=True)
    persist(train_att_dir / "receipt.json", {"attempt": "a000000000", "action": "committed"})

    total_train_ep = 60 if include_retired_lane else 50
    total_final_ep = final_cases * 2
    state = {
        "terminal": terminal,
        "blocked": False,
        "attempts": total_final_ep + 2,
        "episodes": total_train_ep + total_final_ep,
        "training_attempts": 2,
        "training_episodes": total_train_ep,
        "pending": {} if terminal else {"a999999999": {"lane": 0, "kind": "train"}},
        "lanes": lanes_state,
    }
    journal = Journal(campaign)
    journal.commit(state, "campaign_snapshot")

    persist(
        campaign / "resilient-manifest.json",
        {
            "format": "ach-resilient-fixed-ppo-v1",
            "controls": {
                "iterations": 4,
                "final_cases": final_cases,
                "workers": 2,
                "train_cases": 5,
                "development_cases": 5,
            },
            "limits": {"max_attempts": 50, "max_episodes": 200},
            "cap_bytes": 10_000_000,
            "lanes": lanes_manifest,
        },
    )
    persist(
        campaign / "status.json",
        {
            "terminal": terminal,
            "blocked": False,
            "charged_attempts": state["attempts"],
            "charged_episodes": state["episodes"],
        },
    )

    return {
        "campaign": campaign,
        "lane0": lane0_dir,
        "run0": run0,
        "final0": final0_dir,
        "winner0": winner0_path,
        "init0": init0_path,
    }


def _snapshot_tree(root: Path) -> dict[str, bytes]:
    return {
        str(p.relative_to(root)): p.read_bytes()
        for p in sorted(root.rglob("*"))
        if p.is_file()
    }


class TestAnalyzeResilientTraining(unittest.TestCase):
    def test_reads_the_canonical_resilient_manifest_written_by_the_launcher(self):
        with tempfile.TemporaryDirectory() as tmp:
            paths = _build_synthetic_campaign(Path(tmp))
            campaign = paths['campaign']
            persist(campaign/'manifest.json', {'unrelated': 'not the campaign authority'})
            before = _snapshot_tree(campaign)
            report = analyzer.analyze_campaign(campaign)
            self.assertTrue(report['trustworthy'], report['issues'])
            self.assertEqual(report['lane_groups']['completed'], [0])
            self.assertEqual(before, _snapshot_tree(campaign))

    def test_missing_resilient_manifest_is_not_replaced_by_a_generic_manifest(self):
        with tempfile.TemporaryDirectory() as tmp:
            paths = _build_synthetic_campaign(Path(tmp))
            campaign = paths['campaign']
            (campaign/'resilient-manifest.json').rename(campaign/'manifest.json')
            report = analyzer.analyze_campaign(campaign)
            self.assertFalse(report['trustworthy'])
            self.assertIn('manifest_missing', report['issues'])

    def test_status_or_lane_count_conflict_cannot_be_reported_as_verified(self):
        for conflict in ('counter', 'lanes'):
            with self.subTest(conflict=conflict), tempfile.TemporaryDirectory() as tmp:
                paths = _build_synthetic_campaign(Path(tmp))
                campaign = paths['campaign']
                if conflict == 'counter':
                    path = campaign/'status.json'
                    value = json.loads(path.read_bytes())
                    value['charged_episodes'] += 1
                else:
                    path = campaign/'resilient-manifest.json'
                    value = json.loads(path.read_bytes())
                    value['lanes'].pop()
                persist(path, value)
                report = analyzer.analyze_campaign(campaign)
                self.assertFalse(report['trustworthy'], report['issues'])
                self.assertEqual(report['overall_status'], 'refused_corrupt_or_incomplete_authority')

    def test_valid_terminal_campaign_separates_lanes_computes_paired_ci_and_is_readonly(self):
        with tempfile.TemporaryDirectory() as tmp:
            paths = _build_synthetic_campaign(Path(tmp))
            before = _snapshot_tree(paths["campaign"])

            report = analyzer.analyze_campaign(paths["campaign"])

            after = _snapshot_tree(paths["campaign"])
            self.assertEqual(before, after, "analyzer must never modify campaign inputs")
            self.assertEqual(report["schema"], analyzer.SCHEMA)
            self.assertTrue(report["trustworthy"])
            self.assertEqual(report["overall_status"], "terminal_verified")
            self.assertFalse(report["pooling_allowed"])
            self.assertFalse(report["promotion"])
            self.assertEqual(report["lane_groups"]["completed"], [0])
            self.assertEqual(report["lane_groups"]["retired_or_failed"], [1])
            self.assertEqual(report["lane_groups"]["unused_reserves"], [2])
            self.assertEqual(report["lane_groups"]["interrupted_or_in_progress"], [])

            lane0 = report["lanes"][0]
            self.assertEqual(lane0["checkpoints"]["development_selected"]["best_iteration"], 3)
            self.assertEqual(lane0["checkpoints"]["latest"]["completed_iterations"], 4)
            self.assertNotEqual(
                lane0["checkpoints"]["development_selected"]["best_actor_sha256"],
                lane0["checkpoints"]["latest"]["actor_sha256"],
            )

            finals0 = lane0["finals"]
            self.assertEqual(finals0["status"], "complete")
            self.assertTrue(finals0["trustworthy"])
            self.assertEqual(finals0["complete_pairs"], 3)
            self.assertEqual(finals0["missing_pairs"], 0)
            self.assertAlmostEqual(finals0["paired_mean_delta"], 1.0, places=6)
            self.assertAlmostEqual(finals0["median_delta"], 1.5, places=6)
            self.assertEqual(finals0["gains"], 2)
            self.assertEqual(finals0["regressions"], 1)
            self.assertEqual(finals0["ties"], 0)
            self.assertEqual(finals0["failure_to_success"], 1)
            self.assertEqual(finals0["success_to_failure"], 1)
            self.assertIsNotNone(finals0["ci95_delta"])

            rec = report["reconciliation"]
            self.assertEqual(rec["charged_training_episodes"], 60)
            self.assertEqual(rec["committed_episodes"], 50)
            self.assertEqual(rec["uncommitted_training_episodes"], 10)
            self.assertGreater(report["resources"]["measured_tree_bytes"], 0)
            self.assertIsNotNone(report["inputs"]["journal_sha256"])

    def test_non_terminal_interrupted_campaign_is_described_separately(self):
        with tempfile.TemporaryDirectory() as tmp:
            paths = _build_synthetic_campaign(Path(tmp), terminal=False)
            report = analyzer.analyze_campaign(paths["campaign"])
            self.assertEqual(report["overall_status"], "non_terminal_interrupted_or_running")
            self.assertFalse(report["terminal"])
            self.assertEqual(report["reconciliation"]["pending_attempts_in_state"], 1)

    def test_torn_journal_produces_refusal(self):
        with tempfile.TemporaryDirectory() as tmp:
            paths = _build_synthetic_campaign(Path(tmp))
            jpath = paths["campaign"] / "journal.jsonl"
            jpath.write_bytes(jpath.read_bytes() + b'{"sequence": 2, "truncated": true')

            report = analyzer.analyze_campaign(paths["campaign"])
            self.assertFalse(report["trustworthy"])
            self.assertEqual(report["inputs"]["journal_status"], "torn")
            self.assertEqual(report["overall_status"], "refused_corrupt_or_incomplete_authority")

    def test_altered_winner_lineage_and_build_identity_refuse(self):
        with tempfile.TemporaryDirectory() as tmp:
            paths = _build_synthetic_campaign(Path(tmp))
            # Tamper winner.json so it disagrees with checkpoint['best_actor'] and journal winner_sha256.
            persist(paths["winner0"], _actor([9.9, 9.9, 9.9]))
            ckpt_path = paths["run0"] / "checkpoint.json"
            ckpt = json.loads(ckpt_path.read_text(encoding="utf-8"))
            ckpt["build_identity"]["git_sha"] = "tampered_sha"
            persist(ckpt_path, ckpt)

            report = analyzer.analyze_campaign(paths["campaign"])
            self.assertFalse(report["trustworthy"])
            reasons = report["lanes"][0]["lineage"]["reasons"]
            self.assertIn("winner_actor_differs_from_checkpoint_best_actor", reasons)
            self.assertIn("winner_file_sha_mismatch_vs_journal", reasons)
            self.assertIn("checkpoint_build_identity_mismatch", reasons)
            self.assertEqual(report["lanes"][0]["finals"]["status"], "refused")

    def test_mismatched_seed_scenario_and_policy_hashes_in_final_results_refuse(self):
        with tempfile.TemporaryDirectory() as tmp:
            paths = _build_synthetic_campaign(Path(tmp), include_retired_lane=False, include_reserve_lane=False)
            res_path = paths["final0"] / "a000000001-result" / "result.json"
            res = json.loads(res_path.read_text(encoding="utf-8"))
            res["seed"] = 999999
            res["policy_sha256"] = "0" * 64
            res["bundle_inputs"] = [{"role": "pipeline_scenario", "sha256": "1" * 64}]
            persist(res_path, res)

            report = analyzer.analyze_campaign(paths["campaign"])
            self.assertFalse(report["trustworthy"])
            reasons = report["lanes"][0]["finals"]["reasons"]
            self.assertTrue(any(r.startswith("mismatched_seed:") for r in reasons))
            self.assertTrue(any(r.startswith("mismatched_policy_sha256:") for r in reasons))
            self.assertTrue(any(r.startswith("mismatched_scenario_sha256:") for r in reasons))

    def test_duplicate_final_pairs_and_nonfinite_scores_refuse(self):
        with tempfile.TemporaryDirectory() as tmp:
            paths = _build_synthetic_campaign(Path(tmp), include_retired_lane=False, include_reserve_lane=False)
            sum_path = paths["final0"] / "summary.json"
            summary = json.loads(sum_path.read_text(encoding="utf-8"))
            summary["results"].append({"key": "final-initial-00", "score": 1.0, "success": False})
            summary["results"][1]["score"] = float("nan")
            # Write with allow_nan=True to simulate nonfinite JSON artifact.
            sum_path.write_text(json.dumps(summary, allow_nan=True), encoding="utf-8")

            report = analyzer.analyze_campaign(paths["campaign"])
            self.assertFalse(report["trustworthy"])
            reasons = report["lanes"][0]["finals"]["reasons"]
            self.assertIn("duplicate_final_pair_key:final-initial-00", reasons)
            self.assertTrue(any(r.startswith("nonfinite_score:") for r in reasons))

    def test_censored_incomplete_finals_are_not_imputed_as_zero_or_tie(self):
        with tempfile.TemporaryDirectory() as tmp:
            paths = _build_synthetic_campaign(Path(tmp), include_retired_lane=False, include_reserve_lane=False)
            # Remove winner case 2 raw request/result and mark final-winner-02 failed instead of present.
            for p in paths["final0"].glob("a000000006*"):
                if p.is_dir():
                    for child in p.iterdir():
                        child.unlink()
                    p.rmdir()
                else:
                    p.unlink()
            sum_path = paths["final0"] / "summary.json"
            summary = json.loads(sum_path.read_text(encoding="utf-8"))
            summary["results"] = [r for r in summary["results"] if r["key"] != "final-winner-02"]
            summary["failed_keys"] = ["final-winner-02"]
            persist(sum_path, summary)

            jpath = paths["campaign"] / "journal.jsonl"
            lines = jpath.read_text(encoding="utf-8").splitlines()
            state = json.loads(lines[-1])["state"]
            state["lanes"][0]["final_results"].pop("final-winner-02", None)
            state["lanes"][0]["final_failed"] = ["final-winner-02"]
            jpath.unlink()
            Journal(paths["campaign"]).commit(state, "censored_snapshot")

            report = analyzer.analyze_campaign(paths["campaign"])
            finals0 = report["lanes"][0]["finals"]
            self.assertEqual(finals0["status"], "incomplete_censored")
            self.assertFalse(finals0["trustworthy"])
            self.assertEqual(finals0["complete_pairs"], 2)
            self.assertEqual(finals0["missing_pairs"], 1)
            self.assertEqual(finals0["failed_keys"], ["final-winner-02"])
            # Paired mean only averages complete pairs 0 (+1.5) and 1 (+2.0) -> +1.75 (NOT 0 or -3.0 on pair 2).
            self.assertAlmostEqual(finals0["paired_mean_delta"], 1.75, places=6)
            self.assertIn("not treated as ties, losses, or zero scores", finals0["interpretation"])

    def test_cli_writes_separate_outputs_and_exits_nonzero_on_refusal(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            paths = _build_synthetic_campaign(root)
            out_dir = root / "reports"
            json_out = out_dir / "report.json"
            md_out = out_dir / "report.md"

            with contextlib.redirect_stdout(io.StringIO()):
                rc = analyzer.main(
                    [
                        str(paths["campaign"]),
                        "--format",
                        "both",
                        "--json-out",
                        str(json_out),
                        "--markdown-out",
                        str(md_out),
                    ]
                )
            self.assertEqual(rc, 0)
            self.assertTrue(json_out.is_file())
            self.assertTrue(md_out.is_file())
            parsed = json.loads(json_out.read_text(encoding="utf-8"))
            self.assertEqual(parsed["schema"], analyzer.SCHEMA)
            self.assertIn("Resilient Campaign Analysis", md_out.read_text(encoding="utf-8"))

            # Now break winner lineage and confirm exit code 1.
            persist(paths["winner0"], _actor([0.0, 0.0, 0.0]))
            with contextlib.redirect_stdout(io.StringIO()):
                rc_bad = analyzer.main([str(paths["campaign"]), "--json-out", str(json_out), "--replace-existing"])
            self.assertEqual(rc_bad, 1)

    def test_mission_breakdown_separates_raid_defend_and_counts_inert_raids(self):
        with tempfile.TemporaryDirectory() as tmp:
            paths = _build_synthetic_campaign(Path(tmp), final_cases=3, include_retired_lane=False, include_reserve_lane=False)
            # Attach realistic outcome metadata to the 6 raw result files:
            # case 0: raid (active engage, winner succeeds), case 1: raid (inert 0-loss/0-damage on both arms), case 2: defend (both win).
            outcomes_by_key = {
                "a000000001": {"mission": "raid", "losses": 2, "combat_value": {"lost": {"metal": 500.0}}, "raid_target_damage_fraction": 0.25},
                "a000000002": {"mission": "raid", "losses": 1, "combat_value": {"lost": {"metal": 200.0}}, "raid_target_damage_fraction": 1.0},
                "a000000003": {"mission": "raid", "losses": 0, "combat_value": {"lost": {"metal": 0.0}}, "raid_target_damage_fraction": 0.0},
                "a000000004": {"mission": "raid", "losses": 0, "combat_value": {"lost": {"metal": 0.0}}, "raid_target_damage_fraction": 0.0},
                "a000000005": {"mission": "defend", "losses": 1, "combat_value": {"lost": {"metal": 120.0}}},
                "a000000006": {"mission": "defend", "losses": 0, "combat_value": {"lost": {"metal": 0.0}}},
            }
            for aid, outcome in outcomes_by_key.items():
                res_path = paths["final0"] / f"{aid}-result" / "result.json"
                res = json.loads(res_path.read_text(encoding="utf-8"))
                res["outcome"] = dict(outcome)
                res["outcome"]["success"] = res["success"]
                # Make pair 1 explicitly false/false in raw, summary, and journal for inert raid detection.
                persist(res_path, res)

            # Update case 1 success to False on both arms in result.json, summary.json, and journal so both arms are failed.
            for aid in ("a000000003", "a000000004"):
                res_path = paths["final0"] / f"{aid}-result" / "result.json"
                res = json.loads(res_path.read_text(encoding="utf-8"))
                res["success"] = False
                res["outcome"]["success"] = False
                persist(res_path, res)
            sum_path = paths["final0"] / "summary.json"
            summary = json.loads(sum_path.read_text(encoding="utf-8"))
            for row in summary["results"]:
                if row["key"] in ("final-initial-01", "final-winner-01"):
                    row["success"] = False
            persist(sum_path, summary)
            jpath = paths["campaign"] / "journal.jsonl"
            state = json.loads(jpath.read_text(encoding="utf-8").splitlines()[-1])["state"]
            for k in ("final-initial-01", "final-winner-01"):
                state["lanes"][0]["final_results"][k]["success"] = False
            jpath.unlink()
            Journal(paths["campaign"]).commit(state, "inert_raid_update")

            report = analyzer.analyze_campaign(paths["campaign"])
            self.assertTrue(report["trustworthy"], report["issues"])
            mb = report["lanes"][0]["finals"]["mission_breakdown"]
            self.assertEqual(mb["raid"]["n"], 2)
            self.assertEqual(mb["raid"]["initial_success"], 0)
            self.assertEqual(mb["raid"]["winner_success"], 1)
            self.assertEqual(mb["raid"]["inert_cases"], 1)
            self.assertEqual(mb["raid"]["initial_losses"], 2)
            self.assertEqual(mb["raid"]["winner_losses"], 1)
            self.assertAlmostEqual(mb["raid"]["initial_lost_metal"], 500.0)
            self.assertAlmostEqual(mb["raid"]["winner_lost_metal"], 200.0)
            self.assertAlmostEqual(mb["raid"]["mean_score_delta"], 1.75, places=6)

            self.assertEqual(mb["defend"]["n"], 1)
            self.assertEqual(mb["defend"]["initial_success"], 1)
            self.assertEqual(mb["defend"]["winner_success"], 0)
            self.assertAlmostEqual(mb["defend"]["initial_lost_metal"], 120.0)
            self.assertAlmostEqual(mb["defend"]["winner_lost_metal"], 0.0)

            md = analyzer.format_markdown(report)
            self.assertIn("Mission breakdown:", md)
            self.assertIn("inert=1", md)


if __name__ == "__main__":
    unittest.main()
