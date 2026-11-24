#!/usr/bin/env python3
"""Read-only workflow and link linter for agent-board/index.md and open tasks.

Validates unique live IDs, permitted workflow statuses, row/page status and
owner parity, next actions, named blocking dependencies, absence of hidden
unmet prerequisites on READY tasks, live support links (with historical links
resolved via monthly inventories and archive-catalog.json), and review
suggestions for orphaned delivered files and potentially stale claims.

Never modifies files, spawns builds, extracts archives, or scans runs/.
"""
from __future__ import annotations

import argparse
from dataclasses import asdict, dataclass, field
from datetime import date
import json
from pathlib import Path
import posixpath
import re
import sys
from typing import Iterator
from urllib.parse import unquote

TOOLS_DIR = Path(__file__).resolve().parent
if str(TOOLS_DIR) not in sys.path:
    sys.path.insert(0, str(TOOLS_DIR))

from ach_data_paths import configured_data_root, runs_root

SCHEMA = "ach-agent-board-lint-v1"
PERMITTED_LIVE_STATUSES = ("READY", "IN PROGRESS", "REVIEW", "BLOCKED")
ARCHIVED_DONE_STATUSES = ("DONE", "RETIRED", "COMPLETE", "COMPLETED", "CLOSED")

TASK_ID_RE = re.compile(r"\b(ACH-\d+)\b")
FENCE_RE = re.compile(r"^\s*(`{3,}|~{3,})(.*)$")
HEADING_RE = re.compile(r"^\s{0,3}(#{1,6})\s+(.*?)\s*#*\s*$")
HTML_ANCHOR_RE = re.compile(r'<a\b[^>]*\b(?:id|name)\s*=\s*["\']([^"\']+)["\']', re.IGNORECASE)
INLINE_CODE_RE = re.compile(r"(`+)([^`]|[^`].*?[^`])\1")
MD_LINK_RE = re.compile(r"(?<!!)\[([^\]]+)\]\(([^)\r\n]+)\)")
MONTH_INVENTORY_RE = re.compile(r"^\d{4}-\d{2}\.md$")
MONTH_FILE_BULLET_RE = re.compile(r"^\s*-\s+`([^`]+)`")

HISTORICAL_DIVIDER_RE = re.compile(r"^\s*(?:-{3,}|\*{3,}|_{3,})\s*$")
HISTORICAL_HEADING_RE = re.compile(
    r"^\s{0,3}#{2,6}\s+(?:Earlier|Historical|Previous\b|Superseded\b|History\b)",
    re.IGNORECASE,
)
HISTORICAL_PROSE_RE = re.compile(
    r"^\s*(?:Historical current summaries below are superseded|Dated progress and previous status labels below are history)\b",
    re.IGNORECASE,
)

STATUS_INLINE_RE = re.compile(
    r"(?:^|(?:[-*]\s+)|\.\s+|\;\s*|,\s*|\|\s*)\*{0,2}Status\*{0,2}\s*:\*{0,2}\s*"
    r"([A-Za-z][A-Za-z0-9 _/-]*?)"
    r"(?=\s*(?:\.(?:\s|$)|\;|\||,?\s*\*{0,2}(?:Owner|Priority)\*{0,2}\s*:|\n|$))"
)
OWNER_INLINE_RE = re.compile(
    r"(?:^|(?:[-*]\s+)|\.\s+|\;\s*|,\s*|\|\s*)\*{0,2}Owner\*{0,2}\s*:\*{0,2}\s*"
    r"(.+?)"
    r"(?=\s*(?:\.(?:\s|$)|\;|\||,?\s*\*{0,2}Priority\*{0,2}\s*:|\n|$))"
)

NEXT_ACTION_LINE_RE = re.compile(
    r"^\s*(?:[-*]\s*)?\*{0,2}(?:Next action(?:\s+after\s+dependencies|\s+and\s+dependency)?|Next\s+source\s+action|Next\s+dependency|Next\s+step|Next)\*{0,2}\s*:\*{0,2}\s*(.*)$",
    re.IGNORECASE,
)
NEXT_ACTION_HEADING_RE = re.compile(r"^\s{0,3}#{2,6}\s+Next\s+(?:action|step)s?\b", re.IGNORECASE)

BLOCKING_FIELD_RE = re.compile(
    r"^\s*(?:[-*]\s*)?\*{0,2}(Blocking\s+dependenc(?:y|ies)|Next\s+dependenc(?:y|ies)|Blocked\s+(?:by|on)|Prerequisites?|Depends\s+on|Waiting\s+on)\*{0,2}\s*:\*{0,2}\s*(.*)$",
    re.IGNORECASE,
)
BLOCKED_PROSE_RE = re.compile(
    r"\b(?:blocked\s+(?:on|by)|blocking\s+dependenc(?:y|ies)|next\s+dependency\s+is|immediate\s+missing\s+mechanism\s+is|remains?\s+blocked)\b",
    re.IGNORECASE,
)
NONE_VALUE_RE = re.compile(
    r"^(?:none|no\s+(?:blocking\s+)?dependenc(?:y|ies)|n/?a|cleared|resolved)\b",
    re.IGNORECASE,
)
NEGATED_PREREQ_RE = re.compile(
    r"\b(?:no|not|never|without|neither|nor|do\s+not|does\s+not|don't|doesn't|did\s+not|cannot)\b[^.\n;]{0,60}$",
    re.IGNORECASE,
)
POSITIVE_PREREQ_PHRASE_RE = re.compile(
    r"\b(blocked\s+(?:on|by)|depends\s+on|waiting\s+(?:on|for)|requires?\s+completion\s+of|prerequisite\s*:\s*)\s*([^.\n;]+)",
    re.IGNORECASE,
)
READY_FOR_REVIEW_HINT_RE = re.compile(
    r"\b(?:awaiting\s+(?:root\s+)?review|ready\s+for\s+(?:root\s+)?review|review\s+packet\s+ready)\b",
    re.IGNORECASE,
)

