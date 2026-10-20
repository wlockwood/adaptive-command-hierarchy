#!/usr/bin/env python3
"""Measure sampled motion and command churn in ACH replay artifacts.

Uses only the Python standard library. Replay motion is sampled, so reported
turns are observed direction reversals and can miss turns between samples.
"""
from __future__ import annotations

import argparse
import json
import math
import sys
import tempfile
from collections import Counter, defaultdict
from pathlib import Path
from typing import Any

MIN_SEGMENT_DISPLACEMENT = 8.0
MOVEMENT_WINDOW_TICKS = 8
MOTION_REVERSAL_DEGREES = 120.0
DESTINATION_BEARING_FLIP_DEGREES = 90.0
DESTINATION_CHANGE_EPSILON = 1.0


def angle_degrees(a: tuple[float, float], b: tuple[float, float]) -> float:
    dot = a[0] * b[0] + a[1] * b[1]
    denom = math.hypot(*a) * math.hypot(*b)
    if not denom:
        return 0.0
    return math.degrees(math.acos(max(-1.0, min(1.0, dot / denom))))


def run_assertions() -> None:
    assert round(angle_degrees((1, 0), (-1, 0))) == 180
    assert round(angle_degrees((1, 0), (0, 1))) == 90
    # Controlled positions: east, east, west; 10-unit segments exceed cutoff.
    points = [(0, 0), (10, 0), (20, 0), (10, 0)]
    vectors = [(b[0] - a[0], b[1] - a[1]) for a, b in zip(points, points[1:])]
    qualifying = [v for v in vectors if math.hypot(*v) >= MIN_SEGMENT_DISPLACEMENT]
    assert sum(angle_degrees(x, y) >= MOTION_REVERSAL_DEGREES
               for x, y in zip(qualifying, qualifying[1:])) == 1
    assert math.hypot(3, 4) < MIN_SEGMENT_DISPLACEMENT
    destinations = [(10.0, 0.0), (10.5, 0.0), (0.0, 10.0), (0.0, -10.0)]
    changed = [b for a, b in zip(destinations, destinations[1:])
               if math.dist(a, b) > DESTINATION_CHANGE_EPSILON]
    assert len(changed) == 2
    assert angle_degrees((1, 0), (-1, 1)) > DESTINATION_BEARING_FLIP_DEGREES
    action_types = ["move", "cancel", "move", "move"]
    assert sum({a, b} == {"move", "cancel"} for a, b in zip(action_types, action_types[1:])) == 2
    plans = ["direct", "direct", "flank", "withdraw"]
    assert sum(a != b for a, b in zip(plans, plans[1:])) == 2
    with tempfile.TemporaryDirectory(prefix="ach-movement-check-") as temp:
        run = Path(temp)
        anchors = [(0, 0.0), (8, 20.0), (16, 40.0), (24, 20.0), (32, 0.0), (40, 0.0)]
        frames = []
        for tick in range(0, 41, 2):
            start = max(i for i, (at, _) in enumerate(anchors) if at <= tick)
            at, x = anchors[start]
            next_at, next_x = anchors[min(start + 1, len(anchors) - 1)]
            fraction = 0.0 if next_at == at else (tick - at) / (next_at - at)
            px = x + (next_x - x) * fraction
            frames.append({"tick": tick, "actors": [{"side": 0, "units": [{
                "id": "4294967296", "active": True, "position": {"x": px, "z": 0.0}
            }]}]})
        replay = {"schema_version": 1, "name": "synthetic-movement-check", "final_tick": 40,
                  "sample_stride": 2, "frames": frames}
        replay_path = run / "replay.json"
        replay_path.write_text(json.dumps(replay), encoding="utf-8")
        decisions = [
            {"side": 0, "tick": 0, "issued": [{"command": {"kind": "combat_intent", "unit": 4294967296,
                                                                     "destination": {"x": 100.0, "z": 0.0}}}],
             "events": [{"tier": "platoon", "event": "platoon_plan", "detail": '{"plan":"direct"}'}]},
            {"side": 0, "tick": 1, "issued": [{"command": {"kind": "combat_intent", "unit": 4294967296,
                                                                     "destination": {"x": -100.0, "z": 100.0}}}],
             "events": [{"tier": "platoon", "event": "platoon_plan", "detail": '{"plan":"flank"}'}]},
        ]
        (run / "decisions.jsonl").write_text("".join(json.dumps(row) + "\n" for row in decisions), encoding="utf-8")
        actions = [
            {"side": 0, "sequence": 1, "apply_at_tick": 0,
             "action": {"type": "move", "entities": [{"slot": 0, "generation": 1}]}},
            {"side": 0, "sequence": 2, "apply_at_tick": 1,
             "action": {"type": "cancel", "target": {"kind": "orders", "entity": {"slot": 0, "generation": 1}}}},
        ]
        (run / "actions.jsonl").write_text("".join(json.dumps(row) + "\n" for row in actions), encoding="utf-8")
        side = analyze(run)["sides"]["0"]
        assert side["movement"]["direction_reversals"] == 1
        assert side["destination_changes"] == 1
        assert side["destination_bearing_flips_over_90deg"] == 1
        assert side["destination_position_coverage"] == {
            "exact_sample_frames": 1,
            "preceding_sample_frames_within_stride": 1,
            "missing_or_stale_frames": 0,
        }
        assert side["plan_switches"] == 1
        assert side["actions"]["side_global_adjacent_move_cancel_transitions"] == 1
        assert side["actions"]["per_unit_adjacent_move_cancel_alternations"] == 1
    with tempfile.TemporaryDirectory(prefix="ach-movement-slot-reuse-check-") as temp:
        run = Path(temp)
        replay = {
            "schema_version": 1,
            "name": "synthetic-slot-reuse-check",
            "final_tick": 1,
            "sample_stride": 1,
            "frames": [
                {"tick": 0, "actors": [{"side": 0, "units": [{
                    "id": "4294967296", "active": True,
                    "position": {"x": 10.0, "z": 10.0},
                }]}]},
                {"tick": 1, "actors": [{"side": 0, "units": [{
                    "id": "8589934592", "active": True,
                    "position": {"x": 20.0, "z": 10.0},
                }]}]},
            ],
        }
        (run / "replay.json").write_text(json.dumps(replay), encoding="utf-8")
        (run / "decisions.jsonl").write_text("", encoding="utf-8")
        actions = [
            {"side": 0, "sequence": 1, "apply_at_tick": 0,
             "action": {"type": "move", "entities": [{"slot": 0, "generation": 1}]}},
            {"side": 0, "sequence": 2, "apply_at_tick": 1,
             "action": {"type": "cancel", "target": {"kind": "orders", "entity": {"slot": 0, "generation": 2}}}},
        ]
        (run / "actions.jsonl").write_text("".join(json.dumps(row) + "\n" for row in actions), encoding="utf-8")
        side = analyze(run)["sides"]["0"]
        assert side["actions"]["side_global_adjacent_move_cancel_transitions"] == 1
        assert side["actions"]["per_unit_adjacent_move_cancel_alternations"] == 0
        assert side["actions"]["per_unit"] == {
            "4294967296": {"move": 1, "cancel": 0, "adjacent_move_cancel_alternations": 0},
            "8589934592": {"move": 0, "cancel": 1, "adjacent_move_cancel_alternations": 0},
        }


