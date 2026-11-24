"""Tiny-fixture tests for tools/watch-safe-tempo.py; no MiniBAR, Cargo or training.

Run: python -I -m unittest discover -s tools -p "test_watch_safe_tempo.py" -v
"""
import contextlib
import importlib.util
import io
import json
from pathlib import Path
import tempfile
import unittest

TOOL = Path(__file__).with_name("watch-safe-tempo.py")
spec = importlib.util.spec_from_file_location("watch_safe_tempo", TOOL)
watcher = importlib.util.module_from_spec(spec)
spec.loader.exec_module(watcher)

CASES, POP = 4, 3          # 2 train x 1 seed + 1 dev x 2 seeds
PER_GEN = (POP + 1) * CASES  # 16 episodes per generation
BASE = 1000


def key(timing, violations=0, excess=0, casualty=0):
    return {"case_violations": violations, "excess_loss_units": excess,
            "casualty_violating_cases": casualty, "timing_ticks": timing}


def progress(generation, target=4, safe_timing=940, safe_generation=1, center=None, **extra):
    value = {
        "mode": "safe_tempo_v1", "generation": generation, "base_tick_sum": BASE,
        "reference_episodes": CASES,
        "config": {"generations": target, "population": POP, "sigma": 0.01, "learning_rate": 0.003,
                   "hidden": 8, "seed": 5, "workers": 2, "train": ["a", "b"], "seeds": [7],
                   "development": ["c"], "development_seeds": [31, 43]},
        "safe_key": key(safe_timing), "safe_generation": safe_generation,
        "last_center_key": center or key(BASE + 3),
        "last_population_keys": [key(990), key(950, 1, 2, 1), key(960)],
        "completed_episodes": CASES + generation * PER_GEN,
        "native_ticks": 1000 + 500 * generation,
        "candidate_evaluations": generation * POP, "center_evaluations": generation,
        "raw_development_best_score": 1234.5, "raw_development_best_generation": 2,
        "raw_development_best_usage": "diagnostic only",
        "data_usage": "train and development are optimization/regression data; no held-out validation",
    }
    value.update(extra)
    return value


def write_run(folder, generation, **kwargs):
    folder = Path(folder)
    folder.mkdir(parents=True, exist_ok=True)
    (folder / "safe-tempo-progress.json").write_text(json.dumps(progress(generation, **kwargs)))
    (folder / "safe-tempo-checkpoint.json").write_text(
        json.dumps({"es": {"generation": generation}, **progress(generation, **kwargs)}))
    (folder / "safe-tempo-history.jsonl").write_text(
        "".join(json.dumps(progress(g, **kwargs)) + "\n" for g in range(1, generation + 1)))
    return folder


def snapshot(folder, **kwargs):
    snap = watcher.load_snapshot(watcher.locate(folder))
    return snap, watcher.render(snap, **kwargs)


