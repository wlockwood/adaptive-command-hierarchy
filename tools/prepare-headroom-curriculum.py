"""Freeze the ACH-1018 headroom curriculum (D2 development, R2 reserved) without running an episode.

Stdlib only. Every scenario is authored explicitly (real catalog units, unchanged map, unchanged
mission definitions, caps and learner options inherited from the ACH-1013 source archive). The
sets vary what the exposed cases do not: near-parity strength, rocket-dominant rosters with
light escorts, arrival-time spread of about 25 s or more (slow units start far back), three
range classes, an initially visible contact, a hidden contact ahead of the line of travel, and a
lateral hidden contact. Nothing here reads an outcome.
"""
from __future__ import annotations

import argparse
import copy
import hashlib
import json
import math
from collections import Counter
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
BASE = ROOT / "examples/bar-diverse-platoon-sources"
SEEDS = {"d2_train": [7, 19], "d2_dev": [31, 43], "r2": [401, 409]}
SOURCES = {"short": "train/00-raid-open-road-favorable-two-defenders.json",
           "long": "train/01-raid-crossfire-moderate-three-defenders.json",
           "defend": "development/00-defend-eastern-factory.json"}

# (partition, name, source, mirror_x, learner, enemy, asset, note)
# Coordinates are authored attacker-west / defender-east, then mirrored when asked.
# learner / enemy: lists of (definition, x, z). Scouts are placed by the generator.
SPECS = [
    ("d2_train", "raid-moderate-lag-split", "long", False,
     [("armwar", 400, 700), ("armrock", 460, 880), ("armart", 440, 520), ("armflash", 1020, 620),
      ("armpw", 950, 900), ("armpw", 980, 760)],
     [("armpw", 1800, 640), ("armpw", 1850, 900), ("armflash", 2050, 560), ("armflash", 2050, 980),
      ("armrock", 2000, 770)], (2400, 768), "moderate strength; slow guard starts far behind fast raiders"),
    ("d2_train", "raid-rocket-picket-visible", "short", False,
     [("armrock", 800, 600), ("armrock", 800, 770), ("armrock", 800, 940), ("armpw", 650, 700),
      ("armpw", 640, 560), ("armflash", 650, 850)],
     [("armpw", 1130, 770), ("armflash", 2050, 560), ("armflash", 2050, 980), ("armpw", 2000, 768)],
     (2420, 768), "rocket-dominant roster; an enemy picket is visible at tick 0"),
    ("d2_train", "raid-three-range-lateral-hidden", "short", True,
     [("armpw", 700, 560), ("armpw", 700, 980), ("armrock", 850, 770), ("armwar", 600, 770),
      ("armart", 520, 640)],
     [("armart", 2000, 430), ("armrock", 1500, 1330), ("armpw", 2050, 900), ("armflash", 2150, 640)],
     (2450, 768), "four range classes; a rocket waits hidden on the lateral flank"),
    ("d2_train", "raid-staggered-guard-artillery", "long", False,
     [("armflash", 1100, 500), ("armpw", 1050, 1050), ("armpw", 950, 770), ("armwar", 420, 640),
      ("armrock", 480, 900), ("armart", 430, 770)],
     [("armflash", 2100, 700), ("armpw", 1900, 560), ("armpw", 1900, 980), ("armflash", 2200, 900)],
     (2420, 768), "unequal start distances; guard and artillery start far back"),
    ("d2_dev", "raid-rocket-duel-even", "short", False,
     [("armrock", 850, 650), ("armrock", 850, 890), ("armpw", 700, 560), ("armpw", 700, 980),
      ("armwar", 620, 770)],
     [("armrock", 1950, 600), ("armrock", 1950, 940), ("armpw", 1800, 770), ("armflash", 2100, 768),
      ("armart", 2250, 500)], (2450, 768), "rocket duel at moderate advantage"),
    ("d2_dev", "raid-mirror-moderate-lag", "long", True,
     [("armwar", 400, 600), ("armart", 420, 900), ("armflash", 1000, 560), ("armflash", 1000, 980),
      ("armpw", 950, 770), ("armrock", 500, 760)],
     [("armpw", 1800, 650), ("armpw", 1850, 890), ("armflash", 2050, 760), ("armflash", 2150, 1000),
      ("armart", 2250, 500)], (2450, 768), "mirrored moderate strength; slow units far back"),
    ("d2_dev", "raid-visible-picket-guards", "long", False,
     [("armwar", 700, 640), ("armwar", 700, 900), ("armpw", 850, 770), ("armrock", 560, 770),
      ("armflash", 900, 560)],
     [("armflash", 1120, 640), ("armrock", 2000, 700), ("armpw", 2050, 900), ("armpw", 2050, 560),
      ("armart", 2250, 1000)], (2450, 768), "guard-heavy roster with an enemy raider visible at tick 0"),
    ("d2_dev", "raid-artillery-wide-hidden-ahead", "long", True,
     [("armart", 500, 620), ("armart", 500, 920), ("armrock", 560, 770), ("armpw", 900, 600),
      ("armpw", 900, 940), ("armwar", 700, 770)],
     [("armpw", 1350, 770), ("armrock", 2100, 770), ("armflash", 2050, 520), ("armflash", 2050, 1020)],
     (2450, 768), "hidden picket directly ahead on the line of travel"),
    ("r2", "raid-twin-rocket-lateral-north", "short", False,
     [("armrock", 820, 620), ("armrock", 820, 920), ("armpw", 680, 700), ("armpw", 680, 840),
      ("armflash", 600, 770), ("armwar", 470, 770)],
     [("armrock", 1560, 190), ("armflash", 2050, 640), ("armflash", 2050, 900), ("armart", 2250, 768),
      ("armpw", 1950, 768)], (2430, 768), "lateral hidden rocket on the north flank; mixed escorts"),
    ("r2", "raid-split-start-lag-long", "long", True,
     [("armart", 410, 700), ("armwar", 380, 840), ("armrock", 450, 560), ("armflash", 1080, 640),
      ("armpw", 1040, 900), ("armpw", 1000, 770), ("armpw", 1060, 540)],
     [("armflash", 2100, 700), ("armpw", 1900, 600), ("armpw", 1900, 940), ("armflash", 2200, 820),
      ("armrock", 2020, 770)], (2460, 768), "three slow-start units behind four fast ones"),
    ("r2", "raid-dual-guard-moderate", "long", False,
     [("armwar", 640, 640), ("armwar", 640, 900), ("armpw", 820, 560), ("armpw", 820, 980),
      ("armflash", 900, 770), ("armrock", 520, 770)],
     [("armwar", 2050, 700), ("armrock", 1980, 920), ("armflash", 2120, 560), ("armpw", 1880, 600),
      ("armpw", 1880, 940)], (2470, 768), "moderate strength with two guards against one"),
    ("r2", "raid-rocket-light-escort-picket", "short", True,
     [("armrock", 800, 620), ("armrock", 800, 800), ("armrock", 800, 980), ("armflash", 640, 770),
      ("armpw", 640, 600), ("armpw", 640, 940)],
     [("armflash", 2020, 580), ("armflash", 2020, 960), ("armpw", 1350, 770), ("armpw", 2000, 768)],
     (2430, 768), "rocket-dominant roster; hidden picket ahead"),
    ("r2", "raid-artillery-visible-start", "long", False,
     [("armart", 560, 640), ("armart", 560, 900), ("armrock", 700, 770), ("armpw", 900, 640),
      ("armpw", 900, 900), ("armpw", 960, 770)],
     [("armflash", 1210, 770), ("armrock", 2050, 700), ("armpw", 2000, 940), ("armflash", 2150, 520)],
     (2440, 768), "enemy raider visible at tick 0; long-range support behind"),
    ("r2", "defend-mixed-reserve-yard", "defend", True,
     [("armwar", 900, 600), ("armrock", 1020, 930), ("armart", 820, 820), ("armpw", 1150, 700),
      ("armpw", 1150, 900)],
     [("armflash", 2200, 400), ("armflash", 2200, 1100), ("armpw", 2350, 700), ("armwar", 2450, 960)],
     (735, 768), "defend a factory against a mixed raid; policy has all four plans available"),
]


