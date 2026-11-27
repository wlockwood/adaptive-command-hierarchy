"""ACH-1198: offline preparation of the Standardize-versus-RMS ablation. Pure: temp files and the real procedural
generator on the generator suite's own catalog fixture. No trainer, native process, preview or optimizer runs.

Revision 2 (root review): configs are checked against the trainer's own validation rules (mirrored and pinned to the
Rust source text), exposure ancestry is strict and pinned, the generator dependency closure is pinned, and the
initial-state verifier requires a complete, manifest-bound iteration-0 record in the trainer's real checkpoint shape."""
import copy
import json
import os
from pathlib import Path
import re
import tempfile
import unittest
from unittest.mock import patch

import prepare_credit_ablation as prep
import test_prepare_procedural_battles as generator_tests

OLD_TRAINER = "a" * 64
REPO = Path(__file__).resolve().parent.parent
BUILD_IDENTITY = {"ach": "0123456789abcdef", "minibar": "fedcba9876543210", "algorithm": "fnv1a64-path-and-content-v1",
                  "stage": "cargo-build"}
API_SOURCE_PATHS = ("crates/ach-train/src/main.rs", "crates/ach-train/src/gradient_training.rs",
                    "crates/ach-train/src/gradient_training/pipeline.rs", "crates/ach-train/src/lib.rs",
                    "crates/ach-core/src/platoon_policy.rs", "crates/ach-minibar/src/runner.rs")


def write(path, value):
    Path(path).write_text(json.dumps(value, indent=2), encoding="utf-8")


def digest(path):
    return prep.sha256_file(path)


def dense_policy():
    """A valid DensePolicy (2 inputs, 2 actions, hidden 2): 2*(2+1) + 2*(2+1) = 12 parameters."""
    return {"schema_version": 1, "feature_schema": "test-features-v1", "input_names": ["a", "b"],
            "action_names": ["x", "y"], "hidden": 2, "parameters": [0.25 * i for i in range(12)]}


class Base(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name)
        self.catalog, self.pools, _, _ = generator_tests.fixtures(self.root)
        self.trainer = self.root / "frozen" / "ach-train.exe"
        self.trainer.parent.mkdir()
        self.trainer.write_bytes(b"new frozen trainer with rms_scale")
        self.policy = self.root / "initial-policy.json"
        write(self.policy, dense_policy())
        self.template = self.root / "template.json"
        write(self.template, {
            "schema_version": 1, "algorithm": "ppo", "side": 0, "workers": 16, "seed": 19, "hidden": 2, "iterations": 1,
            "epochs": 4, "batch_size": 128, "learning_rate": 0.0003, "critic_learning_rate": 0.001, "clip": 0.2,
            "entropy": 0.01, "gamma": 1.0, "gae_lambda": 1.0, "reward_profile": "resource_value_v1",
            "sampling_temperature": 1.0, "scripted_baselines": False, "parallel_evaluation": True,
            "episode_schedule": "longest_estimated_work_first_v1", "initial_phase_fusion": "separate",
            "diagnostics": True, "train": ["x.json"], "development": ["y.json"], "seeds": [1], "development_seeds": [2]})
        # An earlier, already-read panel that the new ones must not touch.
        self.generator = prep._generator()
        self.exposed = self.root / "exposed"
        self.generator.build(self.exposed, self.catalog, self.pools, seed=5001, cases=8)
        self.spec = self.make_spec()
        self.spec_path = self.root / "spec.json"
        write(self.spec_path, self.spec)

    def pin(self, path):
        return {"path": str(path), "sha256": digest(path)}

    def generator_pins(self):
        live = prep.live_generator_hashes(self.generator)
        paths = {"script": prep.HERE / "prepare-procedural-battles.py", "movement_helper": Path(self.generator.movement.__file__),
                 "movement_profiles": Path(self.generator.MOVEMENT_PROFILE)}
        return {key: {"path": str(paths[key]), "sha256": live[key]} for key in prep.GENERATOR_PIN_KEYS}

    def make_spec(self):
        return {"format": prep.SPEC_FORMAT, "schema_version": prep.SPEC_VERSION, "label": "ach-1198-ablation-test",
                "trainer": self.pin(self.trainer), "forbidden_trainer_sha256": [OLD_TRAINER],
                "expected_build_identity": dict(BUILD_IDENTITY),
                "initial_policy": self.pin(self.policy), "template_config": self.pin(self.template),
                "generator": {"catalog": self.pin(self.catalog), "pools": self.pin(self.pools),
                              "sampling": {"min_units": 1, "max_units": 256}, "pins": self.generator_pins()},
                "panels": {"train": {"seed": 6001, "cases": 6}, "monitor": {"seed": 6002, "cases": 4},
                           "final": {"seed": 6003, "cases": 4}},
                "exposed": [dict(self.pin(self.exposed / "manifest.json"), ancestry="ach-1170")],
                "required_ancestry": ["ach-1170"],
                "training": {"iterations": 3, "epochs": 4, "batch_size": 16, "learning_rate": 0.0003,
                             "critic_learning_rate": 0.001, "clip": 0.2, "entropy": 0.0, "workers": 4, "seed": 19,
                             "hidden": 2, "side": 0}}

    def edit(self, change):
        spec = copy.deepcopy(self.spec)
        change(spec)
        write(self.spec_path, spec)
        return spec

    def prepared(self, name="out", **kwargs):
        return prep.prepare(self.spec_path, self.root / name, **kwargs)

    def refused(self, needle):
        with self.assertRaises(prep.AblationRefused) as caught:
            prep.prepare(self.spec_path, self.root / "refused")
        self.assertIn(needle, " ".join(caught.exception.problems))
        self.assertFalse((self.root / "refused").exists())
        self.assertFalse((self.root / "refused.partial").exists())

    def problems(self):
        return " ".join(prep.check(self.spec_path)["missing"])


class Arithmetic(unittest.TestCase):
    def test_the_recorded_batch_data_point_is_reproduced(self):
        # 96 train + 32 development pairs, one iteration, no reference: the campaign's recorded total_episodes was 256.
        self.assertEqual(prep.episodes_per_arm(96, 32, 1, reference=False), 256)

    def test_every_automatic_phase_is_counted_and_the_earlier_proposal_is_corrected(self):
        self.assertEqual(prep.episodes_per_arm(16, 16, 3), 16 + 16 + 16 + 3 * (16 + 16))  # 144
        b = prep.budget(16, 16, 16, 3)
        self.assertEqual((b["trainer_episodes_per_arm"], b["trainer_episodes_both_arms"]), (144, 288))
        self.assertEqual(b["final_panel_evaluations"], 48)
        self.assertEqual(b["total_physical_episodes"], 336)  # the earlier 288 omitted the final-panel evaluations

    def test_update_phases_are_not_reported_as_optimizer_steps(self):
        b = prep.budget(16, 16, 16, 3)
        self.assertEqual((b["ppo_update_phases_per_arm"], b["ppo_update_phases_both_arms"]), (3, 6))
        self.assertNotIn("optimizer_updates_per_arm", b)
        self.assertNotIn("optimizer_updates_both_arms", b)
        self.assertIn("never infer", b["ppo_update_phases_note"])

    def test_bad_counts_are_refused(self):
        for args in ((0, 4, 1), (4, 0, 1), (4, 4, 0), (4, 4.0, 1)):
            with self.assertRaises(prep.AblationRefused):
                prep.episodes_per_arm(*args)


class FreshOriginRefusals(Base):
    def test_schema3_requires_independent_actual_origin_chain_not_empty_assertions(self):
        self.edit(lambda s: s.update(schema_version=3, exposed=[], required_ancestry=[],
                                     lineage_origin={"kind": "fresh_rust_initialize_upgrade_v1",
                                                     "lineage_id": "new", "receipt": {}}))
        self.assertIn("fresh origin", self.problems())

    def test_schema2_must_not_accept_a_fresh_origin_escape_hatch(self):
        self.edit(lambda s: s.update(exposed=[], required_ancestry=[],
                                     lineage_origin={"kind": "fresh_rust_initialize_upgrade_v1"}))
        problems = self.problems()
        self.assertIn("unknown spec field lineage_origin", problems)
        self.assertIn("exposed must list", problems)


