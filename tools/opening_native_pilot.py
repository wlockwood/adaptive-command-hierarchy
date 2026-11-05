#!/usr/bin/env python3
"""ACH-1187: prepare and drive ONE small real opening reference/update/resume pilot through the frozen executor.

``check`` and ``prepare`` launch no processes and use discarded metadata in the system temporary directory for preflight.
``prepare`` also creates a NEW output directory; ``create-plan`` starts the single global ledger; ``execute`` needs the explicit
``--confirm-root-authorized`` flag and an existing plan directory. The pilot is exactly:

  two independent Teacher references (both whole-layout mates, same simulator seed, explicit focal side),
  two on-policy learning episodes (one per mate), one optimizer update, one greedy selection evaluation.

That is at most five native episodes (a second selection mate, which the twin-orientation rule AR-08 prefers, needs a sixth
and must be accepted explicitly), two sampled optimizer episodes, one update and zero captures, all under one global
PilotLedger. Policy scope stays symmetric shared-policy with an explicit focal side; this is NOT a fixed-opponent
campaign. Failures stay charged and nothing is retried. Real inputs only: a missing layout qualification, native
identity, hash or authorization is refused and listed, never fabricated or defaulted.
"""
from __future__ import annotations

import argparse
import contextlib
import hashlib
import json
import os
from pathlib import Path
import re
import sys
import tempfile
import time

import opening_pilot_executor as ex
import opening_pilot_plan as plan

RECIPE_FORMAT = "opening-native-pilot-recipe"
INVOCATION_FORMAT = "opening-native-pilot-invocation"
FOCAL_SIDES = (0, 1)
FAKE_MARKERS = ("fixture", "fake-actor", "unit test", "ach-9999", "unit-test", "synthetic-test")
LIMITS = ("max_wall_seconds", "episode_timeout_seconds", "native_call_bytes", "max_bytes", "min_free_bytes",
          "tool_timeout_seconds", "tool_output_bytes", "max_reference_attempts")
SPEC_FILES = ("executor-spec.json", "plan-spec.json", "pilot-invocation.json")


class PilotRefused(ValueError):
    """Carries every missing or invalid prerequisite, so a draft can say exactly what is absent."""

    def __init__(self, problems):
        self.problems = list(problems)
        super().__init__("; ".join(self.problems))


def _sha256_file(path):
    digest = hashlib.sha256()
    with Path(path).open("rb") as stream:
        for block in iter(lambda: stream.read(1 << 20), b""):
            digest.update(block)
    return digest.hexdigest()


def _canonical(value):
    return json.dumps(value, sort_keys=True, separators=(",", ":"), allow_nan=False)


def _digest(value):
    return hashlib.sha256(_canonical(value).encode("utf-8")).hexdigest()


def derive_steps(contract_id, learning, selection):
    """The one legal workflow, derived (never read back from a file) from the pilot's declared orientations."""
    return ([{"step": "reference", "orientation_id": o} for o in learning]
            + [{"step": "learning", "orientation_id": o, "episode_id": f"learn-{contract_id}-{'AB'[i]}"}
               for i, o in enumerate(learning)]
            + [{"step": "update"}]
            + [{"step": "selection_evaluation", "orientation_id": o} for o in selection])


def _write_new(path, value):
    path = Path(path)
    data = (json.dumps(value, indent=2, sort_keys=True, allow_nan=False) + "\n").encode("utf-8")
    with path.open("xb") as handle:
        handle.write(data)
        handle.flush()
        os.fsync(handle.fileno())
    return hashlib.sha256(data).hexdigest()


def _is_hex64(value):
    return isinstance(value, str) and re.fullmatch(r"[0-9a-f]{64}", value) is not None


def _text(value):
    return isinstance(value, str) and bool(value.strip())


def _int(value, low, high):
    return type(value) is int and low <= value <= high


def load_recipe(path):
    try:
        recipe = json.loads(Path(path).read_text(encoding="utf-8-sig"))
    except (OSError, ValueError) as error:
        raise PilotRefused([f"recipe unreadable: {error}"]) from error
    if not isinstance(recipe, dict) or recipe.get("format") != RECIPE_FORMAT or recipe.get("schema_version") != 1:
        raise PilotRefused([f"recipe must be a {RECIPE_FORMAT} schema_version 1 object"])
    return recipe


