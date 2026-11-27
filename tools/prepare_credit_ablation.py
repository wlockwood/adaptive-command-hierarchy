#!/usr/bin/env python3
"""ACH-1198: offline PREPARATION of the matched Standardize-versus-RMS actor-credit ablation (ordinary batch trainer).

``check`` is read-only: it reads pinned files and never runs the generator. ``prepare`` runs the existing frozen
procedural-battle generator (pure Python, no simulator) into a NEW directory. Nothing here launches the trainer, a native
process, a preview or an optimizer, reads an outcome, or resumes an old checkpoint.

What a passing ``check``/``prepare`` means: PREPARATION-READY only. It does not mean the configs are launchable. The
manifest carries explicit launch blockers: root must freeze and review a NEW trainer containing ACH-1207's immutable
startup snapshot and matched diagnostic counters, then register a prospective physical budget. Both configs explicitly
enable ``record_initial_state``. After the counted startup, ``verify-initial`` accepts only the supported immutable
``initial-state.json`` wrapper; it refuses a mutable checkpoint or live run directory.

Episode arithmetic (ordinary batch trainer, `scripted_baselines` off, `initial_phase_fusion` separate; derived from
``gradient_training.rs`` run_new/collect_initial_phases/collect_initial_reference and the iteration loop, and checked
against one recorded data point: 96 train + 32 development pairs, one iteration, no reference = 256 episodes):

    startup      = D (initial actor greedy on development) + T (initial actor greedy on train)
    reference    = T (initial_reference: greedy initial actor again on every train case/seed pair)
    per iteration = T (sampled rollouts) + D (greedy development evaluation of the updated actor)
    per arm      = D + T + T + N * (T + D)

where T and D count case/seed pairs. N counts PPO update PHASES (each runs several epochs of minibatch Adam steps), not
Adam steps. Final-panel evaluations are separate and are not part of the trainer's counts.

Schema 2 retains strict inherited historical ancestry. Schema 3 requires an
explicit fresh_rust_initialize_upgrade_v1 lineage_origin and independently pinned
consumer_build_receipt. Only an audited zero-work Rust Initialize/upgrade process
chain permits empty prior MODEL-training exposure; global history stays UNKNOWN.
"""
from __future__ import annotations

import argparse
import hashlib
import importlib.util
import json
import math
import os
import re
from pathlib import Path, PurePosixPath
import shutil
import struct
import sys

HERE = Path(__file__).resolve().parent
SPEC_FORMAT = "credit-ablation-spec"
SPEC_VERSION = 2
FRESH_SPEC_VERSION = 3
FRESH_ORIGIN_KIND = "fresh_rust_initialize_upgrade_v1"
MANIFEST_FORMAT = "credit-ablation-manifest"
MANIFEST_VERSION = 2
ARMS = {"standardize": "standardize", "rms_scale": "rms_scale"}
PANELS = ("train", "monitor", "final")
FORBIDDEN_RESUME_KEYS = ("resume", "fork", "gradient_resume", "gradient_fork", "checkpoint", "source_checkpoint")
TRAINING_KEYS = ("iterations", "epochs", "batch_size", "learning_rate", "critic_learning_rate", "clip", "entropy",
                 "workers", "seed", "hidden", "side")
# Keys the ablation fixes itself; the template may not carry different values.
FIXED = {"algorithm": "ppo", "gamma": 1.0, "gae_lambda": 1.0, "sampling_temperature": 1.0,
         "actor_advantage_baseline": "initial_reference", "scripted_baselines": False,
         "initial_phase_fusion": "separate", "diagnostics": True, "record_initial_state": True,
         "reward_profile": "resource_value_v1"}
# Mirrors the fields of `GradientTrainingConfig` (crates/ach-train/src/gradient_training.rs, deny_unknown_fields).
# `test_prepare_credit_ablation.TrainerShape` re-derives this tuple from the Rust source so it cannot silently drift.
RUST_TRAINER_CONFIG_KEYS = (
    "schema_version", "algorithm", "train", "development", "seeds", "development_seeds", "scenario_seed_overrides", "side",
    "workers", "seed", "hidden", "iterations", "epochs", "batch_size", "learning_rate", "critic_learning_rate", "clip",
    "entropy", "gamma", "gae_lambda", "initial_policy", "teacher", "diagnostics", "record_initial_state", "reward_profile",
    "allow_unsafe_reward", "research_only",
    "actor_advantage_baseline", "actor_advantage_normalization", "actor_archive_interval", "sampling_temperature",
    "scripted_baselines", "parallel_evaluation", "episode_schedule", "initial_phase_fusion",
    "parallel_initial_reference", "policy_decision_interval", "step_reward_mode", "episode_weighted_loss",
    "rollouts_per_case", "selection_window", "feature_schema", "learning_rate_final", "learning_rate_decay_iterations")
# The historical matched ablation still admits only its reviewed config options.
OUTSIDE_ABLATION_KEYS = frozenset((
    "allow_unsafe_reward", "research_only", "parallel_initial_reference", "policy_decision_interval",
    "step_reward_mode", "episode_weighted_loss", "rollouts_per_case", "selection_window", "feature_schema",
    "learning_rate_final", "learning_rate_decay_iterations"))
TRAINER_CONFIG_KEYS = tuple(key for key in RUST_TRAINER_CONFIG_KEYS if key not in OUTSIDE_ABLATION_KEYS)
PATH_CONFIG_KEYS = ("train", "development", "initial_policy", "scenario_seed_overrides")
# Exact top-level f32 fields in GradientTrainingConfig; pinned by a source-type test.
CONFIG_F32_FIELDS = frozenset(("learning_rate", "critic_learning_rate", "clip", "entropy", "gamma", "gae_lambda",
                               "sampling_temperature"))
EPISODE_SCHEDULES = ("input_order", "longest_estimated_work_first_v1")
# Bounds mirrored from the trainer and DensePolicy; see `validate_trainer_config` and `policy_problems`.
MAX_WORKERS, MAX_BATCH, MAX_EPOCHS, MAX_HIDDEN, MAX_INPUTS, MAX_ACTIONS = 64, 4096, 100, 256, 256, 16
MAX_PARAMETERS = 65_536
MAX_ABLATION_HIDDEN = 32
CHECKPOINT_VERSION = 1
POLICY_VERSION = 1
POLICY_KEYS = ("schema_version", "feature_schema", "input_names", "action_names", "hidden", "parameters")
BUILD_IDENTITY_KEYS = ("ach", "minibar", "algorithm", "stage")
GENERATOR_PIN_KEYS = ("script", "movement_helper", "movement_profiles")
SAMPLING_KEYS = ("min_units", "max_units", "parity_fraction", "outnumbered_fraction", "energy_per_metal", "tolerance",
                 "differential_terrain")
LAUNCH_BLOCKERS = (
    "initialization proof is pending the two immutable initial-state.json records written during counted startup (ACH-1207)",
    "root must freeze/review a NEW trainer receipt containing record_initial_state and matched diagnostics-enabled "
    "InitialReference Standardize/RMS counters at temperature 1 (ACH-1207); source support alone is not a frozen build",
    "the pinned trainer is only a hash: preparation cannot attest the binary's capabilities or source/build provenance",
    "native episodes need a prospective root-registered budget; this preparation authorizes none")
INITIAL_KEYS = ("schema_version", "build_identity", "config", "input_fingerprint", "bundle_inputs", "actor", "critic",
                "actor_optimizer", "critic_optimizer", "rng", "completed_iterations", "completed_episodes",
                "best_development_score", "best_train_rollout_score_before_update", "best_train_rollout_behavior",
                "best_iteration", "best_actor", "native_ticks", "imitation_examples", "baselines", "initial_reference")
# Serde's omitted defaults and its always-serialized default teacher are semantically identical.
CONFIG_WIRE_DEFAULTS = {"actor_advantage_normalization": "standardize", "actor_advantage_baseline": "gae",
                        "actor_archive_interval": 0, "sampling_temperature": 1.0, "initial_phase_fusion": "separate",
                        "episode_schedule": "input_order", "teacher": "coordinated", "diagnostics": False,
                        "record_initial_state": False, "reward_profile": "legacy", "scripted_baselines": True,
                        "parallel_evaluation": False, "scenario_seed_overrides": {}}


class AblationRefused(ValueError):
    def __init__(self, problems):
        self.problems = list(problems)
        super().__init__("; ".join(self.problems))


def sha256_bytes(data):
    return hashlib.sha256(data).hexdigest()


def sha256_file(path):
    digest = hashlib.sha256()
    with Path(path).open("rb") as stream:
        for block in iter(lambda: stream.read(1 << 20), b""):
            digest.update(block)
    return digest.hexdigest()


def canonical(value):
    return json.dumps(value, sort_keys=True, indent=2, allow_nan=False) + chr(10)


def _hex64(value):
    return isinstance(value, str) and len(value) == 64 and all(c in "0123456789abcdef" for c in value)


def _int(value, low, high):
    return type(value) is int and low <= value <= high


def _number(value):
    try:
        return type(value) in (int, float) and math.isfinite(value)
    except OverflowError:
        return False


def finite_f32(value):
    """Value Rust's f32 fields actually validate, or None on overflow/non-number."""
    if not _number(value):
        return None
    try:
        rounded = _f32(value)
    except (OverflowError, struct.error):
        return None
    return rounded if math.isfinite(rounded) else None


def _f32(value):
    return struct.unpack("<f", struct.pack("<f", value))[0]


def _strict_json(data, label):
    def refuse(token):
        raise ValueError(f"non-finite JSON constant {token} in {label}")
    return json.loads(data.decode("utf-8-sig"), parse_constant=refuse)


def episodes_per_arm(train_pairs, development_pairs, iterations, *, reference=True):
    """Exact trainer episodes per arm under the supported flow (see module docstring)."""
    for name, value in (("train_pairs", train_pairs), ("development_pairs", development_pairs), ("iterations", iterations)):
        if type(value) is not int or value < 1:
            raise AblationRefused([f"{name} must be a positive integer"])
    return development_pairs + train_pairs + (train_pairs if reference else 0) + iterations * (train_pairs + development_pairs)


def budget(train_pairs, development_pairs, final_pairs, iterations):
    arm = episodes_per_arm(train_pairs, development_pairs, iterations)
    return {"startup_development_greedy": development_pairs, "startup_train_greedy": train_pairs,
            "initial_reference": train_pairs,
            "per_iteration": {"sampled_train": train_pairs, "development_greedy": development_pairs},
            "iterations": iterations, "trainer_episodes_per_arm": arm, "trainer_episodes_both_arms": 2 * arm,
            "ppo_update_phases_per_arm": iterations, "ppo_update_phases_both_arms": 2 * iterations,
            "ppo_update_phases_note": "one phase = several epochs of minibatch actor/critic Adam steps (the actor step "
                                      "may be skipped for an exact-zero reference gradient); read the actual optimizer "
                                      "step counters from the recorded optimizer state, never infer them from this count",
            "final_panel_evaluations": 3 * final_pairs,
            "note": "final evaluations: the shared initial actor once and each arm's frozen selection winner once, "
                    "run by a separate evaluator; they are not trainer episodes",
            "total_physical_episodes": 2 * arm + 3 * final_pairs}


# --------------------------------------------------------------------------------------- pinned files