ISO_DATE_RE = re.compile(r"\b(20\d{2})-(\d{2})-(\d{2})\b")
MONTH_DAY_RE = re.compile(
    r"\b(January|February|March|April|May|June|July|August|September|October|November|December)\s+(\d{1,2})(?:,\s*(20\d{2}))?\b",
    re.IGNORECASE,
)
MONTH_NAMES = {
    "january": 1,
    "february": 2,
    "march": 3,
    "april": 4,
    "may": 5,
    "june": 6,
    "july": 7,
    "august": 8,
    "september": 9,
    "october": 10,
    "november": 11,
    "december": 12,
}

BOARD_DOC_NAMES = frozenset({"index.md", "AGENTS.md", "README.md"})
EXTERNAL_SCHEMES = ("http://", "https://", "mailto:", "file://", "conversation://", "sidecar://")


@dataclass
class Diagnostic:
    severity: str  # "error" | "warning" | "suggestion"
    code: str
    message: str
    file: str
    line: int | None = None
    task_id: str | None = None
    target: str | None = None


@dataclass
class BoardIndexRow:
    task_id: str
    status: str
    owner: str
    label: str
    target: str
    line: int


@dataclass
class TaskPageInfo:
    task_id: str
    file: str
    title: str | None = None
    status: str | None = None
    owner: str | None = None
    next_action: str | None = None
    blocking_dependency: str | None = None
    has_blocking_prose: bool = False
    unmet_prerequisites: list[str] = field(default_factory=list)
    latest_date: date | None = None
    ready_for_review_hint: bool = False


@dataclass
class ArchiveIndex:
    archived_ids: set[str] = field(default_factory=set)
    catalog_paths: set[str] = field(default_factory=set)
    catalog_names: set[str] = field(default_factory=set)
    inventory_names: set[str] = field(default_factory=set)
    inventory_anchors: dict[str, set[str]] = field(default_factory=dict)

    def has_archived_target(self, rel_posix: str) -> bool:
        if rel_posix in self.catalog_paths:
            return True
        prefix = "agent-board/completed/"
        if rel_posix.startswith(prefix):
            name = rel_posix[len(prefix):]
            if "/" not in name and (name in self.catalog_names or name in self.inventory_names):
                return True
        return False


def read_text_normalized(path: Path) -> str:
    raw = path.read_bytes().decode("utf-8-sig")
    return raw.replace("\r\n", "\n").replace("\r", "\n")


def collapse_ws(value: str) -> str:
    return " ".join(value.split())


def strip_inline_code(line: str) -> str:
    return INLINE_CODE_RE.sub(lambda m: " " * len(m.group(0)), line)


def iter_non_code_lines(text: str) -> Iterator[tuple[int, str]]:
    fence_char: str | None = None
    fence_len = 0
    for lineno, line in enumerate(text.splitlines(), start=1):
        match = FENCE_RE.match(line)
        if match:
            marker = match.group(1)
            trailing = match.group(2).strip()
            if fence_char is None:
                fence_char = marker[0]
                fence_len = len(marker)
                continue
            if marker[0] == fence_char and len(marker) >= fence_len and not trailing:
                fence_char = None
                fence_len = 0
                continue
        if fence_char is None:
            yield lineno, line


def github_slugify(heading: str) -> str:
    text = re.sub(r"\[([^\]]+)\]\([^)]+\)", r"\1", heading)
    text = text.replace("`", "").strip().lower()
    out: list[str] = []
    for ch in text:
        if ch.isalnum() or ch in ("-", "_"):
            out.append(ch)
        elif ch == " ":
            out.append("-")
    return "".join(out)


def collect_anchors(text: str) -> set[str]:
    anchors: set[str] = set()
    counts: dict[str, int] = {}
    for _, line in iter_non_code_lines(text):
        heading = HEADING_RE.match(line)
        if heading:
            slug = github_slugify(heading.group(2))
            if slug:
                seen = counts.get(slug, 0)
                counts[slug] = seen + 1
                anchors.add(slug if seen == 0 else f"{slug}-{seen}")
        for match in HTML_ANCHOR_RE.finditer(line):
            anchors.add(match.group(1).strip().lower())
    return anchors


def _clean_link_target(raw: str) -> str:
    target = raw.strip()
    if target.startswith("<") and ">" in target:
        target = target[1 : target.index(">")].strip()
    else:
        # Strip optional markdown title after whitespace: path "title"
        parts = re.split(r'\s+(?=["\'])', target, maxsplit=1)
        target = parts[0].strip()
    return target


def extract_markdown_links(text: str) -> list[tuple[int, str, str]]:
    links: list[tuple[int, str, str]] = []
    for lineno, line in iter_non_code_lines(text):
        cleaned = strip_inline_code(line)
        for match in MD_LINK_RE.finditer(cleaned):
            label = match.group(1).strip()
            target = _clean_link_target(match.group(2))
            if target:
                links.append((lineno, label, target))
    return links


def split_table_cells(line: str) -> list[str]:
    stripped = line.strip()
    if not stripped.startswith("|"):
        return []
    inner = stripped.strip("|")
    return [cell.strip() for cell in inner.split("|")]


def is_separator_row(cells: list[str]) -> bool:
    return bool(cells) and all(re.fullmatch(r":?-{3,}:?", cell.replace(" ", "")) for cell in cells)


def _rel_posix(path: Path, repo_root: Path) -> str:
    try:
        return path.resolve().relative_to(repo_root.resolve()).as_posix()
    except ValueError:
        return path.as_posix()