def _layouts(manifest_path, learning, selection, held_out):
    """Whole-layout orientation ids from the REAL manifest, with their splits checked."""
    manifest = json.loads(Path(manifest_path).read_text(encoding="utf-8"))
    whole = {w["layout_id"]: w for w in manifest.get("whole_layouts", [])}
    problems, out = [], {}
    for role, wanted, split in (("learning_layout", learning, "train"), ("selection_layout", selection, "selection"),
                                ("held_out_layout", held_out, "held_out")):
        record = whole.get(wanted)
        if record is None:
            problems.append(f"{role} {wanted!r} is not a whole layout of the manifest")
        elif record["split"] != split:
            problems.append(f"{role} {wanted!r} is in split {record['split']!r}, not {split!r}")
        elif len(record["orientations"]) != 2:
            problems.append(f"{role} {wanted!r} must have exactly two orientations")
        else:
            out[role] = list(record["orientations"])
    return out, problems


def validate(recipe, *, allow_fake_inputs=False):
    """Return (resolved, problems). Never writes. Every absent prerequisite is a named problem."""
    problems = []

    def need(condition, message):
        if not condition:
            problems.append(message)
        return condition

    allowed = {"format", "schema_version", "contract_id", "objective", "authorized_by", "artifacts", "reward_identity",
               "source_identities", "arm", "horizon_ticks", "decision_interval_ticks", "teacher_seed", "learning_layout",
               "selection_layout", "held_out_layout", "simulator_seed", "focal_side", "action_seeds",
               "selection_orientations", "evaluation_seed", "limits", "accept_paired_selection_cap", "plan_binding"}
    unknown = sorted(set(recipe) - allowed)
    need(not unknown, f"unknown recipe fields: {unknown}")
    contract = recipe.get("contract_id")
    if need(isinstance(contract, str) and re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9._-]{0,127}", contract) is not None,
            "contract_id must be a NEW file-name-safe identifier"):
        need(contract.strip().lower() not in ex.FORBIDDEN_CONTRACT_IDS, f"{contract} is an exhausted native contract")
        need(allow_fake_inputs or not any(m in contract.lower() for m in FAKE_MARKERS),
             "contract_id looks like fixture metadata")
    for field in ("objective", "authorized_by"):
        if need(_text(recipe.get(field)), f"{field} is required"):
            need(allow_fake_inputs or not any(m in recipe[field].lower() for m in FAKE_MARKERS),
                 f"{field} looks like fixture metadata")
    # artifacts: a path AND a pinned sha256 for each, verified against the bytes now
    artifacts = recipe.get("artifacts") if isinstance(recipe.get("artifacts"), dict) else {}
    resolved_artifacts = {}
    for name in ex.ARTIFACTS:
        entry = artifacts.get(name)
        if not isinstance(entry, dict) or set(entry) != {"path", "sha256"}:
            problems.append(f"artifacts.{name} missing (needs path and pinned sha256)"
                            + (": the real layout qualification receipt from root's native contract is required and is "
                               "never fabricated" if name == "layout_qualification" else ""))
            continue
        path = Path(entry["path"]) if _text(entry["path"]) else None
        if not (path and path.is_absolute() and _is_hex64(entry["sha256"])):
            problems.append(f"artifacts.{name}: absolute path and 64-hex sha256 required")
            continue
        if not path.is_file():
            problems.append(f"artifacts.{name}: {path} does not exist")
            continue
        if _sha256_file(path) != entry["sha256"]:
            problems.append(f"artifacts.{name}: bytes differ from the pinned sha256")
            continue
        if name in ex.EXECUTABLES and any(part.lower() == "target" for part in path.parts):
            problems.append(f"artifacts.{name}: executables must be frozen copies outside any Cargo target directory")
            continue
        if not allow_fake_inputs and name in ("layout_qualification", "initial_checkpoint", "initial_actor", "teacher_actor"):
            lowered = path.read_text(encoding="utf-8", errors="replace").lower()
            if any(m in lowered for m in FAKE_MARKERS):
                problems.append(f"artifacts.{name}: contains fixture/fake test metadata; real inputs only")
                continue
        resolved_artifacts[name] = {"path": str(path), "sha256": entry["sha256"]}
    reward = recipe.get("reward_identity")
    need(_text(reward) and reward.startswith("ach-opening-reward:"), "reward_identity must be an ach-opening-reward: identity")
    identities = recipe.get("source_identities") if isinstance(recipe.get("source_identities"), dict) else {}
    for key in ex.NATIVE_IDENTITY_KEYS:
        need(_text(identities.get(key)), f"source_identities.{key} missing (from root's frozen native build)")
    need(set(identities) <= set(ex.NATIVE_IDENTITY_KEYS), "unknown source_identities keys")
    need(recipe.get("arm") in ("baseline", "rolling", "protected"), "arm must be baseline, rolling or protected")
    need(_int(recipe.get("horizon_ticks"), 1, 9000) and _int(recipe.get("decision_interval_ticks"), 1, 300),
         "horizon_ticks / decision_interval_ticks out of range")
    need(_int(recipe.get("teacher_seed"), 0, 2**63 - 1) and _int(recipe.get("simulator_seed"), 0, 2**63 - 1)
         and _int(recipe.get("evaluation_seed"), 0, 2**63 - 1), "teacher_seed / simulator_seed / evaluation_seed required")
    need(recipe.get("focal_side") in FOCAL_SIDES, "focal_side must be an explicit 0 or 1 (symmetric shared-policy scope)")
    seeds = recipe.get("action_seeds") if isinstance(recipe.get("action_seeds"), dict) else {}
    need(set(seeds) == {"A", "B"} and all(_int(v, 0, 2**64 - 1) for v in seeds.values()) and len(set(seeds.values())) == 2,
         "action_seeds needs distinct independent integers for mates A and B")
    selection_mates = recipe.get("selection_orientations", ["A"])
    need(selection_mates in (["A"], ["A", "B"]), "selection_orientations must be ['A'] or ['A','B']")
    paired = selection_mates == ["A", "B"]
    need(not paired or recipe.get("accept_paired_selection_cap") is True,
         "a paired selection evaluation needs a sixth native episode: set accept_paired_selection_cap=true to accept the cap of 6")
    limits = recipe.get("limits") if isinstance(recipe.get("limits"), dict) else {}
    need(set(limits) == set(LIMITS), f"limits must be exactly {list(LIMITS)}")
    bounds = {"max_wall_seconds": (1, 86400), "episode_timeout_seconds": (1, 900), "native_call_bytes": (0, 1 << 30),
              "max_bytes": (1, 1 << 30), "min_free_bytes": (0, 2**63 - 1), "tool_timeout_seconds": (1, 600),
              "tool_output_bytes": (1, 1 << 28), "max_reference_attempts": (1, 1)}
    for key, (low, high) in bounds.items():
        need(_int(limits.get(key), low, high), f"limits.{key} must be an int in {low}..{high} (references are never retried)")
    layouts = {}
    if "layout_manifest" in resolved_artifacts:
        layouts, layout_problems = _layouts(resolved_artifacts["layout_manifest"]["path"], recipe.get("learning_layout"),
                                            recipe.get("selection_layout"), recipe.get("held_out_layout"))
        problems += layout_problems
    if "initial_checkpoint" in resolved_artifacts:
        try:
            budget = json.loads(Path(resolved_artifacts["initial_checkpoint"]["path"]).read_text(encoding="utf-8"))["budget"]
            need(budget.get("max_episodes") == 2 and budget.get("reserved") == 0 and budget.get("completed", 0) == 0
                 and budget.get("failed", 0) == 0, "initial checkpoint budget must be max_episodes 2 with nothing reserved")
        except (OSError, ValueError, KeyError, TypeError):
            problems.append("initial checkpoint has no readable budget")
    resolved = {"recipe": recipe, "artifacts": resolved_artifacts, "layouts": layouts, "paired": paired}
    return resolved, problems


