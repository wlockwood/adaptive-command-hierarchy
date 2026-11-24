#!/usr/bin/env python3
"""Tests for calibrate_platoon_initial_actor (ACH-1307). Synthetic actors only; no runs/ data."""
from __future__ import annotations

import contextlib
import copy
import hashlib
import io
import json
import math
import os
from pathlib import Path
import random
import sys
import tempfile
import unittest

TOOLS_DIR = Path(__file__).resolve().parent
if str(TOOLS_DIR) not in sys.path:
    sys.path.insert(0, str(TOOLS_DIR))

import calibrate_platoon_initial_actor as cal
import first_update_gate as fug

ACTIONS = ["direct", "screen", "pincer", "regroup"]


def make_actor(*, hidden: int = 6, seed: int = 11, scale: float = 0.15) -> dict:
    """Deterministic v3 actor reproducing the reported defects.

    Output biases favour regroup/screen over direct (Raid non-assault bias) and
    the defend logits start nearly tied.
    """
    names = list(fug.ACH_PLATOON_FEATURES_V3_NAMES)
    rng = random.Random(seed)
    params: list[float] = []
    selective = {"mission_raid": 0, "mission_defend": 1}  # hidden units that read the mission flags
    for h in range(hidden):
        params.append(rng.uniform(-scale, scale))
        row = [rng.uniform(-scale, scale) for _ in names]
        for flag, unit in selective.items():
            if h == unit:
                row[names.index(flag)] = 2.0
        params.extend(row)
    biases = [-0.9, 0.2, -0.1, 1.0]
    width = hidden if hidden > 0 else len(names)
    for a in range(len(ACTIONS)):
        params.append(biases[a])
        params.extend(rng.uniform(-scale, scale) for _ in range(width))
    return {
        "schema_version": 1,
        "feature_schema": "ach-platoon-features-v3",
        "input_names": names,
        "action_names": list(ACTIONS),
        "hidden": hidden,
        "parameters": params,
    }


