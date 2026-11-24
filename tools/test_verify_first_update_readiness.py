#!/usr/bin/env python3
"""Synthetic, offline tests for verify_first_update_readiness (ACH-1312).

Every fixture campaign is built in a temporary folder; nothing reads runs/ and
nothing launches a native or training process.
"""
from __future__ import annotations

import contextlib
import copy
import io
import json
import os
from pathlib import Path
import sys
import tempfile
import unittest

TOOLS_DIR = Path(__file__).resolve().parent
if str(TOOLS_DIR) not in sys.path:
    sys.path.insert(0, str(TOOLS_DIR))

import first_update_gate as fug
import verify_first_update_readiness as vfr

ACTIONS = ["direct", "screen", "pincer", "regroup"]
UPPER_INPUTS = ["opening_econ", "opening_threat"]
UPPER_ACTIONS = ["expand", "turtle", "rush"]


def platoon_actor(biases: list[float]) -> dict:
    """Bias-only platoon policy (hidden=0): logits equal the biases for every state."""
    names = list(fug.ACH_PLATOON_FEATURES_V3_NAMES)
    params: list[float] = []
    for bias in biases:
        params.append(bias)
        params.extend([0.0] * len(names))
    return {"schema_version": 1, "input_names": names, "action_names": list(ACTIONS), "hidden": 0,
            "parameters": params}


def upper_actor(rows: list[tuple[float, float, float]]) -> dict:
    """Linear upper-layer policy; each row is (bias, w_econ, w_threat) for one action."""
    params = [v for row in rows for v in row]
    return {"schema_version": 1, "input_names": list(UPPER_INPUTS), "action_names": list(UPPER_ACTIONS),
            "hidden": 0, "parameters": params}


HEALTHY_BIASES = [1.0, 0.0, 0.0, 0.0]
UPDATED_BIASES = [1.2, 0.0, 0.0, 0.0]
NEAR_TIED_BIASES = [0.05, 0.04, 0.02, 0.03]
HEALTHY_UPPER = [(1.0, 0.0, 0.0), (0.0, 0.0, 0.0), (-1.0, 0.0, 0.0)]
UPDATED_UPPER = [(1.2, 0.0, 0.0), (0.0, 0.0, 0.0), (-1.0, 0.0, 0.0)]
UPPER_PROBES = [
    {"name": "poor_economy", "features": {"opening_econ": 0.0, "opening_threat": 0.2}, "intended": ["expand"]},
    {"name": "no_rush_mask", "features": [0.5, 0.5], "mask": [True, True, False], "intended": ["expand", "turtle"]},
    {"name": "forced", "features": [0.5, 0.5], "mask": [False, True, False], "intended": ["turtle"]},
]


def case(mission, terrain, success, losses, damage):
    return {"mission": mission, "terrain": terrain, "initial_success": success,
            "losses": losses, "target_damage": damage}


def healthy_cases():
    return [
        case("raid", "open", True, 2, 40.0), case("raid", "open", False, 3, 10.0),
        case("raid", "open", True, 1, 25.0), case("raid", "open", False, 0, 5.0),
        case("defend", "ridge", True, 1, 12.0), case("defend", "ridge", False, 4, 3.0),
        case("defend", "ridge", True, 0, 9.0), case("defend", "ridge", False, 2, 0.0),
    ]


def healthy_panels():
    return {"train": healthy_cases(), "development": copy.deepcopy(healthy_cases())}


def healthy_row():
    return {
        "iteration": 1,
        "development_score": 780.0,
        "development_success_rate": 0.55,
        "train_rollout_score_before_update": 650.0,
        "actor_advantage": {"eligible": 100, "raw_nonzero": 80, "raw_positive": 45, "raw_negative": 35},
        "actor_advantage_by_stratum": {
            "raid/open": {"raw_positive": 30, "raw_negative": 10},
            "defend/ridge": {"raw_positive": 15, "raw_negative": 25},
        },
    }


def initial_state(biases=HEALTHY_BIASES, upper=False):
    actor = upper_actor(HEALTHY_UPPER) if upper else platoon_actor(biases)
    return {"checkpoint": {"actor": actor, "actor_optimizer": {"step": 0}, "best_development_score": 800.0}}


def checkpoint(biases=UPDATED_BIASES, upper=False, completed=1):
    actor = upper_actor(UPDATED_UPPER) if upper else platoon_actor(biases)
    return {"actor": actor, "actor_optimizer": {"step": completed}, "completed_iterations": completed}


