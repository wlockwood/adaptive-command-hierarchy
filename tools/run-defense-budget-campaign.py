#!/usr/bin/env python3
"""Run or resume a finite prepared defense-budget campaign."""
import argparse
from pathlib import Path
from defense_budget_campaign import run_campaign


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--plan',type=Path,required=True)
    parser.add_argument('--executable',type=Path,required=True)
    parser.add_argument('--out',type=Path,required=True)
    parser.add_argument('--workers',type=int,default=16)
    parser.add_argument('--max-calls',type=int)
    parser.add_argument('--design-limit',type=int,help='Explicit preparation/pilot prefix; omit for exhaustive run.')
    parser.add_argument('--timeout',type=float,default=180)
    parser.add_argument('--resume',action='store_true')
    args=vars(parser.parse_args())
    run_campaign(args.pop('plan'),args.pop('executable'),args.pop('out'),**args)


if __name__=='__main__':
    main()
