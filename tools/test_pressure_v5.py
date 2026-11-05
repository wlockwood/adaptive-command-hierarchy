"""Pure structural v5 repair tests. No World, subprocess, simulation or outcomes."""
import copy
import importlib.util
from pathlib import Path
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[1]
SPEC = importlib.util.spec_from_file_location(
    "pressure_v5", ROOT / "examples/bar-opening/pressure-v5/pressure_v5.py")
v5 = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(v5)


class PressureV5(unittest.TestCase):
    def test_only_commander_start_and_family_name_change_from_v4(self):
        self.assertEqual(v5.ENEMY_START, (2560, 1280))
        self.assertEqual(v5.ENEMY_FACTORY, (2432, 1120))
        for release, risk in [(None, False), (3450, False), (3450, True)]:
            previous = v5.v4.case_config(release, risk)
            current = v5.case_config(release, risk)
            self.assertIn("pressure-v5", current["name"])
            current["name"] = previous["name"]
            current["starts"][1]["position"] = previous["starts"][1]["position"]
            self.assertEqual(current, previous)
        plan = v5.opponent_plan(3450)
        for step in plan:
            if step["definition"] == "armlab" or step["kind"] == "produce":
                self.assertEqual(step["position"], {"x": 2432, "z": 1120})
        self.assertEqual(v5.RULE, v5.v4.RULE)
        self.assertEqual(v5.RULE["offset_ticks"], 30)
        self.assertEqual(v5.map_config(), v5.v4.map_config())
        self.assertAlmostEqual(v5.distance(v5.FORWARD, v5.ENEMY_MEX), 326.3372488699382)

    def test_risk_pair_changes_only_name_and_risk_switch(self):
        off, on = v5.case_config(3450, False), v5.case_config(3450, True)
        for config in [off, on]:
            v5.validate(config, pressure=True)
            config.pop("name")
            config["adaptive_economy"].pop("risk_priced_continuation", None)
        self.assertEqual(off, on)

    def test_start_and_factory_are_separate_validated_facts(self):
        for change in [
            lambda c: c["starts"][1].update(position={"x": 2432, "z": 1120}),
            lambda c: c["starts"][1].update(position={"x": 2560, "z": 1120}),
            lambda c: c["plans"][1][3].update(position={"x": 2560, "z": 1120}),
            lambda c: c["plans"][1][6].update(position={"x": 2560, "z": 1120}),
        ]:
            config = v5.case_config(3450, False)
            change(config)
            with self.assertRaises(ValueError):
                v5.validate(config, pressure=True)

    def test_new_preparation_is_pinned_new_only_and_contains_no_pressure_pair(self):
        frozen_v4 = v5.sha(v5.v4.__file__)
        with tempfile.TemporaryDirectory() as temp:
            out = Path(temp) / "prepared-v5"
            manifest = v5.prepare(out)
            self.assertEqual(manifest["format"], "pressure-v5-registration")
            self.assertEqual(manifest["proposal"], v5.v4.PROPOSAL)
            self.assertEqual(v5.check(out), [])
            self.assertEqual(v5.read(out / "inputs/map.json"), v5.v4.map_config())
            self.assertFalse((out / "pressure-off.json").exists())
            self.assertFalse((out / "pressure-on.json").exists())
            self.assertIn(str(Path(v5.v4.__file__).resolve()),
                          [pin["path"] for pin in manifest["source_pins"]])
            with self.assertRaises(FileExistsError):
                v5.prepare(out)
            (out / "inputs/map.json").write_bytes(b"{}")
            self.assertTrue(v5.check(out))
        self.assertEqual(v5.sha(v5.v4.__file__), frozen_v4)

    def test_release_keeps_v4_exact_progress_witness_and_v5_result_identity(self):
        result = {
            "name": v5.case_config(None, False)["name"], "seed": v5.SEED,
            "ticks": v5.HORIZON, "rejected_actions": 0,
            "referee": {"damage_events": 0},
            "construction_trace": {"truncated": False, "damage": [], "events": [
                {"side": 0, "event": {"job": 9, "tick": 3330,
                 "kind": {"placed": {"project": 17, "frame": 200}}}},
                {"side": 0, "event": {"job": 9, "tick": 3335,
                 "kind": {"progress": {"project": 17, "progress": .1}}}},
            ]},
            "sides": [{"side": 0, "jobs": [{"job": 9, "project": 17,
                       "frame": 200, "builder": 100, "definition": "armmex",
                       "requested_position": v5.point(v5.FORWARD)}],
                       "units": [{"unit": 100, "definition": "armck"}]},
                      {"side": 1, "jobs": []}],
        }
        self.assertEqual(v5.release_from_result(result), 3365)
        changed = copy.deepcopy(result)
        changed["name"] = v5.v4.case_config(None, False)["name"]
        with self.assertRaises(ValueError):
            v5.release_from_result(changed)
        changed = copy.deepcopy(result)
        changed["construction_trace"]["events"][1]["event"]["kind"]["progress"]["project"] = 18
        with self.assertRaises(ValueError):
            v5.release_from_result(changed)

    def test_timing_uses_actual_effective_bootstrap_witness_and_factory_origin(self):
        target = dict(job=9, project=17, frame=200, definition="armmex",
                      requested_position=v5.point(v5.FORWARD), completed_tick=4009,
                      activated=True, progress=1.)
        result = {"sides": [{"side": 0, "jobs": [target]},
                            {"side": 1, "jobs": []}],
                  "construction_trace": {"events": []}}
        def witness(side, job, placed, completed):
            for tick, kind in [(placed, {"placed": {"project": job["project"], "frame": job["frame"]}}),
                               (completed, {"completed": {"project": job["project"], "frame": job["frame"]}}),
                               (completed + 1, {"activated": {"frame": job["frame"]}})]:
                result["construction_trace"]["events"].append(
                    dict(side=side, event=dict(job=job["job"], tick=tick, kind=kind)))
        witness(0, target, 3330, 4009)
        program = v5.opponent_plan(None)
        for index, step in enumerate(program):
            job = dict(job=1000001+index, project=100+index, frame=200+index,
                       definition=step["definition"], requested_position=step["position"],
                       completed_tick=2000+index, activated=True, progress=1.)
            result["sides"][1]["jobs"].append(job)
            witness(1, job, 1000+index, 2000+index)
        effective = {"sides": [{}, {"bootstrap_jobs": program}]}
        report = v5.timing_preflight(result, 3365, effective)
        self.assertEqual(report, v5.v4.timing_preflight(result, 3365, effective))
        self.assertFalse(report["physical_pressure_proven"])
        changed = copy.deepcopy(effective)
        changed["sides"][1]["bootstrap_jobs"][3]["position"]["x"] += 16
        with self.assertRaises(ValueError):
            v5.timing_preflight(result, 3365, changed)
        changed = copy.deepcopy(result)
        changed["sides"][1]["jobs"].pop(0)
        with self.assertRaises(ValueError):
            v5.timing_preflight(changed, 3365, effective)


if __name__ == "__main__":
    unittest.main()
