"""Where does the ACH-1068 mobility-refuge time and damage difference come from?

Read-only. Decomposes the four preserved ridge captures (singleton and mixed,
terrain_positioning off versus mobility_refuge) into travel, firing, kill,
damage-taken and exposure phases, and tests why the ordinary peer stopped firing
in the mixed mobility run. Positions, health, headings and shot counters come
from the referee frames of each replay; elevations from the frozen ridge map;
ranges and mount arcs from the frozen catalog. Referee data is used for
measurement only, never as actor input.

    python -I agent-board/ACH-1071-evidence.py            (repository root)
"""

import json
import math
from pathlib import Path

BASE = Path("runs/ach-1068/direct-qualified")
RUNS = ["ridge-single-off", "ridge-single-mobility_refuge", "ridge-mixed-off", "ridge-mixed-mobility_refuge"]


class Heights:
    def __init__(self, raw):
        self.cols, self.rows = raw["cols"], raw["rows"]
        self.ox, self.oz, self.sx, self.sz = raw["origin_x"], raw["origin_z"], raw["step_x"], raw["step_z"]
        self.v = raw["values"]

    def at(self, x, z):
        fx = min(max((x - self.ox) / self.sx, 0.0), self.cols - 1)
        fz = min(max((z - self.oz) / self.sz, 0.0), self.rows - 1)
        x0, z0 = int(fx), int(fz)
        x1, z1 = min(x0 + 1, self.cols - 1), min(z0 + 1, self.rows - 1)
        tx, tz = fx - x0, fz - z0
        g = lambda c, r: self.v[r * self.cols + c]
        top = g(x0, z0) + (g(x1, z0) - g(x0, z0)) * tx
        bot = g(x0, z1) + (g(x1, z1) - g(x0, z1)) * tx
        return top + (bot - top) * tz


def xy(u):
    return u["position"]["x"], u["position"]["z"]


def shots(u):
    s = u.get("shots_fired", 0)
    return sum(s) if isinstance(s, list) else s


def angle_off(a, b):
    return abs((a - b + math.pi) % (2 * math.pi) - math.pi)


