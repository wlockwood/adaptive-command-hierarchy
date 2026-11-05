"""Synthetic pressure-evidence tests: temp fixtures only; no simulator, training or existing run edits."""
import copy
import hashlib
import importlib.util
import io
import json
import tempfile
import unittest
from contextlib import redirect_stdout
from pathlib import Path

SPEC = importlib.util.spec_from_file_location("construction_pressure_evidence",
                                              Path(__file__).with_name("construction_pressure_evidence.py"))
cpe = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(cpe)

HORIZON = 600
PLACED, DONE = 60, 300
BUILDER, FRAME, ENEMY = 100, 200, 300
JOB, ENEMY_JOB = 5, 1000001


def base_spec():
    return dict(
        placed=PLACED, completed=DONE, state="completed", censored=False, enemy_start=1162.0, enemy_speed=6.0,
        enemy_stop=200.0, fire_from=162, fire_every=12, hit_ticks=(168, 204), hit_amount=100.0,
        identity_from=141, anonymous_from=120, contacts="los", risk="continue", risk_uncertain=False,
        frame_owner=0, with_replay=True, referee=True, risk_builder=BUILDER, stride=6, enemy_fires=True,
        cancel_at=None, builder_dead_at=None, lease=165, event_side=0, job_side_extra=None,
        identity_extra=None, pre_fire=None, aggregate_only=False)


def frames_for(spec):
    frames = []
    shots = 0
    health = 3700.0
    for tick in range(0, HORIZON + 1, spec["stride"]):
        x = max(spec["enemy_stop"], spec["enemy_start"] - spec["enemy_speed"] * tick)
        fire_window = spec["enemy_fires"] and spec["fire_from"] <= tick <= DONE
        if fire_window and (tick - spec["fire_from"]) % spec["fire_every"] == 0:
            shots += 1
        if spec["pre_fire"] and tick == spec["pre_fire"]:
            shots += 1
        for hit in tuple(spec["hit_ticks"]) + ((spec["pre_fire"],) if spec["pre_fire"] else ()):
            if tick == hit:
                health -= spec["hit_amount"]
        if spec["builder_dead_at"] is not None and tick >= spec["builder_dead_at"]:
            health = 0.0
        units = [{"id": str(BUILDER), "definition": "armcom", "active": health > 0, "health": health, "max_health": 3700.0,
                  "position": {"x": 0.0, "z": 0.0}, "role": "builder", "range": 300.0, "shots_fired": [0], "side": 0}]
        placed = spec["placed"]
        end = spec["completed"] if spec["completed"] is not None else spec["cancel_at"]
        if tick >= placed and (end is None or tick < end or spec["state"] == "progressing"):
            units.append({"id": str(FRAME), "definition": "armllt", "active": False, "health": 10.0 + 0.4 * (tick - placed),
                          "max_health": 400.0, "position": {"x": 50.0, "z": 0.0}, "role": "structure", "range": 0.0, "side": 0})
        elif spec["completed"] is not None and tick >= spec["completed"]:
            units.append({"id": str(FRAME), "definition": "armllt", "active": True, "health": 400.0,
                          "max_health": 400.0, "position": {"x": 50.0, "z": 0.0}, "role": "structure", "range": 430.0, "side": 0})
        contacts = []
        if spec["contacts"] != "none" and tick >= spec["anonymous_from"]:
            los = spec["contacts"] == "los" and tick >= spec["identity_from"]
            identity = "armpw" if los else spec["identity_extra"]
            contacts.append({"id": str(ENEMY), "identity": identity, "visibility": "line_of_sight" if los else "radar",
                             "position": {"x": x, "z": 0.0}, "position_error": 0.0 if los else 32.0, "age_seconds": 0.0,
                             "health_fraction": 1.0 if los else None})
        own_actor = {"side": 0, "units": copy.deepcopy(units), "contacts": contacts}
        enemy_unit = {"id": str(ENEMY), "definition": "armpw", "active": True, "health": 600.0, "max_health": 600.0,
                      "position": {"x": x, "z": 0.0}, "role": "combat", "range": 180.0, "shots_fired": [shots], "side": 1}
        enemy_actor = {"side": 1, "units": [enemy_unit], "contacts": []}
        frame = {"tick": tick, "actors": [own_actor, enemy_actor]}
        if spec["referee"]:
            frame["referee"] = {"units": copy.deepcopy(units) + [enemy_unit]}
        if spec["frame_owner"] == 1:  # forged: the project frame is reported as an enemy unit only
            for actor in frame["actors"]:
                actor["units"] = [u for u in actor["units"] if u["id"] != str(FRAME)]
            frame["referee"]["units"] = [dict(u, side=1) if u["id"] == str(FRAME) else u for u in frame["referee"]["units"]]
        frames.append(frame)
    return frames


