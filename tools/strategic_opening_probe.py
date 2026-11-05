#!/usr/bin/env python3
"""Finite ACH-1226 probe. check is read-only; preview has no World call.

Root explicitly invokes register after all six pure previews. run-case accepts
only the next frozen case, charges durably before launch, and never retries.
Owned child/lease/journal primitives reuse the existing pilot executor, whose
exact bytes are pinned in preview and registration receipts.
"""
import argparse
import importlib.util
import json
import os
from pathlib import Path
import shutil
import time

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent


def load_module(name, filename):
    spec = importlib.util.spec_from_file_location(name, HERE / filename)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


owned = load_module("strategic_owned_primitives", "opening_pilot_executor.py")
family = load_module("strategic_case_preparation", "prepare-strategic-opening.py")
LIMITS = dict(max_calls=6, max_captures=4, max_ticks=9000,
              wall_seconds=2700, per_attempt_seconds=180,
              output_bytes=2 * 1024**3, min_free_bytes=20 * 1024**3,
              parallelism=1, retries=0, optimizer_updates=0,
              preview_seconds=30, preview_bytes=32 * 1024**2)
MANIFEST_SHA = "c11529764824990804276bc07b2077dae11004d8c0e3f2b8ac02aad3455bf86e"
BUILD_RECEIPT_SHA = "1f3825cfa0ca9e6ccd8c833abe63b0edcc3579fb5384410354bb9f737b1ff5f3"
EXPECTED_EXE = ROOT / "runs/ach-1226/frozen/ach-opening.exe"
DEFAULT_FAMILY = ROOT / "examples/bar-opening/strategic-v1"


def need(condition, message):
    if not condition:
        raise ValueError(message)


def read(path):
    def invalid(token):
        raise ValueError("nonfinite JSON: " + token)
    return json.loads(Path(path).read_text(encoding="utf-8-sig"), parse_constant=invalid)


sha = owned.sha256_file
write = owned.write_json_new


def pin(path):
    path = Path(path).resolve()
    return dict(path=str(path), sha256=sha(path))


def verify_pin(record):
    need(sha(record["path"]) == record["sha256"], "frozen bytes changed: " + record["path"])


def input_binding(prepared, executable, build_receipt):
    prepared, executable, build_receipt = map(lambda p: Path(p).resolve(), (prepared, executable, build_receipt))
    need(executable == EXPECTED_EXE.resolve() and sha(build_receipt) == BUILD_RECEIPT_SHA, "unknown ACH-1226 executable/build registration")
    need(sha(prepared / "preparation.json") == MANIFEST_SHA, "unknown/changed strategic family")
    need(family.check(prepared) == [], "strategic family check failed")
    receipt = read(build_receipt)
    artifact = receipt["artifacts"]["ach-opening.exe"]
    need(Path(artifact["path"]).resolve() == executable and sha(executable) == artifact["sha256"], "unknown executable or receipt mismatch")
    need("target" not in [p.lower() for p in executable.parts], "executable must be frozen outside Cargo target")
    need(receipt["sources"] and receipt["build_identity"]["algorithm"] == "fnv1a64-path-and-content-v1", "missing source closure")
    pins = [pin(prepared / "preparation.json"), pin(HERE / "prepare-strategic-opening.py"),
            pin(HERE / "opening_pilot_executor.py"), pin(__file__), pin(build_receipt), pin(executable)]
    manifest = read(prepared / "preparation.json")
    pins.extend(dict(path=str((prepared / relative).resolve()), sha256=digest)
                for relative, digest in manifest["files"].items())
    pins.extend(dict(path=str(Path(record["path"]).resolve()), sha256=record["sha256"])
                for record in receipt["sources"])
    pins.append(dict(receipt["build_metadata"]))
    for record in pins:
        verify_pin(record)
    return dict(prepared=str(prepared), executable=str(executable), build_receipt=str(build_receipt), pins=pins,
                cases=[dict(id=r[0], scenario=pin(prepared / (r[0] + ".json")), capture=r[3]) for r in family.CASES])


