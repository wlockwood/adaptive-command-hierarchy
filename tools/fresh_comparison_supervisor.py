#!/usr/bin/env python3
"""ACH-1216: bounded supervisor for the prepared fresh-lineage Standardize-vs-RMS comparison.

DEFAULT USE LAUNCHES NOTHING. ``check`` and ``plan`` are read-only; ``run`` validates everything and prints what it
would do unless ``--execute`` is given together with a root-reviewed contract whose own SHA256 is typed on the command
line. This module is code for later review: it registers no budget and root's current allowance is exhausted.

Source-backed facts it is built on (crates/ach-train, read-only):
* ``--gradient-config CFG --out NEW [--iterations N]`` overrides ``config.iterations`` for a NEW run; ``--iterations 0``
  is refused, so the ordinary CLI **cannot pause before its first update phase**. The immutable ``initial-state.json``
  is written during the counted startup (record_initial_state), i.e. before that first update, but the process does not wait.
* ``--gradient-resume RUN_DIR --iterations ADDITIONAL`` continues the same run directory.
* ``--pipeline-job ABS_JOB.json --out NEW_DIR`` with ``operation: evaluate`` is the supported frozen-policy evaluator
  (one scenario and seed per call, under the reward profile pinned in both configs); it writes ``result.json`` last, atomically.
* ``ACH_TRAIN_ACTIVITY_FILE`` makes the trainer atomically write a JSON heartbeat with the phase, finished episodes and
  native ticks; progress is read from it, never inferred.

Staged plan (unchanged 336-episode total): S1 = both arms ``--iterations 1`` (startup 48 + first update phase 32 = 80 each),
then BOTH immutable initial snapshots are compared; S2 = ``--gradient-resume --iterations 2`` (64 each, 144 per arm);
the development-selected policy of each arm is frozen and hashed; S3 = 48 single-episode ``evaluate`` jobs
(the shared initial actor once and each frozen winner once on each of the 16 final cases). The first update phase of each
arm (32 episodes) is NOT gated by the proof: that is a limit of the ordinary CLI, stated rather than hidden. A mismatch found
after S1 halts the run and the work already spent stays charged.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import sys
import time

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import opening_pilot_executor as executor  # noqa: E402  (owned child runner; reused, not reimplemented)
import prepare_credit_ablation as ablation  # noqa: E402  (budget arithmetic, path normalization, verify_initial)

PLAN_FORMAT = "fresh-comparison-plan"
CONTRACT_FORMAT = "fresh-comparison-contract"
LEDGER_NAME = "ledger.jsonl"
ARMS = ("standardize", "rms_scale")
CAP_KEYS = ("wall_seconds_total", "per_attempt_wall_seconds", "max_output_bytes_per_attempt", "min_free_bytes",
            "max_seconds_without_progress")


class Refused(ValueError):
    def __init__(self, problems):
        self.problems = [problems] if isinstance(problems, str) else list(problems)
        super().__init__("; ".join(self.problems))


class Stalled(Exception):
    """Raised from the owned-process measure hook; run_owned's cleanup then kills the whole process tree."""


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


# ------------------------------------------------------------------------------------------------ bundle