def write_campaign(root: Path, lanes: dict[str, dict]) -> None:
    """lanes: name -> {initial, checkpoint, row, archive_actor(optional)}"""
    for name, parts in lanes.items():
        ldir = root / "lanes" / name / "learning-0"
        ldir.mkdir(parents=True)
        (ldir / "initial-state.json").write_text(json.dumps(parts["initial"]), encoding="utf-8")
        (ldir / "checkpoint.json").write_text(json.dumps(parts["checkpoint"]), encoding="utf-8")
        (ldir / "training.jsonl").write_text(json.dumps(parts["row"]) + "\n", encoding="utf-8")
        if parts.get("archive_actor") is not None:
            archive = ldir / "actor-archive"
            archive.mkdir()
            (archive / "iteration-1.json").write_text(json.dumps(parts["archive_actor"]), encoding="utf-8")


def good_lane(**override):
    lane = {"initial": initial_state(), "checkpoint": checkpoint(), "row": healthy_row()}
    lane.update(override)
    return lane


def tree_listing(root: Path):
    return sorted((str(p.relative_to(root)), p.stat().st_size) for p in root.rglob("*") if p.is_file())


class PanelTests(unittest.TestCase):
    def test_healthy_panels_pass_and_report_strata(self):
        audit = vfr.audit_panels(healthy_panels())
        self.assertTrue(audit["passed"], audit["reasons"])
        stratum = audit["panels"]["train"]["strata"]["raid/open"]
        self.assertEqual(stratum["cases"], 4)
        self.assertAlmostEqual(stratum["ceiling_rate"], 0.5)
        self.assertAlmostEqual(stratum["inert_rate"], 0.0)

    def test_all_saturated_defend_stratum_fails_even_when_raid_is_healthy(self):
        panels = healthy_panels()
        panels["train"] = [c for c in panels["train"] if c["mission"] == "raid"]
        panels["train"] += [case("defend", "ridge", True, 1, 5.0) for _ in range(16)]
        audit = vfr.audit_panels(panels)
        self.assertFalse(audit["passed"])
        bad = audit["panels"]["train"]["strata"]["defend/ridge"]
        self.assertEqual(bad["ceiling_rate"], 1.0)
        self.assertTrue(any("ceiling_rate" in r and "defend/ridge" in r for r in audit["reasons"]))
        self.assertTrue(audit["panels"]["development"]["passed"])

    def test_strata_are_audited_separately_by_terrain(self):
        panels = healthy_panels()
        panels["development"] += [case("raid", "swamp", True, 1, 2.0) for _ in range(3)]
        audit = vfr.audit_panels(panels)
        self.assertFalse(audit["passed"])
        self.assertTrue(audit["panels"]["development"]["strata"]["raid/swamp"]["violations"])
        self.assertFalse(audit["panels"]["development"]["strata"]["raid/open"]["violations"])

    def test_inert_and_floor_caps(self):
        inert = [case("raid", "open", False, 0, 0.0) for _ in range(3)] + [case("raid", "open", True, 1, 9.0)]
        audit = vfr.audit_panel("train", inert, max_floor_rate=1.0)
        self.assertFalse(audit["passed"])
        self.assertAlmostEqual(audit["strata"]["raid/open"]["inert_rate"], 0.75)
        floor_only = [case("raid", "open", False, 3, 4.0) for _ in range(4)] + [case("raid", "open", True, 1, 9.0)]
        audit = vfr.audit_panel("train", floor_only)
        self.assertEqual(audit["strata"]["raid/open"]["inert_rate"], 0.0)
        self.assertTrue(any("floor_rate" in r for r in audit["reasons"]))
        self.assertTrue(vfr.audit_panel("train", floor_only, max_floor_rate=1.0)["passed"])

    def test_cap_equal_to_rate_passes_and_fractional_success_rate_is_not_ceiling(self):
        cases = [case("raid", "open", True, 1, 1.0)] * 3 + [case("raid", "open", False, 1, 1.0)]
        self.assertTrue(vfr.audit_panel("train", cases)["passed"])  # 0.75 <= 0.75
        fractional = [{"mission": "raid", "initial_success_rate": 0.99, "losses": 1, "target_damage": 1.0}] * 4
        audit = vfr.audit_panel("train", fractional)
        self.assertTrue(audit["passed"])
        self.assertEqual(audit["strata"]["raid/unspecified"]["ceiling_rate"], 0.0)

    def test_malformed_missing_or_empty_panels_fail_closed(self):
        self.assertFalse(vfr.audit_panels({"train": healthy_cases()})["passed"])
        self.assertFalse(vfr.audit_panels({"train": [], "development": healthy_cases()})["passed"])
        self.assertFalse(vfr.audit_panels([])["passed"])
        bad = healthy_cases()
        bad[0]["losses"] = float("nan")
        self.assertFalse(vfr.audit_panel("train", bad)["passed"])
        bad = healthy_cases()
        del bad[1]["target_damage"]
        self.assertFalse(vfr.audit_panel("train", bad)["passed"])
        bad = healthy_cases()
        bad[2]["initial_success_rate"] = 1.5
        self.assertFalse(vfr.audit_panel("train", bad)["passed"])
        self.assertFalse(vfr.audit_panel("train", healthy_cases(), min_stratum_cases=5)["passed"])


