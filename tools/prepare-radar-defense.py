#!/usr/bin/env python3
"""ACH-1038: freeze a NEW Defend fixture with an explicit friendly radar tower.

Adds the BAR Radar Tower (armrad) to a source-exported catalog and to a copy of
the exposed Defend development case. Existing catalog entries, the map and the
source scenario's spawns, missions and sensors are byte-for-byte facts of the
frozen ACH-1022 bundle; this tool refuses to overwrite and refuses to continue
if any existing unit entry differs after re-export.

Run with --out pointing at a NEW directory. No episode is executed and no
outcome is read.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import math
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SOURCE = ROOT / "examples/bar-extended-platoons"
SOURCE_SCENARIO = SOURCE / "development/defend-offset-yard-mixed-raid.json"
EXISTING_UNITS = ["armart", "armflash", "armflea", "armlab", "armpw", "armrock", "armwar"]
RADAR_UNIT = "armrad"
RADAR_NAME = "home-radar"
RADAR_POSITION = {"x": 2470.0, "z": 900.0}
MIN_SPAWN_CLEARANCE = 60.0


def read(path):
    return json.loads(Path(path).read_text(encoding="utf-8-sig"))


def write(path, value):
    Path(path).parent.mkdir(parents=True, exist_ok=True)
    with Path(path).open("x", encoding="utf-8", newline="\n") as handle:
        json.dump(value, handle, indent=2, sort_keys=True)
        handle.write("\n")


def sha(path):
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


def changed_entries(old_catalog, new_catalog):
    """Names of existing units whose exported entry is not identical."""
    return [name for name in old_catalog["unit_catalog"]
            if new_catalog["unit_catalog"].get(name) != old_catalog["unit_catalog"][name]]


def clearance(position, spawns, units):
    """Smallest centre gap to any spawn beyond the sum of physical radii."""
    gaps = []
    for spawn in spawns:
        radius = units[spawn["definition"]]["simulation"]["radius"]
        distance = math.hypot(position["x"] - spawn["position"]["x"], position["z"] - spawn["position"]["z"])
        gaps.append(distance - radius - units[RADAR_UNIT]["simulation"]["radius"])
    return min(gaps)


def coverage(radar_radius, radar_position, scenario):
    """Geometric radar reach over the incoming avenue; says nothing about terrain,
    detection error, jamming or whether any actor uses the contact."""
    asset = next(s for s in scenario["spawns"] if s.get("name") == "home-asset")["position"]
    foes = [s["position"] for s in scenario["spawns"] if s["side"] == 1]
    start = {"x": sum(p["x"] for p in foes) / len(foes), "z": sum(p["z"] for p in foes) / len(foes)}
    avenue = [{"x": start["x"] + (asset["x"] - start["x"]) * t / 20,
               "z": start["z"] + (asset["z"] - start["z"]) * t / 20} for t in range(21)]
    reach = lambda p: math.hypot(p["x"] - radar_position["x"], p["z"] - radar_position["z"])
    return {
        "radar_radius": radar_radius,
        "enemy_spawn_distances": sorted(round(reach(p), 1) for p in foes),
        "enemy_spawns_covered_at_tick0": sum(reach(p) <= radar_radius for p in foes),
        "enemy_spawns": len(foes),
        "avenue_samples_covered": sum(reach(p) <= radar_radius for p in avenue),
        "avenue_samples": len(avenue),
        "avenue_centroid_start": start,
    }


def mcp_records(minibar, names):
    messages = [
        {"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
            "protocolVersion": "2025-06-18", "capabilities": {},
            "clientInfo": {"name": "ach-radar-defense", "version": "1"}}},
        {"jsonrpc": "2.0", "method": "notifications/initialized"},
        {"jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": {"name": "get_units", "arguments": {"names": names}}},
        {"jsonrpc": "2.0", "id": 3, "method": "tools/call",
         "params": {"name": "check_db_freshness", "arguments": {"units": names, "limit": 20}}},
    ]
    process = subprocess.run([sys.executable, "-B", str(minibar / "scripts/unit_db_mcp.py")],
                             input="\n".join(json.dumps(m) for m in messages) + "\n",
                             text=True, encoding="utf-8", capture_output=True, check=True)
    replies = {}
    for line in process.stdout.splitlines():
        reply = json.loads(line)
        if "error" in reply:
            raise ValueError(reply["error"])
        replies[reply["id"]] = reply["result"]
    facts, freshness = replies[2]["structuredContent"], replies[3]["structuredContent"]
    if facts["unresolved"] or not freshness["up_to_date"]:
        raise ValueError({"unresolved": facts["unresolved"], "freshness": freshness})
    return facts["units"], freshness


def build(out, minibar, bar_root):
    if out.exists():
        raise ValueError(f"refusing to overwrite existing fixture: {out}")
    old_catalog = read(SOURCE / "inputs/catalog.json")
    with tempfile.TemporaryDirectory() as scratch:
        subprocess.run([sys.executable, "-B", str(minibar / "scripts/export_training_catalog.py"),
                        "--bar-root", str(bar_root), "--out", scratch, *EXISTING_UNITS, RADAR_UNIT], check=True)
        exported = read(Path(scratch) / "catalog.json")
        source_manifest = read(Path(scratch) / "manifest.json")
    if source_manifest["rejected"]:
        raise ValueError(source_manifest["rejected"])
    different = changed_entries(old_catalog, exported)
    if different:
        raise ValueError(f"re-export changed frozen unit entries: {different}")
    metadata = lambda c: {k: v for k, v in c.items() if k != "unit_catalog"}
    if metadata(old_catalog) != metadata(exported):
        raise ValueError("re-export changed catalog metadata")
    if set(exported["unit_catalog"]) != set(EXISTING_UNITS) | {RADAR_UNIT}:
        raise ValueError("unexpected exported unit set")
    units = exported["unit_catalog"]
    radar = units[RADAR_UNIT]
    records, freshness = mcp_records(minibar, [RADAR_UNIT])
    record = records[RADAR_UNIT]
    assert radar["health"] == record["health"] and radar["metal_cost"] == record["cost"]["metal"]
    assert radar["radar_radius"] > 0
    assert radar["simulation"]["max_speed"] == 0 and not radar["simulation"]["weapons"]
    assert not radar["is_factory"] and not radar["is_builder"] and not radar["is_mobile"]

    scenario = read(SOURCE_SCENARIO)
    scenario["catalog_path"] = "../inputs/catalog.json"
    scenario["map_path"] = "../inputs/map.json"
    gap = clearance(RADAR_POSITION, scenario["spawns"], units)
    if gap < MIN_SPAWN_CLEARANCE:
        raise ValueError(f"radar overlaps a spawn: clearance {gap:.1f}")
    region = next(b for b in scenario["bots"] if b["mission"] == "defend")["region"]
    center, radius = region["center"], region["radius"]
    if math.hypot(RADAR_POSITION["x"] - center["x"], RADAR_POSITION["z"] - center["z"]) > radius:
        raise ValueError("radar outside the Defend authority region")
    with_radar = json.loads(json.dumps(scenario))
    with_radar["name"] = "defend-offset-yard-radar"
    with_radar["spawns"].append({"definition": RADAR_UNIT, "name": RADAR_NAME, "position": RADAR_POSITION, "side": 0})
    control = json.loads(json.dumps(scenario))
    control["name"] = "defend-offset-yard-radar-control"

    write(out / "inputs/catalog.json", exported)
    (out / "inputs/map.json").write_bytes((SOURCE / "inputs/map.json").read_bytes())
    write(out / "inputs/manifest.json", source_manifest)
    write(out / "inputs/unit-db-records.json", {"units": records, "freshness": freshness})
    write(out / "development/defend-offset-yard-radar.json", with_radar)
    write(out / "development/defend-offset-yard-radar-control.json", control)
    manifest = {
        "schema_version": 1,
        "task": "ACH-1038",
        "status": "new exposed development pair; no outcome was read to choose it",
        "source_scenario": SOURCE_SCENARIO.relative_to(ROOT).as_posix(),
        "source_scenario_sha256": sha(SOURCE_SCENARIO),
        "source_catalog_sha256": sha(SOURCE / "inputs/catalog.json"),
        "catalog_sha256": sha(out / "inputs/catalog.json"),
        "map_sha256": sha(out / "inputs/map.json"),
        "existing_unit_entries_identical_to_source": True,
        "added_definition": RADAR_UNIT,
        "added_definition_facts": {
            "human_name": radar["human_name"], "health": radar["health"],
            "metal_cost": radar["metal_cost"], "energy_cost": radar["energy_cost"],
            "radar_radius": radar["radar_radius"], "sight_distance": radar["sight_distance"],
            "energy_upkeep": radar["energy_upkeep"], "onoffable": radar["onoffable"],
            "activate_when_built": radar["activate_when_built"], "is_mobile": radar["is_mobile"],
            "weapons": len(radar["simulation"]["weapons"]),
        },
        "bar_source": exported.get("game_version"),
        "exporter": {"path": "MiniBAR scripts/export_training_catalog.py", "sha256": sha(minibar / "scripts/export_training_catalog.py"),
                     "converter_sha256": sha(minibar / "scripts/make_catalog.py")},
        "unit_db_freshness": freshness,
        "radar_spawn": {"name": RADAR_NAME, "side": 0, "position": RADAR_POSITION, "min_spawn_clearance": round(gap, 1)},
        "radar_geometry": coverage(radar["radar_radius"], RADAR_POSITION, scenario),
        "pair": {"radar": "development/defend-offset-yard-radar.json",
                 "control": "development/defend-offset-yard-radar-control.json",
                 "difference": "only the home-radar spawn; both use the extended catalog with armrad"},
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
    print(json.dumps({k: manifest[k] for k in ("catalog_sha256", "radar_spawn", "radar_geometry")}, indent=2))


if __name__ == "__main__":
    main()
