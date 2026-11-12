#!/usr/bin/env python3
"""Bounded opening pilot executor (ACH-1162): the process driver joining three delivered pieces.

    opening_pilot_plan.PilotLedger      global call/episode/byte/deadline accounting (append-before-launch)
    ach-opening-evidence                read-only, checked conversion of a native result into PPO records
    ach-opening-learn                   offline optimizer (reserve / update / fail), every output a NEW directory

This module is a LIBRARY plus a read-only ``check`` command. It never builds anything (no Cargo, no
source resolution), never chooses an executable by name, and has no command-line launch path: a
real pilot needs a driver script, a NEW bounded native contract with an explicit objective, and
``mode="execute"``. The default mode is CheckOnly, in which every launching method raises.
Original ACH-1136 (8/8) and ACH-1161 (1/1) native budgets are exhausted and are refused as contract ids.

POLICY SCOPE (read before any real pilot). A spec explicitly selects legacy shared-policy play or
``candidate_side_fixed_opponent``. Shared-policy calls replace both actors; fixed-opponent calls replace
only the focal candidate and preserve the opposite policy/seed/economy from the frozen template.
Only the focal side's decisions enter its one reserved optimizer episode. Fixed opponent means fixed
policy, not fixed actions after observations change. Initial plans can be bound through --preview;
later adaptive offers remain outside that receipt. Event-driven learned clocks remain unsupported.

Artifact kinds are never conflated (every receipt carries ``artifact_kinds``):
  full_result              native result.json (and manifest.json), hashed, never fed to the optimizer
  compact_evidence         the adapter's ValidatedOpeningEvidence JSON, stored verbatim
  optimizer_continuation   checkpoint.json: actor + critic + Adam moments + shuffle RNG + budget
  actor_warm_start         actor.json: weights only, no optimizer state, budget or critic
No receipt promotes a model; this executor never copies an actor outside its run directory.

Trust boundary: SHA256 receipts bind bytes to a registration made BEFORE launch. They do not
authenticate which process wrote a file. Executables, checkpoint and actor are re-hashed before every
launch (a narrow check-to-launch window remains). Output-byte, free-space and wall-time limits are
enforced by polling an owned child (default every 50 ms), so a fast writer can overshoot the limit by
one poll interval before it is killed; overshoot is measured, recorded, and fails the call.
Parallel native calls are not implemented: calls run one at a time.

PLAN BINDING (ACH-1167, opt-in, spec block ``plan_binding``). A spec WITHOUT that block is an old frozen
spec: it keeps its exact behavior and its "effective plan not frozen" limitation. A spec WITH it makes
every native invocation "bound": after the call's ledger reservation and before the registration, the
SAME frozen ``ach-opening`` runs ``--preview <the exact scenario.json>`` as an owned child under the
call's wall/byte/free-space limits (preview bytes count toward the call's bytes). The preview bytes are
retained and SHA256-bound, with the plan digest, in the pre-launch registration; after the native run the
completed ``manifest.json`` must carry the identical ``effective_plan`` and the frozen input copies must
hash to the previewed inputs, otherwise conversion is refused and the already reserved slot stays spent.
The receipt covers the INITIAL program only (later adaptive offers are outside it) and does not prove
which process wrote any file. CheckOnly never previews; preflight only does a process-free static
capability check of the frozen executable.
"""
from __future__ import annotations

import argparse
import copy
import contextlib
import hashlib
import importlib.util
import json
import math
import os
from pathlib import Path
import re
import shutil
import stat
import subprocess
import sys
import time

HERE = Path(__file__).resolve().parent
SPEC_FORMAT = "opening-pilot-executor-spec"
LAYOUT_QUALIFICATION_FORMAT = "opening-layout-qualification"
REGISTRATION_FORMAT = "opening-pilot-registration"
FORBIDDEN_CONTRACT_IDS = {"ach-1136", "ach-1161", "ach-1104", "ach-1125", "ach-1133"}
MODES = ("check_only", "execute")
ARTIFACTS = ("native_executable", "evidence_executable", "learn_executable", "layout_manifest",
             "layout_qualification", "reward_contract", "ppo_config", "initial_checkpoint",
             "initial_actor", "teacher_actor", "catalog")
EXECUTABLES = ("native_executable", "evidence_executable", "learn_executable")
NATIVE_IDENTITY_KEYS = ("native_map_identity", "native_patch_identity", "native_world_identity",
                        "native_strategy_identity", "native_placement_identity")
SPLIT_MAP = {"learning": "train", "selection": "selection", "held_out": "held_out"}
QUALIFICATION_CHECKS = ("AR-04", "AR-05", "AR-06")
ID_PATTERN = re.compile(r"^[A-Za-z0-9._-]{1,100}$")
PREVIEW_CAPABILITY = "ach-opening-preview-v1"
SUPPORTED_PREVIEW_SCHEMAS = (1,)
PLAN_BINDING_KEYS = ("capability", "preview_schema_version", "preview_timeout_seconds", "preview_output_bytes")
PREVIEW_MARKERS = (b"--preview", b"effective_plan")  # static, process-free capability evidence only
PREVIEW_STAGES = ("factory_egress", "energy", "rolling_bootstrap", "continued_production")
PREVIEW_KEYS = ("schema_version", "inputs", "plan_sha256", "wind", "sides")
PREVIEW_INPUT_KEYS = ("config_sha256", "map_sha256", "catalog_sha256", "wind_contract_sha256")
SHARED_POLICY_SCOPE = "shared_policy_both_sides_focal_side_converted"
FIXED_OPPONENT_SCOPE = "candidate_side_fixed_opponent"
LIMITATIONS = (
    "OpeningConfig applies one investment policy to both sides: symmetric self-play with an explicit "
    "focal side, not a fixed-opponent campaign; only the focal side's trace is converted",
    "the effective opening plan after energy/bootstrap/production transforms is not frozen (ACH-1163)",
    "hashes bind bytes to a pre-launch registration; they do not authenticate the writing process",
)
LIMITATIONS_BOUND = (
    LIMITATIONS[0],
    "bound execution: the INITIAL opening program is frozen by an ach-opening --preview whose bytes and plan_sha256 "
    "are registered before launch and re-checked against the completed manifest's effective_plan; later adaptive "
    "offers are outside the receipt and a layout is not thereby qualified",
    LIMITATIONS[2],
)
ARTIFACT_KINDS = {
    "full_result": "native result.json/manifest.json; hashed; never fed to the optimizer",
    "compact_evidence": "adapter ValidatedOpeningEvidence JSON, stored verbatim",
    "optimizer_continuation": "checkpoint.json: actor+critic+optimizer moments+RNG+budget",
    "actor_warm_start": "actor.json: weights only; no optimizer state, critic or budget",
}


# The canonical authorization anchor is trusted by the installation, not chosen by each spec. Same-user source
# editing or deleting a registry record is outside the protection claim (no signatures, no external service).
DEFAULT_REGISTRY_DIR = Path(__file__).resolve().parents[1] / "runs" / "pilot-authorizations"


class ExecutorError(ValueError):
    """A refusal with a stable machine-checkable ``code``."""

    def __init__(self, code, message):
        super().__init__(f"{code}: {message}")
        self.code = code


class PreviewFailure(ExecutorError):
    """A bound call failed before any native launch; the reserved call and learning slot stay spent."""

    def __init__(self, reason, message, *, status="failed", bytes_written=0, process=None):
        super().__init__(reason, message)
        self.reason, self.status, self.bytes_written, self.process = reason, status, bytes_written, process


def _refuse(condition, code, message):
    if not condition:
        raise ExecutorError(code, message)


# ------------------------------------------------------------------------------ small helpers

def canonical(value):
    return json.dumps(value, sort_keys=True, separators=(",", ":"), allow_nan=False)


def digest(value):
    return hashlib.sha256(canonical(value).encode("utf-8")).hexdigest()


def _scope_limitations(spec):
    base = LIMITATIONS_BOUND if "plan_binding" in spec else LIMITATIONS
    if spec["policy_scope"] != FIXED_OPPONENT_SCOPE:
        return base
    return ("Fixed opponent scope: only the focal candidate policy is replaced; the opposite policy, seed and "
            "economy are frozen by the source template. Its actions may react to changed observations.", *base[1:])


def _fixed_opponent_scenario(template, focal_side, candidate_policy, interval):
    """Copy a source template, replacing only candidate policy and decision clock."""
    _refuse(type(focal_side) is int and focal_side in (0, 1), "bad_job", "invalid focal side")
    _refuse(type(interval) is int and 1 <= interval <= 300, "bad_job", "invalid candidate interval")
    _refuse(isinstance(template, dict) and isinstance(candidate_policy, dict), "bad_job", "invalid scoped config")
    cfg = copy.deepcopy(template)
    _refuse(cfg.get("investment_policy") is None, "bad_job", "fixed-opponent scope cannot replace a global policy")
    policies = cfg.get("investment_policy_per_side")
    if policies is None:
        policies = [None, None]
    _refuse(isinstance(policies, list) and len(policies) == 2
            and all(p is None or isinstance(p, dict) for p in policies), "bad_job", "invalid per-side policies")
    _refuse(policies[focal_side] is None, "bad_job", "candidate template policy must be unbound")
    scheduling = cfg.get("builder_scheduling", {})
    _refuse(isinstance(scheduling, dict) and not scheduling.get("event_driven_refill", False), "bad_job",
            "event-driven learned clock requires a separate decision budget")
    _refuse(scheduling.get("incremental_extractors") is None, "bad_job",
            "fixed-opponent economy scope cannot rewrite the global incremental extractor planner")
    global_economy, economies = cfg.get("adaptive_economy"), cfg.get("adaptive_economy_per_side")
    _refuse(global_economy is None or economies is None, "bad_job", "ambiguous global and per-side economy")
    if economies is None:
        _refuse(isinstance(global_economy, dict), "bad_job", "candidate needs adaptive economy")
        economies = [copy.deepcopy(global_economy), copy.deepcopy(global_economy)]
    _refuse(isinstance(economies, list) and len(economies) == 2
            and all(e is None or isinstance(e, dict) for e in economies), "bad_job", "invalid per-side economy")
    _refuse(isinstance(economies[focal_side], dict), "bad_job", "candidate adaptive economy is disabled")
    opponent_side = 1 - focal_side
    _refuse(policies[opponent_side] is None or isinstance(economies[opponent_side], dict), "bad_job",
            "configured opponent policy requires its adaptive economy")
    opponent = {"side": opponent_side, "policy_sha256": digest(policies[opponent_side]),
                "economy_sha256": digest(economies[opponent_side])}
    policies[focal_side] = copy.deepcopy(candidate_policy)
    economies[focal_side]["interval_ticks"] = interval
    cfg.pop("investment_policy", None)
    cfg.pop("adaptive_economy", None)
    cfg["investment_policy_per_side"] = policies
    cfg["adaptive_economy_per_side"] = economies
    return cfg, opponent


def sha256_bytes(data):
    return hashlib.sha256(data).hexdigest()


def sha256_file(path):
    h = hashlib.sha256()
    with open(path, "rb") as handle:
        for block in iter(lambda: handle.read(1 << 20), b""):
            h.update(block)
    return h.hexdigest()


def fnv1a64_bytes(data):
    h = 0xCBF29CE484222325
    for byte in data:
        h = ((h ^ byte) * 0x100000001B3) & 0xFFFFFFFFFFFFFFFF
    return f"fnv1a64:{h:016x}"


def _is_hex64(value):
    return isinstance(value, str) and re.fullmatch(r"[0-9a-f]{64}", value) is not None


def _text(value):
    return isinstance(value, str) and bool(value.strip())


def _strict(obj, required, label, optional=()):
    _refuse(isinstance(obj, dict), "bad_spec", f"{label} must be an object")
    unknown = sorted(set(obj) - set(required) - set(optional))
    missing = [k for k in required if k not in obj]
    _refuse(not unknown and not missing, "bad_spec", f"{label}: unknown {unknown} missing {missing}")
    return obj


def _int(value, label, low, high):
    _refuse(type(value) is int and low <= value <= high, "bad_spec", f"{label} must be an int in {low}..{high}")
    return value


def _json_file(path, label):
    try:
        data = Path(path).read_bytes()

        def refuse_constant(token):
            raise ValueError(f"non-finite constant {token}")
        return json.loads(data.decode("utf-8-sig"), parse_constant=refuse_constant)
    except (OSError, ValueError) as error:
        raise ExecutorError("malformed_artifact", f"{label}: {error}") from error


def write_new(path, data, readonly=True):
    """Exclusive durable create. Never overwrites; the file is then marked read-only."""
    path = Path(path)
    path.parent.mkdir(parents=True, exist_ok=True)
    with open(path, "xb") as handle:
        handle.write(data)
        handle.flush()
        os.fsync(handle.fileno())
    if readonly:
        os.chmod(path, stat.S_IREAD)
    return sha256_bytes(data)


def json_bytes(value):
    return (json.dumps(value, indent=2, sort_keys=True, allow_nan=False) + "\n").encode("utf-8")


def write_json_new(path, value):
    return write_new(path, json_bytes(value))


def freeze_tree(path):
    for dirpath, _dirs, files in os.walk(path):
        for name in files:
            with contextlib.suppress(OSError):
                os.chmod(os.path.join(dirpath, name), stat.S_IREAD)


def tree_bytes(path):
    path = Path(path)
    try:
        if path.is_file():
            return path.stat().st_size
    except OSError:
        return 0
    total = 0
    for dirpath, _dirs, files in os.walk(path):
        for name in files:
            with contextlib.suppress(OSError):
                total += os.lstat(os.path.join(dirpath, name)).st_size
    return total


def call_bytes(inv):
    """Every retained byte of one call: native output, log, preview files and qualification side files.

    The per-call limit is enforced while running over exactly this set; orphan and early-failure accounting must
    charge the same set, or the global byte cap is under-counted."""
    inv = Path(inv)
    total = tree_bytes(inv / "out") + tree_bytes(inv / "stdout.log")
    for name in ("preview.json", "preview.stderr.log"):
        total += tree_bytes(inv / name)
    qual = inv / "qual"
    if qual.is_dir():
        total += sum(p.stat().st_size for p in qual.glob("*") if p.is_file() and p.name != "qualification-manifest.json")
    return total


