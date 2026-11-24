#!/usr/bin/env python3
"""ACH-1311: tests for the offline archive re-evaluation runner.

Temporary folders and a fake evaluation runner only. No trainer, Cargo, native episode, campaign package or
``runs/`` folder is touched; the injected runner stands in for ``--pipeline-job`` evaluate.
"""
from __future__ import annotations

import contextlib
import hashlib
import io
import json
import math
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

TOOLS_DIR = Path(__file__).resolve().parent
if str(TOOLS_DIR) not in sys.path:
    sys.path.insert(0, str(TOOLS_DIR))

import reevaluate_archive_stratified as rev

WINDOWS_ONLY = unittest.skipUnless(sys.platform == "win32", "report_output publication is Windows-only")
MISSIONS = ("raid", "defend")
TERRAINS = ("flat", "ridge", "choke")


def sha(path) -> str:
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


def strict_loads(text: str):
    def refuse(token):
        raise ValueError(f"non-strict JSON constant {token}")
    return json.loads(text, parse_constant=refuse)


class Fixture:
    """A synthetic lane archive, initial actor and 12-case stratified panel (2 per stratum)."""

    def __init__(self, root: Path, iterations=(10, 20, 30)):
        self.root = Path(root)
        self.campaign = self.root / "campaign"
        self.lane = self.campaign / "lanes" / "lane-01"
        self.archive = self.lane / "actor-archive"
        self.archive.mkdir(parents=True)
        (self.campaign / "resilient-manifest.json").write_text(json.dumps({"lanes": []}), encoding="utf-8")
        self.initial = self.lane / "initial-actor.json"
        self.initial.write_text(json.dumps({"parameters": [0.0]}), encoding="utf-8")
        for number in iterations:
            (self.archive / f"iteration-{number:06d}.json").write_text(
                json.dumps({"parameters": [float(number)]}), encoding="utf-8")
        (self.archive / "notes.txt").write_text("not a candidate", encoding="utf-8")
        self.panel_dir = self.root / "panel"
        (self.panel_dir / "scenarios").mkdir(parents=True)
        self.trainer = self.root / "frozen" / "trainer.exe"
        self.trainer.parent.mkdir()
        self.trainer.write_text("not executed", encoding="utf-8")
        self.cases = []
        seed = 1000
        for mission in MISSIONS:
            for terrain in TERRAINS:
                for k in range(2):
                    case = f"{mission}-{terrain}-{k}"
                    scenario = self.panel_dir / "scenarios" / f"{case}.json"
                    scenario.write_text(json.dumps({"case": case, "seed": seed}), encoding="utf-8")
                    self.cases.append({"case": case, "path": f"scenarios/{case}.json", "seed": seed,
                                       "mission": mission, "terrain": terrain, "sha256": sha(scenario)})
                    seed += 1
        self.panel = self.panel_dir / "panel.json"
        self.write_panel()
        self.out = self.root / "reeval-out"

    def write_panel(self, cases=None, **extra):
        data = {"format": rev.PANEL_FORMAT, "schema_version": 1, "panel_id": "fresh-A",
                "cases": self.cases if cases is None else cases}
        data.update(extra)
        self.panel.write_text(json.dumps(data), encoding="utf-8")

    def argv(self, *flags, out=None):
        base = ["--panel", str(self.panel), "--initial-actor", str(self.initial),
                "--archive-dir", str(self.archive), "--out", str(out or self.out)]
        return [*base, *flags]

    def source_digest(self):
        return {str(p): sha(p) for p in sorted(self.campaign.rglob("*")) if p.is_file()}


