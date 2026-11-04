import copy
import json
import hashlib
from pathlib import Path
import tempfile
import unittest

import defense_template_transfer as transfer


def inputs(root):
    units = {name: {"metal_cost": 1, "energy_cost": 1, "build_time": 1,
                    "footprint": [2, 2], "simulation": {"radius": 1}, "movement_class": "bot2",
                    "extracts_metal": .001 if name == "armmex" else 0}
             for name in ("armmex", "armllt", "armbeamer", "armhlt", "armdrag", "armpw")}
    catalog = {"unit_catalog": units}
    source = {"source_version": 1, "width": 64, "depth": 64,
              "ach_provenance": {"format": "ach.smf_archive_approximation", "extractor_radius": 4,
                                  "gravity": 100, "archive_sha256": "fake-archive-hash",
                                  "movement_fidelity": "approximate source-slope masks"},
              "heights": {"cols": 9, "rows": 9, "origin_x": 0, "origin_z": 0,
                          "step_x": 8, "step_z": 8, "values": [10] * 81},
              "continuous_metal": {"extractor_radius": 4, "extraction_scale": 1,
                                   "density": {"cols": 4, "rows": 4, "step_x": 16, "step_z": 16,
                                               "origin_x": 8, "origin_z": 8, "values": [10] * 16}},
              "passability": [{"movement_class": "bot2", "cols": 8, "rows": 8,
                               "cell_size_x": 8, "cell_size_z": 8, "passable": [True] * 64}],
              "metal_nodes": [{"x": 48, "y": 10, "z": 32, "yield_value": 10}]}
    case = {"id": "transfer-protect", "family": "archive-study", "split": "train", "map": "map.json",
            "mission": "protect_extractors", "protected_nodes": [0], "anchor": [32, 32],
            "frontage": 16, "attack_goal": [48, 32], "attackers": [{"definition": "armpw", "position": [8, 32], "facing": "east"}],
            "region": {"min": [40, 16], "max": [56, 48]}, "extractor_radius": 4, "seeds": [31], "max_ticks": 30}
    for name, data in (("map.json", source), ("catalog.json", catalog), ("cases.json", [case])):
        (root / name).write_text(json.dumps(data))
    (root / "catalog-projection.json").write_text(json.dumps({
        "format": "ach.map_catalog_projection", "version": 1, "gravity": 100,
        "extractor_radius": 4, "source_archive_sha256": "fake-archive-hash",
        "catalog_sha256": hashlib.sha256((root / "catalog.json").read_bytes()).hexdigest()}))
    return source, case