def build_specs(resolved):
    """Deterministic executor spec, plan spec and root-ready invocation. Inputs must already be validated."""
    recipe, art = resolved["recipe"], resolved["artifacts"]
    limits, layouts = recipe["limits"], resolved["layouts"]
    selection = layouts["selection_layout"][: 2 if resolved["paired"] else 1]
    native_calls = 2 + 2 + len(selection)
    binding = recipe.get("plan_binding", {"preview_timeout_seconds": 60, "preview_output_bytes": 1 << 20})
    executor_spec = {
        "format": ex.SPEC_FORMAT, "schema_version": 1,
        "authorization": {"contract_id": recipe["contract_id"], "objective": recipe["objective"],
                          "authorized_by": recipe["authorized_by"]},
        "artifacts": art, "reward_identity": recipe["reward_identity"], "source_identities": recipe["source_identities"],
        "arm": recipe["arm"], "horizon_ticks": recipe["horizon_ticks"],
        "decision_interval_ticks": recipe["decision_interval_ticks"], "teacher_seed": recipe["teacher_seed"],
        "native_call_bytes": limits["native_call_bytes"], "tool_timeout_seconds": limits["tool_timeout_seconds"],
        "tool_output_bytes": limits["tool_output_bytes"], "max_reference_attempts": limits["max_reference_attempts"],
        "policy_scope": "shared_policy_both_sides_focal_side_converted",
        "plan_binding": {"capability": ex.PREVIEW_CAPABILITY, "preview_schema_version": 1,
                         "preview_timeout_seconds": binding["preview_timeout_seconds"],
                         "preview_output_bytes": binding["preview_output_bytes"]}}
    plan_spec = {
        "format": "opening-pilot-spec", "schema_version": 1,
        "contracts": {"source": "sha256:" + art["native_executable"]["sha256"], "catalog": "sha256:" + art["catalog"]["sha256"],
                      "model": "sha256:" + art["initial_actor"]["sha256"], "layout": "sha256:" + art["layout_manifest"]["sha256"],
                      "scoring": "sha256:" + art["reward_contract"]["sha256"], "reward": recipe["reward_identity"],
                      "paired_reference_cache": "paired-reference-cache:" + recipe["contract_id"]},
        "splits": {"learning": layouts["learning_layout"], "selection": layouts["selection_layout"],
                   "held_out": layouts["held_out_layout"]},
        "rng": {"action_sampling": "independent_policy_rng", "simulator": "paired_environment_seed"},
        "budget": {"max_calls": native_calls, "max_learning_episodes": 2, "max_captures": 0, "max_parallel": 1,
                   "max_wall_seconds": limits["max_wall_seconds"], "episode_timeout_seconds": limits["episode_timeout_seconds"],
                   "max_bytes": limits["max_bytes"], "min_free_bytes": limits["min_free_bytes"]}}
    steps = derive_steps(recipe["contract_id"], layouts["learning_layout"], selection)
    invocation = {
        "format": INVOCATION_FORMAT, "schema_version": 1, "contract_id": recipe["contract_id"],
        "caps": {"native_episodes": native_calls, "sampled_optimizer_episodes": 2, "optimizer_updates": 1, "captures": 0,
                 "concurrent_native_children": 1, "no_retries": True},
        "limits": limits, "scope": "symmetric shared policy with explicit focal side; not a fixed-opponent campaign",
        "focal_side": recipe["focal_side"], "simulator_seed": recipe["simulator_seed"],
        "evaluation_seed": recipe["evaluation_seed"], "action_seeds": recipe["action_seeds"],
        "held_out_never_executed": layouts["held_out_layout"],
        "learning_orientations": layouts["learning_layout"], "selection_orientations": selection, "steps": steps,
        "artifact_sha256": {name: entry["sha256"] for name, entry in art.items()},
        "commands": [
            "python tools/opening_native_pilot.py check --recipe RECIPE",
            "python tools/opening_native_pilot.py prepare --recipe RECIPE --out NEW_PREPARED_DIR",
            "python tools/opening_native_pilot.py create-plan --prepared NEW_PREPARED_DIR --plan-dir NEW_PLAN_DIR",
            "python tools/opening_native_pilot.py execute --prepared NEW_PREPARED_DIR --plan-dir NEW_PLAN_DIR "
            "--summary NEW_SUMMARY.json --confirm-root-authorized"],
        "root_must_supply": ["frozen ach-opening / ach-opening-evidence / ach-opening-learn copies and their pinned sha256",
                             "the real layout qualification receipt (AR-04/05/06) covering every orientation in the plan",
                             "the five native identity values of that frozen build", "initial checkpoint with max_episodes 2",
                             "a NEW contract id (never ACH-1104/1125/1133/1136/1161) and the single global cap above"],
        "interface_notes": ["the plan API requires a non-empty held_out split and the layout qualification receipt must "
                            "list EVERY plan orientation, so the held-out whole layout needs its validity-only load too",
                            "a single selection orientation leaves AR-08's twin-pair reporting unmet; both mates cost a sixth call"]}
    # The frozen plan contract carries the identity of the exact invocation and executor spec it was created for,
    # so a later edit of either file is detectable against the immutable ledger registration.
    plan_spec["contracts"]["paired_reference_cache"] = (
        f"paired-reference-cache:{recipe['contract_id']}:invocation={_digest(invocation)}:executor-spec={_digest(executor_spec)}")
    return executor_spec, plan_spec, invocation


