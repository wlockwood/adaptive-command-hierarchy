"""Freeze a BAR-backed platoon curriculum without rewriting prior experiments.

Uses MiniBAR's unit DB MCP over stdio and its source-checked tactical exporter.
Run with --out pointing to a NEW directory; generated JSON is standalone.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import math
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
ROLES = {
    "line-infantry": "armpw",
    "raider": "armflash",
    "skirmisher": "armrock",
    "guard": "armwar",
    "artillery": "armart",
    "scout": "armflea",
    "factory-asset": "armlab",
}


def read(path):
    return json.loads(Path(path).read_text(encoding="utf-8-sig"))


def write(path, value):
    Path(path).parent.mkdir(parents=True, exist_ok=True)
    Path(path).write_text(json.dumps(value, indent=2, sort_keys=True) + "\n", encoding="utf-8")


def sha(path):
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


def mcp_facts(minibar):
    messages = [
        {"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
            "protocolVersion": "2025-06-18", "capabilities": {},
            "clientInfo": {"name": "ach-bar-curriculum", "version": "1"}}},
        {"jsonrpc": "2.0", "method": "notifications/initialized"},
    ]
    for i, (name, arguments) in enumerate([
        ("get_units", {"names": list(ROLES.values())}),
        ("check_db_freshness", {"units": list(ROLES.values()), "limit": 20}),
    ], 2):
        messages.append({"jsonrpc": "2.0", "id": i, "method": "tools/call",
                         "params": {"name": name, "arguments": arguments}})
    process = subprocess.run(
        [sys.executable, "-B", str(minibar / "scripts/unit_db_mcp.py")],
        input="\n".join(json.dumps(m) for m in messages) + "\n",
        text=True, encoding="utf-8", capture_output=True, check=True,
    )
    replies = {}
    for line in process.stdout.splitlines():
        reply = json.loads(line)
        if "error" in reply:
            raise ValueError(reply["error"])
        result = reply["result"]
        if result.get("isError"):
            raise ValueError(result["content"])
        replies[reply["id"]] = result
    facts = replies[2]["structuredContent"]
    freshness = replies[3]["structuredContent"]
    if facts["unresolved"] or not freshness["up_to_date"] or freshness["units_checked"] != len(ROLES):
        raise ValueError({"unresolved": facts["unresolved"], "freshness": freshness})
    return facts["units"], freshness


def recon_position(scenario, side, target, units):
    """Author a real forward/flanking scout, clear of known initial weapon range.

    This is scenario construction, not an actor sensor or hidden-state feature.
    No outcomes are read. A named target needs initial legal LOS in this adapter.
    """
    candidates = []
    for i in range(32):
        angle = math.tau * i / 32
        point = {"x": target["x"] + 500 * math.cos(angle),
                 "z": target["z"] + 500 * math.sin(angle)}
        if not all(64 <= point[k] <= scenario["map_size"][k] - 64 for k in ["x", "z"]):
            continue
        threats = [s for s in scenario["spawns"]
                   if s["side"] != side and units[s["definition"]]["simulation"]["weapons"]]
        clearance = min((math.hypot(point["x"] - s["position"]["x"], point["z"] - s["position"]["z"])
                         - max(w["range"] for w in units[s["definition"]]["simulation"]["weapons"])
                         for s in threats), default=10000)
        candidates.append((clearance, point))
    if not candidates:
        raise ValueError("no in-bounds initial scout position")
    return max(candidates, key=lambda item: item[0])[1]


def build(output, minibar, bar_root):
    if output.exists():
        raise ValueError(f"refusing to overwrite existing curriculum: {output}")
    facts, freshness = mcp_facts(minibar)
    inputs = output / "inputs"
    inputs.mkdir(parents=True)
    subprocess.run([sys.executable, "-B", str(minibar / "scripts/export_training_catalog.py"),
                    "--bar-root", str(bar_root), "--out", str(inputs), *ROLES.values()], check=True)
    manifest = read(inputs / "manifest.json")
    if manifest["rejected"]:
        raise ValueError(manifest["rejected"])
    catalog = read(inputs / "catalog.json")
    units = catalog["unit_catalog"]
    # MiniBAR also requests BOT for its internal flat combat terrain view.
    movement_classes = sorted({u["movement_class"] for u in units.values() if u["movement_class"]} | {"BOT"})
    write(inputs / "map.json", {
        "map_name": "ACH flat BAR-role training geometry (synthetic terrain)",
        "map_size": [3072, 1536], "water_level": 0,
        "terrain": {"heights": [[0, 0], [0, 0]],
                    "movement_classes": {name: [[True, True], [True, True]] for name in movement_classes}},
        "metal_spots": [], "geothermal_spots": [],
    })
    # Independent cross-check: identity, health, cost, movement and effective
    # timing/range must agree with the MCP records, not hand-entered role stats.
    for code, record in facts.items():
        unit = units[code]
        assert unit["health"] == record["health"], code
        assert unit["metal_cost"] == record["cost"]["metal"], code
        assert unit["energy_cost"] == record["cost"]["energy"], code
        assert unit["build_time"] == record["cost"]["buildtime"], code
        assert unit["simulation"]["max_speed"] == (record["movement"]["speed"] if record["movement"] else 0), code
        for weapon, native in zip(unit["simulation"]["weapons"], record["weapons"], strict=True):
            assert weapon["range"] == native["range"], code
            assert weapon["reload"] == native["reload_s"], code
            assert weapon["damage"] == native["vs"]["land"]["damage"], code
    write(inputs / "unit-db-records.json", {"units": facts, "freshness": freshness})
    # The exporter also creates a different MiniBAR matchup format; it is not
    # consumed by ACH. Keep its source manifest, but omit that unrelated file.
    (inputs / "matchups.json").unlink()
    source = ROOT / "examples/platoon-curriculum"
    cases = []
    for split in ["training", "development", "assessment", "transfer"]:
        for path in sorted((source / split).glob("*.json")):
            scenario = read(path)
            scenario["map_path"] = "../inputs/map.json"
            for point in [scenario["map_size"], *[s["position"] for s in scenario["spawns"]]]:
                for key in ["x", "z"]:
                    point[key] *= 3
            for spawn in scenario["spawns"]:
                spawn["definition"] = ROLES[spawn["definition"]]
            scenario["max_ticks"] = (scenario["max_ticks"] - 30) * 3 + 30
            scenario["starting_resources"] = {"metal": 2000, "energy": 10000}
            for bot in scenario["bots"]:
                if isinstance(bot["rally"], list):
                    bot["rally"] = dict(zip(["x", "z"], bot["rally"], strict=True))
                for point in [bot["region"]["center"], bot["rally"]]:
                    for key in ["x", "z"]:
                        point[key] *= 3
                bot["region"]["radius"] *= 3
                bot["deadline"] *= 3
                bot["expires"] = bot["deadline"] + 30
                bot["product"] = "armpw"
            # Source catalog sensors apply. These values only configure the
            # legacy fixture definitions, which are absent from all spawns.
            scenario["sensors"] = [{"sight": 0, "radar": 0, "error": 8}] * 2
            scouts = []
            for side, bot in enumerate(scenario["bots"]):
                if bot["mission"] != "raid":
                    continue
                target_name = scenario.get("mission_targets", [None, None])[side]
                if target_name:
                    target = next(s["position"] for s in scenario["spawns"] if s.get("name") == target_name)
                    position = recon_position(scenario, side, target, units)
                else:
                    # Withdrawal pursuit starts with the original real force;
                    # scout stays with it and does not grant a named objective.
                    own = next(s["position"] for s in scenario["spawns"] if s["side"] == side)
                    position = {"x": own["x"], "z": max(64, own["z"] - 80)}
                scout = {"side": side, "definition": "armflea", "name": f"recon-side-{side}", "position": position}
                scenario["spawns"].append(scout)
                scouts.append(scout)
            write(output / split / path.name, scenario)
            cases.append({"path": f"{split}/{path.name}", "source_sha256": sha(path), "recon_spawns": scouts})
    for hidden in [8, 16]:
        for seed in [1, 2]:
            config = read(source / "campaign.json")
            config.update(hidden=hidden, seed=seed)
            write(output / f"campaign-hidden{hidden}-seed{seed}.json", config)
    write(output / "roles.json", {"schema_version": 1, "roles": ROLES,
          "notes": ["Role assignments are this curriculum's choices, not extra unit bonuses.",
                    "Mixed Armada bots and vehicles; Bot Lab is a target, not a producer of the vehicles.",
                    "Shellshocker is slower than Pawn/Blitz but faster than Centurion; do not fabricate an artillery speed penalty."]})
    write(output / "provenance.json", {"schema_version": 1, "source_revision": manifest["source_revision"],
          "catalog_sha256": sha(inputs / "catalog.json"), "map_sha256": sha(inputs / "map.json"), "mcp_freshness": freshness,
          "source_manifest": "inputs/manifest.json", "role_map": "roles.json", "cases": cases,
          "geometry_scale": 3, "deadline_scale": 3, "extra_expiry_ticks": 30,
          "supply": {"requested_starting_resources": {"metal": 2000, "energy": 10000},
                     "native_initial_storage_cap_each": 1000, "base_income": 0,
                     "note": "The source export manifest's 1M supply assumption describes its standalone matchup profile, not these ACH episodes."},
          "status": "new source-backed experiment; prior synthetic results do not qualify these encounters"})


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--minibar-root", type=Path, default=ROOT.parent / "minibar")
    parser.add_argument("--bar-root", type=Path, default=ROOT.parent / "Beyond-All-Reason")
    args = parser.parse_args()
    try:
        build(args.out.resolve(), args.minibar_root.resolve(), args.bar_root.resolve())
    except (ValueError, AssertionError, OSError, subprocess.SubprocessError) as error:
        parser.exit(1, f"BAR curriculum: {error}\n")
    print(f"Frozen BAR curriculum: {args.out}")


if __name__ == "__main__":
    main()
