#!/usr/bin/env python3
"""Audited recovery of a procedural training campaign stopped by a controller error (ACH-1101).

    python -B tools/recover-procedural-training.py --root RUN --preflight [--expect-stop-at ISO]
    python -B tools/recover-procedural-training.py --root RUN --recover --acknowledge TOKEN

`--preflight` is read-only. It checks the incident shape, every frozen and pending
binding, the committed lineage, that the recorded child and any trainer from this
campaign are gone, and that the cutoff is still in the future, then prints a report
and an acknowledgment token that binds the approval to the exact evidence reviewed.
`--recover` repeats the checks under the controller lock, requires the same token,
preserves the failed attempt, and only then continues the SAME batch (same seed,
prepared inputs and source checkpoint) as a new attempt (learning-001, job-001).

The frozen controller is loaded unchanged. The recovery driver subclasses its
Campaign only to make optional telemetry tolerant, and wraps its run_owned so
optional-callback failures cannot kill a healthy owned child. Those behavior
changes, and the hashes of this driver and the telemetry helper, are recorded in
the state's `recoveries` entry. The original frozen controller is not edited.
"""
from __future__ import annotations

import argparse
import ctypes
from ctypes import wintypes
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import shutil
import sys
import time

HERE = Path(__file__).resolve().parent
# Loading the frozen campaign's scripts must never write bytecode into its frozen directory.
sys.dont_write_bytecode = True


def _load(name, filename):
    spec = importlib.util.spec_from_file_location(name, HERE / filename)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


controller = _load("recovery_controller_helpers", "run-procedural-training.py")
telemetry = _load("recovery_telemetry", "procedural_telemetry.py")
read, sha_file, verify_files = controller.read, controller.sha_file, controller.verify_files
recorded_process_state = controller.recorded_process_state

BEHAVIOR_CHANGES = [
    "Campaign.status reads optional activity/checkpoint counters with bounded retry and marks stale data; a failed status.json write is recorded, not raised",
    "run_owned on_poll exceptions are logged to telemetry-errors.jsonl and no longer terminate a healthy owned child",
    "a failing run_owned additionally writes error-context.json (filename and traceback) beside its receipt",
    "recovery moves the pending batch to a new attempt (learning-NNN, job-NNN) with the same seed, prepared inputs and source checkpoint",
]


class RecoveryRefused(Exception):
    def __init__(self, message, report=None):
        super().__init__(message)
        self.report = report


def canonical(value):
    return json.dumps(value, sort_keys=True, separators=(",", ":"))


def sha_text(text):
    return hashlib.sha256(text.encode()).hexdigest()


