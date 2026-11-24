#!/usr/bin/env python3
"""Offline join of capability-delivery forecasts against realized events (ACH-1292).

Reads JSONL event captures (one JSON object per line, schema below) and reports
forecast error per stage, deadline success, refusals, cancellations, casualties,
delivery gaps and missing observations. It is read-only over its inputs, runs no
simulation, and fits no calibration model.

Rules the analysis enforces (each has a test):
* Offered composition, cost and the build / release / assembled / combat-ready /
  delivered ETAs are separate fields and are scored separately.
* Joins use stable identities only: (request, revision) -> offer -> job -> the
  full unit identity (unit id plus optional generation). A definition string or
  a position is never a join key. An event missing the identity it needs, or
  matching more than one candidate, is counted unjoined; it is never guessed.
* Only an acknowledged event (``combat_ready_ack`` or ``delivery_ack``) from a
  joined, released, still-alive unit credits a reinforcement. A completed
  nanoframe (``build_complete``), a factory exit (``release``), an allocation
  intent, or a job that merely claims ``delivered`` never does.
* An unrealized stage is censored, not zero: it is reported as not-yet-due,
  overdue (with a lower bound on the error), terminated, unobserved (gap), or
  missing, and never enters the error statistics.

Event schema ``ach-delivery-forecast-events-v1`` (``event`` field; ticks are
non-negative integers; ids are non-negative integers or non-empty strings).
Field names follow ``SupplyOffer``/``DemandBinding`` (capability_supply.rs),
``CapabilityRequest``/``ProductionEvent`` (contracts.rs), ``SupplyJob`` and
``Refusal`` (quartermaster.rs) and ``OwnLifecycleEvent`` (own_lifecycle.rs):

  header            schema, capture(optional name)
  request           tick, request, revision, deadline, product(optional)
  offer             tick, request, revision, offer(optional id), composition
                    [{definition,count}], cost{metal,energy}, build_eta
                    (nominal_completion), release_eta, assembled_eta,
                    combat_ready_eta, delivered_eta, expires; ETAs may be null
  decision          tick, request, revision, outcome, reasons
  refusal           tick, request, revision, blocker, error, detail
  job_start         tick, job, request, revision, offer(optional),
                    expected_units(optional), factory(optional)
  build_complete    tick, job                 (completed nanoframe; not credit)
  release           tick, job, unit, generation(optional), definition(optional)
                                              (factory exit; not credit)
  assembled         tick, unit, generation, job(optional)
  allocation_intent tick, unit, generation, job(optional)   (not credit)
  combat_ready_ack  tick, unit, generation, job(optional)   (credit)
  delivery_ack      tick, unit, generation, job(optional)   (credit)
  unit_destroyed    tick, unit, generation
  job_end           tick, job, stage(delivered|canceled|refused|failed),
                    reason(optional), spent{metal,energy}(optional)
  gap               from, to                  (known loss of observation)
  capture_end       tick                      (clean end of capture)
  truncated         tick, reason              (capture stopped early)

Aliases: nanoframe_complete=build_complete, factory_exit=release,
delivery_acknowledged/handoff=delivery_ack, job=job_start.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import math
import statistics
import sys
from collections import Counter, defaultdict
from pathlib import Path

TOOLS_DIR = Path(__file__).resolve().parent
if str(TOOLS_DIR) not in sys.path:
    sys.path.insert(0, str(TOOLS_DIR))

EVENT_SCHEMA = "ach-delivery-forecast-events-v1"
REPORT_SCHEMA = "ach-delivery-forecast-report-v1"
STAGES = ("build", "release", "assembled", "combat_ready", "delivered")
ETA_FIELDS = {
    "build": "build_eta",
    "release": "release_eta",
    "assembled": "assembled_eta",
    "combat_ready": "combat_ready_eta",
    "delivered": "delivered_eta",
}
ALIASES = {
    "nanoframe_complete": "build_complete",
    "factory_exit": "release",
    "delivery_acknowledged": "delivery_ack",
    "handoff": "delivery_ack",
    "job": "job_start",
}
TERMINAL_STAGES = ("delivered", "canceled", "refused", "failed")
MAX_LINE_BYTES = 1024 * 1024
DEFAULT_MAX_INPUT_BYTES = 256 * 1024 * 1024
SAMPLE_LIMIT = 10


class InputError(ValueError):
    """A capture cannot be analyzed at all (unsupported schema, unreadable file)."""


# --------------------------------------------------------------------------- parsing helpers


def _tick(value):
    return value if isinstance(value, int) and not isinstance(value, bool) and value >= 0 else None


def _ident(value):
    if isinstance(value, bool):
        return None
    if isinstance(value, int) and value >= 0:
        return value
    if isinstance(value, str) and value.strip():
        return value
    return None


def _finite_nonneg(value):
    return (
        isinstance(value, (int, float))
        and not isinstance(value, bool)
        and math.isfinite(value)
        and value >= 0
    )


def _amount(value):
    """None when absent; raises ValueError when present but malformed."""
    if value is None:
        return None
    if (
        not isinstance(value, dict)
        or not all(_finite_nonneg(value.get(k)) for k in ("metal", "energy"))
    ):
        raise ValueError("bad_resource_amount")
    return {"metal": float(value["metal"]), "energy": float(value["energy"])}


def unit_label(ukey):
    unit, generation = ukey
    return {"unit": unit, "generation": generation}


def _validate(event):
    """Return (normalized event dict, None) or (None, reason)."""
    kind = event.get("event")
    if not isinstance(kind, str):
        return None, "missing_event_type"
    kind = ALIASES.get(kind, kind)
    known = {
        "header", "request", "offer", "decision", "refusal", "job_start", "build_complete",
        "release", "assembled", "allocation_intent", "combat_ready_ack", "delivery_ack",
        "unit_destroyed", "job_end", "gap", "capture_end", "truncated",
    }
    if kind not in known:
        return None, "unknown_event_type"
    out = {"event": kind, "line": event["_line"]}
    if kind == "header":
        out["schema"] = event.get("schema")
        return out, None
    if kind == "gap":
        a, b = _tick(event.get("from")), _tick(event.get("to"))
        if a is None or b is None or a > b:
            return None, "bad_gap_range"
        out.update({"from": a, "to": b})
        return out, None
    tick = _tick(event.get("tick"))
    if tick is None:
        return None, "bad_or_missing_tick"
    out["tick"] = tick
    if kind in ("capture_end", "truncated"):
        out["reason"] = event.get("reason")
        return out, None
    # Identity fields.
    def need(field):
        value = _ident(event.get(field))
        if value is None:
            raise KeyError("missing_or_bad_" + field)
        return value
    try:
        if kind in ("request", "offer", "decision", "refusal", "job_start"):
            out["request"] = need("request")
            revision = event.get("revision")
            if not isinstance(revision, int) or isinstance(revision, bool) or revision < 1:
                raise KeyError("missing_or_bad_revision")
            out["revision"] = revision
        if kind == "request":
            deadline = _tick(event.get("deadline"))
            if deadline is None:
                raise KeyError("missing_or_bad_deadline")
            out["deadline"] = deadline
            out["product"] = event.get("product")
        elif kind == "offer":
            out["offer"] = _ident(event.get("offer"))
            composition = event.get("composition")
            if composition is not None:
                if not isinstance(composition, list) or not all(
                    isinstance(c, dict)
                    and isinstance(c.get("definition"), str)
                    and c["definition"]
                    and isinstance(c.get("count"), int)
                    and not isinstance(c.get("count"), bool)
                    and c["count"] >= 1
                    for c in composition
                ):
                    raise KeyError("bad_composition")
            out["composition"] = composition
            try:
                out["cost"] = _amount(event.get("cost"))
            except ValueError:
                raise KeyError("bad_cost") from None
            for stage, field in ETA_FIELDS.items():
                value = event.get(field)
                if value is not None and _tick(value) is None:
                    raise KeyError("bad_" + field)
                out[field] = value
            expires = event.get("expires")
            if expires is not None and _tick(expires) is None:
                raise KeyError("bad_expires")
            out["expires"] = expires
        elif kind == "decision":
            outcome = event.get("outcome")
            if outcome not in ("alternatives", "defer", "unknown"):
                raise KeyError("bad_outcome")
            out["outcome"] = outcome
            out["reasons"] = [r for r in (event.get("reasons") or []) if isinstance(r, str)]
        elif kind == "refusal":
            out["blocker"] = event.get("blocker") if isinstance(event.get("blocker"), str) else None
            out["error"] = event.get("error") if isinstance(event.get("error"), str) else None
            out["detail"] = event.get("detail") if isinstance(event.get("detail"), str) else None
        elif kind == "job_start":
            out["job"] = need("job")
            out["offer"] = _ident(event.get("offer"))
            expected = event.get("expected_units")
            if expected is not None and (
                not isinstance(expected, int) or isinstance(expected, bool) or expected < 1
            ):
                raise KeyError("bad_expected_units")
            out["expected_units"] = expected
        elif kind == "build_complete":
            out["job"] = need("job")
        elif kind == "release":
            out["job"] = need("job")
            out["unit"] = need("unit")
            out["generation"] = _ident(event.get("generation"))
            out["definition"] = event.get("definition") if isinstance(event.get("definition"), str) else None
        elif kind in ("assembled", "allocation_intent", "combat_ready_ack", "delivery_ack"):
            out["unit"] = need("unit")
            out["generation"] = _ident(event.get("generation"))
            out["job"] = _ident(event.get("job"))
        elif kind == "unit_destroyed":
            out["unit"] = need("unit")
            out["generation"] = _ident(event.get("generation"))
        elif kind == "job_end":
            out["job"] = need("job")
            stage = event.get("stage")
            if stage not in TERMINAL_STAGES:
                raise KeyError("bad_job_end_stage")
            out["stage"] = stage
            out["reason"] = event.get("reason") if isinstance(event.get("reason"), str) else None
            try:
                out["spent"] = _amount(event.get("spent"))
            except ValueError:
                raise KeyError("bad_spent") from None
    except KeyError as exc:
        return None, exc.args[0]
    # Optional cross-check identity carried on job-scoped events.
    if kind not in ("request", "offer", "decision", "refusal", "job_start"):
        if "request" in event or "revision" in event:
            out["claimed_request"] = _ident(event.get("request"))
            revision = event.get("revision")
            out["claimed_revision"] = (
                revision if isinstance(revision, int) and not isinstance(revision, bool) else None
            )
    return out, None


# --------------------------------------------------------------------------- statistics


def summarize_errors(values):
    """Signed error (actual - forecast, ticks; positive is late). Empty -> n=0 only."""
    if not values:
        return {"n": 0}
    ordered = sorted(values)
    n = len(ordered)
    absolute = sorted(abs(v) for v in ordered)
    rank = max(1, math.ceil(0.9 * n))
    return {
        "n": n,
        "mean": sum(ordered) / n,
        "median": statistics.median(ordered),
        "mean_abs": sum(absolute) / n,
        "p90_abs": absolute[rank - 1],
        "min": ordered[0],
        "max": ordered[-1],
        "late": sum(1 for v in ordered if v > 0),
        "early": sum(1 for v in ordered if v < 0),
        "exact": sum(1 for v in ordered if v == 0),
    }


def _rate(numerator, denominator):
    return None if denominator == 0 else numerator / denominator


# --------------------------------------------------------------------------- capture analysis


class Capture:
    def __init__(self, name):
        self.name = name
        self.lines = 0
        self.invalid = Counter()
        self.invalid_samples = []
        self.notes = Counter()
        self.events = []

    def reject(self, line, reason):
        self.invalid[reason] += 1
        if len(self.invalid_samples) < SAMPLE_LIMIT:
            self.invalid_samples.append({"line": line, "reason": reason})


def read_capture(path, name=None, max_bytes=DEFAULT_MAX_INPUT_BYTES):
    """Read one JSONL file read-only. Returns (Capture, source_info)."""
    path = Path(path)
    capture = Capture(name or path.name)
    digest = hashlib.sha256()
    total = 0
    with open(path, "rb") as stream:
        while True:
            raw = stream.readline(MAX_LINE_BYTES + 1)
            if not raw:
                break
            total += len(raw)
            if total > max_bytes:
                raise InputError(f"{path}: exceeds the {max_bytes} byte input bound")
            digest.update(raw)
            capture.lines += 1
            if len(raw) > MAX_LINE_BYTES:
                capture.reject(capture.lines, "line_too_long")
                while raw and not raw.endswith(b"\n"):
                    raw = stream.readline(MAX_LINE_BYTES + 1)
                    total += len(raw)
                    if total > max_bytes:
                        raise InputError(f"{path}: exceeds the {max_bytes} byte input bound")
                    digest.update(raw)
                continue
            text = raw.strip()
            if not text:
                continue
            try:
                value = json.loads(text.decode("utf-8"))
            except (UnicodeDecodeError, ValueError):
                capture.reject(capture.lines, "malformed_json")
                continue
            if not isinstance(value, dict):
                capture.reject(capture.lines, "not_an_object")
                continue
            value["_line"] = capture.lines
            capture.events.append(value)
    return capture, {"path": str(path), "bytes": total, "sha256": digest.hexdigest()}


def capture_from_events(events, name="synthetic"):
    """Build a Capture from dicts/strings without touching the filesystem."""
    capture = Capture(name)
    for item in events:
        capture.lines += 1
        value = json.loads(item) if isinstance(item, str) else dict(item)
        value["_line"] = capture.lines
        capture.events.append(value)
    return capture


def analyze_capture(capture):
    """Join one capture. Returns a dict holding the report and raw per-stage samples."""
    valid = []
    header = None
    for raw in capture.events:
        event, reason = _validate(raw)
        if reason:
            capture.reject(raw["_line"], reason)
            continue
        if event["event"] == "header":
            if header is not None:
                capture.notes["duplicate_header"] += 1
                continue
            if event["schema"] != EVENT_SCHEMA:
                raise InputError(
                    f"{capture.name}: unsupported event schema {event['schema']!r}; expected {EVENT_SCHEMA}"
                )
            header = event
            continue
        valid.append(event)
    if header is None:
        capture.notes["no_header"] += 1

    # Capture integrity.
    ends = [e for e in valid if e["event"] == "capture_end"]
    truncs = [e for e in valid if e["event"] == "truncated"]
    valid = [e for e in valid if e["event"] not in ("capture_end", "truncated")]
    end_tick = min((e["tick"] for e in ends), default=None)
    if len(ends) > 1:
        capture.notes["multiple_capture_end"] += 1
    if end_tick is not None:
        kept = []
        for e in valid:
            if e.get("tick") is not None and e["tick"] > end_tick:
                capture.reject(e["line"], "after_capture_end")
            else:
                kept.append(e)
        valid = kept
    ticks = [e["tick"] for e in valid if "tick" in e]
    if truncs:
        status = "truncated"
        last = min(e["tick"] for e in truncs)
        horizon = min([last] + ([end_tick] if end_tick is not None else []))
        valid = [e for e in valid if e.get("tick") is None or e["tick"] <= horizon]
        known_through = horizon - 1 if horizon > 0 else -1
    elif end_tick is not None:
        status, horizon, known_through = "clean", end_tick, end_tick
    else:
        horizon = max(ticks, default=0)
        status = "interrupted"
        known_through = horizon - 1 if ticks else -1
    gaps = sorted((e["from"], e["to"]) for e in valid if e["event"] == "gap")
    # An unreadable/invalid record may contain the missing transition. A clean
    # end marker cannot turn that absence into complete observation. Explicit
    # acknowledgements remain usable, as they do inside declared gaps.
    invalid_absence = sum(count for reason, count in capture.invalid.items()
                          if reason != "after_capture_end")
    if invalid_absence:
        capture.notes["invalid_records_censor_absence"] = invalid_absence

    def gap_overlaps(lo, hi):
        return (bool(invalid_absence) and lo <= horizon and hi >= 0) or any(
            a <= hi and b >= lo for a, b in gaps)

    # Out-of-order lines are counted, then timing uses the recorded tick only.
    previous = -1
    for e in valid:
        if "tick" in e:
            if e["tick"] < previous:
                capture.notes["out_of_order_lines"] += 1
            previous = max(previous, e["tick"])

    by_kind = defaultdict(list)
    for e in valid:
        by_kind[e["event"]].append(e)

    # ---- requests (immutable per request+revision; a conflicting copy is dropped)
    requests = {}
    request_stats = Counter()
    for e in by_kind["request"]:
        key = (e["request"], e["revision"])
        old = requests.get(key)
        if old is None:
            requests[key] = e
        elif (old["deadline"], old["product"]) == (e["deadline"], e["product"]):
            request_stats["duplicate_identical"] += 1
        else:
            request_stats["conflicting_content_dropped"] += 1
    first_seen = {}
    for key, e in requests.items():
        first_seen.setdefault(key[0], []).append((e["tick"], key[1]))
    superseded_keys = set()
    request_stats["revisions_total"] = len(requests)
    for rid, seen in first_seen.items():
        for tick, rev in seen:
            if any(rev2 > rev for _, rev2 in seen):
                superseded_keys.add((rid, rev))
        # A lower revision first arriving after a higher one is stale.
        for tick, rev in seen:
            if any(t2 < tick and rev2 > rev for t2, rev2 in seen):
                request_stats["stale_revision_arrivals"] += 1
    request_stats["superseded_revisions"] = len(superseded_keys)

    # ---- offers
    offers = defaultdict(list)
    for e in by_kind["offer"]:
        key = (e["request"], e["revision"])
        if key not in requests:
            capture.notes["offer_without_request"] += 1
        offers[key].append(e)
    if any(
        sum(1 for o in group if o["offer"] is not None and o["offer"] == offer_id) > 1
        for group in offers.values()
        for offer_id in {o["offer"] for o in group if o["offer"] is not None}
    ):
        capture.notes["duplicate_offer_ids"] += 1

    # ---- jobs
    jobs = {}
    job_conflicts = 0
    for e in by_kind["job_start"]:
        old = jobs.get(e["job"])
        if old is None:
            jobs[e["job"]] = e
        elif (old["request"], old["revision"]) != (e["request"], e["revision"]):
            job_conflicts += 1
        else:
            capture.notes["duplicate_job_start"] += 1
    capture.notes["job_identity_conflicts_dropped"] += job_conflicts

    def consistent(event, jid):
        """Reject an event whose own request/revision claim contradicts the job."""
        job = jobs[jid]
        claimed_request = event.get("claimed_request")
        claimed_revision = event.get("claimed_revision")
        if claimed_request is not None and claimed_request != job["request"]:
            return False
        if claimed_revision is not None and claimed_revision != job["revision"]:
            return False
        return True

    unjoined = Counter()
    per_job = defaultdict(lambda: defaultdict(list))
    releases_by_ukey = defaultdict(set)
    for e in by_kind["release"]:
        jid = e["job"]
        if jid not in jobs:
            unjoined["release_unknown_job"] += 1
            continue
        if not consistent(e, jid):
            unjoined["release_request_revision_conflict"] += 1
            continue
        per_job[jid]["release"].append(e)
        releases_by_ukey[(e["unit"], e["generation"])].add(jid)
    collisions = {k for k, v in releases_by_ukey.items() if len(v) > 1}
    if collisions:
        capture.notes["unit_identity_collisions"] = len(collisions)
    ids_to_generations = defaultdict(set)
    for unit, generation in releases_by_ukey:
        ids_to_generations[unit].add(generation)
    reused = sum(1 for g in ids_to_generations.values() if len(g) > 1)
    if reused:
        capture.notes["unit_ids_reused_with_distinct_generations"] = reused

    def attribute_unit(event, label):
        """Resolve a unit-scoped event to a job by identity only. Returns job id or None."""
        ukey = (event["unit"], event["generation"])
        explicit = event.get("job")
        if explicit is not None:
            if explicit not in jobs:
                unjoined[label + "_unknown_job"] += 1
                return None
            if not consistent(event, explicit):
                unjoined[label + "_request_revision_conflict"] += 1
                return None
            if explicit not in releases_by_ukey.get(ukey, ()):
                unjoined[label + "_unit_not_released_by_job"] += 1
                return None
            return explicit
        owners = releases_by_ukey.get(ukey, set())
        if len(owners) == 1:
            capture.notes[label + "_joined_by_unit_identity_only"] += 1
            return next(iter(owners))
        if len(owners) > 1:
            unjoined[label + "_ambiguous_unit_identity"] += 1
        elif event["generation"] is None and any(
            u == event["unit"] for u, _ in releases_by_ukey
        ):
            unjoined[label + "_unit_identity_incomplete"] += 1
        else:
            unjoined[label + "_no_matching_release"] += 1
        return None

    for kind in ("assembled", "allocation_intent", "combat_ready_ack", "delivery_ack"):
        for e in by_kind[kind]:
            jid = attribute_unit(e, kind)
            if jid is not None:
                per_job[jid][kind].append(e)
    for e in by_kind["build_complete"]:
        jid = e["job"]
        if jid not in jobs:
            unjoined["build_complete_unknown_job"] += 1
        elif not consistent(e, jid):
            unjoined["build_complete_request_revision_conflict"] += 1
        else:
            per_job[jid]["build_complete"].append(e)
    for e in by_kind["job_end"]:
        jid = e["job"]
        if jid not in jobs:
            unjoined["job_end_unknown_job"] += 1
        elif not consistent(e, jid):
            unjoined["job_end_request_revision_conflict"] += 1
        else:
            per_job[jid]["job_end"].append(e)

    # ---- losses (unit identity only)
    casualty_stats = Counter()
    destroyed = {}
    for e in by_kind["unit_destroyed"]:
        ukey = (e["unit"], e["generation"])
        if ukey in destroyed:
            if destroyed[ukey] != e["tick"]:
                casualty_stats["conflicting_loss_ticks"] += 1
            destroyed[ukey] = min(destroyed[ukey], e["tick"])
            continue
        destroyed[ukey] = e["tick"]
    loss_owner = {}
    for ukey, tick in destroyed.items():
        owners = releases_by_ukey.get(ukey, set())
        if len(owners) == 1:
            loss_owner[ukey] = next(iter(owners))
        elif len(owners) > 1:
            casualty_stats["unattributed_ambiguous_identity"] += 1
        elif ukey[1] is None and any(u == ukey[0] for u, _ in releases_by_ukey):
            casualty_stats["unattributed_identity_incomplete"] += 1
        else:
            casualty_stats["unattributed_not_a_delivery_unit"] += 1

    # ---- score jobs
    stage_samples = {s: [] for s in STAGES}
    stage_relative = {s: [] for s in STAGES}
    stage_lower_bounds = {s: [] for s in STAGES}
    stage_categories = {s: Counter() for s in STAGES}
    job_records = []
    deadline_counts = Counter()
    outcome_counts = Counter()
    cancel_counts = Counter()
    cancel_reasons = Counter()
    gap_counts = Counter()
    impossible = []
    uncredited = Counter()
    composition_mismatch = 0
    cost_samples = {"metal": [], "energy": []}
    cost_unobserved = 0
    credited_units_total = 0

    for jid, job in jobs.items():
        record = score_job(
            jid, job, requests, offers, per_job[jid], destroyed, loss_owner,
            superseded_keys, first_seen, known_through, gaps, gap_overlaps,
        )
        job_records.append(record)
        outcome_counts[record["outcome"]] += 1
        deadline_counts[record["deadline"]["class"]] += 1
        credited_units_total += record["delivery"]["credited_units"]
        gap_counts["expected_units"] += record["delivery"]["expected_units"]
        gap_counts["credited_units"] += record["delivery"]["credited_units"]
        if record["delivery"]["gap_status"] == "gap":
            gap_counts["jobs_with_gap"] += 1
            gap_counts["gap_units"] += record["delivery"]["gap_units"]
        elif record["delivery"]["gap_status"] == "pending":
            gap_counts["jobs_pending"] += 1
        composition_mismatch += record["delivery"]["composition_mismatch_units"]
        for key in record["uncredited_evidence"]:
            uncredited[key] += 1
        if record["impossible_commitment"]:
            impossible.append({"job": jid, "reasons": record["impossible_commitment"]})
        if record["cancellation"]:
            cancel_counts[record["cancellation"]["stage_at_cancel"]] += 1
            cancel_reasons[record["cancellation"]["reason"] or "unspecified"] += 1
        for stage in STAGES:
            info = record["stages"][stage]
            stage_categories[stage][info["category"]] += 1
            if info["category"] == "scored":
                stage_samples[stage].append(info["error"])
                if info.get("relative_error") is not None:
                    stage_relative[stage].append(info["relative_error"])
            elif info.get("lower_bound_error") is not None:
                stage_lower_bounds[stage].append(info["lower_bound_error"])
        cost = record["cost"]
        if cost["status"] == "scored":
            for resource in ("metal", "energy"):
                cost_samples[resource].append(cost["error"][resource])
        elif cost["status"] == "unobserved":
            cost_unobserved += 1

    # ---- casualties tallied from scored jobs (identity-joined only)
    for record in job_records:
        for loss in record["casualties"]:
            casualty_stats["lost_" + loss["when"]] += 1

    # ---- request-level outcomes
    committed_keys = {(j["request"], j["revision"]) for j in jobs.values()}
    refused_keys = {(e["request"], e["revision"]) for e in by_kind["refusal"]}
    decision_keys = {(e["request"], e["revision"]) for e in by_kind["decision"]}
    refusal_blockers = Counter()
    for e in by_kind["refusal"]:
        refusal_blockers[e["error"] or e["blocker"] or "unspecified"] += 1
    decision_reasons = Counter()
    decision_outcomes = Counter()
    for e in by_kind["decision"]:
        decision_outcomes[e["outcome"]] += 1
        for reason in e["reasons"]:
            decision_reasons[reason] += 1
    request_status = Counter()
    unanswered = []
    for key in requests:
        if key in committed_keys:
            request_status["committed"] += 1
        elif key in refused_keys:
            request_status["refused"] += 1
        elif key in offers:
            request_status["offered_not_committed"] += 1
        elif key in decision_keys:
            request_status["decision_without_offer"] += 1
        elif key in superseded_keys:
            request_status["superseded_without_response"] += 1
        else:
            request_status["no_response_observed"] += 1
            unanswered.append({"request": key[0], "revision": key[1]})
    for key in committed_keys - set(requests):
        request_status["job_without_request_record"] += 1
    request_stats.update(request_status)

    # Offers never committed: their forecasts cannot be scored.
    offers_total = sum(len(v) for v in offers.values())
    offers_scored_jobs = len({r["offer_source_line"] for r in job_records
                              if r["offer_status"] == "resolved"})

    missing = Counter()
    missing["jobs_without_request_record"] = sum(
        1 for r in job_records if r["request_status"] == "missing"
    )
    missing["jobs_without_resolved_offer"] = sum(
        1 for r in job_records if r["offer_status"] != "resolved"
    )
    missing["offers_not_committed"] = max(0, offers_total - offers_scored_jobs)
    missing["requests_without_response"] = len(unanswered)
    for key, value in unjoined.items():
        missing["unjoined:" + key] = value
    for record in job_records:
        for stage in STAGES:
            category = record["stages"][stage]["category"]
            if category == "missing_observation":
                missing["stage_event_missing:" + stage] += 1
            elif category == "unobserved_gap":
                missing["stage_unobserved_gap:" + stage] += 1
    missing["cost_unobserved_jobs"] = cost_unobserved
    missing["observation_gaps_declared"] = len(gaps)
    anomalies = Counter()
    for record in job_records:
        anomalies.update(record["flags"])
        for u in record["units"]:
            anomalies.update(u["flags"])
    missing["invalid_events"] = sum(capture.invalid.values())

    scored_jobs = sum(1 for r in job_records if r["forecast_scored"])
    known_success = deadline_counts["success"]
    known_miss = sum(
        v for k, v in deadline_counts.items() if k.startswith("miss") or k == "late"
    )
    excluded = sum(v for k, v in deadline_counts.items() if k.startswith("excluded"))
    unknown = sum(v for k, v in deadline_counts.items() if k.startswith("unknown"))
    committed = len(job_records)
    deadline = {
        "committed_jobs": committed,
        "classes": dict(sorted(deadline_counts.items())),
        "known_success": known_success,
        "known_miss": known_miss,
        "excluded_superseded_or_withdrawn": excluded,
        "unknown_censored": unknown,
        "success_rate_known_only": _rate(known_success, known_success + known_miss),
        "success_rate_lower_bound_unknown_as_miss": _rate(known_success, known_success + known_miss + unknown),
        "success_rate_upper_bound_unknown_as_success": _rate(
            known_success + unknown, known_success + known_miss + unknown
        ),
    }
    stages = {}
    for stage in STAGES:
        stages[stage] = {
            "error_ticks": summarize_errors(stage_samples[stage]),
            "relative_error": summarize_errors(stage_relative[stage]) if stage_relative[stage] else {"n": 0},
            "censored_and_unscored": {
                k: v for k, v in sorted(stage_categories[stage].items()) if k != "scored"
            },
            "overdue_lower_bound_error_ticks": summarize_errors(stage_lower_bounds[stage]),
        }
    report = {
        "capture": {
            "name": capture.name,
            "status": status,
            "horizon_tick": horizon,
            "observed_complete_through_tick": known_through,
            "lines": capture.lines,
            "valid_events": len(valid),
            "invalid_events": dict(sorted(capture.invalid.items())),
            "invalid_samples": capture.invalid_samples,
            "gaps": [{"from": a, "to": b} for a, b in gaps],
            "notes": dict(sorted(capture.notes.items())),
        },
        "requests": {
            "by_status": dict(sorted(request_status.items())),
            "stats": dict(sorted(request_stats.items())),
            "unanswered": unanswered[:SAMPLE_LIMIT],
        },
        "refusals": {
            "count": len(by_kind["refusal"]),
            "by_reason": dict(sorted(refusal_blockers.items())),
            "decisions_by_outcome": dict(sorted(decision_outcomes.items())),
            "decision_reasons": dict(sorted(decision_reasons.items())),
        },
        "cancellations": {
            "jobs_canceled": sum(cancel_counts.values()),
            "by_reason": dict(sorted(cancel_reasons.items())),
            "by_stage_at_cancel": dict(sorted(cancel_counts.items())),
            "orphan_releases": uncredited["orphan_release"],
        },
        "forecast_error": {
            "unit": "ticks, actual minus forecast; positive is late",
            "jobs_committed": committed,
            "jobs_forecast_scored": scored_jobs,
            "stages": stages,
            "cost": {
                "jobs_observed": len(cost_samples["metal"]),
                "jobs_unobserved": cost_unobserved,
                "metal_error": summarize_errors(cost_samples["metal"]),
                "energy_error": summarize_errors(cost_samples["energy"]),
            },
        },
        "deadline": deadline,
        "outcomes": dict(sorted(outcome_counts.items())),
        "casualties": dict(sorted(casualty_stats.items())),
        "delivery_gaps": {
            "expected_units": gap_counts["expected_units"],
            "credited_units": gap_counts["credited_units"],
            "jobs_with_gap": gap_counts["jobs_with_gap"],
            "gap_units": gap_counts["gap_units"],
            "jobs_pending": gap_counts["jobs_pending"],
            "composition_mismatch_units": composition_mismatch,
        },
        "uncredited_evidence": dict(sorted(uncredited.items())),
        "impossible_commitments": impossible,
        "observation_anomalies": dict(sorted(anomalies.items())),
        "missing_observations": dict(sorted((k, v) for k, v in missing.items() if v)),
        "jobs": job_records,
    }
    raw = {
        "stage_errors": stage_samples,
        "stage_relative": stage_relative,
        "stage_lower_bounds": stage_lower_bounds,
        "stage_categories": stage_categories,
        "cost": cost_samples,
    }
    return report, raw


def _expected_units(job, offer):
    if job.get("expected_units"):
        return job["expected_units"], "job"
    if offer is not None and offer.get("composition"):
        return sum(c["count"] for c in offer["composition"]), "offer_composition"
    return 1, "default_one"


def _resolve_offer(job, offers):
    group = offers.get((job["request"], job["revision"]), [])
    if job.get("offer") is not None:
        matches = [o for o in group if o["offer"] == job["offer"]]
        if len(matches) == 1:
            return matches[0], "resolved"
        return None, "offer_not_found" if not matches else "offer_id_not_unique"
    if len(group) == 1:
        return group[0], "resolved"
    if not group:
        return None, "no_offer"
    return None, "ambiguous_offer"


def score_job(jid, job, requests, offers, events, destroyed, loss_owner,
              superseded_keys, first_seen, known_through, gaps, gap_overlaps):
    start = job["tick"]
    key = (job["request"], job["revision"])
    request = requests.get(key)
    request_status = "present" if request else "missing"
    deadline_tick = request["deadline"] if request else None
    offer, offer_status = _resolve_offer(job, offers)
    expected, expected_source = _expected_units(job, offer)

    ends = sorted(events.get("job_end", []), key=lambda e: (e["tick"], e["line"]))
    end = ends[0] if ends else None
    flags = []
    if len(ends) > 1:
        flags.append("multiple_job_end_kept_first")
    terminal_noncredit = end is not None and end["stage"] != "delivered"
    end_tick = end["tick"] if end else None

    # ---- per-unit evidence, by full unit identity
    units = {}

    def unit(ukey):
        return units.setdefault(ukey, {
            "release": None, "release_definition": None, "assembled": None,
            "combat_ready": None, "delivery": None, "intent": [], "flags": [],
        })

    orphan_releases = 0
    for e in sorted(events.get("release", []), key=lambda e: (e["tick"], e["line"])):
        ukey = (e["unit"], e["generation"])
        u = unit(ukey)
        if u["release"] is not None:
            flags.append("duplicate_release_kept_first")
            continue
        if e["tick"] < start:
            u["flags"].append("release_before_job_start")
            flags.append("release_before_job_start")
            continue
        if terminal_noncredit and e["tick"] >= end_tick:
            u["flags"].append("orphan_release")
            orphan_releases += 1
            continue
        u["release"] = e["tick"]
        u["release_definition"] = e["definition"]
    for kind, slot in (("assembled", "assembled"), ("combat_ready_ack", "combat_ready"),
                       ("delivery_ack", "delivery")):
        for e in sorted(events.get(kind, []), key=lambda e: (e["tick"], e["line"])):
            u = unit((e["unit"], e["generation"]))
            if u[slot] is not None:
                continue
            tick = e["tick"]
            if u["release"] is None:
                u["flags"].append(kind + "_without_valid_release")
                continue
            if tick < u["release"]:
                u["flags"].append(kind + "_before_release")
                continue
            if slot != "assembled" and terminal_noncredit and tick >= end_tick:
                u["flags"].append(kind + "_after_job_ended")
                continue
            u[slot] = tick
    for e in events.get("allocation_intent", []):
        unit((e["unit"], e["generation"]))["intent"].append(e["tick"])

    casualties = []
    for ukey, u in units.items():
        loss_tick = destroyed.get(ukey) if loss_owner.get(ukey) == jid else None
        u["destroyed"] = loss_tick
        if loss_tick is not None:
            for slot in ("combat_ready", "delivery"):
                if u[slot] is not None and loss_tick <= u[slot]:
                    u["flags"].append(slot + "_ack_not_after_loss")
                    u[slot] = None
            credit_tick = u["combat_ready"] if u["combat_ready"] is not None else u["delivery"]
            when = "after_ack" if credit_tick is not None and loss_tick > credit_tick else "before_ack"
            if u["release"] is not None and loss_tick < u["release"]:
                u["flags"].append("loss_before_release")
            casualties.append({**unit_label(ukey), "tick": loss_tick, "when": when})
        if u["assembled"] is not None and u["combat_ready"] is not None and u["combat_ready"] < u["assembled"]:
            u["flags"].append("ack_before_assembled")
    for ukey, u in units.items():
        u["credit_tick"] = u["combat_ready"] if u["combat_ready"] is not None else u["delivery"]

    released = [k for k, u in units.items() if u["release"] is not None]
    credited = [k for k in released if units[k]["credit_tick"] is not None]
    excess_release = len(released) > expected
    if excess_release:
        flags.append("more_units_released_than_expected")

    # ---- stage actuals
    builds = [e["tick"] for e in events.get("build_complete", [])
              if e["tick"] >= start and not (terminal_noncredit and e["tick"] >= end_tick)]
    if len(builds) > 1:
        flags.append("multiple_build_complete_used_last")
    actual = {"build": max(builds) if builds else None}

    def batch(slot, subset=None):
        keys = subset if subset is not None else released
        ticks = [units[k][slot] for k in keys if units[k][slot] is not None]
        if len(ticks) >= expected and not excess_release:
            return max(ticks)
        return None

    actual["release"] = max((units[k]["release"] for k in released), default=None) \
        if len(released) >= expected and not excess_release else None
    actual["assembled"] = batch("assembled")
    actual["combat_ready"] = batch("combat_ready")
    actual["delivered"] = batch("delivery")
    invalid_stage = {}
    if actual["build"] is not None and actual["release"] is not None and actual["build"] > actual["release"]:
        invalid_stage["build"] = "build_complete_after_last_release"
        flags.append("build_complete_after_last_release")
    if excess_release:
        invalid_stage["release"] = "more_units_released_than_expected"
    if any("ack_before_assembled" in u["flags"] for u in units.values()):
        invalid_stage["assembled"] = "ack_before_assembled"

    # ---- forecast
    forecast = {s: (offer.get(ETA_FIELDS[s]) if offer else None) for s in STAGES}
    reasons = []
    if offer is not None:
        present = [(s, forecast[s]) for s in STAGES if forecast[s] is not None]
        for (s1, t1), (s2, t2) in zip(present, present[1:]):
            if t1 > t2:
                reasons.append(f"eta_not_monotone:{s1}>{s2}")
        if any(t < offer["tick"] for _, t in present):
            reasons.append("eta_before_offer_time")
        if offer["expires"] is not None and start >= offer["expires"]:
            reasons.append("offer_expired_at_commit")
        if start < offer["tick"]:
            reasons.append("job_before_offer")
        final = max((t for _, t in present), default=None)
        if deadline_tick is not None and final is not None and final > deadline_tick:
            reasons.append("forecast_exceeds_request_deadline")
    if request is not None:
        if start < request["tick"]:
            reasons.append("job_before_request")
        newer = [t for t, rev in first_seen.get(job["request"], []) if rev > job["revision"] and t <= start]
        if newer:
            reasons.append("committed_to_stale_revision")
    forecast_scored = offer is not None and not reasons

    # ---- observation horizon for this job
    if end is not None and terminal_noncredit:
        job_known = min(known_through, end_tick - 1)
    else:
        job_known = known_through
    in_gap = gap_overlaps(start, max(job_known, start))
    realized_all = len(credited) >= expected and not excess_release

    # ---- per-stage scoring
    stages = {}
    for stage in STAGES:
        info = {"forecast_tick": forecast[stage], "actual_tick": actual[stage]}
        f = forecast[stage]
        a = actual[stage]
        if stage in invalid_stage:
            info.update(category="invalid_excluded", reason=invalid_stage[stage])
        elif f is None:
            info["category"] = "no_forecast"
        elif not forecast_scored:
            info.update(category="invalid_excluded", reason="forecast_not_scorable:" + ",".join(reasons or [offer_status]))
        elif a is not None:
            info["category"] = "scored"
            info["error"] = a - f
            lead = f - offer["tick"]
            info["relative_error"] = (a - f) / lead if lead > 0 else None
        elif realized_all or any(actual[t] is not None for t in STAGES[STAGES.index(stage) + 1:]):
            # Something later in the chain was observed, so this stage must have
            # happened; its own event is absent from the capture.
            info["category"] = "missing_observation"
        elif in_gap:
            info["category"] = "unobserved_gap"
        elif job_known >= f:
            info.update(
                category="terminated_overdue" if terminal_noncredit else "overdue_censored",
                lower_bound_error=job_known + 1 - f,
            )
        else:
            info["category"] = "terminated_before_due" if terminal_noncredit else "not_due_censored"
        stages[stage] = info

    # ---- cost (offered cost vs reported spend, when the capture reports spend)
    cost = {"offered": offer["cost"] if offer else None, "status": "no_offered_cost"}
    if offer is not None and offer["cost"] is not None and forecast_scored:
        spent = end.get("spent") if end else None
        if spent is not None and end["stage"] == "delivered":
            cost.update(
                status="scored", realized=spent,
                error={r: spent[r] - offer["cost"][r] for r in ("metal", "energy")},
            )
        else:
            cost["status"] = "unobserved"

    # ---- deadline class
    explicit_reason = end.get("reason") if end else None
    cancellation = None
    if end is not None and end["stage"] == "canceled":
        cancellation = {
            "reason": explicit_reason,
            "tick": end_tick,
            "stage_at_cancel": "released_unit_in_transit" if released else "before_release",
        }
    credited_ticks = [units[k]["credit_tick"] for k in credited]
    credit_max = max(credited_ticks) if credited_ticks else None
    deadline = {"deadline_tick": deadline_tick, "credit_complete_tick": credit_max if realized_all else None}
    if deadline_tick is None:
        cls = "unknown_missing_request"
    elif realized_all:
        cls = "success" if credit_max <= deadline_tick else "late"
    elif (end is not None and end["stage"] == "canceled" and explicit_reason in ("superseded", "withdrawn")
          and end_tick <= deadline_tick):
        cls = "excluded_" + explicit_reason
    elif (end is not None and end["stage"] == "canceled" and end_tick <= deadline_tick
          and explicit_reason != "deadline_passed"):
        # Canceled before the deadline for a reason the capture does not state:
        # not evidence that delivery would have failed.
        cls = "unknown_canceled_reason_unspecified"
    elif end is not None and terminal_noncredit:
        cls = "miss_" + end["stage"] + (("_" + explicit_reason) if explicit_reason else "")
    elif end is not None and end["stage"] == "delivered":
        cls = "miss_claimed_delivered_without_ack"
    elif gap_overlaps(start, deadline_tick):
        cls = "unknown_observation_gap"
    elif known_through >= deadline_tick:
        cls = "miss_unrealized_past_deadline"
    else:
        cls = "unknown_censored_open"
    deadline["class"] = cls

    # ---- outcome
    if realized_all:
        outcome = {"success": "delivered_on_time", "late": "delivered_late"}.get(
            cls, "delivered_deadline_unknown")
    elif end is not None and end["stage"] == "delivered":
        outcome = "claimed_delivered_without_ack"
    elif end is not None:
        outcome = end["stage"] + (("_" + explicit_reason) if explicit_reason else "")
    elif credited:
        outcome = "partial_open"
    elif cls.startswith("unknown"):
        outcome = "censored_open"
    else:
        outcome = "no_realized_outcome"

    # ---- delivery gap and composition
    if realized_all:
        gap_status, gap_units = "none", 0
    elif end is not None or (deadline_tick is not None and known_through >= deadline_tick):
        gap_status, gap_units = "gap", max(0, expected - len(credited))
    else:
        gap_status, gap_units = "pending", max(0, expected - len(credited))
    mismatch = 0
    if offer is not None and offer.get("composition"):
        remaining = Counter()
        for component in offer["composition"]:
            remaining[component["definition"]] += component["count"]
        for k in released:
            definition = units[k]["release_definition"]
            if definition is None:
                continue  # A missing definition cannot establish composition.
            if remaining[definition] <= 0:
                mismatch += 1
                units[k]["flags"].append("definition_not_in_offered_composition")
            else:
                remaining[definition] -= 1
    uncredited_evidence = []
    if events.get("build_complete") and not released:
        uncredited_evidence.append("nanoframe_complete_without_release")
    for k in released:
        if units[k]["credit_tick"] is None:
            uncredited_evidence.append("factory_exit_without_ack")
        if units[k]["intent"] and units[k]["credit_tick"] is None:
            uncredited_evidence.append("allocation_intent_without_ack")
    for k, u in units.items():
        if u["release"] is None and u["intent"]:
            uncredited_evidence.append("allocation_intent_without_release")
    if end is not None and end["stage"] == "delivered" and not realized_all:
        uncredited_evidence.append("job_claims_delivered_without_ack")
    uncredited_evidence.extend("orphan_release" for _ in range(orphan_releases))
    # one count per kind per job
    uncredited_unique = sorted(set(uncredited_evidence))
    if key in superseded_keys and end is None:
        later = [t for t, rev in first_seen.get(job["request"], []) if rev > job["revision"]]
        if later and min(later) <= known_through:
            flags.append("later_revision_seen_job_not_canceled")

    return {
        "job": jid,
        "request": job["request"],
        "revision": job["revision"],
        "request_status": request_status,
        "superseded_by_later_revision": key in superseded_keys,
        "offer_status": offer_status,
        "offer_source_line": offer["line"] if offer else None,
        "offered": {
            "composition": offer.get("composition") if offer else None,
            "cost": offer["cost"] if offer else None,
            "expected_units": expected,
            "expected_units_source": expected_source,
        },
        "forecast": forecast,
        "realized": {s: actual[s] for s in STAGES},
        "forecast_scored": forecast_scored,
        "impossible_commitment": reasons,
        "stages": stages,
        "cost": cost,
        "deadline": deadline,
        "outcome": outcome,
        "cancellation": cancellation,
        "casualties": casualties,
        "delivery": {
            "expected_units": expected,
            "released_units": len(released),
            "credited_units": len(credited),
            "gap_units": gap_units,
            "gap_status": gap_status,
            "composition_mismatch_units": mismatch,
        },
        "units": [
            {
                **unit_label(k),
                "release": u["release"],
                "assembled": u["assembled"],
                "combat_ready_ack": u["combat_ready"],
                "delivery_ack": u["delivery"],
                "credited": u["credit_tick"] is not None,
                "destroyed": u["destroyed"],
                "flags": sorted(set(u["flags"])),
            }
            for k, u in sorted(units.items(), key=lambda kv: (str(kv[0][0]), str(kv[0][1])))
        ],
        "uncredited_evidence": uncredited_unique,
        "flags": sorted(set(flags)),
    }


# --------------------------------------------------------------------------- aggregation


def _sum_counters(dicts):
    total = Counter()
    for d in dicts:
        for k, v in d.items():
            total[k] += v
    return dict(sorted(total.items()))


def combine(reports_and_raw):
    """Pool several captures. Identities are never joined across captures."""
    reports = [r for r, _ in reports_and_raw]
    stage_errors = {s: [] for s in STAGES}
    stage_relative = {s: [] for s in STAGES}
    stage_lb = {s: [] for s in STAGES}
    categories = {s: Counter() for s in STAGES}
    for _, raw in reports_and_raw:
        for s in STAGES:
            stage_errors[s].extend(raw["stage_errors"][s])
            stage_relative[s].extend(raw["stage_relative"][s])
            stage_lb[s].extend(raw["stage_lower_bounds"][s])
            categories[s].update(raw["stage_categories"][s])
    deadline_classes = _sum_counters(r["deadline"]["classes"] for r in reports)
    known_success = deadline_classes.get("success", 0)
    known_miss = sum(v for k, v in deadline_classes.items() if k.startswith("miss") or k == "late")
    excluded = sum(v for k, v in deadline_classes.items() if k.startswith("excluded"))
    unknown = sum(v for k, v in deadline_classes.items() if k.startswith("unknown"))
    metal = [x for _, raw in reports_and_raw for x in raw["cost"]["metal"]]
    energy = [x for _, raw in reports_and_raw for x in raw["cost"]["energy"]]
    return {
        "captures": len(reports),
        "capture_status": dict(Counter(r["capture"]["status"] for r in reports)),
        "jobs_committed": sum(r["forecast_error"]["jobs_committed"] for r in reports),
        "jobs_forecast_scored": sum(r["forecast_error"]["jobs_forecast_scored"] for r in reports),
        "stages": {
            s: {
                "error_ticks": summarize_errors(stage_errors[s]),
                "relative_error": summarize_errors(stage_relative[s]) if stage_relative[s] else {"n": 0},
                "censored_and_unscored": {k: v for k, v in sorted(categories[s].items()) if k != "scored"},
                "overdue_lower_bound_error_ticks": summarize_errors(stage_lb[s]),
            }
            for s in STAGES
        },
        "cost": {
            "metal_error": summarize_errors(metal),
            "energy_error": summarize_errors(energy),
        },
        "deadline": {
            "classes": deadline_classes,
            "known_success": known_success,
            "known_miss": known_miss,
            "excluded_superseded_or_withdrawn": excluded,
            "unknown_censored": unknown,
            "success_rate_known_only": _rate(known_success, known_success + known_miss),
            "success_rate_lower_bound_unknown_as_miss": _rate(known_success, known_success + known_miss + unknown),
            "success_rate_upper_bound_unknown_as_success": _rate(
                known_success + unknown, known_success + known_miss + unknown
            ),
        },
        "outcomes": _sum_counters(r["outcomes"] for r in reports),
        "refusals": {
            "count": sum(r["refusals"]["count"] for r in reports),
            "by_reason": _sum_counters(r["refusals"]["by_reason"] for r in reports),
        },
        "cancellations": {
            "jobs_canceled": sum(r["cancellations"]["jobs_canceled"] for r in reports),
            "by_reason": _sum_counters(r["cancellations"]["by_reason"] for r in reports),
        },
        "casualties": _sum_counters(r["casualties"] for r in reports),
        "delivery_gaps": _sum_counters(r["delivery_gaps"] for r in reports),
        "uncredited_evidence": _sum_counters(r["uncredited_evidence"] for r in reports),
        "impossible_commitments": sum(len(r["impossible_commitments"]) for r in reports),
        "missing_observations": _sum_counters(r["missing_observations"] for r in reports),
    }


def analyze_files(paths, max_bytes=DEFAULT_MAX_INPUT_BYTES):
    parts, sources = [], []
    for path in paths:
        capture, info = read_capture(path, max_bytes=max_bytes)
        parts.append(analyze_capture(capture))
        sources.append(info)
    return {
        "schema": REPORT_SCHEMA,
        "event_schema": EVENT_SCHEMA,
        "inputs": sources,
        "scope": "offline join of recorded events; no calibration, thresholds or native run",
        "totals": combine(parts),
        "captures": [report for report, _ in parts],
    }


def render_text(report):
    totals = report["totals"]
    lines = [
        f"captures: {totals['captures']} {totals['capture_status']}",
        f"jobs committed: {totals['jobs_committed']}  forecast-scored: {totals['jobs_forecast_scored']}",
        "stage error (ticks, actual - forecast; positive = late):",
    ]
    for stage in STAGES:
        info = totals["stages"][stage]
        e = info["error_ticks"]
        body = "n=0" if e["n"] == 0 else (
            f"n={e['n']} mean={e['mean']:.1f} median={e['median']:.1f} "
            f"mean_abs={e['mean_abs']:.1f} p90_abs={e['p90_abs']} late={e['late']} early={e['early']}"
        )
        lines.append(f"  {stage:13s} {body}  censored/unscored={info['censored_and_unscored']}")
    d = totals["deadline"]
    lines.append(
        f"deadline: success={d['known_success']} miss={d['known_miss']} "
        f"excluded={d['excluded_superseded_or_withdrawn']} unknown={d['unknown_censored']} "
        f"rate known-only={d['success_rate_known_only']} "
        f"bounds=[{d['success_rate_lower_bound_unknown_as_miss']}, {d['success_rate_upper_bound_unknown_as_success']}]"
    )
    lines.append(f"outcomes: {totals['outcomes']}")
    lines.append(f"refusals: {totals['refusals']['count']} {totals['refusals']['by_reason']}")
    lines.append(f"cancellations: {totals['cancellations']}")
    lines.append(f"casualties: {totals['casualties']}")
    lines.append(f"delivery gaps: {totals['delivery_gaps']}")
    lines.append(f"uncredited evidence: {totals['uncredited_evidence']}")
    lines.append(f"impossible commitments: {totals['impossible_commitments']}")
    lines.append(f"missing observations: {totals['missing_observations']}")
    return "\n".join(lines)


def main(argv=None):
    parser = argparse.ArgumentParser(description="Join capability-delivery forecasts to realized events.")
    parser.add_argument("inputs", nargs="+", help="JSONL event captures (read-only)")
    parser.add_argument("--json-out", help="write the full structured report here (create-only)")
    parser.add_argument("--replace-existing", action="store_true",
                        help="allow replacing an existing report file (never an input)")
    parser.add_argument("--max-input-bytes", type=int, default=DEFAULT_MAX_INPUT_BYTES)
    parser.add_argument("--no-jobs", action="store_true", help="omit per-job detail from the report")
    args = parser.parse_args(argv)
    try:
        report = analyze_files(args.inputs, max_bytes=args.max_input_bytes)
    except (InputError, OSError) as exc:
        print(f"error: {exc}", file=sys.stderr)
        return 2
    if args.no_jobs:
        for capture in report["captures"]:
            capture.pop("jobs", None)
    if args.json_out:
        import report_output
        payload = json.dumps(report, indent=2, sort_keys=True, default=str) + "\n"
        try:
            report_output.publish_reports(
                [("report", args.json_out, payload)],
                protected_files=[Path(p) for p in args.inputs],
                replace_existing=args.replace_existing,
            )
        except report_output.ReportOutputError as exc:
            print(f"error: report not written: {exc}", file=sys.stderr)
            return 3
    print(render_text(report))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
