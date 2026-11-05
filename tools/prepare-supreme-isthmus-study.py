#!/usr/bin/env python3
"""Prepare the explicit diagonal Supreme Isthmus v2.1 study; zero native calls.

First acquire the crop with defense_template_archive.py and the checked-in
supreme-isthmus-overrides.json review. This tool reads that source snapshot and
creates a fresh transfer bundle with declared diagonal geometry, preserving
the original source snapshot and every source cost.
"""
import argparse
import copy
import json
from pathlib import Path

from defense_template_transfer import prepare_transfer

ROOT = Path(__file__).resolve().parent.parent


def diagonal_templates():
    recipes = [([], 0), ([], 4), ([], 8), ([], 12), ([], 24),
               (["armllt"], 0), (["armbeamer"], 0), (["armhlt"], 0),
               (["armllt"], 12), (["armbeamer"], 12), (["armhlt"], 12),
               (["armllt", "armbeamer", "armllt"], 12)]
    return [{"id": "no-defense" if i == 0 else f"isthmus-diagonal-{i:02}",
             "composition": composition, "wall_count": walls,
             "clear_gap": 32, "wall_gap": 16, "barrier_offset": 128,
             "rotation": -45, "anchor_offset": [0, 0]}
            for i, (composition, walls) in enumerate(recipes)]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--source-dir", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--cases", type=Path, default=ROOT / "examples/bar-defense-templates/supreme-isthmus-cases.json")
    args = parser.parse_args()
    source = json.loads((args.source_dir / "map.json").read_bytes())
    provenance = source.get("ach_provenance", {})
    if Path(provenance.get("archive_path", "")).name != "supreme_isthmus_v2.1.sd7" or provenance.get("crop_origin") != {"x": 4096, "z": 4096} or (source["width"], source["depth"]) != (4096, 4096):
        raise ValueError("requires the declared Supreme Isthmus v2.1 crop4096,4096 size4096")
    manifest = prepare_transfer(args.source_dir / "map.json", args.source_dir / "catalog.json", args.cases,
                                args.out, allow_archive_approximation=True)
    manifest["templates"] = diagonal_templates()
    manifest["template_geometry_contract"] = {
        "base_rotation_degrees": -45, "approach": "southwest to northeast across the actual isthmus",
        "wall_counts": [4, 8, 12, 24], "wall_gap": 16, "multiturret_clear_gap": 32,
        "footprints": "axis-aligned cardinal native footprints; centres rotate, source footprints do not",
        "placement": "no silent correction; native rejects illegal placements; 24-wall48-elmo-centre staircase spans about1150elmos",
        "facing": "existing west-facing completed-defense templates retained; omnidirectional source turrets aim at visible attackers"}
    (args.out / "manifest.json").write_text(json.dumps(manifest, indent=2, sort_keys=True) + "\n", encoding="utf-8")
    print(f"Prepared {len(manifest['cases'])} cases and12 declared diagonal recipes; native calls:0; {args.out / 'manifest.json'}")


if __name__ == "__main__":
    main()
