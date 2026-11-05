"""ACH-1210: mechanical opening evidence. Pure: synthetic actual-schema World results, a synthetic qualification
directory, and (when present) the retained ACH-1208 curriculum-v2 results read-only. No Cargo, native process,
preview, World or optimizer."""
import copy
import json
from pathlib import Path
import tempfile
import unittest

import opening_mechanical_evidence as evidence

REPO = Path(__file__).resolve().parent.parent
REAL = REPO / "runs" / "ach-1208" / "curriculum-qualification-v2"
CATALOG = {"unit_catalog": {"armpw": {"simulation": {"radius": 11.0}}, "armlab": {"simulation": {"radius": 42.0}},
                            "armmex": {"simulation": {"radius": 12.0}}}}
FACTORY, PRODUCT, PEER, FAR = 4294967308, 4294967331, 4294967329, 4294967400


def event(side, job, tick, kind):
    return {"side": side, "event": {"job": job, "tick": tick, "kind": kind}}


def full_history(side, job, project, frame, placed, completed, activated):
    return [event(side, job, placed - 2, "dispatched"), event(side, job, placed - 1, "accepted"),
            event(side, job, placed, {"ordered": {"project": project}}),
            event(side, job, placed, {"placed": {"project": project, "frame": frame}}),
            event(side, job, completed, {"completed": {"project": project, "frame": frame}}),
            event(side, job, activated, {"activated": {"frame": frame}})]


def job(number, builder=4294967300, definition="armmex", state="completed", progress=1.0, project=1, frame=100,
        activated=True, completed_tick=500, **extra):
    row = {"job": number, "builder": builder, "definition": definition, "project": project, "frame": frame, "state": state,
           "progress": progress, "spent": {"metal": 1.0, "energy": 2.0}, "activated": activated, "productive": True,
           "generated": {"metal": 9.0, "energy": 9.0}, "completed_tick": completed_tick, "first_income_tick": 501,
           "productive_ticks": 100, "censored": False, "requested_position": None, "requested_facing": None,
           "siting_reason": None}
    row.update(extra)
    return row


def unit(number, definition, x, active=True):
    return {"unit": number, "definition": definition, "role": "combat", "position": {"x": x, "z": 3360.0}, "health": 370.0,
            "max_health": 370.0, "active": active, "source_cost": {"metal": 1.0, "energy": 1.0}, "owner": 3, "epoch": 1,
            "platoon": None, "shots_fired": 7}


def corridor(factory=FACTORY):
    return {"factory": factory, "factory_position": {"x": 2976.0, "z": 3360.0}, "facing": "west", "movement_class": "bot2",
            "radius": 29.5, "release_prefix": [{"x": 2952.0, "z": 3360.0}], "release_radius": 13.5, "apron": {}, "waypoints": []}


def side(number, jobs, decisions=(), units=(), corridors=(), unresolved=0, rejected=0, egress=True):
    row = {"side": number, "initial_resources": {"metal": 1.0, "energy": 1.0}, "economy": {"metal_generated": 5.0},
           "jobs": jobs, "rejected": rejected, "unresolved": unresolved, "units": list(units),
           "economic_decisions": list(decisions), "temporal_score": {"total": 3.5}, "objectives": [{"x": 1}],
           "mission_closures": [{"y": 2}], "builder_utilization": {"productive_builder_seconds": 4.0}}
    if egress:
        row["factory_egress"] = {"allowed": True, "reason": "ok", "stats": {}, "corridors": list(corridors)}
    return row


def result(sides, events=(), rejected_actions=0, ticks=9000):
    return {"schema_version": 1, "name": "case", "seed": 1, "ticks": ticks, "sides": sides, "events": list(events),
            "issued_actions": 10, "rejected_actions": rejected_actions, "samples": [{"tick": 1}], "decisions": [],
            "referee": {"damage_events": 3, "damage_received": [1.0, 2.0]}}


def decision(tick, jobnumber, text):
    return {"tick": tick, "job": jobnumber, "builder": 1, "definition": "armmex", "position": {"x": 1.0, "z": 2.0},
            "decision": text}


def classes(report):
    return sorted(f["class"] for f in report["findings"])


def of(report, name):
    return [f for f in report["findings"] if f["class"] == name]