def _pin_entry(entry, label, problems, *, executable=False):
    """Validate one {path, sha256} pin. The executable path is RESOLVED before the mutable-target refusal."""
    if not (isinstance(entry, dict) and set(entry) == {"path", "sha256"}):
        problems.append(f"{label} needs {{path, sha256}}")
        return None
    path = Path(entry["path"]) if isinstance(entry["path"], str) and entry["path"] else None
    if not (path and path.is_absolute() and _hex64(entry["sha256"])):
        problems.append(f"{label}: absolute path and pinned 64-hex sha256 required")
        return None
    if not path.is_file():
        problems.append(f"{label}: {path} does not exist")
        return None
    resolved = path.resolve()
    if executable and any(part.lower() == "target" for part in (*path.parts, *resolved.parts)):
        problems.append(f"{label}: a mutable Cargo target executable is refused (checked on the resolved path); freeze a copy")
        return None
    try:
        digest = sha256_file(resolved)
    except OSError as error:
        problems.append(f"{label}: unreadable ({error})")
        return None
    if digest != entry["sha256"]:
        problems.append(f"{label}: bytes differ from the pinned sha256")
        return None
    return {"path": str(path), "resolved": str(resolved), "sha256": digest}


def _pinned_json(entry, label, problems):
    """Read a pinned JSON file ONCE: the hash is checked against, and the value parsed from, the same bytes."""
    pin = _pin_entry(entry, label, problems)
    if pin is None:
        return None, None
    try:
        data = Path(pin["resolved"]).read_bytes()
        if sha256_bytes(data) != pin["sha256"]:
            problems.append(f"{label}: bytes changed while being read")
            return None, None
        return _strict_json(data, label), pin
    except (OSError, ValueError) as error:
        problems.append(f"{label}: not valid JSON ({error})")
        return None, None


# --------------------------------------------------------------------------------- policy / template / training

def expected_parameter_count(policy):
    inputs, actions, hidden = len(policy["input_names"]), len(policy["action_names"]), policy["hidden"]
    return actions * (inputs + 1) if hidden == 0 else hidden * (inputs + 1) + actions * (hidden + 1)


def policy_problems(policy, label):
    """Mirror of `DensePolicy::validate` (ach-core policy.rs). The feature-schema NAMES are not checked against the
    platoon policy (`platoon_policy::validate_model`); that stays an unverified launch prerequisite."""
    if not (isinstance(policy, dict) and set(policy) == set(POLICY_KEYS)):
        return [f"{label}: must be a DensePolicy object with exactly {list(POLICY_KEYS)}"]
    problems = []
    if policy["schema_version"] != POLICY_VERSION or type(policy["schema_version"]) is not int:
        problems.append(f"{label}: unsupported policy schema")
    if not (isinstance(policy["feature_schema"], str) and policy["feature_schema"].strip()):
        problems.append(f"{label}: feature_schema is required")
    for key, cap in (("input_names", MAX_INPUTS), ("action_names", MAX_ACTIONS)):
        names = policy[key]
        if not (isinstance(names, list) and 1 <= len(names) <= cap and all(isinstance(n, str) and n.strip() for n in names)
                and len(set(names)) == len(names)):
            problems.append(f"{label}: {key} must be 1..{cap} unique nonempty strings")
    if not _int(policy["hidden"], 0, MAX_HIDDEN):
        problems.append(f"{label}: hidden must be 0..={MAX_HIDDEN}")
    if problems:
        return problems
    expected = expected_parameter_count(policy)
    if expected > MAX_PARAMETERS:
        return [f"{label}: declared shape exceeds {MAX_PARAMETERS} parameters"]
    parameters = policy["parameters"]
    if not (isinstance(parameters, list) and all(finite_f32(p) is not None for p in parameters)):
        return [f"{label}: parameters must be a list of finite f32 numbers"]
    if len(parameters) != expected:
        problems.append(f"{label}: parameters has {len(parameters)} entries, the declared shape needs {expected}")
    return problems


def validate_training(training, problems):
    if not isinstance(training, dict) or set(training) != set(TRAINING_KEYS):
        problems.append(f"training must define exactly {list(TRAINING_KEYS)}")
        return
    checks = (("iterations", _int(training["iterations"], 1, 50), "1..50"),
              ("epochs", _int(training["epochs"], 1, MAX_EPOCHS), f"1..{MAX_EPOCHS}"),
              ("batch_size", _int(training["batch_size"], 1, MAX_BATCH), f"1..{MAX_BATCH}"),
              ("workers", _int(training["workers"], 1, MAX_WORKERS), f"1..{MAX_WORKERS}"),
              ("hidden", _int(training["hidden"], 0, MAX_ABLATION_HIDDEN), f"0..{MAX_ABLATION_HIDDEN}"),
              ("seed", _int(training["seed"], 0, 2**64 - 1), "0..2**64-1"),
              ("side", training["side"] in (0, 1) and type(training["side"]) is int, "0 or 1"),
              ("learning_rate", finite_f32(training["learning_rate"]) is not None and 0 < finite_f32(training["learning_rate"]) <= 1, "(0, 1]"),
              ("critic_learning_rate", finite_f32(training["critic_learning_rate"]) is not None and 0 < finite_f32(training["critic_learning_rate"]) <= 1, "(0, 1]"),
              ("clip", finite_f32(training["clip"]) is not None and 0 < finite_f32(training["clip"]) <= 1, "(0, 1]"),
              ("entropy", finite_f32(training["entropy"]) is not None and 0 <= finite_f32(training["entropy"]) <= 1, "[0, 1]"))
    for key, ok, bound in checks:
        if not ok:
            problems.append(f"training.{key} must be within {bound}")


def validate_sampling(sampling, problems):
    if not (isinstance(sampling, dict) and set(sampling) <= set(SAMPLING_KEYS)):
        problems.append(f"generator.sampling must be an object using only {list(SAMPLING_KEYS)}")
        return
    lo, hi = sampling.get("min_units", 1), sampling.get("max_units", 256)
    if not (_int(lo, 1, 512) and _int(hi, 1, 512) and lo <= hi):
        problems.append("generator.sampling min_units/max_units must be integers with 1 <= min <= max <= 512")
    for key in ("parity_fraction", "outnumbered_fraction"):
        if key in sampling and not (_number(sampling[key]) and 0 <= sampling[key] <= 1):
            problems.append(f"generator.sampling.{key} must be within [0, 1]")
    if "energy_per_metal" in sampling and not (_number(sampling["energy_per_metal"]) and sampling["energy_per_metal"] > 0):
        problems.append("generator.sampling.energy_per_metal must be finite and positive")
    if "tolerance" in sampling and not (_number(sampling["tolerance"]) and 0 < sampling["tolerance"] < 0.3):
        problems.append("generator.sampling.tolerance must be within (0, 0.3)")
    if "differential_terrain" in sampling and type(sampling["differential_terrain"]) is not bool:
        problems.append("generator.sampling.differential_terrain must be a boolean")


def retained_config_problems(config, label):
    """Typed fields retained from templates rather than replaced by the ablation."""
    problems = []
    if "schema_version" in config and not _int(config["schema_version"], 1, 1):
        problems.append(f"{label}.schema_version must be integer 1")
    if "teacher" in config and config["teacher"] not in ("coordinated", "direct"):
        problems.append(f"{label}.teacher must be coordinated or direct")
    if "actor_archive_interval" in config and not _int(config["actor_archive_interval"], 0, 100_000):
        problems.append(f"{label}.actor_archive_interval must be an integer in 0..100000")
    for key in ("diagnostics", "record_initial_state", "scripted_baselines", "parallel_evaluation"):
        if key in config and type(config[key]) is not bool:
            problems.append(f"{label}.{key} must be a boolean")
    if "episode_schedule" in config and config["episode_schedule"] not in EPISODE_SCHEDULES:
        problems.append(f"{label}.episode_schedule is not a known schedule")
    return problems


def template_problems(template):
    if not isinstance(template, dict):
        return ["template_config must be a JSON object"]
    problems = [f"template_config.{k} is not a trainer config key (the trainer rejects unknown fields)"
                for k in sorted(set(template) - set(RUST_TRAINER_CONFIG_KEYS))]
    problems += [f"template_config.{k} is outside the matched ablation contract"
                 for k in sorted(set(template) & OUTSIDE_ABLATION_KEYS)]
    problems += retained_config_problems(template, "template_config")
    for key in template:
        if any(word in str(key).lower() for word in FORBIDDEN_RESUME_KEYS):
            problems.append(f"template_config.{key}: resuming or forking an old checkpoint is forbidden; initialization is fresh")
    for key, want in FIXED.items():
        if key in template and template[key] != want:
            problems.append(f"template_config.{key} is {template[key]!r}; the ablation requires {want!r}")
    if template.get("episode_schedule", "input_order") not in EPISODE_SCHEDULES:
        problems.append("template_config.episode_schedule is not a known schedule")
    return problems


# ------------------------------------------------------------------------------------- exposure ancestry

def _safe_relative(name):
    path = PurePosixPath(str(name).replace("\\", "/"))
    return isinstance(name, str) and name != "" and not path.is_absolute() and ".." not in path.parts \
        and not (len(name) > 1 and name[1] == ":")


def _exposed_manifest(manifest, base, label, problems):
    """Strict reader for a procedural-generator manifest: returns (case_hashes, output_hashes, seeds) or None.

    Unsupported or empty formats, malformed cases, missing or drifted output files and path traversal are refusals; no
    silent skip, so absent evidence can never read as 'nothing was exposed'."""
    if not (isinstance(manifest, dict) and manifest.get("schema_version") == 1
            and isinstance(manifest.get("generator_version"), str) and manifest["generator_version"]):
        problems.append(f"{label}: unsupported exposure manifest (needs schema_version 1 and a generator_version)")
        return None
    cases, outputs = manifest.get("cases"), manifest.get("outputs")
    if not (isinstance(cases, list) and cases and isinstance(outputs, dict) and outputs):
        problems.append(f"{label}: an exposure manifest with no cases or outputs proves nothing")
        return None
    root = base.resolve()
    output_hashes, found = {}, True
    for name, recorded in outputs.items():
        if not _safe_relative(name) or not _hex64(recorded):
            problems.append(f"{label}: output {name!r} is not a safe relative path with a recorded sha256")
            found = False
            continue
        target = (base / name).resolve()
        try:
            target.relative_to(root)
        except ValueError:
            problems.append(f"{label}: output {name!r} escapes the manifest directory")
            found = False
            continue
        if not target.is_file():
            problems.append(f"{label}: recorded output {name} is missing; exposure cannot be compared")
            found = False
        elif sha256_file(target) != recorded:
            problems.append(f"{label}: output {name} no longer matches its recorded hash (drift)")
            found = False
        else:
            output_hashes[name] = recorded
    seeds, case_hashes = set(), set()
    for index, case in enumerate(cases):
        if not (isinstance(case, dict) and _safe_relative(case.get("file")) and _safe_relative(case.get("map_file"))
                and type(case.get("generation_seed")) is int and case["generation_seed"] >= 0):
            problems.append(f"{label}: case {index} is malformed (file, map_file and an integer generation_seed are required)")
            found = False
            continue
        seeds.add(case["generation_seed"])
        for needed in (case["file"], "inputs/" + case["map_file"]):
            if needed not in outputs:
                problems.append(f"{label}: case {index} references {needed}, which the manifest does not record")
                found = False
        if case["file"] in output_hashes:
            case_hashes.add(output_hashes[case["file"]])
            try:
                scenario = _strict_json((base / case["file"]).read_bytes(), case["file"])
            except (OSError, ValueError):
                scenario = None
            if isinstance(scenario, dict) and type(scenario.get("seed")) is int:
                seeds.add(scenario["seed"])  # the simulator seed actually in the file, not only the recorded one
    if not found:
        return None
    return case_hashes, set(output_hashes.values()), seeds


