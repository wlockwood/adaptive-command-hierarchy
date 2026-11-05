"""Controlled fake launchers/processes only: no native executable or World."""
import importlib.util
import json
import os
from pathlib import Path
import shutil
import sys
import tempfile
import unittest
from unittest.mock import patch

SPEC = importlib.util.spec_from_file_location("strategic_probe", Path(__file__).with_name("strategic_opening_probe.py"))
probe = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(probe)


class Probe(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.exe = self.root / "frozen/ach-opening.exe"
        self.exe.parent.mkdir()
        self.exe.write_bytes(b"CONTROLLED FAKE, NEVER EXECUTED")
        source = self.root / "frozen-source.rs"
        source.write_text("source pin")
        metadata = self.root / "build-output.txt"
        metadata.write_text("fake build output")
        self.receipt = self.root / "build-receipt.json"
        probe.write(self.receipt, dict(artifacts={"ach-opening.exe": probe.pin(self.exe)},
            sources=[probe.pin(source)], build_metadata=probe.pin(metadata),
            build_identity=dict(algorithm="fnv1a64-path-and-content-v1", ach="fake", minibar="fake")))
        for name, value in (("BUILD_RECEIPT_SHA", probe.sha(self.receipt)), ("EXPECTED_EXE", self.exe)):
            context = patch.object(probe, name, value)
            context.start()
            self.addCleanup(context.stop)
        self.previews = self.root / "previews"
        self.run = self.root / "run"

    def preview(self, scenario):
        config = probe.read(scenario)
        return dict(schema_version=1, plan_sha256="a" * 64, wind={},
            inputs=dict(config_sha256="b" * 64,
                map_sha256=probe.sha(Path(scenario).parent / config["map_path"]),
                catalog_sha256=probe.sha(Path(scenario).parent / config["catalog_path"]),
                wind_contract_sha256=probe.sha(Path(scenario).parent / config["adaptive_energy"]["wind_contract_path"]) if "adaptive_energy" in config else None),
            sides=[dict(side=i, required_initial_jobs=1, bootstrap_jobs=[{"definition": "armmex"}],
                host_jobs=[{"definition": "armmex"}]) for i in (0, 1)])

    def fake_preview(self, argv, **kwargs):
        self.assertEqual(argv[1], "--preview")
        self.assertEqual(kwargs["timeout_seconds"], 30)
        kwargs["before_launch"]()
        kwargs["on_launch"](999999)
        Path(kwargs["stdout_path"]).write_text(json.dumps(self.preview(argv[2])))
        Path(kwargs["stderr_path"]).write_text("")
        return dict(status="exited", returncode=0, elapsed=.01, bytes_written=100)

    def prepare(self):
        probe.preview_all(probe.DEFAULT_FAMILY, self.exe, self.receipt, self.previews,
            launcher=self.fake_preview, free_bytes=lambda: 100 * 1024**3)
        probe.register(self.previews, self.run)

    def fake_native(self, argv, bad_name=False, **kwargs):
        self.assertEqual(argv[1], "--scenario")
        intent = probe.read(Path(kwargs["cwd"]) / "intent.json")
        journal = (self.run / "journal.jsonl").read_text()
        self.assertIn('"kind":"charged"', journal)
        self.assertTrue(intent["charged_before_launch"])
        kwargs["before_launch"]()
        kwargs["on_launch"](999999)
        scenario, output, qualification = Path(argv[2]), Path(argv[4]), Path(argv[6])
        cfg = probe.read(scenario)
        output.mkdir()
        (output / "inputs").mkdir()
        shutil.copyfile(scenario, output / "scenario.json")
        for field, name in (("map_path", "map.json"), ("catalog_path", "catalog.json")):
            shutil.copyfile(scenario.parent / cfg[field], output / "inputs" / name)
        if "adaptive_energy" in cfg:
            shutil.copyfile(scenario.parent / cfg["adaptive_energy"]["wind_contract_path"], output / "inputs/wind-contract.json")
        shutil.copyfile(qualification, output / "inputs/qualification-manifest.json")
        probe.write(output / "manifest.json", dict(effective_plan=self.preview(scenario)))
        probe.write(output / "result.json", dict(name="WRONG" if bad_name else cfg["name"], seed=cfg["seed"], ticks=cfg["max_ticks"]))
        native_ledger = qualification.with_suffix(".ledger.jsonl")
        old = native_ledger.read_text().splitlines() if native_ledger.exists() else []
        row = dict(call=len(old) + 1, stage="C", case=cfg["name"], max_ticks=9000, full_capture=cfg["capture_replay"], recorded_before_execution=True,
                   qualification_identity=probe.owned.fnv1a64_bytes(qualification.read_bytes()))
        with native_ledger.open("a") as stream:
            stream.write(json.dumps(row) + "\n")
        Path(kwargs["stdout_path"]).write_text("controlled fake native")
        Path(kwargs["stderr_path"]).write_text("")
        return dict(status="exited", returncode=0, elapsed=.01, bytes_written=100)

    def test_previews_and_register_do_not_launch_world_and_are_new_only(self):
        self.prepare()
        self.assertEqual(probe.verify_previews(self.previews)["world_calls"], 0)
        registration, _, _, charges = probe.check_registered(self.run)
        self.assertEqual(charges, [])
        self.assertEqual(registration["limits"]["max_calls"], 6)
        self.assertEqual(probe.read(self.run / "qualification.json")["max_captures"], 4)
        with self.assertRaises(FileExistsError):
            probe.register(self.previews, self.run)

    def test_root_existing_previews_are_adopted_without_launch(self):
        for row in probe.family.CASES:
            folder = self.previews / row[0]
            folder.mkdir(parents=True)
            probe.write(folder / "preview.json", self.preview(probe.DEFAULT_FAMILY / (row[0] + ".json")))
            probe.write(folder / "process.json", dict(status="exited", returncode=0, elapsed=.1))
        def forbidden(*args, **kwargs):
            self.fail("existing previews must never be rerun")
        probe.preview_all(probe.DEFAULT_FAMILY, self.exe, self.receipt, self.previews, launcher=forbidden)
        self.assertEqual(len(probe.verify_previews(self.previews)["previews"]), 6)

    def test_charge_precedes_launch_all_six_and_no_retry_or_unknown_label(self):
        self.prepare()
        with self.assertRaises(ValueError):
            probe.run_case(self.run, "unknown", launcher=self.fake_native)
        for row in probe.family.CASES:
            result = probe.run_case(self.run, row[0], launcher=self.fake_native, free_bytes=lambda: 100 * 1024**3)
            self.assertEqual(result["status"], "completed")
        self.assertEqual(len(probe.check_registered(self.run)[3]), 6)
        with self.assertRaises(ValueError):
            probe.run_case(self.run, probe.family.CASES[0][0], launcher=self.fake_native)

    def test_failed_identity_is_retained_but_does_not_filter_next_case(self):
        self.prepare()
        result = probe.run_case(self.run, "normal-economy", launcher=lambda *a, **kw: self.fake_native(*a, bad_name=True, **kw), free_bytes=lambda: 100 * 1024**3)
        self.assertEqual(result["status"], "failed")
        result = probe.run_case(self.run, "normal-military", launcher=self.fake_native, free_bytes=lambda: 100 * 1024**3)
        self.assertEqual(result["status"], "completed")

    def test_executable_drift_and_contract_expiry_refuse_before_charge(self):
        self.prepare()
        registration = probe.read(self.run / "registration.json")
        with self.assertRaises(ValueError):
            probe.run_case(self.run, "normal-economy", clock=lambda: registration["deadline"] + 1)
        self.assertEqual(probe.check_registered(self.run)[3], [])
        self.exe.write_bytes(b"different fake")
        with self.assertRaises(ValueError):
            probe.check_registered(self.run)

    def test_late_ledger_failure_cannot_retain_completed_status(self):
        self.prepare()
        def missing_native_charge(*args, **kwargs):
            result = self.fake_native(*args, **kwargs)
            (self.run / "qualification.ledger.jsonl").unlink()
            return result
        result = probe.run_case(self.run, "normal-economy", launcher=missing_native_charge,
                                free_bytes=lambda: 100 * 1024**3)
        self.assertEqual(result["status"], "failed")
        self.assertIn("lacks charged native call", result["reason"])

    def test_owned_fake_python_timeout_is_cleaned_up(self):
        # The only actual child in this suite is harmless Python sleep, owned by
        # the production process primitive; it imports no game/native code.
        result = probe.owned.run_owned([sys.executable, "-c", "import time; time.sleep(5)"],
            cwd=self.root, env=os.environ.copy(), stdout_path=self.root / "sleep.stdout",
            stderr_path=self.root / "sleep.stderr", timeout_seconds=.1, byte_limit=1024,
            measure=lambda: 0, min_free_bytes=0, free_bytes=lambda: 1000000)
        self.assertEqual(result["status"], "timeout")
        self.assertIsNotNone(result["returncode"])


if __name__ == "__main__":
    unittest.main()