def load_archive_index(repo_root: Path, board_dir: Path) -> ArchiveIndex:
    index = ArchiveIndex()
    completed_dir = board_dir / "completed"
    if completed_dir.is_dir():
        comp_index = completed_dir / "completed-index.md"
        if comp_index.is_file():
            text = read_text_normalized(comp_index)
            for _, line in iter_non_code_lines(text):
                if not line.strip().startswith("|"):
                    continue
                cells = split_table_cells(line)
                if len(cells) >= 4 and not is_separator_row(cells):
                    m = TASK_ID_RE.search(cells[0])
                    if m:
                        index.archived_ids.add(m.group(1).upper())

        for child in sorted(completed_dir.iterdir()):
            if child.is_file() and MONTH_INVENTORY_RE.match(child.name):
                text = read_text_normalized(child)
                index.inventory_anchors[child.name] = collect_anchors(text)
                for _, line in iter_non_code_lines(text):
                    bullet = MONTH_FILE_BULLET_RE.match(line)
                    if bullet:
                        index.inventory_names.add(bullet.group(1).strip())

    catalog_candidates: list[Path] = []
    ext_data = configured_data_root(repo_root)
    if ext_data is not None:
        catalog_candidates.append(ext_data / "history/agent-board/archive-catalog.json")
    catalog_candidates.append(completed_dir / "archive-catalog.json")

    for cat_path in catalog_candidates:
        if not cat_path.is_file():
            continue
        try:
            data = json.loads(cat_path.read_text(encoding="utf-8-sig"))
        except (OSError, ValueError):
            continue
        archives = data.get("archives")
        if not isinstance(archives, dict):
            continue
        for rec in archives.values():
            if not isinstance(rec, dict):
                continue
            for row in rec.get("files", []):
                if not isinstance(row, dict):
                    continue
                if isinstance(row.get("name"), str):
                    index.catalog_names.add(row["name"])
                if isinstance(row.get("path"), str):
                    index.catalog_paths.add(row["path"].replace("\\", "/"))
                if isinstance(row.get("task_id"), str):
                    m = TASK_ID_RE.search(row["task_id"])
                    if m:
                        index.archived_ids.add(m.group(1).upper())
    return index


def parse_board_index(
    index_path: Path, repo_root: Path
) -> tuple[list[BoardIndexRow], list[tuple[int, str, str]], list[Diagnostic]]:
    text = read_text_normalized(index_path)
    rel_file = _rel_posix(index_path, repo_root)
    diagnostics: list[Diagnostic] = []
    rows: list[BoardIndexRow] = []
    all_links = extract_markdown_links(text)

    lines = list(iter_non_code_lines(text))
    header_cols: list[str] | None = None
    in_tasks_table = False
    saw_separator = False

    for lineno, line in lines:
        stripped = line.strip()
        if not in_tasks_table:
            if stripped.startswith("|"):
                cells = [c.lower() for c in split_table_cells(stripped)]
                if "id" in cells and "status" in cells and "owner" in cells and "task" in cells:
                    header_cols = cells
                    in_tasks_table = True
            continue

        if not stripped or not stripped.startswith("|"):
            break

        cells = split_table_cells(stripped)
        if not saw_separator and is_separator_row(cells):
            saw_separator = True
            continue

        assert header_cols is not None
        if len(cells) != len(header_cols):
            diagnostics.append(
                Diagnostic(
                    severity="error",
                    code="malformed_index_row",
                    message=f"Expected {len(header_cols)} columns in tasks table row, found {len(cells)}.",
                    file=rel_file,
                    line=lineno,
                )
            )
            continue

        by_col = dict(zip(header_cols, cells))
        raw_id = by_col["id"]
        status = collapse_ws(by_col["status"])
        owner = collapse_ws(by_col["owner"])
        task_cell = by_col["task"]

        id_match = TASK_ID_RE.fullmatch(raw_id.strip())
        if not id_match:
            diagnostics.append(
                Diagnostic(
                    severity="error",
                    code="invalid_task_id",
                    message=f"Invalid task ID {raw_id!r} in index table.",
                    file=rel_file,
                    line=lineno,
                )
            )
            task_id = raw_id.strip()
        else:
            task_id = id_match.group(1).upper()

        link_match = MD_LINK_RE.search(strip_inline_code(task_cell))
        if not link_match:
            diagnostics.append(
                Diagnostic(
                    severity="error",
                    code="missing_task_link",
                    message=f"Task row for {task_id} has no markdown link in Task cell.",
                    file=rel_file,
                    line=lineno,
                    task_id=task_id,
                )
            )
            label, target = task_cell, ""
        else:
            label = link_match.group(1).strip()
            target = _clean_link_target(link_match.group(2))

        rows.append(
            BoardIndexRow(
                task_id=task_id,
                status=status,
                owner=owner,
                label=label,
                target=target,
                line=lineno,
            )
        )

    if not in_tasks_table:
        diagnostics.append(
            Diagnostic(
                severity="error",
                code="missing_tasks_table",
                message="Could not locate `ID | Status | Owner | Task` table in index.md.",
                file=rel_file,
                line=1,
            )
        )
    return rows, all_links, diagnostics


def _extract_current_section(text: str) -> list[tuple[int, str]]:
    current: list[tuple[int, str]] = []
    for lineno, line in iter_non_code_lines(text):
        if current and (
            HISTORICAL_DIVIDER_RE.match(line)
            or HISTORICAL_HEADING_RE.match(line)
            or HISTORICAL_PROSE_RE.match(line)
        ):
            break
        current.append((lineno, line))
    return current