def encode(value):
    return (json.dumps(value, indent=2, sort_keys=True, allow_nan=False) + "\n").encode()


def digest(data):
    return hashlib.sha256(data).hexdigest()


def signature(scenario):
    value = copy.deepcopy(scenario)
    for key in ["name", "seed", "catalog_path", "map_path"]:
        value.pop(key, None)
    return digest(encode(value))


def mirror(point):
    return {"x": round(3072 - point["x"], 6), "z": round(point["z"], 6)}


def build(spec, catalog):
    partition, name, source_key, flip, learner, enemy, asset, note = spec
    source = json.loads((BASE / SOURCES[source_key]).read_bytes())
    defend = source_key == "defend"
    scenario = {k: copy.deepcopy(v) for k, v in source.items() if k not in ("spawns",)}
    scenario["name"] = name
    scenario["seed"] = SEEDS[partition][0]
    scenario["catalog_path"] = "../inputs/catalog.json"
    scenario["map_path"] = "../inputs/map.json"
    spawns = []
    for definition, x, z in learner:
        spawns.append({"definition": definition, "position": {"x": x, "z": z}, "side": 0})
    for definition, x, z in enemy:
        spawns.append({"definition": definition, "position": {"x": x, "z": z}, "side": 1})
    if defend:
        # Defender (side 0) owns the home asset; the opponent's scout watches it.
        asset_x, asset_z = asset
        spawns.append({"definition": "armlab", "name": "home-asset", "position": {"x": asset_x, "z": asset_z}, "side": 0})
        spawns.append({"definition": "armflea", "name": "recon-side-1",
                       "position": {"x": asset_x - 354, "z": asset_z - 354}, "side": 1})
        # Defender asset is on the attacker-west side in the source; authored un-mirrored.
    else:
        asset_x, asset_z = asset
        spawns.append({"definition": "armlab", "name": "enemy-asset", "position": {"x": asset_x, "z": asset_z}, "side": 1})
        spawns.append({"definition": "armflea", "name": "recon-side-0",
                       "position": {"x": asset_x + 460, "z": asset_z + 90}, "side": 0})
    # Mission rallies: attackers retreat to their west edge, defenders to the east edge (as sources).
    for bot in scenario["bots"]:
        pass
    if flip:
        for spawn in spawns:
            spawn["position"] = mirror(spawn["position"])
        for bot in scenario["bots"]:
            bot["rally"] = mirror(bot["rally"])
    scenario["spawns"] = spawns
    # The scout sits within sight of the asset on the outward side; recompute after mirroring.
    for scout in [s for s in spawns if s.get("name", "").startswith("recon-")]:
        target = next(s for s in spawns if s.get("name") in ("enemy-asset", "home-asset"))
        if scout["definition"] != "armflea":
            raise ValueError("unexpected scout")
        if not defend:
            sign = -1 if target["position"]["x"] < 1536 else 1
            scout["position"] = {"x": target["position"]["x"] + sign * 460, "z": target["position"]["z"] + 90}
        else:
            sign = -1 if target["position"]["x"] < 1536 else 1
            scout["position"] = {"x": target["position"]["x"] + sign * 354, "z": target["position"]["z"] - 354}
    return scenario