def load_bundle(bundle):
    """Read the prepared bundle and re-verify every pin. Returns (info, problems); never raises on bad content."""
    bundle = Path(bundle).resolve()  # absolute: children run with cwd=out, so every path in the plan must be absolute
    problems = []
    info = {"bundle": bundle}
    manifest_path = bundle / "prepared" / "ablation-manifest.json"
    try:
        manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    except (OSError, ValueError) as error:
        return info, [f"prepared manifest unreadable: {error}"]
    info.update(manifest=manifest, manifest_sha256=sha256_file(manifest_path), prepared=bundle / "prepared")
    if not (manifest.get("format") == "credit-ablation-manifest" and manifest.get("preparation_ready") is True):
        problems.append("the manifest is not a preparation-ready credit-ablation manifest")
    if manifest.get("launch_ready") is not False:
        problems.append("the manifest must state launch_ready=false; this supervisor never overrides that by itself")
    try:
        train, monitor, final = (len(manifest["panels"][p]["cases_used"]) for p in ("train", "monitor", "final"))
        arithmetic = ablation.budget(train, monitor, final, manifest["budget"]["iterations"])
        if arithmetic != manifest["budget"]:
            problems.append("the manifest budget differs from the recomputed episode arithmetic")
        info["pairs"] = {"train": train, "monitor": monitor, "final": final}
        info["budget"] = arithmetic
    except (KeyError, TypeError, ablation.AblationRefused) as error:
        problems.append(f"budget/panels unusable: {error}")
        return info, problems
    trainer = manifest.get("trainer") or {}
    exe = Path(str(trainer.get("resolved", "")))
    if not exe.is_file() or sha256_file(exe) != trainer.get("sha256"):
        problems.append("the pinned trainer is missing or its bytes differ from the manifest pin")
    elif any(part.lower() == "target" for part in exe.resolve().parts):
        problems.append("the trainer resolves into a Cargo target directory")
    info["trainer"] = {"path": str(exe), "sha256": trainer.get("sha256")}
    policy = manifest.get("initial_policy") or {}
    policy_path = Path(str(policy.get("resolved", "")))
    if not policy_path.is_file() or sha256_file(policy_path) != policy.get("sha256"):
        problems.append("the pinned initial policy is missing or changed")
    info["initial_policy"] = {"path": str(policy_path), "sha256": policy.get("sha256")}
    for relative, expected in sorted((manifest.get("configs") or {}).items()):
        path = bundle / "prepared" / relative
        if not path.is_file() or sha256_file(path) != expected:
            problems.append(f"{relative} is missing or differs from the manifest pin")
    if set(manifest.get("configs") or {}) != {f"configs/{arm}.json" for arm in ARMS}:
        problems.append("the manifest must pin exactly the standardize and rms_scale configs")
    try:
        inventory = json.loads((bundle / "input-file-hashes.json").read_text(encoding="utf-8"))
    except (OSError, ValueError) as error:
        inventory = {}
        problems.append(f"input-file-hashes.json unreadable: {error}")
    stale = []
    for relative, expected in sorted(inventory.items()):
        path = bundle / relative.replace("\\", "/")
        if not path.is_file() or sha256_file(path) != expected:
            stale.append(relative)
    if stale:
        problems.append(f"{len(stale)} pinned bundle files are missing or changed, first: {stale[0]}")
    info["pinned_files"] = len(inventory)
    problems += isolation_problems(info)
    return info, problems


def _config(info, arm):
    return json.loads((info["prepared"] / "configs" / f"{arm}.json").read_text(encoding="utf-8"))


def isolation_problems(info):
    """Final cases must never appear in either trainer config, and must differ from train/monitor by hash and seed."""
    manifest, problems = info["manifest"], []
    rows = {p: manifest["panels"][p]["cases_used"] for p in ("train", "monitor", "final")}
    final_paths = {ablation.normalize_lexical(f"panels/final/{row['file']}") for row in rows["final"]}
    for arm in ARMS:
        try:
            config = _config(info, arm)
        except (OSError, ValueError):
            continue
        used = {ablation.normalize_lexical(p) for p in config.get("train", []) + config.get("development", [])}
        used |= {ablation.normalize_lexical(p) for p in config.get("scenario_seed_overrides", {})}
        if used & final_paths:
            problems.append(f"{arm} config references a final-panel case")
    seen_hashes = {r["sha256"] for p in ("train", "monitor") for r in rows[p]}
    seen_seeds = {r["seed"] for p in ("train", "monitor") for r in rows[p]}
    if seen_hashes & {r["sha256"] for r in rows["final"]} or seen_seeds & {r["seed"] for r in rows["final"]}:
        problems.append("a final case shares a hash or seed with a train or monitor case")
    return problems


# ------------------------------------------------------------------------------------------------- plan

def _argv(info, tail):
    return [info["trainer"]["path"], *tail]


