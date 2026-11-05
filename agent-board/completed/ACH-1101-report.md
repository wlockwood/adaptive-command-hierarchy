# ACH-1101 report: training telemetry repair and audited recovery (Claude, 2026-10-25)

Root update: the reviewed recovery was executed successfully under existing session authorization after an additional diagnostic-log regression fix. Batch14 committed, with15 total batches and batch15 active; original 07:00Pacific cutoff is preserved. The delivery-time description and old token below are historical. Current details are in the linked task.

Prepared for review. **Nothing was executed against the campaign: no restart, no recovery, no Cargo, no native or training run, and no edit to the frozen campaign's scripts, executable, plan, state or receipts.** All reads of `runs/parallel-continuation-2026-10-25` were read-only. One disclosed slip: loading the frozen controller module for a compatibility check wrote a Python bytecode file, `frozen/scripts/__pycache__/run-procedural-training.cpython-310.pyc` (16:39 PDT), into the frozen directory. It is not in the hash bindings; I deleted exactly that file (the other three cached files predate my work, at 12:24) and made the driver set `sys.dont_write_bytecode` with a test that loading writes nothing.

## 1. Evidence re-verified (read-only)

`recover-procedural-training.py --preflight` on the real campaign passes all 12 checks, and a before/after snapshot of all 4,094 campaign files (size and mtime) is identical:

| Check | Result |
| --- | --- |
| plan binding | `plan.json` hash equals `state.plan_sha256` |
| frozen files | all 10 frozen file bindings verified |
| frozen controller | the frozen `run-procedural-training.py` matches its recorded hash |
| state shape | stage `stopped`, stop reason `controller_or_input_error`, `next_batch` 14 = 14 committed = pending index 14 |
| lineage | batch indices 0 to 13 contiguous, each checkpoint present; batch 13's actor hash `01c9a607...` and optimizer steps 38,498 (actor) and 38,500 (critic) match their record; pending `source_run` is batch 13's `learning-000` |
| pending bindings | all 261 batch-14 input bindings verified |
| failed attempt | `job-000` receipt is `controller_error`, `controller_interrupted` false, exit code 1, deadline not reached; start record has PID 76160 and creation FILETIME 134374355018645498 |
| attempt isolation | `learning-000` does not exist; no `learning-001`, `job-001` or evidence directory |
| child gone | PID 76160 is not running |
| trainer images | no process of the frozen `ach-train.exe` image is running (enumerated by image path) |
| deadline | cutoff `2026-10-26T07:00:00-07:00` unchanged and in the future (about 14 h at review time) |
| limits | free disk 17.9 GB (floor 10 GiB); artifact bytes 285 MB (ceiling 12 GiB) |

## 2. Repair of the optional-telemetry path (unfrozen source, for new campaigns)

- **New `tools/procedural_telemetry.py`:** `read_optional` retries permission errors and partial JSON up to 20 times at 50 ms (the same budget `persist` uses) and returns either data, absence, or an error marker with exception type, errno, winerror, **filename**, attempts and traceback; other OS errors are reported at once. `ActivityView` keeps the last good snapshot and marks it `stale` with `last_good_utc` and the error; it never invents data. `safe_persist` converts only `OSError` into a marker. `TelemetryLog` counts failures by kind with bounded, trimmed samples.
- **Edited `tools/run-procedural-training.py` (additive):** `Campaign.status` uses the helpers for the optional `activity.json` and checkpoint counters and tolerates a failed `status.json` write; status shows a `telemetry` block (counts and samples) and marks stale activity on the console. `run_owned` catches only `Exception` from the poll callback (counted, five samples) so a failing diagnostic cannot terminate a healthy child; the final receipt gains `telemetry_errors`. `KeyboardInterrupt` still stops the child. A genuine `controller_error` receipt now also carries `error_context` (filename, traceback) and `state['error_context']` records the traceback of an authoritative failure. The new helper is added to the frozen-script list for future campaigns. **Unchanged:** `recover()` and its refusal of this receipt, strict `state.json` persistence, strict `finish()` and checkpoint/binding checks, every other behavior.
- **Tests:** 19 new (`tools/test_procedural_telemetry.py`): transient and exhausted reads, stale markers, bounded logs, a live owned child survives callback failures, a genuine child failure and a `KeyboardInterrupt` are still failures, authoritative persistence stays strict, receipts carry filename and traceback. The existing `test_procedural_training.py` (29) and `test_procedural_cli.py` (1) still pass untouched.

## 3. Why recovery needs a separate driver

`Campaign.__init__` refuses to run any controller whose hash differs from the frozen copy, and the plan hash is bound in `state.json`, so the repaired controller cannot be dropped in, and the frozen `recover()` correctly refuses this receipt (a `controller_error` with `controller_interrupted: false`; `test_genuine_failure_stays_failed_even_with_a_complete_checkpoint` pins that). I did not relabel the receipt and did not weaken the guard.

`tools/recover-procedural-training.py` (new) does two separate things:

