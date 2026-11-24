"""Shared helpers for the opening-timing tests. Not a test module."""
import shutil
import sys
import tempfile
import time
from pathlib import Path
from types import SimpleNamespace

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))

from opening_timing import contract, fakes  # noqa: E402
from opening_timing.engine import Campaign  # noqa: E402
from opening_timing.process import FunctionRunner  # noqa: E402


class FakeClock:
    """Injectable wall clock for deadline-crossing controls."""

    def __init__(self, start=None):
        self.t = time.time() if start is None else start

    def __call__(self):
        return self.t

    def advance(self, seconds):
        self.t += seconds


def make(case, *, rounds=1, pairs=2, finals=1, workers=2, faults=None, mutate=None, now=None, spec_only=False):
    tmp = Path(tempfile.mkdtemp())
    case.addCleanup(shutil.rmtree, str(tmp), True)
    work = tmp / 'w'
    now = time.time() if now is None else now
    spec = fakes.build_spec(work, rounds=rounds, pairs=pairs, finals=finals, workers=workers, now=now)
    if mutate:
        mutate(spec, work)
    if faults:
        fakes.set_faults(work / 'tools', faults)
    if spec_only:
        return SimpleNamespace(work=work, spec=spec, now=now)
    root = work / 'campaign'
    contract.prepare(spec, root, now=now)
    c, sha = contract.load_contract(root)
    return SimpleNamespace(work=work, spec=spec, root=root, contract=c, sha=sha, now=now)


def run(env, *, handler=None, wall=None, runner=None):
    wall = wall or time.time
    runner = runner or FunctionRunner(handler or fakes.inline_handler, wall=wall)
    campaign = Campaign(env.root, env.contract, env.sha, runner=runner, wall=wall)
    return campaign.execute(), campaign


def read_json(path):
    import json
    return json.loads(Path(path).read_text(encoding='utf-8'))


def journal_rows(root):
    import json
    return [json.loads(line) for line in (Path(root) / 'journal.jsonl').read_text().splitlines()]


def events(root):
    return [r['event'] for r in journal_rows(root)]
