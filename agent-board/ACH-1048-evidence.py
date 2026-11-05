"""Reproduce the numbers in ACH-1048-report.md from the preserved ACH-1046 capture.

Read-only: opens runs/ach-1046/native/10v40-supported-withdraw-a-default-full/
{replay.json,manifest.json} and the pinned catalog; writes nothing.

    python -I agent-board/ACH-1048-evidence.py          (from the repository root)
"""

import collections
import json
import math
from pathlib import Path

CAPTURE = Path("runs/ach-1046/native/10v40-supported-withdraw-a-default-full")
CATALOG = Path("examples/bar-scale-battles/inputs/catalog.json")
STRANDED = "4294967302"  # the Rocketeer that never reaches the rally
HLT_ID_SUFFIX = "348"  # the own HLT it ends up touching


def dist(a, b):
    return math.hypot(a[0] - b[0], a[1] - b[1])


def pos(unit):
    return unit["position"]["x"], unit["position"]["z"]


def main():
    replay = json.loads((CAPTURE / "replay.json").read_text(encoding="utf-8"))
    manifest = json.loads((CAPTURE / "manifest.json").read_text(encoding="utf-8"))
    catalog = json.loads(CATALOG.read_text(encoding="utf-8"))["unit_catalog"]
    frames = replay["frames"]
    config = manifest["configuration"]
    rally = (config["bots"][0]["rally"]["x"], config["bots"][0]["rally"]["z"])

    # 1. The stranded unit: where and when it stops, and what it ends up touching.
    track = []
    for frame in frames:
        unit = next((u for u in frame["referee"]["units"] if u["id"] == STRANDED), None)
        if unit:
            track.append((frame["tick"], pos(unit), unit["heading"], frame["referee"]["units"]))
    last_move = max(t1 for (t0, p0, _, _), (t1, p1, _, _) in zip(track, track[1:]) if dist(p0, p1) > 1e-3)
    final_tick, final_pos, final_heading, final_units = track[-1]
    hlt = next(u for u in final_units if u["id"].endswith(HLT_ID_SUFFIX))
    contact = catalog["armrock"]["simulation"]["radius"] + catalog["armhlt"]["simulation"]["radius"]
    first_contact = next(t for t, p, _, _ in track if dist(p, pos(hlt)) <= contact + 0.01)
    bearing = math.atan2(pos(hlt)[1] - final_pos[1], pos(hlt)[0] - final_pos[0]) % (2 * math.pi)
    print("stranded unit", STRANDED)
    print("  first contact with HLT %s at tick %d; last position change at tick %d; final tick %d" % (hlt["id"], first_contact, last_move, final_tick))
    print("  final position (%.2f, %.2f); centre distance to HLT %.3f vs radius sum %.1f" % (*final_pos, dist(final_pos, pos(hlt)), contact))
    print("  final heading %.6f rad; bearing to that HLT %.6f rad; bearing to rally %.6f rad" % (
        final_heading, bearing, math.atan2(rally[1] - final_pos[1], rally[0] - final_pos[0]) % (2 * math.pi)))
    print("  remaining distance to rally %.1f (arrival radius %.0f)" % (dist(final_pos, rally), config["bots"][0]["arrival_radius"]))

    # 2. What the command hierarchy said about it.
    issued = [r["tick"] for r in replay["decisions"] if r["side"] == 0 and STRANDED in json.dumps(r.get("issued", []))]
    proposed = [r["tick"] for r in replay["decisions"] if r["side"] == 0 and STRANDED in json.dumps(r.get("proposed", []))]
    print("  commands issued to it at ticks %s; ticks where it appears in 'proposed': %d" % (issued, len(proposed)))
    reports = collections.OrderedDict()
    for r in replay["decisions"]:
        if r["side"] != 0:
            continue
        for rep in r.get("reports") or []:
            reports.setdefault((rep["status"], rep["blocker"], rep["terminal_reason"], round(rep["progress"], 3)), r["tick"])
    print("  own mission-report transitions (first tick each): %s" % list(reports.items()))
    blocked_nonempty = sum(
        1
        for r in replay["decisions"]
        if r["side"] == 0
        for e in r["events"]
        if e["event"] == "combat_positioning" and '"blocked_units":[]' not in (e.get("detail") or "").replace(" ", "")
    )
    print("  own combat_positioning events reporting any blocked unit: %d" % blocked_nonempty)

    # 3. Router clearance versus physical contact (16-unit cells assumed from WorldConfig default).
    cell = 16.0
    hlt_x, hlt_z = pos(hlt)
    blocked_row_centres = [hlt_z - cell / 2, hlt_z + cell / 2]
    lane = (math.floor((hlt_z + cell) / cell) + 0.5) * cell
    print("router lane check: HLT blocked-cell centre rows z=%s; nearest free row centre z=%.1f" % (blocked_row_centres, lane))
    print("  unit radius %.0f vs half-cell %.0f -> perimeter test reaches %d cell(s); orthogonal neighbours at %.0f > radius, so it never rejects the lane" % (
        catalog["armrock"]["simulation"]["radius"], cell / 2, math.ceil(catalog["armrock"]["simulation"]["radius"] / cell), cell))
    print("  centre distance to HLT on that lane at x=%.0f: %.1f; physical contact distance %.1f; overlap %.1f" % (
        hlt_x, abs(lane - hlt_z), contact, contact - abs(lane - hlt_z)))

    # 4. The opponent: live contacts versus remembered ghosts.
    last_live, first_ghost_only = None, None
    for frame in frames:
        actor = next((a for a in frame["actors"] if a["side"] == 1), None)
        if actor is None:
            continue
        kinds = collections.Counter(c["visibility"] for c in actor["contacts"])
        if kinds.get("line_of_sight") or kinds.get("radar"):
            last_live = frame["tick"]
        elif first_ghost_only is None and last_live is not None:
            first_ghost_only = frame["tick"]
    foes = lambda f: [u for u in f["referee"]["units"] if u["side"] == 1 and u["role"] == "combat" and u["active"]]
    mine = lambda f: [u for u in f["referee"]["units"] if u["side"] == 0 and u["role"] == "combat" and u["active"]]
    gap = lambda f: min(dist(pos(a), pos(b)) for a in foes(f) for b in mine(f))
    print("opponent (mission %s, target %s)" % (config["bots"][1]["mission"], config["mission_targets"][1]))
    print("  last tick with a live line-of-sight or radar contact: %s; first live-contact-free sample after it: %s" % (last_live, first_ghost_only))
    for tick in (500, 600, 900, 1500, 3600):
        frame = next(f for f in frames if f["tick"] == tick)
        moving = foes(frame)
        print("  tick %4d: nearest hostile to any own unit %.1f; hostile centroid (%.1f, %.1f)" % (
            tick, gap(frame), sum(pos(u)[0] for u in moving) / len(moving), sum(pos(u)[1] for u in moving) / len(moving)))


if __name__ == "__main__":
    main()