def exposure_inventory(spec, problems):
    """Pinned, strictly-parsed ancestry: every case hash and simulator seed already exposed, with source identities."""
    entries = spec.get("exposed")
    required = spec.get("required_ancestry")
    if not (isinstance(required, list) and required and all(isinstance(v, str) and v for v in required)):
        problems.append("required_ancestry must list the ancestry ids that must be present (for example the earlier experiments)")
        required = []
    if not (isinstance(entries, list) and entries):
        problems.append("exposed must list pinned {path, sha256, ancestry} manifests of every panel already read (no silent skip)")
        return None
    seeds, hashes, manifests, present = set(), set(), [], set()
    for index, entry in enumerate(entries):
        label = f"exposed[{index}]"
        if not (isinstance(entry, dict) and set(entry) == {"path", "sha256", "ancestry"}
                and isinstance(entry["ancestry"], str) and entry["ancestry"]):
            problems.append(f"{label} needs {{path, sha256, ancestry}}")
            continue
        manifest, pin = _pinned_json({"path": entry["path"], "sha256": entry["sha256"]}, label, problems)
        if pin is None:
            continue
        parsed = _exposed_manifest(manifest, Path(pin["resolved"]).parent, label, problems)
        if parsed is None:
            continue
        case_hashes, output_hashes, case_seeds = parsed
        present.add(entry["ancestry"])
        seeds |= case_seeds
        hashes |= output_hashes
        manifests.append({"path": pin["path"], "sha256": pin["sha256"], "ancestry": entry["ancestry"],
                          "generator_version": manifest["generator_version"], "cases": len(manifest["cases"]),
                          "case_sha256": sorted(case_hashes), "seeds": sorted(case_seeds)})
    evidence = []
    extra = spec.get("exposed_seed_evidence", [])
    if not isinstance(extra, list):
        problems.append("exposed_seed_evidence must be a list of pinned {path, sha256} files")
        extra = []
    for index, entry in enumerate(extra):
        value, pin = _pinned_json(entry, f"exposed_seed_evidence[{index}]", problems)
        if pin is None:
            continue
        if not (isinstance(value, dict) and value.get("schema_version") == 1 and isinstance(value.get("simulator_seeds"), list)
                and value["simulator_seeds"] and all(type(s) is int and s >= 0 for s in value["simulator_seeds"])):
            problems.append(f"exposed_seed_evidence[{index}]: needs schema_version 1 and a nonempty integer simulator_seeds list")
            continue
        seeds |= set(value["simulator_seeds"])
        evidence.append({"path": pin["path"], "sha256": pin["sha256"], "seeds": sorted(set(value["simulator_seeds"]))})
    missing = sorted(set(required) - present)
    if missing:
        problems.append(f"required ancestry is absent from the exposed manifests: {missing} (failing closed)")
    return {"manifests": manifests, "seed_evidence": evidence, "seeds": sorted(seeds), "output_sha256": sorted(hashes),
            "required_ancestry": sorted(required)}


# -------------------------------------------------------------------------------------------- the spec

def fresh_origin_inventory(spec, problems):
    """Schema-3 origin evidence audit, not a signature or process authenticator.

    The root-owned contract/process chain is the session authority. A receipt's
    descriptive semantics alone never establishes empty training exposure.
    """
    try:
        return _fresh_origin_inventory(spec)
    except (OSError, ValueError, KeyError, TypeError, AttributeError, OverflowError) as error:
        problems.append(f"fresh origin: {error}")
        return None