def _extract_dates(lines: list[tuple[int, str]], reference_year: int) -> date | None:
    found: list[date] = []
    for _, line in lines:
        cleaned = strip_inline_code(line)
        for m in ISO_DATE_RE.finditer(cleaned):
            try:
                found.append(date(int(m.group(1)), int(m.group(2)), int(m.group(3))))
            except ValueError:
                pass
        for m in MONTH_DAY_RE.finditer(cleaned):
            month = MONTH_NAMES[m.group(1).lower()]
            day = int(m.group(2))
            year = int(m.group(3)) if m.group(3) else reference_year
            try:
                found.append(date(year, month, day))
            except ValueError:
                pass
    return max(found) if found else None


def parse_task_page(
    path: Path, expected_id: str, repo_root: Path, reference_year: int
) -> tuple[TaskPageInfo, list[tuple[int, str, str]]]:
    text = read_text_normalized(path)
    rel_file = _rel_posix(path, repo_root)
    info = TaskPageInfo(task_id=expected_id, file=rel_file)
    all_links = extract_markdown_links(text)
    current_lines = _extract_current_section(text)
    info.latest_date = _extract_dates(current_lines, reference_year)

    expect_next_action_body = False
    for _, raw_line in current_lines:
        line = strip_inline_code(raw_line)
        heading = HEADING_RE.match(raw_line)
        if heading and len(heading.group(1)) == 1 and info.title is None:
            info.title = heading.group(2).strip()

        if info.status is None:
            sm = STATUS_INLINE_RE.search(line)
            if sm:
                info.status = collapse_ws(sm.group(1))

        if info.owner is None:
            om = OWNER_INLINE_RE.search(line)
            if om:
                info.owner = collapse_ws(om.group(1))

        if info.next_action is None:
            nm = NEXT_ACTION_LINE_RE.match(line)
            if nm:
                body = nm.group(1).strip()
                if body:
                    info.next_action = body
                else:
                    expect_next_action_body = True
            elif NEXT_ACTION_HEADING_RE.match(raw_line):
                expect_next_action_body = True
            elif expect_next_action_body:
                stripped = line.strip()
                if stripped and not stripped.startswith("#"):
                    info.next_action = stripped
                    expect_next_action_body = False

        bm = BLOCKING_FIELD_RE.match(line)
        if bm:
            field_name = bm.group(1).lower()
            field_val = bm.group(2).strip()
            if field_name.startswith("blocking"):
                if info.blocking_dependency is None:
                    info.blocking_dependency = field_val
                if field_val and not NONE_VALUE_RE.match(field_val):
                    info.unmet_prerequisites.append(f"{bm.group(1)}: {field_val}")
            else:
                if field_val and not NONE_VALUE_RE.match(field_val):
                    info.unmet_prerequisites.append(f"{bm.group(1)}: {field_val}")
        else:
            bm_prose = BLOCKED_PROSE_RE.search(line)
            if bm_prose and not NEGATED_PREREQ_RE.search(line[: bm_prose.start()]):
                after = line[bm_prose.end() :].lstrip(" :isare\t")
                if not NONE_VALUE_RE.match(after):
                    info.has_blocking_prose = True

        for pm in POSITIVE_PREREQ_PHRASE_RE.finditer(line):
            prefix = line[: pm.start()]
            if NEGATED_PREREQ_RE.search(prefix):
                continue
            rest = pm.group(2).strip()
            if rest and not NONE_VALUE_RE.match(rest):
                # Avoid false positives on general prose like "depends on fresh explicit authorization"
                # for non-READY tasks; READY check inspects unmet task/explicit prereqs.
                info.unmet_prerequisites.append(f"{pm.group(1).strip()} {rest}")

        if READY_FOR_REVIEW_HINT_RE.search(line):
            info.ready_for_review_hint = True

    return info, all_links


def _logical_repo_rel(source_path: Path, decoded_file: str, repo_root: Path) -> str | None:
    """Resolve target lexically relative to repo_root without dereferencing junctions."""
    cleaned = decoded_file.replace("\\", "/")
    if cleaned.startswith("/") or (len(cleaned) >= 2 and cleaned[1] == ":"):
        return None
    try:
        source_rel = source_path.relative_to(repo_root).as_posix()
    except ValueError:
        try:
            source_rel = source_path.resolve().relative_to(repo_root.resolve()).as_posix()
        except ValueError:
            return None
    parent_posix = posixpath.dirname(source_rel)
    joined = f"{parent_posix}/{cleaned}" if parent_posix else cleaned
    normed = posixpath.normpath(joined)
    if normed == ".." or normed.startswith("../"):
        return None
    return "" if normed == "." else normed


