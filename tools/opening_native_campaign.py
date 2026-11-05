#!/usr/bin/env python3
"""Bounded multi-update opening training, using the existing single PilotLedger.

check/prepare launch nothing; prerequisite checks use discarded system-temp plan metadata.
Execution is serial symmetric self-play with an explicit focal side. The candidate is always
the predeclared final checkpoint, never an earlier monitoring winner. No model is promoted.
"""
from contextlib import contextmanager
import argparse
import json
import math
from pathlib import Path
import tempfile

import opening_pilot_executor as ex
import opening_pilot_plan as ledger

FORMAT = "opening-native-campaign-spec"
FILES = ("campaign-spec.json", "executor-spec.json", "plan-spec.json")


class CampaignError(ValueError):
    pass


def require(ok, message):
    if not ok:
        raise CampaignError(message)


def load(path):
    try:
        return json.loads(Path(path).read_text(encoding="utf-8-sig"),
                          parse_constant=lambda value: (_ for _ in ()).throw(ValueError(value)))
    except (OSError, ValueError) as error:
        raise CampaignError(f"unreadable JSON {path}: {error}") from error


def exact(value, keys, label):
    require(isinstance(value, dict) and set(value) == set(keys), f"invalid {label} fields")


def integer(value, maximum=2**63 - 1):
    return type(value) is int and 0 <= value <= maximum


def pairs(ids):
    require(isinstance(ids, list) and ids and len(ids) == len(set(ids)), "orientations must be nonempty and unique")
    groups = {}
    for ident in ids:
        require(isinstance(ident, str) and ident.endswith(("#A", "#B")), "orientation must name mate A or B")
        groups.setdefault(ident.rsplit("#", 1)[0], []).append(ident[-1])
    require(all(sorted(mates) == ["A", "B"] for mates in groups.values()), "every whole layout needs both mates")


def compile_spec(path):
    campaign = load(path)
    exact(campaign, ("format", "schema_version", "executor_spec", "cohorts", "monitoring", "held_out",
                     "safety", "limits", "candidate_rule"), "campaign")
    require(campaign["format"] == FORMAT and type(campaign["schema_version"]) is int
            and campaign["schema_version"] == 1, "unsupported campaign schema")
    require(campaign["candidate_rule"] == "final_checkpoint", "only predeclared final_checkpoint selection is supported")
    source = campaign["executor_spec"]
    exact(source, ("path", "sha256"), "executor source")
    require(isinstance(source["path"], str) and Path(source["path"]).is_absolute(), "executor source path must be absolute")
    require(ex.sha256_file(source["path"]) == source["sha256"], "executor spec bytes changed")
    spec, _ = ex.load_spec(source["path"])
    require("authorization" in spec and "plan_binding" in spec, "campaign needs explicit authorization and prepared-plan binding")
    require(spec["max_reference_attempts"] == 1, "campaign references are attempted once, never retried")
    cohorts = campaign["cohorts"]
    require(isinstance(cohorts, list) and 1 <= len(cohorts) <= 64, "need one to 64 finite cohorts")
    references, all_seeds, learning = set(), set(), set()
    for group in [*cohorts, campaign["monitoring"], campaign["held_out"]]:
        training = any(group is c for c in cohorts)
        exact(group, ("orientations", "simulator_seed", "focal_side", *( ["action_seeds"] if training else [])), "group")
        pairs(group["orientations"])
        require(integer(group["simulator_seed"]) and type(group["focal_side"]) is int
                and group["focal_side"] in (0, 1), "invalid physical seed or focal side")
        if training:
            require(isinstance(group["action_seeds"], dict)
                    and set(group["action_seeds"]) == set(group["orientations"]), "action seeds must cover exactly the cohort")
            for ident, seed in group["action_seeds"].items():
                require(integer(seed, 2**64 - 1) and seed not in all_seeds, "each action seed must be independent and unique")
                all_seeds.add(seed)
                references.add((ident, group["simulator_seed"], group["focal_side"]))
                learning.add(ident)
    monitor, final = campaign["monitoring"]["orientations"], campaign["held_out"]["orientations"]
    require(not (learning & set(monitor) or learning & set(final) or set(monitor) & set(final)), "campaign splits overlap")
    exact(campaign["safety"], ("max_approx_kl",), "safety")
    limit = campaign["safety"]["max_approx_kl"]
    require(limit is None or type(limit) in (int, float) and math.isfinite(limit) and 0 < limit <= 1,
            "KL limit must be a positive finite value <=1, or explicitly null")
    exact(campaign["limits"], ("max_wall_seconds", "episode_timeout_seconds", "max_bytes", "min_free_bytes"), "limits")
    count = sum(len(c["orientations"]) for c in cohorts)
    caps = {"native_calls": len(references) + count + (len(cohorts) + 1) * len(monitor) + len(final),
            "learning_episodes": count, "updates": len(cohorts), "teacher_references": len(references),
            "monitoring": (len(cohorts) + 1) * len(monitor), "held_out": len(final)}
    artifacts = spec["artifacts"]
    initial = load(artifacts["initial_checkpoint"]["path"])
    require(isinstance(initial, dict) and isinstance(initial.get("config"), dict), "initial checkpoint needs a config object")
    require(type(initial.get("updates")) is int and initial["updates"] == 0,
            "initial checkpoint must have zero prior updates")
    require(initial["budget"] == {"max_episodes": count, "reserved": 0, "completed": 0, "failed": 0},
            "initial checkpoint must have exactly the fresh declared learning budget with no reservations")
    maximum = initial["config"].get("max_episodes_per_update", 64)
    require(all(len(g["orientations"]) <= maximum for g in cohorts), "cohort exceeds optimizer batch capacity")
    plan = {"format": "opening-pilot-spec", "schema_version": 1,
            "contracts": {"source": "sha256:" + artifacts["native_executable"]["sha256"],
                          "catalog": "sha256:" + artifacts["catalog"]["sha256"],
                          "model": "sha256:" + artifacts["initial_actor"]["sha256"],
                          "layout": "sha256:" + artifacts["layout_manifest"]["sha256"],
                          "scoring": "sha256:" + artifacts["reward_contract"]["sha256"],
                          "reward": spec["reward_identity"],
                          "paired_reference_cache": "campaign:" + ex.digest(campaign) + ":executor:" + ex.digest(spec)},
            "splits": {"learning": sorted(learning), "selection": monitor, "held_out": final},
            "rng": {"action_sampling": "independent_policy_rng", "simulator": "paired_environment_seed"},
            "budget": dict(campaign["limits"], max_calls=caps["native_calls"], max_learning_episodes=count,
                           max_captures=0, max_parallel=1)}
    ledger.build_plan(plan)
    return {"campaign": campaign, "executor_spec": spec, "plan_spec": plan, "caps": caps}


