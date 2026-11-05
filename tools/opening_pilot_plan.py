#!/usr/bin/env python3
"""Prospective opening preparation and durable accounting; never launches a simulator.

Create with ``python tools/opening_pilot_plan.py plan --spec SPEC --out NEW_DIR``.
The Python PilotLedger API reserves before an external caller may launch. A reserved
learning episode is independent of a native call: reference, learning, evaluation,
failed and timed-out calls all spend the same never-refunded native-call budget.
Each reserved learning episode permits exactly one learning-call attempt. A failed
or timed-out attempt is still that episode's attempt; retries need a new episode.

Contract identities are caller-supplied frozen identities, not assertions that their
contents are qualified. ``layout`` must identify the real opening_layouts manifest;
splits list its whole-layout ids (including reversed mates in the same split). The
caller must verify artifact bytes against identities before using a reservation.
The model contract identifies the initial actor and update rules. It does not prove
the identity of later trained actors: a future external driver must register each
call's actual actor checkpoint/model fingerprint and update index in its evidence
before launch, bound to this ledger's invocation id. This prospective accounting
API does not implement actor updates or supply that per-call model evidence.
The external launcher must enforce each returned deadline and max_output_bytes,
terminate timed-out calls, and report actual usage with finish_call. This helper
accounts and refuses future reservations; it cannot interrupt an external process
or prevent an external writer from exceeding a reservation. Zero reserved bytes
means the call must produce zero managed output bytes.
Action seeds initialize a separate policy-sampling RNG; simulator seeds select the
paired environment. Equal integer values do not couple those RNG streams.

No recovery deletes a reservation. After interruption, inspect snapshot active_calls
and explicitly finish orphaned calls as failed/timeout before replacing them. A torn
ledger fails closed and needs manual audit; it never truncates or resets budgets.
OS file locking serializes readers/writers and is released automatically on crash.
The wall deadline begins at plan creation and never extends on resume. Filesystem
fsync durability depends on the storage device honoring flushes.
"""
from __future__ import annotations

import argparse
from contextlib import contextmanager
import hashlib
import json
import math
import os
from pathlib import Path
import shutil
import time


class PlanError(ValueError):
    pass


def _canonical(value):
    return json.dumps(value, sort_keys=True, separators=(",", ":"), allow_nan=False)


def _hash(value):
    return hashlib.sha256(_canonical(value).encode()).hexdigest()


def _require(condition, message):
    if not condition:
        raise PlanError(message)


def _keys(value, expected, label):
    _require(isinstance(value, dict) and set(value) == set(expected), f"invalid {label} fields")


def _text(value):
    return isinstance(value, str) and bool(value.strip())


def _seed(value):
    _require(type(value) is int and 0 <= value < 2**64, "invalid RNG seed")


def build_plan(spec):
    """Validate and freeze a deterministic prospective contract; no outcomes read."""
    _keys(spec, ("format", "schema_version", "contracts", "splits", "rng", "budget"), "spec")
    _require(spec["format"] == "opening-pilot-spec" and type(spec["schema_version"]) is int
             and spec["schema_version"] == 1, "invalid spec version")
    _keys(spec["contracts"], ("source", "catalog", "model", "layout", "scoring", "reward",
                              "paired_reference_cache"), "contracts")
    _require(all(_text(v) for v in spec["contracts"].values()), "empty contract identity")
    _keys(spec["splits"], ("learning", "selection", "held_out"), "splits")
    seen = set()
    for ids in spec["splits"].values():
        _require(isinstance(ids, list) and ids and all(_text(v) for v in ids), "invalid layout ids")
        _require(len(ids) == len(set(ids)) and not seen.intersection(ids), "overlapping whole-layout splits")
        seen.update(ids)
    _require(spec["rng"] == {"action_sampling": "independent_policy_rng",
                              "simulator": "paired_environment_seed"}, "invalid RNG contract")
    limits = {"max_calls": (1, 400), "max_learning_episodes": (1, 400), "max_captures": (0, 400),
              "max_parallel": (1, 4), "max_wall_seconds": (1, 86400),
              "episode_timeout_seconds": (1, 900), "max_bytes": (1, 1 << 30),
              "min_free_bytes": (0, 2**63 - 1)}
    _keys(spec["budget"], limits, "budget")
    for key, (low, high) in limits.items():
        value = spec["budget"][key]
        _require(type(value) is int and low <= value <= high, f"invalid budget {key}: {low}..{high}")
    _require(spec["budget"]["max_captures"] <= spec["budget"]["max_calls"], "captures exceed calls")
    frozen = json.loads(_canonical(spec))
    return {"format": "opening-pilot-plan", "schema_version": 1, "contract": frozen,
            "contract_sha256": _hash(frozen), "preparation_only": True, "native_execution": False}


