"""Read-only lint and claimable-job report for agent-board/index.md.

Usage: python -B board_check.py [--board PATH]
Exit 0 when clean, 1 when there are findings, 2 when the index cannot be parsed.
"""
import argparse
import re
import sys
from pathlib import Path

STATUSES = {"READY", "IN PROGRESS", "REVIEW", "BLOCKED"}
DELIVERED = re.compile(r"^\s*Status:\s*(DONE|COMPLETED|DELIVERED|ARCHIVED)\b", re.I | re.M)
STATUS_LINE = re.compile(r"^\s*Status:\s*([A-Z][A-Z /]*?)(?=[.;,:(]|\s{2,}|$)", re.M)
NEXT_ACTION = re.compile(r"next\b[\w ]{0,20}(action|step)s?\b|\bnext:", re.I)
LINK = re.compile(r"\[[^\]]*\]\(([^)\s]+)\)")
ROW = re.compile(r"^\|\s*(ACH-\d+)\s*\|\s*([^|]*?)\s*\|\s*([^|]*?)\s*\|\s*(.*?)\s*\|\s*$")


def parse_rows(text):
    return [m.groups() for m in map(ROW.match, text.splitlines()) if m]


def broken_links(page, root):
    out = []
    for target in LINK.findall(page.read_text(encoding="utf-8", errors="replace")):
        if re.match(r"^[a-z]+:|^#", target):
            continue
        path = target.split("#", 1)[0]
        if path and not (page.parent / path).exists():
            out.append(f"{page.relative_to(root)}: broken link {target}")
    return out


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--board", default="agent-board")
    board = Path(ap.parse_args().board).resolve()
    index = board / "index.md"
    if not index.exists():
        print(f"cannot find {index}", file=sys.stderr)
        return 2
    root = board.parent
    rows = parse_rows(index.read_text(encoding="utf-8"))
    if not rows:
        print("no task rows parsed from index.md", file=sys.stderr)
        return 2

    findings, seen = [], set()
    for ident, status, owner, task in rows:
        if ident in seen:
            findings.append(f"{ident}: duplicate row")
        seen.add(ident)
        if status not in STATUSES:
            findings.append(f"{ident}: status '{status}' not in {sorted(STATUSES)}")
        if not owner:
            findings.append(f"{ident}: empty owner")
        link = LINK.search(task)
        if not link:
            findings.append(f"{ident}: no task-page link")
            continue
        target = link.group(1)
        page = board / target
        if target.startswith("completed/"):
            findings.append(f"{ident}: open row links into completed/ ({target})")
        if not page.exists():
            findings.append(f"{ident}: task page missing ({target})")
            continue
        text = page.read_text(encoding="utf-8", errors="replace")
        if DELIVERED.search(text):
            findings.append(f"{ident}: page says delivered/done but row is still open")
        m = STATUS_LINE.search(text)
        if m and m.group(1).strip() not in STATUSES and m.group(1).strip() != status:
            pass  # free-form page labels are historical; only exact-vocabulary mismatches matter
        elif m and m.group(1).strip() in STATUSES and m.group(1).strip() != status:
            findings.append(f"{ident}: row says {status}, page top says {m.group(1).strip()}")
        if not NEXT_ACTION.search(text):
            findings.append(f"{ident}: page has no stated next action")
        findings.extend(broken_links(page, root))

    findings.extend(broken_links(index, root))
    completed = board / "completed" / "completed-index.md"
    if completed.exists():
        findings.extend(broken_links(completed, root))
        done_ids = {r[0] for r in parse_rows(completed.read_text(encoding="utf-8"))}
        findings.extend(f"{i}: in both index.md and completed-index.md" for i in sorted(seen & done_ids))

    ready = [r for r in rows if r[1] == "READY"]
    print(f"{len(rows)} open rows; {len(ready)} READY")
    for ident, _, owner, task in ready:
        print(f"  claimable: {ident} ({owner}) {task}")
    if not ready:
        print("  nothing claimable (no READY rows)")
    print(f"{len(findings)} finding(s)")
    for f in sorted(set(findings)):
        print(f"  - {f}")
    return 1 if findings else 0


if __name__ == "__main__":
    sys.exit(main())
