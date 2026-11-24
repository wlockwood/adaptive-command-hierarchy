#!/usr/bin/env python3
"""Offline checkpoint and continuation lineage auditor for fixed and resilient training packages.

Audits configuration/build identity, initial-state snapshots, dense actor/critic
dimensions, optimizer moments and step counts, RNG presence, iteration/episode
counters, selection/archive consistency, append chains (journal/ledger), and
declared continuation charges without modifying, repairing, or launching inputs.
"""
from __future__ import annotations

import argparse
from datetime import datetime, timezone
import hashlib
import json
import math
from pathlib import Path
import struct
import sys
from typing import Any

TOOLS_DIR = Path(__file__).resolve().parent
if str(TOOLS_DIR) not in sys.path:
    sys.path.insert(0, str(TOOLS_DIR))

import report_output
from resilient_training_state import encoded

SCHEMA = "ach-training-lineage-audit-v1"


def _sha256_file(path: Path) -> str | None:
    if not path.is_file():
        return None
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def _sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def _read_json(path: Path) -> tuple[Any | None, str | None]:
    if not path.is_file():
        return None, "missing"
    try:
        return json.loads(path.read_text(encoding="utf-8-sig")), None
    except (OSError, UnicodeDecodeError, ValueError) as exc:
        return None, f"invalid_json: {exc}"


def _is_finite_number(value: Any) -> bool:
    return type(value) in (int, float) and math.isfinite(value)


def _parameter_bytes(actor: Any) -> bytes | None:
    if not isinstance(actor, dict) or not isinstance(actor.get("parameters"), list):
        return None
    try:
        vals = [float(x) for x in actor["parameters"]]
        if any(not math.isfinite(x) for x in vals):
            return None
        return b"".join(struct.pack("<f", x) for x in vals)
    except (TypeError, ValueError, struct.error):
        return None


def _actor_sha256(actor: Any) -> str | None:
    raw = _parameter_bytes(actor)
    return _sha256_bytes(raw) if raw is not None else None


def _validate_dense_policy(policy: Any, label: str) -> tuple[list[str], dict[str, Any]]:
    """Validate DensePolicy structure, dimensions, and finite parameters."""
    failures: list[str] = []
    if not isinstance(policy, dict):
        return [f"{label}:not_an_object"], {"parameter_count": None, "actor_sha256": None}

    schema_ver = policy.get("schema_version")
    input_names = policy.get("input_names")
    action_names = policy.get("action_names")
    hidden = policy.get("hidden")
    params = policy.get("parameters")
    feature_schema = policy.get("feature_schema")

    if schema_ver != 1:
        failures.append(f"{label}:unsupported_schema_version:{schema_ver!r}")
    if not isinstance(feature_schema, str) or not feature_schema:
        failures.append(f"{label}:missing_feature_schema")
    if not isinstance(input_names, list) or not input_names or not all(isinstance(x, str) for x in input_names):
        failures.append(f"{label}:invalid_input_names")
    if not isinstance(action_names, list) or not action_names or not all(isinstance(x, str) for x in action_names):
        failures.append(f"{label}:invalid_action_names")
    if type(hidden) is not int or hidden < 0 or hidden > 32:
        failures.append(f"{label}:invalid_hidden:{hidden!r}")

    expected_count: int | None = None
    if (
        isinstance(input_names, list)
        and isinstance(action_names, list)
        and len(input_names) > 0
        and len(action_names) > 0
        and type(hidden) is int
        and 0 <= hidden <= 32
    ):
        n_in = len(input_names)
        n_act = len(action_names)
        if hidden == 0:
            expected_count = n_act * (n_in + 1)
        else:
            expected_count = hidden * (n_in + 1) + n_act * (hidden + 1)

    if not isinstance(params, list):
        failures.append(f"{label}:parameters_not_list")
        actual_count = None
    else:
        actual_count = len(params)
        if expected_count is not None and actual_count != expected_count:
            failures.append(
                f"{label}:dimension_mismatch:expected={expected_count},actual={actual_count}"
            )
        if any(not _is_finite_number(v) for v in params):
            failures.append(f"{label}:nonfinite_parameter")

    return failures, {
        "feature_schema": feature_schema if isinstance(feature_schema, str) else None,
        "inputs": len(input_names) if isinstance(input_names, list) else None,
        "actions": len(action_names) if isinstance(action_names, list) else None,
        "hidden": hidden if type(hidden) is int else None,
        "expected_parameters": expected_count,
        "parameter_count": actual_count,
        "actor_sha256": _actor_sha256(policy),
    }


def _validate_adam(opt: Any, expected_len: int | None, label: str, *, require_zero: bool = False) -> tuple[list[str], dict[str, Any]]:
    failures: list[str] = []
    if opt is None:
        return [f"{label}:missing"], {"present": False, "complete": False}
    if not isinstance(opt, dict):
        return [f"{label}:not_an_object"], {"present": True, "complete": False}

    step = opt.get("step")
    m1 = opt.get("first_moment")
    m2 = opt.get("second_moment")

    if type(step) is not int or step < 0:
        failures.append(f"{label}:invalid_step:{step!r}")
    elif require_zero and step != 0:
        failures.append(f"{label}:nonzero_fresh_step:{step}")

    for mname, vec in (("first_moment", m1), ("second_moment", m2)):
        if not isinstance(vec, list):
            failures.append(f"{label}:missing_{mname}")
            continue
        if expected_len is not None and len(vec) != expected_len:
            failures.append(f"{label}:{mname}_length_mismatch:expected={expected_len},actual={len(vec)}")
        if any(not _is_finite_number(x) for x in vec):
            failures.append(f"{label}:nonfinite_{mname}")
        elif require_zero and any(x != 0 for x in vec):
            failures.append(f"{label}:nonzero_fresh_{mname}")

    complete = (
        type(step) is int
        and step >= 0
        and isinstance(m1, list)
        and isinstance(m2, list)
        and (expected_len is None or (len(m1) == expected_len and len(m2) == expected_len))
        and not any(f.startswith(f"{label}:nonfinite_") for f in failures)
    )
    return failures, {
        "present": True,
        "complete": complete,
        "step": step if type(step) is int else None,
        "first_moment_len": len(m1) if isinstance(m1, list) else None,
        "second_moment_len": len(m2) if isinstance(m2, list) else None,
    }


