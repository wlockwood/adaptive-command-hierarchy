# ACH-1101: training telemetry and audited recovery

Status: COMPLETE / VERIFIED. Root independently fixed callback diagnostic logging, passed46 recovery/telemetry tests and12 preflight checks, and executed authorized audited recovery. Batch14 attempt1 exited0 and committed;15 total batches, batch15 active, original Oct26 07:00Pacific cutoff. All frozen/failed evidence preserved. Source delivered and verified; ongoing campaign is monitored through its own status.

## Observed evidence

The frozen campaign `runs/parallel-continuation-2026-10-25` stopped with `controller_or_input_error` at `2026-10-25T21:00:43Z` after 14 committed batches (indices 0 through 13), 3,584 committed episodes and 20,230,437 committed native ticks. Batch 14 is pending.

- `batches/batch-000014/job-000/final-process.json` records `controller_error`, `controller_interrupted: false`, `actual_exit_code: 1`, `deadline_reached: false`, and `PermissionError(13, 'Permission denied')`; finish time is `21:00:43.392253Z`. Child stdout and stderr are empty.
- `start-process.json` identifies PID 76160, the expected frozen trainer image, matching actual image, and `owned_job_kill_on_controller_exit: true`. Read-only process inspection at approximately `23:21Z` found neither that PID nor any `ach-train` process. WMI command-line inspection was denied; ordinary `Get-Process` enumeration succeeded.
- Batch 14 `activity.json` was last written at `21:00:43.365049Z`, about 27 ms before the final receipt. Its fused initial phase reports 134 of 224 episodes finished, zero failed episodes and 31 active workers. These worker counts are stale telemetry, not evidence of surviving workers.
- Batch 14 has no `learning-000` directory or checkpoint. Batch 13's full checkpoint exists with feature schema `ach-platoon-features-v3`, actor optimizer step 38498 and critic optimizer step 38500.
- Read-only hashing verified all 10 frozen file bindings, the plan/state plan hash, and all 261 pending batch 14 input bindings. No campaign file, process, frozen executable or receipt was changed during diagnosis.

## Diagnosis and limits

The leading explanation is a transient Windows sharing/permission race while the controller opens optional telemetry during the trainer's atomic replacement of `activity.json`. The frozen controller's `read()` has no retry; `Campaign.status()` reads activity during `run_owned` polling. An exception from this diagnostic callback enters `run_owned`'s error handler, terminates its child, and records the observed controller error. Trainer activity writes already treat their own failures as optional.

This is an inference, not a proven file-level root cause: the recorded exception uses `repr(error)` without filename or traceback. A failed `status.json` persistence operation is another possible diagnostic I/O source; controller persistence retries permission errors about 20 times over roughly one second, whereas telemetry reads do not retry. Add enough error context to distinguish these paths in future receipts.

The frozen `recover()` deliberately refuses this receipt because it is a `controller_error` with `controller_interrupted: false`. Plain `python -B tools/run-procedural-training.py --resume runs/parallel-continuation-2026-10-25` therefore does not currently provide a supported recovery. `tools/test_procedural_training.py::test_genuine_failure_stays_failed_even_with_a_complete_checkpoint` pins that refusal. Do not relabel the receipt as an intentional interruption or delete it to bypass the guard.

## Authorized preparation scope

Implement and test a repair in unfrozen controller source, plus a concrete audited recovery design for review. Coordinate the exact source reservation with the root owner before editing shared tools. No Cargo, native training, outcome collection, campaign restart or frozen campaign mutation is authorized by this task.

1. Make optional telemetry reads tolerate bounded permission/sharing races. After retries, retain or omit stale diagnostic data with an explicit timestamp/error marker; diagnostic availability must not terminate healthy training. Distinguish authoritative checkpoint/input failures from optional telemetry failures. Cover telemetry read and status persistence failure paths, and record useful exception filename/traceback context.
2. Design an explicit recovery acknowledgment/preflight that preserves the original error receipt, verifies the recorded child is gone using PID plus creation identity, validates all frozen and pending bindings, and retains the full 14-batch lineage and batch 13 actor/critic/optimizer state.
3. Because batch 14 has no committed checkpoint, the proposed retry must retain its original seed, prepared inputs and source checkpoint, use new attempt artifacts such as `learning-001` and `job-001`, and preserve the original failed attempt. Keep the October 26, 2026 **07:00 Pacific** absolute cutoff and original performance controls. The recovery controller's changed operational behavior needs its own provenance; do not imply the original frozen controller was unchanged in behavior.
4. Present exact recovery commands and expected receipts for approval only after tests and preflight design are reviewable. Do not execute them under this task's READY authorization.

## Acceptance and prohibited actions