def scripted(table):
    """Fake ``--pipeline-job evaluate``: reads the job like the native tool, writes result.json from ``table``."""
    calls = []

    def runner(argv, timeout):
        calls.append(list(argv))
        job = json.loads(Path(argv[argv.index("--pipeline-job") + 1]).read_text(encoding="utf-8"))
        out = Path(argv[argv.index("--out") + 1])
        policy = Path(job["policy"]).stem
        policy = "initial" if policy == "initial-actor" else policy
        case = Path(job["scenario"]).stem
        row = table(policy, case)
        if row == "crash":
            return 3
        result = {"operation": "evaluate", "outcome_valid": True, "resource_valid": True,
                  "policy_sha256": sha(job["policy"]), "seed": job["seed"], "side": job["side"],
                  "requested_mission": case.split("-")[0], "reward_profile": job["reward_profile"],
                  "score": row["score"], "success": row["success"],
                  "bundle_inputs": [{"role": "pipeline_scenario", "sha256": sha(job["scenario"])}],
                  "outcome": {"mission": case.split("-")[0], "losses": row.get("losses", 2),
                              "raid_target_damage_fraction": row.get("damage", 0.3), "lost_metal": 10.0}}
        result.update(row.get("override", {}))
        out.mkdir()
        (out / "result.json").write_text(json.dumps(result), encoding="utf-8")
        return 0

    runner.calls = calls
    return runner


ORDER = [f"{m}-{t}-{k}" for m in MISSIONS for t in TERRAINS for k in range(2)]
ORDER.sort()


def baseline(case):
    raid = case.startswith("raid")
    if case == "raid-flat-0":
        return {"score": 100.0, "success": True}
    if case == "raid-ridge-1":  # inert raid: no losses, no target damage, no success
        return {"score": 100.0, "success": False, "losses": 0, "damage": 0.0}
    return {"score": 100.0, "success": not raid}


def standard_table(policy, case):
    base = baseline(case)
    idx = ORDER.index(case)
    if policy == "initial":
        return base
    row = dict(base)
    if policy == "iteration-000010":  # steady small consistent gain
        row["score"] = 110.0 + (1.0 if idx % 2 == 0 else -1.0)
    elif policy == "iteration-000020":  # one spike case, otherwise unchanged
        row["score"] = 200.0 if case == "defend-flat-0" else 100.0
    elif policy == "iteration-000030":  # steady gain but loses the one raid win
        row["score"] = 110.0 + (1.0 if idx % 2 == 0 else -1.0)
        if case == "raid-flat-0":
            row["success"] = False
    return row


class PanelManifestTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.fx = Fixture(Path(self.tmp.name))

    def problems(self):
        with self.assertRaises(rev.ReevaluationError) as ctx:
            rev.load_panel_manifest(self.fx.panel)
        return " | ".join(ctx.exception.problems)

    def test_valid_panel_counts_every_stratum_and_resolves_relative_paths(self):
        panel = rev.load_panel_manifest(self.fx.panel)
        self.assertEqual(len(panel["cases"]), 12)
        self.assertTrue(panel["balanced"])
        self.assertEqual(set(panel["cell_counts"].values()), {2})
        self.assertTrue(Path(panel["cases"][0]["scenario"]).is_absolute())
        self.assertEqual(panel["manifest_sha256"], sha(self.fx.panel))

    def test_missing_stratum_is_refused(self):
        self.fx.write_panel([c for c in self.fx.cases if not (c["mission"] == "defend" and c["terrain"] == "choke")])
        self.assertIn("every stratum needs at least one case", self.problems())

    def test_bad_values_duplicates_and_hash_mismatch_are_all_reported(self):
        cases = [dict(c) for c in self.fx.cases]
        cases[0]["mission"] = "scout"
        cases[1]["terrain"] = "swamp"
        cases[2]["case"] = cases[3]["case"]
        cases[4]["sha256"] = "0" * 64
        cases[5]["path"] = "scenarios/missing.json"
        cases[6]["seed"] = -1
        self.fx.write_panel(cases)
        text = self.problems()
        for needle in ("mission must be one of", "terrain must be one of", "duplicate case id",
                       "does not match the manifest", "scenario file not found", "seed must be"):
            self.assertIn(needle, text)

    def test_same_scenario_bytes_and_seed_twice_is_refused(self):
        cases = [dict(c) for c in self.fx.cases]
        cases[1] = dict(cases[0], case="copy-of-first")
        self.fx.write_panel(cases)
        self.assertIn("same scenario bytes and seed", self.problems())

    def test_wrong_format_is_refused(self):
        self.fx.write_panel(format="other")
        self.assertIn("format", self.problems())


class CandidateTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.fx = Fixture(Path(self.tmp.name), iterations=(5, 10, 100, 15))

    def test_archive_sorted_by_iteration_and_ignores_other_files(self):
        names = [c["name"] for c in rev.discover_candidates(self.fx.archive)]
        self.assertEqual(names, ["iteration-000005", "iteration-000010", "iteration-000015", "iteration-000100"])

    def test_every_and_limit_filter_candidates(self):
        names = [c["name"] for c in rev.discover_candidates(self.fx.archive, every=10)]
        self.assertEqual(names, ["iteration-000010", "iteration-000100"])
        names = [c["name"] for c in rev.discover_candidates(self.fx.archive, limit=2)]
        self.assertEqual(names, ["iteration-000005", "iteration-000010"])

    def test_explicit_candidates_and_name_collisions(self):
        extra = self.fx.root / "extra.json"
        extra.write_text("{}", encoding="utf-8")
        names = [c["name"] for c in rev.discover_candidates(None, [extra])]
        self.assertEqual(names, ["extra"])
        with self.assertRaises(rev.ReevaluationError):
            rev.discover_candidates(None, [extra, extra])
        clash = self.fx.root / "initial.json"
        clash.write_text("{}", encoding="utf-8")
        with self.assertRaises(rev.ReevaluationError):
            rev.discover_candidates(None, [clash])

    def test_empty_and_unreadable_sources_are_refused(self):
        empty = self.fx.root / "empty-archive"
        empty.mkdir()
        with self.assertRaises(rev.ReevaluationError):
            rev.discover_candidates(empty)
        with self.assertRaises(rev.ReevaluationError):
            rev.discover_candidates(self.fx.root / "no-such-dir")
        bad = self.fx.root / "bad.json"
        bad.write_text("not json", encoding="utf-8")
        with self.assertRaises(rev.ReevaluationError):
            rev.discover_candidates(None, [bad])


class DryRunTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.fx = Fixture(Path(self.tmp.name))

    def main(self, *flags, runner=None, out=None):
        stdout, stderr = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(stdout), contextlib.redirect_stderr(stderr):
            code = rev.main(self.fx.argv(*flags, out=out), runner=runner)
        return code, stdout.getvalue(), stderr.getvalue()

    def test_dry_run_plans_runs_nothing_and_writes_nothing(self):
        def forbidden(argv, timeout):
            raise AssertionError("dry-run must not launch anything")

        before = self.fx.source_digest()
        code, out, err = self.main("--dry-run", runner=forbidden)
        self.assertEqual((code, err), (0, ""))
        self.assertIn("4 policies x 12 cases = 48 episodes", out)
        self.assertIn("promotion=False", out)
        self.assertFalse(self.fx.out.exists())
        self.assertEqual(before, self.fx.source_digest())

    def test_dry_run_json_plan_shape(self):
        code, out, _ = self.main("--dry-run", "--json", "--trainer", str(self.fx.trainer))
        self.assertEqual(code, 0)
        plan = strict_loads(out)
        self.assertEqual(plan["mode"], "dry-run")
        self.assertEqual(plan["accounting"], {"policies": 4, "cases": 12, "episodes": 48})
        self.assertEqual([c["name"] for c in plan["candidates"]],
                         ["iteration-000010", "iteration-000020", "iteration-000030"])
        first = plan["episodes"][0]
        self.assertEqual(first["policy"], "initial")
        self.assertEqual(first["job"]["operation"], "evaluate")
        self.assertEqual(first["job"]["reward_profile"], "resource_value_v1")
        self.assertEqual(first["argv"][1:3], ["--pipeline-job", first["job_path"]])
        self.assertEqual(Path(first["result_dir"]).parent, self.fx.out / "results")
        keys = [e["key"] for e in plan["episodes"]]
        self.assertEqual(len(keys), len(set(keys)))
        # case-major: all four policies meet a case before the next case starts
        self.assertEqual({e["case"] for e in plan["episodes"][:4]}, {plan["episodes"][0]["case"]})
        self.assertEqual(len(plan["plan_sha256"]), 64)
        self.assertFalse(self.fx.out.exists())

    def test_plan_hash_is_reproducible(self):
        _, first, _ = self.main("--dry-run", "--json")
        _, second, _ = self.main("--dry-run", "--json")
        self.assertEqual(strict_loads(first)["plan_sha256"], strict_loads(second)["plan_sha256"])

    def test_mode_is_required_and_exclusive(self):
        for flags in ([], ["--dry-run", "--execute"]):
            with contextlib.redirect_stderr(io.StringIO()), self.assertRaises(SystemExit):
                rev.main(self.fx.argv(*flags))

    def test_identical_actor_bytes_are_warned(self):
        (self.fx.archive / "iteration-000020.json").write_bytes(self.fx.initial.read_bytes())
        _, out, _ = self.main("--dry-run", "--json")
        self.assertTrue(any("identical actor bytes" in w for w in strict_loads(out)["warnings"]))

    def test_existing_output_directory_is_refused(self):
        self.fx.out.mkdir()
        code, _, err = self.main("--dry-run")
        self.assertEqual(code, 1)
        self.assertIn("brand new", err)

    def test_output_inside_archive_lane_or_campaign_is_refused(self):
        for inside in (self.fx.archive / "reeval", self.fx.lane / "reeval", self.fx.campaign / "deep" / "reeval"):
            code, _, err = self.main("--dry-run", out=inside)
            self.assertEqual(code, 1, str(inside))
            self.assertTrue("inside" in err or "source" in err, err)
            self.assertFalse(inside.exists())

    def test_output_above_source_evidence_is_refused(self):
        code, _, err = self.main("--dry-run", out=self.fx.root)
        self.assertEqual(code, 1)

    def test_explicit_campaign_dir_and_protect_are_enforced(self):
        guarded = self.fx.root / "guarded"
        guarded.mkdir()
        code, _, err = self.main("--dry-run", "--protect", str(guarded), out=guarded / "reeval")
        self.assertEqual(code, 1)
        self.assertIn("source package", err)

    def test_execute_guards_before_anything_runs(self):
        def forbidden(argv, timeout):
            raise AssertionError("must not launch")

        for flags, needle in ((["--execute"], "--trainer"),
                              (["--execute", "--trainer", str(self.fx.trainer)], "--max-episodes"),
                              (["--execute", "--trainer", str(self.fx.trainer), "--max-episodes", "47"], "above --max-episodes"),
                              (["--execute", "--trainer", str(self.fx.root / "missing.exe"), "--max-episodes", "99"],
                               "trainer executable not found")):
            code, _, err = self.main(*flags, runner=forbidden)
            self.assertEqual(code, 1, flags)
            self.assertIn(needle, err)
            self.assertFalse(self.fx.out.exists())


