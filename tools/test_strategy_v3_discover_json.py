import json
from pathlib import Path
import re
import tempfile
import unittest
from unittest.mock import patch

from tools import strategy_v3_discover_json as discovery
from tools.audit_strategy_v3_large_replays import location_signature
from tools.audit_strategy_v3_all_replays import empty_test_fixture, legacy_replay_dimensions
from tools.strategy_v3_legacy_map import find_matching_dimensions
from tools.audit_strategy_v3_7z_archives import inspect_json, large_replay_identity
from tools.audit_strategy_v3_legacy_maps import inspect as inspect_legacy
from tools.strategy_v3_preregistration import geometry_identity


class DiscoveryTests(unittest.TestCase):
    def test_nested_case_discovery_preserves_case_references(self):
        from tools.audit_strategy_v3_nested_cases import inspect
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / 'report.json'
            path.write_text(json.dumps({'report': {'cases': [{'map': 'other.json'}]}}))
            result, error = inspect(str(path), path.stat().st_size, path.stat().st_mtime_ns)
            self.assertIsNone(error)
            self.assertEqual(result['nested_cases'], 1)
            self.assertEqual(result['references'], [{'field': 'map', 'reference': 'other.json'}])

    def test_structured_scenario_path_is_included_in_reference_audit(self):
        from tools.audit_strategy_v3_nested_targets import structured_references
        data = {'cases': [{'scenario': {'path': 'inputs/case.json', 'sha256': 'a' * 64}}]}
        self.assertEqual(list(structured_references(data)),
                         [{'field': 'scenario.path', 'reference': 'inputs/case.json'}])

    def test_map_reference_formats_do_not_confuse_hashes_with_files(self):
        from tools.audit_strategy_v3_map_reference_formats import category
        self.assertEqual(category('a' * 64), 'hash')
        self.assertEqual(category('maps/arena.json'), 'json')
        self.assertEqual(category('maps/arena.bin'), 'other')
        self.assertEqual(category('arena'), 'symbolic')

    def test_large_legacy_replay_requires_root_dimensions_and_schema(self):
        head = b'{\n  "decisions": ['
        tail = b']\n  ],\n  "map_size": {"x": 3072, "z": 1536},\n  "name": "case",\n  "schema_version": 1,\n  "seed": 31\n}'
        kind, replay = large_replay_identity(head, tail)
        self.assertEqual(kind, 'legacy')
        self.assertEqual(replay['map_size'], {'x': 3072, 'z': 1536})
        with self.assertRaises(ValueError):
            large_replay_identity(head, tail.replace(b'  "map_size"', b'    "map_size"'))

    def test_legacy_map_requires_full_followup_when_dimensions_match(self):
        world = {'map_size': [4096, 4096], 'metal_spots': [], 'terrain': {}}
        self.assertEqual(find_matching_dimensions({'world': world}, {(4096, 4096)}), {(4096, 4096)})
        self.assertEqual(find_matching_dimensions(world, {(3072, 1536)}), set())
        world['map_size'][0] = float('nan')
        with self.assertRaises(ValueError):
            find_matching_dimensions(world, {(4096, 4096)})

    def test_archived_legacy_map_with_matching_dimensions_fails_closed(self):
        world = {'map_size': [4096, 4096], 'metal_spots': [], 'terrain': {}}
        with self.assertRaises(ValueError):
            inspect_json(json.dumps(world).encode(), 'legacy-map.json', re.compile(rb'999'),
                         set(), {(4096, 4096, ())})

    def test_loose_legacy_scan_detects_dimensions_and_checks_expected_hash(self):
        world = {'map_size': [4096, 4096], 'metal_spots': [], 'terrain': {}}
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / 'map.json'; path.write_text(json.dumps(world))
            stat = path.stat()
            digest, matches, error = inspect_legacy(path, stat.st_size, stat.st_mtime_ns, {(4096, 4096)})
            self.assertIsNone(error)
            self.assertEqual(matches, [(4096, 4096)])
            _, _, error = inspect_legacy(path, stat.st_size, stat.st_mtime_ns, {(4096, 4096)}, '0' * 64)
            self.assertIsNotNone(error)

    def test_empty_fixture_requires_zero_native_calls_and_consistent_results(self):
        replay = {'schema_version': 1, 'capture_mode': 'live_native_pass', 'opening': {},
                  'frames': [], 'seed': '1', 'final_tick': 10}
        result = {'sides': [], 'referee': {}, 'seed': 1, 'ticks': 10}
        self.assertTrue(empty_test_fixture(replay, result, {'native_calls': 0}))
        self.assertFalse(empty_test_fixture(replay, result, {'native_calls': 1}))

    def test_legacy_replay_dimensions_require_matching_configuration(self):
        replay = {'schema_version': 1, 'map_size': {'x': 1024, 'z': 512}}
        manifest = {'configuration': {'map_size': {'x': 1024, 'z': 512}}}
        legacy_replay_dimensions(replay, manifest, {(4096, 4096)})
        with self.assertRaises(ValueError):
            legacy_replay_dimensions(replay, manifest, {(1024, 512)})
        manifest['configuration']['map_size']['x'] = 999
        with self.assertRaises(ValueError):
            legacy_replay_dimensions(replay, manifest, {(4096, 4096)})

    def test_replay_location_signature_ignores_yield_but_not_positions(self):
        first = {'width': 100, 'depth': 100, 'metal_nodes': [{'x': 1, 'z': 2, 'yield_value': 5}]}
        second = {'width': 100, 'depth': 100, 'metal_nodes': [{'x': 1, 'z': 2, 'yield_value': 9}]}
        self.assertEqual(location_signature(first), location_signature(second))
        second['metal_nodes'][0]['x'] = 3
        self.assertNotEqual(location_signature(first), location_signature(second))
        second['metal_nodes'][0]['x'] = float('nan')
        with self.assertRaises(ValueError):
            location_signature(second)

    def test_finds_seed_and_nested_physical_map_without_manifest_name(self):
        world = {'width': 100, 'depth': 100, 'metal_nodes': []}
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / 'unusual.json'
            path.write_text(json.dumps({'seed': 123456, 'nested': {'world': world}}))
            result, error = discovery.inspect(path, re.compile(rb'(?<![0-9])123456(?![0-9])'),
                                              {geometry_identity(world)})
            self.assertIsNone(error)
            self.assertEqual(result['seed_hits'], [123456])
            self.assertEqual(result['structural_hits'], [geometry_identity(world)])
            self.assertIsNone(result['case_count'])
            result, error = discovery.inspect(path, re.compile(rb'123456'), set(), b'123')
            self.assertIsNone(error)
            self.assertEqual(result['seed_hits'], [123456])

    def test_finds_escaped_case_key_and_fails_closed_on_bad_json(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / 'unusual.json'
            path.write_text('{"ca\\u0073es": []}')
            result, error = discovery.inspect(path, re.compile(rb'999'), set())
            self.assertIsNone(error)
            self.assertEqual(result['case_count'], 0)
            path.write_text('{"cases":')
            result, error = discovery.inspect(path, re.compile(rb'999'), set())
            self.assertIsNone(result)
            self.assertIsNotNone(error)

    def test_oversize_possible_manifest_is_flagged_without_unbounded_parse(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / 'large.json'
            path.write_text(json.dumps({'padding': 'x' * 200, 'cases': [], 'seed': 123456}))
            with patch.object(discovery, 'MAX_PARSE_BYTES', 64):
                result, error = discovery.inspect(path, re.compile(rb'(?<![0-9])123456(?![0-9])'), set())
            self.assertEqual(error, 'oversize JSON requires semantic audit')
            self.assertEqual(result['seed_hits'], [123456])
            self.assertEqual(result['schema'], 'oversize')


if __name__ == '__main__':
    unittest.main()
