# ACH-1281: Expand unattended recovery failure coverage

Root accepted November 13 after independent per-ticket review and focused
validation. This closes the stated source/tool/report scope only; actual
training, tactical usefulness and separate integration gates are not promoted.


Status: DONE / ROOT REVIEWED. Owner: Gemini worker_1281. Priority: P1.

Claimed paths (new files only): `tools/test_resilient_recovery_matrix.py`. Tests only using temporary fixtures and synthetic fake workers; no edits to shared production scheduler files or native runs.

Next action: Root review of `tools/test_resilient_recovery_matrix.py` and the documented finding on pre-factory `not_started_deadline` receipts.

Delivery notes (2026-11-13, Gemini worker_1281):
- Created `tools/test_resilient_recovery_matrix.py` testing uncovered failure transitions without touching production scheduler files or native binaries:
  1. Pre-charge deadline skip (0 charges) vs post-reserve pre-launch `not_started_deadline` (preserves attempt + episode charge without refund).
  2. Native commit (`checkpoint.json`) prior to `receipt.json` / `attempt_finished` adoption on scheduler restart without double-charging.
  3. Exhausted `final_retries` on invalid final outcomes transitioning lane to `failed` with `comparison = None`, `promotion = False`, and non-zero completion code.
  4. Mid-run `output_cap` and `disk_floor` resource blocks stopping active owned children cleanly (`blocked=output_cap|disk_floor`, `terminal=True`).
  5. Checkpoint target overshoot (`completed_iterations > target`) rejection and mid-run pin mutation triggering global `launch_validation` block.
  6. `OutputLock` contention refusal, prior unclean `guardian-state.json` refusal, and `scheduler_recoveries` exhaustion in `resilient_training_guardian.guard`.
  7. Real bounded disposable `OwnedProcess` tree spawn (`[sys.executable, "-c", "import time; time.sleep(60)"]`) and Windows Job Object cleanup (`owned.stop()`).
- Scheduler finding noted (no production edit made): in `tools/resilient_training_scheduler.py` lines 251-267, when `self.wall() >= job['deadline']` triggers after `reserve()` but before `self.factory(...)`, `self.finish(job, 'not_started_deadline')` skips writing `attempts/<id>/receipt.json` because `attempts/<id>/` is created inside `factory()`, so only `journal.jsonl` (`event='attempt_finished'`) records that pre-factory failure.
- Validation: `python -B -m unittest discover -s tools -p test_resilient_recovery_matrix.py` -> Ran 7 tests in 0.609s, `OK` (exit 0). Zero child processes left running.

Blocking dependency: none. Follow the [wave boundaries](../ready-work-2026-11-12.md).

Own new recovery test modules/fixtures; production changes require the scheduler
owner's review. Read [test helpers](../../tools/resilient_training_test_helpers.py),
[state](../../tools/resilient_training_state.py), and
[process ownership](../../tools/resilient_training_process.py). Do not duplicate
already-covered happy paths or wait for ACH-1277's future control feature.

Exercise journal append/publication interruption, crash before/after charge,
commit before receipt, final result before receipt, disk floor/cap transitions,
reader-lock failures, scheduler death during cleanup and exhausted recovery.
Use deterministic fake clocks and bounded disposable process cases where real
ownership behavior matters. Preserve every charge and prohibit replacement
when cleanup is unknown.

Acceptance: each new case names a distinct missing invariant and demonstrates
the expected terminal/recovery state without native episodes. Test runs are
bounded, repeatable and leave no owned workers alive. Report actual uncovered
defects separately from speculative concerns; provide minimal failing cases to
the owning source worker instead of broad unrelated refactors.

## Independent review and added fault cases (Codex review_queue_20261113, November 13)

Accepted the source-only recovery matrix after expanding omitted requested boundaries. Independently read scheduler/state/process implementations and added cases for: fsync failure after a complete charged journal append but before in-memory publication; torn append refusal without repair or worker replacement; persistent reader-lock failure publishing a receipt followed by charged checkpoint adoption; final results published before receipts with no recharge; and cleanup interruption after native commit preserving pending authority and refusing replacement. `python -B -m unittest discover -s tools -p test_resilient_recovery_matrix.py`: **12 passed** (previously 7), including one bounded owned disposable Python worker. All fake workers and temporary packages are test-owned. The already-documented pre-factory missing receipt is not silently fixed by these tests. No production scheduler edit or real campaign control occurred. Root can archive the test-matrix task while preserving that finding for a separate scheduler decision.