@WINDOWS_ONLY
class ExecuteTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.fx = Fixture(Path(self.tmp.name))

    def execute(self, table, *flags):
        runner = scripted(table)
        stdout, stderr = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(stdout), contextlib.redirect_stderr(stderr):
            code = rev.main(self.fx.argv("--execute", "--trainer", str(self.fx.trainer), "--max-episodes", "48", *flags),
                            runner=runner)
        return code, runner, stdout.getvalue(), stderr.getvalue()

    def report(self):
        return strict_loads((self.fx.out / "report.json").read_text(encoding="utf-8"))

    def test_complete_run_scores_every_candidate_and_never_promotes(self):
        before = self.fx.source_digest()
        code, runner, out, err = self.execute(standard_table)
        self.assertEqual((code, err), (0, ""), out)
        self.assertEqual(len(runner.calls), 48)
        report = self.report()
        self.assertEqual(report["status"], "complete")
        self.assertIs(report["promotion"], False)
        self.assertIs(report["r1_verdict"]["promotion"], False)
        self.assertEqual(report["accounting"]["episodes_completed"], 48)

        steady = report["candidates"]["iteration-000010"]
        self.assertAlmostEqual(steady["mean_delta"], 10.0)
        expected_se = math.sqrt(12 / 11) / math.sqrt(12)
        self.assertAlmostEqual(steady["se_delta"], expected_se)
        self.assertAlmostEqual(steady["z_stat"], 10.0 / expected_se)
        self.assertEqual((steady["raid_net_wins"], steady["defend_net_wins"]), (0, 0))
        self.assertIs(steady["panel_rule_passed"], True)
        self.assertEqual(steady["iteration"], 10)

        spike = report["candidates"]["iteration-000020"]
        self.assertAlmostEqual(spike["mean_delta"], 100.0 / 12)
        self.assertLess(spike["z_stat"], 2.87)
        self.assertIs(spike["panel_rule_passed"], False)
        self.assertIn("below_se_z_floor", spike["rejection_reasons"])

        raid_loser = report["candidates"]["iteration-000030"]
        self.assertEqual(raid_loser["raid_net_wins"], -1)
        self.assertIn("raid_net_wins_negative", raid_loser["rejection_reasons"])
        self.assertIs(raid_loser["panel_rule_passed"], False)

        verdict = report["r1_verdict"]
        self.assertEqual(verdict["selected_by_panel_rule"], "iteration-000010")
        self.assertIs(verdict["panel_rule_passed"], True)
        self.assertNotIn("promoted", verdict)
        self.assertEqual(before, self.fx.source_digest())

    def test_stratum_breakdown_and_inert_cases(self):
        self.execute(standard_table)
        strata = self.report()["candidates"]["iteration-000010"]["strata"]
        self.assertEqual(set(strata["by_mission"]), {"raid", "defend"})
        self.assertEqual(set(strata["by_terrain"]), {"flat", "ridge", "choke"})
        self.assertEqual(len(strata["by_cell"]), 6)
        for cell in strata["by_cell"].values():
            self.assertEqual(cell["n"], 2)
        # raid-ridge-1 fails with zero losses and zero target damage under both policies
        self.assertEqual(strata["by_mission"]["raid"]["inert_cases"], 1)
        self.assertEqual(strata["by_cell"]["raid/ridge"]["inert_cases"], 1)
        self.assertEqual(strata["by_terrain"]["ridge"]["inert_cases"], 1)
        self.assertEqual(strata["by_cell"]["raid/flat"]["inert_cases"], 0)
        self.assertEqual(strata["by_mission"]["defend"]["inert_cases"], 0)
        self.assertEqual(strata["by_mission"]["raid"]["by_mission"]["raid"]["n"], 6)
        self.assertEqual(strata["by_mission"]["raid"]["initial_success"], 1)
        self.assertIn("candidate_success", strata["by_mission"]["raid"])
        self.assertNotIn("winner_success", json.dumps(strata))

    def test_written_files_and_requests(self):
        self.execute(standard_table)
        for name in ("plan.json", "report.json", "report.md"):
            self.assertTrue((self.fx.out / name).is_file(), name)
        jobs = sorted((self.fx.out / "jobs").glob("*.json"))
        self.assertEqual(len(jobs), 48)
        job = json.loads(jobs[0].read_text(encoding="utf-8"))
        self.assertEqual(set(job), {"schema_version", "operation", "policy", "scenario", "seed", "side", "reward_profile"})
        self.assertEqual(len(list((self.fx.out / "results").iterdir())), 48)
        self.assertIn("promotion: **False**".lower(), (self.fx.out / "report.md").read_text(encoding="utf-8").lower())

    def test_zero_variance_gain_emits_strict_json(self):
        def table(policy, case):
            row = baseline(case)
            if policy != "initial":
                row["score"] += 5.0
            return row

        code, *_ = self.execute(table)
        self.assertEqual(code, 0)
        steady = self.report()["candidates"]["iteration-000010"]
        self.assertEqual(steady["z_stat"], "inf")
        self.assertIs(steady["panel_rule_passed"], True)
        self.assertIs(self.report()["promotion"], False)

    def test_trainer_failure_stops_with_incomplete_report_and_no_verdict(self):
        def table(policy, case):
            if policy == "iteration-000020" and case == "defend-choke-0":
                return "crash"
            return standard_table(policy, case)

        code, runner, out, _ = self.execute(table)
        self.assertEqual(code, 2)
        report = self.report()
        self.assertEqual(report["status"], "incomplete")
        self.assertIsNone(report["r1_verdict"])
        self.assertEqual(report["candidates"], {})
        self.assertIs(report["promotion"], False)
        self.assertTrue(any("exited with code 3" in p for p in report["problems"]))
        self.assertLess(len(runner.calls), 48)
        self.assertEqual(report["accounting"]["episodes_completed"], len(runner.calls) - 1)
        self.assertIn("incomplete", out)

    def test_mismatched_or_invalid_results_are_rejected(self):
        cases = {
            "policy hash": {"policy_sha256": "f" * 64},
            "seed": {"seed": 99999},
            "invalid outcome": {"outcome_valid": False},
            "score": {"score": float("nan")},
            "scenario": {"bundle_inputs": []},
        }
        for label, override in cases.items():
            with self.subTest(label):
                with tempfile.TemporaryDirectory() as tmp:
                    fx = Fixture(Path(tmp))

                    def table(policy, case, override=override):
                        row = dict(standard_table(policy, case))
                        if policy == "initial" and case == ORDER[0]:
                            row["override"] = override
                        return row

                    runner = scripted(table)
                    with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
                        code = rev.main(fx.argv("--execute", "--trainer", str(fx.trainer), "--max-episodes", "48",
                                                "--max-candidates", "1"),
                                        runner=runner)
                    self.assertEqual(code, 2)
                    report = strict_loads((fx.out / "report.json").read_text(encoding="utf-8"))
                    self.assertEqual(report["status"], "incomplete")
                    self.assertEqual(len(runner.calls), 1)

    def test_conflicting_result_mission_is_rejected(self):
        def table(policy, case):
            row = dict(standard_table(policy, case))
            if policy == "initial" and case == "raid-flat-0":
                row["override"] = {"outcome": {"mission": "defend"}}
            return row

        code, *_ = self.execute(table)
        self.assertEqual(code, 2)
        self.assertTrue(any("differs from panel mission" in p for p in self.report()["problems"]))

    def test_second_run_into_same_output_is_refused(self):
        self.assertEqual(self.execute(standard_table)[0], 0)
        before = (self.fx.out / "report.json").read_bytes()
        code, runner, _, err = self.execute(standard_table)
        self.assertEqual(code, 1)
        self.assertEqual(runner.calls, [])
        self.assertIn("brand new", err)
        self.assertEqual(before, (self.fx.out / "report.json").read_bytes())