def preflight(snapshot, options):
    with tempfile.TemporaryDirectory(prefix="opening-campaign-check-") as scratch:
        root = Path(scratch)
        (root / "executor.json").write_bytes(ex.json_bytes(snapshot["executor_spec"]))
        ledger.write_plan(snapshot["plan_spec"], root / "plan")
        ex.preflight(root / "executor.json", root / "plan", mode="check_only", **options)


def check(path, *, preflight_options=None):
    try:
        snapshot = compile_spec(path)
        preflight(snapshot, preflight_options or {})
        return {"ready": True, "missing": [], "caps": snapshot["caps"], "promotion": False}
    except (CampaignError, ex.ExecutorError, ledger.PlanError, OSError, KeyError, TypeError, ValueError) as error:
        return {"ready": False, "missing": [str(error)], "promotion": False}


def prepare(path, out, *, preflight_options=None):
    snapshot = compile_spec(path)
    try:
        preflight(snapshot, preflight_options or {})
    except (ex.ExecutorError, ledger.PlanError) as error:
        raise CampaignError(str(error)) from error
    out = Path(out); out.mkdir(parents=True, exist_ok=False)
    for name, key in zip(FILES, ("campaign", "executor_spec", "plan_spec")):
        ex.write_json_new(out / name, snapshot[key])
    return {"prepared": str(out), "caps": snapshot["caps"]}


def prepared_snapshot(prepared, plan_dir=None):
    prepared = Path(prepared)
    snapshot = compile_spec(prepared / "campaign-spec.json")
    require(load(prepared / "executor-spec.json") == snapshot["executor_spec"], "prepared executor spec changed")
    require(load(prepared / "plan-spec.json") == snapshot["plan_spec"], "prepared plan or campaign changed")
    if plan_dir is not None:
        require(load(Path(plan_dir) / "pilot-plan.json")["contract"] == snapshot["plan_spec"],
                "campaign differs from the single frozen global ledger")
    return snapshot


def create_plan(prepared, plan_dir, *, now=None):
    snapshot = prepared_snapshot(prepared)
    return ledger.write_plan(snapshot["plan_spec"], plan_dir, now=now)["contract_sha256"]


@contextmanager
def executor_snapshot(snapshot, plan_dir, options):
    with tempfile.TemporaryDirectory(prefix="opening-campaign-execute-") as scratch:
        path = Path(scratch) / "executor.json"
        path.write_bytes(ex.json_bytes(snapshot["executor_spec"]))
        with ex.PilotExecutor(plan_dir, path, mode="execute", **options) as executor:
            yield executor


class Stopped(Exception):
    pass


class RecoveryRequired(Exception):
    pass


