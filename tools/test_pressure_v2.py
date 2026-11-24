"""Pure tests for the ACH-1168 pressure-v2 fixtures: no World, native episode, Cargo, training or subprocess."""
import copy
import importlib.util
import json
from pathlib import Path
import unittest
import unittest.mock

HERE = Path(__file__).resolve().parent
V2 = HERE.parent / "examples" / "bar-opening" / "pressure-v2"
SPEC = importlib.util.spec_from_file_location("pressure_v2", V2 / "pressure_v2.py")
pv = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(pv)

CAT = pv.catalog()
FILES = pv.input_hashes()
CASES = {c["id"]: c for c in pv.CASE_ROWS}
RECEIPTS = json.loads((V2 / "preview-receipts.json").read_text(encoding="utf-8"))


def stored(case_id):
    return json.loads((V2 / RECEIPTS["cases"][case_id]["preview"]).read_text(encoding="utf-8"))


def failures(preview, case_id, registered=True):
    receipt = pv.registered_receipt(RECEIPTS, case_id) if registered else None
    return pv.check_preview(preview, CASES[case_id], FILES, CAT, receipt)


def job(definition, kind="build", producer="armcom", after=(), x=0.0, z=0.0):
    return {"after": list(after), "deadline_ticks": 6000, "definition": definition, "facing": "east", "kind": kind,
            "position": {"x": x, "z": z}, "producer_definition": producer}


class Generator(unittest.TestCase):
    def test_committed_files_equal_their_generator_and_pass_every_offline_check(self):
        self.assertEqual(pv.cmd_check(), 0)

    def test_generator_is_deterministic(self):
        base = pv.load(pv.BASE)
        for row in pv.CASE_ROWS:
            self.assertEqual(pv.dump(pv.build_case(base, row)), pv.dump(pv.build_case(base, row)))
        self.assertEqual(pv.build_map(), pv.build_map())

    def test_map_exposes_exactly_one_candidate_forward_node(self):
        nodes = sorted((int(n["x"]), int(n["z"])) for n in pv.load(pv.MAP)["metal_nodes"])
        self.assertEqual(nodes, [(768, 768), (1920, 768), (3328, 3328)])
        original = {(int(n["x"]), int(n["z"])): n for n in pv.load(pv.BASE_MAP)["metal_nodes"]}
        for n in pv.load(pv.MAP)["metal_nodes"]:
            self.assertEqual(n, original[(int(n["x"]), int(n["z"]))])  # real nodes, no invented yields
        cfg = pv.load(V2 / "fe-pressure-risk-on.json")
        self.assertEqual(pv.map_checks(pv.load(pv.MAP), cfg), [])
        crowded = pv.load(pv.BASE_MAP)
        self.assertTrue(pv.map_checks(crowded, cfg))  # the unmodified 13-node map would not be accepted

    def test_matched_pairs_differ_only_in_the_one_intervention(self):
        off, on = (pv.load(V2 / f"fe-pressure-risk-{n}.json") for n in ("off", "on"))
        self.assertNotIn("risk_priced_continuation", off["adaptive_economy"])
        self.assertTrue(on["adaptive_economy"]["risk_priced_continuation"])
        for cfg in (off, on):
            cfg.pop("name")
            cfg["adaptive_economy"].pop("risk_priced_continuation", None)
        self.assertEqual(off, on)

    def test_calibration_has_the_same_builder_side_and_no_opponent_production(self):
        cal, on = pv.load(V2 / "fe-calibration-risk-on.json"), pv.load(V2 / "fe-pressure-risk-on.json")
        self.assertEqual(cal["plans"][0], on["plans"][0])
        self.assertFalse([s for s in cal["plans"][1] if s["kind"] == "produce"])
        self.assertEqual([s["definition"] for s in on["plans"][1] if s["kind"] == "produce"], ["armflea", "armpw", "armpw"])

    def test_no_declared_defense_extra_mex_or_discretionary_addition(self):
        for row in pv.CASE_ROWS:
            cfg = pv.load(V2 / row["file"])
            econ = cfg["adaptive_economy"]
            self.assertEqual((econ["max_expansions"], econ["max_defenses"], econ["max_power_topups"]), (1, 0, 0))
            for plan in cfg["plans"]:
                self.assertEqual([s["definition"] for s in plan if s["definition"] in pv.DEFENSES], [])
                self.assertEqual(sum(s["definition"] == "armmex" for s in plan), 1)

    def test_prior_frozen_cases_are_untouched_and_not_written_by_the_generator(self):
        manifest = pv.load(pv.MANIFEST)
        self.assertTrue(manifest["preserved_prior_cases"])
        for rel, digest in manifest["preserved_prior_cases"].items():
            self.assertEqual(pv.sha(pv.EXAMPLES / rel), digest, rel)
        written = {pv.MAP, pv.CRITERIA, pv.MANIFEST, *(V2 / r["file"] for r in pv.CASE_ROWS)}
        # The source compatibility junction and the generator's canonical data
        # path name the same directory. Resolve each file so a leaf symlink
        # escaping that directory would still fail this containment check.
        self.assertTrue(all(p.resolve().parent == V2.resolve() for p in written))

    def test_manifest_budget_stages_and_attribution_are_prospective(self):
        manifest = pv.load(pv.MANIFEST)
        self.assertEqual((manifest["max_calls"], manifest["max_captures"]), (5, 3))
        self.assertEqual(len(manifest["cases"]), 5)
        self.assertEqual(manifest["stages"]["2"]["runs_only_if"], "both stage-1 pressure cases are conditions_created")
        self.assertIsNone(manifest["executable_sha256"])  # root supplies it at registration
        self.assertEqual(sum(c["capture_replay"] for c in manifest["cases"]), 3)
        text = pv.CRITERIA.read_text(encoding="utf-8")
        for needle in ("written before any native observation", "unsuitable", "censored", "first divergence tick",
                       "enemy", "N3 pressure on the actual project", "ACH-1164"):
            self.assertIn(needle, text.replace("Enemy", "enemy"))