def main():
    heights = Heights(json.loads((BASE / "ridge-map.json").read_text(encoding="utf-8"))["heights"])
    catalog = json.loads((BASE / "catalog.json").read_text(encoding="utf-8"))["unit_catalog"]
    reach = lambda d: max((w.get("range", 0.0) for w in catalog[d]["simulation"].get("weapons", [])), default=0.0)
    final_tick = {}
    for name in RUNS:
        replay = json.loads((BASE / ("result-" + name) / "replay.json").read_text(encoding="utf-8"))
        frames, stride = replay["frames"], replay["sample_stride"]
        ids = {u["definition"]: u["id"] for u in frames[0]["referee"]["units"]}
        defs = {u["id"]: u["definition"] for u in frames[0]["referee"]["units"]}
        target = next(u for u in frames[0]["referee"]["units"] if u["definition"] == "armlab")
        tx, tz = xy(target)
        enemies = [u["id"] for u in frames[0]["referee"]["units"] if u["side"] == 1 and u["role"] == "combat"]
        own = [u for u in frames[0]["referee"]["units"] if u["side"] == 0 and u["role"] == "combat"]
        print("=== %s (%d frames, stride %d, final tick %d)" % (name, len(frames), stride, replay["final_tick"]))
        gone, shot_ticks, prev = {}, {}, {}
        for f in frames:
            present = {u["id"]: u for u in f["referee"]["units"]}
            for i in defs:
                if i not in present and i not in gone:
                    gone[i] = f["tick"]
            for i, u in present.items():
                if shots(u) > prev.get(i, 0):
                    shot_ticks.setdefault(i, []).append(f["tick"])
                prev[i] = shots(u)
        print("  removed at tick:", {defs[i]: t for i, t in sorted(gone.items(), key=lambda kv: kv[1])})
        print("  shot ticks:", {defs[i]: ts for i, ts in shot_ticks.items()})
        hp = [(f["tick"], next(u for u in f["referee"]["units"] if u["id"] == target["id"])["health"]) for f in frames if any(u["id"] == target["id"] for u in f["referee"]["units"])]
        print("  target health steps:", [hp[0]] + [b for a, b in zip(hp, hp[1:]) if round(b[1]) != round(a[1])])
        for unit in own:
            uid = unit["id"]
            track = [(f["tick"], xy(u), u["health"]) for f in frames for u in f["referee"]["units"] if u["id"] == uid]
            steps = [(t1, math.hypot(p1[0] - p0[0], p1[1] - p0[1])) for (t0, p0, _), (t1, p1, _) in zip(track, track[1:])]
            path = sum(d for _, d in steps)
            moved = [t for t, d in steps if d > 1e-3]
            start, final = xy(unit), track[-1][1]
            straight = math.hypot(final[0] - start[0], final[1] - start[1])
            exposure = 0
            for f in frames:
                u = next((x for x in f["referee"]["units"] if x["id"] == uid), None)
                if not u:
                    continue
                if any(next((x for x in f["referee"]["units"] if x["id"] == e), None) and math.hypot(xy(u)[0] - xy(next(x for x in f["referee"]["units"] if x["id"] == e))[0], xy(u)[1] - xy(next(x for x in f["referee"]["units"] if x["id"] == e))[1]) <= reach(defs[e]) for e in enemies):
                    exposure += stride
            lost = unit["max_health"] - min(h for _, _, h in track)
            first_shot = (shot_ticks.get(uid) or [None])[0]
            print("  %-9s path %.0f vs straight %.0f (detour %.0f%%); moving until tick %d; final ground %.1f; first shot %s; shots %d; health lost %.0f of %.0f; ticks inside a live enemy's weapon range %d" % (
                defs[uid], path, straight, 100 * (path / max(straight, 1e-9) - 1), moved[-1], heights.at(*final), first_shot, len(shot_ticks.get(uid, [])), lost, unit["max_health"], exposure))
        final_tick[name] = replay["final_tick"]

        # Why did the ordinary peer stop firing? Mixed runs only.
        if "legrail" in ids:
            weapon = catalog["legrail"]["simulation"]["weapons"][0]
            half_arc = math.radians(weapon.get("max_angle_difference", 360) / 2.0)
            print("  peer legrail mount: turret=%s, max_angle_difference=%s deg (half-arc %.0f deg), range %s" % (weapon.get("turret"), weapon.get("max_angle_difference"), math.degrees(half_arc), weapon.get("range")))
            out_since = None
            for f in frames:
                us = {u["id"]: u for u in f["referee"]["units"]}
                if ids["armstump"] not in us:
                    break
                p, s = us[ids["legrail"]], us[ids["armstump"]]
                bearing = math.atan2(xy(s)[1] - xy(p)[1], xy(s)[0] - xy(p)[0]) % (2 * math.pi)
                off = angle_off(p["heading"], bearing)
                d = math.hypot(xy(s)[0] - xy(p)[0], xy(s)[1] - xy(p)[1])
                inside = off <= half_arc
                if f["tick"] in (960, 1040, 1100, 1260) or (not inside and out_since is None and d <= weapon["range"]):
                    print("    tick %4d: peer at (%.0f,%.0f), hull %.1f deg, bearing to armstump %.1f deg, off-axis %.1f deg (%s arc), distance %.0f (%s range)" % (
                        f["tick"], *xy(p), math.degrees(p["heading"]), math.degrees(bearing), math.degrees(off), "inside" if inside else "OUTSIDE", d, "in" if d <= weapon["range"] else "out of"))
                if not inside and d <= weapon["range"] and out_since is None:
                    out_since = f["tick"]
            print("    first tick the armstump is in range but outside the peer's arc: %s" % out_since)
    print()
    print("final ticks:", final_tick)
    print("single  mobility - off: %+d ticks" % (final_tick["ridge-single-mobility_refuge"] - final_tick["ridge-single-off"]))
    print("mixed   mobility - off: %+d ticks" % (final_tick["ridge-mixed-mobility_refuge"] - final_tick["ridge-mixed-off"]))


if __name__ == "__main__":
    main()
