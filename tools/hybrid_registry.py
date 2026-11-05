"""Single-writer, crash-safe candidate evidence for a fixed held-out panel.

This registry does not launch evaluation or promote production policies. Callers
own the experiment lock. Returned dictionaries are detached from registry state.
"""
import copy
import hashlib
import json
import logging
import math
import os
from pathlib import Path
import tempfile
import time


LOGGER = logging.getLogger(__name__)


def _replace_with_retry(source, destination):
    """Allow short-lived Windows readers to release an atomic replacement.

    The caller still owns the experiment lock. Retry only the same completed
    temporary file; never truncate the destination or repeat a registry update.
    """
    started = time.monotonic()
    deadline = started + 10.0
    delay = 0.025
    attempts = 0
    while True:
        attempts += 1
        try:
            os.replace(source, destination)
        except OSError as error:
            if getattr(error, "winerror", None) not in (5, 32, 33):
                raise
            remaining = deadline - time.monotonic()
            if remaining <= 0:
                LOGGER.error("Atomic replacement failed for %s after %d attempts in %.3fs (winerror=%s)",
                             destination, attempts, time.monotonic() - started, error.winerror)
                raise
            if attempts == 1:
                LOGGER.warning("Retrying atomic replacement for %s (winerror=%s; limit=10s)",
                               destination, error.winerror)
            time.sleep(min(delay, remaining))
            delay = min(delay * 2, 0.5)
        else:
            if attempts > 1:
                LOGGER.warning("Atomic replacement recovered for %s after %d attempts in %.3fs",
                               destination, attempts, time.monotonic() - started)
            return


def _hash(data):
    return hashlib.sha256(data).hexdigest()


def _identity(branch, version):
    if not isinstance(branch, str) or not branch.strip():
        raise ValueError("branch must be a nonempty string")
    if type(version) is not int or version < 0:
        raise ValueError("version must be a nonnegative integer")
    return _hash(json.dumps([branch, version], ensure_ascii=True).encode("utf-8"))


def _result(result):
    if not isinstance(result, dict):
        raise ValueError("result must be an object")
    score = result.get("score")
    if type(score) not in (int, float):
        raise ValueError("score must be finite numeric data")
    try:
        finite = math.isfinite(score)
    except (OverflowError, TypeError):
        finite = False
    if not finite or type(result.get("success")) is not bool:
        raise ValueError("score must be finite and success must be boolean")
    ticks = result.get("native_ticks")
    if type(ticks) is not int or ticks < 0:
        raise ValueError("native_ticks must be a nonnegative integer")
    try:
        # Reject non-JSON extras and nonfinite nested evidence as well.
        return json.loads(json.dumps(result, allow_nan=False))
    except (ValueError, TypeError, OverflowError) as exc:
        raise ValueError("result must contain finite JSON evidence") from exc


def _atomic_write(path, data):
    path.parent.mkdir(parents=True, exist_ok=True)
    fd, name = tempfile.mkstemp(prefix="." + path.name + ".", dir=path.parent)
    try:
        with os.fdopen(fd, "wb") as stream:
            stream.write(data)
            stream.flush()
            os.fsync(stream.fileno())
        _replace_with_retry(name, path)
    finally:
        if os.path.exists(name):
            os.unlink(name)