class StoredPreviews(Generator):
    def test_every_stored_effective_plan_satisfies_the_invariants(self):
        for case_id in CASES:
            self.assertEqual(failures(stored(case_id), case_id), [], case_id)

    def test_effective_plan_has_one_scripted_extractor_no_defense_and_no_appended_production(self):
        for case_id, case in CASES.items():
            preview = stored(case_id)
            for side, record in enumerate(preview["sides"]):
                self.assertEqual(record["host_jobs"], record["bootstrap_jobs"])
                self.assertEqual([j["definition"] for j in record["host_jobs"]].count("armmex"), 1)
                self.assertFalse([j for j in record["host_jobs"] if j["definition"] in pv.DEFENSES])
                self.assertEqual(pv.census(record["host_jobs"], "produce"), pv.expected_production(case, side))

    def test_preview_inputs_match_the_case_files(self):
        for case_id in CASES:
            inputs = stored(case_id)["inputs"]
            self.assertEqual((inputs["map_sha256"], inputs["catalog_sha256"], inputs["wind_contract_sha256"]),
                             (FILES["map"], FILES["catalog"], FILES["wind"]))


class NegativeControls(unittest.TestCase):
    """Each invariant must fail on a plausible bad effective plan, including the failure ACH-1150 recorded."""
    case = "fe-pressure-risk-on"

    def mutated(self, change):
        preview = copy.deepcopy(stored(self.case))
        change(preview)
        return failures(preview, self.case)

    def assertFails(self, tag, change):
        found = self.mutated(change)
        self.assertTrue([f for f in found if tag in f], (tag, found))

    def test_appended_army_like_the_frozen_1133_case_fails(self):
        def append(p):
            side = p["sides"][0]
            for i in range(24):
                side["host_jobs"].append(job("armpw", "produce", "armlab", [len(side["host_jobs"]) - 1]))
        self.assertFails("I4", append)

    def test_early_llt_like_the_frozen_1133_case_fails(self):
        def add_llt(p):
            for key in ("bootstrap_jobs", "host_jobs"):
                p["sides"][0][key].append(job("armllt", after=[0]))
        self.assertFails("I3", add_llt)

    def test_a_second_scripted_extractor_fails(self):
        def add_mex(p):
            for key in ("bootstrap_jobs", "host_jobs"):
                p["sides"][0][key].append(job("armmex", after=[0], x=1920.0, z=768.0))
        self.assertFails("I2", add_mex)

    def test_first_extractor_must_be_the_public_home_node(self):
        def move(p):
            for key in ("bootstrap_jobs", "host_jobs"):
                p["sides"][0][key][0]["position"] = {"x": 1920.0, "z": 768.0}
        self.assertFails("I2", move)

    def test_production_census_and_constructor_ancestry(self):
        def drop_escort(p):
            for key in ("bootstrap_jobs", "host_jobs"):
                jobs = p["sides"][0][key]
                jobs.pop(max(i for i, j in enumerate(jobs) if j["definition"] == "armpw"))
        self.assertFails("I5", drop_escort)

        def detach(p):
            for key in ("bootstrap_jobs", "host_jobs"):
                jobs = p["sides"][0][key]
                for j in jobs:
                    if j["definition"] == "armpw":
                        j["after"] = [0]
        self.assertFails("I6", detach)

    def test_input_hash_and_plan_identity_drift(self):
        self.assertFails("I1", lambda p: p["inputs"].__setitem__("map_sha256", "0" * 64))
        self.assertFails("I8", lambda p: p.__setitem__("plan_sha256", "1" * 64))

    def test_energy_and_wind_receipts(self):
        self.assertFails("I7", lambda p: p["wind"].__setitem__("contract_applied", False))
        self.assertFails("I7", lambda p: p["sides"][0]["energy"].__setitem__("early_power", ["armsolar", "armsolar", "armsolar"]))

    def test_dependency_cycles_are_rejected(self):
        def cycle(p):
            for key in ("bootstrap_jobs", "host_jobs"):
                p["sides"][0][key][1]["after"] = [3]
        self.assertFails("I9", cycle)

    def test_opponent_production_is_checked_per_case(self):
        preview = stored("fe-calibration-risk-on")
        self.assertEqual(failures(preview, "fe-calibration-risk-on"), [])
        self.assertTrue([f for f in pv.check_preview(preview, CASES["fe-pressure-risk-on"], FILES, CAT) if "I5" in f])


