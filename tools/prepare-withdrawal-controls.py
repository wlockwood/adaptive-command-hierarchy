#!/usr/bin/env python3
"""ACH-1043: NEW withdrawal teaching-control bundle (separate from ACH-1041's).

Repairs three defects found in ACH-1041:
  1. The rally was a friendly base ringed by defenses; at the controller's 96
     spacing only 4 stations fit in the 128 arrival circle for 6 obligated
     units. Here the assembly circle is clear: fixed support sits outside
     (circle radius - inset + spacing) of the circle centre, and the generator
     refuses a case whose circle cannot hold every obligated unit plus one.
  2. The opponent raided a base, not the force. Here the pursuers run a Raid on a
     named mobile unit of the force (the slowest, by catalog speed), tracked
     through the pursuers' own legal contacts: a pursuer radar tower and a
     forward Flea. Nothing is read from the referee.
  3. Hold was passive. Declared alternatives are now withdraw, defend (a Defend
     order on an own unarmed marker asset at the force's start, so units
     counterfight around it) and counterattack (a Raid on a named pursuer unit).

Every spawn is identical across alternatives; only bots[0] and mission_targets[0]
differ. Acceptance is written into the manifest before any episode is run. The
tool executes nothing and reads no outcome. Run with --out pointing at a NEW dir.
"""
from __future__ import annotations

import argparse
import hashlib
import importlib.util
import json
import math
import random
import subprocess
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent
_spec = importlib.util.spec_from_file_location("purpose", HERE / "prepare-withdrawal-purpose.py")
purpose = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(purpose)

SOURCE = purpose.SOURCE
FROZEN_UNITS = purpose.FROZEN_UNITS
ADDED_UNITS = ["armllt", "armhlt", "armbeamer", "armrad"]
MAP, HORIZON = purpose.MAP, purpose.HORIZON
SEEDS = {"a": 611, "b": 617}
SPLIT = purpose.SPLIT
SPACING = 96.0
ARRIVAL_RADIUS = 128.0
ARRIVAL_INSET = 18.0
# Support must not claim any station: centre distance >= (radius - inset) + spacing.
SUPPORT_MIN_DISTANCE = ARRIVAL_RADIUS - ARRIVAL_INSET + SPACING + 10.0
FIXED_KINDS = ("armlab", "armhlt", "armllt", "armbeamer", "armrad")


def capacity(rally, fixed, radius=ARRIVAL_RADIUS, inset=ARRIVAL_INSET, spacing=SPACING, trials=200, seed=1):
    """Largest set of stations inside the (inset) arrival circle that are at least
    `spacing` from every fixed reservation and from each other (greedy, random order).
    A lower bound on true capacity; it does not model routes."""
    rnd = random.Random(seed)
    r = radius - inset
    points = [(x, z) for x in range(int(rally["x"] - r), int(rally["x"] + r) + 1, 4)
              for z in range(int(rally["z"] - r), int(rally["z"] + r) + 1, 4)
              if math.hypot(x - rally["x"], z - rally["z"]) <= r
              and all(math.hypot(x - f["x"], z - f["z"]) >= spacing for f in fixed)]
    best = 0
    for _ in range(trials):
        rnd.shuffle(points)
        chosen = []
        for p in points:
            if all(math.hypot(p[0] - q[0], p[1] - q[1]) >= spacing for q in chosen):
                chosen.append(p)
        best = max(best, len(chosen))
    return best


def read(path):
    return json.loads(Path(path).read_text(encoding="utf-8-sig"))


def sha(path):
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


def write(path, value):
    Path(path).parent.mkdir(parents=True, exist_ok=True)
    with Path(path).open("x", encoding="utf-8", newline="\n") as handle:
        json.dump(value, handle, indent=2, sort_keys=True)
        handle.write("\n")


# Fixed support, as (definition, bearing degrees from the rally toward the pursuers, distance).
SUPPORT = {
    "supported-fallback": [("armhlt", 0, 250), ("armllt", 50, 260), ("armllt", -50, 260)],
    "damaged-valuable-regroup": [("armbeamer", 25, 250), ("armbeamer", -25, 250)],
}


