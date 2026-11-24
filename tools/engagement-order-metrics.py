#!/usr/bin/env python3
"""ACH-1034 / ACH-1299 offline engagement-order metrics from ach-runner captures.

Reads replay.json (and the catalog for resource cost) and emits versioned
analysis only without modifying captures.

Timebase & bounds conventions:
- When frames carry integer ``tick`` values, native ticks are used
  (``timebase = "native_tick"``) and monotonic non-decreasing unique ticks are
  enforced.
- Legacy captures that omit ``tick`` on every frame require explicit legacy
  index-as-tick handling and are labeled ``timebase = "legacy_frame_index"``
  (never unlabeled as native ticks). Mixed presence of ``tick`` is refused.
- Sampled captures cannot prove exact inter-frame event ticks or continuous
  exposure between frames. Event fields record both the observation tick
  (upper bound) and ``{after_tick, by_tick, exact}`` bounds; exposure reports
  both ``backward_hold`` integrated tick estimates and ``{min, max}`` bounds.
- Unit classes are an analysis-time convenience on the friendly roster, never a
  runtime input: short = weapon range <= SHORT_RANGE, long = weapon range >=
  LONG_RANGE.
- "Exposed" means inside a live armed enemy unit's weapon range (centre
  distance, no margin); it says nothing about being hit.
- Shots, hits, and damage are distinct: ``shots_fired`` records cumulative
  weapon-mount launch events (absent -> null/unknown); ``observed_damage_taken``
  sums sampled own-unit health drops; ``confirmed_hits`` is null because
  ReplayCapture does not record hit attribution.
"""
from __future__ import annotations

import argparse
import json
import sys
import report_output
import math
from pathlib import Path
from typing import Any

SCHEMA = "ach-engagement-order-metrics-v2"
SHORT_RANGE = 200.0
LONG_RANGE = 300.0
EXPOSURE_APPROX_METHOD = "backward_hold"


def _dist(p: dict[str, Any], q: dict[str, Any]) -> float:
    return math.hypot(p["x"] - q["x"], p["z"] - q["z"])


def _is_int_tick(value: Any) -> bool:
    return isinstance(value, int) and not isinstance(value, bool)


def _extract_frame_ticks(frames: list[dict[str, Any]], allow_legacy_index: bool = True) -> tuple[list[int], str]:
    if not frames:
        raise ValueError("replay contains no frames")
    has_tick = ["tick" in frame and frame["tick"] is not None for frame in frames]
    if all(has_tick):
        ticks: list[int] = []
        for index, frame in enumerate(frames):
            tick = frame["tick"]
            if not _is_int_tick(tick) or tick < 0:
                raise ValueError(f"frame {index} has invalid native tick: {tick!r}")
            if ticks:
                if tick == ticks[-1]:
                    raise ValueError(f"duplicate native tick {tick} at frame {index}")
                if tick < ticks[-1]:
                    raise ValueError(f"nonmonotonic native tick {tick} after {ticks[-1]} at frame {index}")
            ticks.append(tick)
        return ticks, "native_tick"
    if any(has_tick):
        raise ValueError("mixed timebase: some frames carry 'tick' and others omit it")
    if not allow_legacy_index:
        raise ValueError("legacy capture omits frame 'tick' and legacy_frame_index is disabled")
    return list(range(len(frames))), "legacy_frame_index"


def _make_bounds(after_tick: int | None, by_tick: int) -> dict[str, Any]:
    exact = after_tick is not None and (by_tick - after_tick) == 1
    return {"after_tick": after_tick, "by_tick": by_tick, "exact": exact}


def _parse_shots(raw_shots: Any) -> list[int] | None:
    if raw_shots is None:
        return None
    if not isinstance(raw_shots, list) or len(raw_shots) == 0:
        return None
    parsed: list[int] = []
    for item in raw_shots:
        if not _is_int_tick(item) or item < 0:
            return None
        parsed.append(item)
    return parsed