def _validate_link(
    source_path: Path,
    lineno: int,
    target: str,
    repo_root: Path,
    board_dir: Path,
    archive_index: ArchiveIndex,
    external_runs: Path | None,
    source_anchors: set[str],
    anchor_cache: dict[Path, set[str]],
    task_id: str | None = None,
) -> tuple[Diagnostic | None, bool]:
    """Validate one markdown link. Returns (optional Diagnostic, resolved_via_archive)."""
    lowered = target.lower()
    if lowered.startswith(EXTERNAL_SCHEMES):
        return None, False

    rel_source = _rel_posix(source_path, repo_root)
    if target.startswith("#"):
        anchor = unquote(target[1:]).strip().lower()
        if anchor and anchor not in source_anchors:
            return (
                Diagnostic(
                    severity="error",
                    code="broken_anchor",
                    message=f"Same-file anchor #{anchor} not found in {rel_source}.",
                    file=rel_source,
                    line=lineno,
                    task_id=task_id,
                    target=target,
                ),
                False,
            )
        return None, False

    if "#" in target:
        file_part, anchor_part = target.split("#", 1)
        anchor = unquote(anchor_part).strip().lower()
    else:
        file_part, anchor = target, ""

    decoded_file = unquote(file_part)
    if not decoded_file:
        return None, False

    rel_target = _logical_repo_rel(source_path, decoded_file, repo_root)
    if rel_target is None:
        return (
            Diagnostic(
                severity="error",
                code="link_escapes_repo",
                message=f"Link target {target!r} escapes repository root.",
                file=rel_source,
                line=lineno,
                task_id=task_id,
                target=target,
            ),
            False,
        )

    resolved = repo_root / rel_target if rel_target else repo_root

    # Check untracked/external runs/ targets without scanning runs/ directories.
    if rel_target == "runs" or rel_target.startswith("runs/"):
        sub = rel_target[5:] if rel_target.startswith("runs/") else ""
        exists_local = resolved.exists()
        exists_external = bool(external_runs is not None and (external_runs / sub).exists())
        if not exists_local and not exists_external:
            return (
                Diagnostic(
                    severity="warning",
                    code="missing_run_artifact",
                    message=f"Untracked run artifact {rel_target!r} not present locally (not treated as source error).",
                    file=rel_source,
                    line=lineno,
                    task_id=task_id,
                    target=target,
                ),
                False,
            )
        return None, False

    # Check board completed/ historical paths against disk or archive catalog/inventories.
    board_rel_prefix = _rel_posix(board_dir, repo_root).rstrip("/") + "/completed/"
    if rel_target.startswith(board_rel_prefix) or rel_target == board_rel_prefix.rstrip("/"):
        if resolved.exists():
            if anchor and resolved.is_file() and resolved.suffix.lower() == ".md":
                if resolved not in anchor_cache:
                    anchor_cache[resolved] = collect_anchors(read_text_normalized(resolved))
                if anchor not in anchor_cache[resolved]:
                    return (
                        Diagnostic(
                            severity="error",
                            code="broken_anchor",
                            message=f"Anchor #{anchor} not found in {rel_target}.",
                            file=rel_source,
                            line=lineno,
                            task_id=task_id,
                            target=target,
                        ),
                        False,
                    )
            return None, False

        completed_sub = rel_target[len(board_rel_prefix) :] if rel_target.startswith(board_rel_prefix) else ""
        archive_key = "agent-board/completed/" + completed_sub
        if archive_index.has_archived_target(archive_key):
            return None, True

        return (
            Diagnostic(
                severity="error",
                code="missing_archived_target",
                message=f"Completed/archive target {rel_target!r} not found on disk or in monthly inventories/catalog.",
                file=rel_source,
                line=lineno,
                task_id=task_id,
                target=target,
            ),
            False,
        )

    # Live board or checked-in repo support link.
    if not resolved.exists():
        return (
            Diagnostic(
                severity="error",
                code="missing_live_support_link",
                message=f"Live support link target {rel_target!r} does not exist.",
                file=rel_source,
                line=lineno,
                task_id=task_id,
                target=target,
            ),
            False,
        )

    if anchor and resolved.is_file() and resolved.suffix.lower() == ".md":
        if resolved not in anchor_cache:
            anchor_cache[resolved] = collect_anchors(read_text_normalized(resolved))
        if anchor not in anchor_cache[resolved]:
            return (
                Diagnostic(
                    severity="error",
                    code="broken_anchor",
                    message=f"Anchor #{anchor} not found in {rel_target}.",
                    file=rel_source,
                    line=lineno,
                    task_id=task_id,
                    target=target,
                ),
                False,
            )
    return None, False


