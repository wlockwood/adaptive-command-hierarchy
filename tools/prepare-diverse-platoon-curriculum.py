"""Freeze predeclared ACH-1013 partitions without running an episode (stdlib only)."""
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
SEEDS = {"diagnostic": [101, 103], "training": [7, 19],
         "regression": [31, 43], "evaluation": [211, 223]}
SOURCES = {
    "open": "train/00-raid-open-road-favorable-two-defenders.json",
    "cross": "train/01-raid-crossfire-moderate-three-defenders.json",
    "defend": "development/00-defend-eastern-factory.json",
    "withdraw": "development/02-withdraw-southwest-column.json",
}
# partition, name, source, reflect x/z, shear z by x, z translation,
# learner definition changes (indices among unnamed side-0 mobiles), flank.
# No outcome is read by this generator. These choices precede every episode.
SPECS = [
    ("diagnostic", "raid-westbound-probe", "open", True, False, 0, -70, {}, False),
    ("diagnostic", "raid-rocket-pair-probe", "open", False, True, .04, 20, {0: "armrock"}, False),
    ("diagnostic", "raid-south-flank-probe", "open", False, False, -.05, -30, {}, True),
    ("diagnostic", "withdraw-northeast-probe", "withdraw", True, True, 0, 35, {0: "armflash"}, False),
    ("training", "raid-westbound-stagger", "open", True, False, .07, 55, {}, False),
    ("training", "raid-guard-led-oblique", "open", False, False, -.09, 60, {0: "armwar"}, False),
    ("training", "raid-north-flank-contact", "open", True, True, .035, -45, {1: "armflash"}, True),
    ("training", "defend-reflected-yard", "defend", True, False, -.025, -35, {}, False),
    ("regression", "raid-westbound-rocket-screen", "open", True, True, -.045, 40, {2: "armrock"}, False),
    ("regression", "raid-oblique-infantry", "cross", False, True, .045, -40, {0: "armpw"}, False),
    ("regression", "raid-south-flank-guard", "open", False, True, -.07, 30, {1: "armwar"}, True),
    ("regression", "withdraw-east-column", "withdraw", True, False, .025, 20, {}, False),
    ("evaluation", "raid-westbound-twin-guards", "open", True, True, .11, -80, {0: "armwar", 1: "armwar"}, False),
    ("evaluation", "raid-oblique-twin-rockets", "cross", True, False, -.055, 45, {0: "armrock", 1: "armrock"}, False),
    ("evaluation", "raid-flank-artillery-support", "open", False, False, .13, -65, {0: "armart", 1: "armflash"}, True),
    ("evaluation", "defend-rocket-reserve-yard", "defend", False, True, -.065, 60, {0: "armrock", 1: "armwar"}, False),
]


def encode(value):
    return (json.dumps(value, indent=2, sort_keys=True, allow_nan=False) + "\n").encode()


def digest(data):
    return hashlib.sha256(data).hexdigest()


def transform_point(point, reflect_x, reflect_z, shear, shift):
    x = 3072 - point["x"] if reflect_x else point["x"]
    z = 1536 - point["z"] if reflect_z else point["z"]
    return {"x": round(x, 6), "z": round(z + shear * (x - 1536) + shift, 6)}


def points(scenario):
    for spawn in scenario["spawns"]:
        yield spawn["position"]
    for bot in scenario["bots"]:
        yield bot["rally"]
        yield bot["region"]["center"]


def signature(scenario):
    """Name/seed/path independent identity, to catch relabelled scenario leakage."""
    value = copy.deepcopy(scenario)
    for key in ["name", "seed", "catalog_path", "map_path"]:
        value.pop(key, None)
    return digest(encode(value))


def archived_guard_path(logical_path):
    """Resolve immutable historical provenance to its tracked byte-identical copy."""
    prefix = "../../runs/ach-1007/frozen/"
    if not logical_path.startswith(prefix):
        raise ValueError(f"unexpected guard provenance: {logical_path}")
    relative = Path(logical_path[len(prefix):])
    if relative.is_absolute() or ".." in relative.parts:
        raise ValueError(f"invalid guard path: {logical_path}")
    return BASE / relative