def validate(scenario, catalog, note):
    name = scenario["name"]
    for spawn in scenario["spawns"]:
        p = spawn["position"]
        if not (0 < p["x"] < 3072 and 0 < p["z"] < 1536):
            raise ValueError(f"out of map: {name} {spawn}")
        if spawn["definition"] not in catalog:
            raise ValueError(f"unknown definition: {name}")
    # Spacing: no two non-scout units closer than 60 world units (no stacked spawns).
    mobiles = [s for s in scenario["spawns"] if s["definition"] != "armlab"]
    for i, a in enumerate(mobiles):
        for b in mobiles[i + 1:]:
            if math.dist(tuple(a["position"].values()), tuple(b["position"].values())) < 60:
                raise ValueError(f"spawns too close: {name}")
    return {"note": note}


def initial_visibility(scenario, catalog):
    """Enemy mobiles visible to any own unit at tick 0 (declared, not a filter)."""
    visible = []
    side0 = [s for s in scenario["spawns"] if s["side"] == 0]
    for e in [s for s in scenario["spawns"] if s["side"] == 1 and s["definition"] not in ("armlab", "armflea")]:
        for u in side0:
            if math.dist(tuple(e["position"].values()), tuple(u["position"].values())) <= catalog[u["definition"]]["sight_distance"]:
                visible.append(e["definition"])
                break
    return visible


