"""Check Spatial V2 member anchors against a complete Core trace and native decisions."""
import argparse
from contextlib import closing, contextmanager
import json
import math
from pathlib import Path
import struct


def require(condition, message):
    if not condition:
        raise ValueError(message)


def f32(value):
    value = struct.unpack("f", struct.pack("f", value))[0]
    require(math.isfinite(value), "non-finite geometry")
    return value


def point(row):
    return tuple(f32(row[axis]) for axis in ("x", "z"))


def join_distance(a, b):
    squared = [f32(x - y) ** 2 for x, y in zip(a, b)]
    return f32(math.sqrt(sum(squared)))


@contextmanager
def capture(trace_path, decisions_path, side, horizon):
    with trace_path.open(encoding="utf-8") as trace, decisions_path.open(encoding="utf-8") as decisions:
        decision_rows = (row for line in decisions if (row := json.loads(line))["side"] == side)
        with closing(frames(map(json.loads, trace), decision_rows, side, horizon)) as rows:
            yield rows


def frames(trace, decisions, side, horizon):
    header = next(trace, {}).get("header", {})
    require(header.get("schema") == 1, "unexpected Core trace schema")
    config = header["config"]
    require(config["allocation"] == "reserve_by_delivery_spatial_v2", "audit needs Spatial V2")
    for tick in range(horizon + 1):
        incoming = next(trace, {}).get("input", {})
        outgoing = next(trace, {}).get("output", {})
        require(incoming.get("sequence") == outgoing.get("sequence") == tick + 1,
                f"missing paired Core record at tick {tick}")
        snapshot = incoming["snapshot"]
        decision = outgoing["step"]["decision"]
        native = next(decisions, {})
        require(snapshot["tick"] == decision["tick"] == native.get("tick") == tick
                and snapshot["side"] == decision["side"] == side
                and incoming["final_observation"] == (tick == horizon),
                f"incompatible frame at tick {tick}")
        require(decision == native.get("team"), f"Core/native decision mismatch at tick {tick}")
        yield snapshot, decision, native["ownership"]
    require(next(trace, None) == "complete" and next(trace, None) is None,
            "Core trace is incomplete")
    require(next(decisions, None) is None, "unexpected trailing native decision")


def check_geometry(snapshot, decision, ownership, episode, observation, *, qualification):
    tick = snapshot["tick"]
    proof = episode["spatial_anchor"]
    source_id = episode["unit"]
    assignments = {a["unit"]: a for a in decision["assignments"]}
    leases = {r["unit"]: r for r in ownership}
    units = {u["id"]: u for u in snapshot["units"]}
    require(len(leases) == len(ownership) and len(units) == len(snapshot["units"])
            and len(assignments) == len(decision["assignments"]), f"duplicate IDs at {tick}")
    require(leases.get(source_id) == {key: episode[key] for key in ("unit", "owner", "epoch")},
            f"delivery lease mismatch at {tick}")
    require(assignments[source_id]["platoon"] == proof["recipient"],
            f"delivery recipient mismatch at {tick}")
    source = units[source_id]
    require(source["active"] and source["health"] > 0 and source["role"] == "combat",
            f"delivery source is ineligible at {tick}")
    source_position = point(source["position"])
    gated = set(decision["reserve_delivery"]["gated_units"])
    eligible = []
    roster_count = 0
    for unit_id, assignment in assignments.items():
        if (assignment["platoon"] != proof["recipient"] or unit_id == source_id
                or unit_id in gated or unit_id not in units):
            continue
        unit = units[unit_id]
        if not (unit["active"] and unit["health"] > 0 and unit["role"] == "combat"):
            continue
        roster_count += 1
        profile = snapshot["profiles"][unit["definition"]]
        combat = profile["combat"]
        require(profile["role"] == "combat" and f32(combat["radius"]) > 0,
                f"unknown combat geometry at {tick}")
        damage = f32(profile["damage"])
        dps = f32(combat["nominal_dps"])
        if not combat["ground_movement"] or max(damage, dps) <= 0:
            continue
        position = point(unit["position"])
        squared = sum((x - y) ** 2 for x, y in zip(source_position, position))
        eligible.append((squared, unit_id, position))
    require(0 < roster_count <= 512 and eligible, f"missing/bounded anchor facts at {tick}")
    _, anchor_id, anchor = min(eligible)
    if observation is not None:
        require(observation["tick"] == tick, f"anchor tick mismatch at {tick}")
        require(point(observation["source_position"]) == source_position,
                f"delivery position mismatch at {tick}")
        require(observation["member"]["unit"] == anchor_id
                and leases.get(anchor_id) == observation["member"],
                f"anchor is not the nearest member under its exact lease at {tick}")
        require(point(observation["member_position"]) == anchor, f"anchor pose mismatch at {tick}")
    tested_position = point(proof["rendezvous"]) if qualification else source_position
    require(join_distance(tested_position, anchor) <= 128, f"outside the Join circle at {tick}")
    if not qualification:
        require(episode["reset_ready"] and episode["stopped"] and source_id in gated,
                f"delivery lacks stopped/gated state at {tick}")