class SnapshotTests(unittest.TestCase):
    def test_research_run_never_recommends_artifact_for_use(self):
        with tempfile.TemporaryDirectory() as tmp:
            write_run(tmp, 1, research_only=True)
            snap, text = snapshot(tmp)
            self.assertTrue(snap["research_only"])
            self.assertIn("Research-only run", text)
            self.assertIn("not qualified for deployment", text)
            self.assertNotIn("Use safe-policy.json", text)

    def test_safe_search_work_has_no_extra_center_evaluation(self):
        for mode in ("adaptive", "fixed_center"):
            with self.subTest(mode=mode), tempfile.TemporaryDirectory() as tmp:
                row = progress(3, completed_episodes=CASES + 3 * POP * CASES, center_evaluations=0)
                row["config"]["safe_search"] = {"mode": mode}
                write_run(tmp, 3)
                Path(tmp, watcher.PROGRESS).write_text(json.dumps(row))
                snap, text = snapshot(tmp)
                self.assertEqual(snap["per_generation_episodes"], POP * CASES)
                self.assertEqual(snap["expected_episodes"], 40)
                self.assertIn("feasible incumbent search (%s)" % mode, text)
                self.assertIn("3 population + 0 center", text)
                self.assertNotIn("WARNING:", text)

    def test_seed_overrides_match_canonical_windows_paths_without_false_warning(self):
        with tempfile.TemporaryDirectory() as tmp:
            row = progress(1, reference_episodes=6, completed_episodes=30)
            row["config"]["train"] = [r"\\?\D:\ACH\train\a.json", r"D:\ACH\train\b.json"]
            row["config"]["scenario_seed_overrides"] = {"d:/ach/train/../train/a.json": [7, 9, 11]}
            write_run(tmp, 1)
            Path(tmp, watcher.PROGRESS).write_text(json.dumps(row))
            snap, text = snapshot(tmp)
            self.assertEqual(snap["cases"], 6)
            self.assertNotIn("config implies", text)

    def test_bootstrap_reports_violations_without_feasible_artifact_claim(self):
        with tempfile.TemporaryDirectory() as tmp:
            row = progress(2, safe_key=key(930, violations=2, excess=3, casualty=1), has_feasible_incumbent=False)
            row["config"]["allow_infeasible_reference"] = True
            write_run(tmp, 2)
            Path(tmp, watcher.PROGRESS).write_text(json.dumps(row))
            snap, text = snapshot(tmp)
            self.assertFalse(snap["has_feasible_incumbent"])
            self.assertIn("No feasible policy yet / bootstrap", text)
            self.assertIn("case violations 2, excess loss units 3, casualty-violating cases 1", text)
            self.assertNotIn("artifact contract is violated", text)
            self.assertNotIn("Use safe-policy.json", text)
            self.assertIn("NOT ASSESSED", text)

    def test_reference_guard_count_uses_reference_preserving_wording(self):
        with tempfile.TemporaryDirectory() as tmp:
            row = progress(2, last_reference_guarded_proposals=1)
            row["config"]["safe_search"] = {"mode": "adaptive", "bootstrap_preserve_reference": True}
            write_run(tmp, 2)
            Path(tmp, watcher.PROGRESS).write_text(json.dumps(row))
            snap, text = snapshot(tmp)
        self.assertEqual(snap["last_reference_guarded_proposals"], 1)
        self.assertIn("last population under reference guard: 1/3 reference-preserving proposals", text)
        self.assertIn("existing per-case casualty caps and already-qualified cases retained; unresolved goals may remain", text)
        self.assertIn("last population: 2/3 candidates fully feasible", text)

    def test_legacy_progress_keeps_reference_guard_display_absent(self):
        with tempfile.TemporaryDirectory() as tmp:
            write_run(tmp, 2)
            snap, text = snapshot(tmp)
        self.assertNotIn("last_reference_guarded_proposals", snap)
        self.assertNotIn("reference-preserving proposals", text)

    def test_invalid_reference_guard_count_is_warned_and_omitted(self):
        with tempfile.TemporaryDirectory() as tmp:
            row = progress(2, last_reference_guarded_proposals=POP + 1)
            write_run(tmp, 2)
            Path(tmp, watcher.PROGRESS).write_text(json.dumps(row))
            snap, text = snapshot(tmp)
        self.assertNotIn("last_reference_guarded_proposals", snap)
        self.assertIn("WARNING: invalid last_reference_guarded_proposals", text)

    def test_search_checkpoint_fallback_reads_search_generation_not_stale_es(self):
        with tempfile.TemporaryDirectory() as tmp:
            row = progress(3, completed_episodes=40, center_evaluations=0,
                           last_reference_guarded_proposals=2)
            row["config"]["safe_search"] = {"mode": "adaptive"}
            row["es"] = {"generation": 0}
            row["search_state"] = {"generation": 3}
            Path(tmp, watcher.CHECKPOINT).write_text(json.dumps(row))
            snap, text = snapshot(tmp)
            self.assertEqual(snap["generation"], 3)
            self.assertEqual(snap["expected_episodes"], 40)
            self.assertEqual(snap["last_reference_guarded_proposals"], 2)
            self.assertIn("2/3 reference-preserving proposals", text)
            self.assertNotIn("WARNING:", text)

    def test_unbounded_baseline_does_not_invent_speed_improvement(self):
        with tempfile.TemporaryDirectory() as tmp:
            write_run(tmp, 1, base_tick_sum=watcher.U64_MAX)
            _, text = snapshot(tmp)
            self.assertIn("unbounded (invalid clock sentinel)", text)
            self.assertNotIn("% faster", text)
            self.assertNotIn("vs baseline)", text)

    def test_completed_chunk_snapshot_is_not_campaign_or_success(self):
        with tempfile.TemporaryDirectory() as tmp:
            folder = write_run(Path(tmp) / "training" / "safe_tempo", 4)
            snap, text = snapshot(Path(tmp), campaign=128, chunk_size=32)  # run dir, nested lookup
        self.assertEqual(snap["status"], "ok")
        self.assertIn("Generation: 4 / 4 current-run target (100.0%)", text)
        self.assertIn("CHUNK target is reached", text)
        self.assertIn("not process exit, campaign completion, success or policy qualification", text)
        self.assertIn("generation 4 / 128; 124 generation(s) remain", text)
        self.assertIn("baseline 1,000 -> best eligible 940 (60 ticks fewer, 6.00% faster)", text)
        self.assertIn("Safe incumbent: generation 1, feasible", text)
        self.assertIn("case violations 0, excess loss units 0, casualty-violating cases 0 (feasible)", text)
        self.assertIn("last population: 2/3 candidates fully feasible", text)
        self.assertIn("native ES with constraint-ranked ordinal fitness, mode safe_tempo_v1", text)
        self.assertNotIn("ETA to current chunk target", text)
        self.assertNotIn("Traceback", text)
        self.assertIn("NOT ASSESSED", text)

    def test_work_count_derivation_and_mismatch_warning(self):
        with tempfile.TemporaryDirectory() as tmp:
            write_run(tmp, 3)
            snap, text = snapshot(tmp)
            self.assertEqual(snap["per_generation_episodes"], 16)
            self.assertEqual(snap["expected_episodes"], 4 + 3 * 16)
            self.assertEqual(snap["remaining_episodes"], 1 * 16)
            self.assertIn("4 reference episode(s) once + 3 generation(s) x (3 population + 1 center) x 4 cases = 52 expected; counted matches", text)
            self.assertNotIn("WARNING: counted", text)
            bad = progress(3, completed_episodes=51)
            (Path(tmp) / "safe-tempo-progress.json").write_text(json.dumps(bad))
            _, text = snapshot(tmp)
            self.assertIn("WARNING: counted episodes 51 != expected 52", text)
            self.assertIn("COUNTED DIFFERS", text)

    def test_reached_generation_without_supervisor_is_not_exit_evidence(self):
        with tempfile.TemporaryDirectory() as tmp:
            write_run(tmp, 4)
            supervisor = Path(tmp) / "supervisor"
            supervisor.mkdir()
            _, text = snapshot(tmp, supervisor=watcher.read_supervisor(supervisor))
        self.assertIn("exit: NOT RECORDED", text)
        self.assertIn("Absence is not an exit and not success", text)

    def test_raw_development_best_is_labelled_diagnostic_and_unsafe(self):
        with tempfile.TemporaryDirectory() as tmp:
            write_run(tmp, 2)
            _, text = snapshot(tmp)
        line = next(l for l in text.splitlines() if l.startswith("Raw development best"))
        self.assertIn("DIAGNOSTIC ONLY", line)
        self.assertIn("possibly UNSAFE", line)
        self.assertIn("score 1234.500000 at generation 2", line)

    def test_infeasible_center_and_safe_key_are_reported(self):
        with tempfile.TemporaryDirectory() as tmp:
            write_run(tmp, 2, center=key(900, violations=2, excess=3, casualty=1))
            _, text = snapshot(tmp)
        self.assertIn("case violations 2, excess loss units 3, casualty-violating cases 1 (NOT feasible)", text)