def _exposure_bounds(
    presence_ticks: list[int],
    exposed_flags: list[bool],
    all_ticks: list[int],
    cutoff_tick: int | None = None,
) -> dict[str, Any]:
    """Compute sample count, backward-hold approx ticks, and [min, max] bounds."""
    samples = 0
    approx = 0
    min_ticks = 0
    presence_map = dict(zip(presence_ticks, exposed_flags))
    tick_to_pos = {t: idx for idx, t in enumerate(all_ticks)}

    for tick, is_exp in zip(presence_ticks, exposed_flags):
        if cutoff_tick is not None and tick >= cutoff_tick:
            continue
        if not is_exp:
            continue
        global_idx = tick_to_pos[tick]
        prev_global_tick = all_ticks[global_idx - 1] if global_idx > 0 else None
        dt_prev = (tick - prev_global_tick) if prev_global_tick is not None else 1
        samples += 1
        min_ticks += 1
        approx += dt_prev

    exact_max = 0
    for g_idx, g_tick in enumerate(all_ticks):
        if cutoff_tick is not None and g_tick >= cutoff_tick:
            break
        cur_exp = presence_map.get(g_tick)
        if cur_exp is not False:
            exact_max += 1
        if g_idx + 1 < len(all_ticks):
            nxt_tick = all_ticks[g_idx + 1]
            if nxt_tick - g_tick > 1:
                # Neither endpoint rules out entering and leaving exposure
                # between observations. Every unsampled interior tick is unknown.
                end_interior = nxt_tick - 1
                if cutoff_tick is not None:
                    end_interior = min(end_interior, cutoff_tick - 1)
                if end_interior >= g_tick + 1:
                    exact_max += end_interior - g_tick

    return {
        "samples": samples,
        "approx_ticks": approx,
        "min_ticks": min_ticks,
        "max_ticks": exact_max,
    }


