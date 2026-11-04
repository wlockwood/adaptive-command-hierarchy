"""Source-contract regressions for the optional barrier physics export."""
import hashlib
import importlib
import importlib.util
from pathlib import Path
import struct
import tempfile
import unittest

import defense_template_sources as sources


class PhysicsHelperTests(unittest.TestCase):
    def setUp(self):
        self.assertIsNotNone(importlib.util.find_spec("defense_source_physics"),
                             "the qualified source physics exporter is missing")
        self.physics = importlib.import_module("defense_source_physics")

    def test_model_midpoint_offsets_and_elliptical_corpse_are_sourced(self):
        with tempfile.TemporaryDirectory() as td:
            root = Path(td)
            model = root / "objects3d" / "wall.s3o"
            model.parent.mkdir()
            model.write_bytes(struct.pack("<12si5f16x", b"Spring unit\0", 0, 31, 47, 0, 22, 0))
            raw = {"objectname": "wall.s3o", "collisionvolumetype": "CylY",
                   "collisionvolumescales": "32 50 32", "collisionvolumeoffsets": "0 -3 0",
                   "customparams": {"objectify": True}, "corpse": "HEAP",
                   "featuredefs": {"heap": {"object": "wall.s3o", "blocking": False,
                       "collisionvolumetype": "CylY", "collisionvolumescales": "35 4 6"}}}
            entry = {"is_building": True, "simulation": {"weapons": []}}
            report = self.physics.qualify_unit("armfort", raw, entry, root)
            self.assertEqual(entry["simulation"]["collision_mid_y"], 19)
            self.assertEqual(entry["simulation"]["collision_radius_x"], 16)
            self.assertEqual(entry["corpse_collision_radius_x"], 17.5)
            self.assertEqual(entry["corpse_collision_radius_z"], 3)
            self.assertFalse(entry["corpse_blocks_movement"])
            self.assertTrue(entry["corpse_blocks_fire"])
            self.assertTrue(entry["neutral"])
            self.assertTrue(entry["stealth"])
            self.assertTrue(entry["sonar_stealth"])
            self.assertIn(model, report["dependencies"])

    def test_missing_or_malformed_model_cannot_be_qualified(self):
        with tempfile.TemporaryDirectory() as td:
            root = Path(td)
            raw = {"objectname": "missing.s3o", "collisionvolumescales": "32 22 32"}
            with self.assertRaisesRegex(ValueError, "model"):
                self.physics.qualify_unit("wall", raw, {"simulation": {"weapons": []}}, root)
            model = root / "objects3d" / "missing.s3o"
            model.parent.mkdir()
            model.write_bytes(b"bad header")
            with self.assertRaisesRegex(ValueError, "S3O"):
                self.physics.qualify_unit("wall", raw, {"simulation": {"weapons": []}}, root)

    def test_burst_beams_require_a_separate_qualification(self):
        with tempfile.TemporaryDirectory() as td:
            root = Path(td)
            model = root / "objects3d" / "unit.s3o"
            model.parent.mkdir()
            model.write_bytes(struct.pack("<12si5f16x", b"Spring unit\0", 0, 20, 20, 0, 10, 0))
            raw = {"objectname": "unit.s3o", "weapons": {1: {"def": "beam"}},
                   "weapondefs": {"beam": {"weapontype": "BeamLaser", "beamburst": True}}}
            entry = {"simulation": {"weapons": [{"source_mount": 1}]}}
            with self.assertRaisesRegex(ValueError, "beamburst"):
                self.physics.qualify_unit("beam", raw, entry, root)


class QualifiedCatalogTests(unittest.TestCase):
    def test_real_wall_beam_and_gauntlet_contracts_and_dependency_receipts(self):
        self.assertIn("qualified_physics", __import__("inspect").signature(sources.export_catalog).parameters,
                      "optional qualified export is missing")
        with tempfile.TemporaryDirectory() as td:
            result = sources.export_catalog(Path(td), extractor_radius=80,
                radius_provenance="source physics regression", units=("armdrag", "armfort", "armllt", "armguard"),
                qualified_physics=True)
        units = result["catalog"]["unit_catalog"]
        self.assertIn("barrier_collision_v1", result["catalog"]["required_capabilities"])
        self.assertEqual(units["armdrag"]["simulation"]["collision_mid_y"], 10)
        self.assertEqual(units["armfort"]["simulation"]["collision_mid_y"], 19)
        self.assertTrue(units["armfort"]["is_wall"])
        beam = units["armllt"]["simulation"]["weapons"][0]
        self.assertAlmostEqual(beam["damage_duration"], .1)
        self.assertEqual(beam["beam_min_intensity"], 0)
        self.assertTrue(beam["collide_friendly"])
        gauntlet = units["armguard"]["simulation"]["weapons"]
        self.assertEqual([w["source_mount"] for w in gauntlet], [1, 2])
        self.assertEqual(len({w["exclusive_group"] for w in gauntlet}), 1)
        self.assertFalse(gauntlet[0]["high_trajectory"])
        self.assertTrue(gauntlet[1]["high_trajectory"])
        self.assertTrue(gauntlet[0]["avoid_neutral"])
        self.assertFalse(gauntlet[1]["avoid_neutral"])
        self.assertFalse(gauntlet[0]["avoid_feature"])
        provenance = result["provenance"]
        bar = Path(provenance["bar"]["root"])
        dependencies = provenance["units"]["armdrag"]["dependency_files"]
        live = next(d for d in dependencies if d["path"].lower() == "objects3d/units/armdrag.s3o")
        self.assertEqual(live["sha256"], hashlib.sha256((bar / live["path"]).read_bytes()).hexdigest())
        self.assertTrue(any("unit_objectify.lua" in d["path"] for d in provenance["source_dependencies"]))
        self.assertFalse(any("only the priority mode is exported" in a.get("note", "")
                             for a in provenance["approximations"]))

    def test_legacy_export_remains_opted_out(self):
        with tempfile.TemporaryDirectory() as td:
            result = sources.export_catalog(Path(td), extractor_radius=80,
                radius_provenance="legacy regression", units=("armdrag",))
        self.assertNotIn("barrier_collision_v1", result["catalog"]["required_capabilities"])
        self.assertNotIn("neutral", result["catalog"]["unit_catalog"]["armdrag"])


if __name__ == "__main__":
    unittest.main()
