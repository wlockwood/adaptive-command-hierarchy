#!/usr/bin/env python3
"""Offline congestion diagnostic for large-force terrain navigation (ACH-1310).

Reads decision traces that already exist (replay ``decisions`` arrays, bare
decision lists or JSONL decision rows) and measures, per case, how often the
terrain navigator ran out of route-search budget and how often units were held
by spacing logic.  It never runs the simulator and never edits a trace.

Real event formats consumed (crates/ach-core/src/runtime/execution.rs and
crates/ach-core/src/terrain_navigation.rs):

* ``terrain_navigation`` event: ``detail`` is a JSON string (or object) holding
  ``TerrainNavigationReport``: ``searches``, ``cache_hits``, ``known_threats``,
  ``unknown_threats``, ``unavailable`` (string or null) and ``entries``.  Each
  entry has ``unit``, ``goal``, ``waypoint``, ``choice``, ``status``,
  ``selected_at`` and ``selection_refresh_deferred``.  Status values seen in the
  Rust source: ``selected``, ``cached``, ``refresh_deferred``, ``search_deferred``,
  ``no_admissible_candidate``, ``corridor_invalidated``, ``positioning_guard``,
  ``prepared_pair_unavailable``, ``cached_pair_no_candidate``,
  ``invalid_candidate_facts``, ``height_dependent_station_retained``,
  ``prequalified_owner_transit_*``, ``spaced_waypoint``, ``spacing_wait`` and
  ``spacing_wait_cascade``.  The event is only emitted when ``entries`` is
  non-empty or ``unavailable`` is set.
* ``combat_positioning`` event: ``detail`` holds ``phase``, ``stations``
  (``[unit, {x, z}]`` pairs), ``blocked_units`` (unit ids), ``travel_waypoints``
  and optional ``travel_holds``.
* Events sit in ``decision.events`` and in ``decision.team.platoons[].decision.events``.

The per-pass search cap is ``MAX_SEARCHES`` (32) in ``terrain_navigation.rs``;
it is a ``--cap`` option here because it is a constant of the code under test,
not something a trace records.  ``searches >= cap`` is therefore "budget
reached"; ``search_deferred`` entries are the direct evidence of starvation.
"""
from __future__ import annotations

import argparse
import gzip
import json
import sys
from collections import defaultdict
from pathlib import Path

FORMAT = "ach-navigation-congestion-v1"
DEFAULT_CAP = 32
DEFAULT_SIZE_RANGE = (32, 128)

SEARCH_DEFERRED = "search_deferred"
REFRESH_DEFERRED = "refresh_deferred"
HOLD_STATUSES = ("spacing_wait", "spacing_wait_cascade")
# Navigation statuses that mean the endpoint could not be issued a route move.
BLOCKED_STATUSES = (
    "no_admissible_candidate",
    "corridor_invalidated",
    "positioning_guard",
    "prepared_pair_unavailable",
    "cached_pair_no_candidate",
    "invalid_candidate_facts",
)
SERVED_STATUSES = ("selected", "cached", "refresh_deferred", "spaced_waypoint")
SIZE_BUCKETS = ((0, 32), (33, 64), (65, 96), (97, 128))


def _detail(event):
    """Decode an event ``detail`` that is a JSON string or an object."""
    detail = event.get("detail")
    if isinstance(detail, dict):
        return detail
    if isinstance(detail, str):
        try:
            value = json.loads(detail)
        except json.JSONDecodeError:
            return None
        return value if isinstance(value, dict) else None
    return None


def _uid(value):
    return None if value is None else str(value)


def _looks_like_decision(obj):
    return isinstance(obj, dict) and ("events" in obj or "team" in obj) and "tick" in obj


def extract_decisions(obj):
    """Return decision rows from a replay dict, a decision list or one decision."""
    if _looks_like_decision(obj):
        return [obj]
    if isinstance(obj, list):
        out = []
        for item in obj:
            out.extend(extract_decisions(item))
        return out
    if isinstance(obj, dict):
        for key in ("decisions", "records"):
            if isinstance(obj.get(key), list):
                return extract_decisions(obj[key])
        for key in ("replay", "capture"):
            if isinstance(obj.get(key), dict):
                found = extract_decisions(obj[key])
                if found:
                    return found
    return []