class AdvantageTests(unittest.TestCase):
    def test_contrast_passes_with_both_signs_across_strata(self):
        audit = vfr.audit_advantage_contrast(healthy_row())
        self.assertTrue(all(audit["checks"].values()), audit["reasons"])
        self.assertAlmostEqual(audit["strata"]["raid/open"]["net_contrast"], 0.5)
        self.assertAlmostEqual(audit["strata"]["defend/ridge"]["net_contrast"], -0.25)
        self.assertAlmostEqual(audit["net_contrast_spread"], 0.75)

    def test_all_positive_or_all_negative_credit_fails(self):
        row = healthy_row()
        row["actor_advantage_by_stratum"] = {"raid/open": {"raw_positive": 45, "raw_negative": 0},
                                             "defend/ridge": {"raw_positive": 0, "raw_negative": 35}}
        audit = vfr.audit_advantage_contrast(row)
        self.assertTrue(audit["checks"]["advantage_both_signs"])
        self.assertFalse(audit["checks"]["advantage_strata_both_signs"])
        row["actor_advantage_by_stratum"] = {"raid/open": {"raw_positive": 45, "raw_negative": 0},
                                             "defend/ridge": {"raw_positive": 0, "raw_negative": 0}}
        row["actor_advantage"] = {"raw_positive": 45, "raw_negative": 0}
        audit = vfr.audit_advantage_contrast(row)
        self.assertFalse(audit["checks"]["advantage_both_signs"])
        self.assertFalse(audit["checks"]["advantage_strata_reported"])

    def test_single_stratum_missing_and_inconsistent_totals_fail(self):
        row = healthy_row()
        row["actor_advantage_by_stratum"] = {"raid/open": {"raw_positive": 45, "raw_negative": 35}}
        self.assertFalse(vfr.audit_advantage_contrast(row)["checks"]["advantage_strata_reported"])
        row = healthy_row()
        del row["actor_advantage_by_stratum"]
        audit = vfr.audit_advantage_contrast(row)
        self.assertFalse(any(audit["checks"].values()))
        row = healthy_row()
        row["actor_advantage"]["raw_positive"] = 46
        self.assertFalse(vfr.audit_advantage_contrast(row)["checks"]["advantage_strata_consistent"])
        row = healthy_row()
        row["actor_advantage_by_stratum"]["raid/open"]["raw_positive"] = -1
        self.assertFalse(vfr.audit_advantage_contrast(row)["checks"]["advantage_strata_consistent"])


class ProbeTests(unittest.TestCase):
    def test_custom_probe_margin_mass_and_forced_choice(self):
        result = vfr.evaluate_custom_probes(upper_actor(HEALTHY_UPPER), upper_actor(UPDATED_UPPER), UPPER_PROBES)
        summary = result["summary"]
        self.assertEqual(summary["probe_count"], 3)
        self.assertEqual(summary["margin_probe_count"], 2)  # forced choice has no margin
        self.assertAlmostEqual(summary["min_initial_margin"], 1.0)
        self.assertIsNone(result["probes"]["forced"]["initial_margin"])
        # no_rush_mask: expand 1.0 vs turtle 0.0, both intended => zero non-intended mass.
        self.assertAlmostEqual(result["probes"]["no_rush_mask"]["initial_non_intended_prob"], 0.0)
        # poor_economy: expand intended among 3 enabled; mass = (1 + e^-1)/(e + 1 + e^-1)
        import math
        expected = (1 + math.exp(-1)) / (math.e + 1 + math.exp(-1))
        self.assertAlmostEqual(result["probes"]["poor_economy"]["initial_non_intended_prob"], expected, places=9)
        self.assertAlmostEqual(summary["max_non_intended_prob"], expected, places=9)

    def test_invalid_probe_sets_raise(self):
        actor = upper_actor(HEALTHY_UPPER)
        for bad in ([], None, [{"name": "x", "features": {"nope": 1.0}}],
                    [{"name": "x", "features": [0.0, 0.0], "mask": [False, False, False]}],
                    [{"name": "x", "features": [0.0, 0.0], "intended": ["fly"]}],
                    [{"name": "x", "features": [0.0, 0.0]}, {"name": "x", "features": [0.0, 0.0]}]):
            with self.assertRaises(ValueError, msg=repr(bad)):
                vfr.evaluate_custom_probes(actor, actor, bad)


