#!/usr/bin/env python3
"""Measure defense capacity with finite independent attack waves and paired controls."""
import argparse
from pathlib import Path

from defense_template_ladders import ARCHETYPES, ROOT, run_ladders


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--manifest', type=Path, default=ROOT / 'examples/bar-defense-templates/manifest.json')
    parser.add_argument('--executable', type=Path, required=True)
    parser.add_argument('--out', type=Path, required=True)
    parser.add_argument('--archetype', dest='archetypes', action='append', choices=list(ARCHETYPES),
                        help='Repeat to select packets; default: all four. mixed = Pawn + Rocketeer.')
    parser.add_argument('--counts', type=int, nargs='+', default=[1, 2, 4, 8],
                        help='Strictly increasing packet counts. All configured forces are evaluated.')
    parser.add_argument('--case-id', dest='case_ids', action='append')
    parser.add_argument('--template-id', dest='template_ids', action='append')
    parser.add_argument('--seeds', type=int, nargs='+', help='Override case seeds; each force repeats every seed.')
    parser.add_argument('--max-cases', type=int, default=1)
    parser.add_argument('--max-candidates', type=int, default=4,
                        help='Default selection includes shared no-defense control.')
    parser.add_argument('--max-calls', type=int, default=64)
    parser.add_argument('--energy-to-metal', type=float, default=1/60)
    parser.add_argument('--region-value', type=float, default=100)
    parser.add_argument('--denial-value-per-second', type=float, default=2)
    parser.add_argument('--row-spacing', type=float, default=96)
    parser.add_argument('--sample-stride', type=int, default=0)
    parser.add_argument('--timeout', type=float, default=180)
    args = vars(parser.parse_args())
    try:
        run_ladders(args.pop('manifest'), args.pop('executable'), args.pop('out'), **args)
    except (ValueError, OSError, KeyError) as exc:
        parser.exit(2, f'attack ladder error: {exc}\n')


if __name__ == '__main__':
    main()