def _validate_rng(rng: Any) -> tuple[list[str], bool]:
    if rng is None:
        return ["checkpoint:missing_rng"], False
    if isinstance(rng, dict):
        if not rng:
            return ["checkpoint:empty_rng_object"], False
        return [], True
    if type(rng) is int:
        return [], True
    return [f"checkpoint:invalid_rng_type:{type(rng).__name__}"], False


def _audit_journal(journal_path: Path) -> dict[str, Any]:
    if not journal_path.is_file():
        return {"present": False, "status": "missing", "valid": False, "entries": 0, "error": "missing", "state": None}

    file_sha = _sha256_file(journal_path)
    previous = "0" * 64
    sequence = 0
    prev_state: dict[str, Any] | None = None
    entries = 0

    with journal_path.open("rb") as stream:
        for line_no, raw_line in enumerate(stream, start=1):
            if not raw_line.endswith(b"\n"):
                return {
                    "present": True,
                    "status": "torn",
                    "valid": False,
                    "entries": entries,
                    "file_sha256": file_sha,
                    "error": f"line {line_no}: torn append (missing trailing newline)",
                    "state": prev_state,
                }
            try:
                row = json.loads(raw_line)
                if not isinstance(row, dict):
                    raise ValueError("not a JSON object")
                digest = row.get("sha256")
                if not isinstance(digest, str):
                    raise ValueError("missing sha256")
                payload = {k: v for k, v in row.items() if k != "sha256"}
                if hashlib.sha256(encoded(payload)).hexdigest() != digest:
                    raise ValueError("sha256 mismatch")
                if row.get("previous") != previous or row.get("sequence") != sequence + 1:
                    raise ValueError("broken sequence or previous hash chain")
                state = row.get("state")
                if not isinstance(state, dict):
                    raise ValueError("missing state object")
                for counter in ("attempts", "episodes", "training_attempts", "training_episodes"):
                    val = state.get(counter, 0)
                    if type(val) is not int or val < 0:
                        raise ValueError(f"invalid counter {counter}")
                    if prev_state is not None and val < prev_state.get(counter, 0):
                        raise ValueError(f"counter {counter} decreased")
                previous = digest
                sequence = row["sequence"]
                prev_state = state
                entries += 1
            except (KeyError, TypeError, ValueError) as exc:
                return {
                    "present": True,
                    "status": "torn",
                    "valid": False,
                    "entries": entries,
                    "file_sha256": file_sha,
                    "error": f"line {line_no}: {exc}",
                    "state": prev_state,
                }

    if prev_state is None:
        return {
            "present": True,
            "status": "empty",
            "valid": False,
            "entries": 0,
            "file_sha256": file_sha,
            "error": "zero entries",
            "state": None,
        }

    return {
        "present": True,
        "status": "verified",
        "valid": True,
        "entries": entries,
        "file_sha256": file_sha,
        "last_entry_sha256": previous,
        "error": None,
        "state": prev_state,
    }


def _audit_ledger(ledger_path: Path) -> dict[str, Any]:
    if not ledger_path.is_file():
        return {"present": False, "status": "missing", "valid": False, "entries": 0, "error": "missing", "rows": []}

    file_sha = _sha256_file(ledger_path)
    rows: list[dict[str, Any]] = []
    seen_seqs: list[int] = []
    with ledger_path.open("rb") as stream:
        for line_no, raw_line in enumerate(stream, start=1):
            if not raw_line.endswith(b"\n"):
                return {
                    "present": True,
                    "status": "torn",
                    "valid": False,
                    "entries": len(rows),
                    "file_sha256": file_sha,
                    "error": f"line {line_no}: torn append (missing trailing newline)",
                    "rows": rows,
                }
            try:
                row = json.loads(raw_line)
                if not isinstance(row, dict):
                    raise ValueError("not a JSON object")
                if "sequence" in row:
                    seq = row["sequence"]
                    if type(seq) is not int or (seen_seqs and seq <= seen_seqs[-1]):
                        raise ValueError("non-monotonic ledger sequence")
                    seen_seqs.append(seq)
                rows.append(row)
            except (TypeError, ValueError) as exc:
                return {
                    "present": True,
                    "status": "torn",
                    "valid": False,
                    "entries": len(rows),
                    "file_sha256": file_sha,
                    "error": f"line {line_no}: {exc}",
                    "rows": rows,
                }

    if not rows:
        return {
            "present": True,
            "status": "empty",
            "valid": False,
            "entries": 0,
            "file_sha256": file_sha,
            "error": "zero entries",
            "rows": [],
        }

    return {
        "present": True,
        "status": "verified",
        "valid": True,
        "entries": len(rows),
        "file_sha256": file_sha,
        "error": None,
        "rows": rows,
    }


def _audit_training_log(log_path: Path) -> dict[str, Any]:
    if not log_path.is_file():
        return {"present": False, "valid": True, "rows": 0, "iterations": [], "errors": []}
    iterations: list[int] = []
    errors: list[str] = []
    file_sha = _sha256_file(log_path)
    with log_path.open("rb") as stream:
        for line_no, raw_line in enumerate(stream, start=1):
            if not raw_line.endswith(b"\n"):
                errors.append(f"training.jsonl:line_{line_no}_torn_append")
                break
            try:
                row = json.loads(raw_line)
                if not isinstance(row, dict):
                    raise ValueError("not_object")
                it = row.get("iteration")
                if type(it) is not int or it < 1 or (iterations and it != iterations[-1] + 1):
                    raise ValueError(f"non_sequential_iteration:{it!r}")
                iterations.append(it)
            except (TypeError, ValueError) as exc:
                errors.append(f"training.jsonl:line_{line_no}:{exc}")
                break
    return {
        "present": True,
        "valid": len(errors) == 0,
        "file_sha256": file_sha,
        "rows": len(iterations),
        "iterations": iterations,
        "last_iteration": iterations[-1] if iterations else None,
        "errors": errors,
    }


