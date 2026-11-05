#!/usr/bin/env python3
"""Prepare synthetic defense maps without executing any simulator."""
import argparse
from pathlib import Path
from defense_templates import ROOT, prepare_fixtures, check_fixtures


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--out',type=Path,default=ROOT/'examples'/'bar-defense-templates')
    parser.add_argument('--catalog',type=Path,default=ROOT/'examples'/'bar-defense-templates'/'inputs'/'catalog.json')
    parser.add_argument('--check',action='store_true',help='Recompute fixtures and check every byte without writing or running native code.')
    args=parser.parse_args()
    if args.check:
        check_fixtures(args.out,args.catalog)
        print('Fixture regeneration check passed; native calls: 0')
    else:
        manifest=prepare_fixtures(args.out,args.catalog)
        print(f'Prepared {len(manifest["cases"])} cases; native calls: 0; manifest: {args.out / "manifest.json"}')


if __name__=='__main__':
    main()