def verify_prepared(prepared_dir, plan_dir):
    """Read/verify once; return the exact invocation and executor-spec objects that may be executed.

    Process-free and write-free. Invalid snapshots raise PilotRefused before opening any executor.
    """
    prepared, problems = Path(prepared_dir), []
    try:
        invocation = json.loads((prepared / "pilot-invocation.json").read_text(encoding="utf-8"))
        executor_spec = json.loads((prepared / "executor-spec.json").read_text(encoding="utf-8"))
        plan_spec = json.loads((prepared / "plan-spec.json").read_text(encoding="utf-8"))
        frozen = json.loads((Path(plan_dir) / "pilot-plan.json").read_text(encoding="utf-8"))["contract"]
    except (OSError, ValueError, KeyError) as error:
        raise PilotRefused([f"prepared set or plan unreadable: {error}"]) from error
    if _canonical(plan_spec) != _canonical(frozen):
        problems.append("plan-spec.json differs from the contract frozen in the created plan")
    expected = (f"paired-reference-cache:{invocation.get('contract_id')}:invocation={_digest(invocation)}"
                f":executor-spec={_digest(executor_spec)}")
    if frozen.get("contracts", {}).get("paired_reference_cache") != expected:
        problems.append("pilot-invocation.json or executor-spec.json is not the one this plan was frozen for")
    if invocation.get("format") != INVOCATION_FORMAT or invocation.get("schema_version") != 1:
        problems.append("pilot-invocation.json has an unsupported format")
    else:
        steps = derive_steps(invocation.get("contract_id"), invocation.get("learning_orientations") or [],
                             invocation.get("selection_orientations") or [])
        if not invocation.get("steps") or invocation["steps"] != steps:
            problems.append("the step sequence is empty, reordered, or not the one derived from the declared orientations")
        caps = invocation.get("caps", {})
        if caps.get("native_episodes") != frozen["budget"]["max_calls"] or caps.get("captures") != 0:
            problems.append("invocation caps differ from the frozen plan budget")
    if problems:
        raise PilotRefused(problems)
    return {"invocation": invocation, "executor_spec": executor_spec}