def verify_binding(binding):
    need(Path(binding["executable"]).resolve() == EXPECTED_EXE.resolve()
         and sha(binding["build_receipt"]) == BUILD_RECEIPT_SHA, "unknown bound executable/build receipt")
    for record in binding["pins"]:
        verify_pin(record)
    need([r["id"] for r in binding["cases"]] == [r[0] for r in family.CASES], "unknown case labels/order")
    need([r["capture"] for r in binding["cases"]] == [r[3] for r in family.CASES], "capture selection changed")
    need(sha(Path(binding["prepared"]) / "preparation.json") == MANIFEST_SHA, "family identity changed")


def validate_preview(preview, case):
    need(set(preview) == set(owned.PREVIEW_KEYS) and preview["schema_version"] == 1, "unknown preview schema")
    need(owned._is_hex64(preview["plan_sha256"]), "invalid plan SHA256")
    scenario = Path(case["scenario"]["path"])
    config = read(scenario)
    inputs = preview["inputs"]
    need(set(inputs) == set(owned.PREVIEW_INPUT_KEYS) and owned._is_hex64(inputs["config_sha256"]), "invalid preview input receipt")
    for field, key in (("catalog_path", "catalog_sha256"), ("map_path", "map_sha256")):
        need(inputs[key] == sha(scenario.parent / config[field]), "preview input mismatch: " + key)
    wind = config.get("adaptive_energy", {}).get("wind_contract_path")
    need(inputs["wind_contract_sha256"] == (sha(scenario.parent / wind) if wind else None), "preview wind mismatch")
    need([s["side"] for s in preview["sides"]] == [0, 1], "invalid preview sides")
    for side in preview["sides"]:
        count = side["required_initial_jobs"]
        need(type(count) is int and count > 0 and count == len(side["bootstrap_jobs"]), "invalid bootstrap prefix")
        need(side["host_jobs"][:count] == side["bootstrap_jobs"], "host prefix changed")
    need(config["name"] == "ACH-1226 strategic-v1 " + case["id"] and config["seed"] == 1226
         and config["max_ticks"] == 9000 and config["capture_replay"] == case["capture"], "case mechanics changed")


def free_space(path):
    return shutil.disk_usage(path).free


def preview_all(prepared, executable, build_receipt, out, *, launcher=owned.run_owned, free_bytes=None):
    binding = input_binding(prepared, executable, build_receipt)
    out = Path(out).resolve()
    # Root may already have collected the six owned pure previews while this
    # controller was being reviewed. Adopt exact outputs, never rerun them.
    if out.exists():
        need(not (out / "previews.json").exists(), "aggregate preview receipt already exists")
        previews = []
        for case in binding["cases"]:
            preview_path = out / case["id"] / "preview.json"
            process_path = out / case["id"] / "process.json"
            process = read(process_path)
            need(process["status"] == "exited" and process["returncode"] == 0, "root pure preview failed: " + case["id"])
            need(process.get("elapsed", 0) <= LIMITS["preview_seconds"]
                 and owned.tree_bytes(preview_path.parent) <= LIMITS["preview_bytes"], "root pure preview bounds exceeded")
            validate_preview(read(preview_path), case)
            previews.append(dict(id=case["id"], preview=pin(preview_path), process=pin(process_path)))
        result = dict(format="ach-strategic-v1-previews", world_calls=0, binding=binding, previews=previews)
        write(out / "previews.json", result)
        return result
    out.mkdir(parents=True, exist_ok=False)
    free_bytes = free_bytes or (lambda: free_space(out))
    need(free_bytes() >= LIMITS["min_free_bytes"], "preview free-space floor")
    with_lease = owned._Lock(out / "lease.lock")
    try:
        journal = owned.Journal(out / "preview-journal.jsonl", owned.digest(binding))
        previews = []
        for case in binding["cases"]:
            verify_binding(binding)
            stem = out / case["id"]
            stdout, stderr = Path(str(stem) + ".json"), Path(str(stem) + ".stderr.log")
            result = launcher([binding["executable"], "--preview", case["scenario"]["path"]], cwd=out,
                env=os.environ.copy(), stdout_path=stdout, stderr_path=stderr,
                timeout_seconds=LIMITS["preview_seconds"], byte_limit=LIMITS["preview_bytes"],
                measure=lambda: owned.tree_bytes(stdout) + owned.tree_bytes(stderr),
                min_free_bytes=LIMITS["min_free_bytes"], free_bytes=free_bytes,
                before_launch=lambda: journal.append(dict(kind="preview_intent", case=case["id"], world_calls=0)),
                on_launch=lambda pid: journal.append(dict(kind="preview_pid", case=case["id"], pid=pid)))
            write(Path(str(stem) + ".process.json"), result)
            need(result["status"] == "exited" and result["returncode"] == 0, "pure preview failed: " + case["id"])
            validate_preview(read(stdout), case)
            previews.append(dict(id=case["id"], preview=pin(stdout), process=pin(Path(str(stem) + ".process.json"))))
        verify_binding(binding)
        result = dict(format="ach-strategic-v1-previews", world_calls=0, binding=binding, previews=previews)
        write(out / "previews.json", result)
        return result
    finally:
        with_lease.release()