def _audit_actor_archive(run_dir: Path, checkpoint: dict[str, Any] | None) -> dict[str, Any]:
    archive_dir = run_dir / "actor-archive"
    if not archive_dir.is_dir():
        return {"present": False, "entries": [], "failures": []}

    failures: list[str] = []
    entries: list[dict[str, Any]] = []
    model_files = sorted(p for p in archive_dir.glob("iteration-*.json") if not p.name.endswith(".metadata.json"))
    meta_files = sorted(archive_dir.glob("iteration-*.metadata.json"))

    stems_models = {p.stem for p in model_files}
    stems_meta = {p.name[: -len(".metadata.json")] for p in meta_files}
    for missing_meta in sorted(stems_models - stems_meta):
        failures.append(f"archive_missing_metadata:{missing_meta}")
    for missing_model in sorted(stems_meta - stems_models):
        failures.append(f"archive_missing_model:{missing_model}")

    ckpt_it = checkpoint.get("completed_iterations") if isinstance(checkpoint, dict) else None
    ckpt_fp = checkpoint.get("input_fingerprint") if isinstance(checkpoint, dict) else None
    ckpt_build = checkpoint.get("build_identity") if isinstance(checkpoint, dict) else None
    ckpt_actor_sha = _actor_sha256(checkpoint.get("actor")) if isinstance(checkpoint, dict) else None

    for model_path in model_files:
        stem = model_path.stem
        meta_path = archive_dir / f"{stem}.metadata.json"
        model_obj, model_err = _read_json(model_path)
        model_bytes_sha = _sha256_file(model_path)
        actor_sha = _actor_sha256(model_obj) if model_obj is not None else None
        if model_err or actor_sha is None:
            failures.append(f"archive_invalid_model:{stem}")
        else:
            dim_fails, _ = _validate_dense_policy(model_obj, f"archive:{stem}")
            failures.extend(dim_fails)

        meta_obj, meta_err = _read_json(meta_path) if meta_path.is_file() else (None, "missing")
        if meta_err is None and isinstance(meta_obj, dict):
            if meta_obj.get("policy_sha256") != model_bytes_sha:
                failures.append(f"archive_policy_sha256_mismatch:{stem}")
            if ckpt_fp and meta_obj.get("input_fingerprint") and meta_obj.get("input_fingerprint") != ckpt_fp:
                failures.append(f"archive_input_fingerprint_mismatch:{stem}")
            if isinstance(ckpt_build, dict) and isinstance(meta_obj.get("build_identity"), dict):
                if any(meta_obj["build_identity"].get(k) != v for k, v in ckpt_build.items() if k != "stage"):
                    failures.append(f"archive_build_identity_mismatch:{stem}")
            it = meta_obj.get("iteration")
            if type(it) is int and type(ckpt_it) is int and it == ckpt_it and ckpt_actor_sha and actor_sha:
                if actor_sha != ckpt_actor_sha:
                    failures.append(f"archive_vs_checkpoint_actor_mismatch:{stem}")
            if type(it) is int and type(ckpt_it) is int and it > ckpt_it:
                failures.append(f"archive_ahead_of_checkpoint:{stem}:iter={it}>ckpt={ckpt_it}")
        elif meta_err != "missing":
            failures.append(f"archive_invalid_metadata:{stem}:{meta_err}")

        entries.append(
            {
                "stem": stem,
                "model_sha256": model_bytes_sha,
                "actor_sha256": actor_sha,
                "iteration": meta_obj.get("iteration") if isinstance(meta_obj, dict) else None,
            }
        )

    return {"present": True, "entries": entries, "failures": failures}


def _audit_pins(manifest: dict[str, Any], root: Path) -> tuple[list[str], list[str], dict[str, int]]:
    """Verify frozen pin paths and hashes without mutating files."""
    failures: list[str] = []
    moved_paths: list[str] = []
    pins = manifest.get("pins")
    if not isinstance(pins, dict):
        return [], [], {"total": 0, "verified": 0, "missing": 0, "hash_mismatch": 0}

    verified = missing = mismatch = 0
    for raw_path, expected_sha in pins.items():
        path = Path(raw_path)
        if not path.is_file():
            missing += 1
            failures.append(f"missing_pinned_path:{raw_path}")
            # Check if a relative match exists inside root to flag moved canonical location.
            if path.name and any(root.rglob(path.name)):
                moved_paths.append(raw_path)
            continue
        actual = _sha256_file(path)
        if actual != expected_sha:
            mismatch += 1
            failures.append(f"pin_hash_mismatch:{raw_path}")
        else:
            verified += 1
    return failures, moved_paths, {
        "total": len(pins),
        "verified": verified,
        "missing": missing,
        "hash_mismatch": mismatch,
    }