def lint_board(
    repo_root: Path,
    board_dir: Path | None = None,
    stale_days: int = 7,
    as_of: date | None = None,
    check_completed_index: bool = True,
) -> dict:
    repo_root = Path(repo_root).resolve()
    board_dir = (Path(board_dir) if board_dir is not None else repo_root / "agent-board").resolve()
    index_path = board_dir / "index.md"
    reference_date = as_of or date.today()

    if not index_path.is_file():
        rel_idx = _rel_posix(index_path, repo_root)
        return {
            "schema": SCHEMA,
            "repo_root": str(repo_root),
            "board_dir": str(board_dir),
            "as_of": reference_date.isoformat(),
            "summary": {
                "open_tasks": 0,
                "by_status": {},
                "checked_links": 0,
                "resolved_archived_links": 0,
                "errors": 1,
                "warnings": 0,
                "suggestions": 0,
            },
            "tasks": [],
            "diagnostics": [
                asdict(
                    Diagnostic(
                        severity="error",
                        code="missing_index",
                        message=f"Board index not found at {rel_idx}.",
                        file=rel_idx,
                    )
                )
            ],
        }

    ext_data = configured_data_root(repo_root)
    external_runs = (ext_data / "runs") if ext_data is not None else None
    archive_index = load_archive_index(repo_root, board_dir)
    diagnostics: list[Diagnostic] = []

    rows, index_links, index_diags = parse_board_index(index_path, repo_root)
    diagnostics.extend(index_diags)

    rel_index = _rel_posix(index_path, repo_root)
    index_text = read_text_normalized(index_path)
    anchor_cache: dict[Path, set[str]] = {index_path: collect_anchors(index_text)}
    checked_links = 0
    resolved_archived_links = 0

    for lineno, _, target in index_links:
        checked_links += 1
        diag, archived_hit = _validate_link(
            index_path,
            lineno,
            target,
            repo_root,
            board_dir,
            archive_index,
            external_runs,
            anchor_cache[index_path],
            anchor_cache,
        )
        if archived_hit:
            resolved_archived_links += 1
        if diag is not None:
            diagnostics.append(diag)

    # Track uniqueness and workflow rules across index rows.
    seen_ids: dict[str, int] = {}
    seen_targets: dict[Path, str] = {}
    referenced_board_files: set[Path] = {index_path.resolve()}
    for _, _, target in index_links:
        if not target.lower().startswith(EXTERNAL_SCHEMES) and not target.startswith("#"):
            file_part = unquote(target.split("#", 1)[0])
            if file_part:
                referenced_board_files.add((board_dir / file_part).resolve())

    open_tasks_by_id: dict[str, BoardIndexRow] = {row.task_id: row for row in rows}
    parsed_tasks: list[TaskPageInfo] = []
    by_status: dict[str, int] = {}

    for row in rows:
        by_status[row.status] = by_status.get(row.status, 0) + 1
        if row.task_id in seen_ids:
            diagnostics.append(
                Diagnostic(
                    severity="error",
                    code="duplicate_live_id",
                    message=f"Duplicate live task ID {row.task_id} (first seen at line {seen_ids[row.task_id]}).",
                    file=rel_index,
                    line=row.line,
                    task_id=row.task_id,
                )
            )
        else:
            seen_ids[row.task_id] = row.line

        if row.status not in PERMITTED_LIVE_STATUSES:
            diagnostics.append(
                Diagnostic(
                    severity="error",
                    code="invalid_live_status",
                    message=f"Non-permitted live status {row.status!r} for {row.task_id}; expected one of {', '.join(PERMITTED_LIVE_STATUSES)}.",
                    file=rel_index,
                    line=row.line,
                    task_id=row.task_id,
                )
            )

        if row.status == "READY" and row.owner.lower() != "unclaimed":
            diagnostics.append(
                Diagnostic(
                    severity="error",
                    code="ready_row_has_owner",
                    message=f"READY task {row.task_id} has owner {row.owner!r}; READY rows must be Unclaimed.",
                    file=rel_index,
                    line=row.line,
                    task_id=row.task_id,
                )
            )
        elif row.status in ("IN PROGRESS", "REVIEW") and row.owner.lower() == "unclaimed":
            diagnostics.append(
                Diagnostic(
                    severity="error",
                    code="claimed_status_unclaimed",
                    message=f"{row.status} task {row.task_id} has owner Unclaimed.",
                    file=rel_index,
                    line=row.line,
                    task_id=row.task_id,
                )
            )

        if row.task_id in archive_index.archived_ids:
            diagnostics.append(
                Diagnostic(
                    severity="suggestion",
                    code="id_also_in_completed_index",
                    message=f"Open task {row.task_id} also appears in completed-index.md or archive catalog; confirm whether this is a reopen or pending archive cleanup.",
                    file=rel_index,
                    line=row.line,
                    task_id=row.task_id,
                )
            )

        if not row.target:
            continue

        target_file_part = unquote(row.target.split("#", 1)[0])
        task_path = (board_dir / target_file_part).resolve()
        try:
            task_rel_to_board = task_path.relative_to(board_dir)
        except ValueError:
            diagnostics.append(
                Diagnostic(
                    severity="error",
                    code="invalid_task_link",
                    message=f"Task link {row.target!r} for {row.task_id} escapes agent-board directory.",
                    file=rel_index,
                    line=row.line,
                    task_id=row.task_id,
                    target=row.target,
                )
            )
            continue

        if task_rel_to_board.parts and task_rel_to_board.parts[0] == "completed":
            diagnostics.append(
                Diagnostic(
                    severity="error",
                    code="live_row_points_to_completed",
                    message=f"Open task {row.task_id} links into completed/ ({row.target}); live tasks must remain loose in agent-board/.",
                    file=rel_index,
                    line=row.line,
                    task_id=row.task_id,
                    target=row.target,
                )
            )
            continue

        if task_path in seen_targets:
            diagnostics.append(
                Diagnostic(
                    severity="error",
                    code="duplicate_task_page",
                    message=f"Task {row.task_id} links to {row.target}, already used by {seen_targets[task_path]}.",
                    file=rel_index,
                    line=row.line,
                    task_id=row.task_id,
                    target=row.target,
                )
            )
        else:
            seen_targets[task_path] = row.task_id

        if not task_path.is_file():
            diagnostics.append(
                Diagnostic(
                    severity="error",
                    code="missing_task_page",
                    message=f"Task page {row.target!r} for {row.task_id} does not exist.",
                    file=rel_index,
                    line=row.line,
                    task_id=row.task_id,
                    target=row.target,
                )
            )
            continue

        referenced_board_files.add(task_path)
        page_info, page_links = parse_task_page(task_path, row.task_id, repo_root, reference_date.year)
        parsed_tasks.append(page_info)
        page_text = read_text_normalized(task_path)
        anchor_cache[task_path] = collect_anchors(page_text)

        # Record linked board files as referenced so support docs aren't flagged as orphaned.
        for lineno, _, link_target in page_links:
            if not link_target.lower().startswith(EXTERNAL_SCHEMES) and not link_target.startswith("#"):
                fpart = unquote(link_target.split("#", 1)[0])
                if fpart:
                    referenced_board_files.add((task_path.parent / fpart).resolve())

            checked_links += 1
            diag, archived_hit = _validate_link(
                task_path,
                lineno,
                link_target,
                repo_root,
                board_dir,
                archive_index,
                external_runs,
                anchor_cache[task_path],
                anchor_cache,
                task_id=row.task_id,
            )
            if archived_hit:
                resolved_archived_links += 1
            if diag is not None:
                diagnostics.append(diag)

        # Check title ID consistency if title mentions an ACH-XXXX ID.
        if page_info.title:
            title_ids = {m.upper() for m in TASK_ID_RE.findall(page_info.title)}
            if title_ids and row.task_id not in title_ids:
                diagnostics.append(
                    Diagnostic(
                        severity="error",
                        code="title_id_mismatch",
                        message=f"Task page heading {page_info.title!r} references {sorted(title_ids)} instead of {row.task_id}.",
                        file=page_info.file,
                        line=1,
                        task_id=row.task_id,
                    )
                )

        # Check page status vs row status.
        if page_info.status is None:
            diagnostics.append(
                Diagnostic(
                    severity="error",
                    code="missing_page_status",
                    message=f"Task page for {row.task_id} is missing a top-level `Status:` declaration.",
                    file=page_info.file,
                    task_id=row.task_id,
                )
            )
        else:
            if page_info.status not in PERMITTED_LIVE_STATUSES:
                diagnostics.append(
                    Diagnostic(
                        severity="error",
                        code="invalid_page_status",
                        message=f"Task page for {row.task_id} has non-permitted status {page_info.status!r}.",
                        file=page_info.file,
                        task_id=row.task_id,
                    )
                )
            if page_info.status != row.status:
                diagnostics.append(
                    Diagnostic(
                        severity="error",
                        code="status_mismatch",
                        message=f"Status mismatch for {row.task_id}: index.md says {row.status!r}, page says {page_info.status!r}.",
                        file=page_info.file,
                        task_id=row.task_id,
                    )
                )

        # Check page owner vs row owner.
        if page_info.owner is None:
            diagnostics.append(
                Diagnostic(
                    severity="error",
                    code="missing_page_owner",
                    message=f"Task page for {row.task_id} is missing a top-level `Owner:` declaration.",
                    file=page_info.file,
                    task_id=row.task_id,
                )
            )
        elif page_info.owner != row.owner:
            diagnostics.append(
                Diagnostic(
                    severity="error",
                    code="owner_mismatch",
                    message=f"Owner mismatch for {row.task_id}: index.md says {row.owner!r}, page says {page_info.owner!r}.",
                    file=page_info.file,
                    task_id=row.task_id,
                )
            )

        # Check next action.
        if not page_info.next_action:
            diagnostics.append(
                Diagnostic(
                    severity="error",
                    code="missing_next_action",
                    message=f"Task page for {row.task_id} does not state a next action.",
                    file=page_info.file,
                    task_id=row.task_id,
                )
            )

        # Check blocking dependency and hidden prerequisites.
        if row.status == "BLOCKED":
            explicit_none = bool(
                page_info.blocking_dependency and NONE_VALUE_RE.match(page_info.blocking_dependency)
            )
            has_named_dep = (not explicit_none) and bool(
                page_info.blocking_dependency
                or page_info.unmet_prerequisites
                or page_info.has_blocking_prose
            )
            if not has_named_dep:
                diagnostics.append(
                    Diagnostic(
                        severity="error",
                        code="blocked_missing_dependency",
                        message=f"BLOCKED task {row.task_id} must name a blocking dependency.",
                        file=page_info.file,
                        task_id=row.task_id,
                    )
                )

        if row.status == "READY":
            # Any explicit non-none blocking dependency or prerequisite on a READY task is an error.
            unmet_reasons: list[str] = []
            for reason in page_info.unmet_prerequisites:
                # If a prerequisite references specific ACH-XXXX IDs that are all archived and none open,
                # still flag an explicit `Blocking dependency:` field, whereas `Depends on: ACH-123` where
                # ACH-123 is open/blocked/in-progress is definitely unmet.
                referenced_ids = [m.upper() for m in TASK_ID_RE.findall(reason)]
                if reason.lower().startswith("blocking"):
                    unmet_reasons.append(reason)
                elif referenced_ids:
                    open_refs = [tid for tid in referenced_ids if tid in open_tasks_by_id and tid != row.task_id]
                    if open_refs or any(tid not in archive_index.archived_ids for tid in referenced_ids):
                        unmet_reasons.append(reason)
                elif reason.lower().startswith(("blocked", "prerequisite", "depends on", "waiting on")):
                    unmet_reasons.append(reason)

            if page_info.blocking_dependency is None and not unmet_reasons:
                diagnostics.append(
                    Diagnostic(
                        severity="warning",
                        code="missing_blocking_dependency_field",
                        message=f"READY task {row.task_id} does not explicitly state `Blocking dependency: none`.",
                        file=page_info.file,
                        task_id=row.task_id,
                    )
                )

            if unmet_reasons:
                diagnostics.append(
                    Diagnostic(
                        severity="error",
                        code="ready_with_unmet_prerequisite",
                        message=f"READY task {row.task_id} declares an unmet prerequisite/blocking dependency: {'; '.join(unmet_reasons)}.",
                        file=page_info.file,
                        task_id=row.task_id,
                    )
                )

        # Review suggestions for stale claims / pending review hints (never process claims).
        if row.status == "IN PROGRESS":
            if page_info.ready_for_review_hint:
                diagnostics.append(
                    Diagnostic(
                        severity="suggestion",
                        code="claim_possibly_ready_for_review",
                        message=(
                            f"Review suggestion: {row.task_id} is IN PROGRESS by {row.owner!r} but its current section "
                            "mentions awaiting/ready for review; consider updating status to REVIEW if delivered."
                        ),
                        file=page_info.file,
                        task_id=row.task_id,
                    )
                )
            if stale_days > 0 and page_info.latest_date is not None:
                age_days = (reference_date - page_info.latest_date).days
                if age_days >= stale_days:
                    diagnostics.append(
                        Diagnostic(
                            severity="suggestion",
                            code="stale_claim_candidate",
                            message=(
                                f"Review suggestion: {row.task_id} (claimed by {row.owner!r}) has latest dated entry "
                                f"{page_info.latest_date.isoformat()} ({age_days} days before {reference_date.isoformat()}). "
                                "This is not evidence of an active or dead process and does not reassign ownership."
                            ),
                            file=page_info.file,
                            task_id=row.task_id,
                        )
                    )

    # Check completed-index.md links without flagging historical duplicate IDs (e.g. ACH-1218).
    completed_dir = board_dir / "completed"
    comp_index = completed_dir / "completed-index.md"
    if check_completed_index and comp_index.is_file():
        comp_text = read_text_normalized(comp_index)
        anchor_cache[comp_index] = collect_anchors(comp_text)
        for lineno, _, target in extract_markdown_links(comp_text):
            checked_links += 1
            diag, archived_hit = _validate_link(
                comp_index,
                lineno,
                target,
                repo_root,
                board_dir,
                archive_index,
                external_runs,
                anchor_cache[comp_index],
                anchor_cache,
            )
            if archived_hit:
                resolved_archived_links += 1
            if diag is not None:
                diagnostics.append(diag)

    # Flag orphaned delivered or unreferenced files in agent-board/ as review suggestions.
    for child in sorted(board_dir.iterdir()):
        if not child.is_file():
            continue
        if child.name in BOARD_DOC_NAMES or child.name.startswith("ready-work-"):
            continue
        resolved_child = child.resolve()
        if resolved_child in referenced_board_files:
            continue
        rel_child = _rel_posix(child, repo_root)
        id_match = TASK_ID_RE.search(child.name)
        file_task_id = id_match.group(1).upper() if id_match else None
        extra = []
        if file_task_id and file_task_id in archive_index.archived_ids:
            extra.append(f"{file_task_id} is already in completed-index.md/archive")
        if child.suffix.lower() == ".md":
            top_text = read_text_normalized(child)
            sm = STATUS_INLINE_RE.search("\n".join(l for _, l in _extract_current_section(top_text)))
            if sm and collapse_ws(sm.group(1)).upper() in ARCHIVED_DONE_STATUSES:
                extra.append(f"page status is {collapse_ws(sm.group(1))!r}")
        detail = f" ({'; '.join(extra)})" if extra else ""
        diagnostics.append(
            Diagnostic(
                severity="suggestion",
                code="orphaned_delivered_file",
                message=(
                    f"Review suggestion: unreferenced board file {child.name!r}{detail} is not linked by index.md or "
                    "any open task page; consider moving delivered artifacts to completed/ after review."
                ),
                file=rel_child,
                task_id=file_task_id,
            )
        )

    errors = sum(1 for d in diagnostics if d.severity == "error")
    warnings = sum(1 for d in diagnostics if d.severity == "warning")
    suggestions = sum(1 for d in diagnostics if d.severity == "suggestion")

    return {
        "schema": SCHEMA,
        "repo_root": str(repo_root),
        "board_dir": str(board_dir),
        "as_of": reference_date.isoformat(),
        "summary": {
            "open_tasks": len(rows),
            "by_status": by_status,
            "checked_links": checked_links,
            "resolved_archived_links": resolved_archived_links,
            "errors": errors,
            "warnings": warnings,
            "suggestions": suggestions,
        },
        "tasks": [
            {
                "task_id": t.task_id,
                "file": t.file,
                "status": t.status,
                "owner": t.owner,
                "has_next_action": bool(t.next_action),
                "blocking_dependency": t.blocking_dependency,
                "latest_date": t.latest_date.isoformat() if t.latest_date else None,
            }
            for t in parsed_tasks
        ],
        "diagnostics": [asdict(d) for d in diagnostics],
    }


