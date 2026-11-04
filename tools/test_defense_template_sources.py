"""Source-backed catalog and lossless, strict native-map import tests."""
import copy
import hashlib
import json
from pathlib import Path
import tempfile
import struct
import unittest

import defense_template_sources as sources


def native_fixture():
    identity = {"map_name": "native test", "map_checksum": "123", "game_name": "BAR",
                "game_version": "test", "mod_checksum": "456", "engine_version": "test"}
    provenance = {"format": "visigoth.native_map", "format_version": 1,
                  "identity": identity, "extractor_radius": 80.0, "extraction_scale": 1.0,
                  "movement_schema": [{"name": "bot"}]}
    source = {"source_version": 1, "map_name": "native test", "content_hash": "sha256:fixture",
              "provenance": provenance, "width": 32.0, "depth": 32.0, "water_level": 0.0,
              "heights": {"cols": 5, "rows": 5, "origin_x": 0, "origin_z": 0,
                          "step_x": 8.0, "step_z": 8.0, "values": list(range(25))},
              "passability": [{"movement_class": "bot", "cols": 4, "rows": 4,
                               "cell_size_x": 8.0, "cell_size_z": 8.0,
                               "passable": [False, True] * 8}],
              "continuous_metal": {"extractor_radius": 80.0, "extraction_scale": 1.0,
                                   "density": {"cols": 2, "rows": 2, "origin_x": 8.0,
                                               "origin_z": 8.0, "step_x": 16.0,
                                               "step_z": 16.0, "values": [0, 14, 22, 0]}},
              "metal_nodes": [{"x": 12.0, "y": 3.0, "z": 20.0, "yield_value": 36}],
              "geothermal_nodes": [], "static_blockers": []}
    acquisition = {"format": "visigoth.native_map", "format_version": 1,
                   "content_hash": source["content_hash"], "identity": identity,
                   "order": "row_major_z_outer_x_inner", "frames": {"begin": 0, "end": 0},
                   "map": {"size_x": 32, "size_z": 32, "square_size": 8,
                           "metal_square_size": 16, "extractor_radius": 80.0},
                   "movedefs": [{"name": "bot"}], "fidelity_limits": ["native terrain masks"]}
    return source, acquisition


class NativeMapTests(unittest.TestCase):
    def test_full_native_import_preserves_patch_grid_nodes_heights_and_masks(self):
        source, acquisition = native_fixture()
        with tempfile.TemporaryDirectory() as td:
            root = Path(td)
            raw = json.dumps(source).encode()
            (root / "source.json").write_bytes(raw)
            acquisition["map_source_sha256"] = hashlib.sha256(raw).hexdigest()
            (root / "acquisition.json").write_text(json.dumps(acquisition))
            result = sources.import_native_map(root / "source.json", root / "acquisition.json",
                                               root / "out", required_classes=["bot"])
            self.assertEqual((root / "out" / "map.json").read_bytes(), raw)
            self.assertEqual(result["extractor_radius"], 80.0)
            self.assertEqual(result["metal_units"], "raw sum; extracts_metal 0.001 multiplies yield")

    def test_missing_or_coarse_map_layers_are_rejected(self):
        original, acquisition = native_fixture()
        mutations = [lambda s: s.update(continuous_metal=None),
                     lambda s: s.update(passability=[]),
                     lambda s: s["heights"].update(step_x=64),
                     lambda s: s["continuous_metal"]["density"].update(values=[1]),
                     lambda s: s["passability"][0]["passable"].__setitem__(0, 1),
                     lambda s: s["metal_nodes"][0].update(x=999),
                     lambda s: s["provenance"].update(minibar_approximation={"cell_size": 64})]
        for mutate in mutations:
            source = copy.deepcopy(original)
            mutate(source)
            with self.subTest(source=source), self.assertRaises(ValueError):
                sources.validate_native_map(source, acquisition, required_classes=["bot"])

    def test_missing_requested_movement_class_is_rejected(self):
        source, acquisition = native_fixture()
        with self.assertRaisesRegex(ValueError, "tank"):
            sources.validate_native_map(source, acquisition, required_classes=["tank"])

    def test_changed_source_bytes_are_rejected_even_if_json_is_valid(self):
        source, acquisition = native_fixture()
        with tempfile.TemporaryDirectory() as td:
            root = Path(td)
            (root / "source.json").write_text(json.dumps(source))
            acquisition["map_source_sha256"] = "0" * 64
            (root / "acquisition.json").write_text(json.dumps(acquisition))
            with self.assertRaisesRegex(ValueError, "SHA256"):
                sources.import_native_map(root / "source.json", root / "acquisition.json", root / "out")
            self.assertFalse((root / "out").exists())


class SourceCatalogTests(unittest.TestCase):
    def test_current_sources_export_explicit_walls_radius_slope_and_fresh_sensors(self):
        with tempfile.TemporaryDirectory() as td:
            result = sources.export_catalog(Path(td), extractor_radius=80,
                                            radius_provenance="explicit synthetic test radius")
            catalog, provenance = result["catalog"], result["provenance"]
            units = catalog["unit_catalog"]
            self.assertEqual(units["armmex"]["extract_range"], 80)
            self.assertTrue(units["armdrag"]["is_wall"])
            self.assertAlmostEqual(units["armmex"]["max_slope"], 0.5773502691896257)
            self.assertEqual(units["armllt"]["health"], 620)
            self.assertEqual(units["armllt"]["sight_distance"], 500)
            self.assertEqual(units["armllt"]["metal_cost"], 85)
            self.assertEqual(units["armllt"]["energy_cost"], 680)
            self.assertTrue(provenance["units"]["armllt"]["source_sha256"])
            self.assertEqual(provenance["unit_database"]["mode"], "fresh selected source records in memory")
            self.assertTrue(units["armllt"]["simulation"]["weapons"][0]["range_model"])

    def test_radius_requires_explicit_value_and_provenance(self):
        with tempfile.TemporaryDirectory() as td:
            for radius, note in [(0, "test"), (float("nan"), "test"), (80, "")]:
                with self.subTest(radius=radius, note=note), self.assertRaises(ValueError):
                    sources.export_catalog(Path(td), extractor_radius=radius, radius_provenance=note)


class ArchiveResearchTests(unittest.TestCase):
    def test_smf_preserves_raw_height_and_metal_samples_without_claiming_movement(self):
        # Engine uses /65536, not /65535: max uint16 remains below maxHeight.
        heights = [0, 32768, 65535] + [0] * (129 * 129 - 3)
        height_bytes = struct.pack("<" + "H" * len(heights), *heights)
        metal = bytes([0, 4, 8] + [0] * (64 * 64 - 3))
        header = struct.pack("<16s7i2f7i", b"spring map file\0", 1, 77, 128, 128,
                             8, 8, 32, 100, 400, 80, 0, 0, 0,
                             80 + len(height_bytes), 0, 0)
        result = sources.decode_smf(header + height_bytes + metal,
                                    min_height=100, max_height=400, max_metal=0.75)
        self.assertEqual(result["heights"]["values"][:2], [100.0, 250.0])
        self.assertAlmostEqual(result["heights"]["values"][2], 399.99542236328125)
        self.assertEqual(result["continuous_metal"]["density"]["values"][:3], [0, 3, 6])
        self.assertNotIn("passability", result)
        self.assertFalse(result["simulation_ready"])

    def test_smf_rejects_truncation_and_unrecognized_geometry(self):
        with self.assertRaises(ValueError):
            sources.decode_smf(b"short", min_height=0, max_height=1, max_metal=1)


if __name__ == "__main__":
    unittest.main()