def _audit_run_dir(
    run_dir: Path,
    *,
    manifest: dict[str, Any] | None = None,
    root: Path | None = None,
    final_dir: Path | None = None,
    selection_path: Path | None = None,
    compact_hint: bool = False,
) -> dict[str, Any]:
    """Audit a single training run directory (initial-state, checkpoint, optimizers, archive, selection)."""
    failures: list[str] = []
    warnings: list[str] = []
    moved_paths: list[str] = []

    manifest = manifest or {}
    expected_build = manifest.get("build_identity") if isinstance(manifest.get("build_identity"), dict) else {}

    # Initial policy from manifest if specified
    init_pol_raw = manifest.get("initial_policy")
    manifest_init_actor_sha: str | None = None
    manifest_init_dims: dict[str, Any] | None = None
    if isinstance(init_pol_raw, str):
        p = Path(init_pol_raw)
        if not p.is_file() and root is not None:
            local = root / p.name
            if not local.is_file():
                local = next(root.rglob(p.name), p)
            if local.is_file():
                moved_paths.append(init_pol_raw)
                p = local
            else:
                failures.append(f"missing_manifest_initial_policy:{init_pol_raw}")
        if p.is_file():
            pol_obj, pol_err = _read_json(p)
            if pol_err:
                failures.append(f"invalid_manifest_initial_policy:{pol_err}")
            else:
                df, info = _validate_dense_policy(pol_obj, "manifest_initial_policy")
                failures.extend(df)
                manifest_init_actor_sha = info["actor_sha256"]
                manifest_init_dims = info

    # Initial-state snapshot checks
    init_state_path = run_dir / "initial-state.json"
    init_state_sha = _sha256_file(init_state_path)
    init_state_obj, init_state_err = _read_json(init_state_path)
    init_ckpt_summary: dict[str, Any] = {"present": init_state_path.is_file(), "sha256": init_state_sha}

    if init_state_err == "missing":
        # Fresh runs before step 0 or compact packages might lack initial-state.json.
        if (run_dir / "checkpoint.json").is_file() and "continuation" not in manifest:
            failures.append("missing_initial_state_snapshot")
    elif init_state_err or not isinstance(init_state_obj, dict):
        failures.append(f"invalid_initial_state_json:{init_state_err}")
    else:
        cfg_raw = manifest.get("config")
        if isinstance(cfg_raw, str):
            cfg_p = Path(cfg_raw)
            if not cfg_p.is_file() and root is not None and (root / cfg_p.name).is_file():
                moved_paths.append(cfg_raw)
                cfg_p = root / cfg_p.name
            if cfg_p.is_file():
                if init_state_obj.get("config_source_sha256") != _sha256_file(cfg_p):
                    failures.append("initial_state_config_source_sha256_mismatch")
        trn_raw = manifest.get("trainer")
        if isinstance(trn_raw, str):
            trn_p = Path(trn_raw)
            if trn_p.is_file() and init_state_obj.get("executable_sha256") != _sha256_file(trn_p):
                failures.append("initial_state_executable_sha256_mismatch")

        ic = init_state_obj.get("checkpoint")
        if not isinstance(ic, dict):
            failures.append("initial_state_missing_checkpoint")
        else:
            if ic.get("completed_iterations") != 0:
                failures.append(f"initial_state_nonzero_iteration:{ic.get('completed_iterations')!r}")
            fpm = init_state_obj.get("fingerprint_material_json")
            if isinstance(fpm, str) and ic.get("input_fingerprint"):
                if _sha256_bytes(fpm.encode("utf-8")) != ic["input_fingerprint"]:
                    failures.append("initial_state_input_fingerprint_mismatch")
            df, i_info = _validate_dense_policy(ic.get("actor"), "initial_state_actor")
            failures.extend(df)
            init_ckpt_summary["actor_sha256"] = i_info["actor_sha256"]
            if manifest_init_actor_sha and i_info["actor_sha256"] and i_info["actor_sha256"] != manifest_init_actor_sha:
                failures.append("initial_state_actor_differs_from_manifest_initial_policy")
            cdf, c_info = _validate_dense_policy(ic.get("critic"), "initial_state_critic")
            failures.extend(cdf)
            for opt_key in ("actor_optimizer", "critic_optimizer"):
                exp_len = i_info["parameter_count"] if opt_key == "actor_optimizer" else c_info["parameter_count"]
                ofails, _ = _validate_adam(ic.get(opt_key), exp_len, f"initial_state:{opt_key}", require_zero=True)
                failures.extend(ofails)

    # Checkpoint checks
    ckpt_path = run_dir / "checkpoint.json"
    ckpt_sha = _sha256_file(ckpt_path)
    ckpt_obj, ckpt_err = _read_json(ckpt_path)
    compact_meta_path = run_dir / "compact-package.json"
    is_compact = compact_hint or compact_meta_path.is_file() or (isinstance(manifest.get("packaging"), dict) and manifest["packaging"].get("compact") is True)

    training_log = _audit_training_log(run_dir / "training.jsonl")
    failures.extend(training_log["errors"])

    resumable = False
    analyzable = True
    resumability_reasons: list[str] = []
    ckpt_summary: dict[str, Any] = {
        "present": ckpt_path.is_file(),
        "sha256": ckpt_sha,
        "completed_iterations": None,
        "completed_episodes": None,
        "native_ticks": None,
        "best_iteration": None,
        "best_development_score": None,
    }

    if ckpt_err == "missing":
        resumability_reasons.append("checkpoint.json is absent")
        if is_compact:
            warnings.append("compact_package_without_resumable_checkpoint")
        elif init_state_path.is_file():
            warnings.append("checkpoint_not_yet_committed_initial_only")
        else:
            failures.append("missing_checkpoint_json")
            analyzable = False
    elif ckpt_err or not isinstance(ckpt_obj, dict):
        failures.append(f"invalid_checkpoint_json:{ckpt_err}")
        analyzable = False
        resumability_reasons.append("checkpoint.json is unreadable or corrupt")
    else:
        ckpt_it = ckpt_obj.get("completed_iterations")
        ckpt_ep = ckpt_obj.get("completed_episodes")
        ckpt_ticks = ckpt_obj.get("native_ticks")
        best_it = ckpt_obj.get("best_iteration")
        best_dev = ckpt_obj.get("best_development_score")

        ckpt_summary.update(
            {
                "completed_iterations": ckpt_it,
                "completed_episodes": ckpt_ep,
                "native_ticks": ckpt_ticks,
                "best_iteration": best_it,
                "best_development_score": best_dev,
                "best_actor_sha256": _actor_sha256(ckpt_obj.get("best_actor")),
                "actor_sha256": _actor_sha256(ckpt_obj.get("actor")),
                "input_fingerprint": ckpt_obj.get("input_fingerprint"),
            }
        )

        if type(ckpt_it) is not int or ckpt_it < 0:
            failures.append(f"checkpoint:invalid_completed_iterations:{ckpt_it!r}")
        if type(ckpt_ep) is not int or ckpt_ep < 0:
            failures.append(f"checkpoint:invalid_completed_episodes:{ckpt_ep!r}")
        if type(best_it) is not int or best_it < 0 or (type(ckpt_it) is int and best_it > ckpt_it):
            failures.append(f"checkpoint:invalid_best_iteration:{best_it!r}_vs_completed:{ckpt_it!r}")

        if expected_build:
            cbuild = ckpt_obj.get("build_identity") or {}
            if not isinstance(cbuild, dict) or any(cbuild.get(k) != v for k, v in expected_build.items() if k != "stage"):
                failures.append("checkpoint:build_identity_mismatch")

        # Validate actor, critic, best_actor dimensions & agreement with initial policy schema
        af, ainfo = _validate_dense_policy(ckpt_obj.get("actor"), "checkpoint_actor")
        bf, binfo = _validate_dense_policy(ckpt_obj.get("best_actor"), "checkpoint_best_actor")
        cf, cinfo = _validate_dense_policy(ckpt_obj.get("critic"), "checkpoint_critic")
        failures.extend(af + bf + cf)

        if (
            ainfo.get("inputs") is not None
            and binfo.get("inputs") is not None
            and (
                ainfo["inputs"] != binfo["inputs"]
                or ainfo["actions"] != binfo["actions"]
                or ainfo["hidden"] != binfo["hidden"]
            )
        ):
            failures.append("checkpoint:actor_vs_best_actor_dimension_mismatch")

        if manifest_init_dims is not None and ainfo.get("inputs") is not None:
            for dim_key in ("feature_schema", "inputs", "actions", "hidden"):
                if manifest_init_dims.get(dim_key) is not None and ainfo.get(dim_key) != manifest_init_dims.get(dim_key):
                    failures.append(f"checkpoint:actor_{dim_key}_mismatch_vs_initial_policy")

        # Optimizer & RNG validation
        ao_fails, ao_info = _validate_adam(ckpt_obj.get("actor_optimizer"), ainfo["parameter_count"], "checkpoint_actor_optimizer")
        co_fails, co_info = _validate_adam(ckpt_obj.get("critic_optimizer"), cinfo["parameter_count"], "checkpoint_critic_optimizer")
        rng_fails, rng_ok = _validate_rng(ckpt_obj.get("rng"))

        if is_compact and (ao_fails or co_fails or rng_fails):
            resumability_reasons.extend(ao_fails + co_fails + rng_fails)
            warnings.append("compact_checkpoint_lacks_full_resume_state")
        else:
            failures.extend(ao_fails + co_fails + rng_fails)
            if ao_info.get("complete") and co_info.get("complete") and rng_ok:
                resumable = True
            else:
                resumability_reasons.extend(ao_fails + co_fails + rng_fails)

        if ao_info.get("step") is not None and type(ckpt_it) is int and ckpt_it == 0 and ao_info["step"] != 0:
            failures.append("checkpoint:nonzero_optimizer_step_at_iteration_zero")

        # Initial-state & training.jsonl consistency
        if isinstance(init_state_obj, dict) and isinstance(init_state_obj.get("checkpoint"), dict):
            ic = init_state_obj["checkpoint"]
            if ic.get("input_fingerprint") and ckpt_obj.get("input_fingerprint") and ic["input_fingerprint"] != ckpt_obj["input_fingerprint"]:
                failures.append("checkpoint:input_fingerprint_differs_from_initial_state")
            if type(ckpt_ep) is int and type(ic.get("completed_episodes")) is int and ckpt_ep < ic["completed_episodes"]:
                failures.append("checkpoint:completed_episodes_below_initial_state")

        if training_log["present"] and training_log["valid"] and type(ckpt_it) is int:
            last_log_it = training_log["last_iteration"] or 0
            if ckpt_it > 0 and last_log_it != ckpt_it:
                failures.append(f"training_log_vs_checkpoint_iteration_mismatch:log={last_log_it},ckpt={ckpt_it}")

        if best_it == 0 and manifest_init_actor_sha and binfo.get("actor_sha256"):
            if binfo["actor_sha256"] != manifest_init_actor_sha:
                failures.append("checkpoint:best_iteration_zero_differs_from_initial_actor")

        ckpt_summary["optimizers"] = {"actor": ao_info, "critic": co_info}
        ckpt_summary["rng_present"] = rng_ok

    archive = _audit_actor_archive(run_dir, ckpt_obj if isinstance(ckpt_obj, dict) else None)
    failures.extend(archive["failures"])

    # Selection receipt / final winner checks (check stale selection receipts or substituted winner actors)
    selection_info: dict[str, Any] = {"present": False, "stale": False}
    best_actor_sha = ckpt_summary.get("best_actor_sha256")
    if final_dir is not None and final_dir.is_dir():
        winner_path = final_dir / "winner.json"
        if winner_path.is_file():
            wobj, werr = _read_json(winner_path)
            wsha = _actor_sha256(wobj) if wobj is not None else None
            selection_info["winner_file_sha256"] = _sha256_file(winner_path)
            selection_info["winner_actor_sha256"] = wsha
            if werr or wsha is None:
                failures.append("final_winner_corrupt")
            elif best_actor_sha and wsha != best_actor_sha:
                failures.append("winner_actor_differs_from_checkpoint_best_actor")

    sel_candidates = [p for p in [selection_path, run_dir / "selection.json", (final_dir / "selection.json") if final_dir else None] if p is not None and p.is_file()]
    if sel_candidates:
        sp = sel_candidates[0]
        sobj, serr = _read_json(sp)
        selection_info["present"] = True
        selection_info["sha256"] = _sha256_file(sp)
        if serr or not isinstance(sobj, dict):
            failures.append(f"selection_receipt_invalid:{sp.name}")
        else:
            sel_ckpt_sha = sobj.get("checkpoint_sha256")
            sel_best_sha = sobj.get("best_actor_sha256") or sobj.get("winner_actor_sha256")
            sel_best_it = sobj.get("best_iteration")
            sel_ckpt_it = sobj.get("completed_iterations")
            stale_reasons: list[str] = []
            if sel_ckpt_sha and ckpt_sha and sel_ckpt_sha != ckpt_sha:
                stale_reasons.append("checkpoint_sha256_changed")
            if sel_best_sha and best_actor_sha and sel_best_sha != best_actor_sha:
                stale_reasons.append("best_actor_changed")
            if sel_best_it is not None and ckpt_summary.get("best_iteration") is not None and sel_best_it != ckpt_summary["best_iteration"]:
                stale_reasons.append("best_iteration_changed")
            if sel_ckpt_it is not None and ckpt_summary.get("completed_iterations") is not None and sel_ckpt_it != ckpt_summary["completed_iterations"]:
                stale_reasons.append("completed_iterations_changed")
            if stale_reasons:
                selection_info["stale"] = True
                selection_info["stale_reasons"] = stale_reasons
                failures.append(f"stale_selection_receipt:{','.join(stale_reasons)}")

    if failures:
        resumable = False
        resumability_reasons.extend(failures)

    return {
        "analyzable": analyzable,
        "resumable": resumable,
        "resumability_reasons": sorted(set(resumability_reasons)),
        "failures": sorted(set(failures)),
        "warnings": sorted(set(warnings)),
        "moved_canonical_paths": sorted(set(moved_paths)),
        "initial_state": init_ckpt_summary,
        "checkpoint": ckpt_summary,
        "training_log": training_log,
        "archive": archive,
        "selection": selection_info,
    }


