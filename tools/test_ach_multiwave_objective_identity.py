import unittest
from pathlib import Path
from unittest.mock import patch

from tools import ach_hierarchical_grounding as grounding


def mobile_job(side, slot, target, definition, *, state, completed):
    return {"job": side * 1_000_000 + slot + 1, "frame": target, "definition": definition,
            "requested_position": None, "state": state, "completed_tick": completed, "activated": True}


class MultiwaveObjectiveIdentityTests(unittest.TestCase):
    def setUp(self):
        self.scene = {"schema_version": 2, "name": "multiwave", "seed": 42, "max_ticks": 18000,
                      "plans": [[], []]}
        self.constructor = mobile_job(0, 9, 81, "armck", state="completed", completed=10451)
        self.enemy = mobile_job(1, 15, 147, "armwar", state="lost", completed=8927)
        self.own_unit = {"unit": 81, "role": "builder", "active": True, "health": 500.0, "definition": "armck"}
        self.sides = [{"side": 0, "units": [self.own_unit], "jobs": [self.constructor]},
                      {"side": 1, "units": [], "jobs": [self.enemy]}]
        self.death = {"unit": 147, "side": 1, "definition": "armwar", "role": "combat",
                      "was_active": True, "tick": 14706}
        self.destruction = {"unit": 147, "tick": 14706}
        self.prepared = {
            0: [{}] * 9 + [{"kind": "produce", "definition": "armck", "position": {"x": 1408.0, "z": 768.0}}],
            1: [{}] * 15 + [{"kind": "produce", "definition": "armwar", "position": {"x": 2526.0, "z": 2700.0}}],
        }
        self.objectives = [
            {"physical_success": True, "mission": {"issued": 13177, "deadline": 17071, "expires": 17071,
                "success": {"kind": "protect_until", "target": 81, "tick": 17071}}},
            {"physical_success": True, "mission": {"issued": 13397, "deadline": 18000, "expires": 18000,
                "success": {"kind": "destroy", "target": 147}}},
        ]

    def resolve(self, scene=None, prepared=True):
        return grounding.physical_objective_evidence(
            self.sides, self.objectives, scenario=scene or self.scene,
            casualties=[self.death], destructions=[self.destruction],
            prepared_jobs=self.prepared if prepared else None,
        )

    def test_verified_prepared_suffix_resolves_native_enemy_and_own_constructor(self):
        self.assertEqual(self.resolve(), ([
            ("destroy", 1, "armwar", 2526.0, 2700.0, "prepared_production", 15),
            ("protect_until", 0, "armck", 1408.0, 768.0, "prepared_production", 9),
        ], []))
        unresolved = ([], [("destroy", 147), ("protect_until", 81)])
        self.assertEqual(self.resolve(prepared=False), unresolved)
        self.assertEqual(self.resolve(scene=dict(self.scene, schema_version=1)), unresolved)

    def test_different_step_or_unproven_lifecycle_stays_unresolved(self):
        self.prepared[1][-1]["definition"] = "armrock"
        self.own_unit["role"] = "other"
        self.assertEqual(self.resolve(), ([], [("destroy", 147), ("protect_until", 81)]))
        self.prepared[1][-1]["definition"] = "armwar"
        self.own_unit["role"] = "builder"
        self.constructor["completed_tick"] = 17072
        self.destruction["tick"] = 13396
        self.death["tick"] = 13396
        self.assertEqual(self.resolve(), ([], [("destroy", 147), ("protect_until", 81)]))

    def test_destroyed_inactive_enemy_production_frame_has_prepared_identity(self):
        self.enemy.update(project=38, activated=False, completed_tick=None, progress=0.5917,
                          spent={"metal": 159.75, "energy": 1834.17})
        self.death["was_active"] = False
        resolved, unresolved = self.resolve()
        self.assertIn(("destroy", 1, "armwar", 2526.0, 2700.0, "prepared_production_frame", 15), resolved)
        self.assertEqual(unresolved, [])
        self.assertIn(("destroy", 147), self.resolve(scene=dict(self.scene, schema_version=1))[1])
        self.enemy["project"] = None
        self.assertIn(("destroy", 147), self.resolve()[1])
        self.enemy["project"] = 38
        self.destruction["tick"] += 1
        self.assertIn(("destroy", 147), self.resolve()[1])
        self.destruction["tick"] -= 1
        self.death["was_active"] = True
        self.assertIn(("destroy", 147), self.resolve()[1])
        self.death["was_active"] = False
        self.assertIn(("destroy", 147), self.resolve(prepared=False)[1])

    def test_prepared_identity_requires_matching_consumed_inputs(self):
        native = Path("run/matrix/case/identity/native")
        plan = {"schema_version": 1, "plan_sha256": "f" * 64,
                "inputs": {"map_sha256": "a" * 64, "catalog_sha256": "b" * 64},
                "sides": [{"side": side, "host_jobs": jobs} for side, jobs in self.prepared.items()]}
        docs = {native / "scenario.json": self.scene,
                native / "manifest.json": {"resolved_config": self.scene, "effective_plan": plan},
                native.parent / "preview-process" / "stdout.log": plan}
        pins = {native / "inputs" / "map.json": "a" * 64, native / "inputs" / "catalog.json": "b" * 64}
        with (patch.object(grounding, "read", side_effect=docs.__getitem__),
              patch.object(grounding, "sha256", side_effect=pins.__getitem__)):
            self.assertEqual(grounding.prepared_objective_jobs(native / "result.json", self.scene), self.prepared)
            pins[native / "inputs" / "map.json"] = "c" * 64
            self.assertIsNone(grounding.prepared_objective_jobs(native / "result.json", self.scene))
            pins[native / "inputs" / "map.json"] = "a" * 64
            docs[native.parent / "preview-process" / "stdout.log"] = dict(plan, sides=[])
            self.assertIsNone(grounding.prepared_objective_jobs(native / "result.json", self.scene))


if __name__ == "__main__":
    unittest.main()