def iter_events(decision):
    """Yield ``(platoon, event)`` for side-level and per-platoon events."""
    for event in decision.get("events") or []:
        yield None, event
    team = decision.get("team") or {}
    for platoon in team.get("platoons") or []:
        child = platoon.get("decision") or {}
        for event in child.get("events") or []:
            yield _uid(platoon.get("platoon")), event


def collect_passes(decisions):
    """Group terrain_navigation / combat_positioning by (side, platoon, tick)."""
    passes = {}
    for decision in decisions:
        tick = int(decision.get("tick", 0))
        side = int(decision.get("side", 0))
        for platoon, event in iter_events(decision):
            name = event.get("event")
            if name not in ("terrain_navigation", "combat_positioning"):
                continue
            detail = _detail(event)
            if detail is None:
                continue
            slot = passes.setdefault((side, platoon, tick), {"navigation": [], "positioning": []})
            slot["navigation" if name == "terrain_navigation" else "positioning"].append(detail)
    return passes


def _rate(num, den):
    return (num / den) if den else 0.0


def analyze_decisions(decisions, *, name="case", cap=DEFAULT_CAP, size_range=DEFAULT_SIZE_RANGE):
    """Measure budget exhaustion, blocked endpoints and spacing holds for one case."""
    passes = collect_passes(decisions)
    units = set()
    totals = defaultdict(int)
    per_pass = []
    unit_state = defaultdict(lambda: {"deferred": 0, "run": 0, "max_run": 0, "served": 0, "appearances": 0})
    unavailable = defaultdict(int)
    for key in sorted(passes, key=lambda k: (k[2], k[0], k[1] or "")):
        side, platoon, tick = key
        slot = passes[key]
        row = {"side": side, "platoon": platoon, "tick": tick, "entries": 0, "searches": 0, "cache_hits": 0,
               "cache_misses": 0, "search_deferred": 0, "refresh_deferred": 0, "blocked_navigation": 0,
               "blocked_positioning": 0, "shared_queries": 0, "spacing_wait": 0, "spacing_wait_cascade": 0, "unavailable": None,
               "budget_reached": False, "budget_exhausted": False}
        for nav in slot["navigation"]:
            borrowed = {_uid(unit) for unit in nav.get("borrowed_route_units", [])}
            row["searches"] += int(nav.get("searches") or 0)
            row["cache_hits"] += int(nav.get("cache_hits") or 0)
            row["shared_queries"] += int(nav.get("shared_queries") or 0)  # ACH-1310 patch only; absent otherwise
            if nav.get("unavailable"):
                row["unavailable"] = str(nav["unavailable"])
                unavailable[row["unavailable"]] += 1
            seen = set()
            for entry in nav.get("entries") or []:
                uid = _uid(entry.get("unit"))
                status = str(entry.get("status") or "")
                row["entries"] += 1
                if uid is not None:
                    units.add(uid)
                if status == "selected" and uid not in borrowed:
                    row["cache_misses"] += 1
                if status == SEARCH_DEFERRED:
                    row["search_deferred"] += 1
                if status == REFRESH_DEFERRED or entry.get("selection_refresh_deferred"):
                    row["refresh_deferred"] += 1
                if status in BLOCKED_STATUSES:
                    row["blocked_navigation"] += 1
                if status in HOLD_STATUSES:
                    row[status] += 1
                if uid is None or uid in seen:
                    continue
                seen.add(uid)
                state = unit_state[uid]
                state["appearances"] += 1
                if status == SEARCH_DEFERRED:
                    state["deferred"] += 1
                    state["run"] += 1
                    state["max_run"] = max(state["max_run"], state["run"])
                else:
                    state["run"] = 0
                    if status in SERVED_STATUSES or entry.get("choice") is not None:
                        state["served"] += 1
        for pos in slot["positioning"]:
            blocked = pos.get("blocked_units") or []
            row["blocked_positioning"] += len(blocked)
            for uid in blocked:
                units.add(_uid(uid))
            for station in pos.get("stations") or []:
                if isinstance(station, (list, tuple)) and station:
                    units.add(_uid(station[0]))
        # Budget reached: the 32-search ceiling was consumed. Exhausted: that
        # ceiling demonstrably left a unit without a route this pass.
        row["budget_reached"] = row["searches"] >= cap
        row["budget_exhausted"] = row["search_deferred"] > 0
        if row["entries"] or row["blocked_positioning"] or row["unavailable"]:
            per_pass.append(row)
        for field in ("entries", "searches", "cache_hits", "cache_misses", "search_deferred", "refresh_deferred",
                      "blocked_navigation", "blocked_positioning", "shared_queries", "spacing_wait",
                      "spacing_wait_cascade"):
            totals[field] += row[field]
        totals["budget_reached_passes"] += int(row["budget_reached"])
        totals["budget_exhausted_passes"] += int(row["budget_exhausted"])
    nav_passes = [p for p in per_pass if p["entries"] or p["unavailable"]]
    size = len(units)
    lo, hi = size_range
    holds = totals["spacing_wait"] + totals["spacing_wait_cascade"]
    never_served = sorted(u for u, s in unit_state.items() if s["deferred"] and not s["served"])
    return {
        "name": name,
        "unit_count": size,
        "size_bucket": _bucket(size),
        "in_scope": lo <= size <= hi,
        "cap": cap,
        "passes": len(per_pass),
        "navigation_passes": len(nav_passes),
        "totals": dict(totals),
        "rates": {
            "budget_reached_pass_rate": _rate(totals["budget_reached_passes"], len(nav_passes)),
            "budget_exhausted_pass_rate": _rate(totals["budget_exhausted_passes"], len(nav_passes)),
            "search_deferred_entry_rate": _rate(totals["search_deferred"], totals["entries"]),
            "cache_miss_entry_rate": _rate(totals["cache_misses"], totals["entries"]),
            "navigation_blocked_entry_rate": _rate(totals["blocked_navigation"], totals["entries"]),
            "spacing_wait_hold_rate": _rate(totals["spacing_wait"], totals["entries"]),
            "spacing_wait_cascade_hold_rate": _rate(totals["spacing_wait_cascade"], totals["entries"]),
            "hold_rate": _rate(holds, totals["entries"]),
            "cascade_share_of_holds": _rate(totals["spacing_wait_cascade"], holds),
        },
        "peaks": {
            "max_searches_in_pass": max((p["searches"] for p in nav_passes), default=0),
            "max_search_deferred_in_pass": max((p["search_deferred"] for p in nav_passes), default=0),
            "max_hold_rate_in_pass": max((_rate(p["spacing_wait"] + p["spacing_wait_cascade"], p["entries"])
                                          for p in nav_passes), default=0.0),
            "max_blocked_positioning_in_pass": max((p["blocked_positioning"] for p in per_pass), default=0),
        },
        "starvation": {
            "units_ever_deferred": sum(1 for s in unit_state.values() if s["deferred"]),
            "units_never_served_after_deferral": len(never_served),
            "never_served_units": never_served[:32],
            "max_consecutive_deferrals": max((s["max_run"] for s in unit_state.values()), default=0),
        },
        "unavailable_reasons": dict(unavailable),
        "per_pass": per_pass,
    }


