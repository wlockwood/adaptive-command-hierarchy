#!/usr/bin/env python3
"""ACH-1034 offline engagement-order metrics from full ach-runner captures.

Reads replay.json (and the catalog for resource cost) and writes analysis only.
Unit classes are an analysis-time convenience on the friendly roster, never a
runtime input: short = weapon range <= SHORT_RANGE, long = weapon range >=
LONG_RANGE. "Exposed" means inside a live armed enemy unit's weapon range
(centre distance, no margin); it says nothing about being hit. A launch is a
positive per-unit shots_fired delta, not a hit. Null means unavailable.
"""
import argparse
import json
import math
from pathlib import Path

SHORT_RANGE = 200.0
LONG_RANGE = 300.0


def _dist(p, q):
    return math.hypot(p["x"] - q["x"], p["z"] - q["z"])


def analyze(replay, catalog, side=0):
    frames = replay["frames"]
    roster = {}
    for actor in frames[0]["actors"]:
        for u in actor["units"]:
            roster[u["id"]] = (actor["side"], u["definition"], u["range"])
    mine = {i: v for i, v in roster.items() if v[0] == side}
    first_shot, died, first_exposed, exposure = {}, {}, {}, {}
    for tick, frame in enumerate(frames):
        own = [u for a in frame["actors"] if a["side"] == side for u in a["units"]]
        foes = [u for a in frame["actors"] if a["side"] != side for u in a["units"]]
        present = {u["id"] for u in own}
        for uid in mine:
            if uid not in present:
                died.setdefault(uid, tick)
        armed = [e for e in foes if e["health"] > 0 and e["range"] > 0]
        for u in own:
            uid = u["id"]
            if sum(u.get("shots_fired") or [0]) > 0:
                first_shot.setdefault(uid, tick)
            if any(_dist(u["position"], e["position"]) <= e["range"] for e in armed):
                first_exposed.setdefault(uid, tick)
                exposure.setdefault(uid, []).append(tick)
    long_fire = [t for uid, t in first_shot.items() if mine[uid][2] >= LONG_RANGE]
    first_long_fire = min(long_fire) if long_fire else None
    short = [uid for uid, v in mine.items() if 0 < v[2] <= SHORT_RANGE]
    before = {
        uid: sum(1 for t in exposure.get(uid, []) if first_long_fire is None or t < first_long_fire)
        for uid in short
    }
    units = {}
    for uid, (_, name, rng) in mine.items():
        units[uid] = dict(
            definition=name,
            range=rng,
            first_exposed=first_exposed.get(uid),
            first_shot=first_shot.get(uid),
            exposed_ticks=len(exposure.get(uid, [])),
            died=died.get(uid),
            metal=catalog.get(name, {}).get("metal_cost"),
        )
    lost = [u["metal"] for u in units.values() if u["died"] is not None]
    outcome = next((o for o in replay["summary"]["outcomes"] if o["side"] == side), {})
    short_first = [first_exposed[uid] for uid in short if uid in first_exposed]
    return dict(
        success=outcome.get("success"),
        losses=outcome.get("losses"),
        final_tick=replay["final_tick"],
        metal_lost=None if any(m is None for m in lost) else sum(lost),
        first_long_fire=first_long_fire,
        first_short_exposure=min(short_first) if short_first else None,
        short_exposed_ticks_before_long_fire=sum(before.values()),
        units=units,
    )


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("runs", nargs="+", help="run directories holding replay.json")
    parser.add_argument("--catalog", required=True)
    parser.add_argument("--side", type=int, default=0, choices=(0, 1))
    args = parser.parse_args()
    catalog = json.loads(Path(args.catalog).read_text(encoding="utf-8"))["unit_catalog"]
    for run in args.runs:
        replay = json.loads((Path(run) / "replay.json").read_text(encoding="utf-8"))
        result = analyze(replay, catalog, args.side)
        print(json.dumps(dict(run=str(run), **{k: v for k, v in result.items() if k != "units"})))


if __name__ == "__main__":
    main()