1. **`--preflight`** (read-only) runs the 12 checks above and prints a report. When every check passes it prints an **acknowledgment token**, a 24-hex digest of the exact evidence reviewed: plan, state, receipt and start-record hashes, PID and creation identity, cutoff, batch seed and source run, batch-13 actor hash and steps, the pending-bindings digest, activity-file hash, and the hashes of this driver, the telemetry helper and the controller helpers it imports.
2. **`--recover --acknowledge TOKEN`** repeats the checks, refuses unless the token matches, loads the **frozen controller unchanged** (hash-verified), acquires the campaign's controller lock (refusing if another controller owns it), repeats the preflight under the lock, then:
   - creates `batches/batch-000014/attempt-000-evidence/` (exclusive; refuses if present) with byte-verified copies of `final-process.json`, `start-process.json`, `prelaunch.json`, `activity.json`, `status.json`, the pre-recovery `state.json` and a `manifest.json` of hashes. The original `job-000` files are left in place and not edited.
   - appends one `state.recoveries` entry: kind `audited_controller_error_recovery`, the full original receipt and its hash, the prior `error`, the process check, the acknowledgment, the evidence directory, the hashes of the driver, helper and frozen controller, the list of behavior changes, and the patched symbols (`Campaign.status`, `run_owned`).
   - moves the pending batch to attempt 1: `run` becomes `learning-001`, `job` becomes `None`, stage `ready`, stop reason cleared, and **everything else is kept**: index 14, seed 17695244989873533330, prepared inputs and their 261 bindings, config, source checkpoint (batch 13), target iterations. The frozen loop then sees no checkpoint, starts `--gradient-config ... --out learning-001 --gradient-fork <batch 13 run>`, and numbers its job `job-001`. The 14-batch lineage, batch 13's actor/critic/Adam state, the plan (including 32 workers, `longest_estimated_work_first_v1`, `dev_train_first_rollout_v1`, diagnostics) and the **07:00 PDT cutoff are untouched**.
   - continues the frozen `Campaign.run()` using a subclass whose only change is a tolerant `status` (the repaired logic, using the frozen module's own `persist`), plus a `run_owned` wrapper that logs callback failures to `job-001/telemetry-errors.jsonl` and writes `error-context.json` on a genuine failure. Activity files older than the current attempt's launch are not reported as live.
- **Tests:** 25 new in `tools/test_recover_procedural_training.py`, on a synthetic campaign built with the real `prepare()` and put into the incident's state: healthy pass; preflight is read-only; token stable and sensitive to any bound evidence; a live or unknown child, an inaccessible process query, a running trainer image and a failed process enumeration all refuse, while a reused PID does not; changed frozen file, plan, pending binding or frozen controller refuse; passed or mismatched cutoff refuses; interrupted receipt, other-exit receipt, missing receipt, wrong stage, other stop reason or no pending refuse; an existing checkpoint, later attempt, later job or prior evidence directory refuse as ambiguous lineage; broken lineage (hash, source run, indices, optimizer steps) refuses; wrong, empty or stale token refuse without any change; the lock is held during mutation and a held lock blocks recovery; the failed attempt, plan and frozen files are byte-identical afterwards; the same incident cannot be recovered twice; the driver loads the unmodified frozen controller and writes no bytecode. Mutating the code so the token, process identity, attempt, or state transition is skipped each fails the covering test.

## 4. For approval only: exact commands and expected receipts

Not executed. The token is bound to the current bytes of the three tools and the campaign state; **any further edit to them invalidates it**, so re-run the preflight after review.

```
python -B tools/recover-procedural-training.py --root runs/parallel-continuation-2026-10-25 --preflight --expect-stop-at 2026-10-26T07:00:00-07:00
python -B tools/recover-procedural-training.py --root runs/parallel-continuation-2026-10-25 --recover --acknowledge 951382a67a6bde993a2f0cb3 --expect-stop-at 2026-10-26T07:00:00-07:00
```

Token at review time: `951382a67a6bde993a2f0cb3` (driver `6a498d2b...`, telemetry helper `9d22a5ef...`, controller helpers `9d8ce941...`). Run in PowerShell and leave the terminal open, as for the original launch.

Expected after `--recover` starts: exit code from the frozen loop; `state.json` with `recoveries` of length 1 (receipt hash `37e9b4fa...`), `pending.attempt` 1, `pending.run` `...batch-000014\learning-001`, `completed` still 14 until batch 14 commits; `batches/batch-000014/attempt-000-evidence/` with 7 files; new `job-001/{prelaunch,start-process}.json` (new PID, `image_matches` true) and, when the trainer exits, `final-process.json` with status `exited` and code 0; `status.json` with `recovered_controller: true` and a `telemetry` block only if optional reads failed. At about 6.8 minutes per batch observed over batches 0 to 13 (range 4.7 to 9.8), the roughly 14 hours to the cutoff allow on the order of 100 further batches if throughput holds; this is an estimate, not a promise. Any failure stays on record and is not retried automatically.

## 5. Limits

- The root cause of the original `PermissionError` is still an **inference**: the old receipt kept only `repr(error)`. The most likely site is the unretried `activity.json` read in `Campaign.status`, and the repair removes that and the other optional-I/O sites; the new context fields will identify any recurrence precisely. If the cause was something else, the repaired path would still record filename and traceback instead of killing the child silently.
- The recovered run uses the frozen controller's `run_owned`, wrapped; it does not gain the receipt-level `error_context` that new campaigns get (the wrapper writes `error-context.json` beside the receipt instead). This is disclosed in the recovery record as changed operational behavior.
- A retry of batch 14 reproduces its seed and inputs, but multi-worker scheduling is not guaranteed bit-identical to the failed attempt; that attempt left no checkpoint, so nothing is lost or overwritten.
- The process-image scan covers processes this user can query; inaccessible processes cannot be the user's own trainer, but a different-user process would not be seen.
- Windows only (owned job object, process identity). The synthetic-campaign tests run on this machine; the real campaign was only preflighted.