class TransferTests(unittest.TestCase):
    def test_base_rotation_preserves_recipe_angles_and_records_orientation(self):
        for angle in (-45,180):
            with tempfile.TemporaryDirectory() as td:
                root=Path(td)
                inputs(root)
                manifest=transfer.prepare_transfer(root/'map.json',root/'catalog.json',root/'cases.json',
                                                   root/'out',allow_archive_approximation=True,
                                                   template_base_rotation=angle)
                self.assertEqual(manifest['template_base_rotation'],angle)
                self.assertEqual(manifest['templates'][1]['rotation'],angle)
                self.assertEqual({t['rotation'] for t in manifest['templates'][12:]},
                                 {angle-20,angle,angle+20})

    def test_invalid_base_rotation_fails_before_output_exists(self):
        for angle in (float('nan'),float('inf'),-181,181,True):
            with tempfile.TemporaryDirectory() as td:
                root=Path(td)
                inputs(root)
                with self.assertRaisesRegex(ValueError,'rotation'):
                    transfer.prepare_transfer(root/'map.json',root/'catalog.json',root/'cases.json',
                                              root/'out',allow_archive_approximation=True,
                                              template_base_rotation=angle)
                self.assertFalse((root/'out').exists())

    def test_opted_in_archive_bundle_retains_bytes_and_independent_study_label(self):
        with tempfile.TemporaryDirectory() as td:
            root = Path(td)
            inputs(root)
            manifest = transfer.prepare_transfer(root / "map.json", root / "catalog.json", root / "cases.json",
                                                 root / "out", allow_archive_approximation=True)
            self.assertEqual(manifest["fixture_kind"], "archive_approximation_transfer")
            self.assertEqual(manifest["smoke_case_ids"], ["transfer-protect"])
            self.assertIn("independent exposed map study", manifest["split_contract"])
            self.assertEqual((root / "out/maps/map.json").read_bytes(), (root / "map.json").read_bytes())
            self.assertTrue((root / "out/catalog.json").exists())

    def test_archive_requires_explicit_opt_in_before_writing(self):
        with tempfile.TemporaryDirectory() as td:
            root = Path(td)
            inputs(root)
            with self.assertRaisesRegex(ValueError, "allow-archive"):
                transfer.prepare_transfer(root / "map.json", root / "catalog.json", root / "cases.json", root / "out")
            self.assertFalse((root / "out").exists())

    def test_invalid_geometry_and_overlapping_disks_fail_before_writing(self):
        for change in (lambda c: c.update(protected_nodes=[1]), lambda c: c.update(anchor=[100, 32]),
                       lambda c: c.update(extractor_radius=8), lambda c: c.update(split="holdout"),
                       lambda c: c["attackers"][0].update(position=[48, 32])):
            with tempfile.TemporaryDirectory() as td:
                root = Path(td)
                _, case = inputs(root)
                change(case)
                (root / "cases.json").write_text(json.dumps([case]))
                with self.assertRaises(ValueError):
                    transfer.prepare_transfer(root / "map.json", root / "catalog.json", root / "cases.json", root / "out",
                                               allow_archive_approximation=True)
                self.assertFalse((root / "out").exists())

    def test_overlapping_selected_disks_fail_before_writing(self):
        with tempfile.TemporaryDirectory() as td:
            root = Path(td)
            source, case = inputs(root)
            source["metal_nodes"].append({"x": 52, "y": 10, "z": 32, "yield_value": 20})
            case["protected_nodes"] = [0, 1]
            (root / "map.json").write_text(json.dumps(source))
            (root / "cases.json").write_text(json.dumps([case]))
            with self.assertRaisesRegex(ValueError, "disks overlap"):
                transfer.prepare_transfer(root / "map.json", root / "catalog.json", root / "cases.json", root / "out",
                                           allow_archive_approximation=True)
            self.assertFalse((root / "out").exists())

    def test_body_clearance_rejects_passable_center_touching_blocked_neighbor(self):
        with tempfile.TemporaryDirectory() as td:
            root = Path(td)
            source, case = inputs(root)
            # Tactical16 cell at x16..32,z32..48 samples native8 cell(3,5).
            source["passability"][0]["passable"][5 * 8 + 3] = False
            case["attackers"][0]["position"] = [16, 32]
            (root / "map.json").write_text(json.dumps(source))
            (root / "cases.json").write_text(json.dumps([case]))
            with self.assertRaisesRegex(ValueError, "body clearance"):
                transfer.prepare_transfer(root / "map.json", root / "catalog.json", root / "cases.json", root / "out",
                                           allow_archive_approximation=True)
            self.assertFalse((root / "out").exists())

    def test_same_radius_modified_catalog_requires_matching_projection_before_writing(self):
        with tempfile.TemporaryDirectory() as td:
            root = Path(td)
            inputs(root)
            catalog = json.loads((root / "catalog.json").read_bytes())
            catalog["unit_catalog"]["armpw"]["simulation"]["projectile_gravity"] = 130
            (root / "catalog.json").write_text(json.dumps(catalog))
            with self.assertRaisesRegex(ValueError, "projection"):
                transfer.prepare_transfer(root / "map.json", root / "catalog.json", root / "cases.json", root / "out",
                                           allow_archive_approximation=True)
            self.assertFalse((root / "out").exists())

    def test_projection_must_match_archive_gravity_and_radius(self):
        for key, value in (("source_archive_sha256", "other-archive"), ("gravity", 130),
                           ("extractor_radius", 8), ("format", "unrelated"), ("version", 2)):
            with tempfile.TemporaryDirectory() as td:
                root = Path(td)
                inputs(root)
                report = json.loads((root / "catalog-projection.json").read_bytes())
                report[key] = value
                (root / "catalog-projection.json").write_text(json.dumps(report))
                with self.assertRaisesRegex(ValueError, "projection"):
                    transfer.prepare_transfer(root / "map.json", root / "catalog.json", root / "cases.json", root / "out",
                                               allow_archive_approximation=True)
                self.assertFalse((root / "out").exists())


if __name__ == "__main__":
    unittest.main()