def result_for(spec):
    state, completed = spec["state"], spec["completed"]
    events = [(0, JOB, 10, "dispatched"), (0, JOB, 11, "accepted"), (0, JOB, 11, {"ordered": {"project": JOB}}),
              (0, JOB, spec["placed"], {"placed": {"project": JOB, "frame": FRAME}})]
    if completed is not None:
        events.append((0, JOB, completed, {"completed": {"project": JOB, "frame": FRAME}}))
    if spec["cancel_at"] is not None:
        events.append((0, JOB, spec["cancel_at"], {"canceled": {"project": JOB, "spent": {"metal": 1.0, "energy": 1.0}}}))
    events += [(1, ENEMY_JOB, 0, "dispatched"), (1, ENEMY_JOB, 200, {"completed": {"project": 9, "frame": 9}})]
    wrapped = [{"side": spec["event_side"] if (e[0] == 0 and e[1] == JOB and spec["event_side"] != 0) else e[0],
                "event": {"job": e[1], "tick": e[2], "kind": e[3]}} for e in events]
    job = {"job": JOB, "builder": BUILDER, "definition": "armllt", "project": JOB, "frame": FRAME, "state": state,
           "progress": 1.0 if state == "completed" else 0.5, "spent": {"metal": 85.0, "energy": 800.0},
           "completed_tick": completed if state == "completed" else None, "censored": spec["censored"],
           "requested_position": {"x": 50.0, "z": 0.0}, "productive_ticks": 200}
    side0_jobs = [job]
    rows = []
    if spec["risk"] == "continue":
        rows.append({"tick": 165, "job": JOB, "builder": spec["risk_builder"], "action": "Continue(Priced)",
                     "progress": 0.45, "remaining_seconds": 4.0, "builder_health": 3700.0, "frame_health": 52.0,
                     "uncertain": spec["risk_uncertain"], "continue_damage_fraction": 0.2, "unsuppressed_damage_fraction": 0.3,
                     "continue_loss": 5.0, "withdraw_loss": 80.0, "lease_started": spec["lease"]})
    elif spec["risk"] == "withdraw":
        rows.append({"tick": 165, "job": JOB, "builder": spec["risk_builder"], "action": "Withdraw(Priced)",
                     "progress": 0.45, "remaining_seconds": 4.0, "builder_health": 3700.0, "frame_health": 52.0,
                     "uncertain": spec["risk_uncertain"], "continue_damage_fraction": 0.4, "unsuppressed_damage_fraction": 0.5,
                     "continue_loss": 90.0, "withdraw_loss": 20.0, "lease_started": None})
    side = lambda number, jobs, risk: {"side": number, "jobs": jobs, "rejected": 0, "unresolved": 0, "construction_risk": risk,
                                       "economy": {"idle_builder_seconds": 1.5}, "economic_decisions": [],
                                       "units": [{"unit": BUILDER if number == 0 else ENEMY, "definition": "armcom",
                                                  "health": 3500.0, "max_health": 3700.0, "role": "builder"}],
                                       "builder_utilization": {"productive_builder_seconds": 10.0},
                                       "temporal": {"combat_dps_seconds": 5.0}}
    enemy_job = {"job": ENEMY_JOB, "builder": ENEMY, "definition": "armpw", "state": "completed", "completed_tick": 200,
                 "spent": {"metal": 10.0, "energy": 10.0}}
    result = {"schema_version": 1, "name": "synthetic", "seed": 1133, "ticks": HORIZON, "issued_actions": 4,
              "rejected_actions": 0, "events": wrapped, "samples": [],
              "sides": [side(0, side0_jobs, rows), side(1, [enemy_job], [])],
              "referee": {"damage_events": 3, "damage_received": [200.0, 0.0], "casualties": []}}
    if spec["state"] == "canceled":
        result["sides"][0]["economic_decisions"] = []
    return result


def write_run(root, name="run", **overrides):
    spec = base_spec()
    spec.update(overrides)
    run = Path(root) / name
    run.mkdir()
    result = result_for(spec)
    (run / "result.json").write_text(json.dumps(result), encoding="utf-8")
    (run / "manifest.json").write_text(json.dumps({"schema_version": 1}), encoding="utf-8")
    if spec["with_replay"]:
        replay = {"schema_version": 1, "name": "synthetic", "seed": "1133", "final_tick": HORIZON, "frames": frames_for(spec),
                  "decisions": []}
        (run / "replay.json").write_text(json.dumps(replay), encoding="utf-8")
    return run, spec


def criteria(**overrides):
    base = {"schema_version": 1, "id": "synthetic", "arm": "risk_on", "pressured_side": 0, "horizon_ticks": HORIZON,
            "target": {"job": JOB}, "envelope_margin": 32, "require_hit_evidence": "hit",
            "required_threat_identity": "identified", "expected_outcome": "completed", "min_builder_health_fraction": 0.5,
            "expected_name": "synthetic", "expected_seed": 1133}
    base.update(overrides)
    return base