def evaluate(executor, group, version, prefix):
    for n, orientation in enumerate(group["orientations"]):
        ident = f"{prefix}-v{version:03d}-o{n:02d}"
        events = executor.events()
        known = [e for e in events if e["kind"] == "evaluation_done" and e["evaluation_id"] == ident]
        require(len(known) <= 1, "duplicate evaluation record")
        if not known:
            recovered = executor.reconcile_evaluation(ident)
            if recovered is not None:
                known = [recovered]
        if not known:
            require(executor.current()["update_index"] == version, "evaluation would use a different actor version")
            executor.run_evaluation(ident, orientation, group["focal_side"], group["simulator_seed"])
            known = [e for e in executor.events() if e["kind"] == "evaluation_done" and e["evaluation_id"] == ident]
        event = known[0]
        if event["status"] != "success":
            raise Stopped(f"evaluation {ident} {event.get('reason')}; charged, not retried")
        evidence = event["evidence"]
        require(ex.sha256_file(evidence["path"]) == evidence["sha256"], "completed evaluation evidence changed")
        episode = load(evidence["path"])["episode"]
        require(episode["actor_update_index"] == version and episode["side"] == group["focal_side"],
                "completed evaluation belongs to another actor or side")
        # Bind the evaluation's full orientation/seed to its pre-launch journal receipt as well.
        iid = f"eval-{ident}"
        registered = next(e for e in executor.events() if e["kind"] == "registered" and e["invocation_id"] == iid)
        path = executor.plan_dir / "invocations" / iid / "registration.json"
        require(ex.sha256_file(path) == registered["registration_sha256"], "evaluation registration changed")
        reg = load(path)
        require(reg["orientation_id"] == orientation and reg["simulator_seed"] == group["simulator_seed"]
                and reg["focal_side"] == group["focal_side"], "evaluation registration does not match declared case")


def diagnostic_stop(executor, ids, limit):
    intent = next(e for e in reversed(executor.events()) if e["kind"] == "optimizer_intent"
                  and e["op"] == "update" and sorted(e.get("episodes", [])) == sorted(ids))
    report = load(Path(intent["out_dir"]) / "receipt.json").get("report")
    value = report.get("approx_kl") if isinstance(report, dict) else None
    if limit is not None:
        # Learner reports mean(old_logp - new_logp) on sampled actions. This
        # finite-sample estimate is signed; a small negative value is valid.
        if type(value) not in (int, float) or not math.isfinite(value):
            raise Stopped("KL diagnostic is missing or nonfinite; no value was imputed")
        if value > limit:
            raise Stopped(f"KL {value} exceeds preregistered limit {limit}")
    if isinstance(report, dict):
        for key, number in report.items():
            if type(number) is float and not math.isfinite(number):
                raise Stopped(f"nonfinite optimizer diagnostic {key}")


def run_schedule(executor, snapshot):
    campaign = snapshot["campaign"]
    evaluate(executor, campaign["monitoring"], 0, "mon")
    for index, cohort in enumerate(campaign["cohorts"]):
        ids = [f"c{index:03d}-e{n:02d}" for n in range(len(cohort["orientations"]))]
        for ident, orientation in zip(ids, cohort["orientations"]):
            state = executor.status()["episodes"].get(ident)
            if state in ("ready", "consumed"):
                continue
            if state is not None:
                raise Stopped(f"{ident} is {state}; charged, not retried")
            require(executor.current()["update_index"] == index, "learning would use a stale or advanced actor")
            reference = executor.ensure_reference(orientation, cohort["focal_side"], cohort["simulator_seed"])
            if reference is None:
                raise Stopped(f"reference for {ident} failed; no retry")
            result = executor.run_learning_episode({"episode_id": ident, "orientation_id": orientation,
                "focal_side": cohort["focal_side"], "simulator_seed": cohort["simulator_seed"],
                "action_seed": cohort["action_seeds"][orientation]})
            if result["status"] != "success":
                raise Stopped(f"{ident} {result.get('reason')}; charged, not retried")
        reconciliation = executor.reconcile_update(ids)
        state = reconciliation["status"]
        if state == "pending_orphan":
            op = reconciliation["op_id"]
            if any(e["kind"] in ("optimizer_failed", "optimizer_abandoned") and e["op_id"] == op
                   for e in executor.events()):
                raise Stopped(f"optimizer {op} failed or was abandoned; no retry")
            raise RecoveryRequired("interrupted optimizer needs --resolve-orphans; no update will be rerun")
        if state == "none":
            require(executor.current()["update_index"] == index, "update actor version mismatch")
            executor.update_batch(ids)
        diagnostic_stop(executor, ids, campaign["safety"]["max_approx_kl"])
        evaluate(executor, campaign["monitoring"], index + 1, "mon")
    current = executor.current()
    require(current["update_index"] == len(campaign["cohorts"]), "final checkpoint is not the declared final update")
    candidate = {"format": "opening-campaign-final-candidate", "campaign_sha256": ex.digest(campaign),
                 "update_index": current["update_index"], "actor_sha256": current["actor_sha256"],
                 "checkpoint_sha256": current["checkpoint_sha256"]}
    path = executor.plan_dir / "campaign-candidate.json"
    if path.exists():
        require(load(path) == candidate, "frozen final candidate changed")
    else:
        ex.write_json_new(path, candidate)
    selection_id = "final-" + ex.digest(candidate)
    locked = executor.status()["held_out_locked"]
    if locked is None:
        executor.lock_held_out(selection_id)
    else:
        require(locked == selection_id, "heldout lock belongs to another final candidate")
    evaluate(executor, campaign["held_out"], len(campaign["cohorts"]), "final")


