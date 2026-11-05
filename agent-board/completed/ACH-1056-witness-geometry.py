"""Where can an own unit stand to *witness* the high-ground raid target's death?

Static and read-only. It replays MiniBAR's visibility rule on the frozen
high-ground-raid-a map and catalog (runs/ach-1055/inputs) and compares the
resulting witness region with each own weapon's reach. It says nothing about
where units actually were at tick 4276: that needs a replay of the learned
policy, which this task does not run.

Rule replicated (minibar/src/sensors.rs visual_coverage + world.rs
sampled_terrain_line_of_sight):
  - observer sight disk: distance <= sight distance
  - eye height  = ground(observer) + collision_mid_y + sight_emit_height
  - target aim  = ground(target) + 0.5
  - sample the straight line every min(step_x, step_z) / 2 = 32 units; blocked if
    ground(sample) >= line height - 1e-4

    python -I agent-board/ACH-1056-witness-geometry.py          (repository root)
"""

import json
import math
from pathlib import Path

ROOT = Path("runs/ach-1055/inputs")
SCENARIO = ROOT / "scenarios/bar-terrain-battles/train/high-ground-raid-a.json"
SAMPLE_STEP = 16.0  # candidate observer lattice


class HeightField:
    def __init__(self, raw):
        self.cols, self.rows = raw["cols"], raw["rows"]
        self.ox, self.oz = raw["origin_x"], raw["origin_z"]
        self.sx, self.sz = raw["step_x"], raw["step_z"]
        self.values = raw["values"]

    def at(self, x, z):
        fx = min(max((x - self.ox) / self.sx, 0.0), self.cols - 1)
        fz = min(max((z - self.oz) / self.sz, 0.0), self.rows - 1)
        x0, z0 = int(fx), int(fz)
        x1, z1 = min(x0 + 1, self.cols - 1), min(z0 + 1, self.rows - 1)
        tx, tz = fx - x0, fz - z0
        v = lambda c, r: self.values[r * self.cols + c]
        top = v(x0, z0) + (v(x1, z0) - v(x0, z0)) * tx
        bottom = v(x0, z1) + (v(x1, z1) - v(x0, z1)) * tx
        return top + (bottom - top) * tz


def clear(field, ax, az, ay, bx, bz, by):
    dx, dz = bx - ax, bz - az
    dist = math.hypot(dx, dz)
    if dist <= 1e-6:
        return True
    steps = max(1, math.ceil(dist / (min(field.sx, field.sz) * 0.5)))
    for step in range(1, steps):
        along = step / steps
        if field.at(ax + dx * along, az + dz * along) >= ay + (by - ay) * along - 1e-4:
            return False
    return True


