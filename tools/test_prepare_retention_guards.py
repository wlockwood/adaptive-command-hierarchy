"""Portable retention archive checks; no runs directory or native execution."""
import importlib.util
import json
import shutil
import subprocess
import sys
import tempfile
import unittest
from collections import Counter
from pathlib import Path

TOOL = Path(__file__).with_name("prepare-retention-guards.py")
SPEC = importlib.util.spec_from_file_location("retention", TOOL)
RETENTION = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(RETENTION)


class RetentionArchiveTests(unittest.TestCase):
    def test_complete_exact_seed_snapshot_and_baseline_provenance(self):
        index, _ = RETENTION.checked_archive(RETENTION.ARCHIVE)
        self.assertEqual(len(index["scenarios"]), 20)
        self.assertEqual(len(index["cells"]), 40)
        self.assertEqual(len({c["id"] for c in index["cells"]}), 40)
        self.assertEqual(Counter(c["seed"] for c in index["cells"]),
                         {7: 7, 19: 7, 31: 9, 43: 9, 101: 4, 103: 4})
        self.assertIn("not fresh or held-out", index["role"])
        self.assertEqual(index["origin_filter"], {"schema": "v2"})
        self.assertEqual(Counter(s["optimization_partition"] for s in index["scenarios"]),
                         {"train": 7, "development": 13})
        for scenario in index["scenarios"]:
            self.assertEqual(scenario["seeds"], sorted(c["seed"] for c in index["cells"]
                             if c["scenario"] == scenario["scenario"]))
            for key, expected in (
                ("catalog_path", "7fe015b5d22c26afd409c7526a0156cb0ac018d01f5e60322f027a9ab8d75acc"),
                ("map_path", "a6cfe2c14378c44ab693187b71931591662ea45f5c6167d8b45a543de4449a12"),
            ):
                self.assertEqual(scenario["resources"][key]["sha256"], expected)
        for cell in index["cells"]:
            self.assertEqual(cell["schema"], "v2")
            self.assertEqual(cell["side"], 0)
            self.assertEqual(cell["model_sha256"], index["baseline_model_sha256"])
            self.assertTrue(cell["baseline_parity"])
            self.assertTrue(cell["outcome"]["success"])
            self.assertTrue(cell["outcome"]["actor_completed"])
            self.assertEqual(cell["rejected"], 0)
            self.assertEqual(cell["completion_disagreements"], 0)
            self.assertIsInstance(cell["first_success_tick"], int)
            self.assertEqual(len(cell["summary_sha256"]), 64)

    def test_only_absolute_resource_paths_are_rewritten(self):
        index, payloads = RETENTION.checked_archive(RETENTION.ARCHIVE)
        changed = []
        for scenario in index["scenarios"]:
            original = payloads[scenario["preserved_original"]]
            portable = payloads[scenario["scenario"]]
            if scenario["resource_path_rewrites"]:
                changed.append(Path(scenario["original_path"]).stem)
                self.assertEqual(set(scenario["resource_path_rewrites"]),
                                 {"catalog_path", "map_path"})
                a, b = json.loads(original), json.loads(portable)
                for key in ("catalog_path", "map_path"):
                    a.pop(key)
                    b.pop(key)
                self.assertEqual(a, b)
            else:
                self.assertEqual(original, portable)
        self.assertEqual(changed, ["translate-z-minus128", "mirror-z"])

    def test_isolated_checkout_regenerates_every_byte_without_runs(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            tool = root / "tools" / TOOL.name
            tool.parent.mkdir()
            shutil.copyfile(TOOL, tool)
            source = root / "examples/bar-retention-guards"
            shutil.copytree(RETENTION.ARCHIVE, source)
            output = root / "prepared"
            result = subprocess.run([sys.executable, str(tool), "--out", str(output)],
                                    capture_output=True, text=True)
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertFalse((root / "runs").exists())
            _, expected = RETENTION.checked_archive(source)
            _, actual = RETENTION.checked_archive(output)
            self.assertEqual(expected, actual)

    def test_overwrite_refusal_preserves_existing_bytes(self):
        with tempfile.TemporaryDirectory() as temp:
            output = Path(temp) / "prepared"
            RETENTION.prepare(RETENTION.ARCHIVE, output)
            _, before = RETENTION.checked_archive(output)
            with self.assertRaises(FileExistsError):
                RETENTION.prepare(RETENTION.ARCHIVE, output)
            self.assertEqual(RETENTION.checked_archive(output)[1], before)

    def test_modified_index_is_rejected_before_creating_output(self):
        with tempfile.TemporaryDirectory() as temp:
            source = Path(temp) / "source"
            shutil.copytree(RETENTION.ARCHIVE, source)
            path = source / "source-index.json"
            path.write_bytes(path.read_bytes() + b" ")
            output = Path(temp) / "output"
            with self.assertRaisesRegex(ValueError, "index SHA256"):
                RETENTION.prepare(source, output)
            self.assertFalse(output.exists())

    def test_modified_resource_is_rejected_before_creating_output(self):
        with tempfile.TemporaryDirectory() as temp:
            source = Path(temp) / "source"
            shutil.copytree(RETENTION.ARCHIVE, source)
            path = source / "inputs/catalog.json"
            path.write_bytes(path.read_bytes() + b" ")
            output = Path(temp) / "output"
            with self.assertRaisesRegex(ValueError, "SHA256 mismatch"):
                RETENTION.prepare(source, output)
            self.assertFalse(output.exists())


if __name__ == "__main__":
    unittest.main()