def pid_alive(pid):
    if type(pid) is not int or pid <= 0:
        return False
    if os.name == "nt":
        import ctypes
        from ctypes import wintypes
        kernel = ctypes.WinDLL("kernel32", use_last_error=True)
        kernel.OpenProcess.argtypes = [wintypes.DWORD, wintypes.BOOL, wintypes.DWORD]
        kernel.OpenProcess.restype = wintypes.HANDLE
        kernel.GetExitCodeProcess.argtypes = [wintypes.HANDLE, ctypes.POINTER(wintypes.DWORD)]
        kernel.GetExitCodeProcess.restype = wintypes.BOOL
        kernel.CloseHandle.argtypes = [wintypes.HANDLE]
        kernel.CloseHandle.restype = wintypes.BOOL
        handle = kernel.OpenProcess(0x1000, False, pid)
        if not handle:
            error = ctypes.get_last_error()
            if error == 87:  # ERROR_INVALID_PARAMETER: no such process id.
                return False
            raise ExecutorError("process_status_unknown", f"cannot inspect pid {pid}: WinError {error}")
        try:
            code = wintypes.DWORD()
            if not kernel.GetExitCodeProcess(handle, ctypes.byref(code)):
                raise ExecutorError("process_status_unknown", f"cannot read pid {pid} exit code: WinError {ctypes.get_last_error()}")
            return code.value == 259
        finally:
            kernel.CloseHandle(handle)
    try:
        os.kill(pid, 0)
    except ProcessLookupError:
        return False
    except PermissionError:
        return True
    return True


def kill_tree(proc):
    try:
        if os.name == "nt":
            subprocess.run(["taskkill", "/F", "/T", "/PID", str(proc.pid)], stdout=subprocess.DEVNULL,
                           stderr=subprocess.DEVNULL, timeout=30, check=False)
        else:
            import signal
            os.killpg(proc.pid, signal.SIGKILL)
    except (OSError, subprocess.SubprocessError, ProcessLookupError):
        pass
    with contextlib.suppress(OSError):
        proc.kill()
    with contextlib.suppress(subprocess.SubprocessError):
        proc.wait(timeout=30)


# ------------------------------------------------------------------------- owned child processes

def run_owned(argv, *, cwd, env, stdout_path, stderr_path=None, timeout_seconds, byte_limit, measure,
              min_free_bytes, free_bytes, poll_seconds=0.05, on_launch=None, before_launch=None):
    """Run ``argv`` as a child this process owns, enforcing limits WHILE it runs.

    Returns {"status": exited|timeout|output_overrun|low_free_space|launch_failed, "returncode",
    "bytes_written", "elapsed"}. A limit breach kills the whole process tree. ``measure()`` returns
    the managed bytes so far; a zero ``byte_limit`` means the child must write zero managed bytes.
    """
    start = time.monotonic()
    deadline = start + max(0.0, timeout_seconds)
    stdout = open(stdout_path, "xb")
    try:
        stderr = open(stderr_path, "xb") if stderr_path else subprocess.STDOUT
    except BaseException:
        # Do not leak the already-open stdout handle if stderr cannot be created.
        stdout.close()
        raise
    proc = None
    try:
        kwargs = {"stdin": subprocess.DEVNULL, "stdout": stdout, "stderr": stderr, "cwd": str(cwd), "env": env}
        if os.name == "nt":
            kwargs["creationflags"] = getattr(subprocess, "CREATE_NO_WINDOW", 0) | \
                getattr(subprocess, "CREATE_NEW_PROCESS_GROUP", 0)
        else:
            kwargs["start_new_session"] = True
        if before_launch is not None:
            before_launch()  # durable intent: after this point a live child may exist whose pid is not yet recorded
        try:
            proc = subprocess.Popen(argv, **kwargs)
        except OSError as error:
            return {"status": "launch_failed", "returncode": None, "bytes_written": measure(),
                    "elapsed": time.monotonic() - start, "detail": str(error)}
        if on_launch:
            on_launch(proc.pid)
        status = "exited"
        while True:
            code = proc.poll()
            used = measure()
            if used > byte_limit:
                status = "output_overrun"
            elif free_bytes() < min_free_bytes:
                status = "low_free_space"
            elif code is None and time.monotonic() >= deadline:
                status = "timeout"
            if status != "exited" or code is not None:
                break
            time.sleep(poll_seconds)
        if status != "exited" and proc.poll() is None:
            kill_tree(proc)
        elif code is None:
            proc.wait()
        used = measure()
        if status == "exited" and used > byte_limit:
            status = "output_overrun"
        return {"status": status, "returncode": proc.returncode, "bytes_written": used,
                "elapsed": time.monotonic() - start}
    finally:
        # A failed launch receipt, measurement or polling operation must not
        # leave an unmonitored child running outside the executor's budgets.
        if proc is not None and proc.poll() is None:
            kill_tree(proc)
        stdout.close()
        if stderr_path:
            stderr.close()


# ----------------------------------------------------------------------------- spec / preflight

def load_spec(path):
    path = Path(path)
    try:
        raw = path.read_bytes()
        spec = json.loads(raw.decode("utf-8-sig"))
    except (OSError, ValueError) as error:
        raise ExecutorError("bad_spec", f"cannot read spec: {error}") from error
    _strict(spec, ("format", "schema_version", "artifacts", "reward_identity", "source_identities", "arm",
                   "horizon_ticks", "decision_interval_ticks", "teacher_seed", "native_call_bytes",
                   "tool_timeout_seconds", "tool_output_bytes", "max_reference_attempts",
                   "policy_scope"), "spec", optional=("authorization", "poll_interval_seconds", "plan_binding"))
    _refuse(spec["format"] == SPEC_FORMAT and spec["schema_version"] == 1, "bad_spec", "unsupported spec version")
    _strict(spec["artifacts"], ARTIFACTS, "artifacts")
    for name, entry in spec["artifacts"].items():
        _strict(entry, ("path", "sha256"), f"artifact {name}")
        _refuse(_text(entry["path"]) and _is_hex64(entry["sha256"]), "bad_spec", f"artifact {name}: path/sha256")
    _refuse(_text(spec["reward_identity"]) and spec["reward_identity"].startswith("ach-opening-reward:"),
            "bad_spec", "reward_identity must be an ach-opening-reward: identity")
    _strict(spec["source_identities"], NATIVE_IDENTITY_KEYS, "source_identities")
    _refuse(all(_text(v) for v in spec["source_identities"].values()), "bad_spec", "empty source identity")
    _refuse(spec["arm"] in ("baseline", "rolling", "protected"), "bad_spec", "unknown arm")
    _int(spec["horizon_ticks"], "horizon_ticks", 1, 9000)
    _int(spec["decision_interval_ticks"], "decision_interval_ticks", 1, 300)
    _refuse(spec["horizon_ticks"] // spec["decision_interval_ticks"] + 1 <= 256, "bad_spec",
            "investment trace would exceed 256 decision opportunities")
    _int(spec["teacher_seed"], "teacher_seed", 0, 2 ** 63 - 1)
    _int(spec["native_call_bytes"], "native_call_bytes", 0, 1 << 30)
    _int(spec["tool_timeout_seconds"], "tool_timeout_seconds", 1, 600)
    _int(spec["tool_output_bytes"], "tool_output_bytes", 1, 1 << 28)
    _int(spec["max_reference_attempts"], "max_reference_attempts", 1, 5)
    poll = spec.get("poll_interval_seconds", 0.05)
    _refuse(isinstance(poll, (int, float)) and not isinstance(poll, bool) and 0.001 <= poll <= 5,
            "bad_spec", "poll_interval_seconds must be within 0.001..5")
    _refuse(spec["policy_scope"] in (SHARED_POLICY_SCOPE, FIXED_OPPONENT_SCOPE), "bad_spec",
            "unsupported policy_scope")
    if "plan_binding" in spec:
        binding = _strict(spec["plan_binding"], PLAN_BINDING_KEYS, "plan_binding")
        _refuse(binding["capability"] == PREVIEW_CAPABILITY, "unsupported_capability",
                f"plan_binding capability must be {PREVIEW_CAPABILITY}")
        _refuse(binding["preview_schema_version"] in SUPPORTED_PREVIEW_SCHEMAS
                and type(binding["preview_schema_version"]) is int, "unsupported_capability",
                f"preview schema {binding['preview_schema_version']!r} is not one of {SUPPORTED_PREVIEW_SCHEMAS}")
        _int(binding["preview_timeout_seconds"], "preview_timeout_seconds", 1, 600)
        _int(binding["preview_output_bytes"], "preview_output_bytes", 1, 1 << 28)
    if "authorization" in spec:
        _refuse(isinstance(spec["authorization"], dict) and "registry_dir" not in spec["authorization"], "bad_spec",
                "the authorization registry is installation-managed and cannot be chosen by a spec")
        auth = _strict(spec["authorization"], ("contract_id", "objective", "authorized_by"), "authorization")
        _refuse(all(_text(v) for v in auth.values()), "bad_spec", "authorization fields must be non-empty text")
        _refuse(re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9._-]{0,127}", auth["contract_id"]) is not None, "bad_spec",
                "authorization contract_id must be a plain file-name-safe identifier")
    return spec, sha256_bytes(raw)


def _mutable_path(path):
    parts = {p.lower() for p in Path(path).parts}
    return "target" in parts


def verify_artifact(spec, name, *, label=None):
    """Existence, regular-file, no-symlink and exact SHA256; refuses mutable Cargo target paths."""
    entry = spec["artifacts"][name]
    path = Path(entry["path"])
    if name in EXECUTABLES:
        _refuse(path.is_absolute(), "mutable_source", f"{name}: executable path must be absolute (no PATH lookup)")
        _refuse(not _mutable_path(path), "mutable_source",
                f"{name}: a Cargo target directory is mutable; freeze a copy and register its hash")
    _refuse(path.is_file() and not path.is_symlink(), "missing_artifact", f"{label or name}: {path} is not a regular file")
    actual = sha256_file(path)
    _refuse(actual == entry["sha256"], "artifact_drift", f"{label or name}: sha256 {actual} != registered {entry['sha256']}")
    return path


def _default_verify_manifest():
    spec = importlib.util.spec_from_file_location("opening_layouts", HERE / "opening_layouts.py")
    module = importlib.util.module_from_spec(spec)
    sys.path.insert(0, str(HERE))
    try:
        spec.loader.exec_module(module)
    finally:
        with contextlib.suppress(ValueError):
            sys.path.remove(str(HERE))
    return module.verify_manifest


def _pilot_module():
    sys.path.insert(0, str(HERE))
    try:
        import opening_pilot_plan
    finally:
        with contextlib.suppress(ValueError):
            sys.path.remove(str(HERE))
    return opening_pilot_plan


def layout_index(manifest, manifest_dir):
    """orientation id -> record. Reads only fields the whole-layout generator guarantees."""
    index = {}
    wholes = {w["layout_id"]: w for w in manifest.get("whole_layouts", [])}
    for rec in manifest.get("layouts", []):
        whole = wholes.get(rec["layout_id"])
        _refuse(whole is not None and isinstance(rec.get("configs"), dict), "layout_manifest_invalid",
                f"orientation {rec.get('id')} lacks its whole layout or configs")
        index[rec["id"]] = {"orientation_id": rec["id"], "layout_id": rec["layout_id"], "split": rec["split"],
                            "configs": rec["configs"], "map": whole["map"], "manifest_dir": str(manifest_dir)}
    return index


def preflight(spec_path, plan_dir, *, mode="check_only", verify_manifest=None, free_bytes=None):
    """Read-only and process-free: refuses before anything is reserved, written or launched."""
    _refuse(mode in MODES, "bad_mode", f"mode must be one of {MODES}")
    spec, spec_sha = load_spec(spec_path)
    plan_dir = Path(plan_dir)
    plan_path = plan_dir / "pilot-plan.json"
    _refuse(plan_path.is_file() and (plan_dir / "calls.jsonl").is_file(), "missing_artifact",
            "pilot plan directory lacks pilot-plan.json/calls.jsonl")
    plan = _json_file(plan_path, "pilot plan")
    pilot = _pilot_module()
    try:
        _refuse(plan == pilot.build_plan(plan["contract"]), "plan_mismatch", "pilot plan is not its own frozen contract")
    except (pilot.PlanError, KeyError, TypeError) as error:
        raise ExecutorError("plan_mismatch", str(error)) from error
    contract = plan["contract"]
    if mode == "execute":
        auth = spec.get("authorization")
        _refuse(auth is not None and all(_text(v) for v in auth.values()), "unauthorized",
                "execute mode needs an authorization block naming a NEW contract id, objective and authority")
        _refuse(auth["contract_id"].strip().lower() not in FORBIDDEN_CONTRACT_IDS, "unauthorized",
                f"{auth['contract_id']} is an exhausted native contract; a new bounded contract is required")
    paths = {name: verify_artifact(spec, name) for name in ARTIFACTS}
    if "plan_binding" in spec:
        # Process-free, write-free: the frozen native executable must at least contain the preview capability.
        data = paths["native_executable"].read_bytes()
        _refuse(all(marker in data for marker in PREVIEW_MARKERS), "unsupported_capability",
                "the frozen native executable does not advertise the --preview / effective_plan capability")
    # Bind the plan's caller-supplied contract identities to the real bytes.
    contracts = contract["contracts"]
    for key, needle, label in (("layout", spec["artifacts"]["layout_manifest"]["sha256"], "layout manifest sha256"),
                               ("reward", spec["reward_identity"], "reward identity"),
                               ("model", spec["artifacts"]["initial_actor"]["sha256"], "initial actor sha256"),
                               ("catalog", spec["artifacts"]["catalog"]["sha256"], "catalog sha256"),
                               ("source", spec["artifacts"]["native_executable"]["sha256"], "native executable sha256")):
        _refuse(needle in contracts[key], "plan_mismatch", f"plan contracts.{key} must embed the registered {label}")
    reward = _json_file(paths["reward_contract"], "reward contract")
    _refuse(isinstance(reward, dict) and reward.get("horizon_work") in ("require_terminal", "allow_recorded_wip"),
            "malformed_artifact", "reward contract lacks an explicit horizon_work policy")
    ppo = _json_file(paths["ppo_config"], "ppo config")
    _refuse(isinstance(ppo, dict) and ppo.get("reward_contract") == spec["reward_identity"], "plan_mismatch",
            "PPO config reward_contract differs from the registered reward identity")
    checkpoint = _json_file(paths["initial_checkpoint"], "initial checkpoint")
    actor = _json_file(paths["initial_actor"], "initial actor")
    _refuse(isinstance(checkpoint, dict) and checkpoint.get("actor") == actor, "artifact_drift",
            "initial checkpoint's embedded actor differs from the registered initial actor")
    _refuse(checkpoint.get("config") == ppo, "artifact_drift", "initial checkpoint config differs from the PPO config")
    budget = checkpoint.get("budget", {})
    _refuse(isinstance(budget, dict) and budget.get("reserved") == budget.get("completed", 0) + budget.get("failed", 0)
            and type(budget.get("max_episodes")) is int, "malformed_artifact",
            "initial checkpoint has outstanding reservations or no budget")
    _refuse(budget["max_episodes"] <= contract["budget"]["max_learning_episodes"], "plan_mismatch",
            "optimizer episode budget exceeds the plan's learning-episode cap")
    # Layouts: the manifest must reproduce and every planned orientation must be natively qualified.
    manifest_path = paths["layout_manifest"]
    manifest = _json_file(manifest_path, "layout manifest")
    _refuse(isinstance(manifest, dict) and manifest.get("schema") == "ach-opening-layouts-v1", "layout_manifest_invalid",
            "unknown layout manifest schema")
    verify = verify_manifest or _default_verify_manifest()
    try:
        problems = verify(manifest_path)
    except Exception as error:  # the delivered verifier assumes a well-formed generator manifest
        raise ExecutorError("layout_manifest_invalid", f"verify_manifest could not run: {error!r}") from error
    _refuse(not problems, "layout_manifest_invalid", "; ".join(problems[:5]))
    acceptance = {a["id"]: a for a in manifest.get("acceptance", [])}
    _refuse(acceptance.get("AR-01", {}).get("status") == "passed", "layout_manifest_invalid", "AR-01 parity not passed")
    index = layout_index(manifest, manifest_path.parent)
    qualification = _json_file(paths["layout_qualification"], "layout qualification")
    _strict(qualification, ("format", "schema_version", "manifest_sha256", "native_contract_id", "objective",
                            "executable_sha256", "qualified_orientations", "checks"), "layout qualification")
    _refuse(qualification["format"] == LAYOUT_QUALIFICATION_FORMAT and qualification["schema_version"] == 1,
            "unqualified_layout", "unsupported layout qualification receipt")
    _refuse(qualification["manifest_sha256"] == spec["artifacts"]["layout_manifest"]["sha256"], "unqualified_layout",
            "qualification receipt is for a different layout manifest")
    _refuse(qualification["executable_sha256"] == spec["artifacts"]["native_executable"]["sha256"], "unqualified_layout",
            "qualification was recorded for a different native executable")
    _refuse(_text(qualification["native_contract_id"]) and _text(qualification["objective"]) and
            qualification["native_contract_id"].strip().lower() not in FORBIDDEN_CONTRACT_IDS, "unqualified_layout",
            "qualification must name a NEW bounded native contract and objective")
    _refuse(all(qualification["checks"].get(c) == "passed" for c in QUALIFICATION_CHECKS), "unqualified_layout",
            f"qualification checks {QUALIFICATION_CHECKS} must all be passed")
    qualified = set(qualification["qualified_orientations"])
    for plan_split, manifest_split in SPLIT_MAP.items():
        ids = contract["splits"][plan_split]
        for oid in ids:
            record = index.get(oid)
            _refuse(record is not None, "plan_mismatch", f"plan layout {oid} is not a manifest orientation id")
            _refuse(record["split"] == manifest_split, "plan_mismatch",
                    f"{oid} is {record['split']} in the manifest but {plan_split} in the plan")
            _refuse(oid in qualified, "unqualified_layout", f"{oid} is not natively qualified")
            _refuse(spec["arm"] in record["configs"], "plan_mismatch", f"{oid} has no {spec['arm']} config")
        layouts = {index[o]["layout_id"] for o in ids}
        mates = {o for o, r in index.items() if r["layout_id"] in layouts}
        _refuse(mates == set(ids), "plan_mismatch", f"{plan_split} must contain both orientations of each whole layout")
    free = (free_bytes or (lambda: shutil.disk_usage(plan_dir).free))()
    _refuse(free >= contract["budget"]["min_free_bytes"], "low_free_space", "free space is below the plan floor")
    return {"ok": True, "mode": mode, "spec_sha256": spec_sha, "plan_contract_sha256": plan["contract_sha256"],
            "artifacts_verified": sorted(ARTIFACTS), "orientations_qualified": sorted(
                o for ids in contract["splits"].values() for o in ids),
            "launched_processes": 0, "files_written": 0,
            "limitations": list(_scope_limitations(spec)),
            "plan_binding": spec.get("plan_binding")}


