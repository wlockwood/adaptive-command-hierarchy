"""Pure synthetic paired-comparison tests: no existing runs, simulator or training."""
import copy
import hashlib
import importlib.util
import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).parent
SPEC = importlib.util.spec_from_file_location("opening_comparison", HERE / "opening_comparison.py")
cmp = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(cmp)

CATALOG = {"unit_catalog": {
    "cmdr": {"is_builder": True, "is_mobile": True, "metal_make": 2, "energy_make": 30},
    "mex": {"extracts_metal": .001, "is_building": True},
    "tower": {"is_building": True, "simulation": {"weapons": [{"damage": 10}]}},
}}
STARTS = [{"definition": "cmdr", "position": {"x": 100.0, "z": 100.0}},
          {"definition": "cmdr", "position": {"x": 900.0, "z": 900.0}}]
HORIZON = 3000


def economy(generated):
    return {"metal_generated": generated, "energy_generated": 80, "metal_spent": 25, "energy_spent": 250,
            "metal_stored": 1000, "energy_stored": 900, "metal_overflow": 3, "energy_overflow": 4,
            "idle_builder_seconds": 5, "stalled_build_power_seconds": 6}


def run_dir(root, *, generated=40, layout="A", starts=None, seed=5, horizon=HORIZON, config_extra=None,
            map_identity="fnv1a64:aaaa", catalog_identity=None, executable="fnv1a64:exe", casualties=None,
            drop_temporal=False, observed=None, damage_events=3, max_ticks=None, unattributed=None,
            lost_cost=25, scoring_weight=1.0, defenses=0, rejected=0, catalog_extra=None):
    root.mkdir(parents=True)
    cat = root / "catalog.json"
    catalog = copy.deepcopy(CATALOG)
    catalog["unit_catalog"].update(catalog_extra or {})
    cat.write_text(json.dumps(catalog), encoding="utf-8")
    config = {"catalog_path": str(cat), "name": f"run-{root.name}", "seed": seed, "max_ticks": max_ticks or horizon,
              "starts": starts or STARTS, "map_size": {"x": 1000.0, "z": 1000.0},
              "starting_resources": {"metal": 1000.0, "energy": 1000.0},
              "temporal_scoring": {"weights": {"combat_dps": scoring_weight}, "normalizers": {"combat_dps": 30000.0}},
              "adaptive_economy": {"max_defenses": 2, "risk_priced_continuation": False}}
    config.update(config_extra or {})
    manifest = {"schema_version": 1, "resolved_config": config, "map_identity": map_identity,
                "native_map_identity": "fnv1a64:native", "executable_identity": executable,
                "checkpoint_interval_ticks": 1800, "executable": str(root / "x.exe"),
                "catalog_identity": catalog_identity or "sha256:" + hashlib.sha256(cat.read_bytes()).hexdigest()}
    sides = []
    for side in (0, 1):
        jobs = [{"job": 1 + side * 100, "builder": side + 1, "definition": "mex", "frame": side + 10,
                 "state": "lost", "spent": {"metal": lost_cost, "energy": 250}, "completed_tick": 400,
                 "first_income_tick": 410, "productive_ticks": 100}]
        for index in range(defenses):
            jobs.append({"job": 10 + index + side * 100, "builder": side + 1, "definition": "tower", "frame": 50 + index,
                         "state": "completed", "spent": {"metal": 90, "energy": 0}, "completed_tick": 900})
        entry = {"side": side, "initial_resources": {"metal": 1000, "energy": 1000}, "economy": economy(generated),
                 "generation": [{"unit": side + 1, "definition": "cmdr", "generated": {"metal": 30, "energy": 80}}],
                 "jobs": jobs, "rejected": rejected, "unresolved": 0, "plan_completed": False, "objectives": [],
                 "builder_utilization": {"productive_builder_seconds": 20 + side, "travel_builder_seconds": 15,
                                         "unassigned_builder_seconds": 5, "assigned_nonproductive_builder_seconds": 1,
                                         "productive_build_power_seconds": 2000, "available_build_power_seconds": 4000,
                                         "health_repaired": 0, "metal_reclaimed": 0, "energy_reclaimed": 0}}
        if not drop_temporal:
            entry["temporal"] = {
                "schema_version": 1, "ticks_per_second": 30, "observed_through_tick": observed or horizon,
                "elapsed_seconds": horizon / 30, "cumulative_generated": {"metal": 40, "energy": 80},
                "cumulative_overflow": {"metal": 3, "energy": 4}, "usable_generated": {"metal": 37, "energy": 76},
                "metal_generated_time": 2100, "energy_generated_time": 4200, "metal_usable_time": generated * 50,
                "energy_usable_time": 4000, "metal_overflow_time": 150, "energy_overflow_time": 200,
                "combat_dps_seconds": 500 + generated, "combat_hp_seconds": 7000}
        sides.append(entry)
    samples = [{"tick": tick, "sides": [{"side": s, "economy": economy(generated + tick / 100), "income": {"metal": 2, "energy": 30}, "jobs": []}
                                       for s in (0, 1)]} for tick in (1800,)]
    referee = {"native_combat_enabled": True, "damage_events": damage_events, "damage_received": [1, 2],
               "destroyed_units": [], "casualties": casualties if casualties is not None else [
                   {"tick": 500, "unit": 1, "side": 0, "definition": "mex", "role": "structure",
                    "source_cost": {"metal": 50, "energy": 500}},
                   {"tick": 900, "unit": 2, "side": 1, "definition": "cmdr", "role": "combat",
                    "source_cost": {"metal": 270, "energy": 3100}}],
               "unattributed_casualties": unattributed or []}
    result = {"schema_version": 1, "name": "x", "seed": seed, "ticks": horizon, "issued_actions": 4,
              "rejected_actions": 0, "events": [], "sides": sides, "samples": samples, "referee": referee}
    (root / "manifest.json").write_text(json.dumps(manifest), encoding="utf-8")
    (root / "result.json").write_text(json.dumps(result), encoding="utf-8")
    return root