class Classification(unittest.TestCase):
    def test_an_exact_factory_release_witness_is_recognized_and_a_later_loss_does_not_erase_it(self):
        released = job(7, builder=FACTORY, definition="armpw", state="lost", project=34, frame=PRODUCT, completed_tick=600)
        events = full_history(0, 7, 34, PRODUCT, 400, 600, 601)
        report = evidence.classify_world(result([side(0, [released], corridors=[corridor()]), side(1, [])], events), CATALOG)
        witness = of(report, "exact_history_witness")[0]
        self.assertEqual((witness["witness_kind"], witness["placed_tick"], witness["completed_tick"], witness["activated_tick"]),
                         ("factory_release", 400, 600, 601))
        self.assertTrue(of(report, "later_loss_after_release")[0]["release_stands"])
        self.assertEqual(of(report, "censored_pre_release_loss"), [])

    def test_a_loss_without_exact_history_is_censored_with_an_unknown_cause(self):
        lost = job(8, state="lost", completed_tick=None, activated=False)
        report = evidence.classify_world(result([side(0, [lost]), side(1, [])], [event(0, 8, 10, "dispatched")]))
        self.assertEqual(of(report, "censored_pre_release_loss")[0]["cause"], "unknown")
        self.assertEqual(of(report, "exact_history_witness"), [])

    def test_progress_one_is_not_release_and_the_blocker_is_labelled_an_inference(self):
        stuck = job(14, builder=FACTORY, definition="armpw", state="progressing", progress=1.0, project=34, frame=PRODUCT,
                    activated=False, completed_tick=None, censored=True)
        units = [unit(PRODUCT, "armpw", 2923.0, active=False), unit(PEER, "armpw", 2901.0), unit(FAR, "armpw", 2000.0),
                 unit(FACTORY, "armlab", 2976.0)]
        events = [event(0, 14, 4598, "dispatched"), event(0, 14, 4599, "accepted"),
                  event(0, 14, 4600, {"ordered": {"project": 34}}), event(0, 14, 4600, {"placed": {"project": 34, "frame": PRODUCT}})]
        report = evidence.classify_world(result([side(0, [stuck], units=units, corridors=[corridor()]), side(1, [])], events), CATALOG)
        finding = of(report, "full_work_unreleased_product")[0]
        self.assertEqual((finding["basis"], finding["engine_failure"], finding["completed_tick"]), ("recorded_fact", True, None))
        self.assertEqual(of(report, "exact_history_witness"), [])
        inference = finding["blocker_inference"]
        self.assertEqual(inference["basis"], "source_backed_inference")
        self.assertEqual([b["unit"] for b in inference["own_active_bodies_at_or_inside_contact_distance"]], [PEER])
        self.assertIn("not a recorded collision reason", inference["note"])

    def test_the_blocker_inference_is_unavailable_not_guessed_without_a_catalog_or_product_pose(self):
        stuck = job(14, builder=FACTORY, definition="armpw", state="progressing", progress=1.0, frame=PRODUCT, activated=False,
                    completed_tick=None)
        missing_pose = evidence.classify_world(result([side(0, [stuck]), side(1, [])], []), CATALOG)
        self.assertFalse(of(missing_pose, "full_work_unreleased_product")[0]["blocker_inference"]["available"])
        no_catalog = evidence.classify_world(
            result([side(0, [stuck], units=[unit(PRODUCT, "armpw", 1.0, active=False)]), side(1, [])], []), None)
        self.assertEqual(of(no_catalog, "full_work_unreleased_product")[0]["blocker_inference"]["reason"], "catalog radius unavailable")

    def test_predispatch_deferrals_are_not_engine_failures_and_admissions_are_not_findings(self):
        decisions = [decision(10, 3, "site admission: NeedsReposition"), decision(40, 3, "site admission: NeedsReposition"),
                     decision(50, 4, "site admission: NoRoute"), decision(60, 5, "site admission: UnsafeThreat"),
                     decision(70, 6, "site admission: HomeClear"), decision(80, 7, "site admission: EscortedClear"),
                     decision(90, 8, "factory egress deferred: pad blocked"), decision(95, 9, "site admission: Novel")]
        report = evidence.classify_world(result([side(0, [], decisions), side(1, [])], []))
        deferrals = {f["subtype"]: f for f in of(report, "predispatch_deferral")}
        self.assertEqual(set(deferrals), {"NeedsReposition", "NoRoute", "UnsafeThreat", "factory_egress_deferred", "other:Novel"})
        self.assertTrue(all(f["engine_failure"] is False for f in deferrals.values()))
        self.assertEqual((deferrals["NeedsReposition"]["observations"], deferrals["NeedsReposition"]["first_tick"],
                          deferrals["NeedsReposition"]["last_tick"]), (2, 10, 40))
        self.assertEqual(report["admitted_decisions"], 2)
        self.assertEqual(of(report, "submitted_native_rejection"), [])
        self.assertEqual(of(report, "full_work_unreleased_product"), [])

    def test_a_submitted_native_rejection_keeps_an_unknown_reason_and_an_occupancy_inference_is_separate(self):
        rejected = job(44, state="rejected", progress=0.0, project=None, frame=None, activated=False, completed_tick=None,
                       requested_position={"x": 2304.0, "z": 2176.0}, requested_facing="east")
        owner = job(1000043, project=30, frame=200, completed_tick=4849, requested_position={"x": 2304.0, "z": 2176.0})
        events = [event(0, 44, 4860, "dispatched"), event(0, 44, 4861, "rejected")] + full_history(1, 1000043, 30, 200, 4175, 4849, 4850)
        report = evidence.classify_world(result([side(0, [rejected]), side(1, [owner])], events, rejected_actions=1))
        finding = of(report, "submitted_native_rejection")[0]
        self.assertEqual((finding["native_reason"], finding["accepted"], finding["rejected_ticks"]), ("unknown", False, [4861]))
        self.assertEqual(finding["candidate_explanation"]["basis"], "source_backed_inference")
        self.assertEqual(finding["candidate_explanation"]["other_job"], 1000043)
        self.assertNotIn("PlacementRejected", json.dumps(report))
        alone = evidence.classify_world(result([side(0, [rejected]), side(1, [])], events[:2], rejected_actions=1))
        self.assertEqual(of(alone, "submitted_native_rejection")[0]["candidate_explanation"], {"basis": "unknown", "available": False})

    def test_a_generic_completed_state_without_exact_history_is_not_a_completion(self):
        claimed = job(9, state="completed", completed_tick=500)
        no_events = evidence.classify_world(result([side(0, [claimed]), side(1, [])], []))
        self.assertEqual(of(no_events, "completion_without_exact_history")[0]["job"], 9)
        self.assertEqual(of(no_events, "exact_history_witness"), [])
        wrong_tick = full_history(0, 9, 1, 100, 400, 499, 501)  # Completed at 499, the job says 500
        self.assertEqual(of(evidence.classify_world(result([side(0, [claimed]), side(1, [])], wrong_tick)), "exact_history_witness"), [])
        truncated = full_history(0, 9, 1, 100, 400, 500, 501)[:-1]  # no Activated
        report = evidence.classify_world(result([side(0, [claimed]), side(1, [])], truncated))
        self.assertEqual(of(report, "exact_history_witness"), [])
        self.assertTrue(of(report, "completion_without_exact_history"))
        wrong_frame = full_history(0, 9, 1, 999, 400, 500, 501)
        self.assertEqual(of(evidence.classify_world(result([side(0, [claimed]), side(1, [])], wrong_frame)), "exact_history_witness"), [])

    def test_absent_and_unresolved_evidence_is_reported_as_censored_never_as_a_pass(self):
        report = evidence.classify_world(result([side(0, [], unresolved=2, egress=False), side(1, [job(1)])], []))
        whats = {f["what"] for f in of(report, "censored_or_absent")}
        self.assertIn("unresolved construction evidence", whats)
        self.assertIn("factory egress proof absent", whats)
        self.assertIn("no job has exact Placed/Completed/Activated history", whats)
        no_jobs = copy.deepcopy(result([side(0, [], egress=False), side(1, [])], []))
        del no_jobs["sides"][0]["jobs"]
        self.assertIn("construction job evidence missing", {f["what"] for f in of(evidence.classify_world(no_jobs), "censored_or_absent")})

    def test_malformed_input_is_a_finding_not_an_exception(self):
        good = result([side(0, []), side(1, [])], [])
        broken = [None, [], {}, dict(good, ticks="9000"), dict(good, events=None), dict(good, sides=[side(0, [])]),
                  dict(good, events=[{"side": 0, "event": {"job": "x", "tick": 1, "kind": "dispatched"}}]),
                  dict(good, sides=[side(0, []), dict(side(1, []), jobs="nope")])]
        for value in broken:
            report = evidence.classify_world(value)
            self.assertEqual(classes(report), ["malformed_input"], value)
            self.assertIsNone(report["findings"][0]["engine_failure"])

    def test_no_fitness_or_referee_field_can_influence_the_output(self):
        base = result([side(0, [job(7, builder=FACTORY, definition="armpw", project=34, frame=PRODUCT, completed_tick=600)],
                            corridors=[corridor()], units=[unit(PRODUCT, "armpw", 1.0)]), side(1, [])],
                      full_history(0, 7, 34, PRODUCT, 400, 600, 601))
        mutated = copy.deepcopy(base)
        mutated["referee"] = {"damage_events": 999, "casualties": [1, 2]}
        mutated["samples"] = [{"tick": 5, "sides": "x"}]
        for row in mutated["sides"]:
            row["economy"] = {"metal_generated": -1.0}
            row["temporal_score"] = {"total": 1e9}
            row["objectives"] = ["changed"]
            row["builder_utilization"] = {}
            for u in row["units"]:
                u.update(health=1.0, shots_fired=10**6, source_cost={"metal": 0.0, "energy": 0.0}, owner=99)
            for j in row["jobs"]:
                j.update(spent={"metal": 77.0}, generated={"metal": 88.0}, productive_ticks=0, first_income_tick=1)
        self.assertEqual(evidence.classify_world(base, CATALOG), evidence.classify_world(mutated, CATALOG))
        view = evidence.mechanical_view(base)
        self.assertNotIn("economy", json.dumps(view))
        self.assertNotIn("referee", json.dumps(view))
        self.assertNotIn("temporal", json.dumps(view))