class FreshOrigin(Base):
    """SYNTHETIC root-owned file chain, not a real generated origin or process receipt."""
    def setUp(self):
        super().setUp()
        self.origin_dir = self.root / "synthetic-origin"; self.origin_dir.mkdir()
        self.origin_files = {}
        self.build_origin()

    def save(self, name, value):
        path = self.origin_dir / name; path.parent.mkdir(parents=True, exist_ok=True)
        write(path, value); self.origin_files[name] = path
        return self.pin(path)

    def build_origin(self):
        source = (REPO / "crates/ach-core/src/platoon_policy.rs").read_text()
        def names(key):
            return re.findall(r'"([^"\\]+)"', re.search(r"pub const " + key + r": \[&str; \d+\] = \[(.*?)\];", source, re.S)[1])
        legacy_names = names("INPUT_NAMES"); actions = names("ACTION_NAMES")
        v3_names = legacy_names + names("EXTRA_INPUT_NAMES_V2") + names("EXTRA_INPUT_NAMES_V3")
        legacy = {"schema_version": 1, "feature_schema": "ach-platoon-features-v1", "input_names": legacy_names,
                  "action_names": actions, "hidden": 2, "parameters": [0.0] * (2 * 44 + 4 * 3)}
        legacy["parameters"][1] = 0.25
        upgraded = dict(legacy, feature_schema="ach-platoon-features-v3", input_names=v3_names,
                        parameters=legacy["parameters"][:44] + [0.0] * 33 + legacy["parameters"][44:88] + [0.0] * 33 + legacy["parameters"][88:])
        critic = dict(legacy, action_names=["value"], parameters=[0.0] * (2 * 44 + 3))
        scenario_rows = json.loads((self.exposed / "manifest.json").read_text())["cases"]
        paths = [str(self.exposed / row["file"]) for row in scenario_rows[:2]]
        config = json.loads(self.template.read_text()); config.update(initial_policy=None, train=paths[:1], development=paths[1:],
            actor_advantage_baseline="gae", actor_advantage_normalization="standardize", iterations=1, epochs=1,
            scenario_seed_overrides={paths[0]: [1], paths[1]: [2]})
        config_pin = self.save("config.json", config)
        job_pin = self.save("job.json", {"schema_version": 1, "operation": "initialize", "config": config_pin["path"]})
        inputs = prep.expected_bundle_inputs(config, self.origin_dir)
        state = {"schema_version": 1, "build_identity": dict(BUILD_IDENTITY), "config": config,
                 "input_fingerprint": "e" * 64, "bundle_inputs": inputs, "actor": legacy, "best_actor": legacy, "critic": critic,
                 "actor_optimizer": {"first_moment": [0.0] * len(legacy["parameters"]), "second_moment": [0.0] * len(legacy["parameters"]), "step": 0},
                 "critic_optimizer": {"first_moment": [0.0] * len(critic["parameters"]), "second_moment": [0.0] * len(critic["parameters"]), "step": 0},
                 "completed_iterations": 0, "completed_episodes": 0, "native_ticks": 0, "best_iteration": 0,
                 "best_development_score": 0.0, "best_train_rollout_score_before_update": 0.0, "best_train_rollout_behavior": "greedy",
                 "baselines": [], "imitation_examples": [], "initial_reference": None, "rng": {"state": 123}}
        checkpoint = {"schema_version": 1, "model_version": 0, "parent_snapshot_sha256": None, "used_job_ids": [], "state": state}
        cp_pin = self.save("initialize-output/checkpoint.json", checkpoint)
        actor_pin = self.save("initialize-output/actor.json", legacy)
        result_pin = self.save("initialize-output/result.json", {"schema_version": 1, "operation": "initialize", "model_version": 0,
            "build_identity": dict(BUILD_IDENTITY), "checkpoint_sha256": cp_pin["sha256"], "actor_sha256": actor_pin["sha256"], "input_fingerprint": state["input_fingerprint"]})
        up_pin = self.save("v3.json", upgraded)
        frozen_policy = self.origin_dir / "frozen-policy.rs"; frozen_policy.write_text(source)
        sources = [{"original_path": str(REPO / "crates/ach-core/src/platoon_policy.rs"), **self.pin(frozen_policy)}]
        build_pin = self.save("build.json", {"build_identity": dict(BUILD_IDENTITY), "sources": sources,
                                           "artifacts": {"ach-train.exe": self.pin(self.trainer)}})
        input_pins = {"config": config_pin, "job": job_pin, "executable": self.pin(self.trainer), "build_receipt": build_pin}
        proposal_pin = self.save("proposal.json", {"inputs": input_pins, "metadata_inputs_NOT_LEARNING_EXPOSURE": inputs,
                                                  "source_api_pins": [self.pin(REPO / name) for name in API_SOURCE_PATHS]})
        index_pin = self.save("index.json", {"config.json": config_pin["sha256"], "job.json": job_pin["sha256"], "proposal.json": proposal_pin["sha256"]})
        commands = [{"operation": "initialize", "argv": [str(self.trainer), "--pipeline-job", job_pin["path"], "--out", str(self.origin_dir / "initialize-output")]},
                    {"operation": "upgrade_v3", "argv": [str(self.trainer), "--upgrade-platoon-policy", actor_pin["path"], "--out", up_pin["path"], "--feature-schema", "v3"]}]
        contract_pin = self.save("contract.json", {"schema_version": 1, "format": "ach-fresh-lineage-origin-contract",
            "lineage_id": "synthetic-new-lineage", "mode": prep.FRESH_ORIGIN_KIND, "pins": list(input_pins.values()),
            "attempts_path": str(self.origin_dir / "attempts.jsonl"), "operations": commands, "max_processes": 2, "max_parallel": 1,
            "max_world_calls": 0, "max_optimizer_updates": 0, "retries": 0, "per_process_seconds": 60,
            "total_wall_seconds": 150, "max_output_bytes": 16 << 20, "min_free_bytes": 20 << 30})
        records, charges = [], []
        for index, command in enumerate(commands):
            op = command["operation"]
            charge = {**command, "contract_sha256": contract_pin["sha256"], "owner_pid": 41, "before_launch": True,
                      "charged_processes": 1, "charged_world_calls": 0, "charged_optimizer_updates": 0, "failure_does_not_refund": True}
            pre = self.save(op + "-prelaunch.json", charge); charges.append(charge)
            owned = self.save(op + "-owned.json", {"pid": 51 + index, "owner_pid": 41, "launched_epoch": 100 + index,
                                                   **command, "contract_sha256": contract_pin["sha256"]})
            process = self.save(op + "-process.json", {"status": "exited", "returncode": 0, "elapsed": 0.01, "bytes_written": 1000})
            stdout = self.save(op + "-stdout.json", {})
            stderr = self.save(op + "-stderr.json", {})
            records.append({**command, "prelaunch": pre, "owned": owned, "process": process, "stdout": stdout, "stderr": stderr})
        ledger = self.origin_dir / "attempts.jsonl"; ledger.write_text("".join(json.dumps(r) + "\n" for r in charges))
        self.origin_files["attempts.jsonl"] = ledger
        self.receipt = {"format": "ach-fresh-lineage-origin-receipt", "schema_version": 1,
                        "lineage_id": "synthetic-new-lineage", "mode": prep.FRESH_ORIGIN_KIND,
                        "contract": contract_pin, "input_proposal": proposal_pin, "input_index": index_pin,
                        "build_receipt": build_pin, "executable": self.pin(self.trainer), "config": config_pin, "job": job_pin,
                        "process_records": records, "attempts": self.pin(ledger),
                        "init_outputs": {"checkpoint": cp_pin, "actor": actor_pin, "result": result_pin},
                        "upgraded_actor": up_pin, "source_closure": sources}
        self.spec.update(schema_version=3, initial_policy=up_pin, consumer_build_receipt=build_pin, exposed=[], required_ancestry=[],
                         lineage_origin={"kind": prep.FRESH_ORIGIN_KIND, "lineage_id": "synthetic-new-lineage",
                                         "receipt": self.save("receipt.json", self.receipt)})
        write(self.spec_path, self.spec)

    def repin(self):
        # Only test fixture maintenance; actual origin files are never rewritten.
        for record in self.receipt["process_records"]:
            for key in ("prelaunch", "owned", "process", "stdout", "stderr"):
                record[key] = self.pin(record[key]["path"])
        self.receipt["attempts"] = self.pin(self.receipt["attempts"]["path"])
        for key in self.receipt["init_outputs"]:
            self.receipt["init_outputs"][key] = self.pin(self.receipt["init_outputs"][key]["path"])
        result_path = self.origin_files["initialize-output/result.json"]
        result = json.loads(result_path.read_text()); result.update(checkpoint_sha256=self.receipt["init_outputs"]["checkpoint"]["sha256"], actor_sha256=self.receipt["init_outputs"]["actor"]["sha256"])
        write(result_path, result); self.receipt["init_outputs"]["result"] = self.pin(result_path)
        self.receipt["upgraded_actor"] = self.pin(self.receipt["upgraded_actor"]["path"])
        self.spec["initial_policy"] = self.receipt["upgraded_actor"]
        self.spec["lineage_origin"]["receipt"] = self.save("receipt.json", self.receipt)
        write(self.spec_path, self.spec)

    def test_complete_origin_chain_can_prepare_only_a_new_lineage(self):
        report = prep.check(self.spec_path)
        self.assertTrue(report["preparation_ready"], report)
        manifest = self.prepared()
        self.assertEqual(manifest["schema_version"], 3)
        self.assertEqual(manifest["lineage_origin"]["global_historical_exposure_completeness"], "UNKNOWN")
        self.assertFalse(manifest["launch_ready"])

    def test_zero_assertions_cannot_hide_actual_work_parent_or_used_jobs(self):
        original = json.loads(self.origin_files["initialize-output/checkpoint.json"].read_text())
        for mutate in (lambda c: c.update(parent_snapshot_sha256="a" * 64), lambda c: c.update(used_job_ids=["old"]),
                       lambda c: c["state"].update(completed_episodes=1), lambda c: c["state"].update(native_ticks=1),
                       lambda c: c["state"]["actor_optimizer"].update(step=1),
                       lambda c: c["state"]["critic_optimizer"]["first_moment"].__setitem__(0, 0.1)):
            bad = copy.deepcopy(original); mutate(bad); write(self.origin_files["initialize-output/checkpoint.json"], bad); self.repin()
            self.assertIn("fresh origin", self.problems())

    def test_shape_compatible_actor_substitution_or_nonzero_padding_is_refused(self):
        path = self.origin_files["v3.json"]; original = json.loads(path.read_text())
        for index in (1, 44, len(original["parameters"]) - 1):
            model = copy.deepcopy(original); model["parameters"][index] += 0.01; write(path, model); self.repin()
            self.assertIn("upgraded", self.problems())

    def test_missing_process_provenance_and_failed_exit_are_refused(self):
        path = self.origin_files["initialize-process.json"]
        write(path, {"status": "exited", "returncode": 1, "elapsed": 0.01, "bytes_written": 1000}); self.repin()
        self.assertIn("exit successfully", self.problems())
        self.receipt["process_records"] = []; self.repin()
        self.assertIn("two ordered", self.problems())

    def test_actual_serde_omits_none_reference_without_inventing_a_field(self):
        path = self.origin_files["initialize-output/checkpoint.json"]
        checkpoint = json.loads(path.read_text()); del checkpoint["state"]["initial_reference"]
        write(path, checkpoint); self.repin()
        self.assertTrue(prep.check(self.spec_path)["preparation_ready"], self.problems())

    def test_distinct_producer_and_consumer_builds_are_explicitly_bound(self):
        consumer_exe = self.root / "frozen/consumer.exe"; consumer_exe.write_bytes(b"different explicit consumer build")
        identity = dict(BUILD_IDENTITY, ach="1111111111111111")
        consumer = json.loads(self.origin_files["build.json"].read_text())
        consumer.update(build_identity=identity, artifacts={"ach-train.exe": self.pin(consumer_exe)})
        self.spec.update(trainer=self.pin(consumer_exe), expected_build_identity=identity,
                         consumer_build_receipt=self.save("consumer-build.json", consumer))
        write(self.spec_path, self.spec)
        report = prep.check(self.spec_path)
        self.assertTrue(report["preparation_ready"], report)
        self.spec["expected_build_identity"] = dict(identity, ach="2222222222222222")
        write(self.spec_path, self.spec)
        self.assertIn("consumer trainer/build identity", self.problems())

    def test_changed_producer_source_or_consumer_ordered_schema_is_refused(self):
        self.receipt["source_closure"] = copy.deepcopy(self.receipt["source_closure"])
        self.receipt["source_closure"][0]["sha256"] = "0" * 64; self.repin()
        self.assertIn("source closure differs", self.problems())
        self.receipt["source_closure"] = json.loads(self.origin_files["build.json"].read_text())["sources"]; self.repin()
        source_path = self.origin_dir / "consumer-policy.rs"
        source_path.write_text((REPO / "crates/ach-core/src/platoon_policy.rs").read_text().replace('"own_combat_count_scale"', '"different_ordered_feature"'))
        consumer = json.loads(self.origin_files["build.json"].read_text())
        consumer["sources"] = [{"original_path": str(REPO / "crates/ach-core/src/platoon_policy.rs"), **self.pin(source_path)}]
        self.spec["consumer_build_receipt"] = self.save("consumer-build.json", consumer)
        write(self.spec_path, self.spec)
        self.assertIn("consumer ordered feature/action", self.problems())

    def continuation(self):
        # Synthetic representation of an explicit upgrade-only continuation;
        # old ledger retains its one Initialize charge, not an edited success.
        old_rows = [json.loads(line) for line in self.origin_files["attempts.jsonl"].read_text().splitlines()]
        self.origin_files["attempts.jsonl"].write_text(json.dumps(old_rows[0]) + "\n")
        self.receipt["attempts"] = self.pin(self.origin_files["attempts.jsonl"])
        old_code = self.save("old-controller.json", {"synthetic": True})
        new_code = self.save("continuation-controller.json", {"synthetic": True})
        failure = self.save("retained-failure.json", {"status": "observer failure", "error": "optional reference absent"})
        operation = {key: self.receipt["process_records"][1][key] for key in ("operation", "argv")}
        contract = {"schema_version": 1, "format": "ach-fresh-lineage-origin-upgrade-contract",
            "lineage_id": "synthetic-new-lineage", "mode": prep.FRESH_ORIGIN_KIND,
            "parent_contract": self.receipt["contract"], "parent_attempts": self.receipt["attempts"],
            "committed_actor": self.receipt["init_outputs"]["actor"], "retained_failure": failure,
            "old_controller": old_code, "parent_retired_no_retry": True, "combined_actual_process_limit": 2,
            "operations": [operation], "max_processes": 1, "max_parallel": 1, "max_world_calls": 0,
            "max_optimizer_updates": 0, "retries": 0, "per_process_seconds": 60, "total_wall_seconds": 90,
            "max_output_bytes": 16 << 20, "min_free_bytes": 20 << 30,
            "pins": [old_code, new_code, failure], "attempts_path": str(self.origin_dir / "remaining.jsonl")}
        contract_pin = self.save("continuation.json", contract)
        charge = dict(old_rows[1], contract_sha256=contract_pin["sha256"])
        record = self.receipt["process_records"][1]
        write(record["prelaunch"]["path"], charge)
        owned = json.loads(Path(record["owned"]["path"]).read_text()); owned["contract_sha256"] = contract_pin["sha256"]
        write(record["owned"]["path"], owned); record["contract"] = contract_pin
        ledger = self.origin_dir / "remaining.jsonl"; ledger.write_text(json.dumps(charge) + "\n")
        self.receipt.update(continuation_contract=contract_pin, continuation_attempts=self.pin(ledger),
                            retained_failure=failure, old_controller=old_code, continuation_controller=new_code)
        self.repin()

    def test_explicit_upgrade_only_continuation_preserves_both_permanent_ledgers(self):
        self.continuation()
        report = prep.check(self.spec_path)
        self.assertTrue(report["preparation_ready"], report)
        contract = json.loads(self.origin_files["continuation.json"].read_text())
        contract["parent_retired_no_retry"] = False
        self.receipt["continuation_contract"] = self.save("continuation.json", contract); self.repin()
        self.assertIn("parent not retired", self.problems())

    def test_continuation_cannot_refund_or_hide_an_extra_original_attempt(self):
        self.continuation()
        path = self.origin_files["attempts.jsonl"]
        path.write_text(path.read_text() * 2); self.repin()
        # The registered continuation parent-ledger hash still detects change,
        # before any purported zero-world/exposure description is considered.
        self.assertIn("fresh origin", self.problems())

    def test_false_zero_work_description_cannot_replace_ledgers_or_owned_identity(self):
        self.receipt["observed"] = {"world_calls": 0, "optimizer_updates": 0}
        path = self.origin_files["initialize-owned.json"]
        owned = json.loads(path.read_text()); owned["owner_pid"] = 999
        write(path, owned); self.repin()
        self.assertIn("root-owned process identity", self.problems())

    def test_origin_config_seed_or_input_hash_is_not_just_a_zero_counter(self):
        path = self.origin_files["initialize-output/checkpoint.json"]
        original = json.loads(path.read_text())
        for mutate, needle in ((lambda c: c["state"]["config"].update(seed=999), "configuration differs"),
                               (lambda c: c["state"]["bundle_inputs"][0].update(sha256="0" * 64), "input closure differs"),
                               (lambda c: c["state"].update(input_fingerprint="0" * 64), "fingerprint commit mismatch")):
            cp = copy.deepcopy(original); mutate(cp); write(path, cp); self.repin()
            self.assertIn(needle, self.problems())

    def test_live_api_context_can_change_but_consumed_or_frozen_bytes_cannot(self):
        project = self.origin_dir / "live-project"
        metadata = []
        for name in API_SOURCE_PATHS:
            path = project / name; path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text("synthetic live API context, never compiled input")
            metadata.append(self.pin(path))
        live = project / API_SOURCE_PATHS[0]
        proposal = json.loads(self.origin_files["proposal.json"].read_text()); proposal["source_api_pins"] = metadata
        self.receipt["input_proposal"] = self.save("proposal.json", proposal)
        index = json.loads(self.origin_files["index.json"].read_text()); index["proposal.json"] = self.receipt["input_proposal"]["sha256"]
        self.receipt["input_index"] = self.save("index.json", index)
        contract = json.loads(self.origin_files["contract.json"].read_text()); contract["pins"].extend(metadata)
        self.receipt["contract"] = self.save("contract.json", contract)
        charges = []
        for record in self.receipt["process_records"]:
            for key in ("prelaunch", "owned"):
                path = Path(record[key]["path"]); value = json.loads(path.read_text())
                value["contract_sha256"] = self.receipt["contract"]["sha256"]; write(path, value)
                if key == "prelaunch": charges.append(value)
        self.origin_files["attempts.jsonl"].write_text("".join(json.dumps(c) + "\n" for c in charges))
        self.repin()
        with patch.object(prep, "HERE", project / "tools"):
            self.assertTrue(prep.check(self.spec_path)["preparation_ready"], self.problems())
            live.write_text("legitimate later workspace edit")
            self.assertTrue(prep.check(self.spec_path)["preparation_ready"], self.problems())
            frozen = Path(self.receipt["source_closure"][0]["path"])
            original = frozen.read_bytes(); frozen.write_bytes(original + b" changed")
            self.assertIn("bytes differ", self.problems())
            frozen.write_bytes(original)
            consumed = self.origin_files["config.json"]
            consumed.write_bytes(consumed.read_bytes() + b" ")
            self.assertIn("bytes differ", self.problems())

    def test_context_label_cannot_exempt_an_executable_or_input(self):
        proposal = json.loads(self.origin_files["proposal.json"].read_text())
        proposal["source_api_pins"] = [self.pin(self.trainer)]
        self.receipt["input_proposal"] = self.save("proposal.json", proposal)
        self.repin()
        self.assertIn("cannot exempt executable or consumed", self.problems())

    def test_api_context_requires_all_six_paths(self):
        proposal = json.loads(self.origin_files["proposal.json"].read_text())
        proposal["source_api_pins"].pop()
        self.receipt["input_proposal"] = self.save("proposal.json", proposal); self.repin()
        self.assertIn("exactly six distinct", self.problems())

    def test_api_context_rejects_duplicate_paths_even_with_six_entries(self):
        proposal = json.loads(self.origin_files["proposal.json"].read_text())
        proposal["source_api_pins"][-1] = proposal["source_api_pins"][0]
        self.receipt["input_proposal"] = self.save("proposal.json", proposal); self.repin()
        self.assertIn("exactly six distinct", self.problems())


