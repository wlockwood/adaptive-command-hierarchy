"""Bounded round-robin safe-tempo campaign; child exits come from owned receipts.

python tools/run-safe-campaign.py --plan ABSOLUTE_PLAN.json --out NEW_ROOT
python tools/run-safe-campaign.py --resume OUT_ROOT

Limits apply per seed (generations/patience) and across the campaign (wall/disk).
Only the standard library is used. No policy is qualified by this controller.
A launched chunk whose owned receipt never appears is never relaunched; once the
campaign wall limit plus ORPHAN_GRACE_SECONDS has passed the controller stops with
the failed reason unreconciled_launch_past_deadline and records the helper launch
evidence in status.json for the operator. A later resume still reconciles a
receipt that appears afterward.
Patience measures strict incumbent-key improvements at completed chunk boundaries;
equal-key reward adoptions remain diagnostic only. The first completed chunk is
the initial key boundary. Legacy controller states without that boundary use
their current completed generation once, conservatively granting one new patience
window. Boundary sampling can date progress up to chunk_generations-1 late, and
the final chunk can overshoot the patience threshold by that same bound.
"""
import argparse
import datetime
import hashlib
import importlib.util
import json
import math
from pathlib import Path
import re
import shutil
import sys
import time

CHECKPOINT = "safe-tempo-checkpoint.json"
PROGRESS = "safe-tempo-progress.json"
KEY_FIELDS = ("case_violations", "excess_loss_units", "casualty_violating_cases", "timing_ticks")
HELPER = Path(__file__).with_name("supervise-training.py").resolve()
# A launched chunk with no final-process.json is reported as unreconciled once the
# campaign wall limit plus this grace has passed. Nothing is killed or relaunched.
ORPHAN_GRACE_SECONDS = 3600


def read_json(path):
    return json.loads(Path(path).read_text(encoding="utf-8"))


def sha_file(path):
    with Path(path).open("rb") as stream:
        digest = hashlib.sha256()
        for block in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(block)
        return digest.hexdigest()


def atomic_json(path, value):
    temporary = path.with_name(path.name + ".tmp")
    raw = json.dumps(value, indent=2, allow_nan=False) + "\n"
    for attempt in range(20):
        try:
            temporary.write_text(raw, encoding="utf-8")
            temporary.replace(path)
            return
        except PermissionError:
            if attempt == 19:
                raise
            time.sleep(0.05)


def integer(value, name, minimum=0, maximum=2**64-1):
    if type(value) is not int or not minimum <= value <= maximum:
        raise ValueError(f"{name} must be an integer in {minimum}..{maximum}")
    return value


def absolute_file(value):
    if not isinstance(value, str) or not Path(value).is_absolute():
        raise ValueError(f"source path must be absolute: {value!r}")
    path = Path(value).resolve(strict=True)
    if not path.is_file():
        raise ValueError(f"source is not a file: {path}")
    return path