class Qualification(unittest.TestCase):
    """A synthetic qualification directory with the real layout, to test identity binding and report discipline."""

    def build(self, root, count=2):
        root = Path(root)
        sha = evidence.sha256_file
        rows, review = [], {"format": "x", "contract_sha256": "c" * 64, "qualified": 0, "refused": count, "unknown": 0,
                            "policy_promotion": False}
        (root / "registration.json").write_text(json.dumps({"contract_sha256": "c" * 64}), encoding="utf-8")
        for index in range(count):
            case = f"orientation-{index:02d}"
            (root / "cases" / case).mkdir(parents=True)
            (root / "results" / f"{case}-world" / "inputs").mkdir(parents=True)
            (root / "results" / f"{case}-static").mkdir(parents=True)
            scenario = json.dumps({"case": case})
            for path in ((root / "cases" / case / "scenario.json"), (root / "results" / f"{case}-world" / "scenario.json")):
                path.write_text(scenario, encoding="utf-8")
            (root / "cases" / case / "static-contract.json").write_text(json.dumps({"id": case}), encoding="utf-8")
            scenario_sha = sha(root / "cases" / case / "scenario.json")
            (root / "cases" / case / "world-contract.json").write_text(json.dumps({"scenario_sha256": scenario_sha}), encoding="utf-8")
            (root / "results" / f"{case}-world" / "inputs" / "catalog.json").write_text(json.dumps(CATALOG), encoding="utf-8")
            inputs = {"config_sha256": "1" * 64, "map_sha256": "2" * 64, "catalog_sha256": sha(root / "results" / f"{case}-world" / "inputs" / "catalog.json"),
                      "wind_contract_sha256": "3" * 64}
            (root / "results" / f"{case}-world" / "manifest.json").write_text(json.dumps(
                {"effective_plan": {"inputs": inputs, "plan_sha256": "4" * 64}, "executable": str(root / "missing.exe"),
                 "executable_identity": "fnv1a64:1"}), encoding="utf-8")
            (root / "results" / f"{case}-static" / "result.json").write_text(json.dumps(
                {"inputs": inputs, "prepared_plan_sha256": "4" * 64, "executable_sha256": "5" * 64, "source_scenario_sha256": scenario_sha,
                 "contract_sha256": sha(root / "cases" / case / "static-contract.json")}), encoding="utf-8")
            stuck = job(14, builder=FACTORY, definition="armpw", state="progressing", progress=1.0, project=34, frame=PRODUCT,
                        activated=False, completed_tick=None, censored=True)
            events = [event(0, 14, 10, "dispatched"), event(0, 14, 12, {"placed": {"project": 34, "frame": PRODUCT}})]
            (root / "results" / f"{case}-world" / "result.json").write_text(json.dumps(
                result([side(0, [stuck], units=[unit(PRODUCT, "armpw", 2923.0, active=False), unit(PEER, "armpw", 2901.0)],
                             corridors=[corridor()]), side(1, [])], events)), encoding="utf-8")
            evidence_map = {f"D:\\somewhere\\{root.name}\\results\\{case}-world\\result.json": sha(root / "results" / f"{case}-world" / "result.json"),
                            f"D:\\somewhere\\{root.name}\\results\\{case}-world\\manifest.json": sha(root / "results" / f"{case}-world" / "manifest.json")}
            rows.append({"case_id": case, "orientation_id": f"layout{index}#A", "split": "held_out" if index else "train",
                         "status": "refused", "checks": {"AR-06": "refused"}, "reasons": ["frozen reason"],
                         "fitness_access": "not used", "evidence": evidence_map})
        review["orientations"] = rows
        (root / "review-readonly.json").write_text(json.dumps(review), encoding="utf-8")
        return review

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name) / "qualification"
        self.root.mkdir()
        self.review = self.build(self.root)

    def test_a_consistent_directory_is_classified_and_the_frozen_disposition_is_copied_unchanged(self):
        report = evidence.build_report(self.root)
        self.assertEqual([o["case_id"] for o in report["orientations"]], ["orientation-00", "orientation-01"])  # review order
        for entry, row in zip(report["orientations"], self.review["orientations"]):
            self.assertTrue(entry["identity"]["verified"], entry["identity"]["problems"])
            self.assertEqual(entry["original_frozen_disposition"], {k: row[k] for k in ("status", "checks", "reasons")})
            self.assertEqual(entry["diagnostic"]["counts"]["full_work_unreleased_product"], 1)
            self.assertIsNone(entry["qualification_receipt"])
            self.assertEqual(entry["fitness_access"], "none")
        self.assertEqual(report["frozen_disposition_unchanged"],
                         {"qualified": 0, "refused": 2, "unknown": 0, "policy_promotion": False})
        text = json.dumps(report)
        for banned in ('"rank"', '"selected"', '"recommended"', '"score"'):
            self.assertNotIn(banned, text)
        self.assertIn("not a qualification receipt", report["scope"])

    def test_wrong_identity_withholds_every_mechanical_finding(self):
        cases = {
            "a changed result file": lambda r: (r / "results/orientation-00-world/result.json").write_text("{}", encoding="utf-8"),
            "a swapped scenario": lambda r: (r / "results/orientation-00-world/scenario.json").write_text("{}", encoding="utf-8"),
            "a different registered contract": lambda r: (r / "registration.json").write_text(json.dumps({"contract_sha256": "d" * 64}), encoding="utf-8"),
            "a static result for another contract": lambda r: (r / "cases/orientation-00/static-contract.json").write_text("{}", encoding="utf-8"),
        }
        for label, mutate in cases.items():
            with tempfile.TemporaryDirectory() as tmp:
                root = Path(tmp) / "qualification"
                root.mkdir()
                self.build(root)
                mutate(root)
                entry = evidence.build_report(root)["orientations"][0]
                self.assertFalse(entry["identity"]["verified"], label)
                self.assertEqual(list(entry["diagnostic"]["counts"]), ["identity_mismatch"], label)
                self.assertIn("withheld", entry["diagnostic"]["note"])

    def test_missing_result_or_manifest_pin_cannot_certify_mechanical_identity(self):
        for missing in ("result.json", "manifest.json", "all"):
            with self.subTest(missing=missing), tempfile.TemporaryDirectory() as tmp:
                root = Path(tmp) / "qualification"
                root.mkdir()
                review = self.build(root)
                pins = review["orientations"][0]["evidence"]
                review["orientations"][0]["evidence"] = {
                    k: v for k, v in pins.items()
                    if missing != "all" and not k.endswith(missing)
                }
                (root / "review-readonly.json").write_text(json.dumps(review), encoding="utf-8")
                entry = evidence.build_report(root)["orientations"][0]
                self.assertFalse(entry["identity"]["verified"])
                self.assertEqual(entry["diagnostic"]["counts"], {"identity_mismatch": 1})

    def test_world_and_static_inputs_must_agree(self):
        manifest = self.root / "results/orientation-00-world/manifest.json"
        data = json.loads(manifest.read_text())
        data["effective_plan"]["inputs"]["map_sha256"] = "9" * 64
        manifest.write_text(json.dumps(data), encoding="utf-8")
        entry = evidence.build_report(self.root)["orientations"][0]
        self.assertFalse(entry["identity"]["verified"])
        self.assertTrue(any("differ" in p for p in entry["identity"]["problems"]))

    def test_the_cli_writes_a_new_directory_only(self):
        out = Path(self.tmp.name) / "out"
        self.assertEqual(evidence.main(["--qualification", str(self.root), "--out", str(out)]), 0)
        written = json.loads((out / "mechanical-evidence.json").read_text())
        self.assertEqual(written["format"], evidence.FORMAT)
        self.assertEqual(evidence.main(["--qualification", str(self.root), "--out", str(out)]), 2)  # exists: refused
        self.assertEqual(sorted(p.name for p in self.root.iterdir()), ["cases", "registration.json", "results", "review-readonly.json"])


