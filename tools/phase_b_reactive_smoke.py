"""Freeze and run the four-style, three-arm schema 3 native smoke matrix."""
import argparse
from collections import Counter
from copy import deepcopy
import hashlib
import json
from pathlib import Path
import subprocess
import time

from tools import ach_hierarchical_grounding as grounding
from tools import ach_multiregime_all_pairs as pairs
from tools import strategy_v3_fit_primitives as v3
from tools.audit_operations_delivery import audit_source_trace

STYLES = ("eco_greed", "early_raider", "turret_turtle", "siege_counter")
STYLE_ACTIONS = dict(eco_greed=0, early_raider=2, turret_turtle=1, siege_counter=3)


def write(path, value):
    with Path(path).open("xb") as stream:
        stream.write(grounding.raw(value))


def prepare(root, binary, batch, seed_base, enemy_shift, factory_back_offset):
    root = Path(root)
    output = root / batch
    output.mkdir(exist_ok=False)
    identity = v3.export(v3.initialize(0, 0))
    cases = []
    for index, style in enumerate(STYLES, 1):
        source = root / "inputs" / f"delivery-{index:02}.json"
        scenario = json.loads(source.read_text(encoding="utf-8"))
        scenario["name"] = f"schema3-{style}"
        scenario["schema_version"] = 3
        scenario["seed"] = seed_base + index
        scenario["capture_construction_trace"] = False
        # Mandatory opener only: one or two extractors plus the factory.
        # Later economy and production are selected by the reactive host.
        scenario["plans"][1] = scenario["plans"][1][:3]
        if enemy_shift:
            # Move the opposing home and its authored extractor nodes toward
            # the candidate. This is an explicitly synthetic engagement layout.
            start0 = scenario["starts"][0]["position"]["x"]
            start1 = scenario["starts"][1]["position"]["x"]
            delta = enemy_shift if start1 < start0 else -enemy_shift
            world = json.loads(Path(scenario["map_path"]).read_text(encoding="utf-8"))
            for job in scenario["plans"][1]:
                if job["definition"] == "armmex":
                    pos = job["position"]
                    matches = [node for node in world["metal_nodes"]
                               if abs(node["x"] - pos["x"]) < .01 and abs(node["z"] - pos["z"]) < .01]
                    if len(matches) != 1:
                        raise ValueError("translated extractor must match exactly one source metal node")
                    matches[0]["x"] += delta
                job["position"]["x"] += delta
            scenario["starts"][1]["position"]["x"] += delta
            world["map_name"] += " [synthetic closer opponent]"
            world["content_hash"] = "synthetic:phase-b-smoke:" + hashlib.sha256(grounding.raw(world)).hexdigest()
            folder = output / style
            folder.mkdir(parents=True)
            map_path = folder / "translated-map.json"
            write(map_path, world)
            scenario["map_path"] = str(map_path.resolve())
        if factory_back_offset:
            home = scenario["starts"][1]["position"]
            direction = -1 if home["x"] < scenario["starts"][0]["position"]["x"] else 1
            factories = [job for job in scenario["plans"][1] if job["definition"] == "armlab"]
            if len(factories) != 1:
                raise ValueError("protected bootstrap requires exactly one authored factory")
            factories[0]["position"] = dict(x=home["x"] + direction * factory_back_offset, z=home["z"])
        scenario["multiwave"]["continuations"][1] = []
        scenario["multiwave"]["reactive_opponent"] = style
        opponent = deepcopy(scenario["macro_strategy_per_side"][0])
        opponent.update(doctrine_actuation=True, posture_policy=identity)
        scenario["macro_strategy_per_side"][1] = opponent
        scenario["adaptive_economy_per_side"][1] = deepcopy(scenario["adaptive_economy_per_side"][0])
        arms = {}
        for arm in ("baseline", "identity", "replay"):
            effective_arm = "baseline" if arm == "replay" else arm
            config = grounding.strategy_arm(scenario, effective_arm,
                (identity if arm == "identity" else None, None))
            folder = output / style / arm
            folder.mkdir(parents=True)
            path = folder / "scenario.json"
            write(path, config)
            arms[arm] = dict(path=str(path.resolve()), sha256=grounding.sha256(path))
        cases.append(dict(style=style, seed=scenario["seed"], arms=arms,
                          map_sha256=grounding.sha256(Path(scenario["map_path"])),
                          catalog_sha256=grounding.sha256(Path(scenario["catalog_path"]))))
    reg = dict(schema_version=1, max_calls=12, cases=cases, sealed_calls=0, enemy_shift=enemy_shift,
               factory_back_offset=factory_back_offset,
               layout_description=("Synthetic translated opponents, chosen after earlier incomplete delivery audits; diagnostic, not held-out evidence"
                                   if enemy_shift else "Original scout geometry with a minimal opponent bootstrap"),
               repeat_policy="one baseline, one identity and one exact baseline replay per style; no retries",
               binary=str(Path(binary).resolve()), binary_sha256=grounding.sha256(Path(binary)))
    write(output / "preregistration.json", reg)
    print("Prepared four styles and 12 frozen smoke calls; no native calls spent.")