def place_marker(centroid, rally, others, units):
    """First clear point behind the force (toward the rally), by a fixed search order."""
    bearing = math.atan2(rally["z"] - centroid["z"], rally["x"] - centroid["x"])
    for distance in (180.0, 220.0, 260.0, 300.0, 340.0):
        for offset in (0, 30, -30, 60, -60, 90, -90):
            angle = bearing + math.radians(offset)
            point = {"x": round(centroid["x"] + math.cos(angle) * distance, 1),
                     "z": round(centroid["z"] + math.sin(angle) * distance, 1)}
            marker = {"definition": "armrad", "name": "hold-asset", "side": 0, "position": point}
            if purpose.clearance_ok(others + [marker], units)[0]:
                return marker
    raise ValueError("no clear position for the hold asset")


def place_scout(target, lead, others, units):
    """Forward observer near 480 from the target toward the pursuers (inside Flea sight 600)."""
    bearing = math.atan2(lead["z"] - target["z"], lead["x"] - target["x"])
    for distance in (480.0, 440.0, 520.0, 400.0, 560.0):
        for offset in (0, 20, -20, 40, -40, 60, -60):
            angle = bearing + math.radians(offset)
            point = {"x": round(target["x"] + math.cos(angle) * distance, 1), "z": round(target["z"] + math.sin(angle) * distance, 1)}
            scout = {"definition": "armflea", "name": "recon-side-1", "side": 1, "position": point}
            if purpose.clearance_ok(others + [scout], units)[0]:
                return scout
    raise ValueError("no clear position for the forward observer")


def acceptance():
    return [
        {"id": "A1", "families": ["supported-fallback", "outmatched-escape"],
         "rule": "withdraw loses less metal AND less energy (each reported separately) than BOTH counterfight arms and keeps at least as many viable survivors, on both variants"},
        {"id": "A2", "families": ["damaged-valuable-regroup"],
         "rule": "same as A1; if a counterfight arm preserves more, the family is marked unsuitable as teaching evidence"},
        {"id": "A3", "families": ["parity-hold-control"],
         "rule": "the better counterfight arm is not worse than withdraw in metal lost, energy lost and surviving health; if withdraw is better the control fails, is retained, and is not used to teach withdrawal"},
        {"id": "A4", "families": ["overrun-fast-escape"],
         "rule": "reported only; it asks for the fast-subgroup release decision (ACH-1040 emergency rules) and carries no teaching label"},
        {"id": "A5", "families": ["all"],
         "rule": "each arm shows opposing launches by pursuer mobile units (not only fixed fire), zero rejected orders and zero actor/referee disagreements; an arm without opposing fire is invalid for comparison"},
        {"id": "A6", "families": ["all"],
         "rule": "the arrival circle holds at least obligated units + 1 at 96 spacing with fixed reservations (checked offline in this manifest)"},
    ]