@unittest.skipUnless((REAL / "review-readonly.json").is_file(), "retained ACH-1208 curriculum-v2 results are absent")
class RetainedCurriculumV2(unittest.TestCase):
    """Read-only run over the real 20 retained World results; no fitness field is read."""

    @classmethod
    def setUpClass(cls):
        cls.report = evidence.build_report(REAL)

    def test_the_original_frozen_disposition_is_preserved_unchanged(self):
        review = json.loads((REAL / "review-readonly.json").read_text(encoding="utf-8"))
        self.assertEqual(len(self.report["orientations"]), 20)
        for entry, row in zip(self.report["orientations"], review["orientations"]):
            self.assertEqual(entry["original_frozen_disposition"], {k: row[k] for k in ("status", "checks", "reasons")})
            self.assertEqual(entry["original_frozen_disposition"]["checks"]["AR-06"], "refused")
            self.assertTrue(entry["identity"]["verified"], (entry["case_id"], entry["identity"]["problems"]))
        self.assertEqual(self.report["frozen_disposition_unchanged"]["qualified"], 0)

    def test_the_documented_mechanical_failures_are_exactly_the_typed_findings(self):
        stuck = [(e["case_id"], f["job"], f["side"]) for e in self.report["orientations"]
                 for f in e["diagnostic"]["findings"] if f["class"] == "full_work_unreleased_product"]
        self.assertEqual(stuck, [("orientation-05", 14, 0)])
        rejected = [(e["case_id"], f["job"], f["side"], f["requested_position"]) for e in self.report["orientations"]
                    for f in e["diagnostic"]["findings"] if f["class"] == "submitted_native_rejection"]
        self.assertEqual(rejected, [("orientation-08", 44, 0, {"x": 2304.0, "z": 2176.0}),
                                    ("orientation-08", 1000044, 1, {"x": 1792.0, "z": 1920.0})])
        for entry in self.report["orientations"]:
            for finding in entry["diagnostic"]["findings"]:
                if finding["class"] == "submitted_native_rejection":
                    self.assertEqual(finding["native_reason"], "unknown")
                if finding["class"] == "full_work_unreleased_product":
                    blockers = finding["blocker_inference"]["own_active_bodies_at_or_inside_contact_distance"]
                    self.assertEqual([b["unit"] for b in blockers], [4294967329])  # the tangent active armpw; not the factory

    def test_predispatch_decisions_are_reported_apart_from_engine_failures(self):
        totals = {}
        for entry in self.report["orientations"]:
            for finding in entry["diagnostic"]["findings"]:
                if finding["class"] == "predispatch_deferral":
                    self.assertIs(finding["engine_failure"], False)
                    totals[finding["subtype"]] = totals.get(finding["subtype"], 0) + 1
        self.assertTrue({"NeedsReposition", "NoRoute", "UnsafeThreat"} <= set(totals), totals)

    def test_changing_every_fitness_field_of_a_real_result_changes_nothing(self):
        path = REAL / "results" / "orientation-05-world" / "result.json"
        real = json.loads(path.read_text(encoding="utf-8"))
        altered = copy.deepcopy(real)
        altered["referee"] = {"damage_events": 10**6}
        for row in altered["sides"]:
            for key in ("economy", "temporal", "temporal_score", "objectives", "mission_closures", "builder_utilization",
                        "economic_decisions_cost", "initial_resources"):
                if key in row:
                    row[key] = "changed"
            for u in row["units"]:
                u["health"], u["shots_fired"] = 0.0, 10**6
            for j in row["jobs"]:
                j["spent"], j["generated"], j["productive_ticks"] = {}, {}, -1
        self.assertEqual(evidence.classify_world(real), evidence.classify_world(altered))


if __name__ == "__main__":
    unittest.main()
