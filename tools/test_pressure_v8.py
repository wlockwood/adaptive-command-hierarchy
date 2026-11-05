"""Prospective static-source pressure tests. Never starts a simulator."""
import copy
import importlib.util
from pathlib import Path
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[1]
spec = importlib.util.spec_from_file_location("pressure_v8", ROOT / "examples/bar-opening/pressure-v8/pressure_v8.py")
v8 = importlib.util.module_from_spec(spec)
spec.loader.exec_module(v8)


class StaticPressureFixture(unittest.TestCase):
    def pressure_capture(self):
        job = dict(job=10, definition="armmex", builder=12, project=18, frame=19,
                   requested_position=dict(x=1920, z=768), state="canceled", progress=0.8,
                   completed_tick=None, activated=False)
        tower = dict(job=1000004, definition="armllt", builder=100, project=30, frame=90,
                     requested_position=dict(x=2336, z=768), state="completed", progress=1,
                     completed_tick=30, activated=True)
        events = [dict(side=side, event=dict(job=jid, tick=tick, kind=kind)) for side, jid, tick, kind in [
            (0, 10, 20, {"placed": dict(project=18, frame=19)}),
            (0, 10, 20, {"progress": dict(project=18, progress=0.01)}),
            (0, 10, 60, {"canceled": dict(project=18)}),
            (1, 1000004, 25, {"placed": dict(project=30, frame=90)}),
            (1, 1000004, 30, {"completed": dict(project=30, frame=90)}),
            (1, 1000004, 30, {"activated": dict(frame=90)})]]
        result = dict(name=v8.case_config(2710, False)["name"], seed=v8.SEED, ticks=v8.HORIZON,
                      rejected_actions=0, construction_trace=dict(events=events, truncated=False,
                      damage=[dict(tick=45, target=19, amount=75, remaining_health=100, attacker=None)]),
                      sides=[dict(side=0, jobs=[job]), dict(side=1, jobs=[tower])])
        frames = []
        for tick in range(v8.HORIZON + 1):
            own = [dict(id="12", definition="armck", active=True, health=760)]
            if 20 <= tick < 60:
                own.append(dict(id="19", definition="armmex", active=False, health=175 if tick < 45 else 100))
            red = [dict(id="90", definition="armllt", active=True, shots_fired=[1 if tick >= 45 else 0])] if tick >= 30 else []
            frames.append(dict(tick=tick, actors=[dict(side=0, units=own, contacts=[]), dict(side=1, units=red, contacts=[])]))
        replay = dict(sample_stride=1, final_tick=v8.HORIZON, frames=frames, decisions=[])
        return result, replay

    def test_strict_gate_requires_actual_unfinished_target_hit_and_built_turret(self):
        result, replay = self.pressure_capture()
        gate = v8.strict_gate(result, replay)
        self.assertTrue(gate["strict_N3_met"])
        self.assertEqual(gate["target_hits"][0]["tick"], 45)
        self.assertEqual(gate["actor_threat_identity"], "unobserved")
        self.assertEqual(gate["causal_shooter"], "unknown")
        self.assertEqual(gate["opponent_turret_first_shot_tick"], 45)

    def test_missing_late_wrong_or_completed_target_hits_do_not_qualify(self):
        for mutation in (lambda r, q: r["construction_trace"].update(damage=[]),
                         lambda r, q: r["construction_trace"]["damage"][0].update(tick=60),
                         lambda r, q: r["construction_trace"]["damage"][0].update(target=119),
                         lambda r, q: q["frames"][44]["actors"][0]["units"][1].update(active=True),
                         lambda r, q: r["sides"][1]["jobs"][0].update(activated=False)):
            result, replay = self.pressure_capture()
            mutation(result, replay)
            self.assertFalse(v8.strict_gate(result, replay)["strict_N3_met"])

    def test_coarse_or_truncated_capture_is_refused(self):
        result, replay = self.pressure_capture()
        replay["frames"].pop(44)
        with self.assertRaises(ValueError):
            v8.strict_gate(result, replay)
        result, replay = self.pressure_capture()
        result["construction_trace"]["truncated"] = True
        with self.assertRaises(ValueError):
            v8.strict_gate(result, replay)

    def test_pair_has_one_policy_change_and_no_appended_army(self):
        off, on = v8.case_config(2710, False), v8.case_config(2710, True)
        for config in (off, on):
            v8.validate(config, pressure=True)
            self.assertFalse(config["continued_production"])
            self.assertEqual([s["definition"] for s in config["plans"][0] if s["kind"] == "produce"], ["armck"])
            self.assertEqual([s["definition"] for s in config["plans"][1] if s["kind"] == "produce"], [])
            self.assertEqual([s["definition"] for s in config["plans"][1]].count("armllt"), 1)
            config.pop("name")
            config["adaptive_economy_per_side"][0].pop("risk_priced_continuation", None)
        self.assertEqual(off, on)

    def test_effective_plan_census_rejects_early_llt_appended_army_and_bad_ancestry(self):
        config = v8.case_config(2710, True)
        effective = dict(schema_version=1, sides=[dict(side=i, bootstrap_jobs=copy.deepcopy(plan),
                         host_jobs=copy.deepcopy(plan)) for i, plan in enumerate(config["plans"])])
        self.assertTrue(v8.validate_effective(effective, pressure=True, release=2710))
        for mutate in (lambda e: e["sides"][0]["bootstrap_jobs"][0].update(definition="armllt"),
                       lambda e: e["sides"][0]["host_jobs"].append(copy.deepcopy(e["sides"][0]["host_jobs"][-1])),
                       lambda e: e["sides"][1]["bootstrap_jobs"][-1].update(after=[]),
                       lambda e: e["sides"][1]["bootstrap_jobs"][-1].update(not_before_tick=2709)):
            broken = copy.deepcopy(effective)
            mutate(broken)
            with self.assertRaises(ValueError):
                v8.validate_effective(broken, pressure=True, release=2710)

    def test_normal_source_geometry_is_a_hypothesis_not_native_qualification(self):
        facts = v8.source_admission()
        self.assertEqual(facts["turret_metal"], 85)
        self.assertEqual(facts["turret_energy"], 680)
        self.assertEqual(facts["turret_build_work"], 2400)
        self.assertEqual(facts["turret_to_project"], 416)
        self.assertEqual(facts["native_nominal_range"], 430)
        self.assertFalse(facts["physical_pressure_proven"])
        self.assertGreater(facts["turret_to_project"], facts["frame_sight"])

    def test_a_mobile_or_wrong_source_shooter_is_refused(self):
        for replacement in ("armpw", "armguard"):
            config = v8.case_config(2710, True)
            config["plans"][1][-1]["definition"] = replacement
            with self.assertRaises(ValueError):
                v8.validate(config, pressure=True)

    def test_release_is_only_first_actual_progress_plus_frozen_offset(self):
        job = dict(job=10, definition="armmex", builder=12, project=18, frame=19,
                   requested_position=dict(x=1920, z=768), state="completed", progress=1,
                   completed_tick=3355, activated=True)
        events = [dict(side=0, event=dict(job=10, tick=tick, kind=kind)) for tick, kind in [
            (2680, {"placed": dict(project=18, frame=19)}),
            (2680, {"progress": dict(project=18, progress=0.001)}),
            (3355, {"completed": dict(project=18, frame=19)}),
            (3355, {"activated": dict(frame=19)})]]
        result = dict(name=v8.case_config(None, False)["name"], seed=v8.SEED, ticks=v8.HORIZON,
                      rejected_actions=0, referee=dict(damage_events=0),
                      construction_trace=dict(events=events, damage=[], truncated=False),
                      sides=[dict(side=0, jobs=[job], units=[dict(unit=12, definition="armck")])])
        self.assertEqual(v8.release_from_result(result), 2710)
        for mutate in (lambda r: r["construction_trace"].update(truncated=True),
                       lambda r: r["construction_trace"]["damage"].append({"tick": 2800}),
                       lambda r: r["sides"][0]["jobs"][0].update(state="canceled"),
                       lambda r: r.update(rejected_actions=1)):
            broken = copy.deepcopy(result)
            mutate(broken)
            with self.assertRaises(ValueError):
                v8.release_from_result(broken)

    def test_new_bundle_pins_inputs_and_refuses_overwrite_or_drift(self):
        with tempfile.TemporaryDirectory() as tmp:
            bundle = Path(tmp) / "prepared"
            manifest = v8.prepare(bundle)
            self.assertEqual(manifest["format"], "pressure-v8-registration")
            self.assertEqual(v8.check(bundle), [])
            self.assertEqual(manifest["proposal"]["world_calls"], 3)
            self.assertEqual(manifest["proposal"]["retries"], 0)
            with self.assertRaises(FileExistsError):
                v8.prepare(bundle)
            (bundle / "calibration.json").write_text("{}")
            self.assertTrue(v8.check(bundle))


if __name__ == "__main__":
    unittest.main()
