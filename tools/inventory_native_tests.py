"""ACH-1186: static, read-only inventory of Rust tests that can construct a real World or call a native runner.

Never builds, runs or opens anything but source files and (optionally) hashes ledger files. A test is classified by
what its body (and same-file helpers it calls, transitively) mentions, not by what it did when it last ran.
"""
import argparse
import hashlib
import json
from pathlib import Path
import re

WORLD = re.compile(r"\bWorld::|\bminibar::World\b|\bWorld\s*\{|\brun_opening\w*\s*\(|\brun_prepared\w*\s*\(|"
                   r"\brun_metrics\w*\s*\(|\brun_episode\w*\s*\(|\bprepare_opening\s*\(|\bstep_world\w*\s*\(|"
                   r"\bnative_world\w*\s*\(|\bproduction_world\w*\s*\(")
LEGACY_LEDGER = re.compile(r"\bregister_native_(?:call|capture)\s*\(")  # always the fixed repository ledger
MANIFEST_LEDGER = re.compile(r"\bregister_manifest_call\s*\(")  # spends a ledger only if it names a repository run
REPO_PATH = re.compile(r"\benv!\s*\(")  # string contents are blanked, so the checkout-relative path macro is the signal
FN = re.compile(r"((?:[ \t]*#\[[^\]]*\][ \t]*\n)*)[ \t]*(?:pub(?:\([a-z]+\))?\s+)?(?:async\s+)?fn\s+([A-Za-z_]\w*)\s*[<(]")


def strip_noise(text):
    """Blank comments and string contents so braces and keywords inside them do not count."""
    out, i, n = [], 0, len(text)
    while i < n:
        two = text[i:i + 2]
        if two == "//":
            j = text.find("\n", i)
            j = n if j < 0 else j
            out.append(" " * (j - i))
            i = j
        elif two == "/*":
            j = text.find("*/", i + 2)
            j = n if j < 0 else j + 2
            out.append(re.sub(r"[^\n]", " ", text[i:j]))
            i = j
        elif text[i] == '"':
            j = i + 1
            while j < n and text[j] != '"':
                j += 2 if text[j] == "\\" else 1
            out.append('"' + re.sub(r"[^\n]", " ", text[i + 1:j]) + '"')
            i = j + 1
        else:
            out.append(text[i])
            i += 1
    return "".join(out)


def functions(path):
    raw = Path(path).read_text(encoding="utf-8", errors="replace")
    text = strip_noise(raw)
    found = []
    for match in FN.finditer(text):
        attrs, name = match.group(1), match.group(2)
        brace = text.find("{", match.end())
        semi = text.find(";", match.end())
        if brace < 0 or (0 <= semi < brace):
            continue
        depth, j = 0, brace
        while j < len(text):
            if text[j] == "{":
                depth += 1
            elif text[j] == "}":
                depth -= 1
                if depth == 0:
                    break
            j += 1
        body = text[brace:j + 1]
        found.append({"name": name, "line": text.count("\n", 0, match.start(2)) + 1, "attrs": attrs, "body": body})
    return found


def classify_file(path):
    fns = functions(path)
    names = {f["name"] for f in fns}
    direct = {f["name"]: {"world": bool(WORLD.search(f["body"])), "ledger": bool(LEGACY_LEDGER.search(f["body"]))
                        or bool(MANIFEST_LEDGER.search(f["body"]) and REPO_PATH.search(f["body"])),
                          "calls": {n for n in names if n != f["name"] and re.search(rf"\b{n}\s*\(", f["body"])}}
              for f in fns}
    reach = {name: {"world": d["world"], "ledger": d["ledger"]} for name, d in direct.items()}
    changed = True
    while changed:
        changed = False
        for name, d in direct.items():
            for callee in d["calls"]:
                for key in ("world", "ledger"):
                    if reach[callee][key] and not reach[name][key]:
                        reach[name][key] = True
                        changed = True
    tests = []
    for f in fns:
        if not re.search(r"#\[(?:\w+::)?test\b", f["attrs"]):
            continue
        ignored = "#[ignore" in f["attrs"]
        world, ledger = reach[f["name"]]["world"], reach[f["name"]]["ledger"]
        kind = ("registered_legacy_ledger" if ledger else "unregistered_world" if world else "pure")
        tests.append({"test": f["name"], "line": f["line"], "ignored": ignored, "kind": kind,
                      "runs_by_default": not ignored and kind != "pure"})
    return tests


def sha(path):
    digest = hashlib.sha256()
    with Path(path).open("rb") as stream:
        for block in iter(lambda: stream.read(1 << 20), b""):
            digest.update(block)
    return digest.hexdigest()


def inventory(root, ledgers=()):
    root = Path(root)
    files = sorted(p for crate in (root / "crates").iterdir() if crate.is_dir()
                   for sub in ("src", "tests") if (crate / sub).is_dir() for p in (crate / sub).rglob("*.rs"))
    rows, summary = [], {"pure": 0, "unregistered_world": 0, "registered_legacy_ledger": 0, "ignored": 0}
    for path in files:
        tests = classify_file(path)
        if not tests:
            continue
        for t in tests:
            summary[t["kind"]] += 1
            summary["ignored"] += t["ignored"]
        interesting = [t for t in tests if t["kind"] != "pure"]
        if interesting:
            rows.append({"file": path.relative_to(root).as_posix(), "tests": interesting})
    default = [dict(file=r["file"], **t) for r in rows for t in r["tests"] if t["runs_by_default"]]
    report = {"schema_version": 1, "read_only": True, "executed_nothing": True, "summary": summary,
              "default_run_world_tests": len(default),
              "default_run_by_kind": {k: sum(1 for d in default if d["kind"] == k)
                                      for k in ("registered_legacy_ledger", "unregistered_world")},
              "files": rows}
    ledger_rows = []
    for ledger in ledgers:
        p = Path(ledger)
        if p.is_file():
            data = p.read_bytes()
            ledger_rows.append({"path": str(ledger), "sha256": sha(p), "bytes": len(data),
                                "entries": len(data.splitlines()), "mtime_ns": p.stat().st_mtime_ns})
    report["ledgers"] = ledger_rows
    return report


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--root", type=Path, default=Path(__file__).resolve().parents[1])
    parser.add_argument("--ledger", type=Path, action="append", default=[])
    parser.add_argument("--out", type=Path)
    args = parser.parse_args()
    report = inventory(args.root, args.ledger)
    text = json.dumps(report, indent=2, sort_keys=True) + "\n"
    if args.out:
        args.out.parent.mkdir(parents=True, exist_ok=True)
        args.out.write_text(text, encoding="utf-8")
    print(json.dumps({k: report[k] for k in ("summary", "default_run_world_tests", "default_run_by_kind")}))


if __name__ == "__main__":
    main()
