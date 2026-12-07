import json
from pathlib import Path
import re
import tempfile
import unittest
from unittest.mock import patch

from tools import strategy_v3_discover_json as discovery
from tools.audit_strategy_v3_large_replays import location_signature
from tools.strategy_v3_preregistration import geometry_identity


class DiscoveryTests(unittest.TestCase):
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
