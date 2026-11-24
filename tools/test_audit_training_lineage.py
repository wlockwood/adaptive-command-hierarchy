#!/usr/bin/env python3
from __future__ import annotations

import contextlib
import hashlib
import io
import json
from pathlib import Path
import shutil
import sys
import tempfile
import unittest

TOOLS_DIR = Path(__file__).resolve().parent
if str(TOOLS_DIR) not in sys.path:
    sys.path.insert(0, str(TOOLS_DIR))

import audit_training_lineage as auditor
from overnight_fixed_training import persist, sha


def _dense_policy(
    inputs: list[str] | None = None,
    actions: list[str] | None = None,
    hidden: int = 2,
    fill: float = 0.1,
) -> dict:
    ins = inputs or ["f0", "f1"]
    acts = actions or ["a0", "a1"]
    count = hidden * (len(ins) + 1) + len(acts) * ((hidden if hidden > 0 else len(ins)) + 1)
    return {
        "schema_version": 1,
        "feature_schema": "ach-platoon-features-v3",
        "input_names": ins,
        "action_names": acts,
        "hidden": hidden,
        "parameters": [fill] * count,
    }


def _adam(param_count: int, step: int = 0, moment: float = 0.0) -> dict:
    return {
        "step": step,
        "first_moment": [moment] * param_count,
        "second_moment": [moment] * param_count,
    }


def _build_fixed_package(root: Path, *, with_selection_receipt: bool = True) -> dict[str, Path]:
    pkg = root / "fixed_pkg"
    pkg.mkdir(parents=True, exist_ok=True)
    trainer = pkg / "trainer.fake"
    trainer.write_bytes(b"trainer-bin-v1")
    cfg = pkg / "config.json"
    persist(cfg, {"iterations": 2, "workers": 1})
    init_pol_path = pkg / "initial-actor.json"
    init_actor = _dense_policy(fill=0.05)
    persist(init_pol_path, init_actor)

    actor_n = len(init_actor["parameters"])
    critic0 = _dense_policy(actions=["value"], hidden=2, fill=0.0)
    critic_n = len(critic0["parameters"])

    fp_material = '{"build":"v1","seed":42}'
    input_fp = hashlib.sha256(fp_material.encode("utf-8")).hexdigest()
    build_identity = {"target": "x86_64-pc-windows-msvc", "git_sha": "abc123", "stage": "train"}

    learning = pkg / "learning"
    learning.mkdir()
    persist(
        learning / "initial-state.json",
        {
            "format": "ach-gradient-initial-state",
            "schema_version": 1,
            "executable_sha256": sha(trainer),
            "config_source_sha256": sha(cfg),
            "fingerprint_material_json": fp_material,
            "checkpoint": {
                "schema_version": 1,
                "build_identity": build_identity,
                "input_fingerprint": input_fp,
                "actor": init_actor,
                "critic": critic0,
                "actor_optimizer": _adam(actor_n, step=0, moment=0.0),
                "critic_optimizer": _adam(critic_n, step=0, moment=0.0),
                "rng": {"state": [1, 2, 3, 4]},
                "completed_iterations": 0,
                "completed_episodes": 2,
            },
        },
    )

    trained_actor = _dense_policy(fill=0.25)
    best_actor = _dense_policy(fill=0.35)
    trained_critic = _dense_policy(actions=["value"], hidden=2, fill=0.15)
    ckpt_path = learning / "checkpoint.json"
    persist(
        ckpt_path,
        {
            "schema_version": 1,
            "build_identity": build_identity,
            "input_fingerprint": input_fp,
            "actor": trained_actor,
            "best_actor": best_actor,
            "critic": trained_critic,
            "actor_optimizer": _adam(actor_n, step=2, moment=0.01),
            "critic_optimizer": _adam(critic_n, step=2, moment=0.02),
            "rng": {"state": [5, 6, 7, 8]},
            "completed_iterations": 2,
            "completed_episodes": 12,
            "native_ticks": 5000,
            "best_iteration": 1,
            "best_development_score": 4.2,
        },
    )

    (learning / "training.jsonl").write_text(
        json.dumps({"iteration": 1, "loss": 0.4}) + "\n" + json.dumps({"iteration": 2, "loss": 0.2}) + "\n",
        encoding="utf-8",
    )

    archive_dir = learning / "actor-archive"
    archive_dir.mkdir()
    arch_model = archive_dir / "iteration-000002.json"
    persist(arch_model, trained_actor)
    persist(
        archive_dir / "iteration-000002.metadata.json",
        {
            "schema_version": 1,
            "iteration": 2,
            "reason": "final",
            "policy_sha256": sha(arch_model),
            "input_fingerprint": input_fp,
            "bundle_inputs": [],
            "build_identity": build_identity,
        },
    )

    final_dir = pkg / "final"
    final_dir.mkdir()
    winner_path = final_dir / "winner.json"
    persist(winner_path, best_actor)
    if with_selection_receipt:
        persist(
            final_dir / "selection.json",
            {
                "checkpoint_sha256": sha(ckpt_path),
                "best_actor_sha256": auditor._actor_sha256(best_actor),
                "best_iteration": 1,
                "completed_iterations": 2,
            },
        )

    ledger_rows = [
        {"sequence": 1, "event": "charge", "charged_episodes": 6},
        {"sequence": 2, "event": "charge", "charged_episodes": 6},
    ]
    (pkg / "ledger.jsonl").write_text(
        "\n".join(json.dumps(r) for r in ledger_rows) + "\n",
        encoding="utf-8",
    )
    persist(pkg / "status.json", {"status": "stopped", "charged_attempts": 2, "charged_episodes": 12})

    pins = {
        str(trainer.resolve()): sha(trainer),
        str(cfg.resolve()): sha(cfg),
        str(init_pol_path.resolve()): sha(init_pol_path),
    }
    persist(
        pkg / "manifest.json",
        {
            "format": "ach-fixed-v1",
            "trainer": str(trainer.resolve()),
            "config": str(cfg.resolve()),
            "initial_policy": str(init_pol_path.resolve()),
            "build_identity": build_identity,
            "pins": pins,
        },
    )
    return {
        "pkg": pkg,
        "trainer": trainer,
        "cfg": cfg,
        "init_pol": init_pol_path,
        "learning": learning,
        "ckpt": ckpt_path,
        "winner": winner_path,
        "selection": final_dir / "selection.json",
    }