def _bucket(size):
    for lo, hi in SIZE_BUCKETS:
        if lo <= size <= hi:
            return f"{lo}-{hi}" if lo else f"<=32"
    return ">128"


def _open_text(path):
    if path.suffix == ".gz":
        return gzip.open(path, "rt", encoding="utf-8")
    return path.open("r", encoding="utf-8")


def load_decisions(path):
    """Load decision rows and a case name from a .json/.jsonl/.gz trace file."""
    path = Path(path)
    base = path.name[:-3] if path.suffix == ".gz" else path.name
    with _open_text(path) as handle:
        text = handle.read()
    if base.endswith(".jsonl"):
        decisions = []
        for line in text.splitlines():
            line = line.strip()
            if line:
                decisions.extend(extract_decisions(json.loads(line)))
        return path.stem, decisions
    obj = json.loads(text)
    name = obj.get("name") if isinstance(obj, dict) and isinstance(obj.get("name"), str) else path.stem
    return name, extract_decisions(obj)


def discover(paths):
    for raw in paths:
        path = Path(raw)
        if path.is_dir():
            yield from sorted(p for p in path.rglob("*") if p.is_file() and
                              p.name.endswith((".json", ".jsonl", ".json.gz", ".jsonl.gz")))
        else:
            yield path


def analyze_paths(paths, *, cap=DEFAULT_CAP, size_range=DEFAULT_SIZE_RANGE):
    cases, skipped = [], []
    for path in discover(paths):
        try:
            name, decisions = load_decisions(path)
        except (OSError, ValueError) as error:
            skipped.append({"path": str(path), "reason": f"unreadable: {error}"})
            continue
        case = analyze_decisions(decisions, name=name, cap=cap, size_range=size_range)
        if not case["passes"]:
            skipped.append({"path": str(path), "reason": "no terrain_navigation or combat_positioning events"})
            continue
        case["path"] = str(path)
        cases.append(case)
    return {"format": FORMAT, "schema_version": 1, "cap": cap, "size_range": list(size_range),
            "cases": cases, "skipped": skipped}