def _fresh_origin_inventory(spec):
    def need(condition, message):
        if not condition:
            raise ValueError(message)

    pins = {}
    def pinned(entry, label, *, document=True, executable=False):
        errors = []
        if document:
            value, pin = _pinned_json(entry, "fresh origin " + label, errors)
        else:
            pin = _pin_entry(entry, "fresh origin " + label, errors, executable=executable)
            value = None
        need(not errors and pin is not None, "; ".join(errors))
        identity = _path_identity(pin["path"])
        need(identity not in pins or pins[identity]["sha256"] == pin["sha256"], "contradictory origin evidence pin")
        pins[identity] = {"path": pin["path"], "sha256": pin["sha256"]}
        return value, pin

    def same_pin(a, b):
        return a["sha256"] == b["sha256"] and _path_identity(a["path"]) == _path_identity(b["path"])

    origin = spec.get("lineage_origin")
    need(isinstance(origin, dict) and set(origin) == {"kind", "lineage_id", "receipt"}
         and origin["kind"] == FRESH_ORIGIN_KIND and isinstance(origin["lineage_id"], str)
         and bool(re.fullmatch(r"[A-Za-z0-9._-]{1,100}", origin["lineage_id"])), "explicit supported lineage_origin required")
    need(spec.get("exposed") == [] and spec.get("required_ancestry") == [] and spec.get("exposed_seed_evidence", []) == [],
         "fresh origin cannot relabel historical ancestry; explicit empty prior model-training exposure only")
    receipt, receipt_pin = pinned(origin["receipt"], "receipt")
    need(receipt.get("format") == "ach-fresh-lineage-origin-receipt" and receipt.get("schema_version") == 1
         and receipt.get("mode") == FRESH_ORIGIN_KIND and receipt.get("lineage_id") == origin["lineage_id"], "receipt identity/schema mismatch")
    contract, contract_pin = pinned(receipt["contract"], "contract")
    need(contract.get("format") == "ach-fresh-lineage-origin-contract" and contract.get("schema_version") == 1
         and contract.get("mode") == FRESH_ORIGIN_KIND and contract.get("lineage_id") == origin["lineage_id"], "contract identity/schema mismatch")
    for key, expected in (("max_processes", 2), ("max_parallel", 1), ("max_world_calls", 0), ("max_optimizer_updates", 0), ("retries", 0)):
        need(type(contract.get(key)) is int and contract[key] == expected, "invalid origin contract cap: " + key)
    for key, maximum in (("per_process_seconds", 60), ("total_wall_seconds", 150), ("max_output_bytes", 16 << 20)):
        need(_int(contract.get(key), 1, maximum), "unbounded origin contract: " + key)
    need(_int(contract.get("min_free_bytes"), 20 << 30, 2**64 - 1), "origin free-space floor missing")
    proposal, proposal_pin = pinned(receipt["input_proposal"], "input proposal")
    # These explicitly named LIVE Rust API paths were analysis context at
    # launch. The actual producer code is the independently frozen build
    # source closure below. Contract/proposal hashes retain the context facts;
    # later workspace edits do not retroactively change a completed origin.
    context_paths = {str((HERE.parent / name).absolute()).replace("\\", "/").lower() for name in (
        "crates/ach-train/src/main.rs", "crates/ach-train/src/gradient_training.rs",
        "crates/ach-train/src/gradient_training/pipeline.rs", "crates/ach-train/src/lib.rs",
        "crates/ach-core/src/platoon_policy.rs", "crates/ach-minibar/src/runner.rs")}
    context = proposal.get("source_api_pins", [])
    need(isinstance(context, list), "source API context must be an explicit list")
    context_keys = set()
    for entry in context:
        need(isinstance(entry, dict) and set(entry) == {"path", "sha256"}
             and isinstance(entry["path"], str) and Path(entry["path"]).is_absolute() and _hex64(entry["sha256"]),
             "invalid at-launch source API metadata pin")
        key = str(Path(entry["path"]).absolute()).replace("\\", "/").lower()
        need(key in context_paths, "source API context cannot exempt executable or consumed inputs")
        context_keys.add((key, entry["sha256"]))
    need(len(context) == 6 and {key for key, digest in context_keys} == context_paths,
         "source API context requires exactly six distinct allowed paths")
    need(receipt.get("source_api_metadata", context) == context, "recorded source API context differs from proposal")
    def audit_contract_inputs(value):
        for entry in value["pins"]:
            key = str(Path(entry["path"]).absolute()).replace("\\", "/").lower()
            if (key, entry["sha256"]) not in context_keys:
                pinned(entry, "contract input", document=False)
    audit_contract_inputs(contract)
    index, index_pin = pinned(receipt["input_index"], "input index")
    for name, digest in index.items():
        need(_safe_relative(name), "unsafe proposal input index path")
        pinned({"path": str(Path(index_pin["resolved"]).parent / name), "sha256": digest}, "indexed input", document=False)
    build, build_pin = pinned(receipt["build_receipt"], "build receipt")
    _, executable_pin = pinned(receipt["executable"], "executable", document=False, executable=True)
    config, config_pin = pinned(receipt["config"], "initialize config")
    job, job_pin = pinned(receipt["job"], "initialize job")
    need(same_pin(executable_pin, build["artifacts"]["ach-train.exe"]), "origin executable differs from producer build receipt")
    need(isinstance(build.get("build_identity"), dict) and set(build["build_identity"]) == set(BUILD_IDENTITY_KEYS)
         and all(isinstance(v, str) and v for v in build["build_identity"].values()), "missing actual producer build identity")
    consumer, consumer_pin = pinned(spec["consumer_build_receipt"], "consumer build receipt")
    need(same_pin(spec["trainer"], consumer["artifacts"]["ach-train.exe"])
         and consumer["build_identity"] == spec["expected_build_identity"], "consumer trainer/build identity differs from its own receipt")
    for name, pin in (("config", config_pin), ("job", job_pin), ("executable", executable_pin), ("build_receipt", build_pin)):
        need(same_pin(pin, proposal["inputs"][name]), "origin input differs from the pre-command proposal: " + name)
    for entry in proposal["metadata_inputs_NOT_LEARNING_EXPOSURE"]:
        pinned({k: entry[k] for k in ("path", "sha256")}, "metadata input", document=False)
    sources = build["sources"]
    need(receipt["source_closure"] == sources and bool(sources), "source closure differs from the actual build receipt")
    policy_source = None
    for entry in sources:
        pinned({k: entry[k] for k in ("path", "sha256")}, "build source", document=False)
        if entry["original_path"].replace("\\", "/").endswith("/crates/ach-core/src/platoon_policy.rs"):
            policy_source = Path(entry["path"]).read_text(encoding="utf-8")
    need(policy_source is not None, "actual built policy schema source missing")
    def names(constant):
        body = re.search(r"pub const " + constant + r": \[&str; \d+\] = \[(.*?)\];", policy_source, re.S)
        need(body is not None, "unsupported built policy schema: " + constant)
        return re.findall(r'"([^"\\]+)"', body[1])
    legacy_names = names("INPUT_NAMES")
    v3_names = legacy_names + names("EXTRA_INPUT_NAMES_V2") + names("EXTRA_INPUT_NAMES_V3")
    actions = names("ACTION_NAMES")
    need(len(legacy_names) == 43 and len(v3_names) == 76 and len(actions) == 4, "unsupported origin feature schema")
    need('pub const FEATURE_SCHEMA: &str = "ach-platoon-features-v1";' in policy_source
         and 'pub const FEATURE_SCHEMA_V3: &str = "ach-platoon-features-v3";' in policy_source, "unsupported producer feature schema version")
    consumer_policy_source = None
    for entry in consumer["sources"]:
        pinned({k: entry[k] for k in ("path", "sha256")}, "consumer build source", document=False)
        if entry["original_path"].replace("\\", "/").endswith("/crates/ach-core/src/platoon_policy.rs"):
            consumer_policy_source = Path(entry["path"]).read_text(encoding="utf-8")
    need(consumer_policy_source is not None, "consumer built policy schema source missing")
    producer_policy_source = policy_source
    policy_source = consumer_policy_source
    need(names("INPUT_NAMES") + names("EXTRA_INPUT_NAMES_V2") + names("EXTRA_INPUT_NAMES_V3") == v3_names
         and names("ACTION_NAMES") == actions
         and 'pub const FEATURE_SCHEMA_V3: &str = "ach-platoon-features-v3";' in policy_source,
         "consumer ordered feature/action schema differs from the generated actor")
    policy_source = producer_policy_source
    need(set(job) == {"schema_version", "operation", "config"} and job["schema_version"] == 1
         and job["operation"] == "initialize" and _path_identity(job["config"]) == _path_identity(config_pin["path"]), "not the exact initialize job/config")
    need(config.get("initial_policy") is None and config.get("algorithm") == "ppo"
         and config.get("actor_advantage_baseline", "gae") == "gae"
         and config.get("actor_advantage_normalization", "standardize") == "standardize"
         and _int(config.get("seed"), 0, 2**64 - 1), "initializer must use the actual random PPO/GAE branch without parent model")
    checkpoint, checkpoint_pin = pinned(receipt["init_outputs"]["checkpoint"], "initialize checkpoint")
    actor, actor_pin = pinned(receipt["init_outputs"]["actor"], "initialize actor")
    result, result_pin = pinned(receipt["init_outputs"]["result"], "initialize commit result")
    upgraded, upgraded_pin = pinned(receipt["upgraded_actor"], "upgraded actor")
    need(same_pin(upgraded_pin, spec["initial_policy"]), "initial_policy is not the actual upgraded actor")
    need(result["operation"] == "initialize" and result["schema_version"] == 1 and result["model_version"] == 0
         and result["build_identity"] == build["build_identity"] and result["checkpoint_sha256"] == checkpoint_pin["sha256"]
         and result["actor_sha256"] == actor_pin["sha256"], "initialize commit hashes/build mismatch")
    need(checkpoint["schema_version"] == 1 and checkpoint["model_version"] == 0
         and checkpoint["parent_snapshot_sha256"] is None and checkpoint["used_job_ids"] == [], "parent or used jobs in origin checkpoint")
    state = checkpoint["state"]
    need(state["schema_version"] == 1 and state["build_identity"] == build["build_identity"]
         and all(type(state[k]) is int and state[k] == 0 for k in ("completed_iterations", "completed_episodes", "native_ticks", "best_iteration"))
         and state["baselines"] == [] and state["imitation_examples"] == [] and state.get("initial_reference") is None,
         "origin has nonzero training/evaluation work")
    need(all(_number(state.get(key)) and state[key] == 0 for key in
             ("best_development_score", "best_train_rollout_score_before_update"))
         and state.get("best_train_rollout_behavior") == "greedy", "origin has non-initial evaluation scores/behavior")
    def canonical_config(value):
        value = {**CONFIG_WIRE_DEFAULTS, "initial_policy": None, **value}
        for key in ("train", "development"):
            value[key] = [_path_identity(p, Path(config_pin["resolved"]).parent) for p in value[key]]
        value["scenario_seed_overrides"] = sorted((_path_identity(p, Path(config_pin["resolved"]).parent), seeds)
                                                  for p, seeds in value["scenario_seed_overrides"].items())
        return value
    need(_config_material_equal(canonical_config(config), canonical_config(state["config"])), "origin resolved configuration differs from actual initialize input")
    wanted_inputs = expected_bundle_inputs(config, Path(config_pin["resolved"]).parent)
    def inventory(items):
        return sorted((p["role"], _path_identity(p["path"]), p["sha256"]) for p in items)
    need(inventory(state["bundle_inputs"]) == inventory(wanted_inputs), "origin metadata input closure differs from actual initialize input")
    need(_hex64(state["input_fingerprint"]) and state["input_fingerprint"] == result["input_fingerprint"], "origin input fingerprint commit mismatch")
    need(not policy_problems(actor, "origin actor") and not policy_problems(upgraded, "upgraded actor")
         and not policy_problems(state["critic"], "origin critic"), "invalid origin actor/critic shape")
    need(_same_policy(state["actor"], actor) and _same_policy(state["best_actor"], actor), "initialize actor substitution")
    need(actor["feature_schema"] == "ach-platoon-features-v1" and actor["input_names"] == legacy_names
         and actor["action_names"] == actions and actor["hidden"] == config["hidden"], "initializer actor differs from actual legacy schema")
    critic = state["critic"]
    need(critic["input_names"] == legacy_names and critic["action_names"] == ["value"]
         and critic["hidden"] == actor["hidden"] and critic["feature_schema"] == actor["feature_schema"], "invalid initialized critic schema")
    for key, model in (("actor_optimizer", actor), ("critic_optimizer", critic)):
        need(not _adam_problems("origin." + key, state[key], len(model["parameters"])), "nonzero or invalid origin Adam state: " + key)
    need(isinstance(state["rng"], dict) and set(state["rng"]) == {"state"} and _int(state["rng"]["state"], 1, 2**64 - 1), "invalid origin RNG")
    need(upgraded["feature_schema"] == "ach-platoon-features-v3" and upgraded["input_names"] == v3_names
         and upgraded["action_names"] == actions and upgraded["hidden"] == actor["hidden"], "upgraded actor schema mismatch")
    # Check only Rust upgrade's copy/padding transformation, never reproduce RNG or Xavier math.
    rows = actor["hidden"] or len(actions)
    old_stride, new_stride = len(legacy_names) + 1, len(v3_names) + 1
    for row in range(rows):
        old = actor["parameters"][row * old_stride:(row + 1) * old_stride]
        new = upgraded["parameters"][row * new_stride:(row + 1) * new_stride]
        need(all(_f32(a) == _f32(b) for a, b in zip(old, new)) and all(v == 0 for v in new[old_stride:]), "upgraded actor coefficients do not derive from initializer")
    need([_f32(v) for v in actor["parameters"][rows * old_stride:]] == [_f32(v) for v in upgraded["parameters"][rows * new_stride:]], "upgraded output rows were substituted")
    process_records = receipt["process_records"]
    need([r["operation"] for r in process_records] == ["initialize", "upgrade_v3"], "exactly two ordered origin processes required")
    expected_argv = [[executable_pin["path"], "--pipeline-job", job_pin["path"], "--out", str(Path(checkpoint_pin["path"]).parent)],
                     [executable_pin["path"], "--upgrade-platoon-policy", actor_pin["path"], "--out", upgraded_pin["path"], "--feature-schema", "v3"]]
    need([r["argv"] for r in process_records] == expected_argv, "origin command/source/output binding mismatch")
    need(contract["operations"] == [{"operation": r["operation"], "argv": r["argv"]} for r in process_records], "contract commands differ from actual origin processes")
    def charges(entry, owner_contract):
        _, pin = pinned(entry, "attempt ledger", document=False)
        need(_path_identity(owner_contract["attempts_path"]) == _path_identity(pin["path"]), "origin ledger is not the registered path")
        return [_strict_json(line.encode("utf-8"), "origin ledger") for line in Path(pin["resolved"]).read_text(encoding="utf-8").splitlines()]
    attempts = charges(receipt["attempts"], contract)
    process_contracts = [(contract, contract_pin)] * 2
    if "continuation_contract" in receipt:
        continuation, continuation_pin = pinned(receipt["continuation_contract"], "upgrade-only continuation")
        need(continuation.get("format") == "ach-fresh-lineage-origin-upgrade-contract" and continuation.get("schema_version") == 1
             and continuation.get("mode") == FRESH_ORIGIN_KIND and continuation.get("lineage_id") == origin["lineage_id"]
             and continuation.get("parent_retired_no_retry") is True and continuation.get("combined_actual_process_limit") == 2,
             "unsupported origin continuation or parent not retired")
        for key, expected in (("max_processes", 1), ("max_parallel", 1), ("max_world_calls", 0), ("max_optimizer_updates", 0), ("retries", 0)):
            need(type(continuation.get(key)) is int and continuation[key] == expected, "invalid continuation cap: " + key)
        need(_int(continuation.get("per_process_seconds"), 1, 60) and _int(continuation.get("total_wall_seconds"), 1, 90)
             and _int(continuation.get("max_output_bytes"), 1, 16 << 20)
             and _int(continuation.get("min_free_bytes"), 20 << 30, 2**64 - 1), "unbounded continuation")
        audit_contract_inputs(continuation)
        for key, expected in (("parent_contract", receipt["contract"]), ("parent_attempts", receipt["attempts"]),
                              ("committed_actor", receipt["init_outputs"]["actor"]), ("retained_failure", receipt["retained_failure"]),
                              ("old_controller", receipt["old_controller"])):
            need(same_pin(continuation[key], expected), "continuation parent/source binding mismatch: " + key)
        pinned(receipt["retained_failure"], "preserved original observer failure")
        pinned(receipt["old_controller"], "original controller", document=False)
        pinned(receipt["continuation_controller"], "continuation controller", document=False)
        need(continuation["operations"] == [contract["operations"][1]], "continuation is not the one exact remaining upgrade")
        remaining = charges(receipt["continuation_attempts"], continuation)
        need(len(attempts) == 1 and len(remaining) == 1, "continuation must preserve one original and one remaining permanent charge")
        attempts += remaining
        process_contracts[1] = (continuation, continuation_pin)
    need(len(attempts) == 2, "two permanent prelaunch charges required")
    for record, charge, (process_contract, process_contract_pin) in zip(process_records, attempts, process_contracts):
        need(same_pin(record.get("contract", process_contract_pin), process_contract_pin), "process is bound to the wrong origin contract")
        prelaunch, _ = pinned(record["prelaunch"], "prelaunch")
        owned, _ = pinned(record["owned"], "owned process")
        process, _ = pinned(record["process"], "process exit")
        for key in ("stdout", "stderr"):
            pinned(record[key], "process " + key, document=False)
        need(prelaunch == charge and charge["operation"] == record["operation"] and charge["argv"] == record["argv"]
             and charge["contract_sha256"] == process_contract_pin["sha256"] and charge["before_launch"] is True,
             "prelaunch ledger/contract mismatch")
        need(all(type(charge.get(key)) is int and charge[key] == expected for key, expected in
                 (("charged_processes", 1), ("charged_world_calls", 0), ("charged_optimizer_updates", 0)))
             and charge.get("failure_does_not_refund") is True, "origin operation was not permanently charged")
        need(_int(owned["pid"], 1, 2**63 - 1) and _int(owned["owner_pid"], 1, 2**63 - 1)
             and owned["owner_pid"] == charge["owner_pid"] and _number(owned["launched_epoch"])
             and owned["operation"] == record["operation"] and owned["argv"] == record["argv"]
             and owned["contract_sha256"] == process_contract_pin["sha256"], "missing root-owned process identity")
        need(process["status"] == "exited" and type(process["returncode"]) is int and process["returncode"] == 0
             and _number(process["elapsed"]) and 0 <= process["elapsed"] <= process_contract["per_process_seconds"]
             and _int(process.get("bytes_written"), 0, process_contract["max_output_bytes"]), "origin command did not exit successfully within bounds")
    return {"manifests": [], "seed_evidence": [], "seeds": [], "output_sha256": [], "required_ancestry": [],
            "origin": {"kind": origin["kind"], "lineage_id": origin["lineage_id"], "receipt": receipt_pin,
                       "evidence_pins": [pins[key] for key in sorted(pins)], "prior_model_training_exposure": "empty",
                       "producer_build_identity": build["build_identity"], "consumer_build_identity": consumer["build_identity"],
                       "consumer_build_receipt": consumer_pin,
                       "recorded_current_api_metadata": context,
                       "current_api_metadata_scope": "non-authoritative at-launch analysis context; current bytes are not producer code continuity",
                       "global_historical_exposure_completeness": "UNKNOWN",
                       "authority": "root-owned session contract/process chain; hashes are not process authentication"}}