class ReceiptIdentityTests(unittest.TestCase):
    def test_canonical_receipt_must_match_mission_and_reward_even_without_outcome_mission(self):
        expected = {"policy_sha256": "a" * 64, "scenario_sha256": "b" * 64, "seed": 17, "side": 0}
        episode = {"expected": expected, "mission": "raid", "job": {"reward_profile": "resource_value_v1"}}
        receipt = {"operation": "evaluate", "outcome_valid": True, "resource_valid": True,
                   "policy_sha256": expected["policy_sha256"], "seed": 17, "side": 0,
                   "bundle_inputs": [{"role": "pipeline_scenario", "sha256": expected["scenario_sha256"]}],
                   "requested_mission": "raid", "reward_profile": "resource_value_v1",
                   "score": 5, "success": True, "outcome": {"losses": 0}}
        self.assertEqual(rev.validate_result(receipt, episode), {"score": 5.0, "success": True})
        for field, wrong in (("requested_mission", "defend"), ("reward_profile", "legacy")):
            for supplied in (None, wrong):
                with self.subTest(field=field, supplied=supplied):
                    invalid = dict(receipt)
                    if supplied is None:
                        invalid.pop(field)
                    else:
                        invalid[field] = supplied
                    with self.assertRaisesRegex(ValueError, field):
                        rev.validate_result(invalid, episode)


class RunnerTests(unittest.TestCase):
    def test_default_runner_maps_exit_timeout_and_os_errors(self):
        with mock.patch.object(rev.subprocess, "run", return_value=mock.Mock(returncode=0)) as run:
            self.assertEqual(rev.default_runner(["x"], 5.0), 0)
            self.assertEqual(run.call_args.kwargs["timeout"], 5.0)
            self.assertEqual(run.call_args.kwargs["stdin"], subprocess.DEVNULL)
        with mock.patch.object(rev.subprocess, "run", side_effect=subprocess.TimeoutExpired("x", 1)):
            self.assertEqual(rev.default_runner(["x"], 1.0), -9)
        with mock.patch.object(rev.subprocess, "run", side_effect=OSError("nope")):
            self.assertEqual(rev.default_runner(["x"], 1.0), -1)

    def test_json_safe_replaces_non_finite_numbers(self):
        safe = rev.json_safe({"a": float("inf"), "b": [float("-inf"), float("nan"), 1.5]})
        self.assertEqual(safe, {"a": "inf", "b": ["-inf", "nan", 1.5]})
        json.dumps(safe, allow_nan=False)


if __name__ == "__main__":
    unittest.main()