def failure_codes(report):
    return {f["code"] for f in report["validation"]["failures"]}


def status(report, name):
    return report["conditions"][name]["status"]


class ValidSequenceTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)

    def test_valid_synthetic_sequence_passes_every_gate(self):
        run, _ = write_run(self.tmp.name)
        report = cpe.analyze_run(run, criteria())
        self.assertEqual(failure_codes(report), set(), report["validation"])
        for name in ("target_selection", "owned_progressing_project", "pressure_after_start", "threat_identity",
                     "hit_or_fire_evidence", "outcome", "authority_defects", "lease_integrity"):
            self.assertEqual(status(report, name), "met", (name, report["conditions"][name]))
        self.assertEqual(report["verdict"]["status"], "passed")
        self.assertEqual(report["verdict"]["pressure"], "created")
        self.assertTrue(report["verdict"]["benefit_evidence_eligible"])
        self.assertEqual(report["target"]["placed_tick"], PLACED)
        self.assertEqual(report["target"]["job"], str(JOB))
        pressure = report["conditions"]["pressure_after_start"]["values"]
        self.assertGreater(pressure["first_envelope_tick"], report["target"]["first_progress_tick"])
        self.assertEqual(report["native_calls"], 0)
        self.assertTrue(all(row["evidence"] for row in report["conditions"].values() if row["status"] == "met"))
        self.assertGreaterEqual(report["evidence"]["hit_event_count"], 1)
        self.assertEqual(json.loads(json.dumps(report, allow_nan=False)), report)
        self.assertIn("1", report["reporting"])

    def test_identity_is_legally_staged_anonymous_prelude_then_line_of_sight(self):
        run, _ = write_run(self.tmp.name)
        report = cpe.analyze_run(run, criteria())
        point = report["conditions"]["threat_identity"]["values"]["decision_points"][0]
        self.assertEqual((point["tick"], point["identified_los"], point["anonymous"]), (165, 1, 0))

    def test_analysis_never_modifies_the_run(self):
        run, _ = write_run(self.tmp.name)
        before = {p.name: hashlib.sha256(p.read_bytes()).hexdigest() for p in run.iterdir()}
        cpe.analyze_run(run, criteria())
        self.assertEqual(before, {p.name: hashlib.sha256(p.read_bytes()).hexdigest() for p in run.iterdir()})

    def test_evidence_selected_target_by_definition_and_builder(self):
        run, _ = write_run(self.tmp.name)
        report = cpe.analyze_run(run, criteria(target={"definition": "armllt", "builder_definition": "armcom"}))
        self.assertEqual(report["target"]["job"], str(JOB))
        report = cpe.analyze_run(run, criteria(target={"definition": "armllt", "builder_definition": "armck"}))
        self.assertEqual(status(report, "target_selection"), "not_met")
        self.assertNotEqual(report["verdict"]["status"], "passed")


class ForgedAndMismatchedTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)

    def test_risk_row_with_wrong_builder_is_rejected(self):
        run, _ = write_run(self.tmp.name, risk_builder=999)
        report = cpe.analyze_run(run, criteria())
        self.assertIn("job_builder_mismatch", failure_codes(report))
        self.assertEqual(report["verdict"]["status"], "invalid_artifact")
        self.assertFalse(report["verdict"]["benefit_evidence_eligible"])

    def test_declared_target_owned_by_the_other_side_is_forged(self):
        run, _ = write_run(self.tmp.name)
        report = cpe.analyze_run(run, criteria(target={"job": ENEMY_JOB}))
        self.assertIn("forged_job_ownership", failure_codes(report))
        self.assertEqual(report["verdict"]["status"], "invalid_artifact")

    def test_event_attributed_to_the_wrong_side_is_forged(self):
        run, _ = write_run(self.tmp.name, event_side=1)
        report = cpe.analyze_run(run, criteria())
        self.assertIn("forged_job_ownership", failure_codes(report))
        self.assertEqual(report["verdict"]["status"], "invalid_artifact")

    def test_unknown_declared_job_is_reported_not_guessed(self):
        run, _ = write_run(self.tmp.name)
        report = cpe.analyze_run(run, criteria(target={"job": 77}))
        self.assertIn("unknown_job", failure_codes(report))
        self.assertIsNone(report["target"])

    def test_project_frame_not_owned_by_pressured_side(self):
        run, _ = write_run(self.tmp.name, frame_owner=1)
        report = cpe.analyze_run(run, criteria())
        self.assertIn("frame_not_owned", failure_codes(report))
        self.assertEqual(report["verdict"]["status"], "invalid_artifact")

    def test_identity_without_prior_line_of_sight_is_forged(self):
        run, _ = write_run(self.tmp.name, contacts="radar", identity_extra="armpw")
        report = cpe.analyze_run(run, criteria())
        self.assertIn("identity_without_los", failure_codes(report))

    def test_event_tick_beyond_horizon_and_horizon_mismatch(self):
        run, _ = write_run(self.tmp.name)
        data = json.loads((run / "result.json").read_text())
        data["events"][-1]["event"]["tick"] = HORIZON + 5
        (run / "result.json").write_text(json.dumps(data))
        self.assertIn("tick_out_of_bounds", failure_codes(cpe.analyze_run(run, criteria())))
        self.assertIn("horizon_mismatch", failure_codes(cpe.analyze_run(run, criteria(horizon_ticks=HORIZON - 1))))

    def test_lease_before_placement_and_missing_lease_are_defects(self):
        run, _ = write_run(self.tmp.name, "a", lease=PLACED - 10)
        self.assertEqual(status(cpe.analyze_run(run, criteria()), "lease_integrity"), "not_met")
        run, _ = write_run(self.tmp.name, "b", lease=None)
        report = cpe.analyze_run(run, criteria())
        self.assertEqual(status(report, "lease_integrity"), "not_met")
        self.assertEqual(report["verdict"]["status"], "created_gates_failed")

    def test_authority_defects_keep_pressure_but_fail_the_gate(self):
        run, _ = write_run(self.tmp.name)
        data = json.loads((run / "result.json").read_text())
        data["rejected_actions"] = 2
        (run / "result.json").write_text(json.dumps(data))
        report = cpe.analyze_run(run, criteria())
        self.assertEqual(status(report, "authority_defects"), "not_met")
        self.assertEqual(report["verdict"]["pressure"], "created")
        self.assertFalse(report["verdict"]["benefit_evidence_eligible"])

    def test_cross_side_job_id_collision(self):
        run, _ = write_run(self.tmp.name)
        data = json.loads((run / "result.json").read_text())
        data["sides"][1]["jobs"][0]["job"] = JOB
        (run / "result.json").write_text(json.dumps(data))
        self.assertIn("forged_job_ownership", failure_codes(cpe.analyze_run(run, criteria())))


class HashAndProvenanceTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)

    def test_pinned_hashes_accept_exact_bytes_and_reject_changes(self):
        run, _ = write_run(self.tmp.name)
        digest = hashlib.sha256((run / "result.json").read_bytes()).hexdigest()
        ok = cpe.analyze_run(run, criteria(expected_inputs={"result_sha256": digest}))
        self.assertNotIn("hash_mismatch", failure_codes(ok))
        bad = cpe.analyze_run(run, criteria(expected_inputs={"result_sha256": "0" * 64}))
        self.assertIn("hash_mismatch", failure_codes(bad))
        self.assertEqual(bad["verdict"]["status"], "invalid_artifact")
        absent = cpe.analyze_run(run, criteria(expected_inputs={"scenario_sha256": digest}))
        self.assertIn("hash_mismatch", failure_codes(absent))

    def test_criteria_hash_pin(self):
        run, _ = write_run(self.tmp.name)
        declared = cpe.validate_criteria(criteria())
        good = cpe.analyze_run(run, criteria(), expected_criteria_sha256=cpe.criteria_sha256(declared))
        self.assertEqual(good["verdict"]["status"], "passed")
        bad = cpe.analyze_run(run, criteria(), expected_criteria_sha256="f" * 64)
        self.assertIn("criteria_hash_mismatch", failure_codes(bad))

    def test_compact_provenance_detects_post_export_modification(self):
        run, _ = write_run(self.tmp.name)
        files = {n: {"sha256": hashlib.sha256((run / (n + ".json")).read_bytes()).hexdigest(),
                     "bytes": (run / (n + ".json")).stat().st_size} for n in ("replay", "result")}
        provenance = {"schema_version": 1, "kind": "derived_opening_capture",
                      "derived_files": {n + ".json": v for n, v in files.items()},
                      "archives": {}, "decisions": {"retained": 0}}
        (run / "derived-provenance.json").write_text(json.dumps(provenance))
        clean = cpe.analyze_run(run, criteria())
        self.assertEqual(failure_codes(clean), set())
        self.assertTrue(clean["run"]["compact"])
        data = json.loads((run / "replay.json").read_text())
        data["frames"][3]["tick"] = 7
        (run / "replay.json").write_text(json.dumps(data))
        self.assertIn("hash_mismatch", failure_codes(cpe.analyze_run(run, criteria())))

    def test_unreadable_and_missing_inputs(self):
        run, _ = write_run(self.tmp.name)
        (run / "replay.json").write_text("{not json")
        self.assertIn("unreadable_artifact", failure_codes(cpe.analyze_run(run, criteria())))
        empty = Path(self.tmp.name) / "empty"
        empty.mkdir()
        self.assertIn("missing_result", failure_codes(cpe.analyze_run(empty, criteria())))
        self.assertIn("missing_run", failure_codes(cpe.analyze_run(Path(self.tmp.name) / "nowhere", criteria())))


class MissingTraceAndCompactTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)

    def test_missing_trace_is_not_observed_never_false(self):
        run, _ = write_run(self.tmp.name, with_replay=False)
        report = cpe.analyze_run(run, criteria())
        for name in ("pressure_after_start", "threat_identity", "hit_or_fire_evidence"):
            self.assertEqual(status(report, name), "not_observed", name)
        self.assertEqual(report["verdict"]["status"], "indeterminate")
        self.assertEqual(report["verdict"]["pressure"], "indeterminate")
        self.assertFalse(report["verdict"]["benefit_evidence_eligible"])
        self.assertFalse(report["observability"]["per_tick_shots"])

    def test_required_trace_missing_is_an_artifact_failure(self):
        run, _ = write_run(self.tmp.name, with_replay=False)
        report = cpe.analyze_run(run, criteria(require_replay=True))
        self.assertIn("missing_trace", failure_codes(report))
        self.assertEqual(report["verdict"]["status"], "invalid_artifact")

    def test_compact_result_cannot_invent_per_tick_shots(self):
        run, _ = write_run(self.tmp.name, with_replay=False)
        # Aggregate referee damage exists in result.json but must not become fire evidence.
        self.assertGreater(json.loads((run / "result.json").read_text())["referee"]["damage_events"], 0)
        fire = cpe.analyze_run(run, criteria(require_hit_evidence="fire"))
        self.assertEqual(status(fire, "hit_or_fire_evidence"), "not_observed")
        self.assertEqual(fire["evidence"]["fire_event_count"], 0)

    def test_result_only_health_drop_counts_only_as_unattributed_hit(self):
        run, _ = write_run(self.tmp.name, with_replay=False)
        data = json.loads((run / "result.json").read_text())
        rows = data["sides"][0]["construction_risk"]
        rows.append(dict(rows[0], tick=200, builder_health=3500.0))
        (run / "result.json").write_text(json.dumps(data))
        hit = cpe.analyze_run(run, criteria(require_hit_evidence="hit"))
        self.assertEqual(status(hit, "hit_or_fire_evidence"), "met")
        self.assertIn("unattributed", hit["conditions"]["hit_or_fire_evidence"]["detail"])
        fire = cpe.analyze_run(run, criteria(require_hit_evidence="fire"))
        self.assertEqual(status(fire, "hit_or_fire_evidence"), "not_observed")

    def test_no_pressure_is_false_only_with_dense_frames(self):
        run, _ = write_run(self.tmp.name, "dense", enemy_start=5000.0, enemy_fires=False, hit_ticks=(), contacts="none", risk="none")
        report = cpe.analyze_run(run, criteria(expected_outcome="none", required_threat_identity="none", require_hit_evidence="fire"))
        self.assertEqual(status(report, "pressure_after_start"), "not_met")
        self.assertEqual(report["verdict"]["status"], "not_created")
        sparse, _ = write_run(self.tmp.name, "sparse", enemy_start=5000.0, enemy_fires=False, hit_ticks=(), contacts="none",
                              risk="none", stride=120)
        report = cpe.analyze_run(sparse, criteria(expected_outcome="none", required_threat_identity="none", require_hit_evidence="fire"))
        self.assertEqual(status(report, "pressure_after_start"), "not_observed")
        self.assertEqual(report["verdict"]["status"], "indeterminate")


class AnonymousAndPreplacementTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)

    def test_anonymous_radar_contact_does_not_satisfy_identified_requirement(self):
        run, _ = write_run(self.tmp.name, contacts="radar", risk_uncertain=True)
        report = cpe.analyze_run(run, criteria())
        row = report["conditions"]["threat_identity"]
        self.assertEqual(row["status"], "not_met")
        self.assertEqual(row["values"]["decision_points"][0]["anonymous"], 1)
        self.assertEqual(report["verdict"]["pressure"], "not_created")
        anonymous = cpe.analyze_run(run, criteria(required_threat_identity="anonymous"))
        self.assertEqual(status(anonymous, "threat_identity"), "met")

    def test_risk_row_claiming_identified_over_anonymous_contacts_is_unsupported(self):
        run, _ = write_run(self.tmp.name, contacts="radar", risk_uncertain=False)
        report = cpe.analyze_run(run, criteria())
        self.assertEqual(status(report, "threat_identity"), "not_met")
        self.assertTrue(report["conditions"]["threat_identity"]["values"]["contradictions"])

    def test_anonymous_range_extends_the_perceived_envelope(self):
        run, _ = write_run(self.tmp.name, contacts="radar", risk_uncertain=True, enemy_start=1162.0, enemy_stop=900.0,
                           fire_from=1000, hit_ticks=(), enemy_fires=False)
        near = cpe.analyze_run(run, criteria(required_threat_identity="anonymous", require_hit_evidence="none", expected_outcome="none"))
        self.assertEqual(status(near, "threat_identity"), "not_met")
        wide = cpe.analyze_run(run, criteria(required_threat_identity="anonymous", require_hit_evidence="none",
                                             expected_outcome="none", anonymous_range=1270))
        self.assertEqual(status(wide, "threat_identity"), "met")

    def test_hit_before_placement_is_not_pressure_on_a_progressing_project(self):
        run, _ = write_run(self.tmp.name, enemy_start=200.0, enemy_stop=200.0, fire_from=24, fire_every=6,
                           hit_ticks=(30,), placed=PLACED)
        report = cpe.analyze_run(run, criteria())
        row = report["conditions"]["pressure_after_start"]
        self.assertEqual(row["status"], "not_met")
        self.assertIn("before the project was placed", row["detail"])
        self.assertGreaterEqual(row["values"]["pre_placement_fire"], 1)
        self.assertEqual(report["verdict"]["pressure"], "not_created")
        self.assertFalse(report["verdict"]["benefit_evidence_eligible"])

    def test_pre_placement_hit_without_early_envelope_still_excluded(self):
        run, _ = write_run(self.tmp.name, pre_fire=30, hit_ticks=(168,))
        report = cpe.analyze_run(run, criteria())
        # Enemy is far away at tick 30, so this is a health drop with no envelope: it must not count as a hit.
        self.assertNotEqual(report["verdict"]["status"], "invalid_artifact")
        hits = [h["tick"] for h in report["evidence"]["hit_events"]]
        self.assertNotIn(30, hits)

    def test_envelope_before_progress_is_not_met(self):
        run, _ = write_run(self.tmp.name, enemy_start=262.0, enemy_stop=262.0, placed=60)
        report = cpe.analyze_run(run, criteria())
        self.assertEqual(status(report, "pressure_after_start"), "not_met")

    def test_declared_pressure_window_is_enforced(self):
        run, _ = write_run(self.tmp.name)
        report = cpe.analyze_run(run, criteria(pressure_window_ticks=[300, 400]))
        self.assertEqual(status(report, "pressure_after_start"), "not_met")
        report = cpe.analyze_run(run, criteria(pressure_window_ticks=[100, 200]))
        self.assertEqual(status(report, "pressure_after_start"), "met")


class OutcomeTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)

    def test_censored_incomplete_run_is_not_observed_not_failed(self):
        run, _ = write_run(self.tmp.name, state="progressing", completed=None, censored=True, risk="none", hit_ticks=(168,))
        report = cpe.analyze_run(run, criteria())
        self.assertEqual(status(report, "outcome"), "not_observed")
        self.assertTrue(report["target"]["censored"])
        self.assertIsNone(report["target"]["end_tick"])
        self.assertNotEqual(report["verdict"]["status"], "passed")
        any_terminal = cpe.analyze_run(run, criteria(expected_outcome="any_terminal"))
        self.assertEqual(status(any_terminal, "outcome"), "not_observed")

    def test_clean_abort_requires_withdraw_record_and_surviving_builder(self):
        spec = dict(state="canceled", completed=None, cancel_at=200, risk="withdraw", hit_ticks=(168,))
        run, _ = write_run(self.tmp.name, "ok", **spec)
        report = cpe.analyze_run(run, criteria(expected_outcome="clean_abort", required_threat_identity="any"))
        self.assertEqual(status(report, "outcome"), "met", report["conditions"]["outcome"])
        self.assertEqual(report["verdict"]["status"], "passed")
        dead, _ = write_run(self.tmp.name, "dead", builder_dead_at=198, **spec)
        report = cpe.analyze_run(dead, criteria(expected_outcome="clean_abort", required_threat_identity="any"))
        self.assertEqual(status(report, "outcome"), "not_met")
        self.assertIn("fragile-builder loss", report["conditions"]["outcome"]["detail"])
        silent, _ = write_run(self.tmp.name, "silent", **dict(spec, risk="none"))
        report = cpe.analyze_run(silent, criteria(expected_outcome="clean_abort", required_threat_identity="any"))
        self.assertEqual(status(report, "outcome"), "not_met")

    def test_completion_below_reserve_is_not_met(self):
        run, _ = write_run(self.tmp.name, hit_ticks=(168, 204), hit_amount=1700.0)
        report = cpe.analyze_run(run, criteria())
        self.assertEqual(status(report, "outcome"), "not_met")
        self.assertIn("reserve", report["conditions"]["outcome"]["detail"])

    def test_completed_without_engaged_continue_is_not_a_continuation(self):
        run, _ = write_run(self.tmp.name, risk="none")
        report = cpe.analyze_run(run, criteria())
        self.assertEqual(status(report, "outcome"), "not_met")

    def test_completed_when_abort_expected_is_not_met(self):
        run, _ = write_run(self.tmp.name)
        report = cpe.analyze_run(run, criteria(expected_outcome="clean_abort"))
        self.assertEqual(status(report, "outcome"), "not_met")


class CriteriaAndCliTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)

    def test_malformed_or_tuned_looking_criteria_are_refused(self):
        for broken in (criteria(arm="maybe"), criteria(pressured_side=2), criteria(horizon_ticks=9001),
                       criteria(unknown_threshold=1), criteria(expected_outcome="win"), criteria(envelope_margin=-1),
                       criteria(target={"job": 1, "definition": "armllt"}), criteria(target={}),
                       criteria(pressure_window_ticks=[5, 1]), criteria(expected_inputs={"result_sha256": "xyz"}),
                       criteria(min_builder_health_fraction=2), {}):
            with self.assertRaises(ValueError, msg=str(broken)):
                cpe.validate_criteria(broken)
        missing = criteria()
        del missing["envelope_margin"]
        with self.assertRaises(ValueError):
            cpe.validate_criteria(missing)

    def test_risk_pressure_presets_transcribe_the_four_acceptance_cases(self):
        names = ("weak-raid-control", "weak-raid-enabled", "anonymous-outrange-enabled", "fragile-builder-enabled")
        built = {n: cpe.risk_pressure_criteria(n) for n in names}
        self.assertEqual(built["weak-raid-control"]["arm"], "risk_off")
        self.assertEqual(built["weak-raid-enabled"]["expected_outcome"], "completed")
        self.assertEqual(built["anonymous-outrange-enabled"]["required_threat_identity"], "anonymous")
        self.assertEqual(built["fragile-builder-enabled"]["target"]["builder_definition"], "armck")
        self.assertEqual({c["horizon_ticks"] for c in built.values()}, {9000})
        with self.assertRaises(ValueError):
            cpe.risk_pressure_criteria("renamed-after-outcome")

    def test_cli_writes_report_and_exit_codes(self):
        run, _ = write_run(self.tmp.name)
        spec = Path(self.tmp.name) / "criteria.json"
        spec.write_text(json.dumps(criteria()))
        out = Path(self.tmp.name) / "report.json"
        buffer = io.StringIO()
        with redirect_stdout(buffer):
            code = cpe.main(["--run", str(run), "--criteria", str(spec), "--out", str(out), "--require-pass"])
        self.assertEqual(code, 0)
        self.assertEqual(json.loads(out.read_text())["verdict"]["status"], "passed")
        with self.assertRaises(FileExistsError), redirect_stdout(io.StringIO()):
            cpe.main(["--run", str(run), "--criteria", str(spec), "--out", str(out)])
        broken, _ = write_run(self.tmp.name, "broken", risk_builder=1)
        with redirect_stdout(io.StringIO()):
            self.assertEqual(cpe.main(["--run", str(broken), "--criteria", str(spec)]), 1)
        with redirect_stdout(io.StringIO()):
            self.assertEqual(cpe.main(["--run", str(run), "--criteria", str(spec), "--expect-criteria-sha256", "0" * 64]), 1)
        spec.write_text(json.dumps(criteria(arm="bad")))
        with self.assertRaises(SystemExit) as raised, redirect_stdout(io.StringIO()):
            cpe.main(["--run", str(run), "--criteria", str(spec)])
        self.assertEqual(raised.exception.code, 2)


class PassiveTraceTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)

    def run_trace(self, *, truncated=False, progress=True, damage=True, replay=False):
        run, _ = write_run(self.tmp.name, risk="none", with_replay=replay, enemy_fires=False, hit_ticks=())
        result = json.loads((run / "result.json").read_text())
        events = result.pop("events")
        result["events"] = []
        if progress:
            events.append({"side": 0, "event": {"job": JOB, "tick": 100, "kind": {
                "progress": {"project": JOB, "progress": 0.1, "spent": {"metal": 1.0, "energy": 2.0}}}}})
        result["construction_trace"] = {"events": events,
            "damage": [{"tick": 170, "target": FRAME, "attacker": None, "amount": 10.0, "remaining_health": 20.0}] if damage else [],
            "truncated": truncated}
        (run / "result.json").write_text(json.dumps(result))
        return run

    def test_passive_progress_and_native_target_damage_work_for_risk_off_without_risk_rows(self):
        run = self.run_trace()
        report = cpe.analyze_run(run, criteria(arm="risk_off", required_threat_identity="none"))
        self.assertEqual(failure_codes(report), set(), report)
        self.assertEqual(status(report, "owned_progressing_project"), "met")
        self.assertEqual(report["target"]["first_progress_tick"], 100)
        self.assertEqual(status(report, "hit_or_fire_evidence"), "met")
        first = report["conditions"]["hit_or_fire_evidence"]["values"]["first_hit"]
        self.assertIsNone(first["attacker"])
        self.assertEqual(first["enemy_fire"], [])
        self.assertIn("construction_trace", first["path"])

    def test_truncated_absence_is_not_observed_even_with_replay(self):
        run = self.run_trace(truncated=True, progress=False, damage=False, replay=True)
        report = cpe.analyze_run(run, criteria(arm="risk_off"))
        self.assertEqual(status(report, "hit_or_fire_evidence"), "not_observed")

    def test_trace_malformed_damage_and_forged_progress_project_refuse(self):
        run = self.run_trace()
        path = run / "result.json"
        result = json.loads(path.read_text())
        result["construction_trace"]["damage"][0]["attacker"] = ENEMY
        result["construction_trace"]["events"][-1]["event"]["kind"]["progress"]["project"] = 999
        path.write_text(json.dumps(result))
        report = cpe.analyze_run(run, criteria(arm="risk_off"))
        self.assertIn("bad_construction_trace", failure_codes(report))

    def test_target_damage_without_shooter_or_shot_counter_does_not_invent_fire(self):
        run = self.run_trace()
        report = cpe.analyze_run(run, criteria(arm="risk_off", require_hit_evidence="fire"))
        self.assertEqual(status(report, "hit_or_fire_evidence"), "not_observed")
        self.assertEqual(report["evidence"]["fire_event_count"], 0)

    def test_risk_on_can_use_passive_progress_income_without_risk_observer_rows(self):
        run = self.run_trace()
        path = run / "result.json"
        result = json.loads(path.read_text())
        result["construction_trace"]["events"].append({"side": 0, "event": {"job": JOB, "tick": 301,
            "kind": {"income": {"frame": FRAME, "metal": 1.0, "energy": 0.0}}}})
        path.write_text(json.dumps(result))
        report = cpe.analyze_run(run, criteria(arm="risk_on"))
        self.assertEqual(status(report, "owned_progressing_project"), "met")
        self.assertEqual(report["target"]["first_income_tick"], 301)

    def test_unknown_event_or_progress_before_placement_is_invalid_evidence(self):
        run = self.run_trace()
        path = run / "result.json"
        result = json.loads(path.read_text())
        result["construction_trace"]["events"][-1]["event"]["tick"] = 20
        result["construction_trace"]["events"].append({"side": 0, "event": {"job": JOB, "tick": 301, "kind": "guessed"}})
        path.write_text(json.dumps(result))
        report = cpe.analyze_run(run, criteria(arm="risk_off"))
        self.assertIn("bad_construction_trace", failure_codes(report))

    def test_cli_reads_exact_frozen_criteria_mapping_entry_without_rewriting_the_file(self):
        run = self.run_trace()
        path = Path(self.tmp.name) / "frozen-criteria.json"
        raw = json.dumps({"pressure-off": criteria(arm="risk_off")}).encode()
        path.write_bytes(raw)
        output = io.StringIO()
        with redirect_stdout(output):
            code = cpe.main(["--run", str(run), "--criteria", str(path), "--criterion-key", "pressure-off"])
        self.assertEqual(code, 0)
        report = json.loads(output.getvalue())
        self.assertEqual(report["criteria"]["source"]["sha256"], hashlib.sha256(raw).hexdigest())
        self.assertEqual(report["criteria"]["source"]["key"], "pressure-off")
        self.assertEqual(path.read_bytes(), raw)


class RealSchemaSmokeTests(unittest.TestCase):
    """Read-only schema smoke on an old real capture. No thresholds are derived from its outcome."""

    def test_old_real_run_loads_without_schema_failures(self):
        run = Path(__file__).resolve().parent.parent / "runs" / "ach-1131" / "open-risk"
        if not (run / "result.json").is_file():
            self.skipTest("old real run not present")
        report = cpe.analyze_run(run, cpe.risk_pressure_criteria("weak-raid-enabled"))
        codes = failure_codes(report)
        self.assertFalse(codes & {"unreadable_artifact", "bad_sides", "bad_event", "bad_job", "tick_out_of_bounds",
                                  "identity_without_los", "identity_mismatch", "frame_not_owned", "lifecycle_order",
                                  "job_record_mismatch", "unknown_job", "forged_job_ownership", "seed_mismatch"}, codes)
        self.assertEqual(report["run"]["horizon_tick"], 9000)
        self.assertEqual(len(report["run"]["inputs"]["result"]["sha256"]), 64)


if __name__ == "__main__":
    unittest.main()