def validate_spec(spec):
    """Read-only. Returns (resolved, problems); every missing or invalid prerequisite is named."""
    problems = []
    allowed = {"format", "schema_version", "label", "trainer", "forbidden_trainer_sha256", "expected_build_identity",
               "initial_policy", "generator", "panels", "exposed", "required_ancestry", "exposed_seed_evidence",
               "template_config", "training"}
    if (not isinstance(spec, dict) or spec.get("format") != SPEC_FORMAT or type(spec.get("schema_version")) is not int
            or spec["schema_version"] not in (SPEC_VERSION, FRESH_SPEC_VERSION)):
        return None, [f"spec must be a {SPEC_FORMAT} schema 2 (inherited) or 3 (explicit fresh origin) object"]
    fresh = spec["schema_version"] == FRESH_SPEC_VERSION
    if fresh:
        allowed.update(("lineage_origin", "consumer_build_receipt"))
    problems += [f"unknown spec field {k}" for k in sorted(set(spec) - allowed)]
    for key in spec:
        if any(word in key.lower() for word in FORBIDDEN_RESUME_KEYS):
            problems.append(f"{key}: resuming or forking an old checkpoint is forbidden; initialization is fresh")
    resolved = {"trainer": _pin_entry(spec.get("trainer"), "trainer", problems, executable=True)}
    policy, resolved["initial_policy"] = _pinned_json(spec.get("initial_policy"), "initial_policy", problems)
    template, resolved["template_config"] = _pinned_json(spec.get("template_config"), "template_config", problems)
    if not (isinstance(spec.get("label"), str) and spec["label"].strip()):
        problems.append("label is required")
    forbidden = spec.get("forbidden_trainer_sha256")
    if not (isinstance(forbidden, list) and forbidden and all(_hex64(v) for v in forbidden)):
        problems.append("forbidden_trainer_sha256 must list the old trainer hash(es)")
    elif resolved["trainer"] and resolved["trainer"]["sha256"] in forbidden:
        problems.append("the trainer is an old frozen build; an explicit NEW frozen trainer with the rms_scale option is required")
    identity = spec.get("expected_build_identity")
    if not (isinstance(identity, dict) and set(identity) == set(BUILD_IDENTITY_KEYS)
            and all(isinstance(v, str) and v for v in identity.values())):
        problems.append(f"expected_build_identity must be the frozen build's identity object with {list(BUILD_IDENTITY_KEYS)} "
                        "(from root's build receipt; the fingerprints identify sources, not the binary bytes)")
    resolved["expected_build_identity"] = identity
    generator = spec.get("generator") if isinstance(spec.get("generator"), dict) else {}
    problems += [f"unknown generator field {k}" for k in sorted(set(generator) - {"catalog", "pools", "sampling", "pins"})]
    resolved["catalog"] = _pin_entry(generator.get("catalog"), "generator.catalog", problems)
    resolved["pools"] = _pin_entry(generator.get("pools"), "generator.pools", problems)
    validate_sampling(generator.get("sampling"), problems)
    pins = generator.get("pins")
    resolved["generator_pins"] = {}
    if not (isinstance(pins, dict) and set(pins) == set(GENERATOR_PIN_KEYS)):
        problems.append(f"generator.pins must pin exactly {list(GENERATOR_PIN_KEYS)} (the generator's dependency closure)")
    else:
        for key in GENERATOR_PIN_KEYS:
            resolved["generator_pins"][key] = _pin_entry(pins[key], f"generator.pins.{key}", problems)
    panels = spec.get("panels") if isinstance(spec.get("panels"), dict) else {}
    if set(panels) != set(PANELS):
        problems.append(f"panels must be exactly {list(PANELS)}")
    seeds = []
    for name in PANELS:
        panel = panels.get(name)
        if not (isinstance(panel, dict) and set(panel) == {"seed", "cases"} and _int(panel["seed"], 0, 2**64 - 1)
                and _int(panel["cases"], 1, 5000)):
            problems.append(f"panels.{name} needs integer seed and a case count of 1..5000")
        else:
            seeds.append(panel["seed"])
    if len(seeds) == 3 and len(set(seeds)) != 3:
        problems.append("panel generator seeds must be distinct")
    resolved["exposure"] = fresh_origin_inventory(spec, problems) if fresh else exposure_inventory(spec, problems)
    validate_training(spec.get("training"), problems)
    if template is not None:
        problems += template_problems(template)
    resolved["template"] = template
    if policy is not None:
        found = policy_problems(policy, "initial_policy")
        problems += found
        training = spec.get("training")
        if not found and isinstance(training, dict) and _int(training.get("hidden"), 0, MAX_ABLATION_HIDDEN) \
                and policy["hidden"] != training["hidden"]:
            problems.append("initial_policy.hidden differs from training.hidden; the trainer refuses a mismatched actor")
    resolved["policy"] = policy
    return resolved, problems


# --------------------------------------------------------------------------------- config construction

def normalize_lexical(text):
    """Mirror of the trainer's `normalize_lexical`: drop '.' and pop one component for '..' (never above the start)."""
    parts = []
    for part in PurePosixPath(str(text).replace("\\", "/")).parts:
        if part == ".":
            continue
        if part == "..":
            if parts:
                parts.pop()
            continue
        parts.append(part)
    return "/".join(parts)


def validate_trainer_config(config, label="config"):
    """Pure mirror of `GradientTrainingConfig::validate_shape` for the ablation's supported (PPO, initial_reference)
    shape, plus exhaustive scenario-seed-override coverage under the trainer's own path normalization."""
    problems = retained_config_problems(config, label)
    unknown = sorted(set(config) - set(RUST_TRAINER_CONFIG_KEYS))
    excluded = sorted(set(config) & OUTSIDE_ABLATION_KEYS)
    if unknown:
        problems.append(f"{label}: keys the trainer rejects: {unknown}")
    if excluded:
        problems.append(f"{label}: keys outside the matched ablation contract: {excluded}")
    if config.get("schema_version") != 1:
        problems.append(f"{label}: unsupported gradient training config schema")
    if config.get("actor_advantage_baseline") == "initial_reference" and not (
            config.get("algorithm") == "ppo" and config.get("gamma") == 1.0 and config.get("gae_lambda") == 1.0
            and config.get("initial_policy")):
        problems.append(f"{label}: initial_reference needs PPO, gamma=1, gae_lambda=1 and an explicit initial_policy")
    if config.get("actor_advantage_normalization") == "rms_scale" and config.get("actor_advantage_baseline") != "initial_reference":
        problems.append(f"{label}: rms_scale is defined only for initial_reference credit")
    train, development = config.get("train"), config.get("development")
    if not (isinstance(train, list) and train and isinstance(development, list) and development):
        problems.append(f"{label}: train and development each need at least one scenario")
        return problems
    for key in ("seeds", "development_seeds"):
        values = config.get(key)
        if not (isinstance(values, list) and values and all(_int(v, 0, 2**64 - 1) for v in values) and len(set(values)) == len(values)):
            problems.append(f"{label}: {key} must be a nonempty list of unique integer seeds (the trainer rejects an empty list "
                            "before it considers per-scenario overrides)")
    train_set, dev_set = [normalize_lexical(p) for p in train], [normalize_lexical(p) for p in development]
    if len(set(train_set)) != len(train_set) or len(set(dev_set)) != len(dev_set):
        problems.append(f"{label}: duplicate train or development scenario path after normalization")
    if set(train_set) & set(dev_set):
        problems.append(f"{label}: train and development scenarios overlap")
    overrides = config.get("scenario_seed_overrides")
    if not isinstance(overrides, dict):
        problems.append(f"{label}: scenario_seed_overrides is required (one exact seed per scenario)")
        return problems
    keys = [normalize_lexical(k) for k in overrides]
    if len(set(keys)) != len(keys):
        problems.append(f"{label}: duplicate normalized scenario seed override path")
    covered = set(keys)
    for path in sorted(set(train_set) | set(dev_set)):
        if path not in covered:
            problems.append(f"{label}: scenario {path} has no seed override, so the fallback seed list would add episodes")
    for path in sorted(covered - set(train_set) - set(dev_set)):
        problems.append(f"{label}: scenario seed override is outside the configured partitions: {path}")
    for path, values in overrides.items():
        if not (isinstance(values, list) and len(values) == 1 and _int(values[0], 0, 2**64 - 1)):
            problems.append(f"{label}: override for {path} must be exactly one integer seed (one physical episode)")
    for key, ok, bound in (("side", config.get("side") in (0, 1), "0 or 1"),
                           ("workers", _int(config.get("workers"), 1, MAX_WORKERS), f"1..{MAX_WORKERS}"),
                           ("iterations", _int(config.get("iterations"), 1, 100_000), "1..100000"),
                           ("hidden", _int(config.get("hidden"), 0, MAX_ABLATION_HIDDEN), f"0..{MAX_ABLATION_HIDDEN}"),
                           ("epochs", _int(config.get("epochs"), 1, MAX_EPOCHS), f"1..{MAX_EPOCHS}"),
                           ("batch_size", _int(config.get("batch_size"), 1, MAX_BATCH), f"1..{MAX_BATCH}")):
        if not ok:
            problems.append(f"{label}: {key} must be within {bound}")
    for key in ("learning_rate", "critic_learning_rate", "clip"):
        if not (finite_f32(config.get(key)) is not None and 0 < finite_f32(config[key]) <= 1):
            problems.append(f"{label}: {key} must be finite within (0, 1]")
    if not (finite_f32(config.get("entropy")) is not None and 0 <= finite_f32(config["entropy"]) <= 1):
        problems.append(f"{label}: entropy must be finite within [0, 1]")
    for key in ("gamma", "gae_lambda"):
        if not (finite_f32(config.get(key)) is not None and 0 <= finite_f32(config[key]) <= 1):
            problems.append(f"{label}: {key} must be finite within [0, 1]")
    if not (finite_f32(config.get("sampling_temperature")) is not None and finite_f32(config["sampling_temperature"]) > 0):
        problems.append(f"{label}: sampling_temperature must be finite and positive")
    return problems


