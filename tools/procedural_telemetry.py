"""Optional-telemetry helpers for the procedural training controller (ACH-1101).

Diagnostics must never terminate healthy training. Reads of optional files
retry bounded sharing/permission races, then leave an explicit marker (with
file name, attempts and traceback) instead of raising. Authoritative state,
checkpoint and input checks do not use this module and stay strict.
"""
from __future__ import annotations

import datetime
import json
from pathlib import Path
import time
import traceback

RETRIES = 20
DELAY = 0.05
SAMPLE_TRACEBACK = 1200
CONTEXT_TRACEBACK = 4000


def utc():
    return datetime.datetime.now(datetime.timezone.utc).isoformat()


def error_context(error, where=None):
    """Structured, JSON-safe description of an exception for receipts."""
    trace = "".join(traceback.format_exception(type(error), error, error.__traceback__))
    filename = getattr(error, "filename", None)
    return {"type": type(error).__name__, "repr": repr(error), "errno": getattr(error, "errno", None),
            "winerror": getattr(error, "winerror", None), "filename": None if filename is None else str(filename),
            "where": where, "traceback": trace[-CONTEXT_TRACEBACK:]}


def read_optional(path, *, retries=RETRIES, delay=DELAY, sleep=None):
    """Return `(data, None)`, `(None, None)` when absent, or `(None, context)`.

    Permission errors and partially written JSON are treated as transient and
    retried; any other OS error is reported at once. Never raises for those.
    """
    last = None
    for attempt in range(1, retries + 1):
        try:
            return json.loads(Path(path).read_text(encoding="utf-8-sig")), None
        except FileNotFoundError:
            return None, None
        except (PermissionError, ValueError) as error:  # ValueError covers JSONDecodeError and UnicodeDecodeError
            last = error
            if attempt < retries:
                (sleep or time.sleep)(delay)
        except OSError as error:
            return None, {**error_context(error, "read_optional"), "attempts": attempt, "path": str(path)}
    return None, {**error_context(last, "read_optional"), "attempts": retries, "path": str(path)}


def safe_persist(persist, path, value):
    """Run `persist(path, value)`; return an error context for OSError, else None."""
    try:
        persist(path, value)
    except OSError as error:
        return error_context(error, "safe_persist")
    return None


class ActivityView:
    """Last good optional snapshot, explicitly marked stale when later reads fail."""

    def __init__(self):
        self.good = None
        self.good_utc = None

    def update(self, data, error, now_utc):
        if data is not None and error is None:
            self.good, self.good_utc = data, now_utc
            return data
        if self.good is None:
            return None
        return {**self.good, "stale": True, "last_good_utc": self.good_utc, "read_error": error}


class TelemetryLog:
    """Bounded counters and samples of optional-telemetry failures."""

    def __init__(self, limit=20):
        self.limit = limit
        self.counts = {}
        self.samples = []

    def record(self, kind, context):
        self.counts[kind] = self.counts.get(kind, 0) + 1
        if len(self.samples) < self.limit:
            trimmed = dict(context)
            if isinstance(trimmed.get("traceback"), str):
                trimmed["traceback"] = trimmed["traceback"][-SAMPLE_TRACEBACK:]
            self.samples.append({"kind": kind, "utc": utc(), "context": trimmed})

    def summary(self):
        return {"counts": dict(self.counts), "samples": list(self.samples)}