def prepare(output):
    if output.exists():
        raise ValueError(f"refusing to overwrite {output}")
    resource_scenario = BASE / SOURCES["open"]
    resource_paths = json.loads(resource_scenario.read_bytes())
    catalog_bytes = (resource_scenario.parent / resource_paths["catalog_path"]).read_bytes()
    map_bytes = (resource_scenario.parent / resource_paths["map_path"]).read_bytes()
    catalog = json.loads(catalog_bytes)["unit_catalog"]
    files = {"inputs/catalog.json": catalog_bytes, "inputs/map.json": map_bytes}
    records = []
    signatures = set()
    for partition, name, source, rx, rz, shear, shift, changes, flank in SPECS:
        source_path = BASE / SOURCES[source]
        original = source_path.read_bytes()
        scenario = json.loads(original)
        scenario["name"] = name
        scenario["seed"] = SEEDS[partition][0]
        scenario["catalog_path"] = "../inputs/catalog.json"
        scenario["map_path"] = "../inputs/map.json"
        # Explicitly retain the qualified learner options. Opponent stays unchanged.
        learner = scenario["bots"][0]
        assert learner["station_recovery"] == "supported"
        assert learner["surround_transit"] == "separated"
        assert learner.get("travel_prediction", "nominal") == "nominal"
        assert learner.get("travel_formation", "assigned") == "assigned"
        assert learner.get("shared_fire_target", "off") == "off"
        mobiles = [s for s in scenario["spawns"] if s["side"] == 0 and not s.get("name")]
        for index, definition in changes.items():
            mobiles[index]["definition"] = definition
        flank_spawn = None
        if flank:
            # Reposition one existing defender; never add a unit or timed spawn.
            flank_spawn = next(s for s in scenario["spawns"] if s["side"] == 1 and not s.get("name"))
            flank_spawn["position"] = {"x": 1460, "z": 1320}
        for point in points(scenario):
            point.update(transform_point(point, rx, rz, shear, shift))
        # Keep legitimate asset reconnaissance inside Flea sight after affine warp.
        for scout in [s for s in scenario["spawns"] if s.get("name", "").startswith("recon-")]:
            target = next((s for s in scenario["spawns"] if s.get("name") in ["enemy-asset", "home-asset"]), None)
            if target:
                sign = -1 if target["position"]["x"] < 1536 else 1
                scout["position"] = {"x": target["position"]["x"] + sign * 460,
                                     "z": target["position"]["z"] + 90}
        for point in points(scenario):
            if not (0 < point["x"] < 3072 and 0 < point["z"] < 1536):
                raise ValueError(f"out of map: {name}: {point}")
        if any(s["definition"] not in catalog for s in scenario["spawns"]):
            raise ValueError(f"unknown definition: {name}")
        if flank_spawn:
            for ally in [s for s in scenario["spawns"] if s["side"] == 0]:
                distance = math.dist(tuple(ally["position"].values()), tuple(flank_spawn["position"].values()))
                if distance <= catalog[ally["definition"]]["sight_distance"]:
                    raise ValueError(f"flank initially visible: {name}")
        ident = signature(scenario)
        if ident in signatures:
            raise ValueError(f"duplicate scenario identity: {name}")
        signatures.add(ident)
        relative = f"{partition}/{name}.json"
        files[relative] = encode(scenario)
        roster = {}
        for side in [0, 1]:
            units = [s for s in scenario["spawns"] if s["side"] == side]
            roster[str(side)] = {
                "definitions": dict(sorted(Counter(s["definition"] for s in units).items())),
                "units": len(units),
                "metal": sum(catalog[s["definition"]]["metal_cost"] for s in units),
                "energy": sum(catalog[s["definition"]]["energy_cost"] for s in units),
            }
        records.append({"path": relative, "seeds": SEEDS[partition], "partition": partition,
                        "source": SOURCES[source], "source_sha256": digest(original),
                        "transform": {"reflect_x": rx, "reflect_z": rz, "z_shear_per_x": shear,
                                      "z_translation": shift, "learner_definition_replacements": changes,
                                      "hidden_flank_reposition": flank,
                                      "scout_asset_offset": "outward x 460, z +90"},
                        "identity_sha256": ident, "roster": roster,
                        "max_ticks": scenario["max_ticks"],
                        "mission_pair": [b["mission"] for b in scenario["bots"]]})
    guards = []
    config = json.loads((BASE / "source-index.json").read_bytes())
    for field, seed_field in [("train", "seeds"), ("development", "development_seeds")]:
        for relative in config[field]:
            data = (BASE / relative).read_bytes()
            if signature(json.loads(data)) in signatures:
                raise ValueError("new scenario duplicates an existing guard")
            guards.append({"path": f"../../runs/ach-1007/frozen/{relative}",
                           "sha256": digest(data), "seeds": config[seed_field],
                           "original_partition": field,
                           "status": "exposed optimization regression; preserve physical goals and caps"})
    manifest = {
        "schema_version": 1, "status": "predeclared before episode execution",
        "seeds": SEEDS, "scenarios": records, "existing_guards": guards,
        "counts": {"diagnostic_cells": 8, "new_training_cells": 8,
                   "new_regression_cells": 8, "existing_guard_cells": 12,
                   "optimization_cells_per_model": 28, "untouched_evaluation_cells": 8},
        "evaluation_rule": "Never include evaluation in TrainerConfig train/development; execute only after final model selection. No retuning from evaluation outcomes.",
        "failure_rule": "Do not filter or change cases after outcomes. Initializer actor and referee success on every new optimization cell is a training prerequisite; report failure and stop training if unmet.",
        "diagnostic_rule": "Exposed fresh diagnostics, not heldout evaluation and not part of optimization config.",
        "dedup": "All 16 name/seed/path-independent scenario identities are unique and differ from six existing guards. Evaluation has separately declared geometry and roster edits, not seeds alone.",
        "unit_reference": {name: {"role": role, "sight": catalog[name]["sight_distance"],
                                    "speed": catalog[name]["simulation"]["max_speed"],
                                    "weapon_ranges": [w["range"] for w in catalog[name]["simulation"]["weapons"]]}
                           for name, role in [("armpw", "line infantry"), ("armwar", "guard"),
                                              ("armflash", "raider"), ("armrock", "skirmisher"),
                                              ("armart", "artillery"), ("armflea", "scout")]},
        "output_sha256": {name: digest(data) for name, data in sorted(files.items())},
    }
    files["split-manifest.json"] = encode(manifest)
    if sum(map(len, files.values())) >= 10 * 1024 * 1024:
        raise ValueError("output exceeds 10 MiB")
    output.mkdir(parents=True, exist_ok=False)
    for name, data in files.items():
        path = output / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(data)
    return manifest


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=Path, default=ROOT / "examples/bar-diverse-platoons")
    args = parser.parse_args()
    manifest = prepare(args.out)
    print(f"Froze {len(manifest['scenarios'])} scenarios at {args.out}; no episode executed.")


if __name__ == "__main__":
    main()