def build_plan(info, out):
    """The exact prospective registration: stages, argv, environment, episode accounting. Pure; launches nothing."""
    out = Path(out)
    configs = {arm: _config(info, arm) for arm in ARMS}
    profiles = {config.get('reward_profile') for config in configs.values()}
    modes = {config.get('research_only', False) for config in configs.values()}
    if len(profiles) != 1 or next(iter(profiles)) not in ('resource_value_v1', 'resource_value_v2', 'resource_value_v3') or len(modes) != 1:
        raise Refused('both arms require the same explicit resource reward profile and research mode')
    profile = next(iter(profiles))
    research_only = next(iter(modes)) is True
    pairs, manifest = info["pairs"], info["manifest"]
    startup = pairs["monitor"] + 2 * pairs["train"]  # D + T + reference T
    phase = pairs["train"] + pairs["monitor"]
    iterations = manifest["budget"]["iterations"]
    stages = []
    for arm in ARMS:
        run_dir = out / "runs" / arm
        stages.append({"key": f"s1:{arm}", "stage": "s1", "arm": arm, "episodes": startup + phase,
                       "argv": _argv(info, ["--gradient-config", str(info["prepared"] / "configs" / f"{arm}.json"),
                                            "--out", str(run_dir), "--iterations", "1"]),
                       "env": {"ACH_TRAIN_ACTIVITY_FILE": str(out / "activity" / f"s1-{arm}.json")},
                       "managed_dir": str(run_dir), "expect": {"completed_iterations": 1, "completed_episodes": startup + phase}})
    stages.append({"key": "gate:initial", "stage": "gate", "arm": None, "episodes": 0,
                   "argv": None, "note": "compare both immutable initial-state.json snapshots with prepare_credit_ablation.verify_initial"})
    for arm in ARMS:
        run_dir = out / "runs" / arm
        stages.append({"key": f"s2:{arm}", "stage": "s2", "arm": arm, "episodes": (iterations - 1) * phase,
                       "argv": _argv(info, ["--gradient-resume", str(run_dir), "--iterations", str(iterations - 1)]),
                       "env": {"ACH_TRAIN_ACTIVITY_FILE": str(out / "activity" / f"s2-{arm}.json")},
                       "managed_dir": str(run_dir),
                       "expect": {"completed_iterations": iterations, "completed_episodes": startup + iterations * phase}})
    stages.append({"key": "gate:freeze", "stage": "gate", "arm": None, "episodes": 0, "argv": None,
                   "note": "freeze each arm's development-selected policy (copy + hash) before any final evaluation"})
    winner_name = lambda arm: f"{arm}-research-winner.json" if research_only else f"{arm}-winner.json"
    policies = [("initial", info["initial_policy"]["path"])] + [(arm, str(out / "final" / "frozen" / winner_name(arm))) for arm in ARMS]
    for label, policy in policies:
        for index, row in enumerate(manifest["panels"]["final"]["cases_used"]):
            job = out / "final" / "jobs" / f"{label}-{index:02d}.json"
            stages.append({"key": f"final:{label}:{index:02d}", "stage": "final", "arm": label, "episodes": 1,
                           "argv": _argv(info, ["--pipeline-job", str(job), "--out", str(out / "final" / "results" / f"{label}-{index:02d}")]),
                           "env": {}, "managed_dir": str(out / "final" / "results" / f"{label}-{index:02d}"),
                           "job": {"schema_version": 1, "operation": "evaluate", "policy": policy,
                                   "scenario": str(info["prepared"] / "panels" / "final" / row["file"]), "seed": row["seed"],
                                   "side": 0, "reward_profile": profile},
                           "job_path": str(job), "case_sha256": row["sha256"]})
    trainer_episodes = sum(s["episodes"] for s in stages if s["stage"] in ("s1", "s2"))
    final_episodes = sum(s["episodes"] for s in stages if s["stage"] == "final")
    plan = {"format": PLAN_FORMAT, "schema_version": 1, "reward_profile": profile, "research_only": research_only,
            "bundle_manifest_sha256": info["manifest_sha256"], "trainer": info["trainer"], "initial_policy": info["initial_policy"],
            "config_sha256": info["manifest"]["configs"], "out": str(out), "stages": stages,
            "accounting": {"trainer_episodes": trainer_episodes, "final_episodes": final_episodes,
                           "total_episodes": trainer_episodes + final_episodes,
                           "matches_manifest_budget": trainer_episodes == info["budget"]["trainer_episodes_both_arms"]
                           and final_episodes == info["budget"]["final_panel_evaluations"]
                           and trainer_episodes + final_episodes == info["budget"]["total_physical_episodes"],
                           "attempts": sum(1 for s in stages if s["argv"])},
            "not_gated_by_the_proof": f"the first update phase of each arm ({phase} episodes per arm) runs before the "
                                      "snapshots can be compared; the ordinary CLI cannot pause before it",
            "required_contract_caps": list(CAP_KEYS)}
    plan["plan_sha256"] = sha256_bytes(canonical({k: v for k, v in plan.items() if k != "plan_sha256"}).encode("utf-8"))
    return plan


