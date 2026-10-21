import importlib.util
import tempfile
import unittest
from pathlib import Path

spec = importlib.util.spec_from_file_location("builder", Path(__file__).with_name("build-bar-curriculum.py"))
builder = importlib.util.module_from_spec(spec)
spec.loader.exec_module(builder)


class FrozenBaselineTests(unittest.TestCase):
    def test_catalog_diff_reports_added_fields_without_changing_unchanged_values(self):
        old = {"weapons": [{"range": 710.0, "damage": 182.0}]}
        new = {"weapons": [{"range": 710.0, "damage": 182.0, "turret_yaw_limit_degrees": 90.0}]}
        self.assertEqual(builder.fact_diff(old, new), [{
            "path": "weapons/0/turret_yaw_limit_degrees", "change": "added", "new": 90.0}])

    def test_preserve_baseline_keeps_scenario_campaign_and_map_bytes(self):
        with tempfile.TemporaryDirectory() as directory:
            base, out = Path(directory) / "base", Path(directory) / "out"
            expected = {
                "training/raid.json": b'{ "mission": "raid" }\r\n',
                "campaign-hidden8-seed1.json": b'{"train":["training/raid.json"]}\n',
                "inputs/map.json": b'{"map_size":[3072,1536]}\n',
            }
            for relative, data in expected.items():
                path = base / relative
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_bytes(data)
            for relative in ["inputs/catalog.json", "inputs/manifest.json", "inputs/unit-db-records.json", "provenance.json"]:
                path = base / relative
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_text('{"old":true}')
                target = out / relative
                target.parent.mkdir(parents=True, exist_ok=True)
                target.write_text('{"fresh":true}')
            artifacts = builder.copy_baseline_artifacts(base, out)
            self.assertEqual(set(artifacts), set(expected))
            for relative, data in expected.items():
                self.assertEqual((out / relative).read_bytes(), data)
            self.assertEqual((out / "inputs/catalog.json").read_text(), '{"fresh":true}')


if __name__ == "__main__":
    unittest.main()
