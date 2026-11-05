"""Preregistration tests for unescorted construction risk. No native outcomes."""
import copy
import importlib.util
from pathlib import Path
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[1]
SPEC = importlib.util.spec_from_file_location(
    "pressure_v6", ROOT / "examples/bar-opening/pressure-v6/pressure_v6.py")
v6 = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(v6)


class PressureV6(unittest.TestCase):
    def test_only_scripted_blue_pawns_escort_requirement_and_family_identity_change(self):
        for release, risk in [(None, False), (3450, False), (3450, True)]:
            before = v6.v5.case_config(release, risk)
            after = v6.case_config(release, risk)
            removed = [step for step in before["plans"][0]
                       if step["kind"] == "produce" and step["definition"] == "armpw"]
            self.assertEqual(len(removed), 2)
            self.assertEqual(after["plans"][0], before["plans"][0][:-2])
            self.assertEqual([step["definition"] for step in after["plans"][0]
                              if step["kind"] == "produce"], ["armck"])
            self.assertFalse(after["adaptive_economy"]["safety"]["require_forward_escort"])
            self.assertFalse(after["continued_production"])
            after["name"] = before["name"]
            after["plans"][0] = before["plans"][0]
            after["adaptive_economy"]["safety"]["require_forward_escort"] = True
            self.assertEqual(after, before)
        self.assertEqual(v6.ENEMY_START, (2560, 1280))
        self.assertEqual(v6.ENEMY_FACTORY, (2432, 1120))
        self.assertEqual(v6.RULE, v6.v5.RULE)
        self.assertEqual(v6.map_config(), v6.v5.map_config())

    def test_risk_pair_preserves_everything_except_name_and_risk_switch(self):
        off, on = v6.case_config(3450, False), v6.case_config(3450, True)
        for config in [off, on]:
            v6.validate(config, pressure=True)
            self.assertFalse(config["adaptive_economy"]["safety"]["require_forward_escort"])
            config.pop("name")
            config["adaptive_economy"].pop("risk_priced_continuation", None)
        self.assertEqual(off, on)
        self.assertEqual([step["definition"] for step in v6.opponent_plan(3450)
                          if step["kind"] == "produce"], ["armpw", "armpw"])
        self.assertEqual(v6.opponent_plan(3450)[6]["not_before_tick"], 3450)
        self.assertEqual(v6.RULE["offset_ticks"], 30)

    def test_validation_refuses_blue_combat_escort_requirement_or_extra_production(self):
        for change in [
            lambda c: c["plans"][0].append(v6.v5.case_config(3450, False)["plans"][0][-2]),
            lambda c: c["adaptive_economy"]["safety"].update(require_forward_escort=True),
            lambda c: c.update(continued_production=True),
            lambda c: c["starts"][1].update(position={"x": 2560, "z": 1120}),
        ]:
            config = v6.case_config(3450, False)
            change(config)
            with self.assertRaises(ValueError):
                v6.validate(config, pressure=True)

    def test_v6_preparation_is_new_only_and_pins_the_unchanged_family_chain(self):
        frozen = v6.sha(v6.v5.__file__)
        with tempfile.TemporaryDirectory() as temp:
            out = Path(temp) / "prepared-v6"
            manifest = v6.prepare(out)
            self.assertEqual(manifest["format"], "pressure-v6-registration")
            self.assertEqual(v6.check(out), [])
            self.assertFalse((out / "pressure-off.json").exists())
            self.assertEqual(v6.read(out / "inputs/map.json"), v6.v5.map_config())
            self.assertIn(str(Path(v6.v5.__file__).resolve()),
                          [pin["path"] for pin in manifest["source_pins"]])
            with self.assertRaises(FileExistsError):
                v6.prepare(out)
        self.assertEqual(v6.sha(v6.v5.__file__), frozen)

    def test_release_retains_exact_progress_and_global_no_damage_calibration(self):
        result = {"name": v6.case_config(None, False)["name"], "seed": v6.SEED,
                  "ticks": v6.HORIZON, "rejected_actions": 0, "referee": {"damage_events": 0},
                  "construction_trace": {"truncated": False, "damage": [], "events": [
                      {"side": 0, "event": {"job": 9, "tick": 3330,
                       "kind": {"placed": {"project": 17, "frame": 200}}}},
                      {"side": 0, "event": {"job": 9, "tick": 3335,
                       "kind": {"progress": {"project": 17, "progress": .1}}}}]},
                  "sides": [{"side": 0, "jobs": [{"job": 9, "project": 17, "frame": 200,
                              "builder": 100, "definition": "armmex",
                              "requested_position": v6.point(v6.FORWARD)}],
                              "units": [{"unit": 100, "definition": "armck"}]},
                             {"side": 1, "jobs": []}]}
        self.assertEqual(v6.release_from_result(result), 3365)
        changed = copy.deepcopy(result)
        changed["referee"]["damage_events"] = 1
        with self.assertRaises(ValueError):
            v6.release_from_result(changed)
        changed = copy.deepcopy(result)
        changed["name"] = v6.v5.case_config(None, False)["name"]
        with self.assertRaises(ValueError):
            v6.release_from_result(changed)

    def test_timing_still_requires_actual_effective_opponent_bootstrap(self):
        target = dict(job=9, project=17, frame=200, definition="armmex",
                      requested_position=v6.point(v6.FORWARD), completed_tick=4009,
                      activated=True, progress=1.)
        result = {"sides": [{"side": 0, "jobs": [target]}, {"side": 1, "jobs": []}],
                  "construction_trace": {"events": []}}
        def witness(side, job, start, completed):
            for tick, kind in [(start, {"placed": {"project": job["project"], "frame": job["frame"]}}),
                               (completed, {"completed": {"project": job["project"], "frame": job["frame"]}}),
                               (completed+1, {"activated": {"frame": job["frame"]}})]:
                result["construction_trace"]["events"].append(
                    dict(side=side, event=dict(job=job["job"], tick=tick, kind=kind)))
        witness(0, target, 3330, 4009)
        program = v6.opponent_plan(None)
        for index, step in enumerate(program):
            job = dict(job=1000001+index, project=100+index, frame=200+index,
                       definition=step["definition"], requested_position=step["position"],
                       completed_tick=2000+index, activated=True, progress=1.)
            result["sides"][1]["jobs"].append(job)
            witness(1, job, 1000+index, 2000+index)
        effective = {"sides": [{}, {"bootstrap_jobs": program}]}
        report = v6.timing_preflight(result, 3365, effective)
        self.assertEqual(report, v6.v5.timing_preflight(result, 3365, effective))
        self.assertFalse(report["physical_pressure_proven"])
        changed = copy.deepcopy(result)
        changed["sides"][1]["jobs"].pop()
        with self.assertRaises(ValueError):
            v6.timing_preflight(changed, 3365, effective)


if __name__ == "__main__":
    unittest.main()