def validate_plan(plan):
    if not isinstance(plan, dict) or plan.get("schema_version") != 1:
        raise ValueError("unsupported campaign plan schema")
    required = {"schema_version", "trainer", "trainer_sha256", "configs", "chunk_generations", "max_generations", "max_hours", "patience_generations", "minimum_free_bytes"}
    if set(plan) != required:
        raise ValueError("campaign plan fields differ from schema 1")
    for name in ("chunk_generations", "max_generations", "patience_generations"):
        integer(plan[name], name, 1, 100000)
    integer(plan["minimum_free_bytes"], "minimum_free_bytes")
    hours = plan["max_hours"]
    if isinstance(hours, bool) or not isinstance(hours, (int, float)) or not math.isfinite(hours) or hours <= 0:
        raise ValueError("max_hours must be finite and positive")
    inputs, resolutions = {}, {}
    def bind(value):
        path = absolute_file(value)
        digest = sha_file(path)
        inputs[str(path)] = digest
        inputs[str(Path(value))] = digest  # also detect a source symlink/junction retarget
        resolutions[str(path)] = str(path)
        resolutions[str(Path(value))] = str(path)
        return path
    trainer = bind(plan["trainer"])
    if inputs[str(trainer)] != plan["trainer_sha256"]:
        raise ValueError("trainer SHA256 mismatch")
    configs = plan["configs"]
    if not isinstance(configs, list) or not configs:
        raise ValueError("configs must be a nonempty list")
    ids, paths, compatible = set(), set(), None
    for item in configs:
        if not isinstance(item, dict) or set(item) != {"id", "config"}:
            raise ValueError("config entries require id and config")
        ident = item["id"]
        if not isinstance(ident, str) or not re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9_-]{0,63}", ident) or re.fullmatch(r"(?i:CON|PRN|AUX|NUL|COM[1-9]|LPT[1-9])", ident):
            raise ValueError(f"unsafe config id: {ident!r}")
        if ident.casefold() in ids:
            raise ValueError("duplicate config id")
        ids.add(ident.casefold())
        path = bind(item["config"])
        if str(path).casefold() in paths:
            raise ValueError("duplicate config path")
        paths.add(str(path).casefold())
        config = read_json(path)
        if not isinstance(config, dict) or config.get("schema_version", 1) != 1:
            raise ValueError("incompatible training config schema")
        population = integer(config.get("population", 32), "population", 2, 512)
        if population % 2:
            raise ValueError("population must be even")
        integer(config.get("workers", 8), "workers", 1, 64)
        integer(config.get("hidden", 0), "hidden", 0, 32)
        integer(config.get("side", 0), "side", 0, 1)
        integer(config.get("seed", 1), "optimizer seed")
        for name, default in (("sigma", 0.1), ("learning_rate", 0.03)):
            value = config.get(name, default)
            if isinstance(value, bool) or not isinstance(value, (int, float)) or not math.isfinite(value) or value <= 0:
                raise ValueError(f"{name} must be finite and positive")
        partitions = []
        for partition in ("train", "development"):
            cases = config.get(partition)
            if not isinstance(cases, list) or not cases:
                raise ValueError(f"{partition} must contain absolute scenario paths")
            canonical = []
            for source in cases:
                scenario_path = bind(source)
                canonical.append(str(scenario_path).casefold())
                scenario = read_json(scenario_path)
                if not isinstance(scenario, dict):
                    raise ValueError("scenario JSON must be an object")
                for field in ("map_path", "catalog_path"):
                    if scenario.get(field) is not None:
                        resource = Path(scenario[field])
                        bind(str(resource if resource.is_absolute() else scenario_path.parent / resource))
            if len(canonical) != len(set(canonical)):
                raise ValueError("duplicate scenario path")
            partitions.append(set(canonical))
        if partitions[0] & partitions[1]:
            raise ValueError("overlapping train/development scenarios")
        bind(config.get("initial_policy"))
        for field in ("seeds", "development_seeds"):
            seeds = config.get(field, [7])
            if not isinstance(seeds, list) or not seeds or len(set(seeds)) != len(seeds):
                raise ValueError("seed lists must be nonempty and unique")
            for seed in seeds:
                integer(seed, field)
        for source, seeds in config.get("scenario_seed_overrides", {}).items():
            override = bind(source)
            if str(override).casefold() not in partitions[0] | partitions[1] or not isinstance(seeds, list) or not seeds or len(set(seeds)) != len(seeds):
                raise ValueError("invalid scenario seed override")
            for seed in seeds:
                integer(seed, "scenario seed override")
        search = config.get("safe_search")
        if search is not None and (not isinstance(search, dict) or search.get("mode", "adaptive") not in ("adaptive", "fixed_center")):
            raise ValueError("incompatible safe search config")
        shape = {key: value for key, value in config.items() if key not in ("seed", "generations")}
        if compatible is not None and shape != compatible:
            raise ValueError("configs must share all training inputs/controls except optimizer seed and generations")
        compatible = shape
    inputs[str(HELPER)] = sha_file(HELPER)
    resolutions[str(HELPER)] = str(HELPER)
    return inputs, resolutions


def launch_owned(job, folder):
    spec = importlib.util.spec_from_file_location("owned_training_supervisor", HELPER)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module.launch_job(job, folder)