def substantive_preflight(resolved, **options):
    """Process-free executor preflight using discarded system-temp metadata; target artifacts stay unchanged."""
    executor_spec, plan_spec, _ = build_specs(resolved)
    with tempfile.TemporaryDirectory() as scratch:
        spec_path = Path(scratch) / "executor-spec.json"
        spec_path.write_text(json.dumps(executor_spec), encoding="utf-8")
        plan_dir = Path(scratch) / "plan"
        try:
            plan.write_plan(plan_spec, plan_dir)
            ex.preflight(spec_path, plan_dir, mode="check_only", **options)
        except (ex.ExecutorError, plan.PlanError) as error:
            return [f"executor preflight refuses ({getattr(error, 'code', 'plan_error')}): {error}"]
    return []


def check(recipe_path, *, allow_fake_inputs=False, preflight_options=None):
    """Process-free check using discarded system-temp metadata; ready means every prerequisite passed."""
    try:
        recipe = load_recipe(recipe_path)
    except PilotRefused as error:
        return {"ready": False, "missing": error.problems}
    resolved, problems = validate(recipe, allow_fake_inputs=allow_fake_inputs)
    if not problems:
        problems = substantive_preflight(resolved, **(preflight_options or {}))
    return {"ready": not problems, "missing": problems, "contract_id": recipe.get("contract_id"),
            "native_episode_cap": (2 + 2 + (2 if resolved["paired"] else 1)) if not problems else None}