class PartialInputTests(unittest.TestCase):
    def test_missing_directory_and_empty_directory_are_pending(self):
        with tempfile.TemporaryDirectory() as tmp:
            snap, text = snapshot(Path(tmp) / "absent")
            self.assertEqual(snap["status"], "pending")
            self.assertIn("PENDING", text)
            empty = Path(tmp) / "empty"
            empty.mkdir()
            self.assertEqual(watcher.load_snapshot(watcher.locate(empty))["status"], "pending")

    def test_partial_and_malformed_progress_fall_back_without_traceback(self):
        with tempfile.TemporaryDirectory() as tmp:
            write_run(tmp, 3)
            (Path(tmp) / "safe-tempo-progress.json").write_text('{"generation": 3, "conf')  # torn
            snap, text = snapshot(tmp)
            self.assertEqual(snap["status"], "ok")  # checkpoint carries the same record
            self.assertIn("progress file unavailable; showing safe-tempo-checkpoint.json", text)
            self.assertIn("safe-tempo-progress.json: malformed JSON", text)
            (Path(tmp) / "safe-tempo-checkpoint.json").write_text("")
            (Path(tmp) / "safe-tempo-history.jsonl").write_text(
                json.dumps(progress(2)) + "\n" + '{"generation": 3, "comp')
            snap, text = snapshot(tmp)
            self.assertEqual(snap["generation"], 2)  # last intact history line
            self.assertIn("1 unreadable history line(s) skipped", text)
            self.assertIn("empty (partial write?)", text)

    def test_only_unreadable_files_is_error_and_missing_fields_are_named(self):
        with tempfile.TemporaryDirectory() as tmp:
            Path(tmp, "safe-tempo-progress.json").write_text("not json")
            snap, text = snapshot(tmp)
            self.assertEqual(snap["status"], "error")
            self.assertIn("State: ERROR", text)
            self.assertNotIn("Traceback", text)
            Path(tmp, "safe-tempo-progress.json").write_text(json.dumps({"mode": "safe_tempo_v1", "generation": 2}))
            snap, text = snapshot(tmp)
            self.assertEqual(snap["status"], "error")
            self.assertIn("config.generations", text)
            self.assertIn("base_tick_sum", text)

    def test_cli_exit_codes_and_unreadable_main(self):
        with tempfile.TemporaryDirectory() as tmp:
            write_run(tmp, 1)
            buffer = io.StringIO()
            with contextlib.redirect_stdout(buffer):
                self.assertEqual(watcher.main([tmp]), 0)
                self.assertEqual(watcher.main([str(Path(tmp) / "absent")]), 3)
            self.assertIn("State: OK", buffer.getvalue())