def acquire_output_lock(root):
    """The OS releases this byte lock on close or process death; no PID lease."""
    stream = (root / "controller.lock").open("a+b")
    try:
        if stream.seek(0, 2) == 0:
            stream.write(b"\0"); stream.flush()
        stream.seek(0)
        if sys.platform == "win32":
            import msvcrt
            msvcrt.locking(stream.fileno(), msvcrt.LK_NBLCK, 1)
        else:
            import fcntl
            fcntl.flock(stream.fileno(), fcntl.LOCK_EX | fcntl.LOCK_NB)
    except OSError as error:
        stream.close()
        raise ValueError("output root already has an active campaign controller") from error
    return stream


def snapshot(run):
    path = run / CHECKPOINT
    if not path.exists():
        path = run / PROGRESS
    row = read_json(path)
    if row.get("mode") != "safe_tempo_v1":
        raise ValueError("unexpected trainer checkpoint mode")
    generation = integer((row.get("search_state") or row.get("es") or {}).get("generation", row.get("generation")), "generation")
    key = tuple(integer(row["safe_key"][field], field) for field in KEY_FIELDS)
    last = integer(row.get("search_progress_generation", row["safe_generation"]), "last progress generation")
    if last > generation:
        raise ValueError("last progress exceeds generation")
    reward = sum(item["raw_score"] for item in row["safe_rows"]) if "safe_rows" in row else row.get("bootstrap_reward_sum")
    if reward is not None and not math.isfinite(reward):
        raise ValueError("nonfinite bootstrap reward")
    result = {"generation": generation, "key": list(key), "feasible": key[:3] == (0, 0, 0), "last_progress_generation": last, "bootstrap_reward_sum": reward,
              **{name: integer(row[name], name) for name in ("completed_episodes", "candidate_evaluations", "native_ticks")}}
    guarded = row.get("last_reference_guarded_proposals")
    if guarded is not None:
        config = row.get("config")
        if not isinstance(config, dict):
            raise ValueError("reference-guard count requires config.population")
        population = integer(config.get("population"), "config.population", 1)
        result["last_reference_guarded_proposals"] = integer(
            guarded, "last_reference_guarded_proposals", 0, population)
        result["reference_guard_population"] = population
    return result