class TrainerShape(unittest.TestCase):
    """The mirrored trainer rules are pinned to the Rust source text so they cannot silently drift."""

    @classmethod
    def setUpClass(cls):
        cls.rust = (REPO / "crates" / "ach-train" / "src" / "gradient_training.rs").read_text(encoding="utf-8")
        cls.lib = (REPO / "crates" / "ach-train" / "src" / "lib.rs").read_text(encoding="utf-8")
        cls.policy = (REPO / "crates" / "ach-core" / "src" / "policy.rs").read_text(encoding="utf-8")

    def test_the_config_key_list_is_exactly_the_rust_struct_fields(self):
        body = self.rust.split("pub struct GradientTrainingConfig {", 1)[1].split("\n}\n", 1)[0]
        fields = tuple(re.findall(r"^\s+pub (\w+):", body, flags=re.MULTILINE))
        self.assertEqual(fields, prep.RUST_TRAINER_CONFIG_KEYS)
        for key in prep.OUTSIDE_ABLATION_KEYS:
            self.assertNotIn(key, prep.TRAINER_CONFIG_KEYS)
            self.assertIn(f"template_config.{key} is outside the matched ablation contract",
                          prep.template_problems({key: True}))

    def test_the_mirrored_numeric_bounds_match_the_rust_constants(self):
        self.assertIn(f"const MAX_WORKERS: usize = {prep.MAX_WORKERS};", self.lib)
        self.assertIn(f"const MAX_GRADIENT_BATCH: usize = {prep.MAX_BATCH};", self.rust)
        self.assertIn(f"const GRADIENT_CHECKPOINT_VERSION: u32 = {prep.CHECKPOINT_VERSION};", self.rust)
        self.assertIn(f"const MAX_INPUTS: usize = {prep.MAX_INPUTS};", self.policy)
        self.assertIn(f"const MAX_ACTIONS: usize = {prep.MAX_ACTIONS};", self.policy)
        self.assertIn(f"const MAX_HIDDEN: usize = {prep.MAX_HIDDEN};", self.policy)
        self.assertIn(f"const MAX_PARAMETERS: usize = {prep.MAX_PARAMETERS:_};", self.policy)
        self.assertIn(f"const POLICY_SCHEMA_VERSION: u32 = {prep.POLICY_VERSION};", self.policy)
        self.assertIn(f"self.hidden > {prep.MAX_HIDDEN} || self.epochs == 0 || self.epochs > {prep.MAX_EPOCHS}", self.rust)
        self.assertIn("if self.seeds.is_empty() || self.development_seeds.is_empty()", self.rust)

    def test_the_checkpoint_fields_the_verifier_requires_exist_in_the_rust_struct(self):
        body = self.rust.split("struct GradientCheckpoint {", 1)[1].split("\n}\n", 1)[0]
        fields = set(re.findall(r"^\s+(\w+):", body, flags=re.MULTILINE))
        self.assertTrue(set(prep.INITIAL_KEYS) <= fields, set(prep.INITIAL_KEYS) - fields)
        self.assertIn("struct DeterministicRng {\n    state: u64,\n}", self.rust)
        adam = (REPO / "crates" / "ach-train" / "src" / "gradient.rs").read_text(encoding="utf-8")
        self.assertIn("first_moment: Vec<f32>,\n    second_moment: Vec<f32>,\n    step: u64,", adam)


