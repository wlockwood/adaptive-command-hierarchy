"""Pure v3 preparation/derivation fixtures. No World, native preview, optimizer or historical outcomes."""
import copy
import importlib.util
import json
from pathlib import Path
import tempfile
import unittest

ROOT = Path(__file__).resolve().parent.parent
PATH = ROOT / "examples/bar-opening/pressure-v3/pressure_v3.py"
SPEC = importlib.util.spec_from_file_location("pressure_v3", PATH)
v3 = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(v3)


def write(path, value):
    Path(path).write_text(json.dumps(value), encoding="utf-8")


class PressureV3(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.prepared = self.root / "prepared"
        self.registration = v3.prepare(self.prepared)

    def calibration(self, *, progress=True):
        run = self.root / "calibration"
        run.mkdir()
        config = json.loads((self.prepared / "calibration.json").read_text())
        (run / "scenario.json").write_bytes((self.prepared / "calibration.json").read_bytes())
        (run / "inputs").mkdir()
        for name in ("catalog.json", "map.json", "wind-contract.json"):
            (run / "inputs" / name).write_bytes((self.prepared / "inputs" / name).read_bytes())
        event = lambda tick, kind: {"side": 0, "event": {"job": 9, "tick": tick, "kind": kind}}
        events = [event(200, {"placed": {"project": 17, "frame": 200}})]
        if progress:
            events.append(event(220, {"progress": {"project": 17, "progress": 0.25, "spent": {"metal": 2.0, "energy": 5.0}}}))
        result = {"schema_version": 1, "name": config["name"], "seed": config["seed"], "ticks": config["max_ticks"],
                  "rejected_actions": 0, "sides": [{"side": 0, "jobs": [{"job": 9, "project": 17, "frame": 200,
                      "builder": 100, "definition": "armmex", "requested_position": {"x": 1920, "z": 768},
                      "state": "completed", "censored": False}], "units": [{"unit": 100, "definition": "armck"}]},
                      {"side": 1, "jobs": []}], "construction_trace": {"events": events, "damage": [], "truncated": False},
                  "referee": {"damage_events": 0}}
        write(run / "result.json", result)
        resolved = copy.deepcopy(config)
        for field in ("catalog_path", "map_path"):
            resolved[field] = str((self.prepared / config[field]).resolve())
        resolved["adaptive_energy"]["wind_contract_path"] = str((self.prepared / config["adaptive_energy"]["wind_contract_path"]).resolve())
        write(run / "manifest.json", {"schema_version": 1, "resolved_config": resolved,
               "effective_plan": {"inputs": {"map_sha256": v3.sha(run / "inputs/map.json"),
                   "catalog_sha256": v3.sha(run / "inputs/catalog.json"),
                   "wind_contract_sha256": v3.sha(run / "inputs/wind-contract.json")}}})
        return run

    def test_preregistration_has_exact_five_call_three_capture_proposal_and_no_pressure_outputs(self):
        self.assertEqual(self.registration["proposal"]["native_calls"], 5)
        self.assertEqual(self.registration["proposal"]["captures"], 3)
        self.assertEqual(self.registration["rule"]["offset_ticks"], 90)
        self.assertEqual(self.registration["status"], "unqualified-preregistration")
        self.assertFalse(list(self.prepared.glob("pressure-*.json")))
        self.assertEqual(v3.check(self.prepared), [])

    def test_gate_uses_first_actual_forward_progress_plus_ninety_and_freezes_all_four_cases(self):
        derived = v3.derive(self.prepared, self.calibration(), self.root / "derived")
        self.assertEqual(derived["release_tick"], 310)
        self.assertEqual(len(derived["cases"]), 4)
        for case in derived["cases"]:
            config = json.loads((self.root / "derived" / case["file"]).read_text())
            harasser = [step for step in config["plans"][1] if step["definition"] == "armflea"]
            self.assertEqual(harasser[0]["not_before_tick"], 310)
            v3.validate_config(config, pressure=True)
        self.assertEqual(v3.check(self.root / "derived"), [])

    def test_pairs_differ_only_name_risk_and_repeats_only_fixed_seed_capture(self):
        v3.derive(self.prepared, self.calibration(), self.root / "derived")
        read = lambda name: json.loads((self.root / "derived" / name).read_text())
        off, on = read("pressure-off.json"), read("pressure-on.json")
        for cfg in (off, on):
            cfg.pop("name")
            cfg["adaptive_economy"].pop("risk_priced_continuation", None)
        self.assertEqual(off, on)
        repeat = read("pressure-off-repeat.json")
        self.assertEqual(repeat["seed"], v3.REPEAT_SEED)
        repeat.pop("name")
        for field in ("seed", "capture_replay", "full_rate_replay"):
            repeat.pop(field)
            off.pop(field)
        self.assertEqual(off, repeat)

    def test_failed_missing_truncated_or_wrong_calibration_cannot_derive(self):
        run = self.calibration(progress=False)
        with self.assertRaises(v3.Refused):
            v3.derive(self.prepared, run, self.root / "derived")
        self.assertFalse((self.root / "derived").exists())
        result = json.loads((run / "result.json").read_text())
        result["construction_trace"]["truncated"] = True
        write(run / "result.json", result)
        with self.assertRaises(v3.Refused):
            v3.derive(self.prepared, run, self.root / "derived")

    def test_source_config_rule_and_calibration_input_drift_refuse_without_partial_output(self):
        run = self.calibration()
        (run / "inputs/map.json").write_bytes(b"{}");
        with self.assertRaises(v3.Refused):
            v3.derive(self.prepared, run, self.root / "derived")
        self.assertFalse((self.root / "derived").exists())
        rule = json.loads((self.prepared / "registration.json").read_text())
        rule["rule"]["offset_ticks"] = 91
        write(self.prepared / "registration.json", rule)
        self.assertTrue(v3.check(self.prepared))

    def test_new_validator_refuses_unknown_fields_wrong_gate_and_bad_dependency(self):
        config = v3.case_config(pressure=True, risk=False, seed=v3.SEED, capture=True, release=310)
        v3.validate_config(config, pressure=True)
        for change in (lambda c: c["plans"][1][6].update(not_before_tick=True),
                       lambda c: c["plans"][1][6].update(not_before_tick=6000),
                       lambda c: c["plans"][1][6].update(surprise=1),
                       lambda c: c["plans"][1][6].update(after=[6]),
                       lambda c: c["plans"][1].__setitem__(4, dict(c["plans"][1][4], definition="armflea", kind="produce"))):
            altered = copy.deepcopy(config)
            change(altered)
            with self.assertRaises(v3.Refused):
                v3.validate_config(altered, pressure=True)

    def test_existing_output_never_overwritten(self):
        with self.assertRaises(FileExistsError):
            v3.prepare(self.prepared)

    def test_calibration_wrong_identity_progress_before_placement_and_invented_project_refuse(self):
        run = self.calibration()
        result_path = run / "result.json"
        original = json.loads(result_path.read_text())
        for change in (lambda r: r.update(seed=v3.REPEAT_SEED),
                       lambda r: r.update(rejected_actions=1),
                       lambda r: r["referee"].update(damage_events=1),
                       lambda r: r["construction_trace"].update(truncated=True),
                       lambda r: r["construction_trace"]["events"][1]["event"].update(tick=100),
                       lambda r: r["construction_trace"]["events"][1]["event"]["kind"]["progress"].update(project=99),
                       lambda r: r["construction_trace"]["events"][1]["event"]["kind"]["progress"].update(progress=True)):
            result = copy.deepcopy(original)
            change(result)
            write(result_path, result)
            with self.assertRaises(v3.Refused):
                v3.derive(self.prepared, run, self.root / "derived")
            self.assertFalse((self.root / "derived").exists())
            self.assertFalse(list(self.root.glob("derived.partial-*")))

    def test_first_positive_actual_event_is_chosen_without_travel_or_later_progress_tuning(self):
        run = self.calibration()
        path = run / "result.json"
        result = json.loads(path.read_text())
        zero = copy.deepcopy(result["construction_trace"]["events"][-1])
        zero["event"]["tick"] = 210
        zero["event"]["kind"]["progress"]["progress"] = 0
        later = copy.deepcopy(zero)
        later["event"]["tick"] = 250
        later["event"]["kind"]["progress"]["progress"] = 0.5
        result["construction_trace"]["events"].insert(1, zero)
        result["construction_trace"]["events"].append(later)
        write(path, result)
        derived = v3.derive(self.prepared, run, self.root / "derived")
        self.assertEqual(derived["first_progress_tick"], 220)
        self.assertEqual(derived["release_tick"], 310)
        self.assertIn("none", self.registration["rule"]["travel_calibration"])

    def test_parser_metadata_is_validated_without_weakening_legacy_declared_step_schema(self):
        config = v3.case_config(pressure=True, risk=False, seed=v3.SEED, capture=True, release=310)
        parsed = copy.deepcopy(config["plans"][1])
        for step in parsed:
            step.update(require_previous_productive=False, siting=None)
        v3.validate_plan(parsed, v3.v2.catalog(), v3.HORIZON, parsed=True)
        with self.assertRaises(v3.Refused):
            v3.validate_plan(parsed, v3.v2.catalog(), v3.HORIZON)
        parsed[0]["require_previous_productive"] = "false"
        with self.assertRaises(v3.Refused):
            v3.validate_plan(parsed, v3.v2.catalog(), v3.HORIZON, parsed=True)

    def test_check_recomputes_timing_from_retained_calibration_even_if_manifest_is_resealed(self):
        v3.derive(self.prepared, self.calibration(), self.root / "derived")
        path = self.root / "derived/derived-manifest.json"
        body = json.loads(path.read_text())
        body.pop("integrity_sha256")
        body["first_progress_tick"] += 1
        body["release_tick"] += 1
        write(path, v3._seal(body))
        self.assertTrue(v3.check(self.root / "derived"))


if __name__ == "__main__":
    unittest.main()