def build(out, minibar, bar_root):
    if out.exists():
        raise ValueError(f"refusing to overwrite existing bundle: {out}")
    old = read(SOURCE / "inputs/catalog.json")
    with tempfile.TemporaryDirectory() as scratch:
        subprocess.run([sys.executable, "-B", str(minibar / "scripts/export_training_catalog.py"),
                        "--bar-root", str(bar_root), "--out", scratch, *FROZEN_UNITS, *ADDED_UNITS], check=True)
        exported = read(Path(scratch) / "catalog.json")
        source_manifest = read(Path(scratch) / "manifest.json")
    if source_manifest["rejected"]:
        raise ValueError(source_manifest["rejected"])
    changed = [n for n in old["unit_catalog"] if exported["unit_catalog"].get(n) != old["unit_catalog"][n]]
    if changed:
        raise ValueError(f"re-export changed frozen entries: {changed}")
    units = exported["unit_catalog"]
    source = read(purpose.HISTORICAL)
    write(out / "inputs/catalog.json", exported)
    (out / "inputs/map.json").write_bytes((SOURCE / "inputs/map.json").read_bytes())
    write(out / "inputs/manifest.json", source_manifest)
    cases = []
    for family, spec in purpose.families().items():
        for variant in ("a", "b"):
            shift = spec["shift"]
            ours = purpose.place(spec["ours"], 0, variant, shift)
            theirs = purpose.place(spec["theirs"], 1, variant, shift)
            rally = purpose.mirror(spec["rally"], shift[0], shift[1]) if variant == "b" else spec["rally"]
            rally = {k: round(v, 1) for k, v in rally.items()}
            tables = {"ours": purpose.force_table(spec["ours"], units), "pursuers": purpose.force_table(spec["theirs"], units),
                      "support": None}
            support = []
            if family in SUPPORT:
                tables["support"] = purpose.force_table([(d, 0, 0) for d, _, _ in SUPPORT[family]], units)
                for index, (definition, bearing, distance) in enumerate(SUPPORT[family]):
                    angle = math.radians(bearing if variant == "a" else -bearing)
                    support.append({"definition": definition, "name": f"rally-defense-{index + 1}", "side": 0,
                                    "position": {"x": round(rally["x"] + math.cos(angle) * distance, 1),
                                                 "z": round(rally["z"] + math.sin(angle) * distance, 1)}})
            reason = spec["reason"](tables)
            if any(math.hypot(s["position"]["x"] - rally["x"], s["position"]["z"] - rally["z"]) < SUPPORT_MIN_DISTANCE for s in support):
                raise ValueError(f"{family}-{variant}: support intrudes on the assembly circle")
            fixed_points = [s["position"] for s in support]
            fit = capacity(rally, fixed_points)
            obligated = len(ours)
            if fit < obligated + 1:
                raise ValueError(f"{family}-{variant}: assembly circle holds {fit}, needs {obligated + 1}")
            # Pursuit target: the slowest mobile unit of the force (catalog speed; first listed on ties).
            speeds = [units[s["definition"]]["simulation"]["max_speed"] for s in ours]
            target_index = min(range(len(ours)), key=lambda i: (speeds[i], i))
            ours[target_index]["name"] = "pursuit-target"
            lead = min(range(len(theirs)), key=lambda i: (math.hypot(theirs[i]["position"]["x"] - ours[target_index]["position"]["x"],
                                                                    theirs[i]["position"]["z"] - ours[target_index]["position"]["z"]), i))
            theirs[lead]["name"] = "counterattack-target"
            centroid = {"x": round(sum(s["position"]["x"] for s in ours) / len(ours), 1),
                        "z": round(sum(s["position"]["z"] for s in ours) / len(ours), 1)}
            marker = place_marker(centroid, rally, ours + support + theirs, units)
            radar = {"definition": "armrad", "name": "pursuer-radar", "side": 1,
                     "position": {"x": round(max(s["position"]["x"] for s in theirs) + 150.0, 1),
                                  "z": round(sum(s["position"]["z"] for s in theirs) / len(theirs), 1)}}
            target_pos = ours[target_index]["position"]
            # Forward observer 480 from the target toward the pursuers so the Raid target is disclosed at tick 0.
            scout = place_scout(target_pos, theirs[lead]["position"], ours + support + [marker] + theirs + [radar], units)
            spawns = ours + support + [marker] + theirs + [radar, scout]
            ok, why = purpose.clearance_ok(spawns, units)
            if not ok:
                raise ValueError(f"{family}-{variant}: {why}")
            files = {}
            for alternative in ("withdraw", "defend", "counterattack"):
                own, enemy = json.loads(json.dumps(source["bots"][0])), json.loads(json.dumps(source["bots"][1]))
                own["deadline"], own["expires"] = HORIZON, HORIZON + 30
                enemy["deadline"], enemy["expires"] = HORIZON, HORIZON + 30
                enemy["mission"] = "raid"
                targets = [None, "pursuit-target"]
                if alternative == "withdraw":
                    own["rally"] = rally
                    own["arrival_radius"] = ARRIVAL_RADIUS
                elif alternative == "defend":
                    own["mission"] = "defend"
                    own["rally"] = dict(own["region"]["center"])
                    own.pop("arrival_radius", None)
                    targets[0] = "hold-asset"
                else:
                    own["mission"] = "raid"
                    own["rally"] = dict(own["region"]["center"])
                    own.pop("arrival_radius", None)
                    targets[0] = "counterattack-target"
                scenario = {"catalog_path": "../inputs/catalog.json", "map_path": "../inputs/map.json", "map_size": MAP,
                            "max_ticks": HORIZON + 30, "name": f"{family}-{variant}-{alternative}", "schema_version": 1,
                            "seed": SEEDS[variant], "sensors": source["sensors"],
                            "starting_resources": source["starting_resources"], "mission_targets": targets,
                            "spawns": spawns, "bots": [own, enemy]}
                relative = f"{SPLIT[variant]}/{family}-{variant}-{alternative}.json"
                write(out / relative, scenario)
                files[alternative] = relative
            cases.append({
                "id": f"{family}-{variant}", "family": family, "variant": variant, "split": SPLIT[variant], "seed": SEEDS[variant],
                "files": files, "rally": rally, "strength_authoring_table": tables, "reason_for_order": reason,
                "assembly_circle": {"radius": ARRIVAL_RADIUS, "inset": ARRIVAL_INSET, "spacing": SPACING,
                                    "obligated_mobile_units": obligated, "stations_that_fit": fit,
                                    "fixed_reservations": fixed_points,
                                    "note": "greedy lower bound on capacity; no route model"},
                "pursuit": {"target": "pursuit-target", "rule": "slowest mobile unit of the force by catalog max_speed, first listed on ties",
                            "target_definition": ours[target_index]["definition"],
                            "legal_tracking": "pursuer radar tower plus a forward Flea disclose the target as ordinary contacts; no referee data"},
                "counterfight": {"defend_asset": "hold-asset (own unarmed armrad 180 behind the force's start centroid toward the rally, present in every alternative)",
                                 "counterattack_target": "counterattack-target (pursuer unit nearest the pursuit target at start)"},
                "operations_decision": "authored; scripted mission selection, not a learned Operations choice",
            })
    manifest = {
        "schema_version": 1, "task": "ACH-1043", "supersedes_for_teaching": "examples/bar-withdrawal-purpose (retained unchanged)",
        "status": "new exposed training (a) / development (b); acceptance written before any episode was run",
        "catalog_sha256": sha(out / "inputs/catalog.json"), "map_sha256": sha(out / "inputs/map.json"),
        "frozen_entries_identical_to_source": True, "added_definitions": ADDED_UNITS,
        "bar_source": exported.get("game_version"), "exporter_sha256": sha(minibar / "scripts/export_training_catalog.py"),
        "declared_alternatives": ["withdraw: Withdraw to the clear assembly circle, existing executor",
                                  "defend: Defend order on the own marker asset just behind the force's start",
                                  "counterattack: Raid on a named pursuer unit",
                                  "orderly withdrawal (enabled option): add as a fourth arm when root qualifies it"],
        "acceptance_declared_before_execution": acceptance(), "horizon_ticks": HORIZON, "cases": cases,
        "outputs": {p.relative_to(out).as_posix(): sha(p) for p in sorted(out.rglob("*.json"))},
    }
    write(out / "manifest.json", manifest)
    return manifest


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--minibar", type=Path, default=ROOT.parent / "minibar")
    parser.add_argument("--bar-root", type=Path, default=ROOT.parent / "Beyond-All-Reason")
    args = parser.parse_args()
    manifest = build(args.out, args.minibar, args.bar_root)
    for case in manifest["cases"]:
        c = case["assembly_circle"]
        print(case["id"], "obligated", c["obligated_mobile_units"], "stations fit", c["stations_that_fit"], "| target", case["pursuit"]["target_definition"])


if __name__ == "__main__":
    main()