def _audit_fixed_package(root: Path, manifest: dict[str, Any]) -> dict[str, Any]:
    failures: list[str] = []
    warnings: list[str] = []
    moved_paths: list[str] = []

    pin_failures, pin_moved, pin_stats = _audit_pins(manifest, root)
    failures.extend(pin_failures)
    moved_paths.extend(pin_moved)

    ledger = _audit_ledger(root / "ledger.jsonl")
    if ledger["present"] and not ledger["valid"]:
        failures.append(f"ledger_{ledger['status']}:{ledger['error']}")

    status_obj, status_err = _read_json(root / "status.json")
    if status_err and status_err != "missing":
        failures.append(f"status_{status_err}")

    # Reconcile ledger charges vs status.json
    if ledger["valid"] and isinstance(status_obj, dict):
        charges = [r for r in ledger["rows"] if r.get("event") == "charge"]
        charged_ep = sum(r.get("charged_episodes", 0) for r in charges if type(r.get("charged_episodes")) is int)
        if status_obj.get("charged_episodes") is not None and status_obj.get("charged_episodes") != charged_ep:
            failures.append(
                f"status_vs_ledger_episodes_mismatch:status={status_obj.get('charged_episodes')},ledger={charged_ep}"
            )
        if status_obj.get("charged_attempts") is not None and status_obj.get("charged_attempts") != len(charges):
            failures.append(
                f"status_vs_ledger_attempts_mismatch:status={status_obj.get('charged_attempts')},ledger={len(charges)}"
            )

    # Audit continuation ancestry if present
    continuation_audit: dict[str, Any] = {"is_continuation": "continuation" in manifest}
    if "continuation" in manifest:
        cont = manifest.get("continuation")
        if not isinstance(cont, dict):
            failures.append("continuation_metadata_invalid")
        else:
            src_root_raw = cont.get("source_root")
            if isinstance(src_root_raw, str) and not Path(src_root_raw).exists():
                moved_paths.append(src_root_raw)
                warnings.append(f"continuation_source_root_unavailable:{src_root_raw}")

            frozen_source = root / "frozen" / "source"
            frozen_resume = root / "frozen" / "resume"
            if frozen_source.is_dir():
                src_man_sha = _sha256_file(frozen_source / "manifest.json")
                src_led_sha = _sha256_file(frozen_source / "ledger.jsonl")
                if cont.get("source_manifest_sha256") and src_man_sha != cont["source_manifest_sha256"]:
                    failures.append("continuation_source_manifest_sha256_mismatch")
                if cont.get("source_ledger_sha256") and src_led_sha != cont["source_ledger_sha256"]:
                    failures.append("continuation_source_ledger_sha256_mismatch")
                src_ledger = _audit_ledger(frozen_source / "ledger.jsonl")
                if src_ledger["present"] and not src_ledger["valid"]:
                    failures.append(f"continuation_source_ledger_{src_ledger['status']}")
                elif src_ledger["valid"]:
                    src_charges = [r for r in src_ledger["rows"] if r.get("event") == "charge"]
                    src_ep = sum(r.get("charged_episodes", 0) for r in src_charges if type(r.get("charged_episodes")) is int)
                    if cont.get("source_charged_episodes") is not None and src_ep != cont["source_charged_episodes"]:
                        failures.append("continuation_source_charged_episodes_mismatch")
                    if cont.get("source_charged_attempts") is not None and len(src_charges) != cont["source_charged_attempts"]:
                        failures.append("continuation_source_charged_attempts_mismatch")
            else:
                failures.append("continuation_missing_frozen_source")

            if frozen_resume.is_dir():
                resume_ckpt_sha = _sha256_file(frozen_resume / "checkpoint.json")
                if cont.get("source_checkpoint_sha256") and resume_ckpt_sha != cont["source_checkpoint_sha256"]:
                    failures.append("continuation_resume_checkpoint_sha256_mismatch")
                rckpt, rerr = _read_json(frozen_resume / "checkpoint.json")
                if rerr or not isinstance(rckpt, dict):
                    failures.append("continuation_resume_checkpoint_unreadable")
                elif cont.get("completed_iterations") is not None and rckpt.get("completed_iterations") != cont["completed_iterations"]:
                    failures.append("continuation_completed_iterations_mismatch")
            else:
                failures.append("continuation_missing_frozen_resume")
            continuation_audit["source_root"] = src_root_raw
            continuation_audit["completed_iterations"] = cont.get("completed_iterations")
            continuation_audit["additional_iterations"] = cont.get("additional_iterations")
            continuation_audit["source_charged_episodes"] = cont.get("source_charged_episodes")

    # Audit active learning dir (fallback to frozen/resume if unlaunched continuation)
    compact_flag = isinstance(manifest.get("packaging"), dict) and manifest["packaging"].get("compact") is True
    learning_dir = root / "learning"
    if not learning_dir.is_dir() and (root / "frozen" / "resume").is_dir():
        learning_dir = root / "frozen" / "resume"

    run_audit = _audit_run_dir(
        learning_dir,
        manifest=manifest,
        root=root,
        final_dir=root / "final",
        compact_hint=compact_flag,
    )
    failures.extend(run_audit["failures"])
    warnings.extend(run_audit["warnings"])
    moved_paths.extend(run_audit["moved_canonical_paths"])

    # For continuation runs that have started learning, completed_iterations must be >= parent completed_iterations
    if "continuation" in manifest and isinstance(manifest.get("continuation"), dict):
        parent_it = manifest["continuation"].get("completed_iterations")
        cur_it = run_audit["checkpoint"].get("completed_iterations")
        if type(parent_it) is int and type(cur_it) is int and cur_it < parent_it:
            failures.append(f"continuation_iterations_regressed:cur={cur_it}<parent={parent_it}")

    return {
        "package_type": "fixed_continuation" if "continuation" in manifest else "fixed",
        "format": manifest.get("format"),
        "analyzable": run_audit["analyzable"] and not (ledger["present"] and not ledger["valid"]),
        "resumable": run_audit["resumable"] and len(failures) == 0,
        "resumability_reasons": sorted(set(run_audit["resumability_reasons"] + failures)),
        "audit_passed": len(failures) == 0,
        "failures": sorted(set(failures)),
        "warnings": sorted(set(warnings)),
        "moved_canonical_paths": sorted(set(moved_paths)),
        "pins": pin_stats,
        "ledger": {k: v for k, v in ledger.items() if k != "rows"},
        "continuation": continuation_audit,
        "run": run_audit,
    }