def prepare(recipe_path, out_dir, *, allow_fake_inputs=False, preflight_options=None):
    """Write the three spec files into a NEW directory, only when nothing is missing."""
    recipe = load_recipe(recipe_path)
    resolved, problems = validate(recipe, allow_fake_inputs=allow_fake_inputs)
    if not problems:
        problems = substantive_preflight(resolved, **(preflight_options or {}))
    if problems:
        raise PilotRefused(problems)
    executor_spec, plan_spec, invocation = build_specs(resolved)
    out = Path(out_dir)
    out.mkdir(parents=True, exist_ok=False)
    hashes = {name: _write_new(out / name, value)
              for name, value in zip(SPEC_FILES, (executor_spec, plan_spec, invocation))}
    return {"prepared": str(out), "sha256": hashes, "native_episode_cap": invocation["caps"]["native_episodes"]}


def create_plan(prepared_dir, plan_dir, *, now=None):
    """Start the single global ledger (the wall deadline begins now). One plan directory per prepared set."""
    spec = json.loads((Path(prepared_dir) / "plan-spec.json").read_text(encoding="utf-8"))
    return plan.write_plan(spec, plan_dir, now=now)["contract_sha256"]


def _progress(executor):
    """Public-API progress: episode states, applied updates and finished evaluations, read from the journal."""
    events = executor.events()
    return {"episodes": executor.status()["episodes"],
            "updates": sum(1 for e in events if e["kind"] == "episodes_consumed"),
            "evaluations": {e["evaluation_id"]: (e.get("status"), e.get("reason"))
                            for e in events if e["kind"] == "evaluation_done"},
            "kinds": {e["kind"] for e in events}}


@contextlib.contextmanager
def _snapshot_executor(plan_dir, executor_spec, options):
    """Give the path-based executor exactly the verified spec, immune to later prepared-file replacement."""
    with tempfile.TemporaryDirectory(prefix="opening-pilot-spec-") as scratch:
        path = Path(scratch) / "executor-spec.json"
        path.write_bytes(ex.json_bytes(executor_spec))
        with ex.PilotExecutor(plan_dir, path, **options) as executor:
            yield executor


def execute(prepared_dir, plan_dir, summary_path, *, confirm_root_authorized=False, resolve_unknown_pid=(),
            executor_options=None):
    """Run or resume the pilot. Every step consults the journal first, so a resume launches nothing already done."""
    if confirm_root_authorized is not True:
        raise PilotRefused(["execute needs the explicit confirm_root_authorized flag; default is read-only"])
    prepared = Path(prepared_dir)
    if Path(summary_path).exists():
        raise PilotRefused([f"{summary_path} already exists; the summary is written once"])
    snapshot = verify_prepared(prepared, plan_dir)  # one verified object, before any executor/process/ledger write
    invocation = snapshot["invocation"]
    outcome = {"contract_id": invocation["contract_id"], "steps": [], "stopped": None}
    options = dict(mode="execute", **(executor_options or {}))
    with _snapshot_executor(plan_dir, snapshot["executor_spec"], options) as executor:
        if list(resolve_unknown_pid or ()):
            executor.resolve_orphans(acknowledge_unknown_pid=list(resolve_unknown_pid))
        before = _progress(executor)["kinds"]
        for step in invocation["steps"]:
            try:
                stop = _run_step(executor, invocation, step, outcome)
            except ex.ExecutorError as error:
                # A refusal (ledger cap, orphan, drift, ...) stops the pilot with its code; nothing is retried.
                outcome["stopped"] = f"{step['step']} refused ({error.code}): {error}"
                stop = True
            if stop:
                break
        snapshot = executor.ledger.snapshot()
        outcome.update(ledger={"calls": snapshot["calls"], "learning_episodes": snapshot["learning_episodes"],
                               "captures": snapshot["captures"], "bytes_written": snapshot["bytes_written"]},
                       resumed=bool(before - {"start", "checkpoint", "authorization_pinned"}),
                       complete=outcome["stopped"] is None, promotion=False)
    with Path(summary_path).open("x", encoding="utf-8") as handle:
        handle.write(json.dumps(outcome, indent=2, sort_keys=True) + chr(10))
    return outcome