class RateAndEtaTests(unittest.TestCase):
    def test_watch_stops_at_current_chunk_without_claiming_campaign_completion(self):
        with tempfile.TemporaryDirectory() as tmp:
            write_run(tmp, 4)
            args = watcher.build_parser().parse_args([tmp, "--watch", "--campaign-generations", "128", "--max-polls", "2"])
            out, sleeps = io.StringIO(), []
            self.assertEqual(watcher.watch(args, out, sleeps.append, lambda: 0.0), 0)
            self.assertEqual(sleeps, [])
            self.assertIn("chunk completed", out.getvalue())
            self.assertIn("124 generation(s) remain", out.getvalue())
            self.assertIn("not policy qualification", out.getvalue())

    def test_watch_stops_when_supervisor_exits_even_without_generation_change(self):
        with tempfile.TemporaryDirectory() as tmp:
            write_run(tmp, 1)
            sup = Path(tmp, "supervisor")
            sup.mkdir()
            args = watcher.build_parser().parse_args([tmp, "--watch", "--supervisor-dir", str(sup), "--max-polls", "2"])
            def finish(_interval):
                Path(sup, "final-process.json").write_text(json.dumps({"actual_exit_code": 7, "status": "exited"}))
            out = io.StringIO()
            ticks = iter([0.0, 1.0])
            self.assertEqual(watcher.watch(args, out, finish, lambda: next(ticks)), 7)
            self.assertIn("NONZERO, code 7", out.getvalue())
            self.assertIn("watch ended: supervisor final process record", out.getvalue())

    def test_single_snapshot_has_no_eta_or_throughput(self):
        with tempfile.TemporaryDirectory() as tmp:
            write_run(tmp, 2)
            _, text = snapshot(tmp)
        self.assertIn("Throughput / ETA: unavailable - single snapshot", text)
        self.assertNotIn("ETA to current chunk target", text)
        self.assertNotIn("generations/min", text)

    def test_observed_rate_and_stage_scoped_eta_math(self):
        with tempfile.TemporaryDirectory() as tmp:
            write_run(tmp, 1, target=5)
            tracker = watcher.RateTracker()
            snap = watcher.load_snapshot(watcher.locate(tmp))
            tracker.add(100.0, snap)
            self.assertIsNone(tracker.rate())
            write_run(tmp, 3, target=5)
            snap = watcher.load_snapshot(watcher.locate(tmp))
            tracker.add(110.0, snap)  # unchanged poll below must not dilute the rate
            tracker.add(130.0, snap)
            rate = tracker.rate()
            # gen 1 -> 3 is 2 generations = 32 episodes and 1000 ticks over 10 s
            self.assertAlmostEqual(rate["episodes_per_s"], 32 / 10)
            self.assertAlmostEqual(rate["ticks_per_s"], 1000 / 10)
            self.assertAlmostEqual(rate["generations_per_s"], 0.2)
            text = watcher.render(snap, tracker=tracker, now=130.0)
            # 2 generations remain = 32 episodes at 3.2/s = 10 s
            self.assertIn("3.2 episodes/s", text)
            self.assertIn("12 generations/min", text)
            self.assertIn("ETA to current chunk target (5): about 10s", text)
            self.assertIn("observation deltas from this watch session", text)
            self.assertIn("last observed change 20s ago", text)

    def test_no_zero_eta_when_target_reached_and_no_rate_when_stalled(self):
        with tempfile.TemporaryDirectory() as tmp:
            write_run(tmp, 4, target=4)
            snap = watcher.load_snapshot(watcher.locate(tmp))
            tracker = watcher.RateTracker()
            tracker.add(0.0, snap)
            tracker.add(60.0, snap)
            self.assertIsNone(tracker.rate())
            text = watcher.render(snap, tracker=tracker, now=60.0)
            self.assertIn("fewer than two distinct observations", text)
            self.assertNotIn("ETA to current chunk target", text)
            write_run(tmp, 2, target=4)
            first = watcher.load_snapshot(watcher.locate(tmp))
            tracker = watcher.RateTracker()
            tracker.add(0.0, first)
            tracker.add(10.0, snap)
            text = watcher.render(snap, tracker=tracker, now=10.0)
            self.assertIn("ETA to chunk target: not applicable", text)
            self.assertIn("not an exit or success signal", text)

    def test_rollback_clears_rate_window(self):
        with tempfile.TemporaryDirectory() as tmp:
            tracker = watcher.RateTracker()
            write_run(tmp, 3)
            tracker.add(0.0, watcher.load_snapshot(watcher.locate(tmp)))
            write_run(tmp, 1)
            tracker.add(5.0, watcher.load_snapshot(watcher.locate(tmp)))
            self.assertEqual(len(tracker.points), 1)
            self.assertIsNone(tracker.rate())

    def test_history_wall_clock_fields_are_used_only_when_present(self):
        with tempfile.TemporaryDirectory() as tmp:
            write_run(tmp, 3, target=6)
            rows = []
            for g in (1, 2, 3):
                row = progress(g, target=6)
                row["finished_utc"] = "2026-10-21T00:00:%02d+00:00" % (g * 20)
                rows.append(json.dumps(row))
            Path(tmp, "safe-tempo-history.jsonl").write_text("\n".join(rows) + "\n")
            _, text = snapshot(tmp)
        self.assertIn("history wall-clock fields", text)
        # 2 generations (32 episodes) in 40 s = 0.8/s; 3 generations remain = 48 episodes = 60 s
        self.assertIn("0.8 episodes/s", text)
        self.assertIn("about 1m00s", text)

    def test_watch_loop_is_bounded_and_ctrl_c_ends_cleanly(self):
        with tempfile.TemporaryDirectory() as tmp:
            write_run(tmp, 1)
            args = watcher.build_parser().parse_args([tmp, "--watch", "--interval", "1", "--max-polls", "2"])
            clock = iter([0.0, 5.0])
            sleeps = []
            out = io.StringIO()
            self.assertEqual(watcher.watch(args, out, sleeps.append, lambda: next(clock)), 0)
            self.assertEqual(sleeps, [1.0])
            self.assertIn("[no change]", out.getvalue())

            def interrupt(_seconds):
                raise KeyboardInterrupt

            out = io.StringIO()
            args = watcher.build_parser().parse_args([tmp, "--watch"])
            self.assertEqual(watcher.watch(args, out, interrupt, lambda: 0.0), 0)
            self.assertIn("watch ended by Ctrl-C", out.getvalue())

    def test_interval_below_one_second_is_rejected(self):
        with contextlib.redirect_stderr(io.StringIO()), self.assertRaises(SystemExit):
            watcher.build_parser().parse_args(["x", "--watch", "--interval", "0.5"])


