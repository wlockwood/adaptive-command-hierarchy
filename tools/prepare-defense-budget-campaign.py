#!/usr/bin/env python3
"""Freeze the complete source defense campaign plan without running battles."""
import argparse
from pathlib import Path

from defense_campaign_plan import prepare_campaign


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--out', type=Path, required=True, help='Fresh immutable output directory')
    parser.add_argument('--manifests', nargs=2, type=Path, help='Two existing map study manifests')
    parser.add_argument('--bar-root', type=Path)
    parser.add_argument('--scripts', type=Path, help='Sibling simulator source helper directory')
    args = parser.parse_args()
    plan = prepare_campaign(args.out, manifests=args.manifests, bar_root=args.bar_root,
                            scripts=args.scripts)
    print(f"Prepared {len(plan['designs'])} gun mixes, {len(plan['contexts'])} contexts per mix, "
          f"{plan['planned_trials']} planned trials including shared controls; native calls: 0")
    print(Path(plan['plan_root']) / 'plan.json')


if __name__ == '__main__':
    main()