# --------------------------------------------------------------------------------- journal / lock

class _Lock:
    """Non-blocking exclusive OS lock held for the executor's lifetime (one writer per run)."""

    def __init__(self, path):
        self.handle = open(path, "a+b")
        try:
            self.handle.seek(0, os.SEEK_END)
            if self.handle.tell() == 0:
                self.handle.write(b"0")
                self.handle.flush()
            self.handle.seek(0)
            if os.name == "nt":
                import msvcrt
                msvcrt.locking(self.handle.fileno(), msvcrt.LK_NBLCK, 1)
            else:
                import fcntl
                fcntl.flock(self.handle.fileno(), fcntl.LOCK_EX | fcntl.LOCK_NB)
        except OSError as error:
            self.handle.close()
            raise ExecutorError("executor_busy", "another executor owns this run") from error

    def release(self):
        if self.handle.closed:
            return
        with contextlib.suppress(OSError):
            self.handle.seek(0)
            if os.name == "nt":
                import msvcrt
                msvcrt.locking(self.handle.fileno(), msvcrt.LK_UNLCK, 1)
        self.handle.close()


class Journal:
    """Hash-chained append-only executor journal; fsynced before the action it announces."""

    def __init__(self, path, anchor):
        self.path = Path(path)
        self.anchor = anchor
        self.previous = anchor
        self.count = 0
        if self.path.exists():
            self.read()

    def read(self):
        events = []
        previous = self.anchor
        data = self.path.read_bytes() if self.path.exists() else b""
        _refuse(not data or data.endswith(b"\n"), "journal_corrupt", "interrupted journal tail")
        for line in data.splitlines():
            try:
                entry = json.loads(line)
                body = {"event": entry["event"], "previous_sha256": previous}
                ok = entry == dict(body, sha256=digest(body))
            except (KeyError, TypeError, ValueError):
                ok = False
            _refuse(ok, "journal_corrupt", "broken journal hash chain")
            previous = entry["sha256"]
            events.append(entry["event"])
        self.previous, self.count = previous, len(events)
        return events

    def append(self, event):
        body = {"event": event, "previous_sha256": self.previous}
        entry = dict(body, sha256=digest(body))
        with open(self.path, "ab") as handle:
            handle.write((canonical(entry) + "\n").encode("utf-8"))
            handle.flush()
            os.fsync(handle.fileno())
        self.previous, self.count = entry["sha256"], self.count + 1
        return entry["sha256"]


# ------------------------------------------------------------------------------------- executor