class CandidateRegistry:
    def __init__(self, root, panel_ids):
        if not isinstance(panel_ids, list) or not panel_ids or any(not isinstance(case, str) or not case.strip() for case in panel_ids) or len(set(panel_ids)) != len(panel_ids):
            raise ValueError("panel_ids must be a nonempty list of unique nonempty strings")
        self.root = Path(root).resolve()
        self.path = self.root / "registry.json"
        self.panel_ids = list(panel_ids)
        if self.path.exists():
            try:
                state = json.loads(self.path.read_text(encoding="utf-8"))
                self._validate(state)
            except (OSError, KeyError, TypeError, json.JSONDecodeError) as exc:
                raise ValueError("invalid candidate registry") from exc
            self._state = state
        else:
            state = {"schema": 1, "panel_ids": self.panel_ids, "candidates": {}}
            self._commit(state)

    def _actor_path(self, candidate_id):
        return self.root / "candidates" / candidate_id / "actor.json"

    def _verify_files(self, candidate):
        for field in ("actor", "checkpoint"):
            if candidate.get(field) is None and field == "checkpoint":
                continue
            try:
                actual = _hash(Path(candidate[field]).read_bytes())
            except (OSError, TypeError, KeyError) as exc:
                raise ValueError("missing immutable candidate " + field) from exc
            if actual != candidate.get(field + "_sha256"):
                raise ValueError("immutable candidate " + field + " hash mismatch")

    def _validate(self, state):
        if not isinstance(state, dict) or type(state.get("schema")) is not int or state.get("schema") != 1 or state.get("panel_ids") != self.panel_ids or not isinstance(state.get("candidates"), dict):
            raise ValueError("registry schema or fixed panel mismatch")
        for candidate_id, candidate in state["candidates"].items():
            if not isinstance(candidate, dict) or candidate.get("id") != candidate_id or _identity(candidate.get("branch"), candidate.get("version")) != candidate_id:
                raise ValueError("invalid candidate identity")
            if candidate.get("actor") != str(self._actor_path(candidate_id)):
                raise ValueError("invalid immutable actor path")
            checkpoint = candidate.get("checkpoint")
            if checkpoint is not None and checkpoint != str(self.root / "candidates" / candidate_id / "checkpoint.json"):
                raise ValueError("invalid immutable checkpoint path")
            if checkpoint is None and (candidate.get("checkpoint_sha256") is not None or candidate.get("source_checkpoint") is not None):
                raise ValueError("checkpoint provenance without a checkpoint")
            for field in ("actor", "checkpoint"):
                if field == "checkpoint" and checkpoint is None:
                    continue
                digest = candidate.get(field + "_sha256")
                source = candidate.get("source_" + field)
                if not isinstance(digest, str) or len(digest) != 64 or any(char not in "0123456789abcdef" for char in digest):
                    raise ValueError("invalid candidate hash")
                if not isinstance(source, str) or not Path(source).is_absolute():
                    raise ValueError("invalid candidate source provenance")
            results = candidate.get("results")
            if not isinstance(results, dict) or not set(results).issubset(self.panel_ids):
                raise ValueError("invalid panel results")
            for result in results.values():
                _result(result)
            status = candidate.get("status")
            failures = candidate.get("failures", {})
            if not isinstance(failures, dict) or not set(failures).issubset(self.panel_ids) or any(not isinstance(reason, str) or not reason.strip() for reason in failures.values()):
                raise ValueError("invalid evaluation failure evidence")
            if (status == "failed") != bool(failures):
                raise ValueError("failed status must retain failure evidence")
            expected = "qualified" if len(results) == len(self.panel_ids) else "evaluating" if results else "pending"
            if status != expected and status != "failed" and not (status in ("superseded", "evaluating") and not results):
                raise ValueError("candidate status does not match coverage")
            if status == "qualified":
                if type(candidate.get("mean_score")) not in (int, float) or candidate["mean_score"] != self._mean(results):
                    raise ValueError("invalid complete-panel mean score")
            elif "mean_score" in candidate:
                raise ValueError("partial candidate cannot have a mean score")
            self._verify_files(candidate)

    def _mean(self, results):
        # Divide first so large finite same-sign scores cannot overflow the sum.
        return math.fsum(results[case]["score"] / len(self.panel_ids) for case in self.panel_ids)

    def _commit(self, state):
        data = json.dumps(state, indent=2, ensure_ascii=True, allow_nan=False).encode("utf-8") + b"\n"
        _atomic_write(self.path, data)
        self._state = state

    def publish(self, branch, version, actor_path, checkpoint_path=None):
        candidate_id = _identity(branch, version)
        actor_source = Path(actor_path).resolve()
        actor_bytes = actor_source.read_bytes()
        actor_hash = _hash(actor_bytes)
        checkpoint_source = Path(checkpoint_path).resolve() if checkpoint_path is not None else None
        checkpoint_bytes = checkpoint_source.read_bytes() if checkpoint_source is not None else None
        checkpoint_hash = _hash(checkpoint_bytes) if checkpoint_bytes is not None else None
        existing = self._state["candidates"].get(candidate_id)
        if existing is not None:
            self._verify_files(existing)
            if existing["actor_sha256"] != actor_hash or existing.get("checkpoint_sha256") != checkpoint_hash:
                raise ValueError("branch/version already published with different bytes")
            return copy.deepcopy(existing)
        destination = self._actor_path(candidate_id)
        files = [(destination, actor_bytes)]
        checkpoint_destination = destination.with_name("checkpoint.json") if checkpoint_source is not None else None
        if checkpoint_destination is not None:
            files.append((checkpoint_destination, checkpoint_bytes))
        # A crash may leave an unregistered file. Reconcile only exact bytes;
        # never overwrite an already published identity's content.
        for path, data in files:
            if path.exists():
                if path.read_bytes() != data:
                    raise ValueError("conflicting orphan candidate artifact")
            else:
                _atomic_write(path, data)
        candidate = {"id": candidate_id, "branch": branch, "version": version, "actor": str(destination), "actor_sha256": actor_hash, "source_actor": str(actor_source), "checkpoint": str(checkpoint_destination) if checkpoint_destination else None, "checkpoint_sha256": checkpoint_hash, "source_checkpoint": str(checkpoint_source) if checkpoint_source else None, "status": "pending", "results": {}}
        state = self.snapshot()
        state["candidates"][candidate_id] = candidate
        self._commit(state)
        return copy.deepcopy(candidate)

    def start_evaluation(self, candidate_id):
        """Reserve a candidate before launching its first evaluation job.

        Started candidates stay protected from supersession even when no case
        receipt has arrived. The coordinator must reconcile interrupted jobs.
        """
        candidate = self._state["candidates"].get(candidate_id)
        if candidate is None:
            raise ValueError("unknown candidate")
        self._verify_files(candidate)
        if candidate["status"] in ("superseded", "failed"):
            raise ValueError("cannot start evaluation of terminal candidate")
        if candidate["status"] != "pending":
            return copy.deepcopy(candidate)
        state = self.snapshot()
        state["candidates"][candidate_id]["status"] = "evaluating"
        self._commit(state)
        return copy.deepcopy(state["candidates"][candidate_id])

    def fail_evaluation(self, candidate_id, case_id, reason):
        """End qualification after exhausted retries, retaining all evidence."""
        candidate = self._state["candidates"].get(candidate_id)
        if candidate is None or case_id not in self.panel_ids:
            raise ValueError("unknown candidate or panel case")
        if not isinstance(reason, str) or not reason.strip():
            raise ValueError("failure reason must be nonempty text")
        self._verify_files(candidate)
        if candidate["status"] in ("qualified", "superseded"):
            raise ValueError("cannot fail a qualified or superseded candidate")
        failures = candidate.get("failures", {})
        if case_id in failures:
            if failures[case_id] != reason:
                raise ValueError("case already failed with different evidence")
            return copy.deepcopy(candidate)
        state = self.snapshot()
        updated = state["candidates"][candidate_id]
        updated.setdefault("failures", {})[case_id] = reason
        updated["status"] = "failed"
        updated.pop("mean_score", None)
        self._commit(state)
        return copy.deepcopy(updated)

    def record(self, candidate_id, case_id, result):
        result = _result(result)
        candidate = self._state["candidates"].get(candidate_id)
        if candidate is None or case_id not in self.panel_ids:
            raise ValueError("unknown candidate or panel case")
        self._verify_files(candidate)
        if candidate["status"] == "superseded":
            raise ValueError("cannot evaluate superseded candidate")
        if case_id in candidate["results"]:
            if candidate["results"][case_id] != result:
                raise ValueError("case already recorded with different evidence")
            return copy.deepcopy(candidate)
        state = self.snapshot()
        updated = state["candidates"][candidate_id]
        updated["results"][case_id] = result
        # Already launched jobs may complete after another case exhausts retries.
        # Preserve their evidence without reviving terminal qualification.
        if updated["status"] != "failed":
            updated["status"] = "evaluating"
        if updated["status"] != "failed" and len(updated["results"]) == len(self.panel_ids):
            updated["status"] = "qualified"
            updated["mean_score"] = self._mean(updated["results"])
        self._commit(state)
        return copy.deepcopy(updated)

    def pending(self, branch=None):
        return [copy.deepcopy(candidate) for candidate in self._state["candidates"].values() if candidate["status"] in ("pending", "evaluating") and (branch is None or candidate["branch"] == branch)]

    def ranked(self):
        for candidate in self._state["candidates"].values():
            self._verify_files(candidate)
        qualified = [copy.deepcopy(candidate) for candidate in self._state["candidates"].values() if candidate["status"] == "qualified"]
        return sorted(qualified, key=lambda candidate: -candidate["mean_score"])

    def supersede_unstarted(self, branch, keep=1):
        if type(keep) is not int or keep < 0:
            raise ValueError("keep must be a nonnegative integer")
        state = self.snapshot()
        candidates = [candidate for candidate in state["candidates"].values() if candidate["branch"] == branch and candidate["status"] == "pending"]
        candidates.sort(key=lambda candidate: candidate["version"], reverse=True)
        superseded = candidates[keep:]
        for candidate in superseded:
            candidate["status"] = "superseded"
        if superseded:
            self._commit(state)
        return copy.deepcopy(superseded)

    def snapshot(self):
        return copy.deepcopy(self._state)