def gates(info, problems, contract=None):
    """Completed versus genuinely pending gates, stated without upgrading anything this module cannot attest."""
    verified = not problems
    manifest = info.get("manifest", {})
    rows = [("prepared bundle integrity and pins", "completed" if verified else "FAILED", "; ".join(problems[:3]) or "all pins re-hashed"),
            ("episode arithmetic (144 per arm, 288 + 48 = 336)", "completed" if verified else "FAILED", "recomputed from the pair counts"),
            ("final panel isolation from both trainer configs", "completed" if verified else "FAILED", "paths, hashes and seeds"),
            ("fresh-lineage origin and consumer build receipts pinned in the manifest", "completed" if manifest.get("lineage_origin") else "pending",
             "hash-pinned evidence; this supervisor does not re-derive the origin")]
    for blocker in manifest.get("launch_blockers", []):
        rows.append((blocker, "pending (not attestable here)", "the manifest's own launch blocker, quoted unchanged"))
    rows += [("supported frozen-policy evaluator", "source-read only", "pipeline `evaluate` job exists in the source; the pinned binary is not probed"),
             ("record_initial_state support in the pinned trainer", "pending", "observable only when S1 writes initial-state.json"),
             ("root-reviewed contract bound to the plan hash", "completed" if contract else "pending", "required for --execute"),
             ("registered native episode budget", "pending", "this module registers none")]
    return [{"gate": g, "status": s, "evidence": e} for g, s, e in rows]


# ----------------------------------------------------------------------------------------------- contract

def load_contract(path, expected_sha256, plan, now):
    path = Path(path)
    problems = []
    if not _hex64(expected_sha256):
        raise Refused("--contract-sha256 must be the 64-hex sha256 of the contract file")
    if sha256_file(path) != expected_sha256:
        raise Refused("the contract file differs from the typed sha256")
    contract = json.loads(path.read_text(encoding="utf-8"))
    if not (isinstance(contract, dict) and contract.get("format") == CONTRACT_FORMAT and contract.get("schema_version") == 1):
        raise Refused(f"not a {CONTRACT_FORMAT} schema 1 file")
    for key, want in (("plan_sha256", plan["plan_sha256"]), ("bundle_manifest_sha256", plan["bundle_manifest_sha256"]),
                      ("trainer_sha256", plan["trainer"]["sha256"])):
        if contract.get(key) != want:
            problems.append(f"contract {key} does not match the plan")
    if not (type(contract.get("not_after_unix_seconds")) is int and contract["not_after_unix_seconds"] > now):
        problems.append("the contract has expired or has no integer not_after_unix_seconds")
    if not (type(contract.get("max_episodes_total")) is int and plan["accounting"]["total_episodes"] <= contract["max_episodes_total"]):
        problems.append("max_episodes_total is below the plan's total")
    if not (type(contract.get("max_attempts")) is int and plan["accounting"]["attempts"] <= contract["max_attempts"]):
        problems.append("max_attempts is below the plan's attempts")
    caps = contract.get("caps")
    if not (isinstance(caps, dict) and set(caps) == set(CAP_KEYS) and all(type(caps[k]) is int and caps[k] >= 1 for k in CAP_KEYS)):
        problems.append(f"caps must define exactly {list(CAP_KEYS)} as positive integers")
    if not (isinstance(contract.get("contract_id"), str) and contract["contract_id"].strip()):
        problems.append("contract_id is required")
    if problems:
        raise Refused(problems)
    contract["contract_sha256"] = expected_sha256
    return contract


# ------------------------------------------------------------------------------------------------ ledger