def verify_previews(preview_dir):
    preview_dir = Path(preview_dir).resolve()
    record = read(preview_dir / "previews.json")
    need(record["format"] == "ach-strategic-v1-previews" and record["world_calls"] == 0, "unknown preview receipt")
    verify_binding(record["binding"])
    need([p["id"] for p in record["previews"]] == [r[0] for r in family.CASES], "missing/extra previews")
    for preview, case in zip(record["previews"], record["binding"]["cases"]):
        verify_pin(preview["preview"])
        verify_pin(preview["process"])
        process = read(preview["process"]["path"])
        need(process["status"] == "exited" and process["returncode"] == 0, "unsuccessful preview receipt")
        validate_preview(read(preview["preview"]["path"]), case)
    return record


def register(preview_dir, out, *, now=None):
    previews = verify_previews(preview_dir)
    out = Path(out).resolve()
    out.mkdir(parents=True, exist_ok=False)
    lease = owned._Lock(out / "lease.lock")
    try:
        now = time.time() if now is None else now
        qualification = dict(schema_version=2, max_calls=6, max_captures=4, expectations=[
            "ACH-1226 six frozen scripted strategic opening cases, each at most9000 ticks; no retries, optimizer or promotion. Root controller owns process/wall/disk bounds."])
        write(out / "qualification.json", qualification)
        record = dict(format="ach-strategic-v1-contract", contract_id="ach-1226-strategic-v1",
            registered_at=now, deadline=now + LIMITS["wall_seconds"], limits=LIMITS,
            previews=pin(Path(preview_dir) / "previews.json"), binding=previews["binding"],
            qualification=pin(out / "qualification.json"), outcome_filter=False,
            limitations=["Hashes bind bytes, not producing-process provenance.", "Output limits poll at50ms; one interval overshoot is measured and fails the attempt.",
                         "Later adaptive offers are outside the initial prepared-plan receipt."])
        write(out / "registration.json", record)
        owned.Journal(out / "journal.jsonl", sha(out / "registration.json")).append(dict(kind="registered", contract_id=record["contract_id"]))
        return record
    finally:
        lease.release()