def sha(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


class FitMathTests(unittest.TestCase):
    def test_cholesky_solves_spd_system(self):
        matrix = [[4.0, 1.0], [1.0, 3.0]]
        (x,) = cal._cholesky_solve(matrix, [[1.0, 2.0]])
        self.assertAlmostEqual(4 * x[0] + x[1], 1.0)
        self.assertAlmostEqual(x[0] + 3 * x[1], 2.0)

    def test_cholesky_rejects_singular_matrix(self):
        with self.assertRaises(cal.CalibrationError):
            cal._cholesky_solve([[1.0, 1.0], [1.0, 1.0]], [[1.0, 1.0]])

    def test_target_logits_hit_requested_raid_mass_and_margin(self):
        entry = cal.DEFAULT_TEACHER_SPEC["raid_multi_squad"]
        t = cal.target_logits("raid", entry, raid_margin=0.6, raid_mass=0.92, defend_margin=0.5)
        self.assertAlmostEqual(sum(t), 0.0, places=12)
        probs = fug.masked_probabilities(t, [True] * 4)
        self.assertAlmostEqual(probs[0] + probs[2], 0.92, places=9)
        self.assertAlmostEqual(fug.logit_margin(t, [True] * 4), 0.6, places=9)
        self.assertEqual(ACTIONS[fug.greedy_action_index(t, [True] * 4)], "direct")

    def test_target_logits_defend_teacher_leads_by_margin(self):
        entry = cal.DEFAULT_TEACHER_SPEC["defend_multi_squad"]
        t = cal.target_logits("defend", entry, raid_margin=0.6, raid_mass=0.92, defend_margin=0.5)
        self.assertEqual(ACTIONS[fug.greedy_action_index(t, [True] * 4)], "screen")
        self.assertAlmostEqual(fug.logit_margin(t, [True] * 4), 0.5, places=9)

    def test_to_f32_and_short_repr_round_trip(self):
        for value in (0.1, -1.2345678901, 3.0e-5, 12345.678):
            f = cal.to_f32(value)
            self.assertEqual(cal.to_f32(cal._short_f32(value)), f)
        self.assertEqual(cal._short_f32(0.5), 0.5)

    def test_jitter_is_deterministic_and_keeps_discrete_features(self):
        names = list(fug.ACH_PLATOON_FEATURES_V3_NAMES)
        base = fug.canonical_probes(names)["raid_multi_squad"]["features"]
        a = cal.jittered_neighbors(names, base, count=3, amplitude=0.1, seed_text="s")
        b = cal.jittered_neighbors(names, base, count=3, amplitude=0.1, seed_text="s")
        c = cal.jittered_neighbors(names, base, count=3, amplitude=0.1, seed_text="t")
        self.assertEqual(a, b)
        self.assertNotEqual(a, c)
        for vec in a:
            for name, old, new in zip(names, base, vec):
                if old == 0.0 or name.startswith(("mission_", "intent_", "stage_", "current_")):
                    self.assertEqual(old, new, name)
                self.assertTrue(0.0 <= new <= 1.0)
                self.assertLessEqual(abs(new - old), 0.1 + 1e-12)


class ValidationTests(unittest.TestCase):
    def test_valid_actor_accepted(self):
        cal.validate_actor(make_actor())

    def test_rejects_unknown_key_missing_key_actions_and_counts(self):
        actor = make_actor()
        bad = dict(actor, extra=1)
        with self.assertRaises(cal.CalibrationError):
            cal.validate_actor(bad)
        bad = {k: v for k, v in actor.items() if k != "hidden"}
        with self.assertRaises(cal.CalibrationError):
            cal.validate_actor(bad)
        with self.assertRaises(cal.CalibrationError):
            cal.validate_actor(dict(actor, action_names=["a", "b", "c", "d"]))
        with self.assertRaises(cal.CalibrationError):
            cal.validate_actor(dict(actor, parameters=actor["parameters"][:-1]))
        with self.assertRaises(cal.CalibrationError):
            cal.validate_actor(dict(actor, feature_schema="other"))
        nan = copy.deepcopy(actor)
        nan["parameters"][0] = float("nan")
        with self.assertRaises(cal.CalibrationError):
            cal.validate_actor(nan)

    def test_teacher_spec_validation(self):
        with self.assertRaises(cal.CalibrationError):
            cal.normalize_teacher_spec({"nope": {"teacher": "direct"}})
        with self.assertRaises(cal.CalibrationError):
            cal.normalize_teacher_spec({"defend_multi_squad": {"teacher": "regroup"}})  # not in intended
        with self.assertRaises(cal.CalibrationError):
            cal.normalize_teacher_spec({"raid_weak_force": {"teacher": "screen", "intended": ["screen"]}})
        with self.assertRaises(cal.CalibrationError):
            cal.normalize_teacher_spec({"raid_weak_force": {"bogus": 1}})
        merged = cal.normalize_teacher_spec({"defend_multi_squad": {"teacher": "direct"}})
        self.assertEqual(merged["defend_multi_squad"]["teacher"], "direct")
        self.assertEqual(cal.DEFAULT_TEACHER_SPEC["defend_multi_squad"]["teacher"], "screen")  # defaults untouched

    def test_option_validation(self):
        with self.assertRaises(cal.CalibrationError):
            cal.calibrate(make_actor(), options={"nope": 1})
        with self.assertRaises(cal.CalibrationError):
            cal.calibrate(make_actor(), options={"raid_margin_target": 0.1})
        with self.assertRaises(cal.CalibrationError):
            cal.calibrate(make_actor(), options={"raid_assault_mass_target": 0.5})


class CalibrationTests(unittest.TestCase):
    def assert_contracts(self, actor: dict):
        probes = fug.canonical_probes(actor["input_names"])
        full = [True] * 4
        for name, probe in probes.items():
            logits = fug.forward_logits(actor, probe["features"])
            margin = fug.logit_margin(logits, full)
            probs = fug.masked_probabilities(logits, full)
            if probe["mission"] == "raid":
                self.assertGreaterEqual(probs[0] + probs[2], 0.85, name)
                self.assertGreaterEqual(margin, 0.25, name)
            else:
                greedy = ACTIONS[fug.greedy_action_index(logits, full)]
                self.assertIn(greedy, ("direct", "screen"), name)
                self.assertGreaterEqual(margin, 0.20, name)

    def test_initial_synthetic_actor_has_the_reported_defects(self):
        actor = make_actor()
        probes = fug.canonical_probes(actor["input_names"])
        mass = []
        for name, probe in probes.items():
            if probe["mission"] == "raid":
                p = fug.masked_probabilities(fug.forward_logits(actor, probe["features"]), [True] * 4)
                mass.append(p[0] + p[2])
        self.assertLess(max(mass), 0.85)

    def test_calibration_meets_contracts_with_hidden_layer(self):
        actor = make_actor()
        before = copy.deepcopy(actor)
        result = cal.calibrate(actor)
        self.assertEqual(actor, before, "input actor was mutated")
        audit, candidate = result["audit"], result["candidate"]
        self.assertTrue(audit["passed"], audit["checks"])
        self.assertIsNotNone(candidate)
        self.assert_contracts(candidate)
        self.assertTrue(all(audit["checks"].values()))
        self.assertEqual(audit["schema"], cal.AUDIT_SCHEMA)

    def test_calibration_meets_contracts_without_hidden_layer(self):
        actor = make_actor(hidden=0, scale=0.05)
        result = cal.calibrate(actor)
        self.assertTrue(result["audit"]["passed"], result["audit"]["checks"])
        self.assert_contracts(result["candidate"])

    def test_only_output_rows_change_and_metadata_is_preserved(self):
        actor = make_actor()
        candidate = cal.calibrate(actor)["candidate"]
        base, width = cal.output_row_layout(actor)
        self.assertEqual(actor["parameters"][:base], candidate["parameters"][:base])
        self.assertNotEqual(actor["parameters"][base:], candidate["parameters"][base:])
        for key in ("schema_version", "feature_schema", "input_names", "action_names", "hidden"):
            self.assertEqual(actor[key], candidate[key])
        self.assertEqual(len(candidate["parameters"]), len(actor["parameters"]))
        self.assertEqual(width, actor["hidden"])
        self.assertTrue(all(math.isfinite(p) for p in candidate["parameters"]))
        # Output parameters are exactly binary32 values.
        self.assertTrue(all(cal.to_f32(p) == p for p in candidate["parameters"][base:]))

    def test_calibration_is_deterministic(self):
        a = cal.calibrate(make_actor())
        b = cal.calibrate(make_actor())
        self.assertEqual(a["candidate"], b["candidate"])
        self.assertEqual(cal.dump_audit(a["audit"]), cal.dump_audit(b["audit"]))

    def test_audit_compares_initial_and_calibrated_for_every_probe(self):
        audit = cal.calibrate(make_actor())["audit"]
        self.assertEqual(set(audit["probes"]), set(cal.DEFAULT_TEACHER_SPEC))
        for name, row in audit["probes"].items():
            for state in ("initial", "calibrated"):
                self.assertEqual(set(row[state]["logits"]), set(ACTIONS))
                self.assertEqual(set(row[state]["probabilities"]), set(ACTIONS))
                self.assertAlmostEqual(sum(row[state]["probabilities"].values()), 1.0, places=9)
                self.assertIn("logit_margin", row[state])
            self.assertEqual(set(row["logit_change"]), set(ACTIONS))
            self.assertIn("calibrated", row["neighbors"])
            if row["mission"] == "raid":
                self.assertEqual(set(row["calibrated"]["masks"]), {"all", "no_screen", "assault_only"})
                self.assertGreater(row["calibrated"]["assault_mass"], row["initial"]["assault_mass"])
        self.assertEqual(set(audit["controls"]), {"control_hold", "control_withdraw", "control_delay"})
        gate_view = audit["first_update_gate_probe_view"]["summary"]
        self.assertEqual(gate_view["probe_count"], 5)
        # The initial defects must be visible in the audit.
        self.assertTrue(any(not r["initial"]["contract_passed"] for r in audit["probes"].values()))
        json.dumps(audit, allow_nan=False)  # strictly JSON-serializable

    def test_neighbor_robustness_is_reported_and_passes(self):
        audit = cal.calibrate(make_actor())["audit"]
        for row in audit["probes"].values():
            for role, summary in row["neighbors"]["calibrated"].items():
                self.assertEqual(summary["failures"], 0, role)

    def test_unreachable_bound_fails_without_candidate(self):
        result = cal.calibrate(make_actor(), options={"max_parameter_delta": 1e-6})
        self.assertFalse(result["audit"]["passed"])
        self.assertIsNone(result["candidate"])
        self.assertFalse(result["audit"]["checks"]["parameter_delta_bounded"])
        self.assertIsNone(result["audit"]["fit"]["chosen_ridge"])

    def test_unreachable_margin_target_fails_honestly(self):
        # A 40-logit Defend margin cannot be reached within a 0.5 parameter budget.
        result = cal.calibrate(
            make_actor(hidden=1), options={"defend_margin_target": 40.0, "max_parameter_delta": 0.5}
        )
        self.assertFalse(result["audit"]["passed"])
        self.assertIsNone(result["candidate"])

    def test_custom_teacher_spec_changes_defend_target(self):
        spec = {
            "defend_multi_squad": {"teacher": "direct", "intended": ["direct", "screen"]},
            "defend_single_squad": {"teacher": "direct", "intended": ["direct", "screen"]},
        }
        result = cal.calibrate(make_actor(), teacher_spec=spec)
        self.assertTrue(result["audit"]["passed"], result["audit"]["checks"])
        for name in ("defend_multi_squad", "defend_single_squad"):
            self.assertEqual(result["audit"]["probes"][name]["calibrated"]["greedy"], "direct")

    def test_control_anchoring_reduces_collateral_drift(self):
        actor = make_actor()
        anchored = cal.calibrate(actor)["audit"]["controls"]
        loose = cal.calibrate(actor, options={"anchor_controls": False})["audit"]["controls"]
        a = max(c["max_abs_centered_logit_change"] for c in anchored.values())
        b = max(c["max_abs_centered_logit_change"] for c in loose.values())
        self.assertLessEqual(a, b + 1e-9)

    def test_control_guard_refuses_unavoidable_drift_without_exportable_actor(self):
        actor = make_actor()
        baseline = cal.calibrate(actor)
        self.assertIsNotNone(baseline["candidate"])
        self.assertTrue(any(r["max_abs_centered_logit_change"] > 0
                            for r in baseline["audit"]["controls"].values()))
        result = cal.calibrate(actor, options={"max_control_logit_drift": 0.0})
        self.assertIsNone(result["candidate"])
        self.assertFalse(result["audit"]["passed"])
        self.assertFalse(result["audit"]["checks"]["control_missions_preserved"])

    def test_serialized_candidate_round_trips_and_matches_rust_keys(self):
        candidate = cal.calibrate(make_actor())["candidate"]
        text = cal.dump_actor(candidate)
        loaded = json.loads(text)
        self.assertEqual(list(loaded), list(cal.ACTOR_KEYS))
        cal.validate_actor(loaded)
        for a, b in zip(candidate["parameters"], loaded["parameters"]):
            self.assertEqual(cal.to_f32(a), cal.to_f32(b))
        self.assert_contracts(loaded)


@unittest.skipUnless(os.name == "nt", "report_output publication requires Windows parent handles")
class RunAndCliTests(unittest.TestCase):
    def setUp(self):
        self._tmp = tempfile.TemporaryDirectory(prefix="ach-1307-test-")
        self.addCleanup(self._tmp.cleanup)
        self.root = Path(self._tmp.name)
        self.source = self.root / "src" / "initial-actor.json"
        self.source.parent.mkdir()
        self.source.write_text(json.dumps(make_actor()), encoding="utf-8")
        self.src_hash = sha(self.source)

    def test_run_publishes_outputs_and_leaves_input_untouched(self):
        out = self.root / "out"
        result = cal.run(
            self.source,
            out_actor=out / "candidate.json",
            json_out=out / "audit.json",
            markdown_out=out / "audit.md",
        )
        self.assertEqual(sha(self.source), self.src_hash)
        audit = json.loads((out / "audit.json").read_text(encoding="utf-8"))
        self.assertTrue(audit["passed"])
        self.assertEqual(audit["input"]["sha256"], self.src_hash)
        self.assertTrue(audit["input"]["unchanged_after_run"])
        self.assertEqual(audit["candidate"]["sha256"], sha(out / "candidate.json"))
        cand = json.loads((out / "candidate.json").read_text(encoding="utf-8"))
        cal.validate_actor(cand)
        md = (out / "audit.md").read_text(encoding="utf-8")
        for needle in ("# Platoon initial-actor calibration audit", "## Probes", "## Jittered neighbors", "## Limits"):
            self.assertIn(needle, md)
        self.assertEqual(len(result["published"]), 3)

    def test_run_refuses_to_overwrite_input_or_existing_without_flag(self):
        import report_output

        with self.assertRaises(report_output.ReportOutputError):
            cal.run(self.source, out_actor=self.source, replace_existing=True)
        self.assertEqual(sha(self.source), self.src_hash)
        existing = self.root / "audit.json"
        existing.write_text("keep", encoding="utf-8")
        with self.assertRaises(report_output.ReportOutputError):
            cal.run(self.source, json_out=existing)
        self.assertEqual(existing.read_text(encoding="utf-8"), "keep")
        cal.run(self.source, json_out=existing, replace_existing=True)
        self.assertTrue(json.loads(existing.read_text(encoding="utf-8"))["passed"])

    def test_run_refuses_outputs_inside_protected_root(self):
        import report_output

        with self.assertRaises(report_output.ReportOutputError):
            cal.run(self.source, json_out=self.root / "src" / "audit.json", protected_roots=[self.root / "src"])
        self.assertFalse((self.root / "src" / "audit.json").exists())

    def test_failed_calibration_writes_audit_but_no_candidate(self):
        out = self.root / "out"
        result = cal.run(
            self.source,
            out_actor=out / "candidate.json",
            json_out=out / "audit.json",
            options={"max_parameter_delta": 1e-6},
        )
        self.assertFalse(result["audit"]["passed"])
        self.assertTrue((out / "audit.json").is_file())
        self.assertFalse((out / "candidate.json").exists())
        self.assertIsNone(json.loads((out / "audit.json").read_text(encoding="utf-8"))["candidate"])

    def test_cli_exit_codes(self):
        out = self.root / "cli"
        stdout = io.StringIO()
        with contextlib.redirect_stdout(stdout):
            rc = cal.main([
                str(self.source),
                "--out-actor", str(out / "c.json"),
                "--json-out", str(out / "a.json"),
                "--markdown-out", str(out / "a.md"),
            ])
        self.assertEqual(rc, 0)
        self.assertIn("PASS", stdout.getvalue())
        self.assertEqual(sha(self.source), self.src_hash)
        stderr = io.StringIO()
        with contextlib.redirect_stderr(stderr):
            rc = cal.main([str(self.root / "missing.json")])
        self.assertEqual(rc, 2)
        bad = self.root / "bad.json"
        bad.write_text("{}", encoding="utf-8")
        with contextlib.redirect_stderr(io.StringIO()):
            self.assertEqual(cal.main([str(bad)]), 2)


if __name__ == "__main__":
    unittest.main()
