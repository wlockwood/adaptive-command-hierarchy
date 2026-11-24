"""Command line: prepare / check / run / fake-run. Only `run` and `fake-run` ever launch children.

  python -B tools/opening_timing/cli.py prepare --spec SPEC.json --out NEWDIR
  python -B tools/opening_timing/cli.py check   --root NEWDIR [--contract-sha256 SHA] [--deep]
  python -B tools/opening_timing/cli.py run     --root NEWDIR --contract-sha256 SHA --review-receipt ROOT_RECEIPT.json
  python -B tools/opening_timing/cli.py fake-run --work NEWWORKDIR [--rounds 2 --pairs 2 --finals 2 --workers 2] [--inline]

Exit codes: 0 complete, 2 stopped with terminal accounting, 3 refused before any launch.
"""
import argparse
import json
import sys
import time
from pathlib import Path


def _emit(value):
    print(json.dumps(value, indent=2, sort_keys=True))


def cmd_prepare(args):
    from . import contract
    from .util import read_json
    spec = read_json(args.spec)
    report = contract.prepare(spec, args.out)
    _emit(report)
    return 0


def cmd_check(args):
    from . import contract
    _emit(contract.check(args.root, expected_sha=args.contract_sha256, deep=args.deep))
    return 0


def _run(root, sha, review, runner=None, wall=time.time):
    from . import contract
    from .engine import Campaign, COMPLETE
    from .util import need
    c, actual = contract.load_contract(root, sha)
    need(sha is not None, 'run requires the reviewed --contract-sha256')
    campaign = Campaign(root, c, actual, runner=runner, wall=wall, review=review)
    result = campaign.execute()
    return result, (0 if result['status'] == COMPLETE else 2)


def cmd_run(args):
    from .util import need
    from . import contract
    c, _ = contract.load_contract(args.root, args.contract_sha256)
    need(c['mode'] == 'native' or args.review_receipt is None, 'fake contracts take no Root receipt')
    need(not args.inline, '--inline is only for fake-run')
    result, code = _run(args.root, args.contract_sha256, args.review_receipt)
    _emit(result)
    return code


def cmd_fake_run(args):
    from . import contract, fakes
    from .process import FunctionRunner, OwnedRunner
    work = Path(args.work)
    if work.exists():
        raise SystemExit('fake-run needs a NEW work directory')
    spec = fakes.build_spec(work, rounds=args.rounds, pairs=args.pairs, finals=args.finals, workers=args.workers)
    if args.faults:
        fakes.set_faults(work / 'tools', json.loads(Path(args.faults).read_text()))
    root = work / 'campaign'
    prepared = contract.prepare(spec, root)
    checked = contract.check(root, prepared['contract']['sha256'])
    runner = FunctionRunner(fakes.inline_handler) if args.inline else OwnedRunner()
    result, code = _run(root, prepared['contract']['sha256'], None, runner=runner)
    _emit(dict(prepared=prepared['status'], checked=checked['status'], terminal=result, root=str(root)))
    return code


def build_parser():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = parser.add_subparsers(dest='command', required=True)
    p = sub.add_parser('prepare', help='write a new contract package; launches nothing')
    p.add_argument('--spec', required=True, type=Path)
    p.add_argument('--out', required=True, type=Path)
    p.set_defaults(func=cmd_prepare)
    p = sub.add_parser('check', help='read-only readiness report; launches nothing')
    p.add_argument('--root', required=True, type=Path)
    p.add_argument('--contract-sha256')
    p.add_argument('--deep', action='store_true', help='also fingerprint the native executable (slow)')
    p.set_defaults(func=cmd_check)
    p = sub.add_parser('run', help='execute ONE reviewed finite contract (needs the Root receipt in native mode)')
    p.add_argument('--root', required=True, type=Path)
    p.add_argument('--contract-sha256', required=True)
    p.add_argument('--review-receipt', type=Path)
    p.add_argument('--inline', action='store_true')
    p.set_defaults(func=cmd_run)
    p = sub.add_parser('fake-run', help='build fixtures, prepare, check and run with FAKE children (not evidence)')
    p.add_argument('--work', required=True, type=Path)
    for name, default in (('rounds', 2), ('pairs', 2), ('finals', 2), ('workers', 2)):
        p.add_argument('--' + name, type=int, default=default)
    p.add_argument('--inline', action='store_true', help='in-process fake children instead of owned processes')
    p.add_argument('--faults', help='JSON file of fault injections written beside the fake tools')
    p.set_defaults(func=cmd_fake_run)
    return parser


def main(argv=None):
    from .util import Refused
    args = build_parser().parse_args(argv)
    try:
        return args.func(args)
    except (Refused, ValueError, OSError) as error:
        print(json.dumps(dict(status='REFUSED_BEFORE_ANY_LAUNCH_OR_STOPPED', error=str(error)[:2000])), file=sys.stderr)
        return 3


if __name__ == '__main__':
    if not __package__:  # script mode: make `opening_timing` importable and drop sibling-module shadowing
        here = Path(__file__).resolve().parent
        sys.path[:] = [p for p in sys.path if Path(p or '.').resolve() != here]
        sys.path.insert(0, str(here.parent))
        from opening_timing.cli import main as _main
        raise SystemExit(_main())
    raise SystemExit(main())