def _snapshot_tree(root: Path) -> dict[str, bytes]:
    return {
        str(p.relative_to(root)): p.read_bytes()
        for p in sorted(root.rglob("*"))
        if p.is_file()
    }


class TestAuditTrainingLineage(unittest.TestCase):
    def test_valid_fixed_package_audits_clean_without_claiming_learning_proven(self):
        with tempfile.TemporaryDirectory() as tmp:
            paths = _build_fixed_package(Path(tmp))
            before = _snapshot_tree(paths["pkg"])

            report = auditor.audit_package(paths["pkg"])

            after = _snapshot_tree(paths["pkg"])
            self.assertEqual(before, after, "auditor must remain strictly read-only")
            self.assertEqual(report["schema"], auditor.SCHEMA)
            self.assertEqual(report["package_type"], "fixed")
            self.assertTrue(report["audit_passed"])
            self.assertTrue(report["analyzable"])
            self.assertTrue(report["resumable"])
            self.assertEqual(report["failures"], [])
            self.assertFalse(report["learning_assessment"]["learning_proven"])
            self.assertIn("changed parameters", report["learning_assessment"]["note"].lower())
            self.assertIn("manifest.json", report["input_hashes"])

    def test_corrupt_dimensions_and_nonfinite_params_fail(self):
        with tempfile.TemporaryDirectory() as tmp:
            paths = _build_fixed_package(Path(tmp), with_selection_receipt=False)
            ckpt = json.loads(paths["ckpt"].read_text(encoding="utf-8"))
            ckpt["actor"]["parameters"].pop()  # wrong parameter length for DensePolicy
            ckpt["critic"]["parameters"][0] = float("nan")
            paths["ckpt"].write_text(json.dumps(ckpt, allow_nan=True), encoding="utf-8")

            report = auditor.audit_package(paths["pkg"])
            self.assertFalse(report["audit_passed"])
            self.assertFalse(report["resumable"])
            self.assertTrue(any("checkpoint_actor:dimension_mismatch" in f for f in report["failures"]))
            self.assertTrue(any("checkpoint_critic:nonfinite_parameter" in f for f in report["failures"]))

    def test_substituted_winner_actor_and_stale_selection_receipt_fail(self):
        with tempfile.TemporaryDirectory() as tmp:
            paths = _build_fixed_package(Path(tmp), with_selection_receipt=True)
            # Replace winner.json with a different actor and make selection receipt stale.
            persist(paths["winner"], _dense_policy(fill=0.99))
            persist(
                paths["selection"],
                {
                    "checkpoint_sha256": "0" * 64,
                    "best_actor_sha256": "1" * 64,
                    "best_iteration": 0,
                    "completed_iterations": 1,
                },
            )

            report = auditor.audit_package(paths["pkg"])
            self.assertFalse(report["audit_passed"])
            self.assertIn("winner_actor_differs_from_checkpoint_best_actor", report["failures"])
            self.assertTrue(any(f.startswith("stale_selection_receipt:") for f in report["failures"]))

    def test_missing_full_optimizer_state_fails_standard_package_but_allows_compact_analysis_not_resumable(self):
        with tempfile.TemporaryDirectory() as tmp:
            paths = _build_fixed_package(Path(tmp), with_selection_receipt=False)
            ckpt = json.loads(paths["ckpt"].read_text(encoding="utf-8"))
            ckpt.pop("critic_optimizer")
            ckpt.pop("rng")
            persist(paths["ckpt"], ckpt)

            standard_report = auditor.audit_package(paths["pkg"])
            self.assertFalse(standard_report["audit_passed"])
            self.assertFalse(standard_report["resumable"])
            self.assertIn("checkpoint_critic_optimizer:missing", standard_report["failures"])
            self.assertIn("checkpoint:missing_rng", standard_report["failures"])

            # Mark package explicitly compact: analyzable=True, resumable=False, audit_passed=True.
            persist(paths["learning"] / "compact-package.json", {"compact": True})
            compact_report = auditor.audit_package(paths["pkg"])
            self.assertTrue(compact_report["audit_passed"])
            self.assertTrue(compact_report["analyzable"])
            self.assertFalse(compact_report["resumable"])
            self.assertIn("compact_checkpoint_lacks_full_resume_state", compact_report["warnings"])

    def test_moved_canonical_paths_detected_when_package_relocates(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            paths = _build_fixed_package(root / "orig")
            moved_pkg = root / "relocated" / "fixed_pkg"
            shutil.move(str(paths["pkg"]), str(moved_pkg))

            report = auditor.audit_package(moved_pkg)
            self.assertFalse(report["audit_passed"])
            self.assertGreater(len(report["moved_canonical_paths"]), 0)
            self.assertTrue(any(f.startswith("missing_pinned_path:") for f in report["failures"]))

    def test_altered_continuation_ancestry_fails(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            src = _build_fixed_package(root / "source", with_selection_receipt=False)
            cont_pkg = root / "continuation"
            cont_pkg.mkdir()
            shutil.copytree(src["pkg"] / "learning", cont_pkg / "frozen" / "resume")
            fsource = cont_pkg / "frozen" / "source"
            fsource.mkdir(parents=True)
            shutil.copyfile(src["pkg"] / "manifest.json", fsource / "manifest.json")
            shutil.copyfile(src["pkg"] / "ledger.jsonl", fsource / "ledger.jsonl")

            # Tamper continuation lineage (wrong checkpoint hash and wrong charged episodes).
            persist(
                cont_pkg / "manifest.json",
                {
                    "format": "ach-fixed-continuation-v1",
                    "trainer": str(src["trainer"]),
                    "config": str(src["cfg"]),
                    "initial_policy": str(src["init_pol"]),
                    "build_identity": {"target": "x86_64-pc-windows-msvc", "git_sha": "abc123"},
                    "pins": {},
                    "continuation": {
                        "source_root": str(root / "missing_source_root"),
                        "source_manifest_sha256": sha(fsource / "manifest.json"),
                        "source_ledger_sha256": sha(fsource / "ledger.jsonl"),
                        "source_checkpoint_sha256": "deadbeef" * 8,
                        "source_charged_episodes": 999,
                        "source_charged_attempts": 2,
                        "completed_iterations": 2,
                        "additional_iterations": 3,
                    },
                },
            )

            report = auditor.audit_package(cont_pkg)
            self.assertEqual(report["package_type"], "fixed_continuation")
            self.assertFalse(report["audit_passed"])
            self.assertIn("continuation_resume_checkpoint_sha256_mismatch", report["failures"])
            self.assertIn("continuation_source_charged_episodes_mismatch", report["failures"])

    def test_cli_writes_json_and_markdown_and_returns_exit_codes(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            paths = _build_fixed_package(root)
            json_out = root / "out" / "audit.json"
            md_out = root / "out" / "audit.md"

            with contextlib.redirect_stdout(io.StringIO()):
                rc_ok = auditor.main(
                    [
                        str(paths["pkg"]),
                        "--format",
                        "both",
                        "--json-out",
                        str(json_out),
                        "--markdown-out",
                        str(md_out),
                    ]
                )
            self.assertEqual(rc_ok, 0)
            self.assertTrue(json_out.is_file())
            self.assertTrue(md_out.is_file())
            self.assertIn("Training Lineage Audit", md_out.read_text(encoding="utf-8"))

            # Corrupt ledger and verify exit 1.
            (paths["pkg"] / "ledger.jsonl").write_bytes(b'{"sequence": 1, "broken": true')
            with contextlib.redirect_stdout(io.StringIO()):
                rc_fail = auditor.main([str(paths["pkg"]), "--json-out", str(json_out), "--replace-existing"])
            self.assertEqual(rc_fail, 1)


if __name__ == "__main__":
    unittest.main()