def _generator():
    spec = importlib.util.spec_from_file_location("prepare_procedural_battles", HERE / "prepare-procedural-battles.py")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def live_generator_hashes(module):
    return {"script": sha256_file(HERE / "prepare-procedural-battles.py"),
            "movement_helper": sha256_file(module.movement.__file__),
            "movement_profiles": sha256_file(module.MOVEMENT_PROFILE)}


def panel_cases(directory, count):
    """First `count` train-partition case files of a generated bundle, in index order, with their own seeds."""
    manifest = json.loads((directory / "manifest.json").read_text(encoding="utf-8"))
    files = sorted(c["file"] for c in manifest["cases"] if c["partition"] == "train")
    if len(files) < count:
        raise AblationRefused([f"bundle {directory.name} has only {len(files)} train cases, {count} requested"])
    rows = []
    for relative in files[:count]:
        case = json.loads((directory / relative).read_text(encoding="utf-8"))
        rows.append({"file": relative, "sha256": sha256_file(directory / relative), "seed": case["seed"]})
    return rows


def bundle_problems(directory, name, resolved, panel_seed):
    """The generator's own record of what it consumed must match the pinned dependency closure and the panel seed."""
    manifest = json.loads((directory / "manifest.json").read_text(encoding="utf-8"))
    source = manifest.get("source_sha256", {})
    pins = resolved["generator_pins"]
    problems = []
    if manifest.get("generator_sha256") != pins["script"]["sha256"]:
        problems.append(f"panel {name}: generator script differs from generator.pins.script")
    for key in ("movement_helper", "movement_profiles"):
        if source.get(key) != pins[key]["sha256"]:
            problems.append(f"panel {name}: {key} differs from generator.pins.{key}")
    for key in ("catalog", "pools"):
        if source.get(key) != resolved[key]["sha256"]:
            problems.append(f"panel {name}: {key} bytes differ from the pinned generator.{key}")
    if manifest.get("settings", {}).get("seed") != panel_seed:
        problems.append(f"panel {name}: generated with a different seed than the spec's {panel_seed}")
    return problems


def build_config(resolved, spec, arm, panels, configs_dir_to_panels):
    template = dict(resolved["template"])
    for drop in ("train", "development", "seeds", "development_seeds", "scenario_seed_overrides", "initial_policy",
                 "actor_advantage_normalization"):
        template.pop(drop, None)
    config = dict(template)
    config.update(FIXED)
    config.update({key: spec["training"][key] for key in TRAINING_KEYS})
    prefix = configs_dir_to_panels
    train, monitor = panels["train"], panels["monitor"]
    config["train"] = [f"{prefix}/train/{row['file']}" for row in train]
    config["development"] = [f"{prefix}/monitor/{row['file']}" for row in monitor]
    # The trainer rejects an empty seed list before it looks at per-scenario overrides. Both arms get the same nonempty,
    # already-vetted fallback; every scenario has an exact one-seed override, so the fallback never adds an episode.
    config["seeds"] = [train[0]["seed"]]
    config["development_seeds"] = [monitor[0]["seed"]]
    config["scenario_seed_overrides"] = {f"{prefix}/train/{row['file']}": [row["seed"]] for row in train}
    config["scenario_seed_overrides"].update({f"{prefix}/monitor/{row['file']}": [row["seed"]] for row in monitor})
    config["initial_policy"] = resolved["initial_policy"]["path"]
    config["actor_advantage_normalization"] = ARMS[arm]
    return config


def differing_keys(a, b):
    return sorted(k for k in set(a) | set(b) if a.get(k) != b.get(k))


# ------------------------------------------------------------------------------------------- prepare / check

def prepare(spec_path, out_dir, *, generator=None):
    """Write a NEW directory. Everything is staged beside it and moved into place only if every check passes."""
    spec_bytes = Path(spec_path).read_bytes()  # read once: the recorded hash and the parsed spec are the same bytes
    spec = _strict_json(spec_bytes, "spec")
    resolved, problems = validate_spec(spec)
    if problems:
        raise AblationRefused(problems)
    out = Path(out_dir)
    if out.exists():
        raise FileExistsError(f"{out} already exists; preparation writes a NEW directory")
    stage = out.with_name(out.name + ".partial")
    if stage.exists():
        raise FileExistsError(f"{stage} is left over from an interrupted preparation; remove it deliberately")
    try:
        manifest = _prepare_into(spec, spec_bytes, spec_path, resolved, stage, generator)
    except BaseException:
        shutil.rmtree(stage, ignore_errors=True)
        raise
    os.replace(stage, out)
    return manifest


def _prepare_into(spec, spec_bytes, spec_path, resolved, out, generator):
    module = None if generator else _generator()
    if module is not None:
        live = live_generator_hashes(module)
        stale = [k for k in GENERATOR_PIN_KEYS if live[k] != resolved["generator_pins"][k]["sha256"]]
        if stale:
            raise AblationRefused([f"the live generator dependency {k} differs from generator.pins.{k}" for k in stale])
    build = generator or module.build
    sampling = dict(spec["generator"]["sampling"])
    # Case counts chosen so the generator's 75% train partition holds at least the wanted number of cases.
    bundles = {}
    out.mkdir(parents=True)
    problems = []
    for name in PANELS:
        wanted = spec["panels"][name]["cases"]
        total = max(4, math.ceil(wanted / 0.75))
        build(out / "panels" / name, Path(resolved["catalog"]["path"]), Path(resolved["pools"]["path"]),
              seed=spec["panels"][name]["seed"], cases=total, **sampling)
        problems += bundle_problems(out / "panels" / name, name, resolved, spec["panels"][name]["seed"])
        bundles[name] = panel_cases(out / "panels" / name, wanted)
    all_hashes = [row["sha256"] for rows in bundles.values() for row in rows]
    all_seeds = [row["seed"] for rows in bundles.values() for row in rows]
    if len(all_hashes) != len(set(all_hashes)):
        problems.append("case files overlap between or within the train, monitor and final panels")
    if len(all_seeds) != len(set(all_seeds)):
        problems.append("case simulator seeds overlap between or within the panels")
    exposure = resolved["exposure"]
    if set(exposure["output_sha256"]) & set(all_hashes) or set(exposure["seeds"]) & set(all_seeds):
        problems.append("a prepared case equals an already-exposed case or seed")
    if problems:
        raise AblationRefused(problems)
    configs = {arm: build_config(resolved, spec, arm, bundles, "../panels") for arm in ARMS}
    if differing_keys(configs["standardize"], configs["rms_scale"]) != ["actor_advantage_normalization"]:
        raise AblationRefused(["the two arm configs must differ only in actor_advantage_normalization"])
    for arm, config in configs.items():
        config_problems = validate_trainer_config(config, f"{arm} config")
        if config_problems:
            raise AblationRefused(config_problems)
    (out / "configs").mkdir()
    hashes = {}
    for arm, config in configs.items():
        data = canonical(config).encode("utf-8")
        (out / "configs" / f"{arm}.json").write_bytes(data)
        hashes[f"configs/{arm}.json"] = sha256_bytes(data)
    inventory = canonical(exposure).encode("utf-8")
    (out / "exposed-inventory.json").write_bytes(inventory)
    (out / "spec.json").write_bytes(spec_bytes)
    # Nothing pinned may have changed while the panels were being generated.
    _, late = validate_spec(spec)
    if late:
        raise AblationRefused([f"a pinned input changed during preparation: {item}" for item in late])
    if sha256_file(spec_path) != sha256_bytes(spec_bytes):
        raise AblationRefused(["the spec file changed during preparation"])
    train_pairs, dev_pairs = len(bundles["train"]), len(bundles["monitor"])
    iterations = spec["training"]["iterations"]
    manifest = {
        "format": MANIFEST_FORMAT, "schema_version": spec["schema_version"], "label": spec["label"],
        "spec_sha256": sha256_bytes(spec_bytes), "spec_copy": "spec.json",
        "preparation_ready": True, "launch_ready": False, "launch_blockers": list(LAUNCH_BLOCKERS),
        "trainer": resolved["trainer"], "expected_build_identity": resolved["expected_build_identity"],
        "initial_policy": resolved["initial_policy"],
        "initial_policy_summary": {"hidden": resolved["policy"]["hidden"], "parameters": len(resolved["policy"]["parameters"]),
                                   "feature_schema": resolved["policy"]["feature_schema"]},
        "template_config": resolved["template_config"], "catalog": resolved["catalog"], "pools": resolved["pools"],
        "generator_pins": resolved["generator_pins"],
        "exposure": {"inventory": "exposed-inventory.json", "inventory_sha256": sha256_bytes(inventory),
                     "manifests": [{k: m[k] for k in ("path", "sha256", "ancestry", "cases")} for m in exposure["manifests"]],
                     "seed_evidence": [{k: m[k] for k in ("path", "sha256")} for m in exposure["seed_evidence"]],
                     "exposed_seed_count": len(exposure["seeds"]), "required_ancestry": exposure["required_ancestry"]},
        "panels": {name: {"seed": spec["panels"][name]["seed"], "cases_used": bundles[name],
                          "bundle_manifest_sha256": sha256_file(out / "panels" / name / "manifest.json"),
                          "unused_train_cases_in_bundle_are_not_referenced": True} for name in PANELS},
        "configs": hashes, "differing_config_keys": ["actor_advantage_normalization"],
        "config_checks": {"seed_overrides_cover_every_scenario": True, "fallback_seed_lists_nonempty": True,
                          "fallback_seeds": {"seeds": configs["standardize"]["seeds"],
                                             "development_seeds": configs["standardize"]["development_seeds"]}},
        "budget": budget(train_pairs, dev_pairs, len(bundles["final"]), iterations),
        "expected_report_fields": {"initial_reference_episodes": train_pairs,
                                   "completed_episodes_after_startup_per_arm": dev_pairs + 2 * train_pairs},
        "matched_initialization": {
            "claim": "Both arms start from identical initial actor bytes, the same `seed`, `hidden` and optimizer constants; "
                     "the trainer builds the critic, Adam state and sampler RNG deterministically from them.",
            "proof": "PENDING COUNTED STARTUP",
            "reason": LAUNCH_BLOCKERS[0],
            "after_unblocking": "python tools/prepare_credit_ablation.py verify-initial --standardize-initial SNAPSHOT_A "
                                "--rms-initial SNAPSHOT_B --manifest ablation-manifest.json (immutable snapshot files only)"},
        "constraints": {"resume_or_fork_of_old_checkpoints": "forbidden", "pipeline_mode": "unsupported (refused by the fused pipeline)",
                        "mutable_cargo_executables": "refused (resolved path)", "trainer_must_be_new_frozen_build": True},
        "commands_for_root": [
            f"{resolved['trainer']['resolved']} --gradient-config configs/standardize.json --out NEW_OUT_STANDARDIZE",
            f"{resolved['trainer']['resolved']} --gradient-config configs/rms_scale.json --out NEW_OUT_RMS"],
        "commands_note": "CLI flags match crates/ach-train/src/main.rs; root re-hashes the pinned trainer, model and configs immediately "
                         "before launch. No command here is authorized to run.",
        "not_claimed": "no training benefit; the ablation tests a numeric mechanism; nothing here is launch-ready"}
    if spec["schema_version"] == FRESH_SPEC_VERSION:
        manifest["lineage_origin"] = exposure["origin"]
        manifest["exposure"]["scope"] = "new model-training lineage only; global historical completeness UNKNOWN"
    (out / "ablation-manifest.json").write_bytes(canonical(manifest).encode("utf-8"))
    return manifest