def format_text_report(report: dict) -> str:
    summary = report["summary"]
    lines = [
        f"Agent board lint ({report['schema']}): {report['board_dir']}",
        (
            f"Open tasks: {summary['open_tasks']} | "
            f"Links checked: {summary['checked_links']} (archived resolved: {summary['resolved_archived_links']}) | "
            f"Errors: {summary['errors']}, Warnings: {summary['warnings']}, Suggestions: {summary['suggestions']}"
        ),
    ]
    if summary["by_status"]:
        status_parts = ", ".join(f"{k}={v}" for k, v in sorted(summary["by_status"].items()))
        lines.append(f"Statuses: {status_parts}")

    for diag in report["diagnostics"]:
        loc = diag["file"]
        if diag["line"] is not None:
            loc = f"{loc}:{diag['line']}"
        tid = f" [{diag['task_id']}]" if diag["task_id"] else ""
        lines.append(f"[{diag['severity'].upper()}] {diag['code']}{tid} {loc}: {diag['message']}")
    return "\n".join(lines)


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Read-only linter for agent-board workflow and links.")
    parser.add_argument("--root", type=Path, default=Path(__file__).resolve().parents[1], help="Repository root path.")
    parser.add_argument("--board", type=Path, default=None, help="Optional agent-board directory override.")
    parser.add_argument("--json", action="store_true", help="Emit JSON report instead of text.")
    parser.add_argument(
        "--stale-days",
        type=int,
        default=7,
        help="Days before --as-of to flag IN PROGRESS claim dates as review suggestions (0 disables).",
    )
    parser.add_argument(
        "--as-of",
        type=str,
        default=None,
        help="Reference YYYY-MM-DD date for stale-claim review suggestions (default: today).",
    )
    parser.add_argument(
        "--no-completed-index",
        action="store_true",
        help="Skip validating links inside completed/completed-index.md.",
    )
    parser.add_argument(
        "--fail-on-warnings",
        action="store_true",
        help="Return nonzero exit code when warnings (in addition to errors) are present.",
    )
    args = parser.parse_args(argv)

    try:
        as_of_date = date.fromisoformat(args.as_of) if args.as_of else None
    except ValueError as exc:
        print(f"Invalid --as-of date {args.as_of!r}: {exc}", file=sys.stderr)
        return 2

    report = lint_board(
        repo_root=args.root,
        board_dir=args.board,
        stale_days=args.stale_days,
        as_of=as_of_date,
        check_completed_index=not args.no_completed_index,
    )

    if args.json:
        print(json.dumps(report, indent=2))
    else:
        print(format_text_report(report))

    if report["summary"]["errors"] > 0:
        return 1
    if args.fail_on_warnings and report["summary"]["warnings"] > 0:
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