def process_images():
    """(pid, image path) of every process this user can query. Windows only."""
    if sys.platform != "win32":
        raise OSError("process image enumeration requires Windows")
    psapi = ctypes.WinDLL("psapi", use_last_error=True)
    kernel = ctypes.WinDLL("kernel32", use_last_error=True)
    kernel.OpenProcess.argtypes = [wintypes.DWORD, wintypes.BOOL, wintypes.DWORD]
    kernel.OpenProcess.restype = wintypes.HANDLE
    kernel.CloseHandle.argtypes = [wintypes.HANDLE]
    kernel.QueryFullProcessImageNameW.argtypes = [wintypes.HANDLE, wintypes.DWORD, wintypes.LPWSTR, ctypes.POINTER(wintypes.DWORD)]
    kernel.QueryFullProcessImageNameW.restype = wintypes.BOOL
    capacity = 8192
    pids = (wintypes.DWORD * capacity)()
    returned = wintypes.DWORD()
    if not psapi.EnumProcesses(pids, ctypes.sizeof(pids), ctypes.byref(returned)):
        raise ctypes.WinError(ctypes.get_last_error())
    result = []
    for pid in pids[: returned.value // ctypes.sizeof(wintypes.DWORD)]:
        handle = kernel.OpenProcess(0x1000, False, pid)
        if not handle:
            continue  # inaccessible processes cannot be this user's trainer
        try:
            size = wintypes.DWORD(32768)
            buffer = ctypes.create_unicode_buffer(size.value)
            if kernel.QueryFullProcessImageNameW(handle, 0, buffer, ctypes.byref(size)):
                result.append((int(pid), buffer.value))
        finally:
            kernel.CloseHandle(handle)
    return result


def _same_path(a, b):
    return os.path.normcase(os.path.abspath(str(a))) == os.path.normcase(os.path.abspath(str(b)))


def preflight(root, *, process_state=None, image_scan=None, now=None, expect_stop_at=None):
    """Read-only checks; returns {ok, checks, evidence, acknowledgment}."""
    root = Path(root).resolve()
    process_state = process_state or recorded_process_state
    image_scan = image_scan or process_images
    now = now or time.time
    checks, evidence = [], {}

    def check(name, ok, detail=""):
        checks.append({"name": name, "ok": bool(ok), "detail": str(detail)})
        return bool(ok)

    def finish():
        ok = all(c["ok"] for c in checks)
        token = sha_text(canonical(evidence))[:24] if ok else None
        return {"ok": ok, "checks": checks, "evidence": evidence, "acknowledgment": token}

    try:
        plan = read(root / "plan.json")
        state = read(root / "state.json")
    except (OSError, ValueError) as error:
        check("plan_binding", False, f"cannot read plan/state: {error!r}")
        return finish()
    evidence.update(plan_sha256=sha_file(root / "plan.json"), state_sha256=sha_file(root / "state.json"),
                    stop_at=plan.get("stop_at"), deadline_epoch=plan.get("deadline_epoch"),
                    recovery_driver_sha256=sha_file(__file__), telemetry_sha256=sha_file(HERE / "procedural_telemetry.py"),
                    controller_helpers_sha256=sha_file(HERE / "run-procedural-training.py"))
    check("plan_binding", evidence["plan_sha256"] == state.get("plan_sha256"), "plan.json hash must equal state.plan_sha256")
    try:
        verify_files(plan["frozen_sha256"])
        check("frozen_files", True, f"{len(plan['frozen_sha256'])} frozen files verified")
    except (ValueError, KeyError, OSError) as error:
        check("frozen_files", False, error)
    try:
        frozen_controller = plan["scripts"]["run-procedural-training.py"]
        ok = Path(frozen_controller).is_file() and sha_file(frozen_controller) == plan["frozen_sha256"][frozen_controller]
        evidence["frozen_controller_sha256"] = sha_file(frozen_controller) if Path(frozen_controller).is_file() else None
        check("frozen_controller", ok, frozen_controller)
    except (KeyError, OSError) as error:
        check("frozen_controller", False, error)
    pending = state.get("pending")
    completed = state.get("completed") or []
    shape = (state.get("stage") == "stopped" and state.get("stop_reason") == "controller_or_input_error" and isinstance(pending, dict)
             and bool(pending.get("job")) and state.get("next_batch") == len(completed) == pending.get("index") if isinstance(pending, dict) else False)
    check("state_shape", shape, f"stage={state.get('stage')!r} stop_reason={state.get('stop_reason')!r} next_batch={state.get('next_batch')!r} completed={len(completed)}")
    if not isinstance(pending, dict) or not pending.get("job"):
        return finish()
    evidence.update(pending_batch=pending.get("index"), pending_attempt=pending.get("attempt"), seed=pending.get("seed"), source_run=pending.get("source_run"),
                    target_iterations=pending.get("target_iterations"), recoveries=len(state.get("recoveries") or []))

    # Committed lineage: contiguous indices, each checkpoint present, newest bound to its record.
    problems = []
    if [r.get("index") for r in completed] != list(range(len(completed))):
        problems.append("completed batch indices are not 0..n-1")
    for record in completed:
        if not (Path(record.get("run", "")) / "checkpoint.json").is_file():
            problems.append(f"batch {record.get('index')} checkpoint missing")
    last = completed[-1] if completed else None
    if last and not problems:
        try:
            checkpoint = read(Path(last["run"]) / "checkpoint.json")
            actor = checkpoint["actor"]
            if hashlib.sha256(json.dumps(actor, sort_keys=True).encode()).hexdigest() != last["raw_actor_sha256"]:
                problems.append("last actor hash differs from its record")
            if (checkpoint["actor_optimizer"]["step"], checkpoint["critic_optimizer"]["step"]) != (last["actor_optimizer_step"], last["critic_optimizer_step"]):
                problems.append("last optimizer steps differ from their record")
            if actor.get("feature_schema") != "ach-platoon-features-v3" or checkpoint["critic"].get("feature_schema") != actor.get("feature_schema"):
                problems.append("last checkpoint has an unexpected feature schema")
            evidence["last_completed"] = {"index": last["index"], "run": last["run"], "raw_actor_sha256": last["raw_actor_sha256"],
                                          "actor_optimizer_step": last["actor_optimizer_step"], "critic_optimizer_step": last["critic_optimizer_step"],
                                          "checkpoint_sha256": sha_file(Path(last["run"]) / "checkpoint.json")}
        except (KeyError, OSError, ValueError) as error:
            problems.append(f"last checkpoint unreadable: {error!r}")
    expected_source = last["run"] if last else None
    if pending.get("source_run") != expected_source:
        problems.append("pending source_run is not the newest committed run")
    check("lineage", not problems, "; ".join(problems) or f"{len(completed)} committed batches; newest bound to its record")

    try:
        verify_files(pending["bindings"])
        evidence["pending_bindings_sha256"] = sha_text(canonical(pending["bindings"]))
        check("pending_bindings", True, f"{len(pending['bindings'])} pending bindings verified")
    except (ValueError, KeyError, OSError) as error:
        check("pending_bindings", False, error)

    job = Path(pending["job"])
    receipt_path, start_path = job / "final-process.json", job / "start-process.json"
    receipt = start = None
    try:
        receipt, start = read(receipt_path), read(start_path)
    except (OSError, ValueError) as error:
        check("failed_attempt", False, f"receipt/start unreadable: {error!r}")
    if receipt is not None:
        ok = (receipt.get("status") == "controller_error" and receipt.get("controller_interrupted") is False
              and isinstance(receipt.get("actual_exit_code"), int) and receipt.get("deadline_reached") is False
              and isinstance(start.get("pid"), int) and isinstance(start.get("creation_filetime"), int))
        check("failed_attempt", ok, f"status={receipt.get('status')!r} interrupted={receipt.get('controller_interrupted')!r} exit={receipt.get('actual_exit_code')!r}")
        evidence.update(receipt_sha256=sha_file(receipt_path), start_sha256=sha_file(start_path),
                        pid=start.get("pid"), creation_filetime=start.get("creation_filetime"), prior_error=receipt.get("error"))
        activity = Path(pending["folder"]) / "activity.json"
        evidence["activity_sha256"] = sha_file(activity) if activity.is_file() else None

    folder, attempt = Path(pending["folder"]), pending.get("attempt")
    run = Path(pending["run"])
    isolation = []
    if run.exists() and (not run.is_dir() or any(run.iterdir())):
        isolation.append(f"{run.name} is not empty or has a checkpoint")
    if not isinstance(attempt, int):
        isolation.append("attempt is not an integer")
    else:
        for name in (f"learning-{attempt + 1:03d}", f"attempt-{attempt:03d}-evidence"):
            if (folder / name).exists():
                isolation.append(f"{name} already exists")
        if run.name != f"learning-{attempt:03d}":
            isolation.append("pending run name does not match its attempt")
    jobs = sorted(p.name for p in folder.glob("job-*"))
    if jobs and jobs[-1] != job.name:
        isolation.append(f"a newer job folder exists: {jobs[-1]}")
    check("attempt_isolation", not isolation, "; ".join(isolation) or "no checkpoint or later attempt artifacts")

    if start is not None and isinstance(start.get("pid"), int):
        try:
            alive, identity = process_state(start["pid"])
        except Exception as error:
            check("child_gone", False, f"process state unknown: {error!r}")
        else:
            evidence["process"] = {"pid": start["pid"], "creation_filetime": start.get("creation_filetime"), "alive": bool(alive), "observed_identity": identity}
            if not alive:
                check("child_gone", True, "recorded PID is not running")
            elif identity is None or identity == start.get("creation_filetime"):
                check("child_gone", False, "recorded child identity is alive or unknown")
            else:
                check("child_gone", True, "PID reused by a process with a different creation identity")
    else:
        check("child_gone", False, "no recorded PID")
    trainer = plan.get("trainer")
    try:
        running = [pid for pid, image in image_scan() if trainer and _same_path(image, trainer)]
        check("trainer_images", not running, f"running processes of the frozen trainer image: {running}" if running else "no process of the frozen trainer image")
    except Exception as error:
        check("trainer_images", False, f"cannot enumerate process images: {error!r}")

    deadline = plan.get("deadline_epoch")
    reasons = []
    if not isinstance(deadline, (int, float)) or now() >= deadline:
        reasons.append("cutoff has passed or is invalid")
    if expect_stop_at is not None:
        try:
            if controller.parse_deadline(expect_stop_at) != deadline:
                reasons.append("cutoff differs from the approved --expect-stop-at")
        except ValueError as error:
            reasons.append(str(error))
    check("deadline", not reasons, "; ".join(reasons) or f"cutoff {plan.get('stop_at')} unchanged and in the future")
    try:
        free = shutil.disk_usage(root).free
        size = sum(p.stat().st_size for p in root.rglob("*") if p.is_file())
        check("limits", free >= plan["minimum_free_bytes"] and size <= plan["maximum_artifact_bytes"], f"free={free} artifact_bytes={size}")
    except (OSError, KeyError) as error:
        check("limits", False, error)
    return finish()


def load_frozen(root):
    """Load the campaign's own hash-verified controller module, unchanged."""
    root = Path(root).resolve()
    plan = read(root / "plan.json")
    path = plan["scripts"]["run-procedural-training.py"]
    if sha_file(path) != plan["frozen_sha256"][path]:
        raise ValueError("frozen controller differs from its recorded hash")
    return controller.load_module("frozen_campaign_controller", path)


def install_run_owned_guard(frozen):
    """Wrap run_owned: callback failures are logged, genuine failures keep their context."""
    original = frozen.run_owned
    if getattr(original, "_ach1101_guarded", False):
        return original
    diagnostic_errors = telemetry.TelemetryLog()

    def guarded(command, folder, deadline, **kwargs):
        inner = kwargs.get("on_poll")
        if inner is not None:
            def callback(process, job_folder):
                try:
                    inner(process, job_folder)
                except Exception as error:
                    # The frozen controller propagates callbacks and kills its
                    # child on error. Every operation used only to diagnose an
                    # optional callback failure must therefore be best effort.
                    try:
                        context = telemetry.error_context(error, "on_poll")
                        diagnostic_errors.record("on_poll", context)
                        line = json.dumps({"utc": telemetry.utc(), "context": context})
                        with (Path(job_folder) / "telemetry-errors.jsonl").open("a", encoding="utf-8") as stream:
                            stream.write(line + "\n")
                    except Exception as log_error:
                        try:
                            diagnostic_errors.record("telemetry_log_write", telemetry.error_context(log_error, "on_poll_logging"))
                        except Exception:
                            pass
            kwargs["on_poll"] = callback
        try:
            return original(command, folder, deadline, **kwargs)
        except Exception as error:
            try:
                frozen.persist(Path(folder) / "error-context.json", telemetry.error_context(error, "run_owned"))
            except Exception:
                pass
            raise

    guarded._ach1101_guarded = True
    guarded.telemetry_errors = diagnostic_errors
    frozen.run_owned = guarded
    return guarded


def recovered_campaign(frozen):
    """The frozen Campaign with tolerant optional telemetry and nothing else changed."""

    class RecoveredCampaign(frozen.Campaign):
        def status(self, force=False):
            now = time.time()
            if not force and now - self.last_status < 5:
                return
            self.last_status = now
            if not hasattr(self, "telemetry"):
                self.telemetry = telemetry.TelemetryLog()
                self.activity_view = telemetry.ActivityView()
                self.checkpoint_view = telemetry.ActivityView()
            pending = self.state["pending"]
            checkpoint = activity = None
            if pending:
                data, error = telemetry.read_optional(Path(pending["run"]) / "checkpoint.json")
                if error:
                    self.telemetry.record("checkpoint_read", error)
                checkpoint = self.checkpoint_view.update(data, error, frozen.utc())
                activity_path = Path(pending["folder"]) / "activity.json"
                current = True  # an activity file older than this attempt's launch belongs to a previous attempt
                if pending.get("job"):
                    try:
                        launched = (Path(pending["job"]) / "prelaunch.json").stat().st_mtime
                    except OSError:
                        current = False  # not launched yet: no activity of this attempt can exist
                    else:
                        try:
                            current = activity_path.stat().st_mtime >= launched
                        except OSError:
                            current = True
                if current:
                    data, error = telemetry.read_optional(activity_path)
                    if error:
                        self.telemetry.record("activity_read", error)
                    activity = self.activity_view.update(data, error, frozen.utc())
            episodes = sum(r["episodes"] for r in self.state["completed"]) + (checkpoint or {}).get("completed_episodes", 0)
            ticks = sum(r["native_ticks"] for r in self.state["completed"]) + (checkpoint or {}).get("native_ticks", 0)
            updates = sum(r["iterations"] for r in self.state["completed"]) + (checkpoint or {}).get("completed_iterations", 0)
            status = {"schema_version": 1, "updated_utc": frozen.utc(), "stage": self.state["stage"], "stop_reason": self.state["stop_reason"],
                      "stop_at": self.plan["stop_at"], "seconds_remaining": max(0, self.plan["deadline_epoch"] - now),
                      "completed_batches": len(self.state["completed"]), "completed_updates": updates, "committed_episodes": episodes,
                      "committed_native_ticks": ticks, "active_batch": pending["index"] if pending else None, "phase_activity": activity,
                      "workers": self.plan["workers"], "last_completed": self.state["completed"][-1] if self.state["completed"] else None,
                      "production_promoted": False, "recovered_controller": True,
                      "qualification": "Fresh train/development batches are optimization data; per-batch best is not a globally qualified champion."}
            if self.telemetry.counts:
                status["telemetry"] = self.telemetry.summary()
            failure = telemetry.safe_persist(frozen.persist, self.root / "status.json", status)
            if failure:
                self.telemetry.record("status_write", failure)
            if force or now - self.last_console >= 15:
                self.last_console = now
                stale = " (stale)" if activity and activity.get("stale") else ""
                phase = f'; phase {activity.get("phase")} {activity.get("completed_episodes", 0)}/{activity.get("total_episodes", 0)} episodes{stale}' if activity else ""
                print(f'{self.state["stage"]}: batch {status["active_batch"]}, {updates} committed updates, {episodes} episodes, {ticks} ticks; '
                      f'{status["seconds_remaining"] / 3600:.2f}h to cutoff{phase} [recovered controller]', flush=True)

    return RecoveredCampaign


def execute_recovery(root, acknowledgment, *, process_state=None, image_scan=None, now=None, expect_stop_at=None, runner=None):
    root = Path(root).resolve()
    options = dict(process_state=process_state, image_scan=image_scan, now=now, expect_stop_at=expect_stop_at)
    report = preflight(root, **options)
    if not report["ok"]:
        raise RecoveryRefused("preflight failed: " + ", ".join(c["name"] for c in report["checks"] if not c["ok"]), report)
    if not acknowledgment or acknowledgment != report["acknowledgment"]:
        raise RecoveryRefused("acknowledgment does not match the current evidence; re-run --preflight and review it", report)
    frozen = load_frozen(root)
    install_run_owned_guard(frozen)
    campaign = recovered_campaign(frozen)(root)  # acquires the controller lock; raises if another controller owns it
    try:
        again = preflight(root, **options)
        if not again["ok"] or again["acknowledgment"] != acknowledgment:
            raise RecoveryRefused("evidence changed after the lock was acquired", again)
        pending = campaign.state["pending"]
        folder = Path(pending["folder"])
        old_job = Path(pending["job"])
        evidence = folder / f"attempt-{pending['attempt']:03d}-evidence"
        evidence.mkdir()
        files = {}
        for name, source in (("final-process.json", old_job / "final-process.json"), ("start-process.json", old_job / "start-process.json"),
                             ("prelaunch.json", old_job / "prelaunch.json"), ("activity.json", folder / "activity.json"),
                             ("status.json", root / "status.json"), ("state-before-recovery.json", root / "state.json")):
            if source.is_file():
                shutil.copyfile(source, evidence / name)
                if sha_file(evidence / name) != sha_file(source):
                    raise RecoveryRefused(f"evidence copy of {name} differs from its source")
                files[name] = sha_file(evidence / name)
        frozen.persist(evidence / "manifest.json", {"schema_version": 1, "created_utc": frozen.utc(), "source_job": str(old_job), "acknowledgment": acknowledgment, "files": files})
        state = campaign.state
        receipt = read(old_job / "final-process.json")
        state["recoveries"].append({
            "kind": "audited_controller_error_recovery", "batch": pending["index"], "job": str(old_job), "receipt": receipt,
            "receipt_sha256": sha_file(old_job / "final-process.json"), "prior_error": state.get("error"), "prior_error_context": state.get("error_context"),
            "acknowledgment": acknowledgment, "process_check": again["evidence"].get("process"), "evidence_copy": str(evidence),
            "recovery_driver_sha256": sha_file(__file__), "telemetry_sha256": sha_file(HERE / "procedural_telemetry.py"),
            "frozen_controller_sha256": again["evidence"].get("frozen_controller_sha256"), "behavior_changes": BEHAVIOR_CHANGES,
            "patched_symbols": ["Campaign.status", "run_owned"], "observed_utc": frozen.utc()})
        state.pop("error", None)
        state.pop("error_context", None)
        pending["attempt"] += 1
        pending["run"] = str(folder / f"learning-{pending['attempt']:03d}")
        pending["job"] = None
        state.update(stage="ready", stop_reason=None)
        campaign.save()
        return (runner or (lambda c: c.run()))(campaign)
    finally:
        campaign.lock.close()


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--root", type=Path, required=True)
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--preflight", action="store_true")
    mode.add_argument("--recover", action="store_true")
    parser.add_argument("--acknowledge", help="token printed by a reviewed --preflight")
    parser.add_argument("--expect-stop-at", help="the approved cutoff (ISO timestamp with offset); refused if the plan differs")
    args = parser.parse_args(argv)
    if args.recover and not args.acknowledge:
        parser.error("--recover requires --acknowledge TOKEN from a reviewed --preflight")
    try:
        if args.preflight:
            report = preflight(args.root, expect_stop_at=args.expect_stop_at)
            print(json.dumps(report, indent=2, sort_keys=True))
            return 0 if report["ok"] else 2
        if sys.platform != "win32":
            parser.error("recovery launches an owned background trainer and requires Windows")
        return execute_recovery(args.root, args.acknowledge, expect_stop_at=args.expect_stop_at)
    except RecoveryRefused as refused:
        print(f"recover-procedural-training: refused: {refused}", file=sys.stderr)
        if refused.report is not None:
            print(json.dumps(refused.report, indent=2, sort_keys=True), file=sys.stderr)
        return 2
    except (OSError, ValueError, KeyError) as error:
        print(f"recover-procedural-training: {error}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