def preview(root, batch):
    folder = Path(root) / batch
    reg = json.loads((folder / "preregistration.json").read_text())
    if grounding.sha256(Path(reg["binary"])) != reg["binary_sha256"]:
        raise ValueError("smoke binary changed")
    for case in reg["cases"]:
        for arm, cell in case["arms"].items():
            if grounding.sha256(Path(cell["path"])) != cell["sha256"]:
                raise ValueError("smoke scenario changed")
            result = subprocess.run([reg["binary"], "--preview", cell["path"]], capture_output=True, timeout=90)
            if result.returncode:
                raise RuntimeError(f"{case['style']}/{arm} preview failed: {result.stderr.decode(errors='replace')}")
            print(f"preview {case['style']}/{arm}: ok", flush=True)


def execute(root, batch, resume=False, execution_note=""):
    folder = Path(root) / batch
    prereg = folder / "preregistration.json"
    reg = json.loads(prereg.read_text())
    if reg["max_calls"] != 12 or len(reg["cases"]) != 4:
        raise ValueError("unexpected smoke budget")
    preview(root, batch)
    qualification = folder / "qualification.json"
    prereg_hash = grounding.sha256(prereg)
    contract = dict(schema_version=2, max_calls=12, max_captures=0,
                    matrix_sha256=prereg_hash, opening_sha256=reg["binary_sha256"],
                    expectations=["Four reactive styles, baseline/identity/replay, no retries or sealed calls"])
    if resume:
        if json.loads(qualification.read_text()) != contract:
            raise ValueError("cannot resume a different qualification contract")
    else:
        write(qualification, contract)
    qualification_hash = grounding.sha256(qualification)
    ledger_path = qualification.with_suffix(".ledger.jsonl")
    prior = [json.loads(line) for line in ledger_path.read_text().splitlines()] if ledger_path.exists() else []
    if prior and not resume:
        raise ValueError("existing registrations require an explicit resume")
    count = 0
    for case in reg["cases"]:
        for arm, cell in case["arms"].items():
            count += 1
            config = json.loads(Path(cell["path"]).read_text())
            if (grounding.sha256(Path(reg["binary"])) != reg["binary_sha256"]
                    or grounding.sha256(prereg) != prereg_hash
                    or grounding.sha256(qualification) != qualification_hash
                    or grounding.sha256(Path(cell["path"])) != cell["sha256"]):
                raise ValueError("smoke binary, contract, or scenario changed")
            if grounding.sha256(Path(config["map_path"])) != case["map_sha256"] or \
                    grounding.sha256(Path(config["catalog_path"])) != case["catalog_sha256"]:
                raise ValueError("smoke inputs changed")
            output = Path(cell["path"]).parent / "native"
            if count <= len(prior):
                registration = prior[count - 1]
                if (registration["call"] != count or registration["case"] != config["name"]
                        or not registration["recorded_before_execution"] or not (output / "result.json").is_file()):
                    raise ValueError("spent smoke call lacks a complete matching result; never retry it")
                print(f"preserved spent smoke {count}/12 {case['style']}/{arm}", flush=True)
                continue
            proc = subprocess.run([reg["binary"], "--scenario", cell["path"], "--out", str(output),
                                   "--qualification", str(qualification)], capture_output=True, timeout=900)
            (output.parent / "stdout.txt").write_bytes(proc.stdout)
            (output.parent / "stderr.txt").write_bytes(proc.stderr)
            print(f"smoke {count}/12 {case['style']}/{arm}: exit {proc.returncode}", flush=True)
            if proc.returncode:
                raise RuntimeError("smoke call failed; no retries")
    write(folder / "execution.json", dict(calls=count, elapsed_seconds=time.time()-qualification.stat().st_mtime,
                                          elapsed_includes_interruption=resume, execution_note=execution_note))


