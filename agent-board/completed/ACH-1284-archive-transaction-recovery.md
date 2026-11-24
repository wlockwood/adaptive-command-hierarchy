# ACH-1284: Make archive transactions and interrupted maintenance recoverable

Root accepted November 13 after independent per-ticket review and focused
validation. This closes the stated source/tool/report scope only; actual
training, tactical usefulness and separate integration gates are not promoted.


Status: DONE / ROOT REVIEWED. Owner: Claude board_1284. Priority: P2.

Delivered: `tools/board_archives.py` edited in place (baseline sha256 `2a2d0f4b...` -> `896fccd7...`, 940
lines; public API kept; reentrant `transaction()`, `ArchiveBusy`, read-only `inspect`, explicit `recover`
actions, CLI `inspect`/`recover`), new `tools/test_board_archives_recovery.py` (36 tests) and
`agent-board/ACH-1284-report.md`. Coordinator reran
`python -B -W error::ResourceWarning -m unittest test_board_archives test_board_archives_recovery`
from `tools/`: 52 tests OK (19.6 s, real 7-Zip). Limits: one transaction-contract test failed once
during the agent's run and could not be reproduced in ~80 reruns (traceback not captured; cause unknown);
no mutation checks; recovery actions need Windows share locks (refused elsewhere); PID is advisory only.
The agent's final report says its 15-run stress loop of the recovery module then finished with no failures (agent-reported, not rerun by the coordinator). No real archives touched.

Next action: root review of `board_archives.py` diff and the flake; confirm ACH-1283's linter still
imports it cleanly. Blocking dependency: root review.

Claim: `tools/board_archives.py` (edit in place; ACH-1283 lint/other tools only import it, check callers),
new `tools/test_board_archives_recovery.py`, `agent-board/ACH-1284-report.md`. Temporary boards only; no
maintenance on real board archives.

Next action: inspect interrupted pack/catalog states and direct library callers;
design and implement a bounded inspect/recovery workflow using temporary boards.

Blocking dependency: none. Follow the [wave boundaries](../ready-work-2026-11-12.md).

Own [archive tool](../../tools/board_archives.py) changes and focused tests after
announcing the source claim. Preserve the [recent repairs](../../docs/HARDENING-REVIEW-2026-11-12.md):
same-handle source deletion, locked replacement archives and bounded publication.

Make the library transaction contract enforceable without nested-lock deadlocks.
Expose clear diagnostics for a stale lock, unpublished verified archive,
abandoned pending archive and old catalog. Inspection is read-only by default.
An explicit recovery action must prove exclusive ownership and complete hashes
before publishing/adopting anything; ambiguous files remain untouched. Never
overwrite unknown destinations or infer dead ownership from an old PID alone.

Acceptance: concurrent fake CLI/library clients serialize or fail clearly;
injected multi-month/catalog failures preserve the prior usable generation;
recovery is idempotent and no changed loose file is removed. Tests use real 7z
when available and portable refusal cases otherwise. No maintenance on the real
board archives is needed to complete this task.

## Independent review (Codex review_queue_20261113, November 13)

Accepted the delivered archive transaction/recovery source. Reviewed exclusive/reentrant ownership, stale-lock proof, verified pending promotion/adoption, preserved catalog generations and same-handle deletion. Independently reran `python -B -W error::ResourceWarning -m unittest discover -s tools -p test_board_archives*.py`: **52 passed**, using real 7-Zip on disposable boards. The historical one-off transaction-test flake remains unproven rather than explained away; no recurrence occurred in this review run. ACH-1283 imports its own parser/storage helpers rather than this module. No real archive maintenance occurred. Root can archive the task and report.
