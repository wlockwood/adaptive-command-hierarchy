#!/usr/bin/env python3
"""Bounded matched native defense search; fresh outputs and explicit call budgets."""
import argparse
from pathlib import Path
from defense_templates import ROOT, run_search


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--manifest',type=Path,default=ROOT/'examples'/'bar-defense-templates'/'manifest.json')
    parser.add_argument('--executable',type=Path,required=True)
    parser.add_argument('--out',type=Path,required=True)
    parser.add_argument('--mode',choices=['smoke','search'],default='smoke')
    parser.add_argument('--max-calls',type=int,default=24)
    parser.add_argument('--max-cases',type=int,default=2)
    parser.add_argument('--max-candidates',type=int,default=12)
    parser.add_argument('--max-metal',type=float,default=3000)
    parser.add_argument('--max-energy',type=float,default=30000)
    parser.add_argument('--max-build-work',type=float,default=100000)
    parser.add_argument('--energy-to-metal',type=float,default=1/60)
    parser.add_argument('--region-value',type=float,default=100)
    parser.add_argument('--denial-value-per-second',type=float,default=2)
    parser.add_argument('--sample-stride',type=int,default=0)
    parser.add_argument('--evaluate-splits',action='store_true',help='Evaluate fixed training winner on all dev/holdout cases with paired controls; requires extra explicit call budget.')
    parser.add_argument('--timeout',type=float,default=180)
    args=vars(parser.parse_args())
    run_search(args.pop('manifest'),args.pop('executable'),args.pop('out'),**args)


if __name__=='__main__':
    main()
