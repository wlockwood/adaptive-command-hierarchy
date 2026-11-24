# ACH-1283: Lint agent-board workflow and links

Root accepted November 13 after independent per-ticket review and focused
validation. This closes the stated source/tool/report scope only; actual
training, tactical usefulness and separate integration gates are not promoted.


Status: DONE / ROOT REVIEWED. Owner: Gemini worker_1283. Priority: P1.

Claimed paths (new files only): `tools/check_agent_board.py`, `tools/test_check_agent_board.py`. No edits to `board_archives.py`, Rust source, or live board task history.

Next action: root review and acceptance of `tools/check_agent_board.py` and `tools/test_check_agent_board.py`.

Blocking dependency: none. Follow the [wave boundaries](../ready-work-2026-11-12.md).

Own new `tools/check_agent_board.py` and tests. Read
[board rules](../AGENTS.md), [index](../index.md), and
[monthly archives](../../tools/board_archives.py). Do not bulk rewrite the live board
or require restoring archived history to lint open work.

Check unique IDs/rows, permitted statuses, existing task links, page/row workflow
and owner consistency, next action, and named blocking dependency. READY pages
must not hide an unmet prerequisite. Identify missing live support links while
resolving historical links through monthly inventories/catalogs. Flag orphaned
delivered files and stale claims as review suggestions, not automatic reassignment
or evidence that an agent/process is running.

Acceptance: parsing handles BOM/CRLF, old prose history, code blocks, links with
anchors and archived duplicate-ID history without false live duplicates. Emit
clear text/JSON diagnostics and nonzero exit for actual errors. The checker
does not modify files, spawn builds or scan every historical run directory.

## Delivery (Gemini worker_1283, 2026-11-13)

- Delivered read-only linter [check_agent_board.py](../../tools/check_agent_board.py) and portable synthetic test suite [test_check_agent_board.py](../../tools/test_check_agent_board.py).
- Checks unique live IDs/rows, permitted live statuses (`READY`, `IN PROGRESS`, `REVIEW`, `BLOCKED`), row/page status and owner consistency, explicit `Next action`, named blocking dependencies, absence of hidden unmet prerequisites on `READY` pages, live support links and `#anchor` slugs, historical link resolution via `archive-catalog.json` (including configured external `data_root`) and monthly `YYYY-MM.md` inventories without restoring archives, and review suggestions (`orphaned_delivered_file`, `stale_claim_candidate`, `claim_possibly_ready_for_review`, `id_also_in_completed_index`) without asserting process liveness or auto-reassigning claims.
- Lexical repo-containment checking avoids false escapes across Windows storage junctions (`runs/`, `design-docs/qualification/`) while catching genuine `..` escapes; untracked `runs/` targets emit warnings without scanning run directories.
- Validation: `python -m unittest tools/test_check_agent_board.py` passed 8/8 tests (zero files modified in temporary trees).
- Read-only live-board check (`python tools/check_agent_board.py --as-of 2026-11-13`): checked 43 open tasks and 971 links with 0 errors on `ACH-1283` or any `READY` page; reported 1 real legacy error (`missing_next_action` on `ACH-1217`) and 3 review suggestions (`ACH-1257` review-ready hint, `ACH-1092-readiness-report.md`, `ACH-1103-nonengagement-authority.patch`).
- Limitations: requires Python 3.10+ (`X | Y` type unions and `from __future__ import annotations`); does not extract 7z archives to verify `#anchor` fragments inside compacted files that are absent from disk.

## Independent review (Codex review_queue_20261113, November 13)

Accepted the read-only linter delivery. Independently read its parser, current-section and link/archive resolution logic and reran `python -B -m unittest discover -s tools -p test_check_agent_board.py`: **8 passed**. The live read-only JSON check found 45 open tasks and 995 links, reporting the pre-existing ACH-1217 missing-next-action error and five review suggestions; exit 1 correctly reflects that actual board error. No build, extraction, historical run scan or file mutation was performed by the checker. Root can archive this task and its support files.