def reversed_starts():
    return list(reversed(STARTS))


def pairs_doc(pairs, layouts=None, **extra):
    doc = {"format": cmp.FORMAT, "schema_version": 1, "id": "t",
           "registered": {"horizon_tick": HORIZON},
           "intentional_differences": ["resolved_config.adaptive_economy.risk_priced_continuation"],
           "layouts": layouts or [{"id": "A", "split": "held_out"}], "pairs": pairs}
    doc.update(extra)
    return doc


def pair(pid, base, cand, layout="A"):
    return {"id": pid, "layout": layout, "baseline": {"run": str(base)}, "candidate": {"run": str(cand)}}


ARM = {"adaptive_economy": {"max_defenses": 2, "risk_priced_continuation": True}}


class ComparisonTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.root = Path(self.temp.name)
        self.addCleanup(self.temp.cleanup)

    def build(self, doc):
        path = self.root / "pairs.json"
        path.write_text(json.dumps(doc), encoding="utf-8")
        return cmp.build_comparison(path)

    def codes(self, record):
        return {p["code"] for p in record["problems"]}

    def test_valid_pair_reports_signed_vector_deltas_without_scalar(self):
        base = run_dir(self.root / "b", generated=40)
        cand = run_dir(self.root / "c", generated=55, config_extra=ARM, lost_cost=10, rejected=0)
        card = self.build(pairs_doc([pair("p", base, cand)]))
        rec = card["pairs"][0]
        self.assertEqual(rec["status"], "valid", rec["problems"])
        side0 = rec["deltas"]["0"]
        self.assertEqual(side0["horizon.metal.generated"]["delta"], 15)
        self.assertEqual(side0["integral.metal.usable_seconds"]["delta"], 15 * 50)
        self.assertEqual(side0["combat.dps_seconds"]["delta"], 15)
        self.assertEqual(side0["sunk.metal.total"]["delta"], -15)
        self.assertEqual(side0["builder.productive_seconds"]["baseline"], 20)
        self.assertEqual(rec["deltas"]["1"]["builder.productive_seconds"]["baseline"], 21)
        self.assertEqual(side0["loss.count.total"]["delta"], 0)
        self.assertEqual(side0["loss.count.structure"]["baseline"], 1)
        self.assertEqual(rec["deltas"]["1"]["loss.source_cost.metal"]["baseline"], 270)
        self.assertEqual(side0["jobs.rejected"]["delta"], 0)
        self.assertEqual(side0["checkpoint.1800.metal.generated"]["delta"], 15)
        self.assertEqual([d["path"] for d in rec["intentional_differences"]],
                         ["resolved_config.adaptive_economy.risk_priced_continuation"])
        text = json.dumps(card)
        for forbidden in ("combined_score", "rank_order", "winner"):
            self.assertNotIn(forbidden, text)
        self.assertEqual(card["cross_panel_ranking"], "refused")
        self.assertFalse(rec["claims"]["defense_value_proof"])

    def test_undeclared_branch_setting_is_accidental_drift(self):
        base = run_dir(self.root / "b")
        drift = {"adaptive_economy": {"max_defenses": 5, "risk_priced_continuation": True}}
        cand = run_dir(self.root / "c", config_extra=drift)
        rec = self.build(pairs_doc([pair("p", base, cand)]))["pairs"][0]
        self.assertEqual(rec["status"], "invalid")
        self.assertIn("config_drift", self.codes(rec))
        self.assertIsNone(rec["deltas"])

    def test_mismatched_source_catalog_map_seed_and_layout_are_invalid(self):
        base = run_dir(self.root / "b")
        cases = {
            "source_mismatch": dict(executable="fnv1a64:other"),
            "identity_mismatch:map": dict(map_identity="fnv1a64:bbbb"),
            "identity_mismatch:seed": dict(seed=6),
            "identity_mismatch:catalog": dict(catalog_extra={"extra": {"is_building": True}}),
            "identity_mismatch:layout": dict(starts=[STARTS[0], {"definition": "cmdr", "position": {"x": 5.0, "z": 5.0}}]),
            "identity_mismatch:scoring": dict(scoring_weight=2.0),
            "identity_mismatch:resource": dict(config_extra={**ARM, "starting_resources": {"metal": 2000.0, "energy": 1000.0}}),
        }
        for index, (code, kwargs) in enumerate(cases.items()):
            kwargs.setdefault("config_extra", ARM)
            cand = run_dir(self.root / f"c{index}", **kwargs)
            rec = self.build(pairs_doc([pair("p", base, cand)]))["pairs"][0]
            self.assertEqual(rec["status"], "invalid", code)
            self.assertIn(code, self.codes(rec), (code, rec["problems"]))
            self.assertIsNone(rec["deltas"])

    def test_source_difference_is_allowed_only_when_declared(self):
        base = run_dir(self.root / "b")
        cand = run_dir(self.root / "c", executable="fnv1a64:new", config_extra=ARM)
        declared = pairs_doc([pair("p", base, cand)])
        declared["intentional_differences"].append("manifest.executable_identity")
        self.assertEqual(self.build(declared)["pairs"][0]["status"], "valid")

    def test_protected_identity_cannot_be_declared_intentional(self):
        base = run_dir(self.root / "b")
        cand = run_dir(self.root / "c", seed=9, config_extra=ARM)
        for path in ("resolved_config.seed", "resolved_config", "manifest.map_identity",
                     "resolved_config.temporal_scoring.weights", "resolved_config.starts.0"):
            doc = pairs_doc([pair("p", base, cand)])
            doc["intentional_differences"] = [path]
            with self.assertRaises(ValueError, msg=path):
                self.build(doc)

    def test_partial_and_horizon_mismatched_runs_are_invalid(self):
        base = run_dir(self.root / "b")
        partial = run_dir(self.root / "p1", config_extra=ARM, observed=1500)
        self.assertIn("partial_run", self.codes(self.build(pairs_doc([pair("p", base, partial)]))["pairs"][0]))
        short = run_dir(self.root / "p2", config_extra=ARM, max_ticks=6000)  # stopped before its registered horizon
        self.assertIn("partial_run", self.codes(self.build(pairs_doc([pair("p", base, short)]))["pairs"][0]))
        other = run_dir(self.root / "p3", config_extra=ARM, horizon=2400)
        other_base = run_dir(self.root / "p4", horizon=2400)
        rec = self.build(pairs_doc([pair("p", other_base, other)]))["pairs"][0]
        self.assertIn("horizon_mismatch", self.codes(rec))
        self.assertEqual(rec["status"], "invalid")
        unreadable = self.root / "gone"
        rec = self.build(pairs_doc([pair("p", base, unreadable)]))["pairs"][0]
        self.assertEqual(rec["status"], "invalid")
        self.assertIn("unreadable_evidence", self.codes(rec))

    def test_registered_contract_pins_arms(self):
        base = run_dir(self.root / "b")
        cand = run_dir(self.root / "c", config_extra=ARM)
        doc = pairs_doc([pair("p", base, cand)])
        doc["registered"]["catalog_identity"] = "fnv1a64:0123456789abcdef"
        rec = self.build(doc)["pairs"][0]
        self.assertIn("registered_mismatch", self.codes(rec))

    def test_missing_metrics_stay_unknown_not_zero(self):
        base = run_dir(self.root / "b")
        cand = run_dir(self.root / "c", config_extra=ARM, drop_temporal=True)
        rec = self.build(pairs_doc([pair("p", base, cand)]))["pairs"][0]
        self.assertEqual(rec["status"], "valid", rec["problems"])
        for name in ("integral.metal.usable_seconds", "combat.dps_seconds", "combat.hp_seconds"):
            item = rec["deltas"]["0"][name]
            self.assertIsNone(item["delta"], name)
            self.assertIsNone(item["candidate"])
            self.assertIn("candidate", item["unknown"])
        self.assertIsNotNone(rec["deltas"]["0"]["horizon.metal.generated"]["delta"])
        self.assertGreater(rec["unknown_metrics"], 0)

    def test_missing_casualty_channel_and_unattributed_losses_are_unknown(self):
        base = run_dir(self.root / "b")
        cand = run_dir(self.root / "c", config_extra=ARM)
        result = json.loads((cand / "result.json").read_text())
        del result["referee"]["casualties"]
        (cand / "result.json").write_text(json.dumps(result))
        rec = self.build(pairs_doc([pair("p", base, cand)]))["pairs"][0]
        self.assertIsNone(rec["deltas"]["0"]["loss.count.total"]["delta"])
        self.assertIsNone(rec["deltas"]["0"]["loss.source_cost.metal"]["delta"])
        lower = run_dir(self.root / "d", config_extra=ARM, unattributed=[{"unit": 9, "tick": 10}])
        rec = self.build(pairs_doc([pair("p", base, lower)]))["pairs"][0]
        self.assertIsNone(rec["deltas"]["1"]["loss.count.total"]["delta"])
        self.assertIn("unattributed", rec["deltas"]["1"]["loss.count.total"]["unknown"])

    def test_zero_casualties_in_a_recorded_channel_is_a_true_zero(self):
        base = run_dir(self.root / "b", casualties=[])
        cand = run_dir(self.root / "c", config_extra=ARM, casualties=[])
        rec = self.build(pairs_doc([pair("p", base, cand)]))["pairs"][0]
        item = rec["deltas"]["0"]["loss.count.total"]
        self.assertEqual((item["baseline"], item["delta"]), (0, 0))
        self.assertFalse(rec["claims"]["defense_value_proof"])

    def test_job_counter_disagreement_invalidates_pair(self):
        base = run_dir(self.root / "b")
        cand = run_dir(self.root / "c", config_extra=ARM)
        result = json.loads((cand / "result.json").read_text())
        result["sides"][0]["rejected"] = 2  # no job is in the rejected state
        (cand / "result.json").write_text(json.dumps(result))
        rec = self.build(pairs_doc([pair("p", base, cand)]))["pairs"][0]
        self.assertIn("job_counter_inconsistent", self.codes(rec))
        self.assertEqual(rec["status"], "invalid")

    def test_saturated_defense_and_no_pressure_are_not_proof(self):
        base = run_dir(self.root / "b", defenses=2, damage_events=0)
        cand = run_dir(self.root / "c", config_extra=ARM, defenses=2, damage_events=0)
        rec = self.build(pairs_doc([pair("p", base, cand)]))["pairs"][0]
        self.assertTrue(rec["context"]["defense_budget"]["candidate"][0]["budget_saturated"])
        self.assertFalse(rec["context"]["pressure_present"])
        self.assertFalse(rec["claims"]["defense_value_proof"])
        joined = " ".join(rec["claims"]["reasons"])
        self.assertIn("saturated defense", joined)
        self.assertIn("nothing tested it", joined)

    def test_side_reversal_is_matched_and_checked_for_orientation(self):
        layouts = [{"id": "A", "split": "held_out"}, {"id": "A-rev", "split": "held_out", "reversal_of": "A"}]
        base = run_dir(self.root / "b")
        cand = run_dir(self.root / "c", generated=55, config_extra=ARM)
        rbase = run_dir(self.root / "rb", starts=reversed_starts())
        rcand = run_dir(self.root / "rc", generated=55, starts=reversed_starts(), config_extra=ARM)
        card = self.build(pairs_doc([pair("p", base, cand), pair("r", rbase, rcand, "A-rev")], layouts))
        self.assertTrue(card["all_pairs_valid"], [r["problems"] for r in card["pairs"]])
        check = card["reversal_checks"][0]
        metric = check["metrics"]["horizon.metal.generated"]
        self.assertEqual(metric["start_slot_deltas"], [[15, 15], [15, 15]])
        self.assertTrue(metric["orientation_consistent"])
        # A reversal whose starts are not the exact swap is rejected.
        bad_base = run_dir(self.root / "xb", starts=STARTS)
        bad_cand = run_dir(self.root / "xc", starts=STARTS, config_extra=ARM)
        card = self.build(pairs_doc([pair("p", base, cand), pair("r", bad_base, bad_cand, "A-rev")], layouts))
        bad = next(r for r in card["pairs"] if r["id"] == "r")
        self.assertIn("reversal_mismatch", self.codes(bad))
        self.assertFalse(card["reversal_checks"])

    def test_orientation_inconsistent_when_reversal_flips_sign(self):
        layouts = [{"id": "A", "split": "held_out"}, {"id": "A-rev", "split": "held_out", "reversal_of": "A"}]
        base = run_dir(self.root / "b")
        cand = run_dir(self.root / "c", generated=55, config_extra=ARM)
        rbase = run_dir(self.root / "rb", generated=55, starts=reversed_starts())
        rcand = run_dir(self.root / "rc", generated=40, starts=reversed_starts(), config_extra=ARM)
        check = self.build(pairs_doc([pair("p", base, cand), pair("r", rbase, rcand, "A-rev")], layouts))["reversal_checks"][0]
        self.assertFalse(check["metrics"]["horizon.metal.generated"]["orientation_consistent"])

    def test_seed_only_or_reversal_split_leaks_whole_layout(self):
        layouts = [{"id": "A", "split": "training"}, {"id": "A-seed2", "split": "held_out"}]
        base = run_dir(self.root / "b")
        cand = run_dir(self.root / "c", config_extra=ARM)
        base2 = run_dir(self.root / "b2", seed=6)
        cand2 = run_dir(self.root / "c2", seed=6, config_extra=ARM)
        card = self.build(pairs_doc([pair("p", base, cand), pair("q", base2, cand2, "A-seed2")], layouts))
        self.assertIn("split_leakage", {p["code"] for p in card["manifest_problems"]})
        self.assertFalse(card["all_pairs_valid"])
        self.assertTrue(all("split_leakage" in self.codes(r) for r in card["pairs"]))
        self.assertFalse(card["evaluation"]["held_out_evidence_present"])
        # Distinct whole layouts in different splits are fine.
        other = run_dir(self.root / "b3", map_identity="fnv1a64:zzzz", seed=6)
        other_c = run_dir(self.root / "c3", map_identity="fnv1a64:zzzz", seed=6, config_extra=ARM)
        card = self.build(pairs_doc([pair("p", base, cand), pair("q", other, other_c, "A-seed2")], layouts))
        self.assertTrue(card["all_pairs_valid"])
        self.assertTrue(card["evaluation"]["held_out_evidence_present"])
        self.assertEqual(card["evaluation"]["held_out_pairs_valid"], ["q"])

    def test_training_pairs_are_never_reported_as_held_out(self):
        base = run_dir(self.root / "b")
        cand = run_dir(self.root / "c", config_extra=ARM)
        card = self.build(pairs_doc([pair("p", base, cand)], [{"id": "A", "split": "training"}]))
        self.assertFalse(card["evaluation"]["held_out_evidence_present"])
        self.assertEqual(card["panels"][0]["splits"]["training"]["evidence"], "not_held_out")

    def test_incompatible_contracts_form_separate_panels(self):
        layouts = [{"id": "A", "split": "held_out"}, {"id": "B", "split": "held_out"}]
        a_base, a_cand = run_dir(self.root / "ab"), run_dir(self.root / "ac", config_extra=ARM)
        # Same horizon but a different pre-registered scoring contract in both arms of layout B.
        b_base = run_dir(self.root / "bb", map_identity="fnv1a64:b", scoring_weight=2.0)
        b_cand = run_dir(self.root / "bc", map_identity="fnv1a64:b", scoring_weight=2.0, config_extra=ARM)
        card = self.build(pairs_doc([pair("a", a_base, a_cand), pair("b", b_base, b_cand, "B")], layouts))
        self.assertEqual(len(card["panels"]), 2)
        self.assertEqual({tuple(p["pairs"]) for p in card["panels"]}, {("a",), ("b",)})
        self.assertEqual(card["cross_panel_ranking"], "refused")

    def test_cli_writes_new_dir_and_refuses_overwrite(self):
        base = run_dir(self.root / "b")
        cand = run_dir(self.root / "c", config_extra=ARM)
        path = self.root / "pairs.json"
        path.write_text(json.dumps(pairs_doc([pair("p", base, cand)])), encoding="utf-8")
        out = self.root / "out"
        done = subprocess.run([sys.executable, str(HERE / "opening_comparison.py"), "--pairs", str(path), "--out", str(out)],
                              capture_output=True, text=True)
        self.assertEqual(done.returncode, 0, done.stderr)
        data = json.loads((out / "comparison.json").read_text())
        self.assertEqual(data["pairs"][0]["status"], "valid")
        self.assertIn("Paired opening comparison", (out / "report.md").read_text())
        before = (out / "comparison.json").read_bytes()
        again = subprocess.run([sys.executable, str(HERE / "opening_comparison.py"), "--pairs", str(path), "--out", str(out)],
                               capture_output=True, text=True)
        self.assertEqual(again.returncode, 1)
        self.assertEqual(before, (out / "comparison.json").read_bytes())
        # An invalid pair still writes a report but exits 3 and reports no deltas.
        drift = run_dir(self.root / "d", seed=77, config_extra=ARM)
        path.write_text(json.dumps(pairs_doc([pair("p", base, drift)])), encoding="utf-8")
        bad = subprocess.run([sys.executable, str(HERE / "opening_comparison.py"), "--pairs", str(path), "--out", str(self.root / "out2")],
                             capture_output=True, text=True)
        self.assertEqual(bad.returncode, 3)
        self.assertIn("INVALID", (self.root / "out2" / "report.md").read_text())

    def test_stale_scorecard_is_rejected_and_matching_one_is_consumed(self):
        base = run_dir(self.root / "b")
        cand = run_dir(self.root / "c", config_extra=ARM)
        scorecard = cmp._scorecard()
        card = scorecard.build_scorecard([cand])
        path = self.root / "card.json"
        path.write_text(json.dumps(card))
        doc = pairs_doc([pair("p", base, cand)])
        doc["pairs"][0]["candidate"]["scorecard"] = str(path)
        self.assertEqual(self.build(doc)["pairs"][0]["status"], "valid")
        result = json.loads((cand / "result.json").read_text())
        result["issued_actions"] = 99
        (cand / "result.json").write_text(json.dumps(result))
        self.assertIn("stale_scorecard", self.codes(self.build(doc)["pairs"][0]))

    def test_malformed_manifest_is_refused(self):
        base = run_dir(self.root / "b")
        for bad in ({"format": "other"}, {"pairs": []}, {"registered": {"horizon_tick": 99999}}):
            doc = pairs_doc([pair("p", base, self.root / "c")])
            doc.update(bad)
            with self.assertRaises(ValueError):
                self.build(doc)
        doc = pairs_doc([pair("p", base, base)])
        with self.assertRaises(ValueError):
            self.build(doc)


if __name__ == "__main__":
    unittest.main()
