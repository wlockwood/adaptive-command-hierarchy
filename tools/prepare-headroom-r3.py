"""Freeze the ACH-1019 reserved set R3 without running an episode (stdlib only).

R2 was spent by the ACH-1018 study. R3 reuses that generator's builders and validations with new
rosters, positions and seeds; it never overlaps D2, R2, the exposed cases or the consumed
evaluation set (checked by identity hash in the tests).
"""
from __future__ import annotations

import argparse
import importlib.util
import json
from collections import Counter
from pathlib import Path

HERE = Path(__file__).parent
_spec = importlib.util.spec_from_file_location("headroom_curriculum", HERE / "prepare-headroom-curriculum.py")
base = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(base)
ROOT, BASE = base.ROOT, base.BASE
base.SEEDS["r3"] = [701, 709]

# (partition, name, source, mirror_x, learner, enemy, asset, note)
SPECS = [
    ("r3", "raid-lateral-south-rockets", "short", False,
     [("armrock", 780, 640), ("armrock", 780, 900), ("armpw", 640, 560), ("armpw", 640, 770),
      ("armpw", 640, 980), ("armflash", 520, 770), ("armpw", 520, 620)],
     [("armrock", 1500, 1350), ("armflash", 2040, 600), ("armflash", 2040, 940), ("armpw", 1960, 768),
      ("armart", 2280, 768)], (2440, 768), "lateral hidden rocket on the south flank; rocket pair with infantry"),
    ("r3", "raid-visible-start-guards-lag", "long", False,
     [("armwar", 400, 640), ("armwar", 420, 900), ("armflash", 1000, 600), ("armpw", 960, 780),
      ("armpw", 1010, 960)],
     [("armflash", 1150, 700), ("armrock", 2040, 700), ("armpw", 1980, 560), ("armpw", 1980, 980),
      ("armart", 2280, 820)], (2460, 768), "two guards far behind; an enemy raider visible at tick 0"),
    ("r3", "raid-three-range-moderate", "long", True,
     [("armart", 560, 700), ("armrock", 700, 900), ("armwar", 640, 560), ("armpw", 880, 640),
      ("armpw", 880, 820), ("armpw", 880, 1000)],
     [("armwar", 2080, 700), ("armflash", 2150, 560), ("armpw", 1900, 640)],
     (2470, 768), "moderate strength; artillery, rocket and guard ranges"),
    ("r3", "raid-hidden-ahead-rockets", "short", False,
     [("armrock", 800, 620), ("armrock", 800, 800), ("armrock", 800, 980), ("armflash", 640, 700),
      ("armpw", 640, 860), ("armpw", 560, 540)],
     [("armpw", 1340, 770), ("armflash", 2020, 560), ("armflash", 2020, 980), ("armpw", 2000, 768)],
     (2420, 768), "hidden picket directly ahead of a rocket-dominant roster"),
    ("r3", "raid-mirror-split-start", "long", True,
     [("armart", 410, 620), ("armwar", 390, 800), ("armrock", 450, 980), ("armflash", 1050, 600),
      ("armflash", 1050, 940), ("armpw", 1000, 770)],
     [("armpw", 1900, 600), ("armpw", 1900, 940), ("armpw", 2000, 770), ("armflash", 2200, 700),
      ("armflash", 2200, 860)], (2450, 768), "mirrored; slow units start far behind fast ones"),
    ("r3", "defend-guard-rocket-yard", "defend", False,
     [("armwar", 900, 640), ("armrock", 1040, 900), ("armrock", 1040, 640), ("armart", 820, 800),
      ("armpw", 1160, 780)],
     [("armflash", 2200, 420), ("armflash", 2200, 1100), ("armpw", 2380, 700), ("armpw", 2380, 900),
      ("armrock", 2450, 780)], (735, 768), "defend a factory against a mixed raid with a rocket reserve"),
]


def prepare(output):
    if output.exists():
        raise ValueError(f"refusing to overwrite {output}")
    resource = BASE / base.SOURCES["short"]
    paths = json.loads(resource.read_bytes())
    catalog_bytes = (resource.parent / paths["catalog_path"]).read_bytes()
    map_bytes = (resource.parent / paths["map_path"]).read_bytes()
    catalog = json.loads(catalog_bytes)["unit_catalog"]
    files = {"inputs/catalog.json": catalog_bytes, "inputs/map.json": map_bytes}
    records, signatures = [], set()
    for spec in SPECS:
        scenario = base.build(spec, catalog)
        info = base.validate(scenario, catalog, spec[-1])
        ident = base.signature(scenario)
        if ident in signatures:
            raise ValueError(f"duplicate identity {scenario['name']}")
        signatures.add(ident)
        relative = f"{spec[0]}/{scenario['name']}.json"
        files[relative] = base.encode(scenario)
        roster = {str(side): dict(sorted(Counter(s["definition"] for s in scenario["spawns"] if s["side"] == side).items()))
                  for side in (0, 1)}
        records.append({
            "path": relative, "partition": spec[0], "seeds": base.SEEDS[spec[0]], "source": base.SOURCES[spec[2]],
            "source_sha256": base.digest((BASE / base.SOURCES[spec[2]]).read_bytes()), "mirrored_x": spec[3],
            "intent": info["note"], "identity_sha256": ident, "roster": roster,
            "nominal_strength": base.strength(scenario, catalog),
            "arrival_time_spread_seconds": base.eta_spread(scenario, catalog),
            "enemy_visible_at_tick0": base.initial_visibility(scenario, catalog),
            "max_ticks": scenario["max_ticks"], "mission_pair": [b["mission"] for b in scenario["bots"]]})
    manifest = {
        "schema_version": 1, "status": "predeclared before any ACH-1019 learned-policy episode",
        "seeds": {"r3": base.SEEDS["r3"]}, "scenarios": records,
        "rules": {"r3": "Reserved: execute once, after every arm's policy is frozen; never train or select on it.",
                  "feasibility": "Scripted controls may be run for feasibility only."},
        "output_sha256": {name: base.digest(data) for name, data in sorted(files.items())},
    }
    files["split-manifest.json"] = base.encode(manifest)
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