def check(spec_path):
    """Read-only. Never writes, never runs the generator. 'preparation_ready' is NOT 'launch ready'."""
    try:
        spec = _strict_json(Path(spec_path).read_bytes(), "spec")
    except (OSError, ValueError) as error:
        return {"preparation_ready": False, "launch_ready": False, "missing": [f"spec unreadable: {error}"]}
    resolved, problems = validate_spec(spec)
    report = {"preparation_ready": not problems, "launch_ready": False, "missing": problems,
              "launch_blockers": list(LAUNCH_BLOCKERS)}
    if not problems:
        panels = spec["panels"]
        report["budget"] = budget(panels["train"]["cases"], panels["monitor"]["cases"], panels["final"]["cases"],
                                  spec["training"]["iterations"])
    return report


# ------------------------------------------------------------------------------------------ verify-initial

def _adam_problems(label, adam, parameter_count):
    if not (isinstance(adam, dict) and set(adam) == {"first_moment", "second_moment", "step"}):
        return [f"{label}: must be an Adam state with first_moment, second_moment and step"]
    problems = []
    if adam["step"] != 0 or type(adam["step"]) is not int:
        problems.append(f"{label}: step is {adam['step']!r}; a fresh initial state has step 0 (a forked state is not initialization)")
    for key in ("first_moment", "second_moment"):
        values = adam[key]
        if not (isinstance(values, list) and len(values) == parameter_count and all(_number(v) for v in values)):
            problems.append(f"{label}: {key} must hold {parameter_count} finite numbers")
        elif any(v != 0 for v in values):
            problems.append(f"{label}: {key} is not all zero")
    return problems


def _same_policy(a, b):
    return all(a[k] == b[k] for k in POLICY_KEYS if k != "parameters") and len(a["parameters"]) == len(b["parameters"]) \
        and all(_f32(x) == _f32(y) for x, y in zip(a["parameters"], b["parameters"]))


def _windows_namespace_path(value):
    """Equivalent Win32/verbatim DOS or UNC spelling after physical resolution.

    Do not strip arbitrary device namespaces or rewrite stored receipt material.
    """
    if value[:8].lower() == "\\\\?\\unc\\":
        return "\\\\" + value[8:]
    if value.startswith("\\\\?\\") and len(value) >= 7 and value[4].isalpha() and value[5:7] == ":\\":
        return value[4:]
    return value


def _path_identity(path, parent=None):
    value = Path(path)
    resolved = str((value if value.is_absolute() or parent is None else Path(parent) / value).resolve())
    return os.path.normcase(_windows_namespace_path(resolved) if os.name == "nt" else resolved)


def _config_material_equal(a, b):
    """Typed f32 equivalence only; all non-f32 config fields remain exact.

    Direct serde f32 serialization uses shortest round-tripping text, whereas
    serde_json::to_value(checkpoint) widens f32 before writing its JSON wrapper.
    Neither this comparison nor path identity is used as a hash preimage.
    """
    if not isinstance(a, dict) or not isinstance(b, dict) or set(a) != set(b):
        return False
    return all((finite_f32(a[key]) is not None and finite_f32(b[key]) is not None
                and _f32(a[key]) == _f32(b[key])) if key in CONFIG_F32_FIELDS else a[key] == b[key] for key in a)


def expected_bundle_inputs(config, config_dir):
    """Mirror ordinary batch add_bundle_inputs/gradient_bundle_inputs, including external map/catalog bytes."""
    def resolve(path, parent):
        value = Path(path)
        return (value if value.is_absolute() else parent / value).resolve()
    inputs = []
    def add(role, path):
        inputs.append({"role": role, "path": str(path), "sha256": sha256_file(path)})
    for role in ("train", "development"):
        for path in config[role]:
            path = resolve(path, Path(config_dir))
            add(f"{role}_scenario", path)
            document = _strict_json(path.read_bytes(), str(path))
            for key in ("map", "catalog"):
                if document.get(f"{key}_path") is not None:
                    add(f"{role}_{key}", resolve(document[f"{key}_path"], path.parent))
    if config.get("initial_policy") is not None:
        add("initial_policy", resolve(config["initial_policy"], Path(config_dir)))
    return inputs


def _record_problems(label, record, arm, manifest, policy, base):
    problems = [f"{label}: missing or null required field {k}" for k in INITIAL_KEYS if record.get(k) is None]
    if problems:
        return problems
    if record["schema_version"] != CHECKPOINT_VERSION or type(record["schema_version"]) is not int:
        problems.append(f"{label}: unsupported checkpoint schema")
    if record["build_identity"] != manifest.get("expected_build_identity"):
        problems.append(f"{label}: build_identity differs from the manifest's expected frozen build")
    if type(record["completed_iterations"]) is not int or record["completed_iterations"] != 0:
        problems.append(f"{label}: verify-initial applies to an iteration-0 record only")
    expected = manifest["expected_report_fields"]["completed_episodes_after_startup_per_arm"]
    if record["completed_episodes"] != expected or type(record["completed_episodes"]) is not int:
        problems.append(f"{label}: completed_episodes is {record['completed_episodes']!r}, the startup plan is {expected}")
    for key in ("actor", "critic"):
        found = policy_problems(record[key], f"{label}.{key}")
        problems += found
    if problems:
        return problems
    if not _same_policy(record["actor"], policy):
        problems.append(f"{label}: actor is not the pinned initial policy")
    if record["best_actor"] != record["actor"] or not _int(record["best_iteration"], 0, 0):
        problems.append(f"{label}: best actor/iteration is not the complete startup state")
    if record["best_train_rollout_behavior"] != "greedy":
        problems.append(f"{label}: fresh startup best_train_rollout_behavior must be greedy")
    if record["critic"]["action_names"] != ["value"] or any(record["critic"][key] != record["actor"][key]
            for key in ("schema_version", "feature_schema", "input_names", "hidden")):
        problems.append(f"{label}: critic does not match new_critic(actor) feature/input/hidden/value schema")
    if any(not _number(record[key]) for key in ("best_development_score", "best_train_rollout_score_before_update")):
        problems.append(f"{label}: non-finite or invalid startup score")
    if not _int(record["native_ticks"], 0, 2**64 - 1) or record["baselines"] != [] or record["imitation_examples"] != []:
        problems.append(f"{label}: invalid startup accounting or unexpected scripted/imitation work")
    problems += _adam_problems(f"{label}.actor_optimizer", record["actor_optimizer"], len(record["actor"]["parameters"]))
    problems += _adam_problems(f"{label}.critic_optimizer", record["critic_optimizer"], len(record["critic"]["parameters"]))
    rng = record["rng"]
    if not (isinstance(rng, dict) and set(rng) == {"state"} and _int(rng["state"], 0, 2**64 - 1)):
        problems.append(f"{label}: rng must be {{state: u64}}")
    config = record["config"]
    if not isinstance(config, dict) or set(config) - set(TRAINER_CONFIG_KEYS):
        problems.append(f"{label}: config is not a trainer config object")
        return problems
    normalization = config.get("actor_advantage_normalization", "standardize")  # the default is omitted when serialized
    if normalization != ARMS[arm]:
        problems.append(f"{label}: actor_advantage_normalization is {normalization!r}, expected {ARMS[arm]!r} (arms swapped?)")
    inputs = record["bundle_inputs"]
    if not (isinstance(inputs, list) and all(isinstance(i, dict) and {"role", "path", "sha256"} <= set(i) for i in inputs)):
        problems.append(f"{label}: bundle_inputs is malformed")
        return problems
    by_role = {}
    for item in inputs:
        by_role.setdefault(item["role"], set()).add(item["sha256"])
    if by_role.get("initial_policy") != {manifest["initial_policy"]["sha256"]}:
        problems.append(f"{label}: the recorded initial_policy input is not the pinned model")
    for role, panel in (("train_scenario", "train"), ("development_scenario", "monitor")):
        wanted = {row["sha256"] for row in manifest["panels"][panel]["cases_used"]}
        if not wanted <= by_role.get(role, set()):
            problems.append(f"{label}: {role} inputs do not contain every prepared {panel} case")
    if not _hex64(record["input_fingerprint"]):
        problems.append(f"{label}: input_fingerprint must be a SHA256 digest")
    reference = record["initial_reference"]
    expected_rows = manifest["panels"]["train"]["cases_used"]
    reference_keys = {"schema_version", "initial_policy_sha256", "input_fingerprint", "build_identity", "side",
                      "reward_profile", "rows", "rows_sha256", "episodes", "native_ticks"}
    if not isinstance(reference, dict) or set(reference) != reference_keys or not _int(reference.get("schema_version"), 1, 1):
        problems.append(f"{label}: missing complete typed initial-reference state")
    else:
        rows = reference["rows"]
        total_ticks = 0
        if not isinstance(rows, list) or len(rows) != len(expected_rows):
            problems.append(f"{label}: malformed initial-reference rows")
        else:
            row_keys = {"case_index", "scenario_sha256", "seed", "score", "ticks"}
            for index, (row, expected_row) in enumerate(zip(rows, expected_rows)):
                if not isinstance(row, dict) or set(row) != row_keys:
                    problems.append(f"{label}: initial-reference row {index} must have the actual typed row fields")
                    continue
                if not _int(row["case_index"], index, index) or row["scenario_sha256"] != expected_row["sha256"] \
                        or not _int(row["seed"], 0, 2**64 - 1) or row["seed"] != expected_row["seed"]:
                    problems.append(f"{label}: initial-reference row {index} case_index/scenario/seed order differs from prepared pairs")
                scenario = _strict_json((base / "panels" / "train" / expected_row["file"]).read_bytes(), "reference scenario")
                if not _number(row["score"]) or not _int(row["ticks"], 1, scenario["max_ticks"]):
                    problems.append(f"{label}: initial-reference row {index} score/ticks outside actual scenario bounds")
                    continue
                total_ticks += row["ticks"]
                if total_ticks > 2**64 - 1:
                    problems.append(f"{label}: initial-reference native_ticks overflow")
            if reference["native_ticks"] != total_ticks or not _int(reference["native_ticks"], 0, 2**64 - 1) \
                    or not _int(record["native_ticks"], total_ticks, 2**64 - 1):
                problems.append(f"{label}: initial-reference native_ticks sum/checkpoint work accounting mismatch")
        if not _int(reference["episodes"], len(expected_rows), len(expected_rows)) \
                or reference["initial_policy_sha256"] != manifest["initial_policy"]["sha256"] \
                or reference["build_identity"] != record["build_identity"] \
                or reference["input_fingerprint"] != record["input_fingerprint"] \
                or reference["side"] != config.get("side") or type(reference["side"]) is not int \
                or reference["reward_profile"] != "resource_value_v1" or not _hex64(reference["rows_sha256"]):
            problems.append(f"{label}: initial-reference provenance/accounting differs from startup")
    return problems


