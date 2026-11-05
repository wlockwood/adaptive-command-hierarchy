#!/usr/bin/env python3
"""Prepare a fresh real-map defense study bundle without native calls."""
import argparse
from pathlib import Path
from defense_template_transfer import prepare_transfer


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("map", "catalog", "cases", "out"):
        parser.add_argument("--" + name, type=Path, required=True)
    parser.add_argument("--allow-archive-approximation", action="store_true")
    parser.add_argument("--acquisition", type=Path)
    parser.add_argument("--template-base-rotation",type=float,default=0,
                        help="Source-local template rotation in degrees, finite [-180,180]; per-case defender_facing controls unit direction.")
    args = parser.parse_args()
    result = prepare_transfer(args.map, args.catalog, args.cases, args.out,
                              allow_archive_approximation=args.allow_archive_approximation,
                              acquisition_path=args.acquisition,
                              template_base_rotation=args.template_base_rotation)
    print(f"Prepared {len(result['cases'])} cases ({result['fixture_kind']}); native calls: 0; manifest: {args.out / 'manifest.json'}")


if __name__ == "__main__":
    main()