def strength(scenario, catalog):
    def totals(side):
        hp = dps = 0.0
        for s in scenario["spawns"]:
            if s["side"] != side or s["definition"] in ("armlab", "armflea"):
                continue
            u = catalog[s["definition"]]
            hp += u["health"]
            dps += sum(w["damage"] * w["projectiles"] * max(w["burst"], 1) / max(w["reload"], 0.01)
                       for w in u["simulation"]["weapons"])
        return hp, dps
    h0, d0 = totals(0)
    h1, d1 = totals(1)
    return {"hp_ratio": round(h0 / h1, 2), "dps_ratio": round(d0 / d1, 2)}


def eta_spread(scenario, catalog):
    asset = next((s for s in scenario["spawns"] if s.get("name") == "enemy-asset"), None)
    if not asset:
        return None
    times = []
    for s in scenario["spawns"]:
        if s["side"] != 0 or s["definition"] in ("armflea", "armlab"):
            continue
        u = catalog[s["definition"]]["simulation"]
        rng = max(w["range"] for w in u["weapons"])
        d = math.dist(tuple(s["position"].values()), tuple(asset["position"].values())) - rng
        times.append(d / u["max_speed"])
    return round(max(times) - min(times), 1)


def prepare(output):
    if output.exists():
        raise ValueError(f"refusing to overwrite {output}")
    resource_scenario = BASE / SOURCES["short"]
    paths = json.loads(resource_scenario.read_bytes())
    catalog_bytes = (resource_scenario.parent / paths["catalog_path"]).read_bytes()
    map_bytes = (resource_scenario.parent / paths["map_path"]).read_bytes()
    catalog = json.loads(catalog_bytes)["unit_catalog"]
    files = {"inputs/catalog.json": catalog_bytes, "inputs/map.json": map_bytes}
    records, signatures = [], set()
    for spec in SPECS:
        scenario = build(spec, catalog)
        info = validate(scenario, catalog, spec[-1])
        ident = signature(scenario)
        if ident in signatures:
            raise ValueError(f"duplicate identity {scenario['name']}")
        signatures.add(ident)
        relative = f"{spec[0]}/{scenario['name']}.json"
        files[relative] = encode(scenario)
        roster = {}
        for side in (0, 1):
            units = [s for s in scenario["spawns"] if s["side"] == side]
            roster[str(side)] = dict(sorted(Counter(s["definition"] for s in units).items()))
        records.append({
            "path": relative, "partition": spec[0], "seeds": SEEDS[spec[0]], "source": SOURCES[spec[2]],
            "source_sha256": digest((BASE / SOURCES[spec[2]]).read_bytes()), "mirrored_x": spec[3],
            "intent": info["note"], "identity_sha256": ident, "roster": roster,
            "nominal_strength": strength(scenario, catalog),
            "arrival_time_spread_seconds": eta_spread(scenario, catalog),
            "enemy_visible_at_tick0": initial_visibility(scenario, catalog),
            "max_ticks": scenario["max_ticks"],
            "mission_pair": [b["mission"] for b in scenario["bots"]]})
    guards = []
    config = json.loads((BASE / "source-index.json").read_bytes())
    for field, seed_field in [("train", "seeds"), ("development", "development_seeds")]:
        for relative in config[field]:
            data = (BASE / relative).read_bytes()
            if signature(json.loads(data)) in signatures:
                raise ValueError("new scenario duplicates an existing guard")
            guards.append({"path": f"../bar-diverse-platoon-sources/{relative}", "sha256": digest(data),
                           "seeds": config[seed_field], "original_partition": field})
    manifest = {
        "schema_version": 1, "status": "predeclared before any ACH-1018 episode",
        "seeds": SEEDS, "scenarios": records, "existing_guards": guards,
        "counts": {"d2_cells": 16, "guard_cells": 12, "r2_cells": 12},
        "rules": {
            "d2": "May enter training and selection together with the 12 original guards (28 cells).",
            "r2": "Reserved: execute once, after every arm's policy is frozen; never train or select on it.",
            "feasibility": "Scripted controls (coordinated, direct, pincer) may be run on a candidate set for feasibility only; no learned policy sees any R2 cell before the final evaluation.",
            "not_exposed": "None of these scenarios reuses an exposed or consumed geometry; sources are templates, rosters and positions are authored.",
        },
        "output_sha256": {name: digest(data) for name, data in sorted(files.items())},
    }
    files["split-manifest.json"] = encode(manifest)
    output.mkdir(parents=True, exist_ok=False)
    for name, data in files.items():
        path = output / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(data)
    return manifest


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", required=True, type=Path)
    prepare(parser.parse_args().out)