Tests must show optional transient and exhausted telemetry failures do not kill a live owned child, genuine trainer/input/checkpoint failures remain failures, stale diagnostics are marked, and recovery refuses a live/unknown prior child, changed bindings, changed deadline or ambiguous checkpoint lineage. Keep existing refusal semantics unless the explicit audited recovery path is selected and authorized.

Do not restart the campaign, edit its frozen scripts/executable/plan or state, extend its cutoff, reset optimizer/critic state, overwrite failed attempt artifacts, relabel/delete original records, or collect new training/native outcomes. Preserve the evidence and wait for separate approval of the frozen-contract recovery procedure.

Source pointers: `tools/run-procedural-training.py` (`read`, `persist`, `Campaign.status`, `run_owned`, `Campaign.recover`); `tools/test_procedural_training.py`; trainer optional activity writer in `crates/ach-train/src/gradient_training.rs` and atomic write helper in `crates/ach-train/src/lib.rs`. The campaign executes its own hash-verified frozen copy of the controller.

## Claude source reservation and plan (2026-10-25)

Status: ACTIVE. Claimed. **Exact source ownership I am taking (announce; object here if any path conflicts):**
- NEW `tools/procedural_telemetry.py` (optional-telemetry helpers), NEW `tools/recover-procedural-training.py` (read-only preflight plus an audited recovery driver), NEW `tools/test_procedural_telemetry.py`, NEW `tools/test_recover_procedural_training.py`.
- EDIT (one existing shared file, additive only) `tools/run-procedural-training.py`: tolerant optional telemetry in `Campaign.status`, a guarded `on_poll`, richer error context in receipts and `state['error_context']`, and `procedural_telemetry.py` added to the frozen-script list for FUTURE campaigns. `recover()` refusal semantics are unchanged. `tools/test_procedural_training.py` is not edited; I only run it.
- I will not touch `runs/parallel-continuation-2026-10-25`, its frozen scripts, executable, plan, state or receipts. Reads of that directory are read-only (hash, JSON, and process-state queries). No Cargo, native, training, restart.

**Design decision (why a separate driver):** the campaign refuses to run any controller whose hash differs from its frozen copy (`Campaign.__init__` compares `sha_file(__file__)` with the plan), and the plan hash is bound in `state.json`, so a repaired controller cannot simply be dropped in. The recovery driver therefore loads the **frozen** controller module unchanged, subclasses its `Campaign` (tolerant `status`; no change to the training loop) and records its own provenance in the state's `recoveries` entry. The same tolerant helpers are used by the repaired unfrozen controller for new campaigns.

## Claude delivery (2026-10-25)

Report: [ACH-1101-report.md](ACH-1101-report.md). New: `tools/procedural_telemetry.py`, `tools/recover-procedural-training.py`, `tools/test_procedural_telemetry.py` (19), `tools/test_recover_procedural_training.py` (25). Edited (additive): `tools/run-procedural-training.py`. Existing controller tests (29 plus 1 CLI) pass unchanged. Read-only preflight of the real campaign: all 12 checks pass, 4,094 files unchanged; acknowledgment token `951382a67a6bde993a2f0cb3`, valid only for the current bytes of the three tools and the campaign state. Exact approval commands and expected receipts are in section 4 of the report. One disclosed side effect, removed: a bytecode file written into the frozen scripts directory by a compatibility check (details in the report). No restart, recovery, Cargo or native action was taken.

## Root review and authorized recovery (2026-10-25)

Root independently verified the recovery under the user's existing instructions to keep training running and preserve this campaign. The earlier separate-approval wording was an agent precaution; the session already authorizes continuing the original run. Recovery preserves frozen v7 trainer, all14commits, full actor/critic/optimizer state, batch14seed/input bindings and October26 07:00Pacific cutoff. Root reviewed the transition and added independent review. That review caught unguarded error-log writes in the legacy callback wrapper; a meaningful failing test was observed before the scoped fix. All recovery/telemetry tests now pass (receipt runs/ach-1097/recovery-tests-green.log), and fresh12-check read-only preflight passes after that fix (recovery-preflight.json). Root is launching the audited recovery now. Original failed receipts and bound inputs remain unchanged.

Known nonblocking diagnostic limitation: last-good telemetry caches can temporarily carry prior-batch counters while new optional files are absent; authoritative completed state and checkpoints are separate. Root reports committed counts from state, not those stale diagnostic counters.

## Root acceptance

Root independently fixed callback diagnostic logging, passed46 recovery/telemetry tests and12 preflight checks, and executed authorized audited recovery. Batch14 attempt1 exited0 and committed;15 total batches, batch15 active, original Oct26 07:00Pacific cutoff. All frozen/failed evidence preserved. Source delivered and verified; ongoing campaign is monitored through its own status.