def _audit_resilient_package(root: Path, manifest: dict[str, Any]) -> dict[str, Any]:
    failures: list[str] = []
    warnings: list[str] = []
    moved_paths: list[str] = []

    pin_failures, pin_moved, pin_stats = _audit_pins(manifest, root)
    failures.extend(pin_failures)
    moved_paths.extend(pin_moved)

    journal = _audit_journal(root / "journal.jsonl")
    if journal["present"] and not journal["valid"]:
        failures.append(f"journal_{journal['status']}:{journal['error']}")

    lane_entries = manifest.get("lanes") if isinstance(manifest.get("lanes"), list) else []
    state = journal.get("state") or {}
    state_lanes = state.get("lanes") if isinstance(state, dict) else []

    lanes_out: list[dict[str, Any]] = []
    all_analyzable = True
    any_resumable = False

    for idx, entry in enumerate(lane_entries):
        raw_lroot = str(entry.get("root") or "")
        lane_dir = Path(raw_lroot)
        if not lane_dir.is_dir():
            fallback = root / "lanes" / f"lane-{idx:02d}"
            if fallback.is_dir():
                moved_paths.append(raw_lroot)
                lane_dir = fallback
            else:
                failures.append(f"lane_{idx}:missing_lane_dir:{raw_lroot}")
                all_analyzable = False
                continue

        lman_path = lane_dir / "manifest.json"
        if entry.get("manifest_sha256") and _sha256_file(lman_path) != entry["manifest_sha256"]:
            failures.append(f"lane_{idx}:manifest_sha256_mismatch")

        lman, lman_err = _read_json(lman_path)
        if lman_err or not isinstance(lman, dict):
            failures.append(f"lane_{idx}:invalid_lane_manifest:{lman_err}")
            all_analyzable = False
            continue

        lpin_f, lpin_m, _ = _audit_pins(lman, lane_dir)
        failures.extend(f"lane_{idx}:{f}" for f in lpin_f)
        moved_paths.extend(lpin_m)

        lstate = state_lanes[idx] if isinstance(state_lanes, list) and idx < len(state_lanes) else {}
        stage = lstate.get("stage", "reserve")
        raw_run = lstate.get("run")
        run_audit: dict[str, Any] | None = None

        if raw_run:
            run_dir = Path(str(raw_run))
            if not run_dir.is_dir():
                local_run = lane_dir / run_dir.name
                if local_run.is_dir():
                    moved_paths.append(str(raw_run))
                    run_dir = local_run
                else:
                    failures.append(f"lane_{idx}:missing_run_dir:{raw_run}")
                    all_analyzable = False
            if run_dir.is_dir():
                compact_flag = isinstance(manifest.get("packaging"), dict) and manifest["packaging"].get("compact") is True
                run_audit = _audit_run_dir(
                    run_dir,
                    manifest=lman,
                    root=lane_dir,
                    final_dir=lane_dir / "final",
                    compact_hint=compact_flag,
                )
                failures.extend(f"lane_{idx}:{f}" for f in run_audit["failures"])
                warnings.extend(f"lane_{idx}:{w}" for w in run_audit["warnings"])
                moved_paths.extend(run_audit["moved_canonical_paths"])
                if not run_audit["analyzable"]:
                    all_analyzable = False
                if run_audit["resumable"]:
                    any_resumable = True
                ckpt_it = run_audit["checkpoint"].get("completed_iterations")
                if type(ckpt_it) is int and ckpt_it < (lstate.get("last_commit") or 0):
                    failures.append(f"lane_{idx}:checkpoint_behind_journal_commit")
                if lstate.get("winner_sha256"):
                    wsha = (run_audit["selection"] or {}).get("winner_file_sha256")
                    if wsha != lstate["winner_sha256"]:
                        failures.append(f"lane_{idx}:winner_sha256_mismatch_vs_journal")

        lanes_out.append(
            {
                "lane": idx,
                "stage": stage,
                "last_commit": lstate.get("last_commit"),
                "run": run_audit,
            }
        )

    return {
        "package_type": "resilient",
        "format": manifest.get("format"),
        "analyzable": all_analyzable and not (journal["present"] and not journal["valid"]),
        "resumable": any_resumable and len(failures) == 0,
        "audit_passed": len(failures) == 0,
        "failures": sorted(set(failures)),
        "warnings": sorted(set(warnings)),
        "moved_canonical_paths": sorted(set(moved_paths)),
        "pins": pin_stats,
        "journal": {k: v for k, v in journal.items() if k != "state"},
        "lanes": lanes_out,
    }