class Prepare(Base):
    def test_outputs_configs_manifest_and_budget_are_exact(self):
        manifest = self.prepared()
        out = self.root / "out"
        a = json.loads((out / "configs/standardize.json").read_text())
        b = json.loads((out / "configs/rms_scale.json").read_text())
        self.assertEqual(prep.differing_keys(a, b), ["actor_advantage_normalization"])
        self.assertEqual((a["actor_advantage_normalization"], b["actor_advantage_normalization"]), ("standardize", "rms_scale"))
        for config in (a, b):
            self.assertEqual((config["algorithm"], config["gamma"], config["gae_lambda"], config["sampling_temperature"]),
                             ("ppo", 1.0, 1.0, 1.0))
            self.assertEqual(config["actor_advantage_baseline"], "initial_reference")
            self.assertFalse(config["scripted_baselines"])
            self.assertEqual(config["initial_phase_fusion"], "separate")
            self.assertEqual(len(config["train"]), 6)
            self.assertEqual(len(config["development"]), 4)
            self.assertEqual(config["initial_policy"], self.spec["initial_policy"]["path"])
            self.assertTrue(all(len(v) == 1 for v in config["scenario_seed_overrides"].values()))
            self.assertEqual(prep.validate_trainer_config(config), [])
        pairs = sum(len(v) for k, v in a["scenario_seed_overrides"].items() if k.startswith("../panels/train/"))
        self.assertEqual(pairs, 6)
        expected = prep.budget(6, 4, 4, 3)
        self.assertEqual(manifest["budget"], expected)
        self.assertEqual(expected["trainer_episodes_per_arm"], 4 + 6 + 6 + 3 * 10)
        self.assertEqual(manifest["expected_report_fields"]["initial_reference_episodes"], 6)
        for relative, sha in manifest["configs"].items():
            self.assertEqual(digest(out / relative), sha)
        for name, panel in manifest["panels"].items():
            for row in panel["cases_used"]:
                self.assertEqual(digest(out / "panels" / name / row["file"]), row["sha256"])
            self.assertEqual(digest(out / "panels" / name / "manifest.json"), panel["bundle_manifest_sha256"])

    def test_both_arms_get_the_same_nonempty_fallback_seed_lists_that_add_no_episodes(self):
        """Review F1: the trainer rejects empty `seeds`/`development_seeds` before looking at overrides."""
        manifest = self.prepared()
        a = json.loads((self.root / "out/configs/standardize.json").read_text())
        b = json.loads((self.root / "out/configs/rms_scale.json").read_text())
        for key in ("seeds", "development_seeds"):
            self.assertTrue(a[key], f"{key} must be nonempty")
            self.assertEqual(a[key], b[key])
            self.assertEqual(len(a[key]), len(set(a[key])))
        train_seed = manifest["panels"]["train"]["cases_used"][0]["seed"]
        monitor_seed = manifest["panels"]["monitor"]["cases_used"][0]["seed"]
        self.assertEqual((a["seeds"], a["development_seeds"]), ([train_seed], [monitor_seed]))  # already-vetted seeds
        # Every scenario has an exact override, so the fallback is never consumed and the episode count is unchanged.
        covered = {prep.normalize_lexical(k) for k in a["scenario_seed_overrides"]}
        self.assertEqual(covered, {prep.normalize_lexical(p) for p in a["train"] + a["development"]})
        self.assertTrue(manifest["config_checks"]["seed_overrides_cover_every_scenario"])
        self.assertEqual(manifest["budget"]["trainer_episodes_per_arm"], 4 + 6 + 6 + 3 * 10)

    def test_the_three_panels_are_disjoint_by_content_and_seed_and_from_the_exposed_panel(self):
        manifest = self.prepared()
        hashes, seeds = [], []
        for panel in manifest["panels"].values():
            for row in panel["cases_used"]:
                hashes.append(row["sha256"])
                seeds.append(row["seed"])
        self.assertEqual(len(hashes), len(set(hashes)))
        self.assertEqual(len(seeds), len(set(seeds)))
        inventory = json.loads((self.root / "out" / "exposed-inventory.json").read_text())
        self.assertEqual(digest(self.root / "out" / "exposed-inventory.json"), manifest["exposure"]["inventory_sha256"])
        self.assertTrue(inventory["output_sha256"] and inventory["seeds"])
        self.assertFalse(set(inventory["output_sha256"]) & set(hashes))
        self.assertFalse(set(inventory["seeds"]) & set(seeds))
        self.assertEqual(inventory["manifests"][0]["ancestry"], "ach-1170")
        self.assertEqual(inventory["manifests"][0]["sha256"], digest(self.exposed / "manifest.json"))

    def test_the_manifest_is_preparation_ready_only_and_says_why_it_is_not_launchable(self):
        manifest = self.prepared()
        self.assertTrue(manifest["preparation_ready"])
        self.assertFalse(manifest["launch_ready"])
        text = " ".join(manifest["launch_blockers"])
        for needle in ("initialization proof is pending", "Standardize/RMS", "NEW trainer", "budget"):
            self.assertIn(needle, text)
        self.assertEqual(manifest["matched_initialization"]["proof"], "PENDING COUNTED STARTUP")
        for arm in prep.ARMS:
            self.assertTrue(json.loads((self.root / "out" / f"configs/{arm}.json").read_text())["record_initial_state"])
        self.assertFalse(any("verify-initial" in command for command in manifest["commands_for_root"]))

    def test_the_commands_name_the_pinned_resolved_trainer_not_a_generic_binary(self):
        manifest = self.prepared()
        resolved = str(self.trainer.resolve())
        self.assertEqual(manifest["trainer"]["resolved"], resolved)
        self.assertTrue(all(command.startswith(resolved) for command in manifest["commands_for_root"]))

    def test_the_exact_consumed_spec_bytes_are_preserved_and_hashed(self):
        manifest = self.prepared()
        self.assertEqual((self.root / "out" / "spec.json").read_bytes(), self.spec_path.read_bytes())
        self.assertEqual(manifest["spec_sha256"], digest(self.spec_path))

    def test_preparation_is_reproducible_byte_for_byte(self):
        first = self.prepared("a")
        second = self.prepared("b")
        self.assertEqual(first, second)
        for relative in ("ablation-manifest.json", "configs/standardize.json", "configs/rms_scale.json", "exposed-inventory.json"):
            self.assertEqual((self.root / "a" / relative).read_bytes(), (self.root / "b" / relative).read_bytes())

    def test_refuses_to_overwrite_and_leaves_no_partial_output_on_refusal(self):
        self.prepared()
        with self.assertRaises(FileExistsError):
            prep.prepare(self.spec_path, self.root / "out")
        self.edit(lambda s: s["panels"]["monitor"].update(seed=6001))  # same seed as train: identical cases
        self.refused("seeds must be distinct")

    def test_an_exposed_seed_or_case_is_refused_after_generation_with_nothing_left_behind(self):
        self.edit(lambda s: s["panels"]["final"].update(seed=5001))
        self.refused("already-exposed")

    def test_a_pinned_input_changing_while_the_panels_are_generated_is_refused(self):
        real = self.generator.build

        def build(*args, **kwargs):
            self.policy.write_bytes(self.policy.read_bytes() + b" ")
            return real(*args, **kwargs)
        with self.assertRaises(prep.AblationRefused) as caught:
            prep.prepare(self.spec_path, self.root / "refused", generator=build)
        self.assertIn("changed during preparation", " ".join(caught.exception.problems))
        self.assertFalse((self.root / "refused").exists())

    def test_the_spec_changing_during_generation_is_refused(self):
        real = self.generator.build

        def build(*args, **kwargs):
            write(self.spec_path, dict(self.spec, label="another"))
            return real(*args, **kwargs)
        with self.assertRaises(prep.AblationRefused):
            prep.prepare(self.spec_path, self.root / "refused", generator=build)
        self.assertFalse((self.root / "refused").exists())