def check_registered(run_dir):
    run_dir = Path(run_dir).resolve()
    registration = read(run_dir / "registration.json")
    need(registration["format"] == "ach-strategic-v1-contract" and registration["contract_id"] == "ach-1226-strategic-v1", "unknown root contract")
    need(registration["limits"] == LIMITS and registration["outcome_filter"] is False, "contract limits changed")
    need(registration["deadline"] == registration["registered_at"] + LIMITS["wall_seconds"], "contract deadline changed")
    verify_binding(registration["binding"])
    verify_pin(registration["qualification"])
    verify_pin(registration["previews"])
    previews = verify_previews(Path(registration["previews"]["path"]).parent)
    need(previews["binding"] == registration["binding"], "contract/preview binding changed")
    need(read(registration["qualification"]["path"])["max_calls"] == 6 and read(registration["qualification"]["path"])["max_captures"] == 4, "native qualification changed")
    journal = owned.Journal(run_dir / "journal.jsonl", sha(run_dir / "registration.json"))
    events = journal.read()
    charges = [event for event in events if event["kind"] == "charged"]
    need([row["case"] for row in charges] == [r[0] for r in family.CASES[:len(charges)]] and len(charges) <= 6, "unknown/duplicate call charges")
    need(sum(row["capture"] for row in charges) <= 4, "capture charges exceeded")
    native_path = Path(registration["qualification"]["path"]).with_suffix(".ledger.jsonl")
    native = []
    if native_path.exists():
        data = native_path.read_bytes()
        need(not data or data.endswith(b"\n"), "interrupted native ledger tail")
        native = [json.loads(line) for line in data.splitlines()]
        seen = set()
        for i, row in enumerate(native):
            case_id = str(row["case"]).removeprefix("ACH-1226 strategic-v1 ")
            match = next((c for c in charges if c["case"] == case_id), None)
            need(match is not None and case_id not in seen, "unknown/duplicate native call")
            need(row["case"] == "ACH-1226 strategic-v1 " + case_id
                 and row["stage"] == "C" and row["call"] == i + 1 and row["max_ticks"] == 9000
                 and row["full_capture"] == match["capture"] and row["recorded_before_execution"] is True,
                 "native call exceeds registered case")
            need(row["qualification_identity"] == owned.fnv1a64_bytes(Path(registration["qualification"]["path"]).read_bytes()), "native ledger contract identity changed")
            seen.add(case_id)
    return registration, journal, events, charges


def validate_consumed(out, case, preview, qualification):
    out = Path(out)
    need(sha(out / "scenario.json") == case["scenario"]["sha256"], "consumed scenario changed")
    manifest, result = read(out / "manifest.json"), read(out / "result.json")
    need(manifest["effective_plan"] == preview and manifest["effective_plan"]["plan_sha256"] == preview["plan_sha256"], "consumed effective plan changed")
    for label, key in (("map", "map_sha256"), ("catalog", "catalog_sha256"), ("wind-contract", "wind_contract_sha256")):
        digest = preview["inputs"][key]
        path = out / "inputs" / (label + ".json")
        need((digest is None and not path.exists()) or (digest is not None and sha(path) == digest), "consumed input changed: " + label)
    need(sha(out / "inputs/qualification-manifest.json") == qualification["sha256"], "consumed qualification changed")
    need(result["name"] == "ACH-1226 strategic-v1 " + case["id"] and int(result["seed"]) == 1226, "result case identity changed")
    need(type(result["ticks"]) is int and 0 <= result["ticks"] <= 9000, "result horizon exceeded")
    return dict(result=pin(out / "result.json"), manifest=pin(out / "manifest.json"), ticks=result["ticks"],
                horizon_complete=result["ticks"] == 9000, status="completed" if result["ticks"] == 9000 else "censored")