def _run_step(executor, invocation, step, outcome):
    """One pilot step; returns True when the pilot must stop. Completed work is skipped from the journal."""
    kind, orient = step["step"], step.get("orientation_id")
    side, seed, actions = invocation["focal_side"], invocation["simulator_seed"], invocation["action_seeds"]

    def record(name, result):
        outcome["steps"].append({"step": name, "result": result})

    if kind == "reference":
        entry = executor.ensure_reference(orient, side, seed)  # a cached reference spends nothing
        record(f"reference:{orient}", "cached" if entry else "failed")
        if entry is None:
            outcome["stopped"] = f"reference {orient} failed; charged, not retried"
            return True
    elif kind == "learning":
        known = _progress(executor)["episodes"].get(step["episode_id"])
        if known is not None:
            record(f"learning:{step['episode_id']}", known)
            if known not in ("ready", "consumed"):
                outcome["stopped"] = f"{step['episode_id']} is {known}; charged, not retried"
                return True
            return False
        result = executor.run_learning_episode({"episode_id": step["episode_id"], "orientation_id": orient,
                                                "focal_side": side, "simulator_seed": seed,
                                                "action_seed": actions[orient.rsplit("#", 1)[1]]})
        record(f"learning:{step['episode_id']}", result["status"])
        if result["status"] != "success":
            outcome["stopped"] = f"{step['episode_id']} {result.get('reason')}; charged, not retried"
            return True
    elif kind == "update":
        ids = [s["episode_id"] for s in invocation["steps"] if s["step"] == "learning"]
        state = executor.reconcile_update(ids)["status"]
        if state == "applied":
            record("update", "already_applied")
            return False
        if state == "reconciled":
            record("update", "update_reconciled")  # executor verified and durably consumed the exact episode set
            return False
        if state == "pending_orphan":
            outcome["stopped"] = (f"update is {state}: an interrupted optimizer call needs the explicit orphan "
                                  "resolution, or its published checkpoint cannot be proven to use these episodes")
            record("update", state)
            return True
        record("update", "applied" if executor.update_batch(ids) else "failed")
    elif kind == "selection_evaluation":
        eval_id = f"sel-{invocation['contract_id']}-{orient.split('#')[-1]}"
        known = _progress(executor)["evaluations"].get(eval_id)
        if known is not None:
            record(f"evaluation:{eval_id}", "already_done" if known[0] == "success" else known[0])
            if known[0] != "success":
                outcome["stopped"] = f"evaluation {eval_id} {known[1]}; charged, not retried"
                return True
            return False
        result = executor.run_evaluation(eval_id, orient, side, invocation["evaluation_seed"])
        record(f"evaluation:{eval_id}", result["status"])
        if result["status"] != "success":
            outcome["stopped"] = f"evaluation {eval_id} {result.get('reason')}; charged, not retried"
            return True
    return False


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest="verb", required=True)
    for name in ("check", "prepare"):
        p = sub.add_parser(name)
        p.add_argument("--recipe", type=Path, required=True)
        if name == "prepare":
            p.add_argument("--out", type=Path, required=True)
    p = sub.add_parser("create-plan")
    p.add_argument("--prepared", type=Path, required=True)
    p.add_argument("--plan-dir", type=Path, required=True)
    p = sub.add_parser("execute")
    p.add_argument("--prepared", type=Path, required=True)
    p.add_argument("--plan-dir", type=Path, required=True)
    p.add_argument("--summary", type=Path, required=True)
    p.add_argument("--confirm-root-authorized", action="store_true")
    p.add_argument("--acknowledge-unknown-pid", action="append", default=[])
    args = parser.parse_args(argv)
    try:
        if args.verb == "check":
            report = check(args.recipe)
            print(json.dumps(report, indent=2))
            return 0 if report["ready"] else 2
        if args.verb == "prepare":
            print(json.dumps(prepare(args.recipe, args.out), indent=2))
        elif args.verb == "create-plan":
            print(create_plan(args.prepared, args.plan_dir))
        else:
            result = execute(args.prepared, args.plan_dir, args.summary,
                             confirm_root_authorized=args.confirm_root_authorized,
                             resolve_unknown_pid=args.acknowledge_unknown_pid)
            print(json.dumps(result, indent=2))
            return 0 if result["complete"] else 3
    except PilotRefused as error:
        print("refused:\n  " + "\n  ".join(error.problems), file=sys.stderr)
        return 2
    except (ex.ExecutorError, plan.PlanError) as error:
        print(f"refused: {error}", file=sys.stderr)
        return 2
    return 0


if __name__ == "__main__":
    sys.exit(main())