class Ledger:
    """Append-only, hash-chained, fsynced. Charges are written BEFORE launch and are never refunded."""

    def __init__(self, directory):
        self.path = Path(directory) / LEDGER_NAME
        self.rows = []
        if self.path.is_file():
            previous = None
            for number, line in enumerate(self.path.read_text(encoding="utf-8").splitlines()):
                row = json.loads(line)
                body = {k: v for k, v in row.items() if k != "row_sha256"}
                if row.get("seq") != number or row.get("prev") != previous or row.get("row_sha256") != sha256_bytes(canonical(body).encode("utf-8")):
                    raise Refused(f"ledger row {number} breaks the hash chain; refusing to continue")
                previous = row["row_sha256"]
                self.rows.append(row)

    def append(self, kind, **fields):
        body = {"seq": len(self.rows), "prev": self.rows[-1]["row_sha256"] if self.rows else None, "kind": kind,
                "time": round(time.time(), 3), **fields}
        row = dict(body, row_sha256=sha256_bytes(canonical(body).encode("utf-8")))
        self.path.parent.mkdir(parents=True, exist_ok=True)
        with self.path.open("ab") as stream:
            stream.write((json.dumps(row, sort_keys=True) + chr(10)).encode("utf-8"))
            stream.flush()
            os.fsync(stream.fileno())
        self.rows.append(row)
        return row

    def of(self, kind, key=None):
        return [r for r in self.rows if r["kind"] == kind and (key is None or r.get("key") == key)]

    def charged(self):
        return sum(r["episodes"] for r in self.of("precharge"))

    def state(self, key):
        """none | charged_unlaunched | in_flight | done | failed"""
        if not self.of("precharge", key):
            return "none"
        results = self.of("result", key)
        if results:
            return "done" if results[-1].get("verified") else "failed"
        return "in_flight" if self.of("launch_intent", key) else "charged_unlaunched"


# ---------------------------------------------------------------------------------------------- execution

def dir_bytes(path):
    path = Path(path)
    if not path.exists():
        return 0
    return sum(f.stat().st_size for f in path.rglob("*") if f.is_file())


class ProgressWatch:
    """Reads the trainer's own atomic activity file; progress means finished episodes or native ticks increased."""

    def __init__(self, path, limit, clock):
        self.path, self.limit, self.clock = Path(path), limit, clock
        self.token, self.since = None, clock()
        self.last = None

    def poll(self):
        try:
            data = json.loads(self.path.read_text(encoding="utf-8"))
            token = (data.get("phase"), data.get("finished_episodes"), data.get("native_ticks"))
            self.last = data
        except (OSError, ValueError):
            token = self.token
        now = self.clock()
        if token != self.token:
            self.token, self.since = token, now
        return now - self.since > self.limit