class LaneTests(unittest.TestCase):
    def audit(self, **kw):
        base = dict(initial_state=initial_state(), checkpoint=checkpoint(), first_row=healthy_row(),
                    panels=healthy_panels())
        base.update(kw)
        return vfr.audit_lane(base.pop("initial_state"), base.pop("checkpoint"), base.pop("first_row"),
                              base.pop("panels"), **base)

    def test_healthy_platoon_lane_is_ready(self):
        lane = self.audit()
        self.assertTrue(lane["ready"], lane["reasons"])
        self.assertEqual(lane["failed_checks"], [])
        self.assertGreater(lane["first_update_gate"]["positive_credit_share"], 0.5)

    def test_near_tied_logits_fail_margin_floor_only(self):
        lane = self.audit(initial_state=initial_state(NEAR_TIED_BIASES), checkpoint=checkpoint(NEAR_TIED_BIASES))
        self.assertFalse(lane["ready"])
        self.assertIn("initial_logit_margin_floor", lane["failed_checks"])

    def test_raid_non_assault_bias_fails_probability_ceiling(self):
        biased = [0.6, 1.5, 0.0, 1.4]  # screen/regroup dominate: ~0.8 non-assault mass, margin 0.1 > 0 only on pairs
        lane = self.audit(initial_state=initial_state(biased), checkpoint=checkpoint(biased))
        self.assertIn("non_intended_probability_ceiling", lane["failed_checks"])
        self.assertFalse(lane["ready"])

    def test_large_first_update_dev_drop_fails(self):
        row = healthy_row()
        row["development_score"] = 800.0 - 191.31
        lane = self.audit(first_row=row)
        self.assertFalse(lane["ready"])
        self.assertIn("dev_score_delta_floor", lane["failed_checks"])
        row["development_score"] = 800.0 - 31.25  # exactly at the allowed drop
        self.assertTrue(self.audit(first_row=row)["ready"])
        row["development_score"] = 800.0 - 31.26
        self.assertFalse(self.audit(first_row=row)["ready"])

    def test_no_positive_credit_fails(self):
        row = healthy_row()
        row["actor_advantage"] = {"eligible": 100, "raw_nonzero": 35, "raw_positive": 0, "raw_negative": 35}
        row["actor_advantage_by_stratum"] = {"raid/open": {"raw_positive": 0, "raw_negative": 20},
                                             "defend/ridge": {"raw_positive": 0, "raw_negative": 15}}
        lane = self.audit(first_row=row)
        self.assertIn("positive_credit_share", lane["failed_checks"])
        self.assertIn("advantage_both_signs", lane["failed_checks"])

    def test_pilot_length_and_unchanged_parameters(self):
        lane = self.audit(checkpoint=checkpoint(completed=4))
        self.assertIn("pilot_length", lane["failed_checks"])
        unchanged = self.audit(checkpoint=checkpoint(HEALTHY_BIASES))
        self.assertFalse(unchanged["ready"])
        self.assertIn("first_update_behavioral_gate", unchanged["failed_checks"])

    def test_saturated_panel_blocks_otherwise_healthy_lane(self):
        panels = healthy_panels()
        panels["development"] = [case("defend", "ridge", True, 1, 5.0) for _ in range(16)]
        lane = self.audit(panels=panels)
        self.assertEqual(lane["failed_checks"], ["development_panel_caps"])

    def test_upper_layer_requires_and_uses_supplied_probes(self):
        kw = dict(initial_state=initial_state(upper=True), checkpoint=checkpoint(upper=True), policy_kind="upper_layer")
        missing = self.audit(**kw)
        self.assertFalse(missing["ready"])
        self.assertIn("initial_logit_margin_floor", missing["failed_checks"])
        ready = self.audit(probes=UPPER_PROBES, **kw)
        self.assertTrue(ready["ready"], ready["reasons"])
        self.assertEqual(ready["probes"]["source"], "supplied")
        strict = self.audit(probes=UPPER_PROBES, thresholds={"max_non_intended_prob": 0.3}, **kw)
        self.assertEqual(strict["failed_checks"], ["non_intended_probability_ceiling"])
        tied = copy.deepcopy(kw)
        tied["initial_state"]["checkpoint"]["actor"] = upper_actor([(0.1, 0, 0), (0.05, 0, 0), (0.0, 0, 0)])
        self.assertIn("initial_logit_margin_floor", self.audit(probes=UPPER_PROBES, **tied)["failed_checks"])

    def test_unknown_policy_kind_rejected(self):
        with self.assertRaises(ValueError):
            self.audit(policy_kind="bogus")


class CampaignTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory(prefix="ach1312-")
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name) / "campaign"

    def test_all_lanes_healthy_is_ready_and_receipt_is_strict_json(self):
        write_campaign(self.root, {"lane-00": good_lane(), "lane-01": good_lane()})
        before = tree_listing(self.root)
        receipt = vfr.audit_campaign(self.root, healthy_panels())
        self.assertIs(receipt["ready_to_scale"], True)
        self.assertEqual(receipt["lanes_ready"], ["lane-00", "lane-01"])
        self.assertEqual(receipt["schema"], vfr.SCHEMA)
        json.loads(vfr.receipt_text(receipt))  # allow_nan=False would raise otherwise
        self.assertEqual(tree_listing(self.root), before)  # audit is read-only

    def test_one_bad_lane_makes_campaign_not_ready(self):
        bad = good_lane(initial=initial_state(NEAR_TIED_BIASES), checkpoint=checkpoint(NEAR_TIED_BIASES))
        write_campaign(self.root, {"lane-00": bad, "lane-01": good_lane()})
        receipt = vfr.audit_campaign(self.root, healthy_panels())
        self.assertIs(receipt["ready_to_scale"], False)
        self.assertEqual(receipt["lanes_not_ready"], ["lane-00"])
        self.assertTrue(any(r.startswith("lane-00:") for r in receipt["reasons"]))

    def test_per_lane_panel_override(self):
        write_campaign(self.root, {"lane-00": good_lane(), "lane-01": good_lane()})
        panels = healthy_panels()
        panels["lanes"] = {"lane-01": {"train": healthy_cases(),
                                       "development": [case("defend", "ridge", True, 1, 5.0)] * 8}}
        receipt = vfr.audit_campaign(self.root, panels)
        self.assertEqual(receipt["lanes_not_ready"], ["lane-01"])

    def test_missing_files_empty_and_absent_campaigns_fail_closed(self):
        self.assertIs(vfr.audit_campaign(self.root, healthy_panels())["ready_to_scale"], False)
        write_campaign(self.root, {"lane-00": good_lane()})
        (self.root / "lanes" / "lane-00" / "learning-0" / "training.jsonl").unlink()
        receipt = vfr.audit_campaign(self.root, healthy_panels())
        self.assertIs(receipt["ready_to_scale"], False)
        self.assertEqual(receipt["lanes"]["lane-00"]["failed_checks"], ["lane_inputs"])

    def test_multi_update_pilot_needs_first_update_archive(self):
        lane = good_lane(checkpoint=checkpoint(completed=3))
        write_campaign(self.root, {"lane-00": lane})
        self.assertIs(vfr.audit_campaign(self.root, healthy_panels())["ready_to_scale"], False)
        archived = Path(self.tmp.name) / "archived"
        lane = good_lane(checkpoint=checkpoint(UPDATED_BIASES, completed=3), archive_actor=platoon_actor(UPDATED_BIASES))
        write_campaign(archived, {"lane-00": lane})
        receipt = vfr.audit_campaign(archived, healthy_panels())
        self.assertIs(receipt["ready_to_scale"], True, receipt["reasons"])
        self.assertEqual(receipt["lanes"]["lane-00"]["archive_used"], "iteration-1.json")

    def test_receipt_records_input_digests_and_nonfinite_values_become_null(self):
        write_campaign(self.root, {"lane-00": good_lane()})
        panels_path = Path(self.tmp.name) / "panels.json"
        panels_path.write_text(json.dumps(healthy_panels()), encoding="utf-8")
        row = healthy_row()
        row["development_score"] = float("nan")
        write_campaign(Path(self.tmp.name) / "nan", {"lane-00": good_lane(row=row)})
        receipt = vfr.audit_campaign(Path(self.tmp.name) / "nan", healthy_panels(), inputs={"panels": panels_path})
        self.assertIs(receipt["ready_to_scale"], False)
        self.assertEqual(len(receipt["inputs"]["panels"]["sha256"]), 64)
        self.assertIsNone(receipt["lanes"]["lane-00"]["first_update_gate"]["dev_score_delta"])
        json.loads(vfr.receipt_text(receipt))


