"""Prepare fresh source-backed catalogs and map copies for the defense workshop."""
import argparse
from pathlib import Path

from defense_workshop_data import DEFAULT_BAR, DEFAULT_OUTPUT, DEFAULT_PLAN, prepare


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=Path, default=DEFAULT_OUTPUT)
    parser.add_argument("--plan", type=Path, default=DEFAULT_PLAN)
    parser.add_argument("--bar-root", type=Path, default=DEFAULT_BAR)
    args = parser.parse_args()
    bundle = prepare(args.out, plan_path=args.plan, bar_root=args.bar_root)
    print(f"Prepared {len(bundle['cases'])} cases, {len(bundle['maps'])} maps, "
          f"{len(bundle['units'])} palette units: {args.out.resolve() / 'bundle.json'}")


if __name__ == "__main__":
    main()