def run_stage(stage, ledger, contract, plan, *, runner, clock, free_bytes, argv_prefix=(), sleeper=None):
    """Precharge, record intent, run one owned child, record the result. Every limit is checked BEFORE Popen."""
    key = stage["key"]
    state = ledger.state(key)
    if state != "none":
        raise Refused(f"attempt {key} already has ledger state {state}; duplicates, retries and refunds are refused")
    caps = contract["caps"]
    started = ledger.of("contract_accepted")[0]["time"]
    spent_wall = clock() - started
    problems = []
    if clock() >= contract["not_after_unix_seconds"]:
        problems.append("the contract expired")
    if caps["wall_seconds_total"] - spent_wall <= 0:
        problems.append("the total wall budget is exhausted")
    if ledger.charged() + stage["episodes"] > contract["max_episodes_total"]:
        problems.append("charging this attempt would exceed max_episodes_total")
    if len(ledger.of("launch_intent")) + 1 > contract["max_attempts"]:
        problems.append("max_attempts reached")
    if free_bytes() < caps["min_free_bytes"]:
        problems.append("free space is below the contract floor")
    managed = Path(stage["managed_dir"])
    if stage["stage"] in ("s1", "final") and managed.exists():
        problems.append(f"{managed} already exists; a NEW output is required")
    if stage["stage"] in ("s2",) and not managed.is_dir():
        problems.append("resume target missing")
    if problems:
        raise Refused([f"{key}: {p}" for p in problems])
    if "job" in stage:
        job_path = Path(stage["job_path"])
        job_path.parent.mkdir(parents=True, exist_ok=True)
        policy = Path(stage["job"]["policy"])
        if not policy.is_file():
            raise Refused(f"{key}: policy {policy} does not exist")
        frozen = ledger.of("winner_frozen", stage["arm"]) if stage["arm"] != "initial" else []
        expected = frozen[-1]["sha256"] if frozen else plan["initial_policy"]["sha256"]
        if sha256_file(policy) != expected:
            raise Refused(f"{key}: the policy bytes differ from the frozen hash (stale pin)")
        job_path.write_bytes(canonical(stage["job"]).encode("utf-8"))
    ledger.append("precharge", key=key, episodes=stage["episodes"])
    out = Path(plan["out"])
    log_dir = out / "logs"
    log_dir.mkdir(parents=True, exist_ok=True)
    stem = key.replace(":", "-")
    watch = ProgressWatch(stage["env"]["ACH_TRAIN_ACTIVITY_FILE"], caps["max_seconds_without_progress"], clock) \
        if stage.get("env", {}).get("ACH_TRAIN_ACTIVITY_FILE") else None
    if watch:
        Path(stage["env"]["ACH_TRAIN_ACTIVITY_FILE"]).parent.mkdir(parents=True, exist_ok=True)

    def measure():
        if watch and watch.poll():
            raise Stalled(key)
        return dir_bytes(managed)

    env = dict(os.environ, **stage.get("env", {}))
    # Recheck after input/job preparation: the absolute expiry can precede the
    # relative wall allowance, and a sub-second remainder must never round up.
    now = clock()
    timeout = min(caps["per_attempt_wall_seconds"],
                  caps["wall_seconds_total"] - (now - started),
                  contract["not_after_unix_seconds"] - now)
    if timeout <= 0:
        ledger.append("result", key=key, status="expired_before_launch", returncode=None,
                      bytes_written=0, process_ok=False, verified=False)
        raise Refused(f"{key}: contract expired before launch; precharge remains spent")
    try:
        outcome = runner([*argv_prefix, *stage["argv"]], cwd=out, env=env, stdout_path=log_dir / f"{stem}.stdout.log",
                         stderr_path=log_dir / f"{stem}.stderr.log", timeout_seconds=timeout,
                         byte_limit=caps["max_output_bytes_per_attempt"], measure=measure, min_free_bytes=caps["min_free_bytes"],
                         free_bytes=free_bytes, before_launch=lambda: ledger.append("launch_intent", key=key),
                         on_launch=lambda pid: ledger.append("launched", key=key, pid=pid))
    except Stalled:
        outcome = {"status": "stalled", "returncode": None, "bytes_written": dir_bytes(managed), "elapsed": None}
    ok = outcome.get("status") == "exited" and outcome.get("returncode") == 0
    ledger.append("result", key=key, status=outcome.get("status"), returncode=outcome.get("returncode"),
                  bytes_written=outcome.get("bytes_written"), process_ok=ok, verified=False,
                  last_activity=(watch.last if watch else None))
    return outcome, ok


def read_json(path):
    return json.loads(Path(path).read_text(encoding="utf-8"))


def verify_stage(stage, plan, out):
    """Post-run mechanical checks from the trainer's own artifacts. Returns problems."""
    problems = []
    managed = Path(stage["managed_dir"])
    if stage["stage"] in ("s1", "s2"):
        try:
            checkpoint = read_json(managed / "checkpoint.json")
        except (OSError, ValueError):
            return [f"{stage['key']}: checkpoint.json missing or unreadable"]
        for field, want in stage["expect"].items():
            if checkpoint.get(field) != want:
                problems.append(f"{stage['key']}: {field} is {checkpoint.get(field)!r}, the plan expects {want}")
    elif stage["stage"] == "final":
        try:
            result = read_json(managed / "result.json")
        except (OSError, ValueError):
            return [f"{stage['key']}: result.json missing (partial directories never count)"]
        job = stage["job"]
        if result.get("operation") != "evaluate" or result.get("seed") != job["seed"] or result.get("outcome_valid") is not True \
                or result.get("resource_valid") is not True:
            problems.append(f"{stage['key']}: result is not a valid evaluation of the requested seed")
        if result.get("policy_sha256") != sha256_file(job["policy"]):
            problems.append(f"{stage['key']}: result policy hash differs from the frozen policy")
        if result.get("reward_profile") != job["reward_profile"]:
            problems.append(f"{stage['key']}: result reward profile differs from the planned contract")
        if Path(str(result.get("scenario", ""))).resolve() != Path(job["scenario"]).resolve():
            problems.append(f"{stage['key']}: result scenario differs from the requested case")
    return problems