class ConfigConstruction(Base):
    def config(self):
        self.prepared()
        return json.loads((self.root / "out/configs/standardize.json").read_text())

    def test_empty_fallback_seed_lists_reproduce_the_trainer_refusal(self):
        config = self.config()
        for key in ("seeds", "development_seeds"):
            broken = dict(config, **{key: []})
            self.assertIn("nonempty list of unique integer seeds", " ".join(prep.validate_trainer_config(broken)))

    def test_a_scenario_without_an_exact_override_is_reported_because_the_fallback_would_add_episodes(self):
        config = self.config()
        overrides = dict(config["scenario_seed_overrides"])
        overrides.pop(next(iter(overrides)))
        self.assertIn("no seed override", " ".join(prep.validate_trainer_config(dict(config, scenario_seed_overrides=overrides))))

    def test_overrides_outside_the_partitions_duplicates_and_multi_seed_lists_are_reported(self):
        config = self.config()
        overrides = dict(config["scenario_seed_overrides"])
        overrides["../panels/final/0000.json"] = [1]
        self.assertIn("outside the configured partitions", " ".join(prep.validate_trainer_config(dict(config, scenario_seed_overrides=overrides))))
        first = next(iter(config["scenario_seed_overrides"]))
        alias = dict(config["scenario_seed_overrides"])
        alias["./" + first] = alias[first]  # the same path after the trainer's lexical normalization
        self.assertIn("duplicate normalized", " ".join(prep.validate_trainer_config(dict(config, scenario_seed_overrides=alias))))
        many = dict(config["scenario_seed_overrides"], **{first: [1, 2]})
        self.assertIn("exactly one integer seed", " ".join(prep.validate_trainer_config(dict(config, scenario_seed_overrides=many))))

    def test_the_trainers_numeric_and_structural_bounds_are_enforced(self):
        config = self.config()
        for change, needle in (({"workers": 0}, "workers"), ({"workers": 65}, "workers"), ({"hidden": 33}, "hidden"),
                               ({"epochs": 0}, "epochs"), ({"batch_size": 4097}, "batch_size"),
                               ({"learning_rate": 0.0}, "learning_rate"), ({"clip": 1.5}, "clip"), ({"entropy": -0.1}, "entropy"),
                               ({"gamma": 0.9}, "initial_reference"), ({"initial_policy": None}, "initial_reference"),
                               ({"sampling_temperature": 0.0}, "sampling_temperature"), ({"schema_version": 2}, "schema"),
                               ({"surprise": 1}, "keys the trainer rejects")):
            self.assertIn(needle, " ".join(prep.validate_trainer_config(dict(config, **change))), change)
        self.assertEqual(prep.normalize_lexical("../panels/./train/../train/a.json"), "panels/train/a.json")


class Refusals(Base):
    def test_an_old_trainer_a_mutable_target_executable_and_drift_are_refused(self):
        self.edit(lambda s: s.update(forbidden_trainer_sha256=[digest(self.trainer)]))
        self.refused("old frozen build")
        target = self.root / "target" / "debug" / "ach-train.exe"
        target.parent.mkdir(parents=True)
        target.write_bytes(b"mutable")
        self.edit(lambda s: s.update(trainer=self.pin(target)))
        self.refused("Cargo target")
        self.edit(lambda s: s["trainer"].update(sha256="0" * 64))
        self.refused("differ from the pinned sha256")

    def test_an_alias_that_resolves_into_a_cargo_target_is_refused(self):
        target = self.root / "target" / "release" / "ach-train.exe"
        target.parent.mkdir(parents=True)
        target.write_bytes(b"mutable cache")
        alias = self.root / "frozen" / "innocent.exe"
        try:
            os.symlink(target, alias)
        except (OSError, NotImplementedError):
            self.skipTest("symlinks are not permitted in this environment")
        self.edit(lambda s: s.update(trainer=self.pin(alias)))
        self.refused("Cargo target")

    def test_missing_inputs_and_resume_keys_are_refused(self):
        self.edit(lambda s: s.pop("initial_policy"))
        self.refused("initial_policy")
        self.edit(lambda s: s.update(resume_from_checkpoint="x"))
        self.refused("resuming or forking")

    def test_template_values_that_contradict_the_ablation_are_refused(self):
        template = json.loads(self.template.read_text())
        template["gamma"] = 0.99
        write(self.template, template)
        self.edit(lambda s: s.update(template_config=self.pin(self.template)))
        self.refused("template_config.gamma")
        template["gamma"] = 1.0
        template["initial_phase_fusion"] = "dev_train_first_rollout_v1"
        write(self.template, template)
        self.edit(lambda s: s.update(template_config=self.pin(self.template)))
        self.refused("initial_phase_fusion")

    def test_bad_training_and_panel_values_are_refused(self):
        self.edit(lambda s: s["training"].update(iterations=0))
        self.refused("iterations")
        self.edit(lambda s: s["training"].update(side=2))
        self.refused("side")
        self.edit(lambda s: s["panels"]["train"].update(cases=0))
        self.refused("panels.train")

    def test_training_values_the_trainer_would_reject_are_refused_before_ready(self):
        for key, value in (("workers", 0), ("workers", 65), ("hidden", 33), ("epochs", 0), ("epochs", 101),
                           ("batch_size", 0), ("learning_rate", 0.0), ("clip", 2.0),
                           ("entropy", -1.0), ("seed", -1), ("workers", "4"), ("iterations", True)):
            self.edit(lambda s, key=key, value=value: s["training"].update({key: value}))
            self.assertIn(f"training.{key}", self.problems(), (key, value))
        # A non-finite number cannot even be parsed: the strict loader refuses it before any field-level check.
        self.spec_path.write_text(json.dumps(self.spec).replace('"learning_rate": 0.0003', '"learning_rate": NaN'), encoding="utf-8")
        self.assertIn("non-finite JSON constant NaN", self.problems())

    def test_generator_sampling_values_are_checked_not_only_key_names(self):
        for sampling in ({"max_units": 999}, {"min_units": "2"}, {"min_units": 300, "max_units": 10}, {"tolerance": 0.5},
                         {"parity_fraction": 2}, {"energy_per_metal": 0}, {"differential_terrain": "yes"}, {"surprise": 1}):
            self.edit(lambda s, sampling=sampling: s["generator"].update(sampling=sampling))
            self.assertIn("generator.sampling", self.problems(), sampling)

    def test_template_unknown_resume_and_malformed_content_are_structured_problems(self):
        for content, needle in ((dict(json.loads(self.template.read_text()), surprise=1), "not a trainer config key"),
                                (dict(json.loads(self.template.read_text()), resume_checkpoint="x"), "resuming or forking"),
                                ([1, 2], "must be a JSON object")):
            write(self.template, content)
            self.edit(lambda s: s.update(template_config=self.pin(self.template)))
            self.assertIn(needle, self.problems())
        self.template.write_text("{not json", encoding="utf-8")
        self.edit(lambda s: s.update(template_config=self.pin(self.template)))
        self.assertIn("not valid JSON", self.problems())

    def test_the_initial_policy_is_parsed_and_must_match_the_configured_actor(self):
        policy = dense_policy()
        policy["parameters"] = policy["parameters"][:-1]
        write(self.policy, policy)
        self.edit(lambda s: s.update(initial_policy=self.pin(self.policy)))
        self.assertIn("parameters has 11 entries", self.problems())
        write(self.policy, dict(dense_policy(), hidden=3, parameters=[0.0] * (3 * 3 + 2 * 4)))
        self.edit(lambda s: s.update(initial_policy=self.pin(self.policy)))
        self.assertIn("differs from training.hidden", self.problems())
        write(self.policy, {"schema_version": 1, "parameters": [0.0]})  # the earlier invented fixture is not a DensePolicy
        self.edit(lambda s: s.update(initial_policy=self.pin(self.policy)))
        self.assertIn("DensePolicy object", self.problems())
        write(self.policy, dict(dense_policy(), parameters=[float("nan")] * 12))
        self.edit(lambda s: s.update(initial_policy=self.pin(self.policy)))
        self.assertTrue(prep.check(self.spec_path)["missing"])

    def test_the_frozen_build_identity_must_be_the_trainers_object(self):
        for identity in ({}, {"ach": "x"}, dict(BUILD_IDENTITY, minibar=""), dict(BUILD_IDENTITY, extra="y")):
            self.edit(lambda s, identity=identity: s.update(expected_build_identity=identity))
            self.assertIn("expected_build_identity", self.problems())

    def test_the_generator_dependency_closure_must_be_pinned_and_match_the_live_files(self):
        self.edit(lambda s: s["generator"].pop("pins"))
        self.assertIn("generator.pins must pin exactly", self.problems())
        # A different, correctly hashed file pinned as the script: pins validate, but the live generator differs.
        decoy = self.root / "decoy-generator.py"
        decoy.write_bytes(b"# not the live generator\n")
        self.edit(lambda s: s["generator"]["pins"].update(script=self.pin(decoy)))
        self.refused("live generator dependency script differs")
        self.edit(lambda s: s["generator"]["pins"]["movement_profiles"].update(sha256="0" * 64))
        self.refused("differ from the pinned sha256")

    def test_a_bundle_whose_recorded_dependencies_differ_from_the_pins_is_refused(self):
        real = self.generator.build

        def build(out, catalog, pools, **kwargs):
            manifest = real(out, catalog, pools, **kwargs)
            path = Path(out) / "manifest.json"
            data = json.loads(path.read_text())
            data["source_sha256"]["movement_helper"] = "0" * 64
            path.write_text(json.dumps(data), encoding="utf-8")
            return manifest
        with self.assertRaises(prep.AblationRefused) as caught:
            prep.prepare(self.spec_path, self.root / "refused", generator=build)
        self.assertIn("movement_helper differs from generator.pins", " ".join(caught.exception.problems))
        self.assertFalse((self.root / "refused").exists())


    def test_retained_template_types_and_f32_numeric_limits_refuse_before_ready(self):
        original = json.loads(self.template.read_text())
        for key, value in (("actor_archive_interval", -1), ("actor_archive_interval", 100001),
                           ("teacher", "not-a-teacher"), ("parallel_evaluation", "false")):
            with self.subTest(key=key, value=value):
                write(self.template, dict(original, **{key: value}))
                self.edit(lambda spec: spec.update(template_config=self.pin(self.template)))
                self.assertIn(key, self.problems())
        write(self.template, original)
        self.edit(lambda spec: (spec.update(template_config=self.pin(self.template)), spec["training"].update(learning_rate=1e-100)))
        self.assertIn("learning_rate", self.problems())
        policy = dense_policy(); policy["parameters"][0] = 1e100
        write(self.policy, policy)
        self.edit(lambda spec: spec.update(initial_policy=self.pin(self.policy), template_config=self.pin(self.template)))
        self.assertIn("parameters", self.problems())