def run_case(run_dir, case_id, *, launcher=owned.run_owned, free_bytes=None, clock=time.time):
    run_dir = Path(run_dir).resolve()
    lease = owned._Lock(run_dir / "lease.lock")
    try:
        registration, journal, events, charges = check_registered(run_dir)
        need(len(charges) < 6, "six-case budget exhausted")
        need(case_id == family.CASES[len(charges)][0], "only the next frozen case is permitted")
        finished = {e["case"] for e in events if e["kind"] == "finished"}
        need(all(c["case"] in finished for c in charges), "unfinished owned attempt; inspect/clean owned PID before continuing; never retry")
        need(clock() < registration["deadline"], "root contract wall exhausted")
        free_bytes = free_bytes or (lambda: free_space(run_dir))
        need(free_bytes() >= LIMITS["min_free_bytes"], "root contract free-space floor")
        previews = read(registration["previews"]["path"])
        case = registration["binding"]["cases"][len(charges)]
        preview = read(previews["previews"][len(charges)]["preview"]["path"])
        attempt = run_dir / "attempts" / case_id
        attempt.mkdir(parents=True, exist_ok=False)
        # Everything retained by this run plus its pure previews counts once.
        preview_root = Path(registration["previews"]["path"]).parent
        measure = lambda: owned.tree_bytes(run_dir) + (0 if preview_root.is_relative_to(run_dir) else owned.tree_bytes(preview_root))
        need(measure() < LIMITS["output_bytes"], "root contract output cap")
        argv = [registration["binding"]["executable"], "--scenario", case["scenario"]["path"],
                "--out", str(attempt / "out"), "--qualification", registration["qualification"]["path"]]
        write(attempt / "intent.json", dict(case=case_id, argv=argv, scenario=case["scenario"],
            plan_sha256=preview["plan_sha256"], preview=previews["previews"][len(charges)]["preview"],
            charged_before_launch=True, capture=case["capture"]))
        # Journal.append flushes/fsyncs; a crash here permanently consumes this
        # case/capture even if Popen or native registration never succeeds.
        journal.append(dict(kind="charged", case=case_id, capture=case["capture"], tick_limit=9000,
            charged_at=clock(), intent=pin(attempt / "intent.json")))
        outcome = dict(case=case_id, status="failed", reason="interrupted_before_process")
        try:
            verify_binding(registration["binding"])
            remaining = min(LIMITS["per_attempt_seconds"], registration["deadline"] - clock())
            need(remaining > 0, "root contract wall exhausted at launch")
            process = launcher(argv, cwd=attempt, env=os.environ.copy(),
                stdout_path=attempt / "stdout.log", stderr_path=attempt / "stderr.log",
                timeout_seconds=remaining, byte_limit=LIMITS["output_bytes"], measure=measure,
                min_free_bytes=LIMITS["min_free_bytes"], free_bytes=free_bytes,
                before_launch=lambda: journal.append(dict(kind="launch_intent", case=case_id)),
                on_launch=lambda pid: journal.append(dict(kind="owned_pid", case=case_id, pid=pid)))
            outcome["process"] = process
            need(process["status"] == "exited" and process["returncode"] == 0, "native child " + process["status"] + "/" + str(process["returncode"]))
            verify_binding(registration["binding"])
            outcome.update(validate_consumed(attempt / "out", case, preview, registration["qualification"]))
            _, _, _, _ = check_registered(run_dir)
            native_path = Path(registration["qualification"]["path"]).with_suffix(".ledger.jsonl")
            need(native_path.exists() and any(read_row.get("case") == "ACH-1226 strategic-v1 " + case_id
                for read_row in [json.loads(line) for line in native_path.read_bytes().splitlines()]), "successful output lacks charged native call")
            outcome["reason"] = "recorded outcome; strategic usefulness is analyzed separately"
        except Exception as error:
            outcome["status"] = "failed"
            outcome["reason"] = str(error)
        outcome["retained_bytes_total"] = measure()
        write(attempt / "outcome.json", outcome)
        journal.append(dict(kind="finished", case=case_id, outcome=pin(attempt / "outcome.json"), status=outcome["status"]))
        return outcome
    finally:
        lease.release()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("command", choices=["check", "preview", "register", "run-case"])
    parser.add_argument("--prepared", type=Path, default=DEFAULT_FAMILY)
    parser.add_argument("--exe", type=Path)
    parser.add_argument("--build-receipt", type=Path)
    parser.add_argument("--preview-dir", type=Path)
    parser.add_argument("--out", type=Path)
    parser.add_argument("--run-dir", type=Path)
    parser.add_argument("--case")
    args = parser.parse_args()
    if args.command == "preview":
        result = preview_all(args.prepared, args.exe, args.build_receipt, args.out)
    elif args.command == "register":
        result = register(args.preview_dir, args.out)
    elif args.command == "run-case":
        result = run_case(args.run_dir, args.case)
    elif args.run_dir:
        reg, _, _, charges = check_registered(args.run_dir)
        result = dict(ok=True, contract_id=reg["contract_id"], charged_calls=len(charges), world_calls_launched_by_check=0)
    elif args.preview_dir:
        result = dict(ok=True, cases=len(verify_previews(args.preview_dir)["previews"]), world_calls_launched_by_check=0)
    else:
        result = dict(ok=True, binding=input_binding(args.prepared, args.exe, args.build_receipt), world_calls_launched_by_check=0)
    print(json.dumps(result, indent=2))


if __name__ == "__main__":
    main()