def initial_gate(plan, ledger, verifier):
    runs = Path(plan["out"]) / "runs"
    report = verifier(runs / "standardize" / "initial-state.json", runs / "rms_scale" / "initial-state.json",
                      Path(plan["manifest_path"]))
    ledger.append("initial_gate", key="gate:initial", identical=bool(report.get("identical")), problems=report.get("problems", []),
                  bound_to=report.get("bound_to"))
    return report


def freeze_winners(plan, ledger):
    out = Path(plan["out"])
    (out / "final" / "frozen").mkdir(parents=True, exist_ok=True)
    for arm in ARMS:
        checkpoint = read_json(out / "runs" / arm / "checkpoint.json")
        config = checkpoint.get('config') or {}
        if config.get('reward_profile') != plan['reward_profile'] or bool(config.get('research_only', False)) != plan['research_only']:
            raise Refused(f"{arm}: checkpoint reward profile or research mode differs from the planned final evaluation")
        source = out / "runs" / arm / ("research-best-policy.json" if plan['research_only'] else "best-policy.json")
        if not source.is_file():
            raise Refused(f"{arm}: selected policy is missing: {source.name}")
        target = out / "final" / "frozen" / (f"{arm}-research-winner.json" if plan['research_only'] else f"{arm}-winner.json")
        if target.exists():
            raise Refused(f"{target} already exists")
        shutil.copyfile(source, target)
        ledger.append("winner_frozen", key=arm, sha256=sha256_file(target), source_sha256=sha256_file(source),
                      best_iteration=checkpoint.get("best_iteration"), best_development_score=checkpoint.get("best_development_score"),
                      selected_on="development only; no final case has been evaluated")
    ledger.append("freeze_gate", key="gate:freeze")


def execute(bundle, out, contract_path, contract_sha256, *, do_execute=False, runner=None, clock=None, free_bytes=None,
            verifier=None, argv_prefix=(), stop_after=None):
    """Validate everything; launch only with do_execute=True. Returns a report. Resumes from the ledger, never resets."""
    runner = runner or executor.run_owned
    clock = clock or time.time
    free_bytes = free_bytes or (lambda: shutil.disk_usage(Path(out).parent if Path(out).parent.exists() else ".").free)
    verifier = verifier or ablation.verify_initial
    info, problems = load_bundle(bundle)
    if problems:
        raise Refused(problems)
    plan = build_plan(info, out)
    plan["manifest_path"] = str(info["prepared"] / "ablation-manifest.json")
    if do_execute and not Ledger(out).of('contract_accepted'):
        if not plan['research_only']:
            raise Refused('new comparisons require research_only=true in both pinned configs; existing frozen bundles remain unchanged')
        if plan['reward_profile'] != 'resource_value_v3' and not all(_config(info, arm).get('allow_unsafe_reward') is True for arm in ARMS):
            raise Refused('pre-V3 rewards require explicit allow_unsafe_reward=true in both configs')
    contract = load_contract(contract_path, contract_sha256, plan, int(clock()))
    report = {"plan_sha256": plan["plan_sha256"], "executed": [], "would_run": [], "launched": 0}
    out = Path(out)
    lock = out / ".supervisor.lock"
    if do_execute:
        out.mkdir(parents=True, exist_ok=True)
        try:
            handle = os.open(lock, os.O_CREAT | os.O_EXCL | os.O_WRONLY)
        except FileExistsError as error:
            raise Refused("another supervisor owns this output (or a previous one died: reconcile the ledger first)") from error
        os.close(handle)
    try:
        ledger = Ledger(out)
        if do_execute and not ledger.of("contract_accepted"):
            ledger.append("contract_accepted", contract_sha256=contract_sha256, plan_sha256=plan["plan_sha256"],
                          contract_id=contract["contract_id"])
        elif do_execute and ledger.of("contract_accepted")[0]["contract_sha256"] != contract_sha256:
            raise Refused("this output was started under a different contract; a new output is required")
        stuck = [r["key"] for r in ledger.rows if r["kind"] == "launch_intent" and ledger.state(r["key"]) == "in_flight"]
        if stuck:
            raise Refused(f"attempt(s) {stuck} have a launch intent but no result: a child may be alive or unreconciled; nothing "
                          "further runs and nothing is refunded")
        failed = [r["key"] for r in ledger.rows if r["kind"] == "precharge" and ledger.state(r["key"]) == "failed"]
        if failed:
            raise Refused(f"attempt {failed[0]} failed; the run is halted and a new contract is required (no retries, no refunds)")
        bad_gate = [r for r in ledger.of("initial_gate") if not r["identical"]]
        if bad_gate:
            raise Refused("the initial-state comparison failed; the run is halted (spent work stays charged)")
        for stage in plan["stages"]:
            key = stage["key"]
            if stage["stage"] == "gate":
                if key == "gate:initial" and not ledger.of("initial_gate"):
                    if not all(ledger.state(f"s1:{a}") == "done" for a in ARMS):
                        break
                    if not do_execute:
                        report["would_run"].append(key)
                        continue
                    if not initial_gate(plan, ledger, verifier).get("identical"):
                        raise Refused("the two initial snapshots do not match: halted before any later update phase")
                if key == "gate:freeze" and not ledger.of("freeze_gate"):
                    if not all(ledger.state(f"s2:{a}") == "done" for a in ARMS):
                        break
                    if not do_execute:
                        report["would_run"].append(key)
                        continue
                    freeze_winners(plan, ledger)
                continue
            state = ledger.state(key)
            if state == "done":
                continue
            if stage["stage"] == "s2" and not ledger.of("initial_gate"):
                break
            if stage["stage"] == "final" and not ledger.of("freeze_gate"):
                break
            if not do_execute:
                report["would_run"].append(key)
                continue
            outcome, ok = run_stage(stage, ledger, contract, plan, runner=runner, clock=clock, free_bytes=free_bytes,
                                    argv_prefix=argv_prefix)
            report["launched"] += 1
            problems = verify_stage(stage, plan, out) if ok else [f"{key}: process {outcome.get('status')} rc={outcome.get('returncode')}"]
            ledger.append("verification", key=key, problems=problems)
            if not problems:
                last = ledger.of("result", key)[-1]
                ledger.append("result", key=key, status=last["status"], returncode=last["returncode"], bytes_written=last["bytes_written"],
                              process_ok=True, verified=True, last_activity=last.get("last_activity"))
            report["executed"].append({"key": key, "ok": not problems, "problems": problems})
            if problems:
                raise Refused(problems)
            if stop_after and key == stop_after:
                break
        return report
    finally:
        if do_execute and lock.exists():
            lock.unlink()