def audit_package(target: Path) -> dict[str, Any]:
    """Audit a fixed package, resilient campaign, or bare learning run directory read-only."""
    target = Path(target).resolve()
    resilient_man_path = target / "resilient-manifest.json"
    fixed_man_path = target / "manifest.json"

    input_hashes: dict[str, str | None] = {}
    for rel in (
        "manifest.json",
        "resilient-manifest.json",
        "contract.json",
        "continuation-contract.json",
        "journal.jsonl",
        "ledger.jsonl",
        "status.json",
    ):
        p = target / rel
        if p.is_file():
            input_hashes[rel] = _sha256_file(p)

    if resilient_man_path.is_file():
        man, err = _read_json(resilient_man_path)
        if err or not isinstance(man, dict):
            core: dict[str, Any] = {
                "package_type": "resilient",
                "analyzable": False,
                "resumable": False,
                "audit_passed": False,
                "failures": [f"resilient_manifest_{err or 'invalid'}"],
                "warnings": [],
                "moved_canonical_paths": [],
            }
        else:
            core = _audit_resilient_package(target, man)
    elif fixed_man_path.is_file():
        man, err = _read_json(fixed_man_path)
        if err or not isinstance(man, dict):
            core = {
                "package_type": "fixed",
                "analyzable": False,
                "resumable": False,
                "audit_passed": False,
                "failures": [f"manifest_{err or 'invalid'}"],
                "warnings": [],
                "moved_canonical_paths": [],
            }
        elif isinstance(man.get("lanes"), list):
            core = _audit_resilient_package(target, man)
        else:
            core = _audit_fixed_package(target, man)
    elif (target / "checkpoint.json").is_file() or (target / "initial-state.json").is_file():
        run_audit = _audit_run_dir(target, root=target)
        core = {
            "package_type": "bare_run",
            "format": None,
            "analyzable": run_audit["analyzable"],
            "resumable": run_audit["resumable"],
            "resumability_reasons": run_audit["resumability_reasons"],
            "audit_passed": len(run_audit["failures"]) == 0,
            "failures": run_audit["failures"],
            "warnings": run_audit["warnings"],
            "moved_canonical_paths": run_audit["moved_canonical_paths"],
            "run": run_audit,
        }
    else:
        core = {
            "package_type": "unknown",
            "format": None,
            "analyzable": False,
            "resumable": False,
            "audit_passed": False,
            "failures": ["no_recognized_training_package_or_run"],
            "warnings": [],
            "moved_canonical_paths": [],
        }

    return {
        "schema": SCHEMA,
        "generated_utc": datetime.now(timezone.utc).isoformat(),
        "target": str(target),
        "input_hashes": input_hashes,
        **core,
        "launch_authority": {
            "checkpoint_bytes_complete": bool(core.get("resumable")),
            "relaunch_permitted": False,
            "note": "Complete retained checkpoint bytes (resumable=true) describe stored state only. They never "
                    "permit relaunching a terminal campaign or reusing spent allowance; that needs a new, "
                    "explicitly authorized allowance outside this offline audit.",
        },
        "verifiable_relationships": [
            "SHA-256 integrity of recorded pins, manifests, initial-state snapshots, archives, and hash-chained journals",
            "DensePolicy parameter count matching inputs/hidden/actions schema and parameter finiteness",
            "Adam first_moment/second_moment vector lengths vs parameter counts and zero-init invariant on initial-state.json",
            "Monotonic iteration/episode counters across initial-state, checkpoint, training.jsonl, ledger, and journal",
            "Consistency between checkpoint.best_actor, selection receipts, and final/winner.json",
            "Continuation ancestry hashes and non-refunded source charges against frozen/source and frozen/resume",
        ],
        "unknown_relationships": [
            "Whether changed parameters or lower critic/value loss correspond to genuine policy skill improvement on held-out cases",
            "Exact internal RNG draw sequence validity beyond presence/non-empty RNG state structure",
            "Pre-archive trainer stdout/runtime environment variables not recorded in pins or build_identity",
        ],
        "learning_assessment": {
            "learning_proven": False,
            "note": "Changed parameters, nonzero Adam steps, or lower critic loss never prove useful learning; held-out paired evaluations are required.",
        },
    }