class PilotExecutor:
    """Sequential, resumable driver. Construct with mode="execute" to allow any child launch."""

    def __init__(self, plan_dir, spec_path, *, mode="check_only", clock=time.time, free_bytes=None,
                 launcher=None, verify_manifest=None, pair_key_fn=None, environ=None, registry_dir=None):
        self.plan_dir = Path(plan_dir)
        self.registry_dir = Path(registry_dir) if registry_dir is not None else DEFAULT_REGISTRY_DIR  # test seam
        self.mode = mode
        self.clock = clock
        self.free_bytes = free_bytes or (lambda: shutil.disk_usage(self.plan_dir).free)
        self.launcher = dict(launcher or {})  # test seam only: argv prefixes such as [sys.executable]
        self.pair_key_fn = pair_key_fn
        self.report = preflight(spec_path, plan_dir, mode=mode, verify_manifest=verify_manifest,
                                free_bytes=self.free_bytes)
        self.spec, self.spec_sha = load_spec(spec_path)
        self.bound = "plan_binding" in self.spec
        self.limitations = _scope_limitations(self.spec)
        self.paths = {n: Path(self.spec["artifacts"][n]["path"]) for n in ARTIFACTS}
        self.plan = _json_file(self.plan_dir / "pilot-plan.json", "pilot plan")
        self.contract = self.plan["contract"]
        self.manifest_path = self.paths["layout_manifest"]
        self.manifest = _json_file(self.manifest_path, "layout manifest")
        self.layouts = layout_index(self.manifest, self.manifest_path.parent)
        self.ppo = _json_file(self.paths["ppo_config"], "ppo config")
        self._pilot = _pilot_module()
        self.ledger = None
        self.journal = None
        self._lock = None
        self._fnv = {}
        self._environ = dict(os.environ if environ is None else environ)
        if mode == "execute":
            self._open_for_execute(Path(spec_path))

    # ---- lifecycle
    def _open_for_execute(self, spec_path):
        self._lock = _Lock(self.plan_dir / "executor.lock")
        try:
            saved = self.plan_dir / "executor-spec.json"
            raw = spec_path.read_bytes()
            first = not saved.exists()
            if first:
                write_new(saved, raw)
            _refuse(saved.read_bytes() == raw, "changed_contract", "the exact frozen executor spec is required on resume")
            self.journal = Journal(self.plan_dir / "journal.jsonl", self.plan["contract_sha256"])
            self.ledger = self._pilot.PilotLedger(self.plan_dir / "pilot-plan.json", self.contract, clock=self.clock,
                                            free_bytes=self.free_bytes)
            if self.journal.count == 0:
                self.journal.append({"kind": "start", "spec_sha256": self.spec_sha,
                                     "plan_contract_sha256": self.plan["contract_sha256"],
                                     "limitations": list(self.limitations)})
                self.journal.append(dict({"kind": "checkpoint"}, **self._describe_checkpoint(
                    self.paths["initial_checkpoint"], self.paths["initial_actor"], origin="initial", sequence=0)))
            self._pin_authorization()
            self._env_check()
        except BaseException:
            self.close()
            raise

    def _pin_authorization(self):
        """Bind the authorized contract id to THIS plan directory and its immutable ledger start, once, durably.

        The registry lives outside the plan directory, so a copied directory or a regenerated plan (same frozen
        contract, new start event) is refused instead of silently opening a second budget. A deliberate move needs
        the registry record to be removed by the same authority that created it.
        """
        auth = self.spec["authorization"]
        registry = self.registry_dir
        plan_dir = os.path.normcase(str(self.plan_dir.resolve()))
        registry_norm = os.path.normcase(str(registry.resolve()))
        _refuse(not Path(plan_dir).is_relative_to(registry_norm) and not Path(registry_norm).is_relative_to(plan_dir),
                "bad_spec", "the authorization registry must be a directory separate from the plan directory")
        with (self.plan_dir / "calls.jsonl").open("rb") as handle:
            start = json.loads(handle.readline().decode("utf-8"))
        _refuse(isinstance(start.get("sha256"), str) and _is_hex64(start["sha256"]), "ledger_corrupt",
                "the ledger start event has no hash")
        record = {"format": "opening-pilot-authorization", "schema_version": 1, "contract_id": auth["contract_id"],
                  "plan_dir": plan_dir, "plan_contract_sha256": self.plan["contract_sha256"],
                  "ledger_start_sha256": start["sha256"]}
        path = registry / f"{auth['contract_id']}.json"
        try:
            write_json_new(path, record)
        except FileExistsError:
            pass
        found = _json_file(path, "authorization registry record")
        _refuse(found == record, "authorization_ledger_mismatch",
                f"contract {auth['contract_id']} is already bound to another plan directory or ledger start; "
                "a copied or regenerated plan cannot open a second budget")
        if not any(event["kind"] == "authorization_pinned" for event in self.journal.read()):
            self.journal.append({"kind": "authorization_pinned", "contract_id": auth["contract_id"],
                                 "ledger_start_sha256": start["sha256"]})

    def close(self):
        if self._lock:
            self._lock.release()
            self._lock = None

    def __enter__(self):
        return self

    def __exit__(self, *exc):
        self.close()

    def _env_check(self):
        """Verify the frozen reward identity with the frozen evidence executable (read-only child)."""
        marker = self.plan_dir / "reward-identity.verified"
        if marker.exists():
            return
        inv = self.plan_dir / "startup"
        inv.mkdir(exist_ok=True)
        out = inv / "reward-id.stdout"
        if out.exists():
            out = inv / f"reward-id.{int(self.clock() * 1000)}.stdout"
        result = self._tool("evidence", ["reward-id", "--reward", str(self.paths["reward_contract"])], out,
                            out.with_suffix(".stderr"))
        _refuse(result["status"] == "exited" and result["returncode"] == 0, "tool_failed",
                "ach-opening-evidence reward-id failed")
        _refuse(out.read_text(encoding="utf-8").strip() == self.spec["reward_identity"], "plan_mismatch",
                "frozen reward contract does not produce the registered reward identity")
        write_new(marker, (self.spec["reward_identity"] + "\n").encode())

    def _require_execute(self):
        _refuse(self.mode == "execute", "check_only", "CheckOnly mode never launches a process or reserves a budget")

    # ---- frozen artifacts / identities
    def _verify_frozen(self):
        for name in EXECUTABLES + ("initial_checkpoint", "initial_actor", "teacher_actor", "catalog", "reward_contract"):
            verify_artifact(self.spec, name)
        cur = self.current()
        _refuse(sha256_file(cur["checkpoint_path"]) == cur["checkpoint_sha256"], "artifact_drift",
                "current checkpoint changed after it was published")
        _refuse(sha256_file(cur["actor_path"]) == cur["actor_sha256"], "artifact_drift",
                "current actor changed after it was published")

    def _fnv_of(self, path):
        data = Path(path).read_bytes()
        key = sha256_bytes(data)
        if key not in self._fnv:
            self._fnv[key] = fnv1a64_bytes(data)
        return self._fnv[key]

    def _describe_checkpoint(self, checkpoint_path, actor_path, *, origin, sequence):
        data = Path(checkpoint_path).read_bytes()
        state = json.loads(data.decode("utf-8"))
        actor_bytes = Path(actor_path).read_bytes()
        _refuse(state["actor"] == json.loads(actor_bytes.decode("utf-8")), "artifact_drift",
                "checkpoint embeds a different actor than actor.json")
        return {"origin": origin, "sequence": sequence, "checkpoint_path": str(checkpoint_path),
                "actor_path": str(actor_path), "checkpoint_sha256": sha256_bytes(data),
                "actor_sha256": sha256_bytes(actor_bytes), "update_index": state["updates"],
                "budget": dict(state["budget"]), "artifact_kinds": {
                    "optimizer_continuation": str(checkpoint_path), "actor_warm_start": str(actor_path)}}

    # ---- journal-derived state
    def events(self):
        _refuse(self.journal is not None, "check_only", "no journal in CheckOnly mode")
        return self.journal.read()

    def _state(self):
        st = {"checkpoint": None, "checkpoints": 0, "intents": {}, "episodes": {}, "invocations": {},
              "references": {}, "reference_attempts": {}, "evaluations": {}, "updates": 0, "locked": None,
              "previews": {}}
        for ev in self.events():
            kind = ev["kind"]
            if kind == "checkpoint":
                st["checkpoint"] = ev
                st["checkpoints"] += 1
                if ev["origin"] in st["intents"]:
                    st["intents"][ev["origin"]]["state"] = "done"
            elif kind == "optimizer_intent":
                st["intents"][ev["op_id"]] = dict(ev, state="intent")
            elif kind == "optimizer_launching":
                st["intents"][ev["op_id"]]["launching"] = True
            elif kind == "optimizer_launched":
                st["intents"][ev["op_id"]]["pid"] = ev["pid"]
            elif kind == "optimizer_child_done":
                st["intents"][ev["op_id"]]["child_result"] = ev["result"]
            elif kind == "optimizer_failed":
                st["intents"][ev["op_id"]]["state"] = "failed"
            elif kind == "optimizer_abandoned":
                st["intents"][ev["op_id"]]["state"] = "abandoned"
            elif kind == "episode_reserved":
                st["episodes"][ev["episode_id"]] = dict(ev, state="ledger_reserved", slot=False, slot_failed=False)
            elif kind == "slot_reserved":
                st["episodes"][ev["episode_id"]]["slot"] = True
                st["episodes"][ev["episode_id"]]["state"] = "slot_reserved"
            elif kind == "registered":
                st["invocations"][ev["invocation_id"]] = dict(ev, outcome=None, pid=None)
                if ev["purpose"] == "reference":
                    key = ev["identity_sha256"]
                    st["reference_attempts"][key] = st["reference_attempts"].get(key, 0) + 1
                if ev.get("episode_id"):
                    st["episodes"][ev["episode_id"]]["state"] = "registered"
                    st["episodes"][ev["episode_id"]]["invocation_id"] = ev["invocation_id"]
            elif kind == "launching":
                st["invocations"][ev["invocation_id"]]["launching"] = True
            elif kind == "launched":
                st["invocations"][ev["invocation_id"]]["pid"] = ev["pid"]
            elif kind == "preview_launched":
                st["previews"][ev["invocation_id"]] = ev["pid"]
            elif kind == "preview_failed":
                # The call and its learning slot are spent; a reference attempt counts even though no native run began.
                if ev["purpose"] == "reference":
                    st["reference_attempts"][ev["identity_sha256"]] = st["reference_attempts"].get(ev["identity_sha256"], 0) + 1
            elif kind == "outcome":
                if ev["invocation_id"] in st["invocations"]:
                    st["invocations"][ev["invocation_id"]]["outcome"] = ev
            elif kind == "episode_ready":
                st["episodes"][ev["episode_id"]].update(state="ready", evidence_path=ev["evidence_path"],
                                                        evidence_sha256=ev["evidence_sha256"])
            elif kind == "episode_failed":
                st["episodes"][ev["episode_id"]].update(state="failed", reason=ev["reason"])
            elif kind == "slot_failed":
                st["episodes"][ev["episode_id"]]["slot_failed"] = True
            elif kind == "episodes_consumed":
                for eid in ev["episode_ids"]:
                    st["episodes"][eid]["state"] = "consumed"
                st["updates"] += 1
            elif kind == "reference_cached":
                st["references"][ev["identity_sha256"]] = ev
            elif kind == "evaluation_done":
                st["evaluations"][ev["evaluation_id"]] = ev
            elif kind == "held_out_locked":
                st["locked"] = ev["selection_id"]
        return st

    def current(self):
        return self._state()["checkpoint"]

    # ---- child tools (evidence / learn)
    def _env(self):
        # No Cargo variables reach any child: nothing here may build or resolve source.
        return {k: v for k, v in self._environ.items()
                if not k.upper().startswith(("CARGO", "RUSTUP", "RUSTFLAGS", "RUSTC"))}

    def _argv(self, which, args):
        exe = {"native": "native_executable", "evidence": "evidence_executable", "learn": "learn_executable"}[which]
        return [*self.launcher.get(which, []), str(self.paths[exe]), *args]

    def _tool(self, which, args, stdout_path, stderr_path):
        self._require_execute()
        stdout_path, stderr_path = Path(stdout_path), Path(stderr_path)
        limit = self.spec["tool_output_bytes"]
        remaining = self.ledger.snapshot()["deadline"] - self.clock()
        _refuse(remaining > 0, "deadline", "original campaign wall budget exhausted before tool launch")
        op_id = None
        if which == "learn" and args[0] in ("reserve", "update", "fail"):
            out = Path(args[args.index("--out") + 1]).resolve()
            matches = [key for key, value in self._state()["intents"].items()
                       if value["state"] == "intent" and Path(value["out_dir"]).resolve() == out]
            _refuse(len(matches) == 1, "optimizer_untracked", "optimizer launch needs its exact durable intent")
            op_id = matches[0]

        def measure():
            return sum(tree_bytes(p) for p in (stdout_path, stderr_path) if p.exists())
        result = run_owned(self._argv(which, args), cwd=self.plan_dir, env=self._env(), stdout_path=stdout_path,
                         stderr_path=stderr_path, timeout_seconds=min(self.spec["tool_timeout_seconds"], remaining),
                         byte_limit=limit, measure=measure, min_free_bytes=self.contract["budget"]["min_free_bytes"],
                         free_bytes=self.free_bytes, poll_seconds=self.spec.get("poll_interval_seconds", 0.05),
                         before_launch=(lambda: self.journal.append({"kind": "optimizer_launching", "op_id": op_id})) if op_id else None,
                         on_launch=(lambda pid: self.journal.append({"kind": "optimizer_launched", "op_id": op_id, "pid": pid})) if op_id else None)
        if op_id:
            self.journal.append({"kind": "optimizer_child_done", "op_id": op_id, "result": result})
        return result

    # ---- optimizer operations (always into NEW checkpoint directories)
    def _optimizer(self, op, extra_args, expect, episodes=None, update_inputs=None):
        self._require_execute()
        self._verify_frozen()
        state = self._state()
        cur = state["checkpoint"]
        seq = len(state["intents"]) + 1
        op_id = f"opt-{seq:04d}-{op}"
        out = self.plan_dir / "checkpoints" / op_id
        _refuse(not out.exists(), "immutable_output", f"{out} already exists; checkpoints are never overwritten")
        logs = self.plan_dir / "checkpoints" / "logs"
        logs.mkdir(parents=True, exist_ok=True)
        before = cur["checkpoint_sha256"]
        intent = {"kind": "optimizer_intent", "op_id": op_id, "op": op, "out_dir": str(out),
                  "input_checkpoint_sha256": before, "expect": expect, "process_tracking_version": 1}
        if episodes is not None:
            intent["episodes"] = sorted(episodes)  # lets a restart prove WHICH slots this call already spent
        if update_inputs is not None:
            intent["update_inputs"] = update_inputs
        self.journal.append(intent)
        args = [op, "--checkpoint", str(Path(cur["checkpoint_path"]).resolve()), *extra_args, "--out", str(out)]
        result = self._tool("learn", args, logs / f"{op_id}.stdout", logs / f"{op_id}.stderr")
        if result["status"] != "exited" or result["returncode"] != 0:
            self.journal.append({"kind": "optimizer_failed", "op_id": op_id, "result": result})
            raise ExecutorError("optimizer_failed", f"ach-opening-learn {op}: {result}")
        try:
            new = self._adopt_optimizer_output(op_id, op, out, cur, expect)
        except ExecutorError:
            self.journal.append({"kind": "optimizer_failed", "op_id": op_id, "result": "unverifiable output"})
            raise
        return new

    def _adopt_optimizer_output(self, op_id, op, out, cur, expect):
        if op == "update":
            intent = self._state()["intents"][op_id]
            update_previous = self._verify_update_inputs(intent)
            _refuse(cur["checkpoint_sha256"] == intent["input_checkpoint_sha256"], "update_unverified",
                    "cannot adopt an update onto a different checkpoint lineage")
        files = {n: out / n for n in ("checkpoint.json", "actor.json", "receipt.json")}
        _refuse(all(p.is_file() for p in files.values()), "optimizer_output_invalid", f"{out} is incomplete")
        freeze_tree(out)
        _refuse(sha256_file(cur["checkpoint_path"]) == cur["checkpoint_sha256"], "immutable_output",
                "the input checkpoint changed during the optimizer call")
        receipt = json.loads(files["receipt.json"].read_text(encoding="utf-8"))
        if op == "update":
            self._verify_update_receipt_sources(receipt, intent, update_previous)
        _refuse(receipt.get("schema") == "ach-opening-learn-receipt-v1" and receipt.get("command") == op
                and receipt.get("scope") == "offline_optimizer_only", "optimizer_output_invalid", "unexpected receipt")
        ck = self._describe_checkpoint(files["checkpoint.json"], files["actor.json"], origin=op_id,
                                       sequence=cur["sequence"] + 1)
        _refuse(receipt["checkpoint_identity"] == self._fnv_of(files["checkpoint.json"])
                and receipt["actor_identity"] == self._fnv_of(files["actor.json"]), "optimizer_output_invalid",
                "receipt identities differ from the published bytes")
        _refuse(receipt["update_index"] == ck["update_index"], "optimizer_output_invalid", "update index mismatch")
        prev, now = cur["budget"], ck["budget"]
        want = dict(prev)
        for field, delta in expect["budget_delta"].items():
            want[field] = prev[field] + delta
        _refuse(now == want, "optimizer_output_invalid", f"budget {now} != expected {want}")
        _refuse(ck["update_index"] == cur["update_index"] + expect["update_delta"], "optimizer_output_invalid",
                "unexpected update index advance")
        if expect["update_delta"] == 0:
            _refuse(ck["actor_sha256"] == cur["actor_sha256"], "optimizer_output_invalid",
                    "reserve/fail must not change the actor")
        ck["learning"] = receipt["learning"]
        ck["receipt_sha256"] = sha256_file(files["receipt.json"])
        self.journal.append(dict({"kind": "checkpoint"}, **ck))  # also marks the intent done
        return ck

    def _reserve_slots(self, count):
        return self._optimizer("reserve", ["--count", str(count)],
                               {"budget_delta": {"reserved": count}, "update_delta": 0})

    def _fail_slots(self, count, episodes=None):
        return self._optimizer("fail", ["--count", str(count)],
                               {"budget_delta": {"failed": count}, "update_delta": 0}, episodes=episodes)

    # ---- layouts / seeds / identities
    def _orientation(self, orientation_id):
        record = self.layouts.get(orientation_id)
        _refuse(record is not None, "unknown_layout", f"{orientation_id} is not a manifest orientation")
        return record

    def _pair_identity(self, orientation_id, focal_side, simulator_seed):
        record = self._orientation(orientation_id)
        _refuse(focal_side in (0, 1) and type(focal_side) is int, "bad_job", "focal_side must be explicit 0 or 1")
        _refuse(type(simulator_seed) is int and 0 <= simulator_seed < 2 ** 64, "bad_job", "invalid simulator seed")
        cfg = record["configs"][self.spec["arm"]]
        pair = {"source": self.contract["contracts"]["source"], "layout_manifest_sha256": self.spec["artifacts"]["layout_manifest"]["sha256"],
                "orientation_id": orientation_id, "layout_id": record["layout_id"], "arm": self.spec["arm"],
                "scenario_template_sha256": cfg["sha256"], "map_sha256": record["map"]["sha256"],
                "catalog_sha256": self.spec["artifacts"]["catalog"]["sha256"],
                "native_executable_sha256": self.spec["artifacts"]["native_executable"]["sha256"],
                "simulator_seed": simulator_seed, "horizon_ticks": self.spec["horizon_ticks"],
                "decision_interval_ticks": self.spec["decision_interval_ticks"], "focal_side": focal_side,
                "reward_identity": self.spec["reward_identity"]}
        if self.spec["policy_scope"] == FIXED_OPPONENT_SCOPE:
            template = Path(record["manifest_dir"]) / cfg["path"]
            _refuse(template.is_file() and sha256_file(template) == cfg["sha256"], "artifact_drift", "source template drift")
            _, opponent = _fixed_opponent_scenario(_json_file(template, "layout config"), focal_side,
                {"behavior": "teacher", "seed": self.spec["teacher_seed"]}, self.spec["decision_interval_ticks"])
            pair.update(policy_scope=FIXED_OPPONENT_SCOPE, fixed_opponent=opponent)
        return pair

    def _reference_identity(self, pair):
        return dict(pair, behavior="teacher", teacher_seed=self.spec["teacher_seed"],
                    teacher_actor_sha256=self.spec["artifacts"]["teacher_actor"]["sha256"])

    def _pair_key(self, pair):
        if self.pair_key_fn:
            return self.pair_key_fn(pair)
        slug = re.sub(r"[^A-Za-z0-9.]+", "-", pair["orientation_id"])[:60]
        return f"{slug}.s{pair['simulator_seed']}.f{pair['focal_side']}.{digest(pair)[:16]}"

    # ---- one native call (reference / learning / evaluation share this path)
    def _native_call(self, *, purpose, invocation_id, behavior, pair, action_seed, actor_update_index, actor_path,
                     actor_sha256, episode_id=None, identity_sha256=None, capture=False, extra=None):
        """Reserve -> register (fsync) -> launch owned child -> measure -> convert -> account. Never raises
        for a failed run: returns the terminal outcome; the reservation stays spent."""
        _refuse(ID_PATTERN.match(invocation_id), "bad_job", "invalid invocation id")
        self._verify_frozen()  # drift refuses BEFORE anything is reserved
        pilot = self._pilot
        orientation_id = pair["orientation_id"]
        record = self._orientation(orientation_id)
        try:
            reservation = self.ledger.reserve_call(invocation_id, purpose, orientation_id, pair["simulator_seed"],
                                                   episode_id=episode_id, capture=capture,
                                                   estimated_bytes=self.spec["native_call_bytes"])
        except pilot.PlanError as error:
            raise ExecutorError("ledger_refused", str(error)) from error
        inv = self.plan_dir / "invocations" / invocation_id
        pair_key = self._pair_key(pair)
        registration = None
        try:
            registration = self._register(inv, reservation, purpose, behavior, pair, pair_key, action_seed,
                                          actor_update_index, actor_path, actor_sha256, episode_id, identity_sha256,
                                          extra or {})
        except PreviewFailure as error:
            return self._preview_failed(error, invocation_id, purpose, identity_sha256, episode_id, inv)
        except BaseException as error:
            # The ledger reservation is already durable; account it as a failed call, never refund.
            self._finish(invocation_id, "failed", call_bytes(inv), f"registration_failed: {error}", episode_id, inv)
            if isinstance(error, ExecutorError):
                return {"status": "failed", "reason": "registration_failed", "detail": str(error),
                        "invocation_id": invocation_id}
            raise
        return self._run_registered(inv, registration, reservation, record)

    def _preview_failed(self, error, invocation_id, purpose, identity_sha256, episode_id, inv):
        """A bound call failed before any native World: the reserved call and learning slot stay spent."""
        reason = f"preview_{error.reason}"
        outcome = {"format": "opening-pilot-outcome", "invocation_id": invocation_id, "status": error.status,
                   "reason": reason, "detail": str(error), "process": error.process, "bytes_written": error.bytes_written,
                   "native_world_launched": False, "artifact_kinds": ARTIFACT_KINDS}
        if inv.is_dir():
            write_json_new(inv / "outcome.json", outcome)
            freeze_tree(inv)
        self.journal.append({"kind": "preview_failed", "invocation_id": invocation_id, "purpose": purpose,
                             "identity_sha256": identity_sha256, "episode_id": episode_id, "reason": reason})
        self._finish(invocation_id, error.status, error.bytes_written, reason, episode_id, inv)
        return outcome

    def _preview(self, inv, scenario, reservation, copies):
        """Bounded ``ach-opening --preview`` of the exact scenario, owned like every other child."""
        binding = self.spec["plan_binding"]
        stdout, stderr = inv / "preview.json", inv / "preview.stderr.log"
        limit = min(binding["preview_output_bytes"], reservation["max_output_bytes"])
        remaining = min(binding["preview_timeout_seconds"], reservation["deadline"] - self.clock())
        if remaining <= 0:
            raise PreviewFailure("wall_timeout", "no wall time left in the call reservation for the preview", status="timeout")

        def measure():
            return sum(tree_bytes(p) for p in (stdout, stderr) if p.exists())
        self._verify_frozen()
        run = run_owned([*self.launcher.get("native", []), str(self.paths["native_executable"]), "--preview", str(scenario)],
                        cwd=inv, env=self._env(), stdout_path=stdout, stderr_path=stderr, timeout_seconds=remaining,
                        byte_limit=limit, measure=measure, min_free_bytes=self.contract["budget"]["min_free_bytes"],
                        free_bytes=self.free_bytes, poll_seconds=self.spec.get("poll_interval_seconds", 0.05),
                        on_launch=lambda pid: self.journal.append(
                            {"kind": "preview_launched", "invocation_id": inv.name, "pid": pid}))
        used = run["bytes_written"]
        if run["status"] == "timeout":
            raise PreviewFailure("wall_timeout", "preview exceeded its wall budget", status="timeout", bytes_written=used, process=run)
        if run["status"] in ("output_overrun", "low_free_space", "launch_failed"):
            raise PreviewFailure(run["status"], f"preview child {run['status']}", bytes_written=used, process=run)
        if run["returncode"] != 0:
            raise PreviewFailure("nonzero_exit", f"preview exited with {run['returncode']}", bytes_written=used, process=run)
        raw = stdout.read_bytes()

        def refuse_constant(token):
            raise ValueError(f"non-finite JSON constant {token}")
        try:
            preview = json.loads(raw.decode("utf-8"), parse_constant=refuse_constant)
        except ValueError as error:
            raise PreviewFailure("malformed", f"preview is not strict JSON: {error}", bytes_written=used, process=run) from error

        def need(condition, message):
            if not condition:
                raise PreviewFailure("mismatch", message, bytes_written=used, process=run)
        need(isinstance(preview, dict) and set(preview) == set(PREVIEW_KEYS), f"preview keys must be exactly {PREVIEW_KEYS}")
        need(type(preview["schema_version"]) is int, "preview schema_version must be an integer")
        if preview["schema_version"] != binding["preview_schema_version"]:
            raise PreviewFailure("unsupported_schema", f"preview schema {preview['schema_version']!r} is not the registered "
                                 f"{binding['preview_schema_version']}", bytes_written=used, process=run)
        need(_is_hex64(preview["plan_sha256"]), "plan_sha256 must be 64 hex characters")
        inputs = preview["inputs"]
        need(isinstance(inputs, dict) and set(inputs) == set(PREVIEW_INPUT_KEYS), f"preview inputs must be exactly {PREVIEW_INPUT_KEYS}")
        need(inputs["config_sha256"] is not None and _is_hex64(inputs["config_sha256"]), "config_sha256 must be 64 hex characters")
        need(inputs["map_sha256"] == copies["map"]["sha256"], "previewed map differs from the frozen map copy")
        need(inputs["catalog_sha256"] == copies["catalog"]["sha256"], "previewed catalog differs from the frozen catalog copy")
        wind = copies.get("wind-contract", {}).get("sha256")
        need(inputs["wind_contract_sha256"] == wind, "previewed wind contract differs from the frozen copy")
        need(isinstance(preview["wind"], dict) and isinstance(preview["sides"], list) and len(preview["sides"]) == 2,
             "preview needs a wind record and exactly two sides")
        need([s.get("side") for s in preview["sides"]] == [0, 1] and
             all(type(s.get("required_initial_jobs")) is int and s["required_initial_jobs"] >= 0 for s in preview["sides"]),
             "preview sides must be 0 and 1 with integer required_initial_jobs")
        return {"capability": binding["capability"], "preview_schema_version": preview["schema_version"],
                "preview": {"path": str(stdout), "sha256": sha256_bytes(raw), "bytes": len(raw),
                            "stderr_path": str(stderr), "stderr_bytes": stderr.stat().st_size},
                "plan_sha256": preview["plan_sha256"], "input_sha256": dict(inputs),
                "required_initial_jobs": [s["required_initial_jobs"] for s in preview["sides"]],
                "scope": "initial program only; later adaptive offers are outside this receipt"}

    def _verify_plan_binding(self, registration, out):
        """The completed native manifest must carry the exact previewed plan and the previewed inputs must be unchanged."""
        binding = registration["plan_binding"]
        preview_path = Path(binding["preview"]["path"])
        raw = preview_path.read_bytes()
        _refuse(sha256_bytes(raw) == binding["preview"]["sha256"], "plan_binding_mismatch", "retained preview bytes changed")
        try:
            manifest = json.loads((out / "manifest.json").read_text(encoding="utf-8"))
        except ValueError as error:
            raise ExecutorError("plan_binding_mismatch", f"native manifest is not JSON: {error}") from error
        consumed = manifest.get("effective_plan") if isinstance(manifest, dict) else None
        _refuse(consumed is not None, "plan_binding_mismatch", "native manifest carries no effective_plan")
        _refuse(isinstance(consumed, dict) and consumed.get("plan_sha256") == binding["plan_sha256"], "plan_binding_mismatch",
                "native run consumed a different plan_sha256 than the registered preview")
        _refuse(consumed == json.loads(raw.decode("utf-8")), "plan_binding_mismatch",
                "native effective_plan differs from the registered preview")
        for label, key in (("map", "map_sha256"), ("catalog", "catalog_sha256"), ("wind-contract", "wind_contract_sha256")):
            copy = registration["frozen_inputs"].get(label)
            expected = binding["input_sha256"][key]
            _refuse((copy is None and expected is None) or (copy is not None and sha256_file(copy["path"]) == expected),
                    "plan_binding_mismatch", f"frozen {label} input no longer matches the previewed hash")
        _refuse(sha256_file(registration["scenario"]["path"]) == registration["scenario"]["sha256"], "plan_binding_mismatch",
                "the executed scenario differs from the previewed scenario")

    def _register(self, inv, reservation, purpose, behavior, pair, pair_key, action_seed, actor_update_index,
                  actor_path, actor_sha256, episode_id, identity_sha256, extra):
        """Everything the evidence adapter will check is fixed and journaled BEFORE the child exists."""
        _refuse(sha256_file(actor_path) == actor_sha256, "artifact_drift", "actor changed before launch")
        record = self._orientation(pair["orientation_id"])
        template = Path(record["manifest_dir"]) / record["configs"][self.spec["arm"]]["path"]
        _refuse(template.is_file() and sha256_file(template) == record["configs"][self.spec["arm"]]["sha256"],
                "artifact_drift", f"layout config {template} is missing or drifted")
        inv.mkdir(parents=True, exist_ok=False)
        inputs = inv / "inputs"
        cfg = json.loads(template.read_text(encoding="utf-8-sig"))
        if self.spec["policy_scope"] == SHARED_POLICY_SCOPE:
            _refuse(isinstance(cfg.get("adaptive_economy"), dict), "bad_job",
                    "an investment policy requires an adaptive_economy block in the layout config")
        copies = {}

        def freeze_input(label, original, expected_sha):
            source = (template.parent / original).resolve() if not os.path.isabs(original) else Path(original)
            _refuse(source.is_file() and sha256_file(source) == expected_sha, "artifact_drift",
                    f"{label} {source} is missing or differs from its registered sha256")
            target = inputs / f"{label}.json"
            write_new(target, source.read_bytes())
            _refuse(sha256_file(target) == expected_sha, "artifact_drift", f"{label} changed while being frozen")
            copies[label] = {"path": str(target), "sha256": expected_sha}
            return str(target)
        wind_sha = next((i["sha256"] for i in self.manifest.get("inputs", []) if i.get("role") == "wind_contract"), None)
        cfg["catalog_path"] = freeze_input("catalog", cfg["catalog_path"], self.spec["artifacts"]["catalog"]["sha256"])
        cfg["map_path"] = freeze_input("map", cfg["map_path"], record["map"]["sha256"])
        if isinstance(cfg.get("adaptive_energy"), dict) and "wind_contract_path" in cfg["adaptive_energy"]:
            _refuse(wind_sha is not None, "layout_manifest_invalid", "manifest lacks the wind_contract input hash")
            cfg["adaptive_energy"]["wind_contract_path"] = freeze_input(
                "wind-contract", cfg["adaptive_energy"]["wind_contract_path"], wind_sha)
        cfg["name"] = inv.name
        cfg["seed"] = pair["simulator_seed"]
        cfg["max_ticks"] = self.spec["horizon_ticks"]
        cfg["capture_replay"] = False
        policy = {"behavior": behavior, "seed": action_seed}
        if behavior != "teacher":
            policy["model"] = json.loads(Path(actor_path).read_text(encoding="utf-8"))
        opponent = None
        if self.spec["policy_scope"] == FIXED_OPPONENT_SCOPE:
            cfg, opponent = _fixed_opponent_scenario(cfg, pair["focal_side"], policy, self.spec["decision_interval_ticks"])
            _refuse(opponent == pair["fixed_opponent"], "plan_binding_mismatch", "opponent differs from pair identity")
        else:
            cfg["adaptive_economy"]["interval_ticks"] = self.spec["decision_interval_ticks"]
            cfg["investment_policy"] = policy
        scenario = inv / "scenario.json"
        scenario_sha = write_new(scenario, (json.dumps(cfg, indent=2, sort_keys=True) + "\n").encode("utf-8"))
        plan_binding = self._preview(inv, scenario, reservation, copies) if self.bound else None
        qual = inv / "qual" / "qualification-manifest.json"
        write_json_new(qual, {"schema_version": 1, "max_calls": 1, "max_captures": 0, "expectations": [
            f"pilot invocation {inv.name} under plan {self.plan['contract_sha256']}; executor-owned one-call "
            "envelope, the global budget is the PilotLedger; no capture"]})
        identities = dict(self.spec["source_identities"],
                          catalog_identity=self._fnv_of(self.paths["catalog"]),
                          executable_identity=self._fnv_of(self.paths["native_executable"]),
                          map_identity=self._fnv_of(copies["map"]["path"]))
        receipts_pre = {"actor_sha256": actor_sha256, "catalog_sha256": self.spec["artifacts"]["catalog"]["sha256"]}
        out = inv / "out"
        registration = {
            "format": REGISTRATION_FORMAT, "schema_version": 1, "invocation_id": inv.name, "purpose": purpose,
            "behavior": behavior, "orientation_id": pair["orientation_id"], "layout_id": pair["layout_id"],
            "focal_side": pair["focal_side"], "arm": self.spec["arm"], "pair_key": pair_key,
            "pair_identity_sha256": digest(pair), "identity_sha256": identity_sha256, "episode_id": episode_id,
            "simulator_seed": pair["simulator_seed"], "action_rng_seed": action_seed,
            "independent_seeds": "action seed feeds the policy RNG, simulator seed selects the environment; "
                                 "equal values do not couple the streams",
            "horizon_ticks": self.spec["horizon_ticks"], "decision_interval_ticks": self.spec["decision_interval_ticks"],
            "actor_update_index": actor_update_index, "actor": {"path": str(actor_path), "sha256": actor_sha256},
            "checkpoint_sha256": self.current()["checkpoint_sha256"], "scenario": {"path": str(scenario), "sha256": scenario_sha},
            "scenario_template": {"path": str(template), "sha256": record["configs"][self.spec["arm"]]["sha256"]},
            "frozen_inputs": copies, "reward_identity": self.spec["reward_identity"],
            "source_identities": identities, "expected_receipts_before_launch": receipts_pre,
            "executables": {n: self.spec["artifacts"][n]["sha256"] for n in EXECUTABLES},
            "spec_sha256": self.spec_sha, "plan_contract_sha256": self.plan["contract_sha256"],
            "ledger_reservation": reservation_summary(reservation),
            "argv": [*self.launcher.get("native", []), str(self.paths["native_executable"]), "--scenario", str(scenario),
                     "--out", str(out), "--qualification", str(qual)],
            "out_dir": str(out), "qualification": str(qual), "artifact_kinds": ARTIFACT_KINDS,
            "limitations": list(self.limitations), "promotion": False, "extra": extra}
        if opponent is not None:
            registration.update(policy_scope=FIXED_OPPONENT_SCOPE, fixed_opponent=opponent)
        if plan_binding is not None:
            registration["plan_binding"] = plan_binding
        sha = write_json_new(inv / "registration.json", registration)
        event = {"kind": "registered", "invocation_id": inv.name, "purpose": purpose, "registration_sha256": sha,
                 "episode_id": episode_id, "identity_sha256": identity_sha256, "actor_sha256": actor_sha256,
                 "actor_update_index": actor_update_index, "orientation_id": pair["orientation_id"],
                 "focal_side": pair["focal_side"], "simulator_seed": pair["simulator_seed"],
                 "pair_key": pair_key, "behavior": behavior}
        if plan_binding is not None:
            event.update(plan_sha256=plan_binding["plan_sha256"], preview_sha256=plan_binding["preview"]["sha256"])
        self.journal.append(event)
        return registration

    def _run_registered(self, inv, registration, reservation, record):
        invocation_id = inv.name
        out = Path(registration["out_dir"])
        log = inv / "stdout.log"
        qual_dir = inv / "qual"
        limit = reservation["max_output_bytes"]

        def measure():
            extra = sum(p.stat().st_size for p in qual_dir.glob("*") if p.is_file()
                        and p.name != "qualification-manifest.json")
            # Bound calls: the preview's retained bytes count toward the same per-call limit.
            extra += sum(p.stat().st_size for p in (inv / "preview.json", inv / "preview.stderr.log") if p.is_file())
            return tree_bytes(out) + (log.stat().st_size if log.exists() else 0) + extra
        remaining = reservation["deadline"] - self.clock()
        result = {"status": "timeout", "returncode": None, "bytes_written": 0, "elapsed": 0.0}
        if remaining > 0:
            self._verify_frozen()
            env = self._env()
            # `before_launch` journals the intent immediately before Popen: a stop between Popen and the `launched`
            # pid record is then distinguishable from a call that never started.
            result = run_owned(registration["argv"], cwd=inv, env=env, stdout_path=log, timeout_seconds=remaining,
                               byte_limit=limit, measure=measure,
                               min_free_bytes=self.contract["budget"]["min_free_bytes"], free_bytes=self.free_bytes,
                               poll_seconds=self.spec.get("poll_interval_seconds", 0.05),
                               before_launch=lambda: self.journal.append(
                                   {"kind": "launching", "invocation_id": invocation_id}),
                               on_launch=lambda pid: self.journal.append(
                                   {"kind": "launched", "invocation_id": invocation_id, "pid": pid}))
        freeze_tree(inv)
        bytes_written = result["bytes_written"]
        if remaining <= 0:
            # Launch was skipped at the deadline boundary; the registered preview and side files are still bytes.
            bytes_written = max(bytes_written, call_bytes(inv))
        status, reason, detail = "failed", None, None
        if result["status"] == "timeout":
            status, reason = "timeout", "wall_timeout"
        elif result["status"] in ("output_overrun", "low_free_space", "launch_failed"):
            reason = result["status"]
        elif result["returncode"] != 0:
            reason = "nonzero_exit"
        elif not (out / "result.json").is_file() or not (out / "manifest.json").is_file():
            reason = "missing_output"
        evidence = None
        if reason is None and registration.get("plan_binding"):
            try:
                self._verify_plan_binding(registration, out)
            except ExecutorError as error:
                reason, detail = "plan_binding_mismatch", str(error)
        if reason is None:
            try:
                evidence = self._convert(inv, registration, out)
                status = "success"
            except ExecutorError as error:
                reason, detail = "conversion_refused", str(error)
        episode_id = registration["episode_id"]
        outcome = {"format": "opening-pilot-outcome", "invocation_id": invocation_id, "status": status,
                   "reason": reason, "detail": detail, "process": result, "bytes_written": bytes_written,
                   "max_output_bytes": limit, "artifact_kinds": ARTIFACT_KINDS}
        if evidence is not None:
            outcome["evidence"] = evidence["stored"]
        write_json_new(inv / "outcome.json", outcome)
        self._finish(invocation_id, status, bytes_written, reason, episode_id, inv, registration=registration,
                     evidence=evidence)
        return outcome

    def _finish(self, invocation_id, status, bytes_written, reason, episode_id, inv, registration=None, evidence=None):
        self.ledger.finish_call(invocation_id, status, int(bytes_written))
        outcome = {"kind": "outcome", "invocation_id": invocation_id, "status": status,
                   "reason": reason, "bytes_written": int(bytes_written)}
        if status == "success" and evidence is not None:
            # Journaled with the outcome so crash recovery can prove the leftover bytes are the converted ones.
            outcome["evidence_sha256"] = evidence["stored"]["sha256"]
        self.journal.append(outcome)
        if episode_id:
            if status == "success":
                stored = evidence["stored"]
                self.journal.append({"kind": "episode_ready", "episode_id": episode_id,
                                     "evidence_path": stored["path"], "evidence_sha256": stored["sha256"]})
            else:
                self.journal.append({"kind": "episode_failed", "episode_id": episode_id, "reason": reason})
                try:
                    self._settle_failed_slots()
                except ExecutorError as error:  # the call is accounted; the unsettled slot blocks new work
                    self.journal.append({"kind": "settlement_pending", "episode_id": episode_id, "reason": error.code})

    def _settle_failed_slots(self):
        """Failed learning slots stay spent: consume each reserved optimizer slot with `fail`."""
        state = self._state()
        pending = self._pending_slots(state)
        if not pending:
            return
        # A `fail` call that already completed for an episode spent its slot even if the process stopped before
        # `slot_failed` was journaled; settling it again would spend another episode's slot (or be refused).
        spent = {eid for intent in state["intents"].values() if intent["op"] == "fail" and intent["state"] == "done"
                 for eid in intent.get("episodes", [])}
        fresh = [e for e in pending if e["episode_id"] not in spent]
        if fresh:
            self._fail_slots(len(fresh), [e["episode_id"] for e in fresh])
        for e in pending:
            self.journal.append({"kind": "slot_failed", "episode_id": e["episode_id"]})

    # ---- conversion through the checked adapter only
    def _convert(self, inv, registration, out):
        result, manifest = out / "result.json", out / "manifest.json"
        binding = {"episode_id": registration["episode_id"] or registration["invocation_id"],
                   "pair_key": registration["pair_key"], "scenario": registration["scenario"]["path"],
                   "side": registration["focal_side"], "seed": registration["simulator_seed"],
                   "horizon_ticks": registration["horizon_ticks"],
                   "decision_interval_ticks": registration["decision_interval_ticks"],
                   "actor_update_index": registration["actor_update_index"],
                   "source_identities": registration["source_identities"],
                   "receipts": {"result_sha256": sha256_file(result), "manifest_sha256": sha256_file(manifest),
                                "actor_sha256": registration["actor"]["sha256"],
                                "catalog_sha256": registration["expected_receipts_before_launch"]["catalog_sha256"]},
                   "reward_identity": self.spec["reward_identity"]}
        binding_path = inv / "binding.json"
        write_json_new(binding_path, binding)
        stdout, stderr = inv / "evidence.json", inv / "evidence.stderr.log"
        run = self._tool("evidence", ["convert", "--binding", str(binding_path), "--reward", str(self.paths["reward_contract"]),
                                      "--result", str(result), "--manifest", str(manifest),
                                      "--actor", registration["actor"]["path"],
                                      "--catalog", registration["frozen_inputs"]["catalog"]["path"]], stdout, stderr)
        freeze_tree(inv)
        _refuse(run["status"] == "exited" and run["returncode"] == 0, "conversion_refused",
                f"ach-opening-evidence refused or failed: {run['status']} rc={run['returncode']}")
        try:
            checked = json.loads(stdout.read_text(encoding="utf-8"))
        except ValueError as error:
            raise ExecutorError("conversion_refused", f"malformed adapter output: {error}") from error
        self._validate_evidence(checked, registration, binding)
        return {"checked": checked, "stored": {"path": str(stdout), "sha256": sha256_file(stdout)}}

    def _validate_evidence(self, checked, reg, binding):
        _refuse(isinstance(checked, dict) and {"episode", "reference", "receipts", "reward_identity"} <= set(checked),
                "conversion_refused", "adapter output lacks episode/reference/receipts")
        ep = checked["episode"]
        want = {"episode_id": binding["episode_id"], "pair_key": reg["pair_key"], "side": reg["focal_side"],
                "horizon_ticks": reg["horizon_ticks"], "decision_interval_ticks": reg["decision_interval_ticks"],
                "actor_update_index": reg["actor_update_index"], "reward_contract": self.spec["reward_identity"]}
        _refuse(isinstance(ep, dict) and all(ep.get(k) == v for k, v in want.items()), "conversion_refused",
                "converted episode differs from its pre-launch registration")
        _refuse(checked["receipts"] == binding["receipts"] and checked["reward_identity"] == self.spec["reward_identity"],
                "conversion_refused", "adapter receipts differ from the registered binding")
        reward = ep.get("reward")
        _refuse(isinstance(reward, (int, float)) and not isinstance(reward, bool) and math.isfinite(reward),
                "conversion_refused", "missing or non-finite reward")
        _refuse(ep.get("rejected_orders") == 0 and ep.get("unresolved_jobs") == 0, "conversion_refused",
                "rejected orders or unresolved jobs")
        _refuse(isinstance(ep.get("steps"), list) and ep["steps"], "conversion_refused", "empty decision trace")
        ref = checked["reference"]
        if reg["purpose"] == "reference":
            _refuse(isinstance(ref, dict) and ref.get("pair_key") == reg["pair_key"] and ref.get("side") == reg["focal_side"]
                    and ref.get("reward") == reward and ref.get("reward_contract") == self.spec["reward_identity"]
                    and ref.get("horizon_ticks") == reg["horizon_ticks"]
                    and ref.get("decision_interval_ticks") == reg["decision_interval_ticks"]
                    and ref.get("rejected_orders") == 0 and ref.get("unresolved_jobs") == 0,
                    "conversion_refused", "teacher run produced no consistent paired reference")
        else:
            _refuse(ref is None or reg["behavior"] == "teacher", "conversion_refused",
                    "a sampled or greedy result must never carry its own baseline")

    # ---------------------------------------------------------------------------- public API
    def ensure_reference(self, orientation_id, focal_side, simulator_seed):
        """Teacher reference cached by its COMPLETE identity; a miss spends one native call."""
        self._require_execute()
        pair = self._pair_identity(orientation_id, focal_side, simulator_seed)
        identity = self._reference_identity(pair)
        key = digest(identity)
        self._verify_frozen()
        state = self._state()
        cached = self._cached_reference(state, identity, key)
        if cached is not None:
            return cached
        adopted = self._adopt_reference(state, identity, key)
        if adopted is not None:
            return adopted
        # The ledger reserves before anything is journaled, so it alone knows an attempt that failed or crashed
        # before registration; counting only journal events would reuse its id and be refused forever.
        prefix = f"ref-{key[:16]}-a"
        reserved = sum(1 for call_id in self.ledger.reservation_ids() if call_id.startswith(prefix))
        attempts = max(state["reference_attempts"].get(key, 0), reserved)
        _refuse(attempts < self.spec["max_reference_attempts"], "reference_attempts_exhausted",
                f"{attempts} attempts already spent on this reference identity")
        self._no_orphans()
        outcome = self._native_call(purpose="reference", invocation_id=f"ref-{key[:16]}-a{attempts + 1}",
                                    behavior="teacher", pair=pair, action_seed=self.spec["teacher_seed"],
                                    actor_update_index=0, actor_path=self.paths["teacher_actor"],
                                    actor_sha256=self.spec["artifacts"]["teacher_actor"]["sha256"],
                                    identity_sha256=key)
        if outcome["status"] != "success":
            return None
        return self._cache_reference(identity, key, Path(outcome["evidence"]["path"]))

    def _adopt_reference(self, state, identity, key):
        """Crash recovery: a successful, fully converted Teacher call whose cache write was interrupted.

        The leftover evidence is adopted only if its bytes equal the digest journaled with the outcome AND it
        still satisfies its pre-launch registration and binding; otherwise it is refused, never re-run silently."""
        for iid, inv in sorted(state["invocations"].items()):
            outcome = inv["outcome"]
            if not (inv["purpose"] == "reference" and inv["identity_sha256"] == key and outcome
                    and outcome["status"] == "success"):
                continue
            path = self.plan_dir / "invocations" / iid / "evidence.json"
            if not path.is_file():
                continue
            digest_ = outcome.get("evidence_sha256")
            _refuse(isinstance(digest_, str), "reference_evidence_unverified",
                    f"{iid}: the outcome journaled no evidence digest, so its leftover evidence cannot be adopted")
            _refuse(sha256_file(path) == digest_, "artifact_drift",
                    f"{iid}: leftover reference evidence differs from its journaled digest")
            reg_path = path.parent / "registration.json"
            _refuse(reg_path.is_file() and sha256_file(reg_path) == inv["registration_sha256"], "artifact_drift",
                    f"{iid}: the pre-launch registration is missing or differs from its journaled digest")
            checked = json.loads(path.read_text(encoding="utf-8"))
            binding = _json_file(path.parent / "binding.json", "reference binding")
            self._validate_evidence(checked, _json_file(reg_path, "registration"), binding)
            return self._cache_reference(identity, key, path)
        return None

    def _cache_reference(self, identity, key, evidence_path):
        checked = json.loads(Path(evidence_path).read_text(encoding="utf-8"))
        entry = {"format": "opening-pilot-reference", "identity": identity, "identity_sha256": key,
                 "pair_key": checked["reference"]["pair_key"], "reference": checked["reference"],
                 "evidence": {"path": str(evidence_path), "sha256": sha256_file(evidence_path)},
                 "invocation_id": Path(evidence_path).parent.name, "artifact_kinds": ARTIFACT_KINDS}
        path = self.plan_dir / "references" / f"{key}.json"
        try:
            sha = write_json_new(path, entry)
        except FileExistsError as error:
            # A crash between the cache write and its journal event leaves exactly this file. It is adopted only
            # if it is byte-identical to what would be written now; anything else is a real collision.
            expected = json_bytes(entry)
            if not (path.is_file() and path.read_bytes() == expected):
                raise ExecutorError("reference_identity_collision", f"{path} already exists") from error
            sha = sha256_bytes(expected)
        self.journal.append({"kind": "reference_cached", "identity_sha256": key, "pair_key": entry["pair_key"],
                             "path": str(path), "sha256": sha})
        return entry

    def _cached_reference(self, state, identity, key):
        """Return the cached entry for this identity; refuse any pair_key shared with a different identity."""
        pair_key = self._pair_key({k: v for k, v in identity.items()
                                   if k not in ("behavior", "teacher_seed", "teacher_actor_sha256")})
        for other_key, event in state["references"].items():
            if event["pair_key"] == pair_key and other_key != key:
                raise ExecutorError("reference_identity_collision",
                                    f"pair_key {pair_key} is cached for a different complete identity")
        event = state["references"].get(key)
        if event is None:
            return None
        path = Path(event["path"])
        _refuse(path.is_file() and sha256_file(path) == event["sha256"], "artifact_drift",
                f"cached reference {path} is missing or changed")
        entry = json.loads(path.read_text(encoding="utf-8"))
        _refuse(entry["identity"] == identity, "reference_identity_collision",
                "cached reference holds a different complete identity")
        return entry

    def _no_orphans(self):
        state = self._state()
        orphans = self.orphans(state)
        pending = [e["episode_id"] for e in self._pending_slots(state)]
        _refuse(not orphans and not pending, "orphaned_reservation",
                f"resolve_orphans() must account for {orphans + pending} before any new reservation")

    @staticmethod
    def _pending_slots(state):
        return [e for e in state["episodes"].values() if e["state"] == "failed" and e["slot"] and not e["slot_failed"]]

    def orphans(self, state=None):
        state = state or self._state()
        active = set(self.ledger.snapshot()["active_calls"])
        journal = {i for i, v in state["invocations"].items() if v["outcome"] is None}
        return sorted(active | journal)

    def run_learning_episode(self, job):
        """One learning-call reservation == one optimizer episode for an explicit focal side."""
        self._require_execute()
        _strict(job, ("episode_id", "orientation_id", "focal_side", "simulator_seed", "action_seed"), "job")
        _refuse(ID_PATTERN.match(job["episode_id"]), "bad_job", "invalid episode id")
        self._verify_frozen()
        self._no_orphans()
        state = self._state()
        cur = state["checkpoint"]
        pair = self._pair_identity(job["orientation_id"], job["focal_side"], job["simulator_seed"])
        identity = self._reference_identity(pair)
        key = digest(identity)
        reference = self._cached_reference(state, identity, key)
        _refuse(reference is not None, "missing_reference",
                "obtain the Teacher reference first; a sampled result is never its own baseline")
        _refuse(job["episode_id"] not in state["episodes"], "duplicate_episode", "episode id already used")
        outstanding = cur["budget"]["reserved"] - cur["budget"]["completed"] - cur["budget"]["failed"]
        _refuse(cur["budget"]["reserved"] < cur["budget"]["max_episodes"], "optimizer_budget",
                "optimizer episode budget exhausted")
        try:
            self.ledger.reserve_learning(job["episode_id"], job["orientation_id"], job["action_seed"], job["simulator_seed"])
        except self._pilot.PlanError as error:
            raise ExecutorError("ledger_refused", str(error)) from error
        self.journal.append({"kind": "episode_reserved", "episode_id": job["episode_id"], "job": job,
                             "reference_identity_sha256": key, "outstanding_before": outstanding})
        # Optimizer budget is reserved BEFORE any rollout; if that fails the ledger episode stays spent.
        self._reserve_slots(1)
        self.journal.append({"kind": "slot_reserved", "episode_id": job["episode_id"]})
        cur = self.current()
        try:
            outcome = self._native_call(purpose="learning", invocation_id=f"learn-{job['episode_id']}",
                                        behavior="sampled", pair=pair, action_seed=job["action_seed"],
                                        actor_update_index=cur["update_index"], actor_path=cur["actor_path"],
                                        actor_sha256=cur["actor_sha256"], episode_id=job["episode_id"],
                                        extra={"reference_identity_sha256": key})
        except ExecutorError as error:
            # e.g. the ledger refused the call (cap, parallel, deadline): the reserved slot stays spent.
            self.journal.append({"kind": "episode_failed", "episode_id": job["episode_id"], "reason": error.code})
            self._settle_failed_slots()
            raise
        return outcome

    def fail_slots(self, episode_ids, reason):
        """Explicitly spend reserved slots (stale actor, unpaired survivor, abandoned rollout)."""
        self._require_execute()
        _refuse(_text(reason), "bad_job", "a reason is required")
        state = self._state()
        for eid in episode_ids:
            e = state["episodes"].get(eid)
            _refuse(e is not None and e["slot"] and not e["slot_failed"] and e["state"] in ("ready", "failed"),
                    "bad_job", f"{eid} has no spendable reserved slot")
        for eid in episode_ids:
            if state["episodes"][eid]["state"] == "ready":
                self.journal.append({"kind": "episode_failed", "episode_id": eid, "reason": reason})
        self._settle_failed_slots()

    def update_batch(self, episode_ids):
        """Stale-actor/parity/reference checks, then ONE optimizer update into a NEW checkpoint directory."""
        self._require_execute()
        self._no_orphans()
        state = self._state()
        cur = state["checkpoint"]
        _refuse(episode_ids and len(set(episode_ids)) == len(episode_ids), "bad_job", "need distinct episode ids")
        _refuse(len(episode_ids) <= self.ppo["max_episodes_per_update"], "bad_job", "batch exceeds max_episodes_per_update")
        rows = []
        for eid in episode_ids:
            e = state["episodes"].get(eid)
            _refuse(e is not None and e["state"] == "ready", "bad_job", f"{eid} is not a ready episode")
            reg = state["invocations"][e["invocation_id"]]
            _refuse(reg["actor_update_index"] == cur["update_index"] and reg["actor_sha256"] == cur["actor_sha256"],
                    "stale_actor", f"{eid} was produced by actor update {reg['actor_update_index']}; "
                                   f"current is {cur['update_index']}: spend its slot with fail_slots")
            evidence_path = Path(e["evidence_path"])
            _refuse(sha256_file(evidence_path) == e["evidence_sha256"], "artifact_drift", f"{eid} evidence changed")
            rows.append((eid, reg, json.loads(evidence_path.read_text(encoding="utf-8")), e))
        self._check_parity(rows)
        outstanding = cur["budget"]["reserved"] - cur["budget"]["completed"] - cur["budget"]["failed"]
        _refuse(len(rows) <= outstanding, "optimizer_budget", "batch exceeds outstanding reserved slots")
        references = []
        for eid, reg, checked, e in rows:
            pair = self._pair_identity(reg["orientation_id"], reg["focal_side"], reg["simulator_seed"])
            identity = self._reference_identity(pair)
            entry = self._cached_reference(state, identity, digest(identity))
            _refuse(entry is not None, "missing_reference", f"{eid} has no cached Teacher reference")
            ref = entry["reference"]
            _refuse(ref["pair_key"] == checked["episode"]["pair_key"] and ref["side"] == checked["episode"]["side"],
                    "reference_identity_collision", f"{eid} paired reference does not match its pair key")
            if self.bound:
                # The Teacher baseline and the sampled call must start from the same previewed sides and wind,
                # otherwise the "paired" reference compares different openings.
                previews = [self._retained_preview(owner, state)
                            for owner in (entry["invocation_id"], reg["invocation_id"])]
                _refuse(all(p.get("sides") == previews[0].get("sides") and p.get("wind") == previews[0].get("wind")
                            for p in previews), "plan_parity",
                        f"{eid} was started from different previewed sides or wind than its Teacher reference")
            references.append(ref)
        seq = state["checkpoints"]
        update_dir = self.plan_dir / "updates" / f"{seq:04d}"
        episodes_path, references_path = update_dir / "episodes.json", update_dir / "references.json"
        write_json_new(episodes_path, [r[2]["episode"] for r in rows])
        write_json_new(references_path, references)
        new = self._optimizer("update", ["--episodes", str(episodes_path.resolve()),
                                         "--references", str(references_path.resolve())],
                              {"budget_delta": {"completed": len(rows)}, "update_delta": 1},
                              episodes=episode_ids, update_inputs={
                                  "episodes": {"path": str(episodes_path.resolve()), "sha256": sha256_file(episodes_path)},
                                  "references": {"path": str(references_path.resolve()), "sha256": sha256_file(references_path)}})
        self.reconcile_update(episode_ids)
        receipt = {"format": "opening-pilot-update-receipt", "episodes": list(episode_ids),
                   "inputs": {"episodes": sha256_file(episodes_path), "references": sha256_file(references_path)},
                   "previous_checkpoint_sha256": cur["checkpoint_sha256"], "new_checkpoint": new,
                   "learning_kind": new["learning"],
                   "full_results": {r[0]: {"evidence": r[3]["evidence_path"]} for r in rows},
                   "artifact_kinds": ARTIFACT_KINDS, "promotion": False, "limitations": list(self.limitations)}
        write_json_new(update_dir / "executor-receipt.json", receipt)
        return receipt

    def _verified_update_evidence(self, invocation_id, state):
        """Revalidate converted bytes against their outcome and pre-launch registration."""
        registered = state["invocations"][invocation_id]
        inv = self.plan_dir / "invocations" / invocation_id
        reg_path, evidence_path = inv / "registration.json", inv / "evidence.json"
        outcome = registered.get("outcome") or {}
        _refuse(outcome.get("status") == "success" and evidence_path.is_file()
                and sha256_file(evidence_path) == outcome.get("evidence_sha256"), "update_unverified",
                f"{invocation_id}: successful journaled evidence is missing or changed")
        _refuse(reg_path.is_file() and sha256_file(reg_path) == registered["registration_sha256"],
                "artifact_drift", f"{invocation_id}: registration changed")
        reg = _json_file(reg_path, "update registration")
        checked = _json_file(evidence_path, "update evidence")
        self._validate_evidence(checked, reg, _json_file(inv / "binding.json", "update binding"))
        return reg, checked

    def _verify_update_inputs(self, intent):
        """Prove exact optimizer input bytes and their registered evidence; no child calls."""
        ids, inputs = intent.get("episodes"), intent.get("update_inputs")
        _refuse(isinstance(ids, list) and ids and len(set(ids)) == len(ids)
                and isinstance(inputs, dict) and set(inputs) == {"episodes", "references"},
                "update_unverified", "legacy update intent has no complete frozen input identity")
        state, previous = self._state(), None
        for event in self.events():
            if event["kind"] == "optimizer_intent" and event["op_id"] == intent["op_id"]:
                break
            if event["kind"] == "checkpoint":
                previous = event
        _refuse(previous is not None and previous["checkpoint_sha256"] == intent["input_checkpoint_sha256"],
                "update_unverified", "update input checkpoint lineage is unproved")
        _refuse(sha256_file(previous["checkpoint_path"]) == previous["checkpoint_sha256"]
                and sha256_file(previous["actor_path"]) == previous["actor_sha256"],
                "artifact_drift", "update input checkpoint or actor changed")
        values = {}
        parents = set()
        for name in ("episodes", "references"):
            item = inputs[name]
            path = Path(item["path"])
            root = (self.plan_dir / "updates").resolve()
            _refuse(path.is_absolute() and path.resolve().is_relative_to(root)
                    and path.name == f"{name}.json" and path.is_file()
                    and sha256_file(path) == item["sha256"], "update_unverified",
                    f"update {name} input is missing, redirected or differs from its intent digest")
            parents.add(path.parent.resolve())
            values[name] = _json_file(path, f"update {name}")
        _refuse(len(parents) == 1 and isinstance(values["episodes"], list)
                and isinstance(values["references"], list), "update_unverified", "invalid update input pairing")
        rows, references = [], []
        for episode in values["episodes"]:
            eid = episode.get("episode_id")
            e = state["episodes"].get(eid)
            _refuse(eid in ids and e is not None and e["state"] in ("ready", "consumed")
                    and e["slot"] and not e["slot_failed"], "update_unverified", "update episode has no valid slot")
            reg, checked = self._verified_update_evidence(e["invocation_id"], state)
            _refuse(episode == checked["episode"] and reg["actor_update_index"] == previous["update_index"]
                    and reg["actor"]["sha256"] == previous["actor_sha256"],
                    "update_unverified", f"{eid}: update input differs from its registered actor/evidence")
            pair = self._pair_identity(reg["orientation_id"], reg["focal_side"], reg["simulator_seed"])
            identity = self._reference_identity(pair)
            entry = self._cached_reference(state, identity, digest(identity))
            _refuse(entry is not None, "update_unverified", f"{eid}: reference is missing")
            teacher, teacher_evidence = self._verified_update_evidence(entry["invocation_id"], state)
            _refuse(teacher["purpose"] == "reference" and teacher["identity_sha256"] == digest(identity)
                    and teacher_evidence["reference"] == entry["reference"]
                    and sha256_file(entry["evidence"]["path"]) == entry["evidence"]["sha256"],
                    "update_unverified", f"{eid}: reference differs from its registered evidence")
            if self.bound:
                a = self._retained_preview(entry["invocation_id"], state)
                b = self._retained_preview(e["invocation_id"], state)
                _refuse(a["sides"] == b["sides"] and a["wind"] == b["wind"], "plan_parity", "update plans differ")
            rows.append((eid, reg, checked, e))
            references.append(entry["reference"])
        _refuse(sorted(r[0] for r in rows) == sorted(ids) and references == values["references"],
                "update_unverified", "update episodes/references do not match the frozen registered set")
        self._check_parity(rows)
        _refuse(intent["expect"] == {"budget_delta": {"completed": len(ids)}, "update_delta": 1},
                "update_unverified", "update intent has unexpected budget effects")
        return previous

    def reconcile_update(self, episode_ids):
        """Idempotently settle one proven update without launching any child.

        Returns status none/pending_orphan/applied/reconciled. Unproved legacy or changed transactions refuse.
        pending_orphan requires explicit resolve_orphans() before adoption; no optimizer is ever re-executed.
        """
        self._require_execute()
        try:
            return self._reconcile_update(episode_ids)
        except ExecutorError:
            raise
        except (OSError, KeyError, TypeError, ValueError) as error:
            raise ExecutorError("update_unverified", f"update transaction is incomplete or malformed: {error}") from error

    def _verify_update_receipt_sources(self, receipt, intent, previous):
        """Tie the learner's consumed-source receipts to all three SHA-bound optimizer inputs."""
        sources = receipt.get("sources")
        _refuse(isinstance(sources, dict) and set(sources) == {"checkpoint", "episodes", "references"},
                "update_unverified", "update receipt lacks the exact checkpoint/episodes/references sources")
        paths = {"checkpoint": previous["checkpoint_path"],
                 **{name: item["path"] for name, item in intent["update_inputs"].items()}}
        for name, expected in paths.items():
            source = sources[name]
            _refuse(isinstance(source, dict) and set(source) == {"path", "bytes", "identity"}
                    and isinstance(source["path"], str), "update_unverified", f"invalid {name} source receipt")
            path, reported = Path(expected).resolve(), Path(source["path"])
            _refuse(reported.is_absolute()
                    and os.path.normcase(str(reported.resolve())) == os.path.normcase(str(path))
                    and type(source["bytes"]) is int and source["bytes"] == path.stat().st_size
                    and source["identity"] == self._fnv_of(path), "update_unverified",
                    f"update receipt {name} source differs from the bound path, bytes or identity")

    def _reconcile_update(self, episode_ids):
        ids = list(episode_ids)
        _refuse(ids and len(set(ids)) == len(ids), "bad_job", "need distinct episode ids")
        self._verify_frozen()
        state = self._state()
        intents = [v for v in state["intents"].values() if v["op"] == "update"]
        matching = [v for v in intents if sorted(v.get("episodes", [])) == sorted(ids)]
        if not matching:
            _refuse(not any("update_inputs" not in v for v in intents), "update_unverified",
                    "legacy update intent cannot prove its episode set")
            return {"status": "none", "episode_ids": ids}
        _refuse(len(matching) == 1, "update_unverified", "multiple update intents claim these episodes")
        intent = matching[0]
        previous = self._verify_update_inputs(intent)
        published = [v for v in self.events() if v["kind"] == "checkpoint" and v["origin"] == intent["op_id"]]
        result = {"op_id": intent["op_id"], "episode_ids": ids}
        if not published:
            return dict(result, status="pending_orphan")
        _refuse(len(published) == 1, "update_unverified", "multiple published update checkpoints")
        checkpoint = published[0]
        out = Path(intent["out_dir"])
        receipt_path = out / "receipt.json"
        _refuse(Path(checkpoint["checkpoint_path"]).resolve() == (out / "checkpoint.json").resolve()
                and Path(checkpoint["actor_path"]).resolve() == (out / "actor.json").resolve()
                and sha256_file(checkpoint["checkpoint_path"]) == checkpoint["checkpoint_sha256"]
                and sha256_file(checkpoint["actor_path"]) == checkpoint["actor_sha256"]
                and sha256_file(receipt_path) == checkpoint["receipt_sha256"],
                "update_unverified", "published update output or receipt changed")
        actual = self._describe_checkpoint(checkpoint["checkpoint_path"], checkpoint["actor_path"],
                                           origin=intent["op_id"], sequence=checkpoint["sequence"])
        receipt = _json_file(receipt_path, "update optimizer receipt")
        self._verify_update_receipt_sources(receipt, intent, previous)
        wanted = dict(previous["budget"], completed=previous["budget"]["completed"] + len(ids))
        _refuse(actual["budget"] == wanted and checkpoint["budget"] == wanted
                and actual["update_index"] == checkpoint["update_index"] == previous["update_index"] + 1
                and checkpoint["sequence"] == previous["sequence"] + 1
                and receipt.get("schema") == "ach-opening-learn-receipt-v1"
                and receipt.get("command") == "update" and receipt.get("scope") == "offline_optimizer_only"
                and receipt.get("update_index") == actual["update_index"]
                and receipt.get("checkpoint_identity") == self._fnv_of(checkpoint["checkpoint_path"])
                and receipt.get("actor_identity") == self._fnv_of(checkpoint["actor_path"]),
                "update_unverified", "published update lineage, receipt or budget is inconsistent")
        consumed = [v for v in self.events() if v["kind"] == "episodes_consumed"
                    and set(v["episode_ids"]) & set(ids)]
        if consumed:
            _refuse(len(consumed) == 1 and sorted(consumed[0]["episode_ids"]) == sorted(ids)
                    and consumed[0].get("op_id") == intent["op_id"], "update_unverified",
                    "episode consumption is not bound uniquely to this update")
            return dict(result, status="applied")
        self.journal.append({"kind": "episodes_consumed", "episode_ids": list(intent["episodes"]),
                             "op_id": intent["op_id"]})
        return dict(result, status="reconciled")

    def _retained_preview(self, invocation_id, state):
        """The retained preview of one call, only after its bytes equal the digest in its journaled registration."""
        inv_dir = self.plan_dir / "invocations" / invocation_id
        reg_path = inv_dir / "registration.json"
        registered = state["invocations"][invocation_id]
        _refuse(reg_path.is_file() and sha256_file(reg_path) == registered["registration_sha256"], "artifact_drift",
                f"{invocation_id}: registration differs from its journaled digest")
        binding = _json_file(reg_path, "registration").get("plan_binding")
        _refuse(isinstance(binding, dict), "plan_binding_mismatch", f"{invocation_id}: registration has no plan binding")
        preview_path = inv_dir / "preview.json"
        _refuse(preview_path.is_file() and sha256_file(preview_path) == binding["preview"]["sha256"],
                "plan_binding_mismatch", f"{invocation_id}: retained preview differs from its registered digest")
        return _json_file(preview_path, "retained preview")

    @staticmethod
    def _check_parity(rows):
        """Whole-layout orientation parity: both mates, same simulator seed and same explicit focal side."""
        groups = {}
        for _eid, reg, _checked, _e in rows:
            groups.setdefault((reg["orientation_id"].rsplit("#", 1)[0], reg["simulator_seed"]), []).append(reg)
        for (layout, seed), regs in groups.items():
            orientations = sorted(r["orientation_id"] for r in regs)
            sides = {r["focal_side"] for r in regs}
            _refuse(orientations == sorted({f"{layout}#A", f"{layout}#B"}) and len(sides) == 1, "orientation_parity",
                    f"layout {layout} seed {seed}: need exactly orientations A and B with one focal side, "
                    f"got {orientations} sides {sorted(sides)}")

    def run_evaluation(self, evaluation_id, orientation_id, focal_side, simulator_seed, *, behavior="greedy",
                       action_seed=0):
        """Selection/held-out evaluation. Counted permanently; never fed to the optimizer."""
        self._require_execute()
        _refuse(behavior in ("greedy", "teacher"), "bad_job", "evaluation behavior must be greedy or teacher")
        _refuse(ID_PATTERN.match(evaluation_id), "bad_job", "invalid evaluation id")
        self._no_orphans()
        pair = self._pair_identity(orientation_id, focal_side, simulator_seed)
        cur = self.current()
        if behavior == "teacher":
            actor_path, actor_sha, update_index = self.paths["teacher_actor"], self.spec["artifacts"]["teacher_actor"]["sha256"], 0
        else:
            actor_path, actor_sha, update_index = cur["actor_path"], cur["actor_sha256"], cur["update_index"]
        outcome = self._native_call(purpose="evaluation", invocation_id=f"eval-{evaluation_id}", behavior=behavior,
                                    pair=pair, action_seed=action_seed, actor_update_index=update_index,
                                    actor_path=actor_path, actor_sha256=actor_sha)
        self.journal.append({"kind": "evaluation_done", "evaluation_id": evaluation_id, "status": outcome["status"],
                             "reason": outcome.get("reason"), "evidence": outcome.get("evidence")})
        return outcome

    def reconcile_evaluation(self, evaluation_id):
        """Adopt an already journaled evaluation outcome; never launch or retry a call.

        A successful outcome must retain its hash-bound registration and converted evidence.
        No outcome means explicit orphan resolution is still required, even if files exist.
        """
        self._require_execute()
        _refuse(ID_PATTERN.match(evaluation_id), "bad_job", "invalid evaluation id")
        self._verify_frozen()
        state = self._state()
        if evaluation_id in state["evaluations"]:
            return state["evaluations"][evaluation_id]
        iid = f"eval-{evaluation_id}"
        invocation = state["invocations"].get(iid)
        if invocation is None:
            _refuse(iid not in self.ledger.reservation_ids(), "orphaned_reservation",
                    f"{iid}: reserved evaluation needs explicit orphan accounting")
            return None
        outcome = invocation["outcome"]
        _refuse(outcome is not None, "orphaned_reservation", f"{iid}: evaluation needs explicit orphan accounting")
        _refuse(invocation["purpose"] == "evaluation", "evaluation_unverified", "invocation has another purpose")
        evidence = None
        if outcome["status"] == "success":
            directory = self.plan_dir / "invocations" / iid
            path, reg_path = directory / "evidence.json", directory / "registration.json"
            _refuse(path.is_file() and sha256_file(path) == outcome.get("evidence_sha256")
                    and reg_path.is_file() and sha256_file(reg_path) == invocation["registration_sha256"],
                    "artifact_drift", f"{iid}: evaluation evidence or registration changed")
            self._validate_evidence(_json_file(path, "evaluation evidence"), _json_file(reg_path, "registration"),
                                    _json_file(directory / "binding.json", "evaluation binding"))
            evidence = {"path": str(path), "sha256": sha256_file(path)}
        event = {"kind": "evaluation_done", "evaluation_id": evaluation_id, "status": outcome["status"],
                 "reason": outcome.get("reason"), "evidence": evidence, "reconciled": True}
        self.journal.append(event)
        return event

    def lock_held_out(self, selection_id):
        self._require_execute()
        self._no_orphans()
        # The ledger append precedes the journal append. A crash in between must not
        # require another lock or allow a different final candidate on resume.
        state = self._state()
        locked = self.ledger.snapshot()["selection_id"]
        if locked is not None:
            _refuse(locked == selection_id and state["locked"] in (None, selection_id),
                    "ledger_refused", "held_out_lock: selection identity differs from the frozen final candidate")
            if state["locked"] is None:
                self.journal.append({"kind": "held_out_locked", "selection_id": selection_id, "reconciled": True})
            return
        _refuse(state["locked"] is None, "ledger_refused", "held_out_lock: journal lock is missing from ledger")
        try:
            self.ledger.lock_held_out(selection_id)
        except self._pilot.PlanError as error:
            raise ExecutorError("ledger_refused", str(error)) from error
        self.journal.append({"kind": "held_out_locked", "selection_id": selection_id})

    def resolve_orphans(self, acknowledge_unknown_pid=()):
        """Explicit accounting of interrupted work; nothing is deleted and no budget is refunded.

        A call that journaled `launching` but never `launched` may have a live child whose pid was lost; it is
        resolved only when the operator names it in `acknowledge_unknown_pid` after checking no such child runs."""
        self._require_execute()
        acknowledged = set(acknowledge_unknown_pid)
        resolved = []
        state = self._state()
        snapshot = self.ledger.snapshot()
        active = set(snapshot["active_calls"])
        for iid, inv in state["invocations"].items():
            if inv["outcome"] is not None:
                continue
            _refuse(inv["pid"] is not None or not inv.get("launching") or iid in acknowledged, "orphan_pid_unknown",
                    f"{iid}: a launch was journaled but its pid was not; verify that no child of this invocation "
                    "is running, then pass it in acknowledge_unknown_pid")
            _refuse(not pid_alive(inv["pid"]), "orphan_process_alive",
                    f"{iid}: recorded child pid {inv['pid']} is still running; stop it first")
            inv_dir = self.plan_dir / "invocations" / iid
            used = call_bytes(inv_dir)
            if iid in active:
                self.ledger.finish_call(iid, "failed", used)
            self.journal.append({"kind": "outcome", "invocation_id": iid, "status": "failed",
                                 "reason": "orphaned", "bytes_written": used})
            if inv.get("episode_id"):
                self.journal.append({"kind": "episode_failed", "episode_id": inv["episode_id"], "reason": "orphaned"})
            resolved.append(iid)
        for iid in sorted(active - set(state["invocations"])):  # reserved but never registered
            pid = state["previews"].get(iid)
            _refuse(pid is None or not pid_alive(pid), "orphan_process_alive",
                    f"{iid}: recorded preview pid {pid} is still running; stop it first")
            inv_dir = self.plan_dir / "invocations" / iid
            used = sum(tree_bytes(inv_dir / name) for name in ("preview.json", "preview.stderr.log") if (inv_dir / name).exists())
            self.ledger.finish_call(iid, "failed", used)
            self.journal.append({"kind": "outcome", "invocation_id": iid, "status": "failed",
                                 "reason": "orphaned_before_registration", "bytes_written": used})
            resolved.append(iid)
        state = self._state()
        for op_id, intent in sorted(state["intents"].items()):
            if intent["state"] != "intent":
                continue
            child = intent.get("child_result")
            if child is None:
                tracked = intent.get("process_tracking_version") == 1
                pid = intent.get("pid")
                _refuse((tracked and not intent.get("launching")) or pid is not None or op_id in acknowledged,
                        "orphan_pid_unknown", f"{op_id}: verify no optimizer child is running, then explicitly "
                        "acknowledge this operation id; receipt existence alone does not prove termination")
                _refuse(not pid_alive(pid), "orphan_process_alive", f"{op_id}: optimizer child pid {pid} is still running")
            elif child.get("status") != "exited" or child.get("returncode") != 0:
                self.journal.append({"kind": "optimizer_abandoned", "op_id": op_id})
                resolved.append(op_id)
                continue
            out = Path(intent["out_dir"])
            if out.is_dir() and (out / "receipt.json").is_file():
                cur = state["checkpoint"]
                self._adopt_optimizer_output(op_id, intent["op"], out, cur, intent["expect"])
                if intent["op"] == "update":
                    self.reconcile_update(intent["episodes"])
                state = self._state()
                resolved.append(op_id)
            else:
                self.journal.append({"kind": "optimizer_abandoned", "op_id": op_id})
                resolved.append(op_id)
        for eid, e in self._state()["episodes"].items():
            if e["state"] in ("ledger_reserved", "slot_reserved") and not e.get("invocation_id"):
                self.journal.append({"kind": "episode_failed", "episode_id": eid, "reason": "orphaned_before_call"})
        state = self._state()
        for eid, e in state["episodes"].items():
            # The call outcome was journaled but the process stopped before the episode event: reconcile from
            # the verified bytes, never by re-running the call and never by trusting an unchecked file.
            if e["state"] != "registered" or not e.get("invocation_id"):
                continue
            outcome = state["invocations"][e["invocation_id"]]["outcome"]
            if outcome is None:
                continue
            self._reconcile_episode(eid, e["invocation_id"], state["invocations"][e["invocation_id"]], outcome)
            resolved.append(eid)
        self._settle_failed_slots()
        return resolved

    def _reconcile_episode(self, episode_id, invocation_id, registered, outcome):
        inv_dir = self.plan_dir / "invocations" / invocation_id
        if outcome["status"] == "success":
            try:
                path = inv_dir / "evidence.json"
                expected = outcome.get("evidence_sha256")
                _refuse(isinstance(expected, str) and path.is_file() and sha256_file(path) == expected, "artifact_drift",
                        "the outcome's evidence digest is missing or differs from the stored evidence")
                reg_path = inv_dir / "registration.json"
                _refuse(reg_path.is_file() and sha256_file(reg_path) == registered["registration_sha256"], "artifact_drift",
                        "the pre-launch registration differs from its journaled digest")
                binding = _json_file(inv_dir / "binding.json", "binding")
                self._validate_evidence(json.loads(path.read_text(encoding="utf-8")), _json_file(reg_path, "registration"),
                                        binding)
            except (ExecutorError, OSError, ValueError) as error:
                self.journal.append({"kind": "episode_failed", "episode_id": episode_id,
                                     "reason": f"reconcile_failed: {error}"})
            else:
                self.journal.append({"kind": "episode_ready", "episode_id": episode_id, "evidence_path": str(path),
                                     "evidence_sha256": expected})
        else:
            self.journal.append({"kind": "episode_failed", "episode_id": episode_id, "reason": outcome["reason"]})

    def status(self):
        self._require_execute()
        state = self._state()
        snap = self.ledger.snapshot()
        cur = state["checkpoint"]
        return {"ledger": snap, "checkpoint": {k: cur[k] for k in ("sequence", "update_index", "budget", "checkpoint_sha256")},
                "episodes": {k: v["state"] for k, v in state["episodes"].items()},
                "references_cached": len(state["references"]), "orphans": self.orphans(state),
                "held_out_locked": state["locked"], "limitations": list(self.limitations),
                "plan_binding": self.spec.get("plan_binding")}


def reservation_summary(event):
    return {k: event[k] for k in ("id", "purpose", "layout_id", "simulator_seed", "episode_id", "capture",
                                   "estimated_bytes", "max_output_bytes", "reserved_at", "deadline")}


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("command", choices=("check",))
    parser.add_argument("--spec", type=Path, required=True)
    parser.add_argument("--plan-dir", type=Path, required=True)
    parser.add_argument("--require-authorization", action="store_true",
                        help="also require the execute-mode authorization block")
    args = parser.parse_args(argv)
    try:
        report = preflight(args.spec, args.plan_dir, mode="execute" if args.require_authorization else "check_only")
    except (ExecutorError, OSError) as error:
        print(f"refused: {error}", file=sys.stderr)
        return 2
    print(json.dumps(report, indent=2, sort_keys=True))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