def _record(event, previous):
    entry = {"event": event, "previous_sha256": previous}
    return dict(entry, sha256=_hash(entry))


def _append(handle, event, previous):
    entry = _record(event, previous)
    handle.seek(0, os.SEEK_END)
    handle.write((_canonical(entry) + "\n").encode())
    handle.flush()
    os.fsync(handle.fileno())
    return entry


def write_plan(spec, out, now=None):
    """Create exclusively; an existing directory is never reused or cleaned up."""
    plan = build_plan(spec)
    started = time.time() if now is None else now
    _require(type(started) in (int, float) and math.isfinite(started) and started >= 0, "invalid start time")
    out = Path(out)
    out.mkdir(parents=True, exist_ok=False)
    with (out / "pilot-plan.json").open("x", encoding="utf-8", newline="\n") as handle:
        handle.write(json.dumps(plan, indent=2, sort_keys=True) + "\n")
        handle.flush()
        os.fsync(handle.fileno())
    with (out / "calls.jsonl").open("xb") as handle:
        _append(handle, {"kind": "start", "contract_sha256": plan["contract_sha256"],
                         "started": started, "deadline": started + spec["budget"]["max_wall_seconds"]},
                plan["contract_sha256"])
    return plan


class PilotLedger:
    """Append-before-launch reservations; each operation reloads under an OS lock."""
    def __init__(self, plan_path, spec, clock=time.time, free_bytes=None):
        self.path = Path(plan_path)
        self.plan = json.loads(self.path.read_text(encoding="utf-8"))
        _require(self.plan == build_plan(spec), "changed_contract: exact frozen spec required")
        self.spec = self.plan["contract"]
        self.clock = clock
        self.free_bytes = free_bytes or (lambda: shutil.disk_usage(self.path.parent).free)
        self.snapshot()

    @contextmanager
    def _locked(self):
        # A separate permanent byte-lock file avoids append-offset lock ambiguities.
        with self.path.with_name("ledger.lock").open("a+b") as lock:
            lock.seek(0, os.SEEK_END)
            if lock.tell() == 0:
                lock.write(b"0")
                lock.flush()
            lock.seek(0)
            if os.name == "nt":
                import msvcrt
                msvcrt.locking(lock.fileno(), msvcrt.LK_LOCK, 1)
            else:
                import fcntl
                fcntl.flock(lock.fileno(), fcntl.LOCK_EX)
            try:
                # Never create missing ledgers on resume.
                with self.path.with_name("calls.jsonl").open("r+b") as handle:
                    yield handle
            finally:
                lock.seek(0)
                if os.name == "nt":
                    msvcrt.locking(lock.fileno(), msvcrt.LK_UNLCK, 1)
                else:
                    fcntl.flock(lock.fileno(), fcntl.LOCK_UN)

    def _read(self, handle):
        handle.seek(0)
        data = handle.read()
        _require(data and data.endswith(b"\n"), "ledger_corrupt: empty or interrupted tail")
        previous = self.plan["contract_sha256"]
        state = {"episodes": {}, "reservations": {}, "completed": {}, "selection": None}
        try:
            for index, line in enumerate(data.splitlines()):
                entry = json.loads(line)
                event = entry["event"]
                _require(entry == _record(event, previous), "ledger_corrupt: broken hash chain")
                previous = entry["sha256"]
                kind = event["kind"]
                if index == 0:
                    _require(kind == "start" and event["contract_sha256"] == self.plan["contract_sha256"]
                             and event["deadline"] == event["started"] + self.spec["budget"]["max_wall_seconds"],
                             "ledger_corrupt: start contract")
                    state["deadline"] = event["deadline"]
                elif kind == "learning":
                    _require(event["id"] not in state["episodes"], "ledger_corrupt: duplicate episode")
                    state["episodes"][event["id"]] = event
                elif kind == "call":
                    _require(event["id"] not in state["reservations"], "ledger_corrupt: duplicate call")
                    state["reservations"][event["id"]] = event
                elif kind == "finish":
                    _require(event["id"] in state["reservations"] and event["id"] not in state["completed"],
                             "ledger_corrupt: invalid finish")
                    state["completed"][event["id"]] = event
                elif kind == "held_out":
                    _require(state["selection"] is None, "ledger_corrupt: selection changed")
                    state["selection"] = event["selection_id"]
                else:
                    raise PlanError("ledger_corrupt: unknown event")
        except (KeyError, TypeError, ValueError) as error:
            raise PlanError(f"ledger_corrupt: {error}") from error
        state["previous"] = previous
        return state

    def _active(self, state):
        return {k: v for k, v in state["reservations"].items() if k not in state["completed"]}

    def _guard(self, state):
        now = self.clock()
        _require(type(now) in (int, float) and math.isfinite(now) and now >= 0, "invalid clock")
        _require(now < state["deadline"], "deadline: original wall budget exhausted")

    def snapshot(self):
        with self._locked() as handle:
            state = self._read(handle)
            return {"calls": len(state["reservations"]), "learning_episodes": len(state["episodes"]),
                    "captures": sum(e["capture"] for e in state["reservations"].values()),
                    "active_calls": list(self._active(state)), "deadline": state["deadline"],
                    "bytes_written": sum(e["bytes_written"] for e in state["completed"].values()),
                    "selection_id": state["selection"]}

    def reservation_ids(self):
        """Every call id the durable ledger has ever reserved (the single source of truth for attempt counts)."""
        with self._locked() as handle:
            return sorted(self._read(handle)["reservations"])

    def reserve_learning(self, episode_id, layout_id, action_rng_seed, simulator_seed):
        _require(_text(episode_id), "invalid episode id")
        _seed(action_rng_seed)
        _seed(simulator_seed)
        with self._locked() as handle:
            state = self._read(handle)
            self._guard(state)
            _require(state["selection"] is None, "held_out_lock: learning frozen")
            _require(layout_id in self.spec["splits"]["learning"], "learning requires learning layout")
            _require(episode_id not in state["episodes"], "duplicate episode id")
            _require(len(state["episodes"]) < self.spec["budget"]["max_learning_episodes"], "learning_cap")
            event = {"kind": "learning", "id": episode_id, "layout_id": layout_id,
                     "action_rng_seed": action_rng_seed, "simulator_seed": simulator_seed}
            _append(handle, event, state["previous"])
            return event

    def lock_held_out(self, selection_id):
        _require(_text(selection_id), "invalid frozen selection identity")
        with self._locked() as handle:
            state = self._read(handle)
            self._guard(state)
            _require(state["selection"] is None, "held_out_lock: selection already frozen")
            _require(not self._active(state), "held_out_lock: calls still active")
            _append(handle, {"kind": "held_out", "selection_id": selection_id}, state["previous"])

    def reserve_call(self, invocation_id, purpose, layout_id, simulator_seed, *, episode_id=None,
                     capture=False, estimated_bytes=0):
        _require(_text(invocation_id), "invalid invocation id")
        _require(purpose in ("reference", "learning", "evaluation"), "invalid call purpose")
        _seed(simulator_seed)
        _require(type(capture) is bool and type(estimated_bytes) is int and estimated_bytes >= 0,
                 "invalid capture/byte reservation")
        with self._locked() as handle:
            state = self._read(handle)
            self._guard(state)
            limits = self.spec["budget"]
            active = self._active(state)
            _require(invocation_id not in state["reservations"], "duplicate invocation id")
            _require(len(state["reservations"]) < limits["max_calls"], "call_cap")
            _require(len(active) < limits["max_parallel"], "parallel_cap")
            _require(sum(e["capture"] for e in state["reservations"].values()) + capture <= limits["max_captures"],
                     "capture_cap")
            used = sum(e["bytes_written"] for e in state["completed"].values())
            pending = sum(e["estimated_bytes"] for e in active.values()) + estimated_bytes
            _require(used + pending <= limits["max_bytes"], "byte_cap")
            _require(self.free_bytes() - pending >= limits["min_free_bytes"], "free_space")
            split = next((k for k, ids in self.spec["splits"].items() if layout_id in ids), None)
            _require(split is not None, "unknown layout")
            if split == "held_out":
                _require(state["selection"] is not None, "held_out_locked")
            if state["selection"] is not None:
                _require(split == "held_out", "held_out_lock: search frozen")
            if purpose == "learning":
                episode = state["episodes"].get(episode_id)
                _require(split == "learning" and episode is not None
                         and episode["layout_id"] == layout_id and episode["simulator_seed"] == simulator_seed,
                         "invalid learning episode binding")
                _require(not any(e["purpose"] == "learning" and e["episode_id"] == episode_id
                                 for e in state["reservations"].values()), "episode_call_already_reserved")
            else:
                _require(episode_id is None, "only learning calls bind episodes")
                _require(purpose != "evaluation" or split in ("selection", "held_out"), "invalid evaluation split")
            now = self.clock()
            event = {"kind": "call", "id": invocation_id, "purpose": purpose, "layout_id": layout_id,
                     "simulator_seed": simulator_seed, "episode_id": episode_id, "capture": capture,
                     "estimated_bytes": estimated_bytes, "reserved_at": now,
                     "max_output_bytes": estimated_bytes,
                     "deadline": min(state["deadline"], now + limits["episode_timeout_seconds"])}
            _append(handle, event, state["previous"])
            return event

    def finish_call(self, invocation_id, status, bytes_written):
        """Always account terminal usage, even after deadline or a byte overrun."""
        _require(status in ("success", "failed", "timeout"), "invalid terminal status")
        _require(type(bytes_written) is int and bytes_written >= 0, "invalid byte usage")
        with self._locked() as handle:
            state = self._read(handle)
            _require(invocation_id in self._active(state), "unknown or already completed invocation")
            event = {"kind": "finish", "id": invocation_id, "status": status, "bytes_written": bytes_written}
            _append(handle, event, state["previous"])
            return event


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("command", choices=("plan", "status"))
    parser.add_argument("--spec", type=Path, required=True)
    parser.add_argument("--out", type=Path)
    parser.add_argument("--plan", type=Path)
    args = parser.parse_args()
    try:
        spec = json.loads(args.spec.read_text(encoding="utf-8-sig"))
        if args.command == "plan":
            if args.out is None:
                parser.error("plan requires --out")
            result = write_plan(spec, args.out)
        else:
            if args.plan is None:
                parser.error("status requires --plan")
            result = PilotLedger(args.plan, spec).snapshot()
        print(json.dumps(result, indent=2, sort_keys=True))
    except (OSError, ValueError) as error:
        parser.exit(2, f"refused: {error}\n")


if __name__ == "__main__":
    main()