def format_markdown(report: dict[str, Any]) -> str:
    lines = [
        f"# Training Lineage Audit ({report['schema']})",
        "",
        f"- **Target:** `{report['target']}`",
        f"- **Package type:** `{report['package_type']}`",
        f"- **Audit passed:** `{report['audit_passed']}` | **Analyzable:** `{report['analyzable']}` | **Resumable:** `{report['resumable']}`",
        f"- **Checkpoint bytes complete:** `{report['launch_authority']['checkpoint_bytes_complete']}` | "
        f"**Relaunch permitted:** `{report['launch_authority']['relaunch_permitted']}` "
        "(complete bytes never authorize relaunching a terminal campaign)",
        "",
        "## Input SHA-256 Hashes",
        "",
    ]
    if report["input_hashes"]:
        for name, digest in sorted(report["input_hashes"].items()):
            lines.append(f"- `{name}`: `{digest}`")
    else:
        lines.append("- None found")

    lines.extend(["", "## Failures", ""])
    if report["failures"]:
        for item in report["failures"]:
            lines.append(f"- `{item}`")
    else:
        lines.append("- None")

    if report.get("warnings"):
        lines.extend(["", "## Warnings", ""])
        for w in report["warnings"]:
            lines.append(f"- `{w}`")

    if report.get("moved_canonical_paths"):
        lines.extend(["", "## Moved Canonical Paths", ""])
        for mp in report["moved_canonical_paths"]:
            lines.append(f"- `{mp}`")

    lines.extend(
        [
            "",
            "## Epistemic Scope",
            "",
            f"- {report['learning_assessment']['note']}",
            "- Verifiable: " + "; ".join(report["verifiable_relationships"][:3]),
            "- Unknown: " + "; ".join(report["unknown_relationships"]),
            "",
        ]
    )
    return "\n".join(lines)


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("target", type=Path, help="Path to training package, resilient campaign, or run directory.")
    parser.add_argument("--format", choices=("json", "markdown", "both"), default="json")
    parser.add_argument("--json-out", type=Path, default=None)
    parser.add_argument("--markdown-out", type=Path, default=None)
    parser.add_argument(
        "--replace-existing",
        action="store_true",
        help="Explicitly allow replacing an existing report file (never a source file or link alias).",
    )
    args = parser.parse_args(argv)

    # ACH-1305: validate every output before reading or writing anything.
    protected_roots, protected_files = report_output.discover_package_sources(args.target)
    guard = dict(protected_roots=protected_roots, protected_files=protected_files,
                 replace_existing=args.replace_existing)
    try:
        report_output.check_destinations(
            [("--json-out", args.json_out, None), ("--markdown-out", args.markdown_out, None)], **guard)
    except report_output.ReportOutputError as exc:
        print(f"report output refused (nothing written): {exc}", file=sys.stderr)
        return 2

    report = audit_package(args.target)
    js = json.dumps(report, indent=2) + "\n"
    md = format_markdown(report)

    try:
        report_output.publish_reports(
            [("--json-out", args.json_out, js), ("--markdown-out", args.markdown_out, md)], **guard)
    except report_output.ReportOutputError as exc:
        print(f"report output refused (nothing written): {exc}", file=sys.stderr)
        return 2

    if args.format == "json":
        print(js, end="")
    elif args.format == "markdown":
        print(md)
    else:
        print(js, end="")
        print("\n---\n")
        print(md)

    return 0 if report["audit_passed"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
