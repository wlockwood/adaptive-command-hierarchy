import unittest

import defense_template_archive as archive


class ArchiveCropTests(unittest.TestCase):
    def test_reviewed_defaults_reject_option_branches_that_change_source_values(self):
        archive.validate_reviewed_defaults({"dry": 0, "waterlevel": None, "roads": None, "waterdamage": None})
        for options in ({"waterlevel": 1}, {"dry": 1}, {"waterdamage": True}, {"unknown": 0}):
            with self.subTest(options=options), self.assertRaises(ValueError):
                archive.validate_reviewed_defaults(options)
    def test_override_review_requires_exact_script_hash(self):
        import hashlib
        raw = b"reviewed static default options"
        want = hashlib.sha256(raw).hexdigest()
        self.assertEqual(archive.review_override("mapconfig/mapinfo/options.lua", raw,
                         {"mapconfig/mapinfo/options.lua": want}), want)
        with self.assertRaises(ValueError):
            archive.review_override("mapconfig/mapinfo/options.lua", raw + b"changed",
                                    {"mapconfig/mapinfo/options.lua": want})
    def test_crop_keeps_patch_shape_density_and_native_height_spacing(self):
        heights = {"cols": 9, "rows": 9, "origin_x": 0, "origin_z": 0,
                   "step_x": 8, "step_z": 8, "values": [10] * 81}
        density = {"cols": 4, "rows": 4, "origin_x": 8, "origin_z": 8,
                   "step_x": 16, "step_z": 16,
                   "values": [0, 0, 0, 0, 0, 100, 200, 0, 0, 0, 300, 0, 0, 0, 0, 0]}
        source = {"width": 64, "depth": 64, "heights": heights,
                  "continuous_metal": {"density": density, "extractor_radius": 20, "extraction_scale": 1},
                  "provenance": {"format": "ach.smf_archive_approximation", "gravity": 100}}
        result = archive.crop_map(source, x=16, z=16, width=32, depth=32,
                                  movement_rules={"bot": {"max_slope_degrees": 30, "max_water_depth": 0}})
        self.assertEqual(result["heights"]["values"], [10] * 25)
        self.assertEqual(result["continuous_metal"]["density"]["values"], [100, 200, 0, 300])
        self.assertEqual(len(result["metal_nodes"]), 1)
        self.assertEqual(result["metal_nodes"][0]["yield_value"], 600)
        self.assertEqual(result["ach_provenance"]["crop_origin"], {"x": 16, "z": 16})
        self.assertEqual(result["ach_provenance"]["movement_fidelity"], "approximate source-slope masks")

    def test_extraction_circle_uses_strict_center_distance_and_raw_scale(self):
        density = {"cols": 2, "rows": 2, "step_x": 16, "step_z": 16,
                   "origin_x": 8, "origin_z": 8, "values": [100, 200, 300, 400]}
        self.assertEqual(archive.extraction_yield(density, 8, 8, 16), 100)
        self.assertEqual(archive.extraction_yield(density, 16, 16, 12), 1000)

    def test_clipped_metal_patches_are_not_promoted_as_complete_nodes(self):
        density = {"cols": 2, "rows": 2, "step_x": 16, "step_z": 16,
                   "origin_x": 8, "origin_z": 8, "values": [100, 0, 0, 0]}
        nodes, report = archive.patch_nodes(density, radius=20)
        self.assertEqual(nodes, [])
        self.assertEqual(report["boundary_components_omitted"], 1)

    def test_catalog_projection_changes_map_defaults_but_preserves_explicit_weapon_gravity(self):
        # armstump defaults to map gravity; armart supplies explicit mygravity.
        catalog = {"unit_catalog": {"armstump": {"extracts_metal": 0, "simulation": {"weapons": [
            {"source_mount": 1, "weapon_type": "Cannon", "projectile_gravity": 130}]}},
            "armart": {"extracts_metal": 0, "simulation": {"weapons": [
            {"source_mount": 1, "weapon_type": "Cannon", "projectile_gravity": 248.4}]}},
            "armmex": {"extracts_metal": 0.001, "extract_range": 64, "simulation": {"weapons": []}}}}
        source = {"continuous_metal": {"extractor_radius": 120},
                  "ach_provenance": {"gravity": 100, "archive_sha256": "test"}}
        result, report = archive.project_catalog_for_map(catalog, source)
        self.assertEqual(result["unit_catalog"]["armstump"]["simulation"]["weapons"][0]["projectile_gravity"], 100)
        self.assertEqual(result["unit_catalog"]["armart"]["simulation"]["weapons"][0]["projectile_gravity"], 248.4)
        self.assertEqual(result["unit_catalog"]["armmex"]["extract_range"], 120)
        self.assertEqual(catalog["unit_catalog"]["armmex"]["extract_range"], 64)
        self.assertEqual(report["gravity"], 100)


if __name__ == "__main__":
    unittest.main()