def main():
    scenario = json.loads(SCENARIO.read_text(encoding="utf-8"))
    map_file = ROOT / "resources" / Path(scenario["map_path"]).name
    field = HeightField(json.loads(map_file.read_text(encoding="utf-8"))["heights"])
    catalog = json.loads((ROOT / "resources" / Path(scenario["catalog_path"]).name).read_text(encoding="utf-8"))["unit_catalog"]
    target = next(u for u in scenario["spawns"] if u["name"] == "protected-asset")
    tx, tz = target["position"]["x"], target["position"]["z"]
    t_ground = field.at(tx, tz)
    print("target %s at (%d, %d), ground height %.1f; map %dx%d cells" % (target["definition"], tx, tz, t_ground, field.cols, field.rows))
    for x in (2000, 3000, 3300, 3500, 3700, 4000, 4300, 4500, 4700):
        print("  ground at x=%d, z=%d: %.1f" % (x, tz, field.at(x, tz)))

    own_types = sorted({u["definition"] for u in scenario["spawns"] if u["side"] == 0})
    print()
    print("%-9s %5s %6s %6s | %s" % ("unit", "sight", "eyeoff", "range", "witness positions (ground-level lattice, 16 u)"))
    for name in own_types:
        unit = catalog[name]
        sim = unit["simulation"]
        sight = unit.get("sight_distance", 0.0)
        eye_offset = (sim.get("collision_mid_y") if sim.get("collision_mid_y") is not None else sim.get("height", 0.0) * 0.5) + unit.get("sight_emit_height", 0.0)
        reach = max((w.get("range", 0.0) for w in sim.get("weapons", [])), default=0.0)
        points = []
        x_min = int(max(0, tx - sight))
        for x in range(x_min, int(min(field.sx * (field.cols - 1), tx + sight)) + 1, int(SAMPLE_STEP)):
            for z in range(int(max(0, tz - sight)), int(min(field.sz * (field.rows - 1), tz + sight)) + 1, int(SAMPLE_STEP)):
                d = math.hypot(x - tx, z - tz)
                if d > sight:
                    continue
                ground = field.at(x, z)
                if clear(field, x, z, ground + eye_offset, tx, tz, t_ground + 0.5):
                    points.append((x, z, ground, d))
        if points:
            low = [p for p in points if p[2] < t_ground - 20.0]
            print("%-9s %5.0f %6.1f %6.0f | %d positions, distance %.0f to %.0f, ground %.0f to %.0f, %d on low ground (>20 below target)" % (
                name, sight, eye_offset, reach, len(points), min(p[3] for p in points), max(p[3] for p in points),
                min(p[2] for p in points), max(p[2] for p in points), len(low)))
        else:
            print("%-9s %5.0f %6.1f %6.0f | NONE" % (name, sight, eye_offset, reach))

    print()
    print("Stand-off band: a weapon can reach the target from distances the sight disk cannot witness.")
    for name in own_types:
        unit = catalog[name]
        sight = unit.get("sight_distance", 0.0)
        reach = max((w.get("range", 0.0) for w in unit["simulation"].get("weapons", [])), default=0.0)
        if reach > sight:
            print("  %-9s weapon range %.0f > sight %.0f: fires from %.0f to %.0f beyond its own sight" % (name, reach, sight, sight, reach))
        else:
            print("  %-9s weapon range %.0f <= sight %.0f: any in-range shot is inside the sight disk (terrain permitting)" % (name, reach, sight))


def validate(replay_path):
    """Check the offline rule against the engine's own recorded target visibility.

    For every frame of a preserved capture, predict from referee positions whether
    any own active unit has line of sight to the raid target, and compare with
    whether the side-0 actor's recorded contact for the target was `line_of_sight`.
    """
    scenario = json.loads(SCENARIO.read_text(encoding="utf-8"))
    field = HeightField(json.loads((ROOT / "resources" / Path(scenario["map_path"]).name).read_text(encoding="utf-8"))["heights"])
    catalog = json.loads((ROOT / "resources" / Path(scenario["catalog_path"]).name).read_text(encoding="utf-8"))["unit_catalog"]
    replay = json.loads(Path(replay_path).read_text(encoding="utf-8"))
    target_spawn = next(u for u in scenario["spawns"] if u["name"] == "protected-asset")
    first = replay["frames"][0]["referee"]["units"]
    target_id = next(u["id"] for u in first if u["definition"] == target_spawn["definition"] and u["side"] == 1)
    tx, tz = target_spawn["position"]["x"], target_spawn["position"]["z"]
    t_ground = field.at(tx, tz)
    tally = {"both": 0, "predicted_only": 0, "recorded_only": 0, "neither": 0}
    for frame in replay["frames"]:
        actor = next(a for a in frame["actors"] if a["side"] == 0)
        recorded = any(c["id"] == target_id and c["visibility"] == "line_of_sight" for c in actor["contacts"])
        predicted = False
        for unit in frame["referee"]["units"]:
            if unit["side"] != 0 or not unit["active"]:
                continue
            definition = catalog[unit["definition"]]
            x, z = unit["position"]["x"], unit["position"]["z"]
            if math.hypot(x - tx, z - tz) > definition.get("sight_distance", 0.0):
                continue
            sim = definition["simulation"]
            eye = field.at(x, z) + (sim.get("collision_mid_y") if sim.get("collision_mid_y") is not None else sim.get("height", 0.0) * 0.5) + definition.get("sight_emit_height", 0.0)
            if clear(field, x, z, eye, tx, tz, t_ground + 0.5):
                predicted = True
                break
        tally["both" if predicted and recorded else "predicted_only" if predicted else "recorded_only" if recorded else "neither"] += 1
    print("validation against %s over %d frames: %s" % (replay_path, len(replay["frames"]), tally))
    return tally


if __name__ == "__main__":
    import sys

    if len(sys.argv) == 3 and sys.argv[1] == "--validate":
        validate(sys.argv[2])
    else:
        main()