class Campaign:
    def __init__(self, root, plan_path=None, *, research_only=False, clock=time.time, sleep=time.sleep,
                 disk_free=lambda path: shutil.disk_usage(path).free, launch=launch_owned,
                 poll_seconds=1, console=print):
        self.root = Path(root).resolve()
        self.clock, self.sleep, self.disk_free, self.launch = clock, sleep, disk_free, launch
        self.poll_seconds, self.console, self.last_console = poll_seconds, console, -math.inf
        self.orphan_grace_seconds = ORPHAN_GRACE_SECONDS
        self._lock = None
        try:
            self.initialize(plan_path, research_only)
        except BaseException:
            self.close()
            raise

    def close(self):
        if self._lock is not None:
            self._lock.close()
            self._lock = None

    def initialize(self, plan_path, research_only):
        if plan_path is not None:
            if not research_only:
                raise ValueError("new campaigns require --research-only; mission qualification is unavailable")
            source = absolute_file(str(plan_path))
            plan_bytes = source.read_bytes()
            self.plan = json.loads(plan_bytes)
            plan_sha = hashlib.sha256(plan_bytes).hexdigest()
            inputs, resolutions = validate_plan(self.plan)
            for path in (str(source), str(plan_path)):
                inputs[path], resolutions[path] = plan_sha, str(source)
            self.root.mkdir(exist_ok=False)
            self._lock = acquire_output_lock(self.root)
            (self.root / "plan.json").write_bytes(plan_bytes)
            self.state = {"schema_version": 1, "research_only": True, "plan_sha256": plan_sha, "inputs": inputs, "input_resolutions": resolutions, "started_epoch": self.clock(), "next_index": 0, "pending": None, "stage": "ready", "stop_reason": None, "last_child_exit": None, "observed_child_seconds": 0.0,
                          "seeds": [{"id": item["id"], "config": item["config"], "generation": 0, "completed_episodes": 0, "candidate_evaluations": 0, "native_ticks": 0, "last_progress_generation": 0, "last_key_progress_generation": 0, "key": None, "feasible": None, "bootstrap_reward_sum": None, "chunks": 0} for item in self.plan["configs"]]}
            self.save()
            self.event("campaign_created", plan_sha256=self.state["plan_sha256"])
        else:
            self._lock = acquire_output_lock(self.root)
            self.state = read_json(self.root / "state.json")
            self.plan = read_json(self.root / "plan.json")
            if self.state.get("schema_version") != 1 or sha_file(self.root / "plan.json") != self.state["plan_sha256"]:
                raise ValueError("frozen campaign plan/state binding mismatch")
            bound, resolutions = validate_plan(self.plan)
            if any(self.state["inputs"].get(path) != digest or self.state["input_resolutions"].get(path) != resolutions[path] for path, digest in bound.items()):
                raise ValueError("campaign input binding changed")
            expected = [(v["id"], v["config"]) for v in self.plan["configs"]]
            if [(v["id"], v["config"]) for v in self.state["seeds"]] != expected:
                raise ValueError("campaign seed state differs from plan")
            migrated = False
            for seed in self.state["seeds"]:
                generation = integer(seed["generation"], "completed seed generation")
                if "last_key_progress_generation" not in seed:
                    # Old adoption timestamps cannot distinguish dense reward
                    # from key progress. Grant one window, persist once, and
                    # never reinterpret the trainer's optimizer/checkpoint.
                    seed["last_key_progress_generation"] = generation
                    migrated = True
                integer(seed["last_key_progress_generation"], "last key progress generation", 0, generation)
            if migrated:
                self.save()

    def inside(self, path):
        result = Path(path).resolve()
        if not result.is_relative_to(self.root):
            raise ValueError("campaign path escapes output root")
        return result

    def save(self):
        atomic_json(self.root / "state.json", self.state)

    def event(self, kind, **fields):
        with (self.root / "events.jsonl").open("a", encoding="utf-8") as stream:
            stream.write(json.dumps({"epoch": self.clock(), "event": kind, **fields}, allow_nan=False) + "\n")

    def status(self):
        seeds = [dict(seed) for seed in self.state["seeds"]]
        pending = self.state["pending"]
        if pending:
            try:
                seeds[pending["index"]].update(snapshot(self.inside(self.root / "runs" / seeds[pending["index"]]["id"])))
            except (OSError, ValueError, KeyError, TypeError):
                pass  # startup or an atomic checkpoint publication window
        elapsed = max(0, self.clock() - self.state["started_epoch"])
        episodes = sum(seed["completed_episodes"] for seed in seeds)
        observed = self.state["observed_child_seconds"]
        if pending:
            observed += max(0, self.clock() - pending["started_epoch"])
        value = {"schema_version": 1, "stage": self.state["stage"], "stop_reason": self.state["stop_reason"], "updated_utc": datetime.datetime.fromtimestamp(self.clock(), datetime.timezone.utc).isoformat(), "elapsed_seconds": elapsed, "limits": {name: self.plan[name] for name in ("chunk_generations", "max_generations", "max_hours", "patience_generations", "minimum_free_bytes")}, "current_chunk": pending, "seeds": seeds, "completed_episodes": episodes, "native_ticks": sum(s["native_ticks"] for s in seeds), "candidate_evaluations": sum(s["candidate_evaluations"] for s in seeds), "episodes_per_observed_child_second": episodes / observed if observed > 0 else None, "last_child_exit": self.state["last_child_exit"], "qualification": "No policy qualification is inferred; infeasible incumbents are bootstrap search artifacts.",
                 "patience_semantics": "Strict constraint-key improvements at completed chunk boundaries; equal-key reward adoptions do not reset patience. First completed chunk initializes key progress; legacy states use their completed generation once."}
        if self.state.get("research_only") is True:
            value["research_only"] = True
            value["promotion_status"] = "research_only_unqualified"
        if self.state.get("unreconciled_launch") is not None:
            value["unreconciled_launch"] = self.state["unreconciled_launch"]
        if any("last_reference_guarded_proposals" in seed for seed in seeds):
            value["reference_guard_semantics"] = (
                "Counts reference-preserving proposals: existing per-case casualty caps and already-qualified "
                "reference cases are retained; unresolved goals may remain.")
        atomic_json(self.root / "status.json", value)
        if self.clock() - self.last_console >= 15 or self.state["stage"] in ("stopped", "failed", "interrupted"):
            label = ", ".join(
                f'{s["id"]}:g{s["generation"]} {"feasible" if s["feasible"] else "bootstrap" if s["feasible"] is False else "not started"} adopt+g{s["last_progress_generation"]} key+g{s["last_key_progress_generation"]}'
                + (f' reference-preserving proposals {s["last_reference_guarded_proposals"]}/{s["reference_guard_population"]}'
                   if "last_reference_guarded_proposals" in s else "")
                for s in seeds)
            rate = value["episodes_per_observed_child_second"]
            chunk = f'{pending["seed"]} to g{pending["target_generation"]}' if pending else "none"
            exit_code = (self.state["last_child_exit"] or {}).get("actual_exit_code", "unobserved")
            rate_text = f"{rate:.1f} episodes/s" if rate is not None else "rate unavailable"
            self.console(f'{self.state["stage"]} {label}; {episodes} episodes, {value["native_ticks"]} ticks; {rate_text}; chunk {chunk}, cap g{self.plan["max_generations"]}, wall {elapsed:.0f}/{self.plan["max_hours"] * 3600:.0f}s; actual exit {exit_code}')
            self.last_console = self.clock()

    def stop(self, reason, code=0):
        self.state.update(stage="failed" if code else "stopped", stop_reason=reason)
        self.save(); self.event("campaign_stopped", reason=reason); self.status()
        return code

    def stop_unreconciled(self, pending, folder, reason="past_deadline"):
        """Fail closed on a launch with no receipt; never kill or relaunch anything.

        reason is `past_deadline` (wall limit plus grace) or `low_disk` (free space already below the floor, so
        waiting for a receipt can only make things worse); both keep the pending reservation and helper evidence."""
        evidence = {"reason": reason, "folder": str(folder), "seed": pending["seed"], "chunk": pending["chunk"],
                    "planned_epoch": pending["started_epoch"], "observed_epoch": self.clock(),
                    "files": {name: (folder / name).exists() for name in ("job.json", "prelaunch.json", "supervisor-launch.json", "final-process.json")},
                    "deadline_seconds": self.plan["max_hours"] * 3600 + self.orphan_grace_seconds,
                    "action": "No process was killed or relaunched. Verify the helper and trainer processes manually; resume reconciles final-process.json if it appears."}
        try:
            evidence["supervisor_launch"] = read_json(folder / "supervisor-launch.json")
        except (OSError, ValueError):
            evidence["supervisor_launch"] = None
        if reason == "low_disk":
            evidence["available_bytes"] = self.disk_free(self.root)
            evidence["minimum_free_bytes"] = self.plan["minimum_free_bytes"]
        self.state["unreconciled_launch"] = evidence
        return self.stop(f"unreconciled_launch_{reason}", 1)

    def verify_inputs(self):
        for path, expected in self.state["inputs"].items():
            if str(Path(path).resolve(strict=True)) != self.state["input_resolutions"][path] or sha_file(path) != expected:
                raise ValueError(f"campaign input changed: {path}")

    def receipt(self, pending):
        integer(pending["index"], "pending seed index", 0, len(self.state["seeds"]) - 1)
        seed = self.state["seeds"][pending["index"]]
        count = min(self.plan["chunk_generations"], self.plan["max_generations"] - seed["generation"])
        run = self.inside(self.root / "runs" / seed["id"])
        command = [self.plan["trainer"], "--safe-tempo-config", seed["config"], "--out", str(run)] if seed["generation"] == 0 else [self.plan["trainer"], "--safe-tempo-resume", str(run)]
        if seed["generation"] == 0 and self.state.get("research_only") is True:
            command.append("--research-only")
        expected_job = {"command": command + ["--generations", str(count)], "cwd": str(self.root), "expected_image": self.plan["trainer"], "expected_image_sha256": self.plan["trainer_sha256"]}
        if pending["job"] != expected_job or pending["target_generation"] != seed["generation"] + count or pending["chunk"] != seed["chunks"] or pending["seed"] != seed["id"]:
            raise ValueError("pending launch differs from frozen campaign job")
        folder = self.inside(pending["folder"])
        expected = self.inside(self.root / "jobs" / self.state["seeds"][pending["index"]]["id"] / f'chunk-{pending["chunk"]:06d}')
        if folder != expected:
            raise ValueError("pending job path differs from owned chunk")
        final = folder / "final-process.json"
        if not final.exists():
            return None
        if read_json(folder / "job.json") != pending["job"]:
            raise ValueError("pending owned job identity differs")
        prelaunch = read_json(folder / "prelaunch.json")
        if prelaunch["command"] != pending["job"]["command"] or Path(prelaunch["expected_image"]).resolve() != Path(self.plan["trainer"]).resolve() or prelaunch["executable_sha256"] != self.plan["trainer_sha256"]:
            raise ValueError("owned prelaunch identity mismatch")
        receipt = read_json(final)
        if type(receipt.get("actual_exit_code")) is not int:
            raise ValueError("owned supervisor has no actual child exit evidence")
        return receipt

    def finish_pending(self, receipt):
        pending = self.state["pending"]
        seed = self.state["seeds"][pending["index"]]
        self.state["last_child_exit"] = {"seed": seed["id"], "chunk": pending["chunk"], "receipt": str(Path(pending["folder"]) / "final-process.json"), **receipt}
        self.save(); self.event("child_exit", **self.state["last_child_exit"])
        if receipt["actual_exit_code"] != 0 or receipt.get("status") != "exited" or receipt.get("exit_observation") != "owned Popen.wait() return value" or (receipt.get("start_identity") or {}).get("image_matches") is False:
            valid_exit = receipt.get("status") == "exited" and receipt.get("exit_observation") == "owned Popen.wait() return value" and (receipt.get("start_identity") or {}).get("image_matches") is not False
            code = receipt["actual_exit_code"] if valid_exit and receipt["actual_exit_code"] != 0 else 1
            try:
                partial = snapshot(self.inside(self.root / "runs" / seed["id"]))
                if seed["generation"] <= partial["generation"] <= pending["target_generation"]:
                    seed.update(partial)
            except (OSError, ValueError, KeyError, TypeError) as error:
                self.state["last_child_exit"]["checkpoint_read_error"] = repr(error)
            self.state["pending"] = None
            self.state["unreconciled_launch"] = None
            self.state["failure_exit_code"] = code
            return self.stop("child_exit_or_supervision_failure", code)
        current = snapshot(self.inside(self.root / "runs" / seed["id"]))
        if current["generation"] != pending["target_generation"] or current["completed_episodes"] < seed["completed_episodes"] or current["last_progress_generation"] < seed["last_progress_generation"]:
            raise ValueError("child checkpoint counts differ from exact chunk target")
        if seed["key"] is not None:
            old, new = tuple(seed["key"]), tuple(current["key"])
            if new > old:
                raise ValueError("incumbent scoped constraint key regressed")
            if new == old and current["last_progress_generation"] > seed["last_progress_generation"]:
                config = read_json(seed["config"])
                if current["feasible"] or not (config.get("safe_search") or {}).get("bootstrap_reward_tiebreak") or current["bootstrap_reward_sum"] <= seed["bootstrap_reward_sum"]:
                    raise ValueError("equal-key progress lacks accepted bootstrap reward improvement")
        if seed["key"] is None or tuple(current["key"]) < tuple(seed["key"]):
            seed["last_key_progress_generation"] = current["generation"]
        seed.update(current)
        self.state["observed_child_seconds"] += max(0, self.clock() - pending["started_epoch"])
        self.state.update(pending=None, next_index=(pending["index"] + 1) % len(self.state["seeds"]), stage="ready", unreconciled_launch=None)
        self.save(); self.status()
        return None

    def run(self):
        try:
            return self._run()
        finally:
            self.close()

    def _run(self):
        try:
            if self.state["stop_reason"] == "child_exit_or_supervision_failure":
                return self.stop(self.state["stop_reason"], self.state.get("failure_exit_code", 1))
            self.state.update(stop_reason=None, stage="ready")
            while True:
                pending = self.state["pending"]
                if pending:
                    receipt = self.receipt(pending)
                    if receipt is not None:
                        result = self.finish_pending(receipt)
                        if result is not None: return result
                        continue
                    folder = self.inside(pending["folder"])
                    if not folder.exists():
                        self.verify_inputs()
                        reason = "wall_time_limit" if self.clock() - self.state["started_epoch"] >= self.plan["max_hours"] * 3600 else "low_disk" if self.disk_free(self.root) < self.plan["minimum_free_bytes"] else None
                        if reason:
                            self.state["pending"] = None
                            return self.stop(reason)
                        self.launch(pending["job"], folder)
                    elif self.clock() - self.state["started_epoch"] >= self.plan["max_hours"] * 3600 + self.orphan_grace_seconds:
                        return self.stop_unreconciled(pending, folder)
                    elif self.disk_free(self.root) < self.plan["minimum_free_bytes"]:
                        # A receipt, if one exists, was reconciled above. Without one, do not keep a launched
                        # chunk running toward the deadline while the disk is already below the floor.
                        return self.stop_unreconciled(pending, folder, "low_disk")
                    self.state["stage"] = "pending_receipt"
                    self.status(); self.sleep(self.poll_seconds)
                    continue
                self.verify_inputs()
                if self.clock() - self.state["started_epoch"] >= self.plan["max_hours"] * 3600:
                    return self.stop("wall_time_limit")
                if self.disk_free(self.root) < self.plan["minimum_free_bytes"]:
                    return self.stop("low_disk")
                seeds = self.state["seeds"]
                if all(s["generation"] >= self.plan["max_generations"] for s in seeds):
                    return self.stop("generation_limit")
                eligible = [i for i in range(len(seeds)) if seeds[i]["generation"] < self.plan["max_generations"] and seeds[i]["generation"] - seeds[i]["last_key_progress_generation"] < self.plan["patience_generations"]]
                if not eligible:
                    return self.stop("patience")
                index = next(i for offset in range(len(seeds)) if (i := (self.state["next_index"] + offset) % len(seeds)) in eligible)
                seed = seeds[index]
                count = min(self.plan["chunk_generations"], self.plan["max_generations"] - seed["generation"])
                run = self.inside(self.root / "runs" / seed["id"])
                if seed["generation"] == 0 and run.exists():
                    raise ValueError("initial trainer output already exists without a reconciled launch")
                seed["chunks"] += 1
                folder = self.inside(self.root / "jobs" / seed["id"] / f'chunk-{seed["chunks"]:06d}')
                command = [self.plan["trainer"], "--safe-tempo-config", seed["config"], "--out", str(run)] if seed["generation"] == 0 else [self.plan["trainer"], "--safe-tempo-resume", str(run)]
                if seed["generation"] == 0 and self.state.get("research_only") is True:
                    command.append("--research-only")
                command += ["--generations", str(count)]
                job = {"command": command, "cwd": str(self.root), "expected_image": self.plan["trainer"], "expected_image_sha256": self.plan["trainer_sha256"]}
                run.parent.mkdir(parents=True, exist_ok=True)
                self.state.update(stage="launching", pending={"index": index, "seed": seed["id"], "chunk": seed["chunks"], "folder": str(folder), "job": job, "target_generation": seed["generation"] + count, "started_epoch": self.clock()})
                self.save(); self.event("chunk_planned", **self.state["pending"]); self.status()
        except KeyboardInterrupt:
            self.state.update(stage="interrupted", stop_reason="controller_interrupted")
            self.save(); self.event("controller_interrupted"); self.status()
            return 130
        except (OSError, ValueError, KeyError, TypeError) as error:
            self.state["error"] = repr(error)
            return self.stop("input_or_controller_error", 1)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    group = parser.add_mutually_exclusive_group(required=True)
    group.add_argument("--plan", type=Path)
    group.add_argument("--resume", type=Path)
    parser.add_argument("--out", type=Path)
    parser.add_argument("--research-only", action="store_true", help="start an explicitly unqualified research campaign")
    args = parser.parse_args()
    if (args.plan is not None) != (args.out is not None):
        parser.error("--plan requires --out; --resume loads the existing output root")
    if args.resume is not None and args.research_only:
        parser.error("--research-only applies only to new campaigns; resume uses stored state")
    if sys.platform != "win32":
        parser.error("real owned child launch requires Windows; tests use injected fake children")
    try:
        return Campaign(args.resume or args.out, plan_path=args.plan, research_only=args.research_only).run()
    except (OSError, ValueError, KeyError, TypeError) as error:
        parser.exit(1, f"campaign: {error}\n")


if __name__ == "__main__":
    raise SystemExit(main())
