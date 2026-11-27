import gzip
import hashlib
import json
from pathlib import Path
import tempfile
import unittest

from tools.harvest_opening_tactics import harvest, project_clip


def point(x, z):
    return {"x": x, "z": z}


class TacticalClipTests(unittest.TestCase):
    def test_archived_replay_is_verified_against_the_original_pinned_bytes(self):
        with tempfile.TemporaryDirectory() as scratch:
            root = Path(scratch)
            capture = root / "capture"
            native = capture / "fixture" / "native"
            (native / "inputs").mkdir(parents=True)

            def put(name, value):
                raw = json.dumps(value).encode()
                (native / name).write_bytes(raw)
                return hashlib.sha256(raw).hexdigest()

            scenario = dict(name="fixture", seed=7, map_size=point(800, 600), max_ticks=900)
            replay = dict(capture_mode="live_native_pass", ticks_per_second=30, name="fixture",
                          map_size=scenario["map_size"], seed=7, final_tick=900, frames=[], decisions=[])
            raw = json.dumps(replay).encode()
            archive = native / "replay.json.gz"
            archive.write_bytes(gzip.compress(raw))
            row = dict(split="assessment", replay_sha256=hashlib.sha256(raw).hexdigest(),
                       sha256=put("scenario.json", scenario),
                       pins=dict(catalog_path=put("inputs/catalog.json", {"unit_catalog": {}}),
                                 map_path=put("inputs/map.json", {})))
            (capture / "receipt.json").write_text(json.dumps({"cases": {"fixture": row}}), encoding="utf-8")
            self.assertEqual(harvest(capture, root / "clips", 1), [])
            archive.write_bytes(gzip.compress(raw + b" "))
            with self.assertRaisesRegex(ValueError, "frozen inputs changed"):
                harvest(capture, root / "rejected", 1)
            self.assertFalse((root / "rejected").exists())

    def test_clip_uses_assigned_own_units_and_precise_observed_contacts(self):
        def own(unit_id, definition, role, x):
            return {"id": unit_id, "side": 0, "definition": definition, "role": role,
                    "active": True, "position": point(x, 200), "health": 60, "max_health": 100}

        def contact(unit_id, visibility, x):
            return {"id": unit_id, "identity": "tank", "visibility": visibility,
                    "age_seconds": 0, "position_error": 0, "health_fraction": 0.5,
                    "position": point(x, 200)}

        actor = {
            "side": 0, "units": [own("1", "tank", "combat", 150), own("2", "lab", "factory", 100),
                                 own("3", "tank", "combat", 200)],
            "contacts": [contact("4", "line_of_sight", 500), contact("5", "radar", 550)],
        }
        order = {"id": "7", "revision": 1, "kind": "defend", "target": "2", "issued": 100,
                 "deadline": 2300, "expires": 2300, "rally": point(150, 200)}
        platoon = {"platoon": "8", "decision": {"mission": order, "tick": 300, "side": 0, "closures": []}}
        team = {
            "tick": 300, "side": 0, "assignments": [
                {"unit": "1", "platoon": "8", "state": "assigned"},
                {"unit": "3", "platoon": "8", "state": "transferring"},
            ],
        }
        catalog = {"tank": {"is_mobile": True, "is_builder": False, "sight_distance": 380,
                            "simulation": {"weapons": [{}], "max_speed": 20}},
                   "lab": {"is_mobile": False, "simulation": {"weapons": [], "max_speed": 0}}}
        scenario = project_clip(actor, team, platoon, catalog, point(800, 600), "case", 7)
        self.assertEqual(scenario["mission_targets"], ["source-2", None])
        self.assertEqual(scenario["max_ticks"], 1800)
        self.assertEqual([(s["name"], s["side"], s["health_fraction"]) for s in scenario["spawns"]],
                         [("source-1", 0, 0.6), ("source-2", 0, 0.6), ("source-4", 1, 0.5)])

        # The tactical learner is always encoded as side 0, independent of
        # which actor's observations supplied the clip.
        actor["side"] = team["side"] = platoon["decision"]["side"] = 1
        for unit in actor["units"]:
            unit["side"] = 1
        self.assertEqual(project_clip(actor, team, platoon, catalog, point(800, 600), "case", 7),
                         scenario)

        order.update(kind="raid", target="4")
        raid = project_clip(actor, team, platoon, catalog, point(800, 600), "case", 7)
        self.assertEqual(raid["mission_targets"], ["source-4", None])
        self.assertEqual(raid["bots"][1]["mission"], "hold")
        self.assertEqual([spawn["name"] for spawn in raid["spawns"]], ["source-1", "source-4"])

        # The opening can see farther when another unit supplies vision.
        # That observer is outside the exported platoon.
        actor["contacts"][0]["position"] = point(790, 200)
        self.assertIsNone(project_clip(actor, team, platoon, catalog, point(800, 600), "case", 7))
        actor["contacts"][0]["position"] = point(500, 200)
        actor["contacts"][0]["position_error"] = 20
        self.assertIsNone(project_clip(actor, team, platoon, catalog, point(800, 600), "case", 7))


if __name__ == "__main__":
    unittest.main()