def audit(root, batch, output_name):
    folder = Path(root) / batch
    reg = json.loads((folder / "preregistration.json").read_text())
    execution = json.loads((folder / "execution.json").read_text())
    ledger = [json.loads(line) for line in (folder / "qualification.ledger.jsonl").read_text().splitlines()]
    if execution["calls"] != 12 or len(ledger) != 12:
        raise ValueError("smoke matrix is not complete")
    expected = [(case, arm, cell) for case in reg["cases"] for arm, cell in case["arms"].items()]
    for index, ((case, arm, cell), registration) in enumerate(zip(expected, ledger), 1):
        scenario = json.loads(Path(cell["path"]).read_text())
        if (registration["call"] != index or not registration["recorded_before_execution"]
                or registration["case"] != scenario["name"]
                or grounding.sha256(Path(cell["path"])) != cell["sha256"]):
            raise ValueError(f"smoke registration {index} does not match the frozen matrix")
    rows, failures = [], []
    for case in reg["cases"]:
        results = {}
        for arm, cell in case["arms"].items():
            result_path = Path(cell["path"]).parent / "native/result.json"
            result = json.loads(result_path.read_text())
            results[arm] = result
            scenario = json.loads(Path(cell["path"]).read_text())
            if (result["name"], result["seed"], result["ticks"]) != (
                    scenario["name"], scenario["seed"], scenario["max_ticks"]):
                raise ValueError(f"native result differs for {case['style']}/{arm}")
            if grounding.sha256(result_path.parent / "scenario.json") != cell["sha256"]:
                raise ValueError(f"native smoke scenario differs for {case['style']}/{arm}")
            side_audits = []
            for side in result["sides"]:
                supply = side.get("capability_supply") or {}
                observed = supply.get("observed_delivery") or {}
                trace = observed.get("source_trace")
                if (not trace or not observed.get("native_launch_capture_available")
                        or observed.get("native_launches_truncated") or observed.get("truncated")
                        or supply.get("records_truncated") or trace.get("overflow")
                        or trace.get("last_tick") not in (result["ticks"] - 1, result["ticks"])):
                    checked = {"disposition": "incomplete", "reason": "missing or truncated native delivery evidence"}
                else:
                    checked = audit_source_trace(grounding.raw(trace))
                side_audits.append(checked)
            opponent = next(side for side in result["sides"] if side["side"] == 1)
            macro = opponent.get("macro_strategy") or {}
            decisions = [decision["policy"] for decision in macro.get("decisions", [])
                         if decision.get("policy") and decision["policy"].get("applies_doctrine")]
            problems = []
            if result["ticks"] != 18000 or result["rejected_actions"]:
                problems.append("wrong horizon or rejected actions")
            if result["referee"]["unattributed_casualties"] or grounding.resource_violations(result["sides"]):
                problems.append("unattributed casualties or resource conservation failure")
            if not macro.get("bootstrap_ready") or not decisions:
                problems.append("opponent bootstrap or reactive actuation absent")
            if not any(decision["action"] == STYLE_ACTIONS[case["style"]] for decision in decisions):
                problems.append("style's defining doctrine was never actuated")
            if any(audit["disposition"] != "verified" for audit in side_audits):
                problems.append("delivery audit not verified for both sides")
            if arm == "identity":
                candidate = next(side for side in result["sides"] if side["side"] == 0)
                identity_polls = [decision["policy"] for decision in
                                  (candidate.get("macro_strategy") or {}).get("decisions", [])
                                  if decision.get("policy")]
                if not identity_polls or any(poll["action"] != poll["baseline"] or poll.get("applies_doctrine")
                                             for poll in identity_polls):
                    problems.append("identity policy has missing polls or a nonidentity override")
            row = dict(style=case["style"], arm=arm, result=str(result_path),
                       result_sha256=grounding.sha256(result_path), delivery_audits=side_audits,
                       reactive_actions=[decision["action"] for decision in decisions],
                       opponent_completed_jobs=dict(Counter(job["definition"] for job in opponent["jobs"]
                                                            if job["completed_tick"] is not None)),
                       failures=problems)
            rows.append(row)
            failures.extend(f"{case['style']}/{arm}: {problem}" for problem in problems)
        if pairs.identity_projection(results["baseline"]) != pairs.identity_projection(results["identity"]):
            failures.append(f"{case['style']}: identity parity failed")
        if results["baseline"] != results["replay"]:
            failures.append(f"{case['style']}: deterministic replay failed")
    receipt = dict(schema_version=1, preregistration_sha256=grounding.sha256(folder / "preregistration.json"),
                   calls=12, elapsed_seconds=execution["elapsed_seconds"],
                   elapsed_includes_interruption=execution.get("elapsed_includes_interruption", False),
                   execution_note=execution.get("execution_note", ""),
                   games_per_minute=12 * 60 / execution["elapsed_seconds"],
                   sealed_calls=0, passed=not failures, failures=failures, results=rows)
    if Path(output_name).name != output_name:
        raise ValueError("audit output must be a plain filename")
    write(folder / output_name, receipt)
    print(f"Smoke audit: {'PASS' if not failures else 'FAIL'}; {len(failures)} findings; "
          f"{receipt['games_per_minute']:.2f} games/minute.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=("prepare", "preview", "execute", "resume", "audit"))
    parser.add_argument("root")
    parser.add_argument("--binary")
    parser.add_argument("--batch", default="reactive-smoke-v2")
    parser.add_argument("--seed-base", type=int, default=20311207000400)
    parser.add_argument("--enemy-shift", type=int, default=0)
    parser.add_argument("--factory-back-offset", type=int, default=0)
    parser.add_argument("--execution-note", default="")
    parser.add_argument("--audit-output", default="receipt.json")
    args = parser.parse_args()
    if args.action == "prepare":
        if Path(args.batch).name != args.batch:
            raise ValueError("batch must be a plain directory name")
        if not 0 <= args.enemy_shift <= 512:
            raise ValueError("enemy shift must be between zero and 512")
        if args.factory_back_offset not in (0, 192):
            raise ValueError("factory back offset must be 0 or 192")
        prepare(args.root, args.binary, args.batch, args.seed_base, args.enemy_shift, args.factory_back_offset)
    elif args.action == "preview":
        preview(args.root, args.batch)
    elif args.action in ("execute", "resume"):
        execute(args.root, args.batch, resume=args.action == "resume", execution_note=args.execution_note)
    else:
        audit(args.root, args.batch, args.audit_output)