@unittest.skipUnless(os.name == "nt", "report_output publication requires Windows parent handles")
class CliTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory(prefix="ach1312-cli-")
        self.addCleanup(self.tmp.cleanup)
        self.base = Path(self.tmp.name)
        self.root = self.base / "campaign"
        self.panels = self.base / "panels.json"
        self.panels.write_text(json.dumps(healthy_panels()), encoding="utf-8")
        self.out = self.base / "receipts" / "readiness.json"

    def run_cli(self, *extra, lanes=None):
        if lanes is not None and not self.root.exists():
            write_campaign(self.root, lanes)
        out, err = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            code = vfr.main([str(self.root), "--panels", str(self.panels), *extra])
        return code, out.getvalue(), err.getvalue()

    def test_ready_campaign_writes_receipt_and_exits_zero(self):
        code, _, err = self.run_cli("--json-out", str(self.out), lanes={"lane-00": good_lane()})
        self.assertEqual(code, 0, err)
        receipt = json.loads(self.out.read_text(encoding="utf-8"))
        self.assertIs(receipt["ready_to_scale"], True)
        self.assertEqual(receipt["inputs"]["panels"]["path"], str(self.panels.resolve()))

    def test_not_ready_campaign_writes_false_receipt_and_exits_one(self):
        bad = good_lane(initial=initial_state(NEAR_TIED_BIASES), checkpoint=checkpoint(NEAR_TIED_BIASES))
        code, stdout, _ = self.run_cli("--json-out", str(self.out), "--json", lanes={"lane-00": bad})
        self.assertEqual(code, 1)
        self.assertIs(json.loads(self.out.read_text(encoding="utf-8"))["ready_to_scale"], False)
        self.assertIs(json.loads(stdout)["ready_to_scale"], False)

    def test_threshold_flag_changes_verdict(self):
        code, _, _ = self.run_cli("--min-initial-margin", "5.0", lanes={"lane-00": good_lane()})
        self.assertEqual(code, 1)

    def test_output_inside_campaign_or_over_source_is_refused_and_nothing_written(self):
        write_campaign(self.root, {"lane-00": good_lane()})
        before = tree_listing(self.base)
        inside = self.root / "readiness.json"
        code, _, err = self.run_cli("--json-out", str(inside))
        self.assertEqual(code, 2)
        self.assertIn("refused", err)
        code, _, _ = self.run_cli("--json-out", str(self.panels), "--replace-existing")
        self.assertEqual(code, 2)
        self.assertEqual(tree_listing(self.base), before)

    def test_existing_receipt_requires_explicit_replacement(self):
        self.assertEqual(self.run_cli("--json-out", str(self.out), lanes={"lane-00": good_lane()})[0], 0)
        first = self.out.read_bytes()
        code, _, err = self.run_cli("--json-out", str(self.out))
        self.assertEqual(code, 2)
        self.assertIn("already exists", err)
        self.assertEqual(self.out.read_bytes(), first)
        self.assertEqual(self.run_cli("--json-out", str(self.out), "--replace-existing")[0], 0)

    def test_unreadable_panels_exit_two(self):
        self.panels.write_text("{not json", encoding="utf-8")
        code, _, err = self.run_cli(lanes={"lane-00": good_lane()})
        self.assertEqual(code, 2)
        self.assertIn("cannot read audit inputs", err)

    def test_upper_layer_cli_with_probe_file(self):
        probes = self.base / "probes.json"
        probes.write_text(json.dumps(UPPER_PROBES), encoding="utf-8")
        lane = good_lane(initial=initial_state(upper=True), checkpoint=checkpoint(upper=True))
        code, _, err = self.run_cli("--policy-kind", "upper_layer", "--probes", str(probes),
                                    "--json-out", str(self.out), lanes={"lane-00": lane})
        self.assertEqual(code, 0, err)
        receipt = json.loads(self.out.read_text(encoding="utf-8"))
        self.assertEqual(receipt["policy_kind"], "upper_layer")
        self.assertIn("probes", receipt["inputs"])


if __name__ == "__main__":
    unittest.main()