def claimed_episodes(frames):
    proof_by_episode = {}
    for snapshot, decision, _ in frames:
        tick = snapshot["tick"]
        report = decision["reserve_delivery"]
        require(report["tick"] == tick, f"stale ledger report at {tick}")
        seen = set()
        for episode in report["episodes"]:
            key = tuple(episode[k] for k in ("unit", "owner", "epoch"))
            require(key not in seen, f"duplicate delivery episode at {tick}")
            seen.add(key)
            proof = episode.get("spatial_anchor")
            require(proof is not None, f"missing V2 evidence at {tick}")
            qualification = proof["qualification"]
            confirmation = proof["confirmation"]
            if key not in proof_by_episode:
                require(qualification["tick"] == episode["transferred_at"] == tick,
                        f"missing admission record for {key}")
            else:
                previous = proof_by_episode[key]["spatial_anchor"]
                require(all(proof[k] == previous[k] for k in ("recipient", "rendezvous", "qualification"))
                        and (previous["confirmation"] is None or previous["confirmation"] == confirmation),
                        f"rewritten anchor evidence for {key}")
            if episode["outcome"] == "joined":
                require(isinstance(confirmation, list) and len(confirmation) == 2
                        and confirmation[1]["tick"] == episode["joined_at"]
                        and episode["reset_ready_at"] < confirmation[0]["tick"]
                        and confirmation[0]["tick"] + 15 <= confirmation[1]["tick"] <= tick,
                        f"missing/short stop confirmation for {key}")
                if key in proof_by_episode and proof_by_episode[key]["outcome"] != "joined":
                    require(episode["joined_at"] == tick, f"missing exact Join record for {key}")
            else:
                require(confirmation is None and episode["joined_at"] is None,
                        f"nonjoined episode claims confirmation at {tick}")
            proof_by_episode[key] = episode
        require(seen == set(proof_by_episode), f"episode disappeared at {tick}")
    return proof_by_episode


def audit(trace, decisions, side, horizon):
    with capture(trace, decisions, side, horizon) as first_pass:
        proof_by_episode = claimed_episodes(first_pass)
    expected = {}
    joined = 0
    for key, episode in proof_by_episode.items():
        proof = episode["spatial_anchor"]
        expected.setdefault(proof["qualification"]["tick"], []).append((key, proof["qualification"], True))
        if proof["confirmation"] is not None:
            joined += 1
            start, end = proof["confirmation"]
            anchors = {p["tick"]: p for p in (start, end)}
            for tick in range(start["tick"], end["tick"] + 1):
                expected.setdefault(tick, []).append((key, anchors.get(tick), False))

    with capture(trace, decisions, side, horizon) as second_pass:
        for snapshot, decision, ownership in second_pass:
            if snapshot["tick"] not in expected:
                continue
            episode_at = {
                tuple(e[k] for k in ("unit", "owner", "epoch")): e
                for e in decision["reserve_delivery"]["episodes"]
            }
            for key, observation, qualification in expected.pop(snapshot["tick"]):
                check_geometry(snapshot, decision, ownership, episode_at[key], observation,
                               qualification=qualification)
    require(not expected, "anchor observations outside the trace")
    return {"actor_frames": horizon + 1, "qualified_anchors": len(proof_by_episode),
            "joined_episodes": joined, "confirmation_anchors": joined * 2}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--trace", type=Path, required=True)
    parser.add_argument("--decisions", type=Path, required=True)
    parser.add_argument("--side", type=int, required=True)
    parser.add_argument("--horizon", type=int, required=True)
    args = parser.parse_args()
    try:
        require(0 <= args.side <= 255 and args.horizon >= 0, "invalid side or horizon")
        print(json.dumps(audit(args.trace, args.decisions, args.side, args.horizon)))
    except (ValueError, KeyError, TypeError, OverflowError, IndexError) as error:
        parser.exit(1, f"Spatial V2 audit refused: {error}\n")


if __name__ == "__main__":
    main()