class SupervisorTests(unittest.TestCase):
    def final(self, folder, code, status="exited"):
        folder.mkdir(parents=True, exist_ok=True)
        (folder / "final-process.json").write_text(json.dumps(
            {"finished_utc": "2026-10-21T22:42:40+00:00", "pid": 7, "actual_exit_code": code,
             "status": status}))
        return folder

    def test_nonzero_exit_is_reported_as_failure_even_at_target(self):
        with tempfile.TemporaryDirectory() as tmp:
            run = write_run(Path(tmp) / "run", 4)
            info = watcher.read_supervisor(self.final(Path(tmp) / "sup", 7))
            _, text = snapshot(run, supervisor=info)
        self.assertEqual(info["state"], "failed")
        self.assertIn("exit: NONZERO, code 7", text)
        self.assertIn("child process FAILED", text)
        self.assertIn("the exit code is authoritative", text)

    def test_exit_zero_is_process_exit_only_and_not_qualification(self):
        with tempfile.TemporaryDirectory() as tmp:
            run = write_run(Path(tmp) / "run", 2, target=4)
            info = watcher.read_supervisor(self.final(Path(tmp) / "sup", 0))
            _, text = snapshot(run, supervisor=info)
        self.assertEqual(info["state"], "exit-zero")
        self.assertIn("child process exit only", text)
        self.assertIn("is not policy qualification", text)
        self.assertIn("child exited 0 but the files show generation 2 < chunk target 4", text)
        self.assertIn("Policy qualification: NOT ASSESSED", text)

    def test_unknown_or_malformed_exit_is_never_success(self):
        with tempfile.TemporaryDirectory() as tmp:
            folder = self.final(Path(tmp) / "sup", None, "supervision failed; actual exit unknown")
            self.assertEqual(watcher.read_supervisor(folder)["state"], "exit-unknown")
            (folder / "final-process.json").write_text("{")
            info = watcher.read_supervisor(folder)
            self.assertEqual(info["state"], "error")
            self.assertIn("exit unknown", " ".join(info["lines"]))
            self.assertEqual(watcher.read_supervisor(Path(tmp) / "nowhere")["state"], "error")


class ReadOnlyTests(unittest.TestCase):
    def test_reading_does_not_modify_any_file(self):
        with tempfile.TemporaryDirectory() as tmp:
            write_run(tmp, 3)
            before = {p.name: (p.read_bytes(), p.stat().st_mtime_ns) for p in Path(tmp).iterdir()}
            with contextlib.redirect_stdout(io.StringIO()):
                watcher.main([tmp, "--supervisor-dir", str(Path(tmp) / "none")])
            after = {p.name: (p.read_bytes(), p.stat().st_mtime_ns) for p in Path(tmp).iterdir()}
        self.assertEqual(before, after)


if __name__ == "__main__":
    unittest.main()