class ExposureAncestry(Base):
    """Review F4: absent or unsupported exposure evidence must fail closed, never read as 'nothing exposed'."""

    def entry(self, manifest_path, ancestry="ach-1170"):
        return dict(self.pin(manifest_path), ancestry=ancestry)

    def test_an_unsupported_or_empty_exposure_manifest_is_refused(self):
        for content, needle in (({}, "unsupported exposure manifest"), ({"schema_version": 2, "generator_version": "x", "cases": [1], "outputs": {"a": "0" * 64}}, "unsupported"),
                                ({"schema_version": 1, "generator_version": "x", "cases": [], "outputs": {}}, "proves nothing")):
            path = self.root / "fake-manifest.json"
            write(path, content)
            self.edit(lambda s: s.update(exposed=[self.entry(path)]))
            self.assertIn(needle, self.problems())

    def test_missing_output_files_recorded_hash_drift_traversal_and_malformed_cases_are_refused(self):
        real = json.loads((self.exposed / "manifest.json").read_text())
        broken = copy.deepcopy(real)
        broken["outputs"]["../escape.json"] = "0" * 64
        path = self.root / "exposed" / "manifest-escape.json"
        write(path, broken)
        self.edit(lambda s: s.update(exposed=[self.entry(path)]))
        self.assertIn("safe relative path", self.problems())
        victim = next(name for name in real["outputs"] if name.startswith("train/"))
        original = (self.exposed / victim).read_bytes()
        (self.exposed / victim).write_bytes(original + b" ")
        self.edit(lambda s: s.update(exposed=[self.entry(self.exposed / "manifest.json")]))
        self.assertIn("no longer matches its recorded hash", self.problems())
        (self.exposed / victim).unlink()
        self.assertIn("is missing", self.problems())
        (self.exposed / victim).write_bytes(original)
        malformed = copy.deepcopy(real)
        malformed["cases"][0]["generation_seed"] = "seven"
        path = self.root / "exposed" / "manifest-malformed.json"
        write(path, malformed)
        self.edit(lambda s: s.update(exposed=[self.entry(path)]))
        self.assertIn("is malformed", self.problems())

    def test_an_unpinned_or_changed_manifest_is_refused(self):
        self.edit(lambda s: s["exposed"][0].update(sha256="0" * 64))
        self.assertIn("differ from the pinned sha256", self.problems())
        self.edit(lambda s: s.update(exposed=[]))
        self.assertIn("exposed must list pinned", self.problems())

    def test_required_ancestry_that_is_absent_fails_closed(self):
        self.edit(lambda s: s.update(required_ancestry=["ach-1170", "ach-1174", "ach-1180"]))
        text = self.problems()
        self.assertIn("required ancestry is absent", text)
        self.assertIn("ach-1174", text)
        self.assertIn("ach-1180", text)
        self.edit(lambda s: s.pop("required_ancestry"))
        self.assertIn("required_ancestry must list", self.problems())

    def test_extra_seed_evidence_extends_the_exposure_and_must_be_pinned_and_well_formed(self):
        evidence = self.root / "seed-evidence.json"
        write(evidence, {"schema_version": 1, "simulator_seeds": [123456789]})
        self.edit(lambda s: s.update(exposed_seed_evidence=[self.pin(evidence)]))
        manifest = self.prepared()
        inventory = json.loads((self.root / "out" / "exposed-inventory.json").read_text())
        self.assertIn(123456789, inventory["seeds"])
        self.assertEqual(manifest["exposure"]["seed_evidence"][0]["sha256"], digest(evidence))
        write(evidence, {"schema_version": 1, "simulator_seeds": []})
        self.edit(lambda s: s.update(exposed_seed_evidence=[self.pin(evidence)]))
        self.assertIn("nonempty integer simulator_seeds", self.problems())

    def test_a_prepared_seed_named_only_in_seed_evidence_is_refused(self):
        evidence = self.root / "seed-evidence.json"
        write(evidence, {"schema_version": 1, "simulator_seeds": [self.some_prepared_seed()]})
        self.edit(lambda s: s.update(exposed_seed_evidence=[self.pin(evidence)]))
        self.refused("already-exposed")

    def some_prepared_seed(self):
        scratch = prep.prepare(self.spec_path, self.root / "probe")
        return scratch["panels"]["train"]["cases_used"][0]["seed"]


class CheckIsReadOnly(Base):
    def test_check_reports_the_budget_and_never_runs_the_generator_or_writes(self):
        before = sorted(p.name for p in self.root.iterdir())
        report = prep.check(self.spec_path)
        self.assertTrue(report["preparation_ready"], report)
        self.assertFalse(report["launch_ready"])
        self.assertNotIn("ready", report)  # the old key overstated what was validated
        self.assertTrue(report["launch_blockers"])
        self.assertEqual(report["budget"]["total_physical_episodes"], prep.budget(6, 4, 4, 3)["total_physical_episodes"])
        self.assertEqual(sorted(p.name for p in self.root.iterdir()), before)

    def test_check_names_every_missing_prerequisite(self):
        self.edit(lambda s: (s.pop("trainer"), s["generator"].pop("catalog"), s.pop("training")))
        report = prep.check(self.spec_path)
        self.assertFalse(report["preparation_ready"])
        text = " ".join(report["missing"])
        for needle in ("trainer", "catalog", "training"):
            self.assertIn(needle, text)

    def test_the_cli_check_verb_returns_nonzero_when_not_ready(self):
        self.assertEqual(prep.main(["check", "--spec", str(self.spec_path)]), 0)
        self.edit(lambda s: s.pop("trainer"))
        self.assertEqual(prep.main(["check", "--spec", str(self.spec_path)]), 2)


