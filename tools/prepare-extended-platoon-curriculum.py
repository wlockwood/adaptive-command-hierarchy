"""Freeze ACH-1022 inputs only; never execute episodes or inspect outcomes.

The archive bytes are pinned, not reserialized. Run from any checkout containing
this tool and examples/bar-diverse-platoon-sources (no runs/ dependency).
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
SEEDS = {"train": [307, 311], "development": [313, 317], "evaluation": [401, 409]}
SOURCES = {
    "raid": "train/00-raid-open-road-favorable-two-defenders.json",
    "long": "train/01-raid-crossfire-moderate-three-defenders.json",
    "defend": "development/00-defend-eastern-factory.json",
    "withdraw": "development/02-withdraw-southwest-column.json",
}
SOURCE_HASHES = {
    SOURCES["raid"]: "1d7077e6896371b32b4de8241fc998ec7b344f51a13f1f7c1d25bc096a42e93a",
    SOURCES["long"]: "8b505c90be2b8901e8f5b2b323e1b5a85a15b1d8a84a00a6a68426e2d75d6443",
    SOURCES["defend"]: "be358f2a5b5436e703b6ac923831f491d847aa7fd95dc4e0d64bb6ca3192ded5",
    SOURCES["withdraw"]: "380e9b155d7a2c38614d79c5546e9ec4186d08813d9c6ed4f93c5300c7816c6d",
}
CATALOG_SHA = "7fe015b5d22c26afd409c7526a0156cb0ac018d01f5e60322f027a9ab8d75acc"
MAP_SHA = "a6cfe2c14378c44ab693187b71931591662ea45f5c6167d8b45a543de4449a12"
ROLES = {"armpw": "short-range infantry", "armflash": "fast short-range raider",
         "armwar": "slow short-range guard", "armrock": "rocket skirmisher",
         "armart": "slow long-range artillery", "armflea": "legal LOS scout", "armlab": "mission asset"}

# partition, name, source, mirror x, learner, enemy, asset, scout offset, intent.
# Every coordinate/roster choice is predeclared before any policy preflight.
SPECS = [
    ("train", "raid-rockets-head-on-picket", "raid", False,
     [("armrock",780,570),("armrock",780,770),("armrock",780,970),("armpw",640,650),("armflash",640,900)],
     [("armpw",1120,770),("armrock",1890,560),("armflash",1990,930),("armpw",2110,750)],
     (2370,710),(480,90), "rocket majority; currently visible head-on picket; scarce short-range witness"),
    ("train", "raid-lagging-guard-wide-column", "long", True,
     [("armwar",350,550),("armart",400,950),("armrock",510,770),("armflash",1140,620),("armpw",1080,900),("armpw",1020,760)],
     [("armwar",1940,650),("armpw",1810,960),("armflash",2120,1010),("armrock",2110,450)],
     (2420,880),(450,-180), "slow guard/artillery lag behind fast column; oblique target approach"),
    ("train", "raid-hidden-north-rocket-flank", "raid", False,
     [("armwar",620,690),("armrock",770,840),("armpw",880,560),("armpw",880,1040),("armflash",650,1000)],
     [("armrock",1390,180),("armpw",1800,650),("armflash",2000,1000),("armart",2140,470)],
     (2380,960),(470,130), "initially hidden north flank; three weapon classes; side approach"),
    ("train", "raid-visible-south-raider-crossing", "long", False,
     [("armrock",650,720),("armrock",650,930),("armart",460,520),("armpw",910,750),("armflash",850,1040)],
     [("armflash",1120,1100),("armwar",1990,620),("armpw",1850,850),("armrock",2160,1030)],
     (2380,550),(450,-190), "visible lateral fast contact; contact memory may emerge naturally after LOS loss"),
    ("train", "raid-artillery-short-escort-screen", "long", True,
     [("armart",420,580),("armart",420,970),("armwar",540,770),("armpw",1040,640),("armpw",1040,900),("armflash",970,1050)],
     [("armrock",1820,600),("armflash",1940,950),("armpw",2060,760),("armart",2220,1120)],
     (2400,770),(470,120), "two artillery with short-range escorts; large arrival spread"),
    ("train", "raid-even-guards-hidden-ahead", "raid", False,
     [("armwar",650,650),("armrock",730,930),("armpw",850,790),("armflash",730,470)],
     [("armpw",1340,790),("armwar",1920,670),("armflash",2050,960),("armrock",2170,480)],
     (2390,850),(470,-150), "near-parity actual health; hidden infantry ahead; full-range mix"),
    ("train", "raid-rockets-low-sight-oblique", "long", True,
     [("armrock",790,500),("armrock",790,780),("armrock",790,1060),("armpw",510,650),("armpw",510,940)],
     [("armwar",1900,700),("armpw",1750,1000),("armflash",2110,430),("armart",2170,1020)],
     (2390,1050),(430,250), "rocket range exceeds own sight; scout witnesses from target flank"),
    ("train", "raid-tight-start-lateral-guard", "raid", True,
     [("armwar",680,690),("armrock",760,760),("armflash",840,690),("armpw",680,830),("armpw",840,830)],
     [("armwar",1480,1310),("armrock",1890,570),("armpw",2010,810),("armflash",2130,1040)],
     (2390,660),(480,-80), "tight but nonoverlapping start; hidden southern guard; contrasted wide-column geometry"),
    ("development", "raid-rocket-trio-north-target", "long", False,
     [("armrock",710,550),("armrock",710,850),("armrock",710,1150),("armpw",520,710),("armflash",540,1010)],
     [("armflash",1050,1010),("armwar",1900,700),("armpw",2040,1030),("armrock",2150,390)],
     (2410,510),(460,-160), "rocket dominance with visible raider on a side approach"),
    ("development", "raid-split-guard-hidden-south", "long", True,
     [("armwar",370,970),("armart",420,560),("armrock",570,780),("armflash",1090,520),("armpw",1020,980)],
     [("armrock",1450,1350),("armwar",1940,830),("armpw",2060,540),("armflash",2180,1090)],
     (2400,900),(460,170), "long lag and hidden south flank; five-unit mixed roster"),
    ("development", "raid-two-guards-visible-contact", "raid", False,
     [("armwar",700,580),("armwar",700,970),("armrock",500,780),("armpw",930,770),("armflash",860,1100)],
     [("armflash",1210,770),("armrock",1940,560),("armart",2190,940),("armpw",2020,780)],
     (2400,730),(450,-190), "guard-heavy support; visible fast contact against remembered future contacts"),
    ("development", "raid-artillery-rocket-offset-asset", "long", True,
     [("armart",440,650),("armart",440,1000),("armrock",620,820),("armpw",970,570),("armpw",970,1100)],
     [("armpw",1420,840),("armwar",1990,590),("armrock",2080,1030),("armflash",2180,800)],
     (2410,1110),(480,20), "target far from region centre; hidden forward infantry; mixed support"),
    ("development", "defend-offset-yard-mixed-raid", "defend", True,
     [("armwar",900,550),("armrock",1040,920),("armart",780,1060),("armpw",1190,730),("armflash",1070,470)],
     [("armflash",2150,450),("armflash",2150,1130),("armwar",2370,830),("armrock",2270,640),("armpw",2390,1050)],
     (720,800),(-400,-220), "guard: own named asset, active opposing raid; unchanged defend objective"),
    ("development", "withdraw-spread-pursued-column", "withdraw", False,
     [("armpw",1350,390),("armflash",1460,550),("armwar",1550,760),("armrock",1390,970),("armart",1590,1130)],
     [("armwar",2030,380),("armflash",2180,620),("armrock",2080,890),("armpw",2190,1130),("armart",2300,970)],
     None,None, "guard: physical withdrawal to inherited rally; masked Regroup remains a guard"),
    ("evaluation", "raid-rockets-dual-flank-low-target", "long", True,
     [("armrock",760,470),("armrock",760,760),("armrock",760,1080),("armwar",420,900),("armpw",1010,600)],
     [("armrock",1490,170),("armflash",1570,1370),("armwar",1990,720),("armpw",2120,1060)],
     (2390,1180),(480,-50), "reserved combination: rocket dominance, lagging guard and two hidden flanks"),
    ("evaluation", "raid-twin-artillery-visible-oblique", "long", False,
     [("armart",430,430),("armart",430,1070),("armwar",600,750),("armflash",1100,900),("armpw",1030,620)],
     [("armflash",1300,960),("armrock",1810,420),("armwar",1950,1030),("armpw",2150,760)],
     (2390,430),(470,180), "reserved combination: visible contact, dual long support and north asset"),
    ("evaluation", "raid-guard-pair-asymmetric-fan", "raid", True,
     [("armwar",510,600),("armwar",640,1070),("armrock",780,800),("armpw",1010,520),("armflash",1110,960)],
     [("armwar",1900,510),("armrock",1780,1010),("armflash",2100,750),("armart",2200,1240)],
     (2400,980),(450,-200), "reserved combination: asymmetric fan, guard pair and longer enemy support"),
    ("evaluation", "raid-close-rockets-separated-escorts", "raid", False,
     [("armrock",830,660),("armrock",830,850),("armrock",830,1040),("armpw",470,360),("armflash",1090,1180)],
     [("armpw",1180,790),("armrock",1870,540),("armwar",2030,960),("armflash",2180,1150)],
     (2390,690),(480,30), "reserved combination: visible infantry, rocket core, far separated escorts"),
    ("evaluation", "raid-hidden-flash-artillery-triangle", "long", True,
     [("armart",460,710),("armrock",600,470),("armwar",660,1050),("armpw",990,650),("armpw",1040,1010)],
     [("armflash",1480,170),("armrock",1880,930),("armart",2170,500),("armpw",2080,1160)],
     (2380,920),(470,200), "reserved combination: triangular mixed support and hidden fast flank"),
    ("evaluation", "raid-wide-rocket-artillery-picket", "long", False,
     [("armrock",600,380),("armrock",600,1150),("armart",390,770),("armflash",1090,510),("armpw",1020,1000),("armpw",930,760)],
     [("armflash",1350,510),("armwar",1950,720),("armrock",2060,1090),("armart",2200,420)],
     (2400,1070),(470,-150), "reserved combination: widest rocket split, artillery lag, visible picket"),
    ("evaluation", "defend-south-yard-rocket-pressure", "defend", False,
     [("armwar",940,800),("armrock",1110,1120),("armrock",1080,580),("armpw",1240,950),("armart",790,610)],
     [("armflash",2130,350),("armrock",2240,650),("armwar",2370,1100),("armpw",2190,960),("armart",2400,440)],
     (710,1060),(-420,-180), "reserved guard: south asset and split rocket defense under mixed pressure"),
    ("evaluation", "withdraw-mirrored-diagonal-support", "withdraw", True,
     [("armwar",1570,420),("armart",1590,1050),("armrock",1400,750),("armflash",1260,540),("armpw",1370,1150),("armpw",1220,900)],
     [("armflash",2020,560),("armwar",2210,940),("armrock",2120,330),("armart",2340,1130),("armpw",2280,720)],
     None,None, "reserved guard: mirrored diagonal withdrawal with displaced slow support"),
]


def encode(value):
    return (json.dumps(value, sort_keys=True, indent=2, allow_nan=False) + "\n").encode()


def digest(data):
    return hashlib.sha256(data).hexdigest()


def signature(scenario):
    obj = copy.deepcopy(scenario)
    for key in ("name", "seed", "catalog_path", "map_path"):
        obj.pop(key, None)
    return digest(encode(obj))


def distance(a, b):
    return math.hypot(a["x"] - b["x"], a["z"] - b["z"])


def checked_bytes(path, expected):
    data = path.read_bytes()
    if digest(data) != expected:
        raise ValueError(f"source hash mismatch: {path}")
    return data


def build(spec, source):
    partition, name, key, flip, learner, enemy, asset, offset, _ = spec
    obj = copy.deepcopy(source)
    obj.update(name=name, seed=SEEDS[partition][0], catalog_path="../inputs/catalog.json", map_path="../inputs/map.json")
    obj["spawns"] = [{"definition": d, "side": side, "position": {"x": x, "z": z}}
                     for side, roster in enumerate((learner, enemy)) for d, x, z in roster]
    if asset:
        owner = 0 if key == "defend" else 1
        target = "home-asset" if owner == 0 else "enemy-asset"
        obj["spawns"].extend([
            {"definition": "armlab", "side": owner, "name": target, "position": {"x": asset[0], "z": asset[1]}},
            {"definition": "armflea", "side": 1-owner, "name": f"recon-side-{1-owner}",
             "position": {"x": asset[0]+offset[0], "z": asset[1]+offset[1]}}])
    # No contact injection, sensor override, health override or mission alteration.
    if flip:
        for p in [s["position"] for s in obj["spawns"]] + [b["rally"] for b in obj["bots"]]:
            p["x"] = 3072-p["x"]
    return obj


def validate(obj, catalog):
    points = [s["position"] for s in obj["spawns"]]
    points += [p for b in obj["bots"] for p in (b["rally"], b["region"]["center"])]
    if any(not (0 < p["x"] < 3072 and 0 < p["z"] < 1536) for p in points):
        raise ValueError(f"out of bounds: {obj['name']}")
    minimum = math.inf
    for i, a in enumerate(obj["spawns"]):
        if a["definition"] not in catalog:
            raise ValueError("unknown catalog definition")
        for b in obj["spawns"][i+1:]:
            spacing = distance(a["position"], b["position"])
            clearance = catalog[a["definition"]]["simulation"]["radius"] + catalog[b["definition"]]["simulation"]["radius"]
            if spacing < max(60, clearance):
                raise ValueError(f"overlapping/close spawns: {obj['name']}")
            minimum = min(minimum, spacing)
    target = next((s for s in obj["spawns"] if s["definition"] == "armlab"), None)
    if target:
        scout = next(s for s in obj["spawns"] if s["definition"] == "armflea")
        if distance(scout["position"], target["position"]) > catalog["armflea"]["sight_distance"]:
            raise ValueError("scout cannot legally see mission target")
        if obj["mission_targets"] != [target["name"]]*2:
            raise ValueError("incorrect mission target")
    return round(minimum, 2)


def characterize(obj, catalog):
    combat = [[s for s in obj["spawns"] if s["side"] == side and s["definition"] not in ("armlab", "armflea")] for side in (0, 1)]
    totals = []
    for roster in combat:
        definitions = [catalog[s["definition"]] for s in roster]
        totals.append({"hp": sum(d["health"] for d in definitions),
                       "dps": round(sum(w["damage"]*w["projectiles"]*max(1,w["burst"])/max(.01,w["reload"])
                                        for d in definitions for w in d["simulation"]["weapons"]), 3)})
    own = [s for s in obj["spawns"] if s["side"] == 0]
    visible = [i for i, enemy in enumerate(combat[1]) if any(distance(unit["position"], enemy["position"]) <= catalog[unit["definition"]]["sight_distance"] for unit in own)]
    target = next((s for s in obj["spawns"] if s["definition"] == "armlab"), None)
    etas = []
    if target and target["side"] == 1:
        for unit in combat[0]:
            d = catalog[unit["definition"]]["simulation"]
            etas.append(max(0, distance(unit["position"], target["position"])-max(w["range"] for w in d["weapons"]))/d["max_speed"])
    return {"rosters": [dict(sorted(Counter(s["definition"] for s in r).items())) for r in combat],
            "combat_totals": totals, "hp_ratio": round(totals[0]["hp"]/totals[1]["hp"],3),
            "dps_ratio": round(totals[0]["dps"]/totals[1]["dps"],3),
            "enemy_combat_indices_visible_at_tick0": visible,
            "enemy_combat_indices_hidden_at_tick0": [i for i in range(len(combat[1])) if i not in visible],
            "arrival_time_spread_seconds": round(max(etas)-min(etas),2) if etas else None,
            "target_region_center_distance": round(distance(target["position"],obj["bots"][0]["region"]["center"]),2) if target else None}


def prepare(output):
    if output.exists():
        raise ValueError(f"refusing to overwrite {output}")
    sources = {key: json.loads(checked_bytes(BASE / path, SOURCE_HASHES[path])) for key, path in SOURCES.items()}
    catalog_bytes = checked_bytes(BASE / f"inputs/catalog-{CATALOG_SHA}.json", CATALOG_SHA)
    map_bytes = checked_bytes(BASE / f"inputs/map-{MAP_SHA}.json", MAP_SHA)
    catalog = json.loads(catalog_bytes)["unit_catalog"]
    files = {"inputs/catalog.json": catalog_bytes, "inputs/map.json": map_bytes}
    existing = {signature(s) for s in sources.values()}
    identities, records = set(), []
    for spec in SPECS:
        obj = build(spec, sources[spec[2]])
        minimum = validate(obj, catalog)
        identity = signature(obj)
        if identity in identities or identity in existing:
            raise ValueError("duplicate physical scenario identity")
        identities.add(identity)
        path = f"{spec[0]}/{spec[1]}.json"
        files[path] = encode(obj)
        records.append({"path": path, "partition": spec[0], "seeds": SEEDS[spec[0]],
                        "source": SOURCES[spec[2]], "source_sha256": SOURCE_HASHES[SOURCES[spec[2]]],
                        "intent": spec[-1], "mirrored_x": spec[3], "identity_sha256": identity,
                        "mission_pair": [b["mission"] for b in obj["bots"]], "max_ticks": obj["max_ticks"],
                        "minimum_spawn_distance": minimum, **characterize(obj, catalog)})
    manifest = {"schema_version": 1, "status": "predeclared before ACH-1022 episodes", "seeds": SEEDS,
                "counts": {"train_scenarios": 8, "train_cells": 16, "development_scenarios": 6,
                           "development_cells": 12, "optimization_cells": 28, "evaluation_scenarios": 8, "evaluation_cells": 16},
                "scenarios": records, "source_archive": "../bar-diverse-platoon-sources",
                "source_sha256": SOURCE_HASHES, "catalog_sha256": CATALOG_SHA, "map_sha256": MAP_SHA,
                "rules": {
                    "train": "Safe-search fitness and candidate ranking use both train and development (28 cells). Development is exposed optimization/selection data, not held-out evaluation.",
                    "development": "Four Raid cases plus one Defend and one Withdraw guard; all failures retained.",
                    "evaluation": "E3 is untouched. Never execute or read outcomes during preparation, preflight, training, selection or debugging. Evaluate once only after final selection if separately authorized.",
                    "failure": "Do not drop, edit, relabel, replace seeds, or cherry-pick any failed case after preflight. Keep actor/referee disagreement and loss failures visible; report prerequisite failures.",
                    "knowledge": "Only native LOS plus natural remembered contacts; no seeded knowledge/radar. Visibility/remembered transitions depend on native motion and require replay verification; not guaranteed by static design.",
                    "dedup": "22 name/seed/path-independent identities are unique and differ from pinned templates. Reserved family combinations and geometries are separately authored, never seed-only copies.",
                    "seeds": "T3 and D3 seed sets are disjoint from one another and earlier optimization seeds. E3 reuses numerical R2 seeds 401/409 on entirely new physical identities; statistical independence is not claimed."},
                "unit_reference": {name: {"role": ROLES[name], "health": d["health"], "sight": d["sight_distance"],
                                          "speed": d["simulation"]["max_speed"],
                                          "weapons": d["simulation"]["weapons"]} for name,d in catalog.items() if name in ROLES},
                "output_sha256": {path: digest(data) for path,data in sorted(files.items())}}
    files["split-manifest.json"] = encode(manifest)
    if sum(map(len, files.values())) > 225*1024:
        raise ValueError("generated data exceeds 225 KiB")
    output.mkdir(parents=True, exist_ok=False)
    for relative, data in files.items():
        path = output / relative
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(data)
    return manifest


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=Path, default=ROOT / "examples/bar-extended-platoons")
    args = parser.parse_args()
    result = prepare(args.out)
    print(f"Frozen {len(result['scenarios'])} scenarios: 28 optimization + 16 untouched E3 cells; no episodes run.")
