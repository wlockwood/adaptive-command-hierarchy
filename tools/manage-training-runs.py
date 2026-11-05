"""Inventory by default; archive only an explicit, unchanged preview plan."""
import argparse
import json
from pathlib import Path
import sys
from training_history import apply_preview, inventory_runs, preview_run, set_pin


def main(argv=None):
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('command',nargs='?',default='inventory',choices=('inventory','preview','apply','pin','unpin'))
    parser.add_argument('--runs-root',type=Path,default=Path('runs'))
    parser.add_argument('--run',type=Path)
    parser.add_argument('--history-root',type=Path,default=Path('runs/training-history'))
    parser.add_argument('--plan',type=Path,help='exact JSON preview file required by apply')
    parser.add_argument('--out',type=Path,help='save a reviewable preview JSON file')
    parser.add_argument('--keep-top',type=int,default=3)
    args=parser.parse_args(argv)
    try:
        if args.command=='inventory':result=inventory_runs(args.runs_root)
        elif args.command=='apply':
            if args.plan is None:parser.error('apply requires --plan')
            result=apply_preview(json.loads(args.plan.read_text(encoding='utf8')),args.history_root)
        else:
            if args.run is None:parser.error(args.command+' requires --run')
            if args.command=='preview':result=preview_run(args.run,args.history_root,args.keep_top)
            else:result=set_pin(args.run,args.history_root,args.command=='pin')
        output=json.dumps(result,indent=2,sort_keys=True,allow_nan=False)+'\n'
        if args.out:
            if args.command!='preview':parser.error('--out is only supported for preview')
            # Never overwrite training input with the proposed plan.
            destination=args.out.absolute()
            if args.run and destination.is_relative_to(args.run.absolute()):parser.error('--out must be outside the selected run')
            with destination.open('x',encoding='utf8') as stream:stream.write(output)
        print(output,end='')
        return 0
    except (OSError,ValueError,KeyError,TypeError) as exc:
        print('Training history refused: '+str(exc),file=sys.stderr);return 2


if __name__=='__main__':raise SystemExit(main())