class VerifyInitial(Base):
    """Review F2: a complete, manifest-bound iteration-0 record in the trainer's real checkpoint shape is required."""

    def setUp(self):
        super().setUp()
        self.manifest = self.prepared()
        self.out = self.root / "out"
        self.snap_dir = self.root / "snapshots"
        self.snap_dir.mkdir()

    def record(self, arm, **changes):
        policy = dense_policy()
        count = len(policy["parameters"])
        critic = dict(policy, action_names=["value"], parameters=[0.0] * (2 * 3 + 1 * 3))
        config = json.loads((self.out / f"configs/{arm}.json").read_text())
        if arm == "standardize":
            config.pop("actor_advantage_normalization")  # the default is omitted from the serialized config
        panels = self.manifest["panels"]
        inputs = prep.expected_bundle_inputs(config, self.out / "configs")
        state = {"schema_version": 1, "build_identity": dict(BUILD_IDENTITY), "config": config, "input_fingerprint": "f" * 16,
                 "bundle_inputs": inputs, "actor": policy, "critic": critic,
                 "actor_optimizer": {"first_moment": [0.0] * count, "second_moment": [0.0] * count, "step": 0},
                 "critic_optimizer": {"first_moment": [0.0] * 9, "second_moment": [0.0] * 9, "step": 0},
                 "rng": {"state": 7}, "completed_iterations": 0,
                 "completed_episodes": self.manifest["expected_report_fields"]["completed_episodes_after_startup_per_arm"],
                 "best_actor": copy.deepcopy(policy), "best_iteration": 0, "best_development_score": 0.0,
                 "best_train_rollout_score_before_update": 0.0, "best_train_rollout_behavior": "greedy",
                 "native_ticks": self.manifest["expected_report_fields"]["completed_episodes_after_startup_per_arm"], "imitation_examples": [], "baselines": [],
                 "initial_reference": {"schema_version": 1, "initial_policy_sha256": self.manifest["initial_policy"]["sha256"],
                    "input_fingerprint": "f" * 16, "build_identity": dict(BUILD_IDENTITY), "side": 0,
                    "reward_profile": "resource_value_v1", "rows_sha256": "e" * 64, "native_ticks": len(panels["train"]["cases_used"]),
                    "episodes": len(panels["train"]["cases_used"]),
                    "rows": [{"case_index": i, "scenario_sha256": row["sha256"], "seed": row["seed"], "score": 0.0, "ticks": 1}
                             for i, row in enumerate(panels["train"]["cases_used"])]}}
        self.bind_evidence(state)
        state.update(changes)
        return state

    def snap(self, arm, name=None, **changes):
        path = self.snap_dir / (name or f"{arm}.json")
        self.write_snapshot(path, arm, self.record(arm, **changes))
        return path

    @staticmethod
    def material(checkpoint):
        config = checkpoint.get("config")
        semantic = dict(config, iterations=0) if isinstance(config, dict) else None
        return json.dumps([checkpoint.get("build_identity"), semantic, checkpoint.get("bundle_inputs")], separators=(",", ":"), allow_nan=False)

    @classmethod
    def bind_evidence(cls, checkpoint):
        # Fixture byte strings stand for exact serde preimages. The verifier
        # hashes them directly rather than assuming this encoder matches Rust.
        checkpoint["input_fingerprint"] = prep.sha256_bytes(cls.material(checkpoint).encode())
        reference = checkpoint["initial_reference"]
        reference["input_fingerprint"] = checkpoint["input_fingerprint"]
        reference["rows_sha256"] = prep.sha256_bytes(json.dumps(reference["rows"], separators=(",", ":"), allow_nan=False).encode())

    def write_snapshot(self, path, arm, checkpoint):
        write(path, {"format": "ach-gradient-initial-state", "schema_version": 1,
                     "executable_sha256": self.manifest["trainer"]["sha256"],
                     "config_source_sha256": self.manifest["configs"][f"configs/{arm}.json"],
                     "fingerprint_material_json": self.material(checkpoint),
                     "initial_reference_rows_json": json.dumps(checkpoint["initial_reference"].get("rows"), separators=(",", ":"), allow_nan=False)
                        if isinstance(checkpoint.get("initial_reference"), dict) else None,
                     "checkpoint": checkpoint})

    def test_only_the_supported_immutable_snapshot_wrapper_is_accepted(self):
        for change, needle in (({"format": "unknown"}, "snapshot format"),
                               ({"schema_version": 99}, "snapshot format"),
                               ({"executable_sha256": "0" * 64}, "executable"),
                               ({"config_source_sha256": "0" * 64}, "config source")):
            path = self.snap("rms_scale", name="bad-wrapper.json")
            wrapper = json.loads(path.read_text())
            wrapper.update(change)
            write(path, wrapper)
            report = self.verify(b=path)
            self.assertFalse(report["identical"])
            self.assertIn(needle, " ".join(report["problems"]))

    def test_rust_omitted_defaults_and_added_teacher_default_are_equivalent(self):
        state = self.record("standardize")
        for key in ("sampling_temperature", "initial_phase_fusion"):
            del state["config"][key]
        state["config"]["teacher"] = "coordinated"
        self.bind_evidence(state)
        self.write_snapshot(self.snap_dir / "default.json", "standardize", state)
        report = self.verify(a=self.snap_dir / "default.json")
        self.assertTrue(report["identical"], report)

    def test_seed_override_values_cannot_be_swapped_between_scenarios(self):
        state = self.record("rms_scale")
        overrides = state["config"]["scenario_seed_overrides"]
        a, b = list(overrides)[:2]
        overrides[a], overrides[b] = overrides[b], overrides[a]
        self.write_snapshot(self.snap_dir / "swapped-seeds.json", "rms_scale", state)
        report = self.verify(b=self.snap_dir / "swapped-seeds.json")
        self.assertFalse(report["identical"])
        self.assertIn("seed overrides", " ".join(report["problems"]))

    def test_missing_full_checkpoint_fields_reference_drift_and_changed_bundle_are_refused(self):
        record = self.record("rms_scale")
        record["initial_reference"]["rows"][0]["score"] = 1.0
        self.write_snapshot(self.snap_dir / "reference.json", "rms_scale", record)
        report = self.verify(b=self.snap_dir / "reference.json")
        self.assertFalse(report["identical"])
        self.assertIn("initial initial_reference differs", " ".join(report["problems"]))
        path = self.out / "panels" / "train" / self.manifest["panels"]["train"]["cases_used"][0]["file"]
        path.write_bytes(path.read_bytes() + b" ")
        report = self.verify()
        self.assertFalse(report["identical"])
        self.assertIn("prepared bundle output missing or changed", " ".join(report["problems"]))

    def verify(self, a=None, b=None):
        return prep.verify_initial(a or self.snap("standardize"), b or self.snap("rms_scale"), self.out / "ablation-manifest.json")

    def test_a_complete_matched_pair_passes_and_is_bound_to_the_manifest_and_evidence_hashes(self):
        report = self.verify()
        self.assertTrue(report["identical"], report)
        bound = report["bound_to"]
        self.assertEqual(bound["manifest_sha256"], digest(self.out / "ablation-manifest.json"))
        self.assertEqual(bound["standardize_record_sha256"], digest(self.snap_dir / "standardize.json"))
        self.assertEqual(bound["rms_scale_record_sha256"], digest(self.snap_dir / "rms_scale.json"))
        self.assertEqual(bound["initial_policy_sha256"], self.manifest["initial_policy"]["sha256"])
        self.assertEqual(bound["standardize_config_sha256"], self.manifest["configs"]["configs/standardize.json"])

    def test_the_earlier_counterexample_two_empty_records_differing_only_in_config_no_longer_passes(self):
        for arm in ("standardize", "rms_scale"):
            self.write_snapshot(self.snap_dir / f"{arm}.json", arm, {"completed_iterations": 0, "config": {"actor_advantage_normalization": arm}})
        report = prep.verify_initial(self.snap_dir / "standardize.json", self.snap_dir / "rms_scale.json", self.out / "ablation-manifest.json")
        self.assertFalse(report["identical"])
        self.assertIn("missing or null required field actor", " ".join(report["problems"]))

    def test_every_required_field_is_required(self):
        for key in prep.INITIAL_KEYS:
            record = self.record("rms_scale")
            del record[key]
            self.write_snapshot(self.snap_dir / "rms.json", "rms_scale", record)
            report = self.verify(b=self.snap_dir / "rms.json")
            self.assertFalse(report["identical"], key)
            self.assertIn(f"missing or null required field {key}", " ".join(report["problems"]))
            record[key] = None
            self.write_snapshot(self.snap_dir / "rms.json", "rms_scale", record)
            self.assertFalse(self.verify(b=self.snap_dir / "rms.json")["identical"], key)

    def test_a_live_trainer_directory_is_refused_because_initialization_proof_is_blocked(self):
        live = self.root / "live-run"
        live.mkdir()
        report = self.verify(a=live)
        self.assertFalse(report["identical"])
        self.assertIn("INITIALIZATION PROOF IS BLOCKED", " ".join(report["problems"]))

    def test_wrong_shape_values_are_refused(self):
        policy = dense_policy()
        cases = {
            "an empty actor": ({"actor": {}}, "DensePolicy object"),
            "a short parameter vector": ({"actor": dict(policy, parameters=policy["parameters"][:-1])}, "parameters has 11"),
            "a non-finite parameter": ({"actor": dict(policy, parameters=[None] * 12)}, "finite f32 numbers"),
            "a forked nonzero Adam step": ({"actor_optimizer": {"first_moment": [0.0] * 12, "second_moment": [0.0] * 12, "step": 4}}, "step is 4"),
            "nonzero Adam moments": ({"critic_optimizer": {"first_moment": [0.0] * 8 + [0.1], "second_moment": [0.0] * 9, "step": 0}}, "not all zero"),
            "Adam moments of the wrong size": ({"actor_optimizer": {"first_moment": [0.0] * 3, "second_moment": [0.0] * 12, "step": 0}}, "must hold 12"),
            "a malformed rng": ({"rng": {"seed": 7}}, "rng must be"),
            "a later iteration": ({"completed_iterations": 1}, "iteration-0 record only"),
            "an unexpected episode count": ({"completed_episodes": 3}, "startup plan is 16"),
            "an unsupported checkpoint schema": ({"schema_version": 2}, "unsupported checkpoint schema"),
            "a different frozen build": ({"build_identity": dict(BUILD_IDENTITY, ach="other")}, "expected frozen build"),
        }
        for label, (change, needle) in cases.items():
            report = self.verify(b=self.snap("rms_scale", name="bad.json", **change))
            self.assertFalse(report["identical"], label)
            self.assertIn(needle, " ".join(report["problems"]), label)

    def test_a_wrong_model_swapped_arms_and_unbound_inputs_are_refused(self):
        wrong = dict(dense_policy(), parameters=[1.0] * 12)
        same_wrong = [self.snap(arm, name=f"w-{arm}.json", actor=wrong) for arm in ("standardize", "rms_scale")]
        report = self.verify(*same_wrong)  # identical across arms, but not the pinned initial model
        self.assertFalse(report["identical"])
        self.assertIn("actor is not the pinned initial policy", " ".join(report["problems"]))
        swapped = self.verify(a=self.snap("rms_scale", name="a.json"), b=self.snap("standardize", name="b.json"))
        self.assertFalse(swapped["identical"])
        self.assertIn("arms swapped", " ".join(swapped["problems"]))
        record = self.record("rms_scale")
        record["bundle_inputs"] = [i for i in record["bundle_inputs"] if i["role"] != "initial_policy"]
        self.write_snapshot(self.snap_dir / "rms.json", "rms_scale", record)
        self.assertIn("pinned model", " ".join(self.verify(b=self.snap_dir / "rms.json")["problems"]))
        record = self.record("rms_scale")
        record["bundle_inputs"] = [i for i in record["bundle_inputs"] if i["role"] != "train_scenario"]
        self.write_snapshot(self.snap_dir / "rms.json", "rms_scale", record)
        self.assertIn("do not contain every prepared train case", " ".join(self.verify(b=self.snap_dir / "rms.json")["problems"]))

    def test_any_other_config_or_state_difference_between_the_arms_is_reported(self):
        for change, needle in (({"rng": {"state": 8}}, "initial rng differs"),
                               ({"critic": dict(dense_policy(), action_names=["value"], parameters=[0.5] * 9)}, "initial critic differs")):
            report = self.verify(b=self.snap("rms_scale", name="diff.json", **change))
            self.assertFalse(report["identical"])
            self.assertIn(needle, " ".join(report["problems"]))
        config = json.loads((self.out / "configs/rms_scale.json").read_text())
        config["workers"] = 5
        report = self.verify(b=self.snap("rms_scale", name="cfg.json", config=config))
        self.assertFalse(report["identical"])
        self.assertIn("config workers is 5", " ".join(report["problems"]))
        config = json.loads((self.out / "configs/rms_scale.json").read_text())
        config["scenario_seed_overrides"] = {k: [9999] for k in config["scenario_seed_overrides"]}
        report = self.verify(b=self.snap("rms_scale", name="seeds.json", config=config))
        self.assertIn("scenario seed overrides differ", " ".join(report["problems"]))

    def test_the_cli_verb_uses_snapshot_files_and_a_nonzero_exit_on_failure(self):
        args = ["verify-initial", "--standardize-initial", str(self.snap("standardize")),
                "--rms-initial", str(self.snap("rms_scale")), "--manifest", str(self.out / "ablation-manifest.json")]
        self.assertEqual(prep.main(args), 0)
        args[2] = str(self.root / "live-run")
        (self.root / "live-run").mkdir()
        self.assertEqual(prep.main(args), 3)


    def test_equal_zero_tick_reference_records_are_not_actual_initial_states(self):
        paths = []
        for arm in prep.ARMS:
            state = self.record(arm)
            for row in state["initial_reference"]["rows"]: row["ticks"] = 0
            state["initial_reference"]["native_ticks"] = 0
            state["native_ticks"] = 0
            path = self.snap_dir / f"zero-{arm}.json"
            self.write_snapshot(path, arm, state); paths.append(path)
        report = prep.verify_initial(*paths, self.out / "ablation-manifest.json")
        self.assertFalse(report["identical"], report)
        self.assertIn("ticks", " ".join(report["problems"]))

    def test_actual_reference_row_schema_order_tick_bounds_and_work_totals_are_enforced(self):
        def missing_index(state): del state["initial_reference"]["rows"][0]["case_index"]
        def wrong_order(state): state["initial_reference"]["rows"].reverse()
        def too_many_ticks(state):
            scenario = json.loads((self.out / "panels/train" / self.manifest["panels"]["train"]["cases_used"][0]["file"]).read_text())
            state["initial_reference"]["rows"][0]["ticks"] = scenario["max_ticks"] + 1
        def bad_sum(state): state["initial_reference"]["native_ticks"] += 1
        def short_work(state): state["native_ticks"] = state["initial_reference"]["native_ticks"] - 1
        for mutate, needle in ((missing_index, "typed row"), (wrong_order, "case_index/scenario/seed order"),
                               (too_many_ticks, "scenario bounds"), (bad_sum, "work accounting"), (short_work, "work accounting")):
            with self.subTest(case=mutate.__name__):
                paths = []
                for arm in prep.ARMS:
                    state = self.record(arm); mutate(state); self.bind_evidence(state)
                    path = self.snap_dir / f"invalid-{arm}.json"; self.write_snapshot(path, arm, state); paths.append(path)
                report = self.verify(*paths)
                self.assertFalse(report["identical"], report)
                self.assertIn(needle, " ".join(report["problems"]))

    def test_fresh_greedy_and_critic_architecture_are_not_merely_paired_equality(self):
        for change, needle in (({"best_train_rollout_behavior": "sampled"}, "must be greedy"),
                               ({"critic": dict(self.record("standardize")["critic"], action_names=["wrong"])}, "new_critic(actor)")):
            paths = [self.snap(arm, name=f"bad-shape-{arm}.json", **change) for arm in prep.ARMS]
            report = self.verify(*paths)
            self.assertFalse(report["identical"], report)
            self.assertIn(needle, " ".join(report["problems"]))

    def test_exact_material_receipts_detect_digest_and_source_binding_drift(self):
        for key in ("initial_reference_rows_json", "fingerprint_material_json"):
            path = self.snap("rms_scale", name="receipt.json"); wrapper = json.loads(path.read_text())
            wrapper.pop(key); write(path, wrapper)
            self.assertFalse(self.verify(b=path)["identical"])
        path = self.snap("rms_scale", name="receipt.json"); wrapper = json.loads(path.read_text())
        wrapper["checkpoint"]["initial_reference"]["rows_sha256"] = "e" * 64; write(path, wrapper)
        self.assertIn("rows_sha256/material integrity", " ".join(self.verify(b=path)["problems"]))
        path = self.snap("rms_scale", name="receipt.json"); wrapper = json.loads(path.read_text())
        value = json.loads(wrapper["fingerprint_material_json"]); value[1]["workers"] += 1
        material = json.dumps(value); wrapper["fingerprint_material_json"] = material
        wrapper["checkpoint"]["input_fingerprint"] = prep.sha256_bytes(material.encode())
        wrapper["checkpoint"]["initial_reference"]["input_fingerprint"] = wrapper["checkpoint"]["input_fingerprint"]
        write(path, wrapper)
        self.assertIn("source binding", " ".join(self.verify(b=path)["problems"]))

    def test_receipts_hash_original_float_bytes_without_python_reserialization(self):
        paths = []
        for arm in prep.ARMS:
            path = self.snap(arm, name=f"codec-{arm}.json"); wrapper = json.loads(path.read_text())
            # Same f64 values, deliberately distinct valid JSON spelling. The
            # receipt binds original bytes, so a Python canonicalizer is wrong.
            rows = wrapper["initial_reference_rows_json"].replace('"score":0.0', '"score":0e0')
            wrapper["initial_reference_rows_json"] = rows
            wrapper["checkpoint"]["initial_reference"]["rows_sha256"] = prep.sha256_bytes(rows.encode())
            material = "  " + wrapper["fingerprint_material_json"] + "\n"
            wrapper["fingerprint_material_json"] = material
            fingerprint = prep.sha256_bytes(material.encode())
            wrapper["checkpoint"]["input_fingerprint"] = fingerprint
            wrapper["checkpoint"]["initial_reference"]["input_fingerprint"] = fingerprint
            write(path, wrapper); paths.append(path)
        report = self.verify(*paths)
        self.assertTrue(report["identical"], report)

    @unittest.skipUnless(os.name == "nt", "physical Windows canonical path fixture")
    def test_actual_windows_verbatim_paths_bind_to_the_same_physical_inputs(self):
        paths = []
        for arm in prep.ARMS:
            state = self.record(arm)
            def verbatim(value):
                resolved = str((self.out / "configs" / value).resolve())
                return resolved if resolved.startswith("\\\\?\\") else "\\\\?\\" + resolved
            for key in ("train", "development"):
                state["config"][key] = [verbatim(p) for p in state["config"][key]]
            state["config"]["initial_policy"] = verbatim(state["config"]["initial_policy"])
            state["config"]["scenario_seed_overrides"] = {verbatim(k): v for k, v in state["config"]["scenario_seed_overrides"].items()}
            for item in state["bundle_inputs"]:
                item["path"] = verbatim(item["path"])
            self.bind_evidence(state)
            path = self.snap_dir / f"verbatim-{arm}.json"
            self.write_snapshot(path, arm, state); paths.append(path)
        self.assertTrue(self.verify(*paths)["identical"], self.verify(*paths))
        for mutate, needle in ((lambda s: s["bundle_inputs"][0].update(path=str(self.root / "wrong.json")), "provenance"),
                               (lambda s: s["bundle_inputs"][0].update(sha256="0" * 64), "provenance"),
                               (lambda s: s["config"]["scenario_seed_overrides"].update(
                                   {next(iter(s["config"]["scenario_seed_overrides"])): [999]}), "seed overrides"),
                               (lambda s: s["config"]["scenario_seed_overrides"].update(
                                   {next(iter(s["config"]["scenario_seed_overrides"]))[4:]: [999]}), "seed overrides")):
            wrapper = json.loads(paths[1].read_text()); state = wrapper["checkpoint"]
            mutate(state); self.bind_evidence(state)
            bad = self.snap_dir / "verbatim-bad.json"; self.write_snapshot(bad, "rms_scale", state)
            report = self.verify(paths[0], bad)
            self.assertFalse(report["identical"])
            self.assertIn(needle, " ".join(report["problems"]))

    def test_actual_f32_shortest_material_matches_widened_config_but_not_next_f32(self):
        paths = []
        for arm in prep.ARMS:
            path = self.snap(arm, name=f"f32-{arm}.json"); wrapper = json.loads(path.read_text())
            # serde_json::to_vec(typed config) emits shortest f32 spelling;
            # json!(checkpoint) widens these same f32 values before encoding.
            for key in ("learning_rate", "critic_learning_rate", "clip"):
                wrapper["checkpoint"]["config"][key] = prep._f32(wrapper["checkpoint"]["config"][key])
            write(path, wrapper); paths.append(path)
        report = self.verify(*paths)
        self.assertTrue(report["identical"], report)
        wrapper = json.loads(paths[1].read_text())
        wrapper["checkpoint"]["config"]["clip"] = prep._f32(0.20000002)
        write(paths[1], wrapper)
        report = self.verify(*paths)
        self.assertFalse(report["identical"])
        self.assertIn("source binding", " ".join(report["problems"]))

    def test_config_f32_field_inventory_matches_actual_rust_types(self):
        source = (REPO / "crates/ach-train/src/gradient_training.rs").read_text()
        block = source.split("pub struct GradientTrainingConfig {", 1)[1].split("\n}", 1)[0]
        self.assertEqual(set(re.findall(r"pub (\w+): f32,", block)), set(prep.CONFIG_F32_FIELDS))

    def test_only_supported_windows_namespaces_are_equivalent_spellings(self):
        self.assertEqual(prep._windows_namespace_path("\\\\?\\D:\\case\\input.json"), "D:\\case\\input.json")
        self.assertEqual(prep._windows_namespace_path("\\\\?\\UNC\\server\\share\\input.json"), "\\\\server\\share\\input.json")
        for value in ("\\\\.\\PhysicalDrive0", "\\\\?\\GLOBALROOT\\Device\\Harddisk0", "\\\\?\\D:relative.json"):
            self.assertEqual(prep._windows_namespace_path(value), value)

    def test_material_does_not_normalize_raw_paths_or_non_f32_numbers(self):
        a = {"learning_rate": 0.0003, "workers": 2, "train": ["D:\\case.json"], "seed": 7}
        for update in ({"train": ["\\\\?\\D:\\case.json"]}, {"workers": 2.00000001}, {"seed": 8}):
            self.assertFalse(prep._config_material_equal(a, dict(a, **update)))


if __name__ == "__main__":
    unittest.main()
