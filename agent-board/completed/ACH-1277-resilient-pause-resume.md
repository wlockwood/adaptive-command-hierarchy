# ACH-1277: Add explicit pause/resume to resilient campaigns

Status: DONE. Owner: Claude board_1277.

## Root review, November 18

Accepted and integrated in the live scheduler, guardian, launcher and operator guide for future frozen packages. A regression with a disposable Windows Job Object reproduced a resume at the cutoff; terminal/resource handling now runs before controls and explicit state is published immediately. All 155 focused resilient and report tests passed. Existing frozen packages and processes were preserved; the POSIX path and full training remain untested.

Taken over 2026-11-16 at the user's direction to work all tasks regardless of owner; the page already records the previous claim as released and the draft as reusable.

Claim released 2026-11-13 04:4x: the board_1277 sub-agent was stopped by the user
before delivery. Left behind, unreviewed and untested: `tools/resilient_training_pause.py`
(~27 KB draft, no tests, no report, no patch) and scratch `runs/ach-1277/`
(baseline hashes, `orig/`, `stage/`). `resilient_training*.py` hashes verified
unchanged (fbee0ec4, 36508172, 9413d503, f7d37f79). A new owner may reuse or discard the draft.

Previous claim (new files only, patch-delivery): `tools/resilient_training_pause.py`,
`tools/test_resilient_training_pause.py`, `agent-board/ACH-1277-report.md`,
`agent-board/ACH-1277-pause-resume.patch`, scratch work under `runs/ach-1277/`.
`resilient_training*.py` are NOT edited in place: ACH-1278/ACH-1279 patches in
REVIEW are pinned to the current `resilient_training.py` sha256, so changes are
supplied as a patch generated from a scratch copy. No Cargo, native, training.

Delivered 2026-11-17 (see [report](ACH-1277-report.md)): `tools/resilient_training_pause.py` (controller, fsynced
ledger, `TreeSuspension`, operator CLI), `tools/test_resilient_training_pause.py` (33 tests) and
[ACH-1277-pause-resume.patch](ACH-1277-pause-resume.patch), which edits `resilient_training_scheduler.py`,
`resilient_training.py`, `resilient_training_guardian.py` and `docs/UNATTENDED-TRAINING.md`. The patch is NOT
applied. Baseline hashes recorded above are stale: `resilient_training.py` is now `7f72aafa0f14...` (ACH-1278
hook included, CRLF) and `resilient_training_scheduler.py` `4130e74827cb...`; the patch is pinned to the
current hashes (header and `runs/ach-1277/work/base-hashes.txt`). Coordinator re-ran: `git -c core.autocrlf=false
apply --check -p1` on the patch passes on the live tree; the patch applied to a scratch tree via
`runs/ach-1277/work/build_tree.py` gives 33 tests OK (about 26 s, real disposable Python workers, no stray
processes afterwards); on the unpatched live tree the test file gives OK with 23 skipped (10 ledger/request and
real `TreeSuspension` tests run). The worker also reports 12 of 12 mutants killed (not re-run). Design: pause
suspends every member of each attempt's own Job Object via `NtSuspendProcess` after proving PID membership;
scheduler, heartbeat and guardian keep running and launches are blocked while paused; pause time is added back to
`started`/`last_progress` so stall age is kept, and absolute cutoffs and spent charges are unchanged; cutoff,
stop, pause fault and interruption terminate the job without resuming; the scheduler's own PID is never
suspended; a replacement scheduler boots paused from the ledger and needs a fresh resume; the CLI refuses any
campaign without `pause-state.json`, so a frozen campaign cannot be controlled. NOT run: the other resilient
test files (`test_resilient_training_scheduler`, `_guardian`, `_process`, `_state`, `test_resilient_recovery_matrix`,
`test_resilient_training`, `test_watch_resilient_training`, `test_report_output`), which need named-filter runs
after the patch is applied because the scheduler now writes `pause-state.json`, `pause-ledger.jsonl` and extra
`status.json`/heartbeat keys. Limits: only the Windows Job Object path is tested (POSIX SIGSTOP/SIGCONT is written
but untested); `guardian.guard()` was run only with a stub scheduler; `watch_resilient_training.py` and
`analyze_resilient_training.py` do not yet read the pause fields; the ACH-1279 `prepare-profile` hook patch is
not in the live file (GNU `patch -p1 --dry-run` accepts it on both live and patched files, `git apply` refuses
it even on the unmodified file). Next action: Root applies the patch in a declared window, runs the named
resilient test files above, and decides on the watcher/analyzer follow-up.

Next action: trace the guardian/scheduler ownership tree and implement durable
session-scoped controls with disposable workers; announce shared source claims.

Blocking dependency: none. Follow the [wave boundaries](../ready-work-2026-11-12.md).

The fixed supervisor has [live controls](../../tools/overnight_training_control.py),
but [resilient training](../../tools/resilient_training.py) has no equivalent
operator pause/resume command. Own the resilient control implementation and
focused tests; coordinate changes to `resilient_training.py`,
`resilient_training_scheduler.py`, `resilient_training_guardian.py` and the
owned-process helper. Other tickets must supply patches rather than edit these
entry points during this claim.

Pause all owned native attempts and prevent new launches. Keep control/guardian
responsiveness and distinguish explicit pause from a hung scheduler. Exclude
explicit pause from progress leases/awake allowances without resetting prior
stall age; absolute cutoffs and spent budgets remain unchanged. Resume only
the same owned handles/session. Stop and interruption must work while paused.

Acceptance: real disposable-worker tests cover several training/final workers,
queued jobs, stale requests, setup failure, guardian recovery, absolute cutoff,
and cancellation without briefly resuming computation. Unrelated processes stay
untouched. Update future-package freezing/dependency hooks and operator docs.
Do not retrofit or send controls to an actual frozen campaign.