def settle_ready(executor):
    ready = [ident for ident, state in executor.status()["episodes"].items() if state == "ready"]
    if ready:
        executor.fail_slots(ready, "campaign stopped; abandon unpaired/unconsumed experience without a retry")


def execute(prepared, plan_dir, summary_path, *, executor_options=None, resolve_orphans=False, acknowledge_unknown_pid=()):
    require(not Path(summary_path).exists(), "summary already exists")
    snapshot = prepared_snapshot(prepared, plan_dir)  # use this single validated snapshot throughout
    with executor_snapshot(snapshot, plan_dir, executor_options or {}) as executor:
        resumed = executor.status()["ledger"]["calls"] > 0
        stop_path = Path(plan_dir) / "campaign-stop.json"
        stopped = None
        recovery = False
        if stop_path.exists():
            stop = load(stop_path)
            require(stop["campaign_sha256"] == ex.digest(snapshot["campaign"]), "stop receipt belongs to another campaign")
            stopped = stop["reason"]
            settle_ready(executor)
        else:
            try:
                if resolve_orphans or acknowledge_unknown_pid:
                    executor.resolve_orphans(acknowledge_unknown_pid=acknowledge_unknown_pid)
                run_schedule(executor, snapshot)
            except (Stopped, RecoveryRequired, CampaignError, ex.ExecutorError, ledger.PlanError) as error:
                stopped = str(error)
                recovery = isinstance(error, RecoveryRequired) or (isinstance(error, ex.ExecutorError)
                    and error.code in ("orphaned_reservation", "orphan_pid_unknown", "orphan_process_alive"))
                if not recovery:
                    stop = {"campaign_sha256": ex.digest(snapshot["campaign"]), "reason": stopped}
                    try:
                        settle_ready(executor)
                    except (ex.ExecutorError, ledger.PlanError) as accounting:
                        stop["unsettled_accounting"] = str(accounting)
                    ex.write_json_new(stop_path, stop)
        status = executor.status()
        result = {"complete": stopped is None, "stopped": stopped, "recovery_required": recovery,
                  "resumed": resumed, "promotion": False,
                  "ledger": status["ledger"], "checkpoint": status["checkpoint"],
                  "updates": status["checkpoint"]["update_index"], "held_out_locked": status["held_out_locked"],
                  "caps": snapshot["caps"], "scope": "symmetric shared-policy self-play; final checkpoint only"}
    ex.write_json_new(Path(summary_path), result)
    return result


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest="command", required=True)
    for command in ("check", "prepare"):
        p = sub.add_parser(command); p.add_argument("--spec", type=Path, required=True)
        if command == "prepare": p.add_argument("--out", type=Path, required=True)
    for command in ("create-plan", "execute"):
        p = sub.add_parser(command); p.add_argument("--prepared", type=Path, required=True)
        p.add_argument("--plan-dir", type=Path, required=True)
        if command == "execute":
            p.add_argument("--summary", type=Path, required=True)
            p.add_argument("--resolve-orphans", action="store_true")
            p.add_argument("--acknowledge-unknown-pid", action="append", default=[])
    args = parser.parse_args(argv)
    try:
        if args.command == "check": result = check(args.spec)
        elif args.command == "prepare": result = prepare(args.spec, args.out)
        elif args.command == "create-plan": result = {"contract_sha256": create_plan(args.prepared, args.plan_dir)}
        else: result = execute(args.prepared, args.plan_dir, args.summary,
                               resolve_orphans=args.resolve_orphans,
                               acknowledge_unknown_pid=args.acknowledge_unknown_pid)
        print(json.dumps(result, indent=2))
        return 0 if result.get("ready", result.get("complete", True)) else 2
    except (CampaignError, ex.ExecutorError, ledger.PlanError, OSError, ValueError, KeyError, TypeError) as error:
        print(json.dumps({"refused": str(error)})); return 2


if __name__ == "__main__": raise SystemExit(main())
