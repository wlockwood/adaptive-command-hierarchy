#!/usr/bin/env python3
"""Offline evidence that a construction-pressure condition was really created.

Reads an immutable opening run directory (result.json required; replay.json,
manifest.json, scenario.json and derived-provenance.json optional) and a
prospective criteria object. Never runs a simulator, never edits the run, never
trains. Missing or coarse evidence is reported as ``not_observed``, never as
``not_met``: a compact capture cannot invent per-tick shots.

    python tools/construction_pressure_evidence.py --run DIR (--criteria FILE | --case ID) [--out FILE]

Statuses per condition: met, not_met, not_observed, not_applicable.
Verdict statuses: invalid_artifact, not_created, indeterminate,
created_gates_failed, passed.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import math
from pathlib import Path

SCHEMA_VERSION = 1
KIND = "construction-pressure-evidence"
MAX_HORIZON = 9000
SIDES = (0, 1)
TERMINAL = ("completed", "canceled", "lost")
OUTCOMES = ("completed", "clean_abort", "any_terminal", "none")
IDENTITIES = ("identified", "anonymous", "any", "none")
HIT_LEVELS = ("hit", "fire", "none")
ARMS = ("risk_on", "risk_off")
INPUT_NAMES = ("result", "replay", "manifest", "scenario")
CRITERIA_KEYS = frozenset((
    "schema_version", "id", "arm", "pressured_side", "horizon_ticks", "expected_name", "expected_seed",
    "expected_inputs", "target", "envelope_margin", "max_frame_gap_ticks", "hit_attribution_window_ticks",
    "pressure_window_ticks", "anonymous_range", "required_threat_identity", "require_hit_evidence", "expected_outcome",
    "min_builder_health_fraction", "require_replay"))
HEALTH_EPSILON = 0.01
PREREGISTERED_SOURCE = "examples/bar-opening/risk-pressure/acceptance-criteria.md (ACH-1133)"


# --------------------------------------------------------------------------- criteria

def _int(value, low=None, high=None):
    return (type(value) is int and (low is None or value >= low) and (high is None or value <= high))


def _num(value):
    return type(value) in (int, float) and math.isfinite(value)


def validate_criteria(criteria):
    """Return a normalized copy; raise ValueError for malformed or tuned-looking criteria."""
    if not isinstance(criteria, dict):
        raise ValueError("criteria must be an object")
    unknown = sorted(set(criteria) - CRITERIA_KEYS)
    if unknown:
        raise ValueError("unknown criteria keys: " + ", ".join(unknown))
    if criteria.get("schema_version") != SCHEMA_VERSION or type(criteria.get("schema_version")) is not int:
        raise ValueError("unsupported criteria schema_version")
    if not isinstance(criteria.get("id"), str) or not criteria["id"]:
        raise ValueError("criteria id must be a nonempty string")
    if criteria.get("arm") not in ARMS:
        raise ValueError("criteria arm must be one of " + ", ".join(ARMS))
    if not _int(criteria.get("pressured_side")) or criteria["pressured_side"] not in SIDES:
        raise ValueError("pressured_side must be 0 or 1")
    if not _int(criteria.get("horizon_ticks"), 1, MAX_HORIZON):
        raise ValueError("horizon_ticks must be an integer in 1..9000")
    target = criteria.get("target")
    if not isinstance(target, dict) or set(target) - {"job", "definition", "builder_definition"}:
        raise ValueError("target must be an object with job, or definition [+ builder_definition]")
    if "job" in target:
        if not _int(target["job"], 0) or len(target) != 1:
            raise ValueError("target.job must be a nonnegative integer and not combined with other selectors")
    elif not isinstance(target.get("definition"), str) or not target["definition"]:
        raise ValueError("target requires job or a definition")
    if "builder_definition" in target and not isinstance(target["builder_definition"], str):
        raise ValueError("target.builder_definition must be a string")
    if not _num(criteria.get("envelope_margin")) or criteria["envelope_margin"] < 0:
        raise ValueError("envelope_margin must be declared as a nonnegative number")
    out = dict(criteria)
    out["max_frame_gap_ticks"] = criteria.get("max_frame_gap_ticks", 30)
    out["hit_attribution_window_ticks"] = criteria.get("hit_attribution_window_ticks", 30)
    for key in ("max_frame_gap_ticks", "hit_attribution_window_ticks"):
        if not _int(out[key], 1, MAX_HORIZON):
            raise ValueError(key + " must be a positive integer")
    for key, allowed in (("required_threat_identity", IDENTITIES), ("require_hit_evidence", HIT_LEVELS),
                         ("expected_outcome", OUTCOMES)):
        out[key] = criteria.get(key, "none")
        if out[key] not in allowed:
            raise ValueError(key + " must be one of " + ", ".join(allowed))
    window = criteria.get("pressure_window_ticks")
    if window is not None and (not isinstance(window, list) or len(window) != 2 or not all(_int(v, 0) for v in window)
                               or window[0] > window[1] or window[1] > criteria["horizon_ticks"]):
        raise ValueError("pressure_window_ticks must be [low, high] within the horizon")
    if "anonymous_range" in criteria and (not _num(criteria["anonymous_range"]) or criteria["anonymous_range"] <= 0):
        raise ValueError("anonymous_range must be a positive number when declared")
    fraction = criteria.get("min_builder_health_fraction")
    if fraction is not None and (not _num(fraction) or not 0 <= fraction <= 1):
        raise ValueError("min_builder_health_fraction must be within 0..1")
    expected = criteria.get("expected_inputs", {})
    if not isinstance(expected, dict) or set(expected) - {name + "_sha256" for name in INPUT_NAMES}:
        raise ValueError("expected_inputs keys must be result_sha256, replay_sha256, manifest_sha256, scenario_sha256")
    for value in expected.values():
        if not isinstance(value, str) or len(value) != 64 or any(c not in "0123456789abcdef" for c in value):
            raise ValueError("expected input hashes must be lowercase sha256 hex")
    out["expected_inputs"] = dict(expected)
    out["require_replay"] = criteria.get("require_replay", False)
    if type(out["require_replay"]) is not bool:
        raise ValueError("require_replay must be a boolean")
    if "expected_seed" in criteria and not _int(criteria["expected_seed"], 0):
        raise ValueError("expected_seed must be a nonnegative integer")
    return out


def criteria_sha256(criteria):
    encoded = json.dumps(criteria, sort_keys=True, separators=(",", ":"), allow_nan=False)
    return hashlib.sha256(encoded.encode("utf-8")).hexdigest()


def risk_pressure_criteria(case_id):
    """Transcribe the four ACH-1133 prospective cases. These are declarations, not tuned to any outcome.

    envelope_margin 32 is the criteria document's margin (the body term is not recorded, so it is omitted);
    anonymous_range 1270 is the ACH-1133 report's worst-case anonymous range bound for this catalog and map.
    Both are echoed in every report so a reader can see exactly what was declared.
    """
    common = {"schema_version": SCHEMA_VERSION, "pressured_side": 0, "horizon_ticks": MAX_HORIZON,
              "envelope_margin": 32, "anonymous_range": 1270,
              "require_hit_evidence": "fire", "expected_inputs": {}}
    cases = {
        "weak-raid-control": dict(arm="risk_off", target={"definition": "armllt", "builder_definition": "armcom"},
                                  required_threat_identity="identified", expected_outcome="clean_abort"),
        "weak-raid-enabled": dict(arm="risk_on", target={"definition": "armllt", "builder_definition": "armcom"},
                                  required_threat_identity="identified", expected_outcome="completed",
                                  min_builder_health_fraction=0.5),
        "anonymous-outrange-enabled": dict(arm="risk_on", target={"definition": "armllt", "builder_definition": "armcom"},
                                           required_threat_identity="anonymous", expected_outcome="any_terminal"),
        "fragile-builder-enabled": dict(arm="risk_on", target={"definition": "armllt", "builder_definition": "armck"},
                                        required_threat_identity="any", expected_outcome="clean_abort"),
    }
    if case_id not in cases:
        raise ValueError("unknown case; choose one of " + ", ".join(sorted(cases)))
    return validate_criteria(dict(common, id=case_id, **cases[case_id]))


# --------------------------------------------------------------------------- artifacts

class _Failures:
    def __init__(self):
        self.items = []

    def add(self, code, message, evidence=()):
        item = {"code": code, "message": message, "evidence": list(evidence)}
        if item not in self.items:
            self.items.append(item)


def _reject_constant(value):
    raise ValueError("nonfinite JSON number: " + value)


def _unique(pairs):
    result = {}
    for key, value in pairs:
        if key in result:
            raise ValueError("duplicate JSON key: " + key)
        result[key] = value
    return result


def _receipt(path):
    digest, size = hashlib.sha256(), 0
    with path.open("rb") as stream:
        for chunk in iter(lambda: stream.read(1 << 20), b""):
            digest.update(chunk)
            size += len(chunk)
    return {"path": str(path), "sha256": digest.hexdigest(), "bytes": size}


def _read_json(path):
    with path.open("r", encoding="utf-8-sig") as stream:
        value = json.load(stream, parse_constant=_reject_constant, object_pairs_hook=_unique)
    if not isinstance(value, dict):
        raise ValueError(path.name + " must contain a JSON object")
    return value


def _load_inputs(run, expected, failures):
    files, receipts = {}, {}
    for name in INPUT_NAMES + ("derived-provenance",):
        path = run / (name + ".json")
        if not path.is_file():
            continue
        try:
            receipts[name] = _receipt(path)
            files[name] = _read_json(path)
        except (OSError, ValueError) as error:
            failures.add("unreadable_artifact", "%s.json: %s" % (name, error), [name + ".json"])
            files.pop(name, None)
    for name in INPUT_NAMES:
        want = expected.get(name + "_sha256")
        if want is None:
            continue
        if name not in receipts:
            failures.add("hash_mismatch", "criteria pin %s.json but it is absent or unreadable" % name, [name + ".json"])
        elif receipts[name]["sha256"] != want:
            failures.add("hash_mismatch", "%s.json sha256 %s does not match the pinned %s"
                         % (name, receipts[name]["sha256"][:16], want[:16]), [name + ".json"])
    _check_provenance(run, files, receipts, failures)
    return files, receipts


def _check_provenance(run, files, receipts, failures):
    provenance = files.get("derived-provenance")
    if provenance is None:
        return
    if provenance.get("schema_version") != 1 or provenance.get("kind") != "derived_opening_capture":
        failures.add("provenance_unsupported", "derived-provenance.json is not a supported compact receipt",
                     ["derived-provenance.json"])
        return
    derived = provenance.get("derived_files")
    for name in ("replay", "result"):
        recorded = derived.get(name + ".json") if isinstance(derived, dict) else None
        if not isinstance(recorded, dict):
            failures.add("provenance_incomplete", "no derived hash recorded for %s.json" % name, ["derived-provenance.json"])
        elif name in receipts and (recorded.get("sha256"), recorded.get("bytes")) != (receipts[name]["sha256"], receipts[name]["bytes"]):
            failures.add("hash_mismatch", "%s.json differs from its derived-provenance receipt (modified after export)" % name,
                         [name + ".json", "derived-provenance.json"])
    archives = provenance.get("archives")
    if isinstance(archives, dict):
        for name, entry in archives.items():
            relative = entry.get("archive") if isinstance(entry, dict) else None
            if not isinstance(relative, str) or relative.startswith(("/", "\\")) or ".." in Path(relative).parts:
                failures.add("provenance_incomplete", "unsafe or missing archive path for " + str(name), ["derived-provenance.json"])
                continue
            path = run / relative
            if path.is_file() and _receipt(path)["sha256"] != entry.get("archive_sha256"):
                failures.add("hash_mismatch", "archive %s differs from its receipt" % relative, [relative])
    counts = provenance.get("decisions")
    replay = files.get("replay")
    if isinstance(counts, dict) and replay is not None and isinstance(replay.get("decisions"), list):
        if counts.get("retained") != len(replay["decisions"]):
            failures.add("trace_count_mismatch", "replay decisions %d != provenance retained %s"
                         % (len(replay["decisions"]), counts.get("retained")), ["replay.json#/decisions"])


# --------------------------------------------------------------------------- helpers

def _s(value):
    return None if value is None else str(value)


def _dist(a, b):
    return math.hypot(a[0] - b[0], a[1] - b[1])


def _point(value):
    if isinstance(value, dict) and _num(value.get("x")) and _num(value.get("z")):
        return (float(value["x"]), float(value["z"]))
    return None


def _event_kind(event):
    kind = event.get("kind")
    if isinstance(kind, str):
        return kind, {}
    if isinstance(kind, dict) and len(kind) == 1:
        name, body = next(iter(kind.items()))
        return name, body if isinstance(body, dict) else {}
    return None, {}


def _result_core(result, criteria, failures):
    horizon = result.get("ticks")
    if not _int(horizon, 1, MAX_HORIZON):
        failures.add("bad_horizon", "result.ticks must be an integer in 1..9000", ["result.json#/ticks"])
    elif horizon != criteria["horizon_ticks"]:
        failures.add("horizon_mismatch", "result horizon %s != declared %s" % (horizon, criteria["horizon_ticks"]),
                     ["result.json#/ticks"])
    if result.get("schema_version") != 1:
        failures.add("schema_unsupported", "result.json schema_version must be 1", ["result.json#/schema_version"])
    if "expected_name" in criteria and result.get("name") != criteria["expected_name"]:
        failures.add("name_mismatch", "result name %r != declared %r" % (result.get("name"), criteria["expected_name"]),
                     ["result.json#/name"])
    if "expected_seed" in criteria and result.get("seed") != criteria["expected_seed"]:
        failures.add("seed_mismatch", "result seed %r != declared %r" % (result.get("seed"), criteria["expected_seed"]),
                     ["result.json#/seed"])
    sides = result.get("sides")
    by_side = {}
    if not isinstance(sides, list):
        failures.add("bad_sides", "result.sides must be an array", ["result.json#/sides"])
        sides = []
    for index, side in enumerate(sides):
        number = side.get("side") if isinstance(side, dict) else None
        if not _int(number) or number not in SIDES or number in by_side:
            failures.add("bad_sides", "invalid or duplicate side record", ["result.json#/sides/%d" % index])
            continue
        by_side[number] = (index, side)
    if criteria["pressured_side"] not in by_side:
        failures.add("side_mismatch", "pressured side %d has no record in result.json" % criteria["pressured_side"],
                     ["result.json#/sides"])
    return horizon if _int(horizon, 1, MAX_HORIZON) else criteria["horizon_ticks"], by_side


def _index_jobs(by_side, failures):
    """Map (side, job id) -> (index, record); duplicate ids within or across sides are forged evidence."""
    jobs, owner = {}, {}
    for number, (side_index, side) in by_side.items():
        records = side.get("jobs")
        if not isinstance(records, list):
            continue
        for index, job in enumerate(records):
            if not isinstance(job, dict) or job.get("job") is None:
                failures.add("bad_job", "job record without identity", ["result.json#/sides/%d/jobs/%d" % (side_index, index)])
                continue
            key = _s(job["job"])
            path = "result.json#/sides/%d/jobs/%d" % (side_index, index)
            if key in owner:
                code = "forged_job_ownership" if owner[key] != number else "duplicate_job"
                failures.add(code, "job %s is recorded by more than one side or twice" % key, [path])
                continue
            owner[key] = number
            jobs[(number, key)] = (index, job, path)
    return jobs, owner


def _construction_trace(result, jobs, horizon, failures):
    """Optional ACH-1200 recorder; absent/truncated rows never prove absence or shooter identity."""
    trace = result.get("construction_trace")
    if trace is None:
        return None
    root = "result.json#/construction_trace"
    if not isinstance(trace, dict) or set(trace) != {"events", "damage", "truncated"} \
            or type(trace["truncated"]) is not bool or not isinstance(trace["events"], list) \
            or not isinstance(trace["damage"], list) or len(trace["events"]) + len(trace["damage"]) > 250000:
        failures.add("bad_construction_trace", "unsupported or oversized passive construction trace", [root])
        return None
    valid = True
    for index, wrapper in enumerate(trace["events"]):
        path = root + "/events/%d" % index
        event = wrapper.get("event") if isinstance(wrapper, dict) else None
        side = wrapper.get("side") if isinstance(wrapper, dict) else None
        if not isinstance(event, dict) or set(wrapper) != {"side", "event"} or not _int(side, 0, 1) or set(event) != {"job", "tick", "kind"} \
                or not _int(event["job"], 1) or not _int(event["tick"], 0, horizon):
            failures.add("bad_construction_trace", "malformed passive lifecycle event", [path])
            valid = False
            continue
        kind, body = _event_kind(event)
        if kind not in ("dispatched", "accepted", "ordered", "placed", "progress", "completed", "activated",
                        "income", "canceled", "lost", "rejected", "unresolved"):
            failures.add("bad_construction_trace", "unknown passive construction event kind", [path])
            valid = False
        payload_keys = {"ordered": {"project"}, "placed": {"project", "frame"},
                        "progress": {"project", "progress", "spent"}, "completed": {"project", "frame"},
                        "activated": {"frame"}, "income": {"frame", "metal", "energy"},
                        "canceled": {"project", "spent"}, "lost": {"project", "spent"}}
        if kind in payload_keys and set(body) != payload_keys[kind]:
            failures.add("bad_construction_trace", "passive event payload does not match native schema", [path])
            valid = False
        entry = jobs.get((side, _s(event["job"])))
        if entry is None:
            failures.add("bad_construction_trace", "passive event has no matching owned job", [path])
            valid = False
            continue
        job = entry[1]
        if kind == "progress":
            spent = body.get("spent")
            if not _int(body.get("project"), 1) or not _num(body.get("progress")) or not 0 <= body["progress"] <= 1 \
                    or _s(body.get("project")) != _s(job.get("project")) \
                    or not isinstance(spent, dict) or set(spent) != {"metal", "energy"} \
                    or not all(_num(value) and value >= 0 for value in spent.values()):
                failures.add("bad_construction_trace", "passive progress project/value/spent mismatch", [path])
                valid = False
        if kind == "income" and (not _int(body.get("frame"), 1) or _s(body.get("frame")) != _s(job.get("frame"))
                or not all(_num(body.get(k)) and body[k] >= 0 for k in ("metal", "energy"))):
            failures.add("bad_construction_trace", "passive income frame/value mismatch", [path])
            valid = False
    for index, row in enumerate(trace["damage"]):
        if not isinstance(row, dict) or set(row) != {"tick", "target", "attacker", "amount", "remaining_health"} \
                or not _int(row["tick"], 0, horizon) or not _int(row["target"], 1) \
                or row["attacker"] is not None or not _num(row["amount"]) or row["amount"] <= 0 \
                or not _num(row["remaining_health"]) or row["remaining_health"] < 0:
            failures.add("bad_construction_trace", "invalid native target damage or invented shooter attribution",
                         [root + "/damage/%d" % index])
            valid = False
    return trace if valid else None


def _lifecycles(result, jobs, owner, horizon, failures, trace=None):
    """Per (side, job): first tick of each lifecycle kind plus placement identity."""
    life = {}
    events = result.get("events")
    if events is None:
        events = []
    if not isinstance(events, list):
        failures.add("bad_events", "result.events must be an array", ["result.json#/events"])
        return life
    rows = [("result.json#/events/%d" % i, event) for i, event in enumerate(events)]
    rows += [("result.json#/construction_trace/events/%d" % i, event) for i, event in enumerate((trace or {}).get("events", []))]
    for path, wrapper in rows:
        event = wrapper.get("event") if isinstance(wrapper, dict) else None
        side = wrapper.get("side") if isinstance(wrapper, dict) else None
        if not isinstance(event, dict) or side not in SIDES or not _int(side):
            failures.add("bad_event", "malformed lifecycle event", [path])
            continue
        key, tick = _s(event.get("job")), event.get("tick")
        if not _int(tick, 0, horizon):
            failures.add("tick_out_of_bounds", "event tick %r outside 0..%d" % (tick, horizon), [path])
            continue
        if (side, key) not in jobs:
            code = "forged_job_ownership" if key in owner else "unknown_job"
            failures.add(code, "event for job %s on side %s has no matching job record" % (key, side), [path])
            continue
        kind, body = _event_kind(event)
        if kind is None:
            failures.add("bad_event", "unrecognized event kind", [path])
            continue
        record = life.setdefault((side, key), {"ticks": {}, "events": {}, "placed": None})
        if kind not in record["ticks"] or tick < record["ticks"][kind]:
            record["ticks"][kind] = tick
            record["events"][kind] = path
        if kind == "placed":
            record["placed"] = {"project": _s(body.get("project")), "frame": _s(body.get("frame")), "tick": tick, "path": path}
    order = ("dispatched", "accepted", "ordered", "placed")
    for (side, key), record in life.items():
        ticks = record["ticks"]
        seen = [ticks[name] for name in order if name in ticks]
        end = [ticks[name] for name in TERMINAL if name in ticks]
        if seen != sorted(seen) or (end and "placed" in ticks and min(end) < ticks["placed"] and "canceled" not in ticks):
            failures.add("lifecycle_order", "job %s lifecycle ticks are out of order" % key, list(record["events"].values()))
        _, job, path = jobs[(side, key)]
        placed = record["placed"]
        if placed is not None:
            if job.get("frame") is not None and _s(job["frame"]) != placed["frame"] or (
                    job.get("project") is not None and placed["project"] is not None and _s(job["project"]) != placed["project"]):
                failures.add("job_record_mismatch", "job %s placed frame/project disagrees with its record" % key,
                             [path, placed["path"]])
        if "completed" in ticks and job.get("completed_tick") is not None and job["completed_tick"] != ticks["completed"]:
            failures.add("job_record_mismatch", "job %s completed tick disagrees with its event" % key,
                         [path, record["events"]["completed"]])
        if job.get("state") == "completed" and "completed" not in ticks:
            failures.add("job_record_mismatch", "job %s is completed without a completed event" % key, [path])
        if job.get("state") == "canceled" and "canceled" not in ticks:
            failures.add("job_record_mismatch", "job %s is canceled without a canceled event" % key, [path])
    return life


def _load_frames(replay, criteria, result, horizon, failures):
    """Validate and index replay frames. Returns a list of per-frame dicts, or None when absent/unusable."""
    side = criteria["pressured_side"]
    if replay.get("schema_version") != 1 or not isinstance(replay.get("frames"), list):
        failures.add("replay_unsupported", "replay.json is not a supported frame trace", ["replay.json"])
        return None
    for key in ("name", "seed"):
        if key in result and key in replay and str(result[key]) != str(replay[key]):
            failures.add(key + "_mismatch", "result and replay disagree on " + key, ["result.json#/" + key, "replay.json#/" + key])
    if replay.get("final_tick") is not None and replay["final_tick"] != result.get("ticks"):
        failures.add("horizon_mismatch", "replay final_tick %r != result ticks %r" % (replay["final_tick"], result.get("ticks")),
                     ["replay.json#/final_tick"])
    frames, previous = [], -1
    for index, frame in enumerate(replay["frames"]):
        path = "replay.json#/frames/%d" % index
        tick = frame.get("tick") if isinstance(frame, dict) else None
        if not _int(tick, 0, horizon) or tick <= previous:
            failures.add("tick_out_of_bounds", "frame tick %r is outside the horizon or not increasing" % (tick,), [path])
            continue
        previous = tick
        actors = {a.get("side"): a for a in frame.get("actors", []) if isinstance(a, dict)}
        referee = (frame.get("referee") or {}).get("units")
        entry = {"tick": tick, "index": index, "path": path, "own": {}, "contacts": [], "enemies": {}, "own_referee": {}}
        own = actors.get(side)
        if own is not None:
            for unit in own.get("units", []):
                if isinstance(unit, dict) and unit.get("id") is not None:
                    entry["own"][_s(unit["id"])] = unit
            entry["contacts"] = [c for c in own.get("contacts", []) if isinstance(c, dict)]
        if isinstance(referee, list):
            for unit in referee:
                if not isinstance(unit, dict) or unit.get("id") is None:
                    continue
                if unit.get("side") == side:
                    entry["own_referee"][_s(unit["id"])] = unit
                elif unit.get("side") in SIDES:
                    entry["enemies"][_s(unit["id"])] = unit
        entry["has_referee"] = isinstance(referee, list)
        entry["has_actor"] = own is not None
        frames.append(entry)
    return frames


def _shots(unit):
    value = unit.get("shots_fired")
    if isinstance(value, list) and all(_int(v, 0) for v in value):
        return sum(value)
    return value if _int(value, 0) else None


def _covers(frames, low, high, gap):
    """True when sampled frames leave no hole longer than gap across [low, high]."""
    if not frames or low > high:
        return False
    ticks = [f["tick"] for f in frames]
    inside = [t for t in ticks if low <= t <= high]
    before = [t for t in ticks if t <= low]
    after = [t for t in ticks if t >= high]
    if not before or not after:
        return False
    points = sorted(set([max(before)] + inside + [min(after)]))
    return all(b - a <= gap for a, b in zip(points, points[1:]))


# --------------------------------------------------------------------------- analysis

def _builder_state(frames, builder_id, result_side):
    for frame in reversed(frames or []):
        unit = frame["own"].get(builder_id)
        if unit is not None and _num(unit.get("health")):
            return {"alive": unit["health"] > 0, "health": unit["health"], "max_health": unit.get("max_health"),
                    "source": frame["path"]}
    for index, unit in enumerate(result_side.get("units") or []):
        if isinstance(unit, dict) and _s(unit.get("unit")) == builder_id and _num(unit.get("health")):
            return {"alive": unit["health"] > 0, "health": unit["health"], "max_health": unit.get("max_health"),
                    "source": "result.json final units[%d]" % index}
    return None


def _definition_of(builder_id, frames, result_side):
    for frame in frames or []:
        unit = frame["own"].get(builder_id) or frame["own_referee"].get(builder_id)
        if unit is not None and unit.get("definition"):
            return unit["definition"]
    for unit in result_side.get("units") or []:
        if isinstance(unit, dict) and _s(unit.get("unit")) == builder_id:
            return unit.get("definition")
    return None


def _select_target(criteria, side, jobs, frames, result_side, life, failures):
    wanted = criteria["target"]
    candidates = []
    for (number, key), (index, job, path) in sorted(jobs.items(), key=lambda kv: (kv[0][0], str(kv[0][1]))):
        if number != side:
            continue
        if "job" in wanted:
            if key == str(wanted["job"]):
                candidates.append((key, index, job, path))
            continue
        builder_definition = _definition_of(_s(job.get("builder")), frames, result_side)
        if job.get("definition") == wanted["definition"] and (
                "builder_definition" not in wanted or builder_definition == wanted["builder_definition"]):
            candidates.append((key, index, job, path))
    if "job" in wanted and not candidates:
        for (number, key), (index, job, path) in jobs.items():
            if key == str(wanted["job"]) and number != side:
                failures.add("forged_job_ownership", "declared target job %s belongs to side %d, not the pressured side" % (key, number), [path])
                return None, []
        failures.add("unknown_job", "declared target job %s is not recorded" % wanted["job"], ["result.json#/sides"])
        return None, []
    candidates.sort(key=lambda c: ((life.get((side, c[0])) or {}).get("placed") or {}).get("tick", 10 ** 9))
    return candidates, [c[0] for c in candidates]


def analyze_run(run, criteria, *, expected_criteria_sha256=None):
    """Return a JSON-serializable evidence report. Raises ValueError only for malformed criteria."""
    criteria = validate_criteria(criteria)
    run = Path(run).resolve()
    failures = _Failures()
    digest = criteria_sha256(criteria)
    if expected_criteria_sha256 is not None and expected_criteria_sha256 != digest:
        failures.add("criteria_hash_mismatch", "criteria sha256 %s != pinned %s" % (digest[:16], expected_criteria_sha256[:16]))
    report = {"schema_version": SCHEMA_VERSION, "kind": KIND, "native_calls": 0,
              "criteria": {"id": criteria["id"], "arm": criteria["arm"], "sha256": digest, "declared": criteria},
              "run": {"path": str(run)}}
    files, receipts = _load_inputs(run, criteria["expected_inputs"], failures) if run.is_dir() else ({}, {})
    if not run.is_dir():
        failures.add("missing_run", "run directory does not exist", [str(run)])
    report["run"]["inputs"] = receipts
    result = files.get("result")
    if result is None:
        if run.is_dir():
            failures.add("missing_result", "result.json is required", ["result.json"])
        return _finish(report, failures, {}, None, None, None)
    horizon, by_side = _result_core(result, criteria, failures)
    report["run"].update(horizon_tick=horizon, name=result.get("name"), seed=result.get("seed"),
                         compact="derived-provenance" in files)
    side = criteria["pressured_side"]
    jobs, owner = _index_jobs(by_side, failures)
    trace = _construction_trace(result, jobs, horizon, failures)
    life = _lifecycles(result, jobs, owner, horizon, failures, trace)
    for index, wrapper in enumerate((trace or {}).get("events", [])):
        event = wrapper["event"]
        kind, _ = _event_kind(event)
        record = life.get((wrapper["side"], _s(event["job"])), {})
        placed_tick = (record.get("placed") or {}).get("tick")
        end = [tick for name, tick in record.get("ticks", {}).items() if name in TERMINAL]
        if kind == "progress" and (placed_tick is None or event["tick"] < placed_tick or end and event["tick"] > min(end)):
            failures.add("bad_construction_trace", "passive progress outside placed project lifetime",
                         ["result.json#/construction_trace/events/%d" % index])
    frames = None
    if "replay" in files:
        frames = _load_frames(files["replay"], criteria, result, horizon, failures)
    elif criteria["require_replay"]:
        failures.add("missing_trace", "criteria require replay.json frames but none was provided", ["replay.json"])
    report["observability"] = {"replay_frames": len(frames) if frames else 0,
                               "construction_trace": trace is not None,
                               "construction_trace_truncated": trace["truncated"] if trace else None,
                               "per_tick_shots": bool(frames and any(f["has_referee"] for f in frames)),
                               "legal_contacts": bool(frames and any(f["has_actor"] for f in frames)),
                               "note": "Without replay frames shots, hits and contact visibility are not_observed; aggregate referee damage never becomes per-tick evidence."}
    side_index, result_side = by_side.get(side, (None, {}))
    candidates, ids = _select_target(criteria, side, jobs, frames, result_side, life, failures) if side in by_side else (None, [])
    context = dict(criteria=criteria, side=side, side_index=side_index, result=result, result_side=result_side,
                   frames=frames, horizon=horizon, life=life, failures=failures, jobs=jobs, trace=trace)
    chosen = _choose(context, candidates or [])
    report["target_candidates"] = ids
    return _finish(report, failures, context, chosen, frames, result)


def _end_tick(job, life_record, horizon):
    ticks = (life_record or {}).get("ticks", {})
    ends = [ticks[name] for name in TERMINAL if name in ticks]
    if job.get("completed_tick") is not None and _int(job["completed_tick"], 0, horizon):
        ends.append(job["completed_tick"])
    return (min(ends) if ends else None)


def _envelope_ticks(context, builder_id, site, placed_tick):
    """Referee-side envelope timeline (offline only): list of dict per frame with in-envelope armed enemies."""
    frames, margin = context["frames"], context["criteria"]["envelope_margin"]
    rows = []
    for frame in frames:
        builder = frame["own"].get(builder_id) or frame["own_referee"].get(builder_id)
        anchors = [p for p in (_point((builder or {}).get("position")), site) if p is not None]
        inside = []
        for enemy_id, enemy in frame["enemies"].items():
            position, reach = _point(enemy.get("position")), enemy.get("range")
            if position is None or not _num(reach) or reach <= 0 or not _num(enemy.get("health", 1)) or enemy.get("health", 1) <= 0:
                continue
            if any(_dist(position, anchor) <= reach + margin for anchor in anchors):
                inside.append(enemy_id)
        rows.append({"tick": frame["tick"], "inside": inside})
    return rows


def _fire_and_hits(context, builder_id, frame_id, envelope):
    frames, window = context["frames"], context["criteria"]["hit_attribution_window_ticks"]
    fire, hits = [], []
    previous_totals, inside_before = {}, {}
    for k, frame in enumerate(frames):
        totals = {}
        for enemy_id, enemy in frame["enemies"].items():
            total = _shots(enemy)
            if total is None:
                continue
            totals[enemy_id] = total
            if enemy_id in previous_totals:
                if total < previous_totals[enemy_id]:
                    context["failures"].add("shots_counter_regressed", "enemy %s shots_fired decreased" % enemy_id, [frame["path"]])
                elif total > previous_totals[enemy_id]:
                    near = enemy_id in envelope[k]["inside"] or (k > 0 and enemy_id in envelope[k - 1]["inside"])
                    if near:
                        fire.append({"tick": frame["tick"], "enemy": enemy_id, "definition": enemy.get("definition"),
                                     "shots": total - previous_totals[enemy_id], "path": frame["path"]})
        previous_totals = totals
        if k == 0:
            continue
        before = frames[k - 1]
        drops = []
        a, b = before["own"].get(builder_id), frame["own"].get(builder_id)
        if a and b and _num(a.get("health")) and _num(b.get("health")) and b["health"] < a["health"] - HEALTH_EPSILON:
            drops.append(("builder", a["health"] - b["health"]))
        a, b = before["own"].get(frame_id), frame["own"].get(frame_id)
        if frame_id and a and b and a.get("active") is False and b.get("active") is False \
                and _num(a.get("health")) and _num(b.get("health")) and b["health"] < a["health"] - HEALTH_EPSILON:
            drops.append(("frame", a["health"] - b["health"]))
        for kind, amount in drops:
            recent = [f for f in fire if frame["tick"] - window <= f["tick"] <= frame["tick"]]
            if recent:
                hits.append({"tick": frame["tick"], "kind": kind, "health_lost": amount,
                             "enemy_fire": [r["enemy"] for r in recent], "path": frame["path"]})
    return fire, hits


def _choose(context, candidates):
    """Pick the candidate job; evidence-defined selection prefers the first one whose pressure arrives after its start."""
    if not candidates:
        return None
    scored = [(_analyze_target(context, cand), cand) for cand in candidates]
    for analysis, _ in scored:
        if analysis["pressure_after_start"]["status"] == "met":
            return analysis
    return scored[0][0]


def _row(status, detail, values=None, evidence=()):
    return {"status": status, "detail": detail, "values": values or {}, "evidence": list(evidence)}


def _analyze_target(context, candidate):
    key, job_index, job, job_path = candidate
    criteria, side, horizon, frames = context["criteria"], context["side"], context["horizon"], context["frames"]
    life_record = context["life"].get((side, key)) or {"ticks": {}, "events": {}, "placed": None}
    failures, result_side, side_index = context["failures"], context["result_side"], context["side_index"]
    placed = life_record["placed"]
    builder_id, frame_id = _s(job.get("builder")), _s(job.get("frame"))
    site = _point(job.get("requested_position"))
    placed_tick = placed["tick"] if placed else None
    end_tick = _end_tick(job, life_record, horizon)
    censored = job.get("censored") is True or job.get("state") not in TERMINAL or end_tick is None
    window_end = horizon if end_tick is None else end_tick
    rows_all = result_side.get("construction_risk") or []
    risk = []
    for index, row in enumerate(rows_all):
        if isinstance(row, dict) and _s(row.get("job")) == key:
            risk.append((index, row, "result.json#/sides/%d/construction_risk/%d" % (side_index, index)))
    # Risk rows referring to this job must agree with the job record and tick bounds.
    for index, row in enumerate(rows_all):
        if not isinstance(row, dict):
            continue
        path = "result.json#/sides/%d/construction_risk/%d" % (side_index, index)
        row_key = _s(row.get("job"))
        if (context["side"], row_key) not in context["jobs"]:
            code = "forged_job_ownership" if any(k[1] == row_key for k in context["jobs"]) else "unknown_job"
            failures.add(code, "risk row names job %s that the pressured side does not own" % row_key, [path])
        elif _s(row.get("builder")) != _s(context["jobs"][(side, row_key)][1].get("builder")):
            failures.add("job_builder_mismatch", "risk row builder %s != job %s builder" % (row.get("builder"), row_key), [path])
        if not _int(row.get("tick"), 0, horizon):
            failures.add("tick_out_of_bounds", "risk row tick %r outside the horizon" % (row.get("tick"),), [path])
        elif row_key == key and placed_tick is not None and row["tick"] < placed_tick:
            failures.add("risk_before_placement", "risk row for job %s precedes its placement" % key,
                         [path, placed["path"]])
    if criteria["arm"] == "risk_off" and rows_all:
        failures.add("arm_mismatch", "risk_off arm carries construction_risk rows", ["result.json#/sides/%d/construction_risk" % side_index])
    # Frame ownership (forged frame ids).
    if frames and frame_id is not None and placed is not None:
        present = [f for f in frames if frame_id in f["own"]]
        elsewhere = [f for f in frames if frame_id in f["enemies"]]
        if not present:
            failures.add("frame_not_owned", "job frame %s never appears among the pressured side's units%s"
                         % (frame_id, " (it appears as an enemy unit)" if elsewhere else ""), [job_path])
        else:
            first = present[0]["tick"]
            if first < placed_tick - 1:
                failures.add("frame_not_owned", "frame %s exists before the job's placement tick" % frame_id,
                             [present[0]["path"], placed["path"]])
    # Legal-contact integrity: identity must be backed by earlier line of sight and match the referee.
    if frames:
        seen_los, defs = set(), {}
        for frame in frames:
            for enemy_id, enemy in frame["enemies"].items():
                defs[enemy_id] = enemy.get("definition")
            for contact in frame["contacts"]:
                cid = _s(contact.get("id"))
                if contact.get("visibility") == "line_of_sight":
                    seen_los.add(cid)
                if contact.get("identity") is not None:
                    if cid not in seen_los:
                        failures.add("identity_without_los", "contact %s carries an identity with no earlier line of sight" % cid, [frame["path"]])
                    elif cid in defs and defs[cid] != contact["identity"]:
                        failures.add("identity_mismatch", "contact %s identity %r != referee %r" % (cid, contact["identity"], defs[cid]), [frame["path"]])
    analysis = {"key": key, "job": job, "job_path": job_path, "life": life_record, "placed": placed,
                "placed_tick": placed_tick, "end_tick": end_tick, "window_end": window_end, "censored": censored,
                "builder_id": builder_id, "frame_id": frame_id, "site": site, "risk": risk}
    conditions = {}
    conditions["target_selection"] = _target_selection(context, analysis)
    envelope = None
    if frames and any(f["has_referee"] for f in frames) and placed_tick is not None:
        envelope = _envelope_ticks(context, builder_id, site, placed_tick)
    analysis["envelope"] = envelope
    progress = _progress(context, analysis)
    analysis["progress"] = progress
    fire, hits = _fire_and_hits(context, builder_id, frame_id, envelope) if envelope else ([], [])
    if context["trace"] is not None:
        # Native rows are target-only. Never attach nearby enemy shots as the cause.
        hits = [{"tick": row["tick"], "kind": "builder" if _s(row["target"]) == builder_id else "frame",
                 "health_lost": row["amount"], "attacker": None, "enemy_fire": [], "source": "native_target_damage",
                 "path": "result.json#/construction_trace/damage/%d" % i}
                for i, row in enumerate(context["trace"]["damage"]) if _s(row["target"]) in (builder_id, frame_id)]
    analysis["fire"], analysis["hits"] = fire, hits
    conditions["owned_progressing_project"] = _owned_progress(context, analysis)
    conditions["pressure_after_start"] = _pressure_after_start(context, analysis)
    analysis["pressure_after_start"] = conditions["pressure_after_start"]
    conditions["threat_identity"] = _threat_identity(context, analysis)
    conditions["hit_or_fire_evidence"] = _hit_or_fire(context, analysis)
    conditions["outcome"] = _outcome(context, analysis)
    conditions["authority_defects"] = _authority(context, analysis)
    conditions["lease_integrity"] = _lease(context, analysis)
    analysis["conditions"] = conditions
    return analysis


def _target_selection(context, a):
    job, side = a["job"], context["side"]
    if a["placed"] is None:
        return _row("not_observed" if context["trace"] and context["trace"]["truncated"] else "not_met",
                    "target job %s has no placed event evidence" % a["key"], {"job": a["key"]}, [a["job_path"]])
    return _row("met", "target job %s (%s by builder %s) was placed at tick %d" % (a["key"], job.get("definition"), a["builder_id"], a["placed_tick"]),
                {"job": a["key"], "definition": job.get("definition"), "builder": a["builder_id"], "frame": a["frame_id"],
                 "placed_tick": a["placed_tick"], "side": side}, [a["job_path"], a["placed"]["path"]])


def _progress(context, a):
    samples = []
    direct, income = [], []
    for index, wrapper in enumerate((context["trace"] or {}).get("events", [])):
        event = wrapper["event"]
        kind, body = _event_kind(event)
        if wrapper["side"] == context["side"] and _s(event["job"]) == a["key"] and kind == "income" \
                and (body["metal"] > 0 or body["energy"] > 0):
            income.append({"tick": event["tick"], "source": "passive_income",
                           "path": "result.json#/construction_trace/events/%d" % index})
        if wrapper["side"] == context["side"] and _s(event["job"]) == a["key"] and kind == "progress" \
                and body["progress"] > 0 and a["placed_tick"] is not None \
                and a["placed_tick"] <= event["tick"] <= a["window_end"]:
            direct.append({"tick": event["tick"], "value": body["progress"], "source": "passive_progress",
                           "path": "result.json#/construction_trace/events/%d" % index})
    for index, row, path in a["risk"]:
        if _num(row.get("progress")) and _int(row.get("tick"), 0):
            samples.append({"tick": row["tick"], "value": row["progress"], "source": "risk_row", "path": path})
    for s_index, sample in enumerate(context["result"].get("samples") or []):
        if not isinstance(sample, dict) or not _int(sample.get("tick"), 0, context["horizon"]):
            continue
        for side in sample.get("sides") or []:
            if isinstance(side, dict) and side.get("side") == context["side"]:
                for job in side.get("jobs") or []:
                    if isinstance(job, dict) and _s(job.get("job")) == a["key"] and _num(job.get("progress")):
                        samples.append({"tick": sample["tick"], "value": job["progress"], "source": "result_sample",
                                        "path": "result.json#/samples/%d" % s_index})
    for frame in context["frames"] or []:
        unit = frame["own"].get(a["frame_id"]) if a["frame_id"] else None
        if unit is not None and unit.get("active") is False and _num(unit.get("health")):
            samples.append({"tick": frame["tick"], "value": unit["health"], "source": "frame_health", "path": frame["path"]})
    rises = []
    for source in ("risk_row", "result_sample", "frame_health"):
        ordered = sorted((s for s in samples if s["source"] == source), key=lambda s: s["tick"])
        for before, after in zip(ordered, ordered[1:]):
            if after["tick"] > before["tick"] and after["value"] > before["value"] + 1e-9:
                rises.append(after)
                break
    rises += direct
    first = min(rises, key=lambda s: s["tick"]) if rises else None
    return {"samples": len(samples) + len(direct), "first_progress": first,
            "first_income": min(income, key=lambda row: row["tick"]) if income else None}


def _owned_progress(context, a):
    p = a["progress"]["first_progress"]
    if a["placed"] is None:
        return _row("not_observed" if context["trace"] and context["trace"]["truncated"] else "not_met",
                    "no owned placed project evidence for target job %s" % a["key"], evidence=[a["job_path"]])
    if p is None:
        if context["trace"] and context["trace"]["truncated"]:
            return _row("not_observed", "passive trace truncated; absent progress is unavailable evidence")
        if a["progress"]["samples"] < 2:
            return _row("not_observed", "fewer than two progress samples are available; progress cannot be shown or refuted",
                        {"progress_samples": a["progress"]["samples"]}, [a["job_path"]])
        return _row("not_met", "progress samples exist but never strictly increase", {"progress_samples": a["progress"]["samples"]}, [a["job_path"]])
    return _row("met", "owned project placed at tick %d with progress first observed rising at tick %d (%s)"
                % (a["placed_tick"], p["tick"], p["source"]),
                {"placed_tick": a["placed_tick"], "first_progress_tick": p["tick"], "source": p["source"]},
                [a["placed"]["path"], p["path"]])


def _pressure_after_start(context, a):
    envelope, criteria = a["envelope"], context["criteria"]
    frames = context["frames"]
    if envelope is None:
        return _row("not_observed", "no referee frame trace; envelope arrival time cannot be established "
                    "(a risk decision tick is only an upper bound)", evidence=[a["job_path"]])
    if a["placed_tick"] is None:
        return _row("not_met", "no placed project to be pressured", evidence=[a["job_path"]])
    gap = criteria["max_frame_gap_ticks"]
    first_any = next((r for r in envelope if r["inside"]), None)
    pre_fire = [f for f in a["fire"] if f["tick"] < a["placed_tick"]]
    pre_hit = [h for h in a["hits"] if h["tick"] < a["placed_tick"]]
    values = {"placed_tick": a["placed_tick"], "first_envelope_tick": first_any["tick"] if first_any else None,
              "pre_placement_fire": len(pre_fire), "pre_placement_hits": len(pre_hit)}
    if pre_fire or pre_hit:
        ev = [(pre_fire or pre_hit)[0]["path"], a["placed"]["path"]]
        return _row("not_met", "enemy fire or hits reached the builder/site envelope before the project was placed "
                    "(hit_before_placement); this is not pressure on an already progressing project", values, ev)
    if first_any is not None and first_any["tick"] <= a["placed_tick"]:
        return _row("not_met", "an armed enemy envelope already covered the builder/site at tick %d, at or before placement %d"
                    % (first_any["tick"], a["placed_tick"]), values, [frames[envelope.index(first_any)]["path"], a["placed"]["path"]])
    progress = a["progress"]["first_progress"]
    if first_any is None or first_any["tick"] > a["window_end"]:
        covered = _covers(frames, a["placed_tick"], a["window_end"], gap)
        if covered:
            return _row("not_met", "no armed enemy envelope reached the builder/site during the project window", values)
        return _row("not_observed", "no envelope seen, but frame coverage of the project window has gaps above %d ticks" % gap, values)
    values["first_progress_tick"] = progress["tick"] if progress else None
    if progress is None:
        return _row("not_observed", "pressure arrived, but progress before it cannot be established", values,
                    [frames[envelope.index(first_any)]["path"]])
    if progress["tick"] >= first_any["tick"]:
        return _row("not_met", "pressure (tick %d) arrived before progress was first observed (tick %d)"
                    % (first_any["tick"], progress["tick"]), values, [frames[envelope.index(first_any)]["path"], progress["path"]])
    window = criteria.get("pressure_window_ticks")
    if window is not None and not window[0] <= first_any["tick"] <= window[1]:
        return _row("not_met", "pressure arrival tick %d is outside the declared window %s" % (first_any["tick"], window), values,
                    [frames[envelope.index(first_any)]["path"]])
    return _row("met", "armed enemy envelope first covered the builder/site at tick %d, after placement %d and observed progress %d"
                % (first_any["tick"], a["placed_tick"], progress["tick"]), values,
                [a["placed"]["path"], progress["path"], frames[envelope.index(first_any)]["path"]])


def _current_contacts(frame):
    return [c for c in frame["contacts"] if c.get("visibility") in ("line_of_sight", "radar")]


def _threat_classes(context, a, tick):
    """Classify current legal contacts near the project at the last frame at or before tick."""
    frames, margin = context["frames"], context["criteria"]["envelope_margin"]
    frame = None
    for candidate in frames:
        if candidate["tick"] <= tick:
            frame = candidate
    if frame is None:
        return None
    builder = frame["own"].get(a["builder_id"])
    anchors = [p for p in (_point((builder or {}).get("position")), a["site"]) if p is not None]
    ranges = {}
    for f in frames:
        for enemy_id, enemy in f["enemies"].items():
            if _num(enemy.get("range")):
                ranges[enemy_id] = enemy["range"]
    found = {"identified_los": [], "identified_radar_memory": [], "anonymous_radar": [], "frame": frame["path"]}
    for contact in _current_contacts(frame):
        cid, position = _s(contact.get("id")), _point(contact.get("position"))
        reach = ranges.get(cid)
        if contact.get("identity") is None:
            reach = max(reach or 0, context["criteria"].get("anonymous_range", 0)) or None
        if position is None or reach is None or reach <= 0:
            continue
        error = contact.get("position_error") if _num(contact.get("position_error")) else 0
        if not any(_dist(position, anchor) <= reach + error + margin for anchor in anchors):
            continue
        if contact.get("identity") is None:
            found["anonymous_radar"].append(cid)
        elif contact.get("visibility") == "line_of_sight":
            found["identified_los"].append(cid)
        else:
            found["identified_radar_memory"].append(cid)
    return found


def _threat_identity(context, a):
    wanted = context["criteria"]["required_threat_identity"]
    if wanted == "none":
        return _row("not_applicable", "criteria declare no threat identity requirement")
    frames = context["frames"]
    if not frames or not any(f["has_actor"] for f in frames) or not any(f["has_referee"] for f in frames):
        claims = sorted({bool(r.get("uncertain")) for _, r, _ in a["risk"] if _num(r.get("continue_damage_fraction"))})
        return _row("not_observed", "no legal contact trace; risk-row uncertainty alone cannot show who was visible",
                    {"risk_row_uncertain_claims": claims}, [p for _, _, p in a["risk"]][:3])
    engaged = [(i, r, p) for i, r, p in a["risk"] if _num(r.get("continue_damage_fraction")) and r["continue_damage_fraction"] > 0]
    points = []
    if context["criteria"]["arm"] == "risk_on":
        points = [(r["tick"], r.get("uncertain"), p) for _, r, p in engaged if _int(r.get("tick"), 0)]
    else:
        probe = a["end_tick"] if a["job"].get("state") == "canceled" and a["end_tick"] is not None else None
        if probe is None and a["pressure_after_start"]["values"].get("first_envelope_tick") is not None:
            probe = a["pressure_after_start"]["values"]["first_envelope_tick"]
        if probe is not None:
            points = [(probe, None, a["job_path"])]
    if not points:
        return _row("not_met" if context["criteria"]["arm"] == "risk_on" else "not_observed",
                    "no engaged decision point to classify" if context["criteria"]["arm"] == "risk_on"
                    else "no cancel or envelope tick to classify", {"engaged_rows": len(engaged)}, [a["job_path"]])
    classes, contradictions, evidence = [], [], []
    for tick, uncertain, path in points:
        found = _threat_classes(context, a, tick)
        if found is None:
            continue
        identified = found["identified_los"] + found["identified_radar_memory"]
        anonymous = found["anonymous_radar"]
        classes.append({"tick": tick, "identified": len(identified), "identified_los": len(found["identified_los"]),
                        "anonymous": len(anonymous), "risk_row_uncertain": uncertain})
        evidence += [path, found["frame"]]
        if uncertain is False and (anonymous or not identified):
            contradictions.append("tick %d: row says identified but contacts show %d identified, %d anonymous" % (tick, len(identified), len(anonymous)))
        if uncertain is True and not anonymous:
            contradictions.append("tick %d: row says anonymous but no anonymous in-envelope contact exists" % tick)
    values = {"decision_points": classes, "contradictions": contradictions}
    if contradictions:
        return _row("not_met", "risk record's identity claim is unsupported by the legal contact trace: " + "; ".join(contradictions), values, evidence)
    if not classes:
        return _row("not_observed", "no frame precedes the decision point", values)
    has_identified = any(c["identified"] for c in classes)
    has_anonymous = any(c["anonymous"] for c in classes)
    if not has_identified and not has_anonymous:
        return _row("not_met", "no current legal contact (line of sight or radar) was in the project envelope at any decision point", values, evidence)
    if wanted == "identified":
        status = "met" if has_identified and any(c["identified"] and not c["anonymous"] for c in classes) else "not_met"
        return _row(status, "identified threat in envelope at decision" if status == "met"
                    else "threat in envelope was anonymous at every decision point", values, evidence)
    if wanted == "anonymous":
        return _row("met" if has_anonymous else "not_met", "anonymous threat in envelope at decision" if has_anonymous
                    else "every in-envelope threat was identified", values, evidence)
    return _row("met", "a current legal threat contact was in envelope at decision", values, evidence)


def _hit_or_fire(context, a):
    wanted = context["criteria"]["require_hit_evidence"]
    if wanted == "none":
        return _row("not_applicable", "criteria declare no hit/fire requirement")
    fire = [f for f in a["fire"] if a["placed_tick"] is not None and f["tick"] >= a["placed_tick"] and f["tick"] <= a["window_end"]]
    hits = [h for h in a["hits"] if a["placed_tick"] is not None and h["tick"] >= a["placed_tick"] and h["tick"] <= a["window_end"]]
    values = {"fire_events": len(fire), "hit_events": len(hits), "first_fire": fire[0] if fire else None,
              "first_hit": hits[0] if hits else None, "attribution": "unattributed: shots_fired counters carry no target; a hit is a health drop on the builder or frame with enemy fire in the preceding window"}
    if context["trace"] is not None:
        values["attribution"] = "native target health reduction only; attacker unavailable; no causal shooter inference"
        if hits and wanted == "hit":
            return _row("met", "native combat damage on the builder/project in its window; shooter unavailable", values, [hits[0]["path"]])
        if wanted == "fire" and fire:
            return _row("met", "recorded fire counters; no causal attribution to native target damage", values, [fire[0]["path"]])
        if wanted == "fire" and hits:
            return _row("not_observed", "target damage has no shooter or shot attribution; it cannot invent fire evidence", values)
        if context["trace"]["truncated"]:
            return _row("not_observed", "passive trace truncated; absent target damage is unavailable evidence", values)
        if wanted == "hit":
            return _row("not_met", "complete passive native damage trace records no builder/project hit in its window", values)
    frames = context["frames"]
    if a["envelope"] is None:
        # Result-only fallback: builder/frame health drops on consecutive risk rows. Never shots.
        drops = []
        rows = sorted(a["risk"], key=lambda item: item[1].get("tick", 0))
        for (_, r0, _), (_, r1, p1) in zip(rows, rows[1:]):
            for field in ("builder_health", "frame_health"):
                if _num(r0.get(field)) and _num(r1.get(field)) and r1[field] < r0[field] - HEALTH_EPSILON:
                    drops.append({"tick": r1["tick"], "field": field, "path": p1})
        values["risk_row_health_drops"] = drops[:20]
        if wanted == "hit" and drops:
            return _row("met", "health drop recorded between risk rows (no per-tick shot evidence; unattributed)", values, [d["path"] for d in drops[:3]])
        return _row("not_observed", "no referee frames; shots cannot be observed and compact evidence does not invent per-tick fire", values)
    evidence = [(hits or fire)[0]["path"]] if (hits or fire) else []
    if (wanted == "hit" and hits) or (wanted == "fire" and (fire or hits)):
        return _row("met", "%d fire event(s), %d hit(s) after placement in the project window" % (len(fire), len(hits)), values, evidence)
    gap = context["criteria"]["max_frame_gap_ticks"]
    if a["placed_tick"] is not None and _covers(frames, a["placed_tick"], a["window_end"], gap):
        return _row("not_met", "frames cover the project window and show no qualifying %s" % wanted, values)
    return _row("not_observed", "no qualifying %s found, but frame coverage of the window has gaps above %d ticks" % (wanted, gap), values)


def _risk_actions(a):
    return [(i, r, p) for i, r, p in a["risk"] if isinstance(r.get("action"), str)]


def _economic_abort(context, a):
    for index, row in enumerate(context["result_side"].get("economic_decisions") or []):
        if isinstance(row, dict) and _s(row.get("job")) == a["key"] and str(row.get("decision", "")).startswith("aborted"):
            return "result.json#/sides/%d/economic_decisions/%d" % (context["side_index"], index)
    return None


def _outcome(context, a):
    wanted, job = context["criteria"]["expected_outcome"], a["job"]
    state = job.get("state")
    builder = _builder_state(context["frames"], a["builder_id"], context["result_side"])
    values = {"state": state, "end_tick": a["end_tick"], "censored": a["censored"],
              "builder_final": builder, "horizon": context["horizon"]}
    if wanted == "none":
        return _row("not_applicable", "criteria declare no outcome requirement", values)
    if a["censored"]:
        return _row("not_observed", "run ended with the job %r unfinished at the horizon (censored); neither completion nor abort is established" % state,
                    values, [a["job_path"]])
    if wanted == "any_terminal":
        return _row("met", "job reached terminal state %s" % state, values, [a["job_path"]])
    actions = _risk_actions(a)
    if wanted == "completed":
        continues = [(i, r, p) for i, r, p in actions if r["action"].startswith("Continue") and _num(r.get("continue_damage_fraction")) and r["continue_damage_fraction"] > 0]
        values["engaged_continue_rows"] = len(continues)
        if state != "completed":
            return _row("not_met", "job ended %s, not completed" % state, values, [a["job_path"]])
        if context["criteria"]["arm"] == "risk_on" and not continues:
            return _row("not_met", "completed, but no engaged Continue decision was recorded for this job", values, [a["job_path"]])
        fraction = context["criteria"].get("min_builder_health_fraction")
        if fraction is not None:
            if builder is None or not _num(builder.get("max_health")) or builder["max_health"] <= 0:
                return _row("not_observed", "builder final health is not recorded", values, [a["job_path"]])
            values["builder_health_fraction"] = builder["health"] / builder["max_health"]
            if values["builder_health_fraction"] < fraction:
                return _row("not_met", "completed but builder health fraction %.3f is below the reserve %.3f"
                            % (values["builder_health_fraction"], fraction), values, [builder["source"]])
        return _row("met", "job completed after an engaged Continue decision with the builder above reserve", values,
                    [a["job_path"]] + [p for _, _, p in continues[:2]])
    # clean_abort
    cause = None
    if context["criteria"]["arm"] == "risk_on":
        for _, r, p in actions:
            if r["action"].lower().startswith("withdraw") and r.get("tick", 0) <= (a["end_tick"] or 0):
                cause = p
    else:
        cause = _economic_abort(context, a)
    values["abort_record"] = cause
    if state != "canceled":
        return _row("not_met", "job ended %s, not canceled" % state, values, [a["job_path"]])
    if builder is None:
        return _row("not_observed", "builder survival is not recorded; clean abort cannot be confirmed", values, [a["job_path"]])
    if not builder["alive"]:
        return _row("not_met", "builder was lost: this is a fragile-builder loss, not a clean abort", values, [builder["source"]])
    if cause is None:
        return _row("not_met", "canceled without a recorded abort/withdraw decision", values, [a["job_path"]])
    return _row("met", "job canceled through a recorded abort/withdraw decision and the builder survived", values, [a["job_path"], cause])


def _authority(context, a):
    result, side = context["result"], context["result_side"]
    bad, missing, evidence = [], [], []
    if not _int(result.get("rejected_actions"), 0):
        missing.append("rejected_actions")
    elif result["rejected_actions"] != 0:
        bad.append("rejected_actions=%d" % result["rejected_actions"])
        evidence.append("result.json#/rejected_actions")
    for number in SIDES:
        record = (context["result"].get("sides") or [])
        record = next((s for s in record if isinstance(s, dict) and s.get("side") == number), None)
        for field in ("rejected", "unresolved"):
            value = (record or {}).get(field)
            if not _int(value, 0):
                missing.append("side %d %s" % (number, field))
            elif value != 0:
                bad.append("side %d %s=%d" % (number, field, value))
    if a["job"].get("state") in ("rejected", "unresolved"):
        bad.append("target job state %s" % a["job"]["state"])
        evidence.append(a["job_path"])
    for _, row, path in a["risk"]:
        if row.get("action") == "withdraw: missing current owned project":
            bad.append("target job lost its current owned project (tick %s)" % row.get("tick"))
            evidence.append(path)
    values = {"defects": bad, "unrecorded": missing}
    if bad:
        return _row("not_met", "authority/rejection/lease defects: " + "; ".join(bad), values, evidence)
    if missing:
        return _row("not_observed", "defect counters absent: " + ", ".join(missing), values)
    return _row("met", "zero rejected actions, rejections, unresolved jobs or missing-project withdrawals", values,
                ["result.json#/rejected_actions", "result.json#/sides/%d/rejected" % context["side_index"],
                 "result.json#/sides/%d/unresolved" % context["side_index"]])


def _lease(context, a):
    rows = [(i, r, p) for i, r, p in a["risk"] if isinstance(r.get("action"), str) and r["action"].startswith("Continue")
            and _num(r.get("continue_damage_fraction")) and r["continue_damage_fraction"] > 0]
    if not rows:
        return _row("not_applicable", "no engaged Continue decision, so no lease is expected")
    problems, starts = [], set()
    for _, row, path in rows:
        lease = row.get("lease_started")
        if not _int(lease, 0):
            problems.append("engaged Continue at tick %s has no recorded lease start" % row.get("tick"))
        elif lease > row.get("tick", 0):
            problems.append("lease start %d after the row tick %s" % (lease, row.get("tick")))
        elif a["placed_tick"] is not None and lease < a["placed_tick"]:
            problems.append("lease start %d precedes placement %d" % (lease, a["placed_tick"]))
        else:
            starts.add(lease)
    if len(starts) > 1:
        problems.append("multiple lease starts for one job: %s" % sorted(starts))
    values = {"engaged_continue_rows": len(rows), "lease_starts": sorted(starts), "problems": problems}
    if problems:
        return _row("not_met", "; ".join(problems), values, [p for _, _, p in rows[:3]])
    return _row("met", "engaged Continue rows carry one consistent lease start after placement", values, [p for _, _, p in rows[:2]])


# --------------------------------------------------------------------------- report

def _reporting(result, horizon):
    """G6 passthrough of recorded values; no scoring. Missing fields stay null."""
    out = {}
    casualties = (result.get("referee") or {}).get("casualties")
    for record in result.get("sides") or []:
        if not isinstance(record, dict) or record.get("side") not in SIDES:
            continue
        spent = {"metal": 0.0, "energy": 0.0}
        counts = {}
        for job in record.get("jobs") or []:
            if not isinstance(job, dict):
                continue
            counts[job.get("state")] = counts.get(job.get("state"), 0) + 1
            if job.get("state") in ("canceled", "lost", "unresolved") and isinstance(job.get("spent"), dict):
                for key in spent:
                    spent[key] += job["spent"].get(key, 0) if _num(job["spent"].get(key, 0)) else 0
        util = record.get("builder_utilization") if isinstance(record.get("builder_utilization"), dict) else {}
        temporal = record.get("temporal") if isinstance(record.get("temporal"), dict) else {}
        score = record.get("temporal_score") if isinstance(record.get("temporal_score"), dict) else {}
        losses = None
        if isinstance(casualties, list):
            losses = [{"definition": c.get("definition"), "role": c.get("role"), "tick": c.get("tick")}
                      for c in casualties if isinstance(c, dict) and c.get("side") == record["side"]]
        out[str(record["side"])] = {
            "job_states": counts, "abandoned_spend": spent,
            "builder_seconds": {k: util.get(k) for k in ("productive_builder_seconds", "travel_builder_seconds",
                                                          "unassigned_builder_seconds", "assigned_nonproductive_builder_seconds")},
            "idle_builder_seconds": (record.get("economy") or {}).get("idle_builder_seconds") if isinstance(record.get("economy"), dict) else None,
            "temporal": {k: temporal.get(k) for k in ("metal_generated_time", "energy_generated_time", "metal_usable_time",
                                                       "energy_usable_time", "combat_dps_seconds", "combat_hp_seconds")},
            "temporal_score_total": score.get("total"),
            "casualties": losses}
    return out


def _combine(statuses):
    if any(s == "not_met" for s in statuses):
        return "not_met"
    if any(s == "not_observed" for s in statuses):
        return "not_observed"
    return "met"


def _finish(report, failures, context, chosen, frames, result):
    conditions = chosen["conditions"] if chosen else {}
    if chosen is None and context:
        selection_failed = any(f["code"] in ("unknown_job", "forged_job_ownership") for f in failures.items)
        if not selection_failed:
            conditions = {"target_selection": _row("not_met" if frames is not None or context else "not_observed",
                                                    "no job in the pressured side matches the declared target", evidence=["result.json#/sides"])}
    report["target"] = None
    if chosen:
        job = chosen["job"]
        progress = chosen["progress"]["first_progress"]
        income = chosen["progress"]["first_income"]
        report["target"] = {"job": chosen["key"], "side": context["side"], "definition": job.get("definition"),
                            "builder": chosen["builder_id"], "frame": chosen["frame_id"], "state": job.get("state"),
                            "placed_tick": chosen["placed_tick"], "first_progress_tick": progress["tick"] if progress else None,
                            "first_income_tick": income["tick"] if income else None,
                            "end_tick": chosen["end_tick"], "censored": chosen["censored"]}
        for name, row in conditions.items():
            row["trusted"] = not failures.items
        fire = [{k: v for k, v in f.items()} for f in chosen["fire"][:20]]
        report["evidence"] = {"fire_events": fire, "fire_event_count": len(chosen["fire"]),
                              "hit_events": chosen["hits"][:20], "hit_event_count": len(chosen["hits"])}
    report["conditions"] = conditions
    pressure_names = [n for n in ("owned_progressing_project", "pressure_after_start", "threat_identity", "hit_or_fire_evidence")]
    pressure = [conditions[n]["status"] for n in pressure_names if n in conditions and conditions[n]["status"] != "not_applicable"]
    if not conditions or "owned_progressing_project" not in conditions:
        pressure_status = "not_created" if conditions else "indeterminate"
    else:
        merged = _combine(pressure)
        pressure_status = {"met": "created", "not_met": "not_created", "not_observed": "indeterminate"}[merged]
    gates = [conditions[n]["status"] for n in ("outcome", "authority_defects", "lease_integrity")
             if n in conditions and conditions[n]["status"] != "not_applicable"]
    if failures.items:
        status = "invalid_artifact"
    elif pressure_status != "created":
        status = "not_created" if pressure_status == "not_created" else "indeterminate"
    else:
        merged = _combine(gates)
        status = {"met": "passed", "not_met": "created_gates_failed", "not_observed": "indeterminate"}[merged]
    eligible = (not failures.items and pressure_status == "created"
                and conditions.get("authority_defects", {}).get("status") == "met"
                and conditions.get("lease_integrity", {}).get("status") in ("met", "not_applicable"))
    unmet = sorted(n for n, row in conditions.items() if row["status"] == "not_met")
    unobserved = sorted(n for n, row in conditions.items() if row["status"] == "not_observed")
    report["validation"] = {"ok": not failures.items, "failures": failures.items}
    report["verdict"] = {"status": status, "pressure": pressure_status, "benefit_evidence_eligible": bool(eligible),
                         "unmet": unmet, "not_observed": unobserved,
                         "note": "An unmet or unobserved pressure condition leaves the case unsuitable for benefit evidence; it is never rerun, renamed or retuned."}
    report["failures"] = [dict(f, kind="artifact") for f in failures.items] + [
        {"code": "condition_" + n, "message": conditions[n]["detail"], "evidence": conditions[n]["evidence"], "kind": "condition"}
        for n in unmet]
    if result is not None:
        report["reporting"] = _reporting(result, report["run"].get("horizon_tick"))
    return report


# --------------------------------------------------------------------------- CLI

def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--run", required=True, type=Path)
    group = parser.add_mutually_exclusive_group(required=True)
    group.add_argument("--criteria", type=Path, help="JSON criteria file")
    group.add_argument("--case", help="ACH-1133 case id: weak-raid-control, weak-raid-enabled, anonymous-outrange-enabled, fragile-builder-enabled")
    parser.add_argument("--criterion-key", help="select one criterion from a frozen --criteria mapping (e.g. pressure-off)")
    parser.add_argument("--expect-criteria-sha256", help="pin the criteria hash recorded at registration")
    parser.add_argument("--out", type=Path, help="write the report to a new file instead of stdout")
    parser.add_argument("--require-pass", action="store_true", help="exit 1 unless the verdict is passed")
    args = parser.parse_args(argv)
    try:
        source = None
        if args.criterion_key and not args.criteria:
            raise ValueError("--criterion-key requires --criteria")
        if args.case:
            criteria = risk_pressure_criteria(args.case)
        else:
            raw = args.criteria.read_bytes()
            criteria = json.loads(raw.decode("utf-8-sig"), parse_constant=_reject_constant, object_pairs_hook=_unique)
            if args.criterion_key:
                if not isinstance(criteria, dict) or args.criterion_key not in criteria:
                    raise ValueError("criterion key is absent from the frozen mapping")
                criteria = criteria[args.criterion_key]
                source = {"path": str(args.criteria), "sha256": hashlib.sha256(raw).hexdigest(), "key": args.criterion_key}
        report = analyze_run(args.run, criteria, expected_criteria_sha256=args.expect_criteria_sha256)
        if source is not None:
            report["criteria"]["source"] = source
    except (OSError, ValueError) as error:
        parser.exit(2, "construction pressure evidence: %s\n" % error)
    text = json.dumps(report, indent=2, sort_keys=True, allow_nan=False) + "\n"
    if args.out:
        with args.out.open("x", encoding="utf-8", newline="\n") as stream:
            stream.write(text)
        print("Wrote %s verdict=%s; no simulator invoked." % (args.out, report["verdict"]["status"]))
    else:
        print(text, end="")
    status = report["verdict"]["status"]
    return 1 if status == "invalid_artifact" or (args.require_pass and status != "passed") else 0


if __name__ == "__main__":
    raise SystemExit(main())