class DesignEstimates(unittest.TestCase):
    def test_analytic_table_is_labelled_as_estimates_and_matches_the_catalog(self):
        t = pv.table()
        self.assertIn("estimates only", t["note"])
        self.assertAlmostEqual(t["forward_distance_from_commander_start"], 1280.0)
        self.assertAlmostEqual(t["armck_mex_build_seconds_at_full_rate"], 22.5)
        self.assertGreater(t["armpw_travel_seconds_enemy_start_to_forward"], t["armflea_travel_seconds_enemy_start_to_forward"])


class LaunchGate(unittest.TestCase):
    """ACH-1177 review: enforcement point and case-byte binding; fake preview runner, no subprocess."""
    case = "fe-pressure-risk-on"

    def run_gate(self, preview, bound=True):
        real_load = pv.load

        def patched(path):
            data = real_load(path)
            if bound and Path(path) == pv.RECEIPTS:
                data = copy.deepcopy(data)
                for cid, entry in data["cases"].items():
                    entry["case_sha256"] = pv.sha(V2 / CASES[cid]["file"])
            return data

        class Out:
            returncode = 0
            stderr = ""
            stdout = json.dumps(preview)
        with unittest.mock.patch.object(pv, "load", patched):
            return pv.launch_check("unused", self.case, runner=lambda path: Out())

    def test_clean_fresh_preview_passes_and_reports_plan_hash_status(self):
        code, notes = self.run_gate(stored(self.case))
        self.assertEqual(code, 0, notes)
        self.assertIn("plan_sha256 equals the registered receipt", notes[-1])

    def test_unbound_receipt_blocks_launch(self):
        code, notes = self.run_gate(stored(self.case), bound=False)
        self.assertEqual(code, 1)
        self.assertTrue([n for n in notes if "bind the current case bytes" in n])

    def test_drift_in_the_effective_plan_blocks_launch(self):
        drifted = copy.deepcopy(stored(self.case))
        drifted["sides"][0]["host_jobs"].append(job("armllt", after=[0]))
        drifted["sides"][0]["bootstrap_jobs"].append(job("armllt", after=[0]))
        code, notes = self.run_gate(drifted)
        self.assertEqual(code, 1)
        self.assertTrue([n for n in notes if "differs from the registered preview in sides" in n])
        self.assertTrue([n for n in notes if "I3" in n])

    def test_path_specific_plan_hash_alone_does_not_block(self):
        moved = copy.deepcopy(stored(self.case))
        moved["plan_sha256"] = "2" * 64
        code, notes = self.run_gate(moved)
        # I8 compares only against a registered receipt; the gate reports the path-specific difference.
        self.assertEqual(code, 0, notes)
        self.assertIn("path-specific", notes[-1])

    def test_failed_preview_blocks_and_unknown_case_is_refused(self):
        class Bad:
            returncode = 3
            stderr = "boom"
            stdout = ""
        self.assertEqual(pv.launch_check("x", self.case, runner=lambda path: Bad())[0], 1)
        self.assertEqual(pv.launch_check("x", "nope", runner=lambda path: Bad())[0], 2)

    def test_strict_check_fails_receipts_that_do_not_bind_case_bytes(self):
        unbound = [cid for cid, entry in RECEIPTS["cases"].items() if "case_sha256" not in entry]
        if unbound:
            self.assertEqual(pv.cmd_check(strict=False), 0)
            self.assertEqual(pv.cmd_check(strict=True), 1)

    def test_criteria_name_the_enforcement_point_data_source_and_rerun_policy(self):
        text = pv.CRITERIA.read_text(encoding="utf-8")
        for needle in ("launch-check", "unobserved:no_progress_data", "calibration_failed", "infrastructure_failure"):
            self.assertIn(needle, text)


if __name__ == "__main__":
    unittest.main()