def read_jsonl(path: Path) -> list[dict[str, Any]]:
    with path.open(encoding="utf-8") as f:
        return [json.loads(line) for line in f if line.strip()]


def position_map(frame: dict[str, Any], side: int) -> dict[str, tuple[float, float]]:
    out: dict[str, tuple[float, float]] = {}
    for actor in frame.get("actors", []):
        if actor.get("side") != side:
            continue
        for unit in actor.get("units", []):
            if not unit.get("active", True):
                continue
            p = unit.get("position") or {}
            if "x" in p and "z" in p:
                out[str(unit["id"])] = (float(p["x"]), float(p["z"]))
    return out


def parse_detail(detail: Any) -> dict[str, Any] | None:
    if not isinstance(detail, str):
        return None
    try:
        obj = json.loads(detail)
        return obj if isinstance(obj, dict) else None
    except json.JSONDecodeError:
        return None


def analyze(run_dir: Path, side_filter: int | None = None) -> dict[str, Any]:
    replay_path = run_dir / "replay.json"
    decisions_path = run_dir / "decisions.jsonl"
    actions_path = run_dir / "actions.jsonl"
    for path in (replay_path, decisions_path, actions_path):
        if not path.is_file():
            raise ValueError(f"required artifact missing: {path}")
    replay = json.loads(replay_path.read_text(encoding="utf-8"))
    decisions = read_jsonl(decisions_path)
    actions = read_jsonl(actions_path)
    all_sides = sorted({int(d["side"]) for d in decisions} |
                       {int(a["side"]) for a in actions} |
                       {int(a["side"]) for frame in replay.get("frames", [])
                        for a in frame.get("actors", [])})
    sides = [side_filter] if side_filter is not None else all_sides
    frames = replay.get("frames", [])
    stride = int(replay.get("sample_stride", 1))
    tick_positions: dict[int, dict[int, dict[str, tuple[float, float]]]] = {}
    for frame in frames:
        tick = int(frame["tick"])
        tick_positions[tick] = {s: position_map(frame, s) for s in sides}

    result_sides: dict[str, Any] = {}
    for side in sides:
        segments: dict[str, list[tuple[int, tuple[float, float]]]] = defaultdict(list)
        samples: Counter[str] = Counter()
        alive_samples = 0
        for tick in sorted(tick_positions):
            pos = tick_positions[tick].get(side, {})
            alive_samples += len(pos)
            for unit_id, xy in pos.items():
                samples[unit_id] += 1
                segments[unit_id].append((tick, xy))
        motion_reversals = 0
        qualifying_segments = 0
        unit_motion: dict[str, dict[str, int]] = {}
        for unit_id, track in segments.items():
            vectors: list[tuple[int, int, tuple[float, float] | None]] = []
            by_tick = dict(track)
            ticks = sorted(by_tick)
            # Use non-overlapping fixed elapsed-time windows so sample_stride=1
            # and =2 runs have comparable thresholds. Keep unqualified/missing
            # windows in sequence so reversals cannot bridge a gap.
            if not ticks:
                continue
            all_ticks = sorted(t for t in tick_positions if t >= ticks[0])
            for start_tick in all_ticks:
                if (start_tick - ticks[0]) % MOVEMENT_WINDOW_TICKS:
                    continue
                end_tick = start_tick + MOVEMENT_WINDOW_TICKS
                if start_tick not in by_tick or end_tick not in by_tick:
                    vectors.append((start_tick, end_tick, None))
                    continue
                a, b = by_tick[start_tick], by_tick[end_tick]
                v = (b[0] - a[0], b[1] - a[1])
                vectors.append((start_tick, end_tick,
                                v if math.hypot(*v) >= MIN_SEGMENT_DISPLACEMENT else None))
            revs = sum(
                angle_degrees(a[2], b[2]) >= MOTION_REVERSAL_DEGREES
                for a, b in zip(vectors, vectors[1:])
                if a[2] is not None and b[2] is not None
                and a[1] == b[0]
            )
            qualifying_segments += sum(vector is not None for _, _, vector in vectors)
            motion_reversals += revs
            unit_motion[unit_id] = {"sampled_positions": samples[unit_id],
                                    "qualifying_displacement_segments": sum(vector is not None for _, _, vector in vectors),
                                    "direction_reversals": revs}

        dest_changes = dest_bearing_flips = issued_destinations = 0
        unit_dest: dict[str, dict[str, Any]] = defaultdict(
            lambda: {"destination_changes": 0, "bearing_flips_over_90deg": 0,
                     "bearing_comparisons": 0, "exact_position_frames": 0,
                     "preceding_sample_position_frames": 0, "missing_position_frames": 0})
        plan_events: list[tuple[int, str]] = []
        for d in decisions:
            if int(d.get("side", -1)) != side:
                continue
            tick = int(d.get("tick", 0))
            for issued in d.get("issued", []):
                cmd = issued.get("command", {})
                unit_id, dest = cmd.get("unit"), cmd.get("destination")
                if cmd.get("kind") != "combat_intent" or unit_id is None or not dest:
                    continue
                unit_id = str(unit_id)
                destxy = (float(dest["x"]), float(dest["z"]))
                issued_destinations += 1
                stats = unit_dest[unit_id]
                prior_tick = max((t for t in tick_positions if t <= tick), default=None)
                lag = tick - prior_tick if prior_tick is not None else None
                if lag == 0:
                    stats["exact_position_frames"] += 1
                elif lag is not None and lag <= stride:
                    stats["preceding_sample_position_frames"] += 1
                else:
                    stats["missing_position_frames"] += 1
                p = (tick_positions.get(prior_tick, {}).get(side, {}).get(unit_id)
                     if lag is not None and lag <= stride else None)
                previous = stats.get("_last_destination")
                if previous is not None and math.dist(previous, destxy) > DESTINATION_CHANGE_EPSILON:
                    stats["destination_changes"] += 1
                    dest_changes += 1
                    prev_bearing = stats.get("_last_bearing")
                    if prev_bearing is not None and p is not None:
                        bearing = (destxy[0] - p[0], destxy[1] - p[1])
                        stats["bearing_comparisons"] += 1
                        if angle_degrees(prev_bearing, bearing) > DESTINATION_BEARING_FLIP_DEGREES:
                            stats["bearing_flips_over_90deg"] += 1
                            dest_bearing_flips += 1
                stats["_last_destination"] = destxy
                stats["_last_bearing"] = (destxy[0] - p[0], destxy[1] - p[1]) if p is not None else None
            for event in d.get("events", []):
                if event.get("tier") == "platoon" and event.get("event") == "platoon_plan":
                    detail = parse_detail(event.get("detail"))
                    if detail and detail.get("plan") is not None:
                        plan_events.append((tick, str(detail["plan"])))
        plan_switches = 0
        prev_plan = None
        for _, plan in sorted(plan_events):
            if prev_plan is not None and plan != prev_plan:
                plan_switches += 1
            prev_plan = plan

        side_actions = sorted((a for a in actions if int(a.get("side", -1)) == side),
                              key=lambda a: (int(a.get("apply_at_tick", 0)), int(a.get("sequence", 0))))
        action_types = [str(a.get("action", {}).get("type", "unknown")) for a in side_actions]
        alternations = sum(a != b and {a, b} == {"move", "cancel"}
                           for a, b in zip(action_types, action_types[1:]))
        transitions = Counter(f"{a}->{b}" for a, b in zip(action_types, action_types[1:])
                             if a != b and {a, b} == {"move", "cancel"})
        side_unit_by_identity = {
            (int(unit["id"]) & 0xFFFFFFFF, int(unit["id"]) >> 32): str(unit["id"])
            for frame in frames
            for actor in frame.get("actors", []) if actor.get("side") == side
            for unit in actor.get("units", [])
        }
        unit_action_types: dict[str, list[str]] = defaultdict(list)
        for action_row, action_type in zip(side_actions, action_types):
            action = action_row.get("action", {})
            entities = action.get("entities") or []
            if action_type == "cancel":
                entity = (action.get("target") or {}).get("entity")
                entities = [entity] if entity else []
            for entity in entities:
                slot = entity.get("slot") if isinstance(entity, dict) else None
                generation = entity.get("generation") if isinstance(entity, dict) else None
                identity = (int(slot), int(generation)) if slot is not None and generation is not None else None
                if identity is not None and identity in side_unit_by_identity:
                    unit_action_types[side_unit_by_identity[identity]].append(action_type)
        per_unit_actions = {
            unit_id: {
                "move": types.count("move"),
                "cancel": types.count("cancel"),
                "adjacent_move_cancel_alternations": sum(
                    a != b and {a, b} == {"move", "cancel"}
                    for a, b in zip(types, types[1:])
                ),
            }
            for unit_id, types in unit_action_types.items()
        }
        per_unit_alternations = sum(
            item["adjacent_move_cancel_alternations"] for item in per_unit_actions.values()
        )
        result_sides[str(side)] = {
            "replay_samples": len(frames), "sample_stride_ticks": stride,
            "active_unit_sample_observations": alive_samples,
            "units_observed": len(segments),
            "movement": {"minimum_displacement_per_8_tick_window": MIN_SEGMENT_DISPLACEMENT,
                         "reversal_angle_degrees": MOTION_REVERSAL_DEGREES,
                         "qualifying_segments": qualifying_segments,
                         "direction_reversals": motion_reversals,
                         "reversals_per_100_segments": round(100 * motion_reversals / qualifying_segments, 3) if qualifying_segments else 0,
                         "per_unit": unit_motion},
            "issued_destinations": issued_destinations,
            "destination_changes": dest_changes,
            "destination_bearing_flips_over_90deg": dest_bearing_flips,
            "destination_bearing_comparisons": sum(v["bearing_comparisons"] for v in unit_dest.values()),
            "destination_position_coverage": {
                "exact_sample_frames": sum(v["exact_position_frames"] for v in unit_dest.values()),
                "preceding_sample_frames_within_stride": sum(v["preceding_sample_position_frames"] for v in unit_dest.values()),
                "missing_or_stale_frames": sum(v["missing_position_frames"] for v in unit_dest.values()),
            },
            "per_unit_destination_churn": {k: {field: value for field, value in v.items()
                                               if not field.startswith("_")}
                                            for k, v in unit_dest.items()},
            "plan_events": len(plan_events), "plan_switches": plan_switches,
            "actions": {"count": len(side_actions), "move": action_types.count("move"),
                        "cancel": action_types.count("cancel"), "other": len(action_types)-action_types.count("move")-action_types.count("cancel"),
                        "side_global_adjacent_move_cancel_transitions": alternations,
                        "side_global_transition_directions": dict(transitions),
                        "per_unit_adjacent_move_cancel_alternations": per_unit_alternations,
                        "per_unit": per_unit_actions}
        }
    for side_data in result_sides.values():
        for stats in side_data["per_unit_destination_churn"].values():
            stats.pop("_last_destination", None)
            stats.pop("_last_bearing", None)
    return {
        "schema_version": 1,
        "run": str(run_dir), "name": replay.get("name"),
        "final_tick": replay.get("final_tick"), "side_filter": side_filter,
        "definitions": {
            "movement_sampling": "positions at fixed 8-tick intervals (derived from replay frames); one segment spans 8 ticks",
            "movement_window_ticks": MOVEMENT_WINDOW_TICKS,
            "movement_minimum_displacement": MIN_SEGMENT_DISPLACEMENT,
            "movement_reversal_angle_at_least_degrees": MOTION_REVERSAL_DEGREES,
            "movement_reversal": "adjacent qualifying 8-tick displacement windows must be temporally contiguous and differ by at least threshold",
            "destination_change_epsilon": DESTINATION_CHANGE_EPSILON,
            "destination_bearing_flip_over_degrees": DESTINATION_BEARING_FLIP_DEGREES,
            "destination_bearing": "issued combat_intent destination relative to unit position in the exact issue frame or nearest preceding replay sample within one sample_stride; missing or stale samples are excluded from bearing comparisons",
            "plan_switch": "consecutive platoon_plan events with different plan values",
            "move_cancel_alternation": "side-global adjacent side actions are reported separately; primary aggregate counts adjacent move/cancel actions per referenced unit",
            "limitations": ["sampled positions can alias turns between frames", "movement reversals compare only contiguous 8-tick windows and can miss reversals during low-displacement windows", "movement reversals are observed physics motion, not proof of commanded reversal", "destination changes are command intent, not observed movement", "bearing flips use preceding sampled position where exact issue-tick position is unavailable", "heading is not used to infer firing or shooting"]
        },
        "sides": result_sides
    }


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--run", type=Path, help="run directory containing replay.json and JSONL artifacts")
    parser.add_argument("--side", type=int, help="analyze one side (default: all sides)")
    parser.add_argument("--out", type=Path, help="write JSON to a new file; refuses overwrite")
    parser.add_argument("--self-check", action="store_true", help="run synthetic metric assertions")
    args = parser.parse_args()
    run_assertions()
    if args.self_check and not args.run:
        print("synthetic assertions passed")
        return 0
    if not args.run:
        parser.error("--run is required unless --self-check is used alone")
    try:
        report = analyze(args.run, args.side)
        encoded = json.dumps(report, indent=2, sort_keys=True) + "\n"
        if args.out:
            if args.out.exists():
                raise ValueError(f"refusing to overwrite existing output: {args.out}")
            args.out.parent.mkdir(parents=True, exist_ok=True)
            with args.out.open("x", encoding="utf-8", newline="\n") as f:
                f.write(encoded)
            print(args.out)
        else:
            sys.stdout.write(encoded)
        return 0
    except (OSError, ValueError, KeyError, json.JSONDecodeError) as exc:
        print(f"error: {exc}", file=sys.stderr)
        return 2


if __name__ == "__main__":
    raise SystemExit(main())