# ------------------------------------------------------------------------------------------------ CLI

def status(out):
    ledger = Ledger(Path(out))
    keys = sorted({r["key"] for r in ledger.rows if r["kind"] == "precharge"})
    return {"charged_episodes": ledger.charged(), "attempts": {k: ledger.state(k) for k in keys},
            "initial_gate": [r["identical"] for r in ledger.of("initial_gate")], "winners_frozen": [r["key"] for r in ledger.of("winner_frozen")],
            "rows": len(ledger.rows)}


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest="verb", required=True)
    for name in ("check", "plan"):
        p = sub.add_parser(name)
        p.add_argument("--bundle", type=Path, required=True)
        if name == "plan":
            p.add_argument("--out", type=Path, required=True)
    p = sub.add_parser("run")
    p.add_argument("--bundle", type=Path, required=True)
    p.add_argument("--out", type=Path, required=True)
    p.add_argument("--contract", type=Path, required=True)
    p.add_argument("--contract-sha256", required=True)
    p.add_argument("--execute", action="store_true", help="without this flag nothing is launched")
    p = sub.add_parser("status")
    p.add_argument("--out", type=Path, required=True)
    args = parser.parse_args(argv)
    try:
        if args.verb == "status":
            print(json.dumps(status(args.out), indent=2))
            return 0
        if args.verb == "run":
            print(json.dumps(execute(args.bundle, args.out, args.contract, args.contract_sha256, do_execute=args.execute), indent=2))
            return 0
        info, problems = load_bundle(args.bundle)
        if args.verb == "check":
            print(json.dumps({"integrity_ok": not problems, "problems": problems, "launch_ready": False, "gates": gates(info, problems),
                              "launches_nothing": True}, indent=2))
            return 0 if not problems else 2
        if problems:
            raise Refused(problems)
        print(json.dumps(build_plan(info, args.out), indent=2))
        return 0
    except Refused as error:
        print("refused:" + chr(10) + "  " + (chr(10) + "  ").join(error.problems), file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.exit(main())