def format_text(report):
    lines = [f"{report['format']} cap={report['cap']} scope={report['size_range'][0]}..{report['size_range'][1]} units"]
    header = (f"{'case':32} {'units':>5} {'passes':>6} {'reach%':>7} {'exhaust%':>8} {'defer%':>7} "
              f"{'hold%':>6} {'casc%':>6} {'blk-nav%':>8} {'blk-pos':>7} {'maxrun':>6}")
    lines.append(header)
    for case in sorted(report["cases"], key=lambda c: (c["unit_count"], c["name"])):
        r, t = case["rates"], case["totals"]
        mark = "" if case["in_scope"] else "  (outside scope)"
        lines.append(
            f"{case['name'][:32]:32} {case['unit_count']:5d} {case['navigation_passes']:6d} "
            f"{100 * r['budget_reached_pass_rate']:7.1f} {100 * r['budget_exhausted_pass_rate']:8.1f} "
            f"{100 * r['search_deferred_entry_rate']:7.1f} {100 * r['spacing_wait_hold_rate']:6.1f} "
            f"{100 * r['spacing_wait_cascade_hold_rate']:6.1f} {100 * r['navigation_blocked_entry_rate']:8.1f} "
            f"{t.get('blocked_positioning', 0):7d} {case['starvation']['max_consecutive_deferrals']:6d}{mark}")
    for skipped in report["skipped"]:
        lines.append(f"skipped {skipped['path']}: {skipped['reason']}")
    return "\n".join(lines)


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("paths", nargs="+", help="trace files or directories (.json, .jsonl, .gz)")
    parser.add_argument("--cap", type=int, default=DEFAULT_CAP,
                        help="route-search cap per navigation pass (MAX_SEARCHES in terrain_navigation.rs)")
    parser.add_argument("--min-units", type=int, default=DEFAULT_SIZE_RANGE[0])
    parser.add_argument("--max-units", type=int, default=DEFAULT_SIZE_RANGE[1])
    parser.add_argument("--json", dest="json_out", help="write the full report (with per-pass rows) here")
    parser.add_argument("--no-per-pass", action="store_true", help="omit per-pass rows from --json output")
    args = parser.parse_args(argv)
    if args.cap < 1 or args.min_units > args.max_units:
        parser.error("require --cap >= 1 and --min-units <= --max-units")
    report = analyze_paths(args.paths, cap=args.cap, size_range=(args.min_units, args.max_units))
    print(format_text(report))
    if args.json_out:
        out = report
        if args.no_per_pass:
            out = dict(report, cases=[{k: v for k, v in c.items() if k != "per_pass"} for c in report["cases"]])
        Path(args.json_out).write_text(json.dumps(out, indent=2, sort_keys=True) + "\n", encoding="utf-8")
    return 0


if __name__ == "__main__":
    sys.exit(main())