def snapshot_material_problems(label, wrapper, checkpoint):
    """Hash exact Rust-produced UTF8 material; never reserialize Python f64 rows/configs.

    The root-owned publisher emits these strings from actual serde_json::to_vec
    preimages. Parsed equality binds them to this complete checkpoint, while the
    raw-string hashes bind fingerprint/reference integrity without float-format assumptions.
    """
    problems = []
    material = wrapper.get("fingerprint_material_json")
    if not isinstance(material, str) or not material:
        problems.append(f"{label}: missing exact fingerprint_material_json receipt")
    else:
        value = _strict_json(material.encode("utf-8"), "fingerprint material")
        config = checkpoint.get("config")
        semantic = dict(config, iterations=0) if isinstance(config, dict) else None
        expected = [checkpoint.get("build_identity"), semantic, checkpoint.get("bundle_inputs")]
        bound = (isinstance(value, list) and len(value) == 3 and value[0] == expected[0]
                 and _config_material_equal(value[1], expected[1]) and value[2] == expected[2])
        if not bound or sha256_bytes(material.encode("utf-8")) != checkpoint.get("input_fingerprint"):
            problems.append(f"{label}: input_fingerprint material differs from resolved config/build/input source binding")
    rows_material = wrapper.get("initial_reference_rows_json")
    reference = checkpoint.get("initial_reference")
    if not isinstance(rows_material, str) or not isinstance(reference, dict):
        problems.append(f"{label}: missing exact initial_reference_rows_json receipt")
    else:
        rows = _strict_json(rows_material.encode("utf-8"), "initial-reference rows material")
        if rows != reference.get("rows") or sha256_bytes(rows_material.encode("utf-8")) != reference.get("rows_sha256"):
            problems.append(f"{label}: initial-reference rows_sha256/material integrity mismatch")
    return problems


def _verify_initial(standardize_record, rms_record, manifest_path):
    """Validate two IMMUTABLE iteration-0 snapshot files against the prepared manifest.

    It refuses a directory: the live checkpoint of a running or finished trainer is overwritten after every update and
    is not an initialization record. The wrapper is ACH-1207 schema 1, containing the complete current
    `GradientCheckpoint`, executable byte hash and exact consumed source-config byte hash."""
    problems, bound = [], {}
    manifest_path = Path(manifest_path)
    manifest = _strict_json(manifest_path.read_bytes(), "manifest")
    if not (isinstance(manifest, dict) and manifest.get("format") == MANIFEST_FORMAT
            and type(manifest.get("schema_version")) is int and manifest["schema_version"] in (MANIFEST_VERSION, FRESH_SPEC_VERSION)):
        return {"identical": False, "problems": ["not a credit-ablation manifest of the supported schema"], "bound_to": {}}
    bound["manifest_sha256"] = sha256_file(manifest_path)
    base = manifest_path.parent
    if manifest["schema_version"] == FRESH_SPEC_VERSION:
        source = (base / "spec.json").read_bytes()
        if sha256_bytes(source) != manifest["spec_sha256"]:
            problems.append("fresh origin: consumed schema-3 spec bytes changed")
        else:
            spec = _strict_json(source, "fresh-origin spec")
            resolved, errors = validate_spec(spec)
            problems += errors
            if not errors and (resolved["exposure"]["origin"] != manifest.get("lineage_origin")
                               or resolved["initial_policy"] != manifest["initial_policy"]
                               or resolved["trainer"] != manifest["trainer"]
                               or resolved["expected_build_identity"] != manifest["expected_build_identity"]):
                problems.append("fresh origin: manifest origin/model/build binding differs from consumed spec")
    # Re-hash the prepared bundle closure against generator-recorded output pins, including map/catalog files.
    for panel in PANELS:
        panel_dir = base / "panels" / panel
        bundle_path = panel_dir / "manifest.json"
        if sha256_file(bundle_path) != manifest["panels"][panel]["bundle_manifest_sha256"]:
            problems.append(f"{panel}: prepared generator manifest changed")
            continue
        bundle = _strict_json(bundle_path.read_bytes(), "bundle manifest")
        for name, digest in bundle["outputs"].items():
            if not _safe_relative(name) or sha256_file(panel_dir / name) != digest:
                problems.append(f"{panel}: prepared bundle output missing or changed: {name}")
    policy_path = Path(manifest["initial_policy"]["resolved"])
    if not policy_path.is_file() or sha256_file(policy_path) != manifest["initial_policy"]["sha256"]:
        return {"identical": False, "problems": ["the pinned initial policy is missing or changed"], "bound_to": bound}
    policy = _strict_json(policy_path.read_bytes(), "initial policy")
    records = {}
    for arm, path in (("standardize", standardize_record), ("rms_scale", rms_record)):
        path = Path(path)
        if path.is_dir():
            problems.append(f"{arm}: {path} is a directory. INITIALIZATION PROOF IS BLOCKED: a live trainer directory's "
                            "checkpoint is overwritten as it trains; supply an immutable startup snapshot file instead")
            continue
        try:
            data = path.read_bytes()
            records[arm] = _strict_json(data, str(path))
        except (OSError, ValueError) as error:
            problems.append(f"{arm}: unreadable snapshot ({error})")
            continue
        bound[f"{arm}_record_sha256"] = sha256_bytes(data)
        wrapper = records[arm]
        if not isinstance(wrapper, dict):
            problems.append(f"{arm}: the snapshot is not a JSON object")
            del records[arm]
            continue
        if wrapper.get("format") != "ach-gradient-initial-state" or type(wrapper.get("schema_version")) is not int or wrapper["schema_version"] != 1:
            problems.append(f"{arm}: unsupported immutable snapshot format/schema")
            del records[arm]
            continue
        if wrapper.get("executable_sha256") != manifest["trainer"]["sha256"]:
            problems.append(f"{arm}: snapshot executable differs from the pinned trainer")
        if wrapper.get("config_source_sha256") != manifest["configs"].get(f"configs/{arm}.json"):
            problems.append(f"{arm}: snapshot config source differs from the prepared config bytes")
        records[arm] = wrapper.get("checkpoint")
        if not isinstance(records[arm], dict):
            problems.append(f"{arm}: missing complete checkpoint in immutable snapshot")
            del records[arm]
            continue
        problems += _record_problems(arm, records[arm], arm, manifest, policy, base)
        problems += snapshot_material_problems(arm, wrapper, records[arm])
        expected = base / f"configs/{arm}.json"
        if not expected.is_file() or sha256_file(expected) != manifest["configs"].get(f"configs/{arm}.json"):
            problems.append(f"{arm}: the prepared config is missing or changed")
        else:
            bound[f"{arm}_config_sha256"] = manifest["configs"][f"configs/{arm}.json"]
            prepared = {**CONFIG_WIRE_DEFAULTS, **_strict_json(expected.read_bytes(), "prepared config")}
            actual = {**CONFIG_WIRE_DEFAULTS, **(records[arm].get("config") if isinstance(records[arm].get("config"), dict) else {})}
            def inventory(items):
                return sorted((item["role"], _path_identity(item["path"]), item["sha256"]) for item in items)
            if inventory(records[arm].get("bundle_inputs", [])) != inventory(expected_bundle_inputs(prepared, expected.parent)):
                problems.append(f"{arm}: complete input provenance differs from the pinned scenario/map/catalog/model closure")
            for key in sorted((set(prepared) | set(actual)) - set(PATH_CONFIG_KEYS)):
                want, got = prepared.get(key), actual.get(key)
                default = "standardize" if key == "actor_advantage_normalization" else None
                got = default if (got is None and default) else got
                if _number(want) and _number(got):
                    same = _f32(float(want)) == _f32(float(got)) if not (type(want) is int and type(got) is int) else want == got
                else:
                    same = want == got
                if not same:
                    problems.append(f"{arm}: config {key} is {got!r}, the prepared config has {want!r}")
            def absolute(path):
                return _path_identity(path, expected.parent)
            overrides = actual.get("scenario_seed_overrides", {})
            # Keep multiplicity: two lexical aliases must not collapse and hide
            # an extra or conflicting override after namespace normalization.
            wanted_overrides = sorted((absolute(k), v) for k, v in prepared["scenario_seed_overrides"].items())
            got_overrides = sorted((absolute(k), v) for k, v in overrides.items()) if isinstance(overrides, dict) else []
            if wanted_overrides != got_overrides:
                problems.append(f"{arm}: scenario seed overrides differ from the prepared exact seeds")
            for key in ("train", "development"):
                if not isinstance(actual.get(key), list) or list(map(absolute, actual[key])) != list(map(absolute, prepared[key])):
                    problems.append(f"{arm}: {key} scenario paths differ from the prepared partition")
            if not isinstance(actual.get("initial_policy"), str) or absolute(actual["initial_policy"]) != absolute(prepared["initial_policy"]):
                problems.append(f"{arm}: initial_policy path differs from the pinned model")
    if len(records) == 2:
        a, b = records["standardize"], records["rms_scale"]
        for key in ("actor", "critic", "actor_optimizer", "critic_optimizer", "rng", "build_identity", "bundle_inputs",
                    "best_actor", "best_iteration", "best_development_score", "best_train_rollout_score_before_update",
                    "best_train_rollout_behavior", "native_ticks", "baselines", "imitation_examples"):
            if a.get(key) != b.get(key):
                problems.append(f"initial {key} differs between the arms")
        if isinstance(a.get("initial_reference"), dict) and isinstance(b.get("initial_reference"), dict):
            common = [{k: v for k, v in r["initial_reference"].items() if k != "input_fingerprint"} for r in (a, b)]
            if common[0] != common[1]:
                problems.append("initial initial_reference differs between the arms")
        if all(isinstance(r.get("config"), dict) for r in (a, b)):
            effective = [{**CONFIG_WIRE_DEFAULTS, **r["config"]}
                         for r in (a, b)]
            if differing_keys(*effective) != ["actor_advantage_normalization"]:
                problems.append(f"configs differ in {differing_keys(*effective)}")
    bound["initial_policy_sha256"] = manifest["initial_policy"]["sha256"]
    return {"identical": not problems and len(records) == 2, "problems": problems, "bound_to": bound}


def verify_initial(standardize_record, rms_record, manifest_path):
    """Fail closed on malformed evidence as well as on mismatched complete startup state."""
    try:
        return _verify_initial(standardize_record, rms_record, manifest_path)
    except (OSError, ValueError, KeyError, TypeError, AttributeError, OverflowError) as error:
        return {"identical": False, "problems": [f"malformed initialization evidence: {error}"], "bound_to": {}}


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest="verb", required=True)
    p = sub.add_parser("check")
    p.add_argument("--spec", type=Path, required=True)
    p = sub.add_parser("prepare")
    p.add_argument("--spec", type=Path, required=True)
    p.add_argument("--out", type=Path, required=True)
    p = sub.add_parser("verify-initial")
    p.add_argument("--standardize-initial", type=Path, required=True)
    p.add_argument("--rms-initial", type=Path, required=True)
    p.add_argument("--manifest", type=Path, required=True)
    args = parser.parse_args(argv)
    try:
        if args.verb == "check":
            report = check(args.spec)
            print(json.dumps(report, indent=2))
            return 0 if report["preparation_ready"] else 2
        if args.verb == "prepare":
            manifest = prepare(args.spec, args.out)
            print(json.dumps({"prepared": str(args.out), "preparation_ready": True, "launch_ready": False,
                              "budget": manifest["budget"]}, indent=2))
            return 0
        report = verify_initial(args.standardize_initial, args.rms_initial, args.manifest)
        print(json.dumps(report, indent=2))
        return 0 if report["identical"] else 3
    except AblationRefused as error:
        print("refused:" + chr(10) + "  " + (chr(10) + "  ").join(error.problems), file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.exit(main())