def analyze(
    replay: dict[str, Any],
    catalog: dict[str, Any],
    side: int = 0,
    allow_legacy_index: bool = True,
) -> dict[str, Any]:
    frames = replay.get("frames") or []
    ticks, timebase = _extract_frame_ticks(frames, allow_legacy_index=allow_legacy_index)
    first_tick = ticks[0]

    roster: dict[str, dict[str, Any]] = {}
    anomalies: list[str] = []
    if timebase == "legacy_frame_index":
        anomalies.append("legacy_frame_index_timebase: frames omit native 'tick'; indices used as proxy")

    # Per-unit state tracked across the full episode (supporting late spawns and reappearance).
    last_seen_tick: dict[str, int] = {}
    last_alive_tick: dict[str, int] = {}
    first_shot: dict[str, int] = {}
    first_shot_bounds: dict[str, dict[str, Any]] = {}
    first_exposed: dict[str, int] = {}
    first_exposed_bounds: dict[str, dict[str, Any]] = {}
    presence_ticks: dict[str, list[int]] = {}
    exposed_flags: dict[str, list[bool]] = {}
    prev_shots_by_uid: dict[str, list[int]] = {}
    prev_shots_tick: dict[str, int] = {}
    latest_shots_by_uid: dict[str, list[int]] = {}
    prev_health_by_uid: dict[str, float] = {}
    observed_damage_by_uid: dict[str, float] = {}
    health_seen_by_uid: dict[str, bool] = {}

    # Absence / death / sensor-only disappearance tracking.
    active_missing_since: dict[str, tuple[int, int, bool]] = {}  # uid -> (last_alive, first_absent, seen_in_referee)
    reappeared_uids: set[str] = set()
    sensor_disappearance_events: list[dict[str, Any]] = []
    contact_ids_by_frame: set[str] = set()
    removed_contacts: list[dict[str, Any]] = []
    confirmed_death_bounds: dict[str, dict[str, Any]] = {}

    for idx, (tick, frame) in enumerate(zip(ticks, frames)):
        prev_frame_tick = ticks[idx - 1] if idx > 0 else None
        actors = frame.get("actors") or []
        own_actor = next((a for a in actors if a.get("side") == side), None)
        own = list(own_actor.get("units") or []) if own_actor else []
        foes = [u for a in actors if a.get("side") != side for u in (a.get("units") or [])]

        # Track actor contacts separately; removed contacts are sensor disappearance, never deaths.
        if own_actor is not None:
            curr_contacts = {c.get("id") for c in (own_actor.get("contacts") or []) if c.get("id") is not None}
            gone_contacts = sorted(cid for cid in contact_ids_by_frame if cid not in curr_contacts)
            for cid in gone_contacts:
                removed_contacts.append({"contact_id": cid, "removed_by_tick": tick, "after_tick": prev_frame_tick})
            contact_ids_by_frame = curr_contacts

        referee_units_by_id: dict[str, dict[str, Any]] | None = None
        if isinstance(frame.get("referee"), dict) and isinstance(frame["referee"].get("units"), list):
            referee_units_by_id = {
                u["id"]: u for u in frame["referee"]["units"] if u.get("side") == side and u.get("id") is not None
            }

        present_own_ids: set[str] = set()
        armed = [
            e
            for e in foes
            if (e.get("health") is not None and e["health"] > 0)
            and (e.get("range") is not None and e["range"] > 0)
            and e.get("position") is not None
        ]

        for u in own:
            uid = u.get("id")
            if uid is None:
                continue
            present_own_ids.add(uid)
            defn = u.get("definition")
            rng = u.get("range")

            if uid not in roster:
                roster[uid] = {
                    "definition": defn,
                    "range": rng,
                    "first_seen_tick": tick,
                    "spawned_after_start": tick > first_tick,
                }
            else:
                if roster[uid]["definition"] is None and defn is not None:
                    roster[uid]["definition"] = defn
                if roster[uid]["range"] is None and rng is not None:
                    roster[uid]["range"] = rng

            # If unit was temporarily absent earlier and reappeared, record sensor/temporary absence, not death.
            if uid in active_missing_since:
                last_alive, first_absent, _ = active_missing_since.pop(uid)
                confirmed_death_bounds.pop(uid, None)
                reappeared_uids.add(uid)
                sensor_disappearance_events.append(
                    {
                        "unit_id": uid,
                        "last_seen_tick": last_alive,
                        "absent_at_tick": first_absent,
                        "reappeared_at_tick": tick,
                        "reason": "reappeared_later",
                    }
                )

            # Shots / multiple mounts.
            parsed_shots = _parse_shots(u.get("shots_fired"))
            if parsed_shots is not None:
                prev_shots = prev_shots_by_uid.get(uid)
                if prev_shots is None:
                    if sum(parsed_shots) > 0:
                        first_shot.setdefault(uid, tick)
                        first_shot_bounds.setdefault(uid, _make_bounds(None, tick))
                else:
                    if len(parsed_shots) != len(prev_shots) or any(c < p for c, p in zip(parsed_shots, prev_shots)):
                        anomalies.append(f"nonmonotonic_shots_fired:{uid}@tick={tick}")
                    if sum(parsed_shots) > 0 and uid not in first_shot:
                        first_shot[uid] = tick
                        first_shot_bounds[uid] = _make_bounds(prev_shots_tick.get(uid), tick)
                prev_shots_by_uid[uid] = parsed_shots
                prev_shots_tick[uid] = tick
                latest_shots_by_uid[uid] = parsed_shots

            # Sampled own-unit damage taken (health decreases only; never inferred as hits).
            health = u.get("health")
            if isinstance(health, (int, float)) and not isinstance(health, bool) and math.isfinite(health):
                health_seen_by_uid[uid] = True
                if uid in prev_health_by_uid and health < prev_health_by_uid[uid]:
                    observed_damage_by_uid[uid] = observed_damage_by_uid.get(uid, 0.0) + (prev_health_by_uid[uid] - health)
                prev_health_by_uid[uid] = float(health)

            # Exposure relative to live armed foes.
            pos = u.get("position")
            is_exposed = bool(
                pos is not None
                and any(_dist(pos, e["position"]) <= e["range"] for e in armed)
            )
            presence_ticks.setdefault(uid, []).append(tick)
            exposed_flags.setdefault(uid, []).append(is_exposed)
            if is_exposed and uid not in first_exposed:
                first_exposed[uid] = tick
                # Unexposed intermediate samples cannot rule out an earlier
                # brief exposure. Only the capture's initial sample bounds the
                # first event from below, when this unit was present there.
                prior = first_tick if roster[uid]['first_seen_tick'] == first_tick and tick > first_tick else None
                first_exposed_bounds[uid] = _make_bounds(prior, tick)

            last_seen_tick[uid] = tick
            last_alive_tick[uid] = tick

        # Check previously discovered units that are currently absent from own actor units.
        for uid in roster:
            if uid in present_own_ids:
                continue
            ref_unit = referee_units_by_id.get(uid) if referee_units_by_id is not None else None
            alive_in_ref = bool(
                ref_unit is not None
                and isinstance(ref_unit.get("health"), (int, float))
                and ref_unit["health"] > 0
            )
            if referee_units_by_id is not None:
                if alive_in_ref:
                    last_alive_tick[uid] = tick
                    confirmed_death_bounds.pop(uid, None)
                elif uid not in confirmed_death_bounds:
                    # RefereeView is a complete native roster. Its absence or
                    # nonpositive health confirms death; missing referee metadata
                    # does not. A later alive referee sample can narrow the bound.
                    if ref_unit is None or (
                        isinstance(ref_unit.get("health"), (int, float))
                        and ref_unit["health"] <= 0
                    ):
                        confirmed_death_bounds[uid] = _make_bounds(last_alive_tick[uid], tick)
            if uid not in active_missing_since:
                active_missing_since[uid] = (last_seen_tick[uid], tick, alive_in_ref)
                if alive_in_ref:
                    sensor_disappearance_events.append(
                        {
                            "unit_id": uid,
                            "last_seen_tick": last_seen_tick[uid],
                            "absent_at_tick": tick,
                            "reason": "present_alive_in_referee",
                        }
                    )
            else:
                la, fa, seen_ref = active_missing_since[uid]
                active_missing_since[uid] = (la, fa, seen_ref or alive_in_ref)

    # Compute long-fire and short-exposure metrics using native ticks.
    long_fire_units = [
        uid for uid in first_shot if (roster[uid]["range"] or 0.0) >= LONG_RANGE
    ]
    first_long_fire = min((first_shot[uid] for uid in long_fire_units), default=None)
    first_long_fire_bounds = None
    if first_long_fire is not None:
        earliest_long_uid = min(long_fire_units, key=lambda uid: first_shot[uid])
        first_long_fire_bounds = first_shot_bounds.get(earliest_long_uid)

    short_units = [
        uid for uid, meta in roster.items() if meta["range"] is not None and 0 < meta["range"] <= SHORT_RANGE
    ]
    short_first_ticks = [first_exposed[uid] for uid in short_units if uid in first_exposed]
    first_short_exposure = min(short_first_ticks) if short_first_ticks else None
    first_short_exposure_bounds = None
    if first_short_exposure is not None:
        earliest_short_uid = min((uid for uid in short_units if uid in first_exposed), key=lambda uid: first_exposed[uid])
        first_short_exposure_bounds = first_exposed_bounds.get(earliest_short_uid)

    short_samples_before = 0
    short_approx_before = 0
    short_min_before = 0
    short_max_before = 0
    for uid in short_units:
        exp_summary = _exposure_bounds(
            presence_ticks.get(uid, []),
            exposed_flags.get(uid, []),
            ticks,
            cutoff_tick=first_long_fire,
        )
        short_samples_before += exp_summary["samples"]
        short_approx_before += exp_summary["approx_ticks"]
        short_min_before += exp_summary["min_ticks"]
        short_max_before += exp_summary["max_ticks"]

    units_out: dict[str, dict[str, Any]] = {}
    confirmed_dead_costs: list[float | None] = []
    total_shots_available = False
    total_shots_launched = 0
    total_damage_available = False
    total_observed_damage = 0.0

    for uid, meta in roster.items():
        name = meta["definition"]
        rng = meta["range"]
        full_exp = _exposure_bounds(presence_ticks.get(uid, []), exposed_flags.get(uid, []), ticks)

        # Absence without a complete current referee roster remains uncertain.
        died_tick: int | None = None
        died_bounds: dict[str, Any] | None = None
        status = "alive_at_end"
        if uid in active_missing_since:
            last_alive, first_absent, seen_alive_in_ref = active_missing_since[uid]
            if uid in confirmed_death_bounds:
                died_bounds = confirmed_death_bounds[uid]
                died_tick = died_bounds["by_tick"]
                status = "absent_through_end_referee_confirmed"
            elif seen_alive_in_ref and last_alive_tick[uid] == ticks[-1]:
                status = "sensor_only_disappearance"
            else:
                status = "absent_through_end_unknown"
        elif uid in reappeared_uids:
            status = "reappeared_alive_at_end"

        metal_cost = catalog.get(name, {}).get("metal_cost") if name is not None else None
        if died_tick is not None:
            confirmed_dead_costs.append(metal_cost)

        shots_vec = latest_shots_by_uid.get(uid)
        shots_launched = sum(shots_vec) if shots_vec is not None else None
        if shots_launched is not None:
            total_shots_available = True
            total_shots_launched += shots_launched

        dmg = observed_damage_by_uid.get(uid, 0.0) if health_seen_by_uid.get(uid) else None
        if dmg is not None:
            total_damage_available = True
            total_observed_damage += dmg

        units_out[uid] = {
            "definition": name,
            "range": rng,
            "first_seen_tick": meta["first_seen_tick"],
            "last_seen_tick": last_seen_tick[uid],
            "spawned_after_start": meta["spawned_after_start"],
            "status": status,
            "first_exposed": first_exposed.get(uid),
            "first_exposed_bounds": first_exposed_bounds.get(uid),
            "first_shot": first_shot.get(uid),
            "first_shot_bounds": first_shot_bounds.get(uid),
            "shots_launched": shots_launched,
            "shots_by_mount": shots_vec,
            "mount_count": len(shots_vec) if shots_vec is not None else None,
            "confirmed_hits": None,
            "observed_damage_taken": dmg,
            "exposed_samples": full_exp["samples"],
            "exposed_ticks": full_exp["approx_ticks"],
            "exposed_ticks_bounds": {
                "min": full_exp["min_ticks"],
                "max": full_exp["max_ticks"],
                "approx": full_exp["approx_ticks"],
                "method": EXPOSURE_APPROX_METHOD,
            },
            "died": died_tick,
            "died_bounds": died_bounds,
            "metal": metal_cost,
        }

    outcomes = replay.get("summary", {}).get("outcomes") or []
    outcome = next((o for o in outcomes if o.get("side") == side), {})
    final_tick = replay.get("final_tick")
    if final_tick is None:
        final_tick = replay.get("verified_ticks", ticks[-1])

    unknown_losses = any(u["status"] == "absent_through_end_unknown" for u in units_out.values())
    metal_lost = None if unknown_losses or any(m is None for m in confirmed_dead_costs) else sum(confirmed_dead_costs)

    return {
        "schema": SCHEMA,
        "timebase": timebase,
        "exposure_integration_method": EXPOSURE_APPROX_METHOD,
        "sample_stride": replay.get("sample_stride"),
        "side": side,
        "success": outcome.get("success"),
        "losses": outcome.get("losses"),
        "first_tick": first_tick,
        "final_tick": final_tick,
        "frame_count": len(frames),
        "metal_lost": metal_lost,
        "first_long_fire": first_long_fire,
        "first_long_fire_bounds": first_long_fire_bounds,
        "first_short_exposure": first_short_exposure,
        "first_short_exposure_bounds": first_short_exposure_bounds,
        "short_exposed_samples_before_long_fire": short_samples_before,
        "short_exposed_ticks_before_long_fire": short_approx_before,
        "short_exposed_ticks_before_long_fire_bounds": {
            "min": short_min_before,
            "max": short_max_before,
            "approx": short_approx_before,
            "method": EXPOSURE_APPROX_METHOD,
        },
        "total_shots_launched": total_shots_launched if total_shots_available else None,
        "confirmed_hits": None,
        "total_observed_damage_taken": total_observed_damage if total_damage_available else None,
        "sensor_disappearance_events": sensor_disappearance_events,
        "removed_contacts": removed_contacts,
        "anomalies": anomalies,
        "units": units_out,
    }


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("runs", nargs="+", help="run directories holding replay.json")
    parser.add_argument("--catalog", required=True)
    parser.add_argument("--side", type=int, default=0, choices=(0, 1))
    parser.add_argument(
        "--strict-timebase",
        action="store_true",
        help="Refuse legacy captures that omit native frame ticks.",
    )
    parser.add_argument(
        "--output",
        type=Path,
        default=None,
        help="Optional separate JSON report file path (never modifies input replay.json).",
    )
    parser.add_argument("--replace-existing", action="store_true",
                        help="Explicitly replace a separate existing report; source protection still applies.")
    args = parser.parse_args(argv)
    guard = dict(protected_roots=[Path(run) for run in args.runs],
                 protected_files=[Path(args.catalog)], replace_existing=args.replace_existing)
    try:
        report_output.check_destinations([("--output", args.output, None)], **guard)
    except report_output.ReportOutputError as exc:
        print(f"report output refused: {exc}", file=sys.stderr)
        return 2
    catalog = json.loads(Path(args.catalog).read_text(encoding="utf-8"))["unit_catalog"]
    reports = []
    for run in args.runs:
        replay = json.loads((Path(run) / "replay.json").read_text(encoding="utf-8"))
        result = analyze(replay, catalog, args.side, allow_legacy_index=not args.strict_timebase)
        summary_row = dict(run=str(run), **{k: v for k, v in result.items() if k != "units"})
        reports.append(dict(run=str(run), **result))
        print(json.dumps(summary_row))
    if args.output is not None:
        try:
            report_output.publish_reports([("--output", args.output, json.dumps(reports, indent=2) + "\n")],
                                          **guard)
        except report_output.ReportOutputError as exc:
            print(f"report output refused: {exc}", file=sys.stderr)
            return 2
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
