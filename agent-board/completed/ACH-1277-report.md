# ACH-1277 report: explicit pause/resume/stop for resilient campaigns

Claude board_1277 (second owner), 2026-11-17. Delivery is **patch + new files**; nothing under
`tools/resilient_training*.py` (other than the new `resilient_training_pause.py`) or `docs/` was edited in place.
No Cargo, native run, training, stage, commit or push. No real or frozen campaign was contacted.

## Files

| Path | Role | sha256 |
| --- | --- | --- |
| `tools/resilient_training_pause.py` | NEW. Controller, ledger, `TreeSuspension`, operator CLI | `7c98d0f2c4fe93d98446f8da3e09d5a0be682f07839a80ce339cb14ee3eca160` |
| `tools/test_resilient_training_pause.py` | NEW. 33 tests, real disposable workers | `98154f5b58b978333ec88388edc72cf7a363f37f58acf889aa4df9ebd1fd7e66` |
| `agent-board/ACH-1277-pause-resume.patch` | Integration into scheduler, guardian, CLI/freeze list, operator docs | `f1a0d2c757c98fb887e5335dcdacf4678c2d3dcd91a0b1017bb8572dcc03ec79` |
| `runs/ach-1277/work/` (scratch; `runs` is a junction to `E:\ach\runs`) | `a/` pristine copies, `b/` edited, `make_b.py`, `build_tree.py`, `mutate.py`, `base-hashes.txt` | |

The earlier ~27 KB draft was reviewed and mostly kept; changes: dropped untested `adopt`/`on_account`, added a
sticky `stop` in the ledger, `write_request` split from the waiting wrapper, a refusal to ever suspend the scheduler's
own PID, `terminated_while_suspended` ledger rows, and the controller now takes the scheduler's wall clock for request TTL.

## Baseline hashes: they DO NOT match the task page

The page says `resilient_training.py` fbee0ec4 and `resilient_training_scheduler.py` 36508172 were unchanged. They are not
any more. Current live (and the base the patch was generated against, in `runs/ach-1277/work/base-hashes.txt`):

- `resilient_training.py` 7f72aafa0f14... (ACH-1278 resource-claim hook is now integrated; file is CRLF)
- `resilient_training_scheduler.py` 4130e74827cb... (headroom `max_dev_score_drop`, slot-limited reserve candidates)
- `resilient_training_guardian.py` 9413d50347bb... and `..._process.py` f7d37f79e502... unchanged
- `docs/UNATTENDED-TRAINING.md` c7e729b04ddb... unchanged

The patch is pinned to those hashes. `git -c core.autocrlf=false apply --check -p1 agent-board/ACH-1277-pause-resume.patch`
from the repo root: **OK** (re-run just before the final hand-off; live hashes had not moved). The ACH-1279 `prepare-profile`
hook (`completed/ACH-1279-cli-hook.patch`) is not applied in the live file; GNU `patch -p1 --dry-run` accepts it on both the
live file and the ACH-1277-patched file (offset only). `git apply` refuses it even on the unmodified live file (pre-existing).

## Design (see the module docstring)

- Operator commands (`resilient_training.py pause|resume|stop|pause-status --root`) write one atomic
  `pause-request.json` naming the live scheduler `session`; they never open or signal a process, and refuse a campaign
  without `pause-state.json` (so any package prepared before this change, including the frozen one, cannot be controlled).
- The scheduler answers in `pause-state.json` and appends every decision to fsynced `pause-ledger.jsonl`.
  Requests are rejected and recorded for wrong session, expiry (120 s), future timestamp, bad action/format, replayed id,
  or a resume naming another `pause_id`.
- Pause suspends, with `NtSuspendProcess`, every member of each attempt's own Job Object (re-enumerated until a pass finds
  nothing new; each PID is proven `IsProcessInJob` before use; handles kept so resume pairs exactly with suspend). Only
  handles the scheduler already owns are used. POSIX SIGSTOP/SIGCONT of the wrapper's session is written but **untested**.
- While paused: no training or final launch (call-site gates plus a defensive gate in `charge_and_launch`), watches are not
  polled, the scheduler loop/heartbeat/journal keep running (`control_state: paused` in heartbeat and `status.json`).
  A hung scheduler still lets its loop lease lapse; the guardian event now records `last_heartbeat_control_state`.
- `WorkWatch.set_paused/account_pause` shift `started` and `last_progress` forward by the paused time: stall age before the
  pause is preserved, never reset; awake allowance excludes the pause. Wall-clock cutoffs, attempt/episode charges and
  `controls` are untouched (`deadlines_extended: false` in state and ledger).
- Cancellation (`stop` -> `block('operator_stop')`, job/training/final cutoff, `pause_fault`, `run()` finally/KeyboardInterrupt)
  goes through `Scheduler.cancel`, which calls `owned.stop()` (TerminateJobObject) and only then releases handles.
  Nothing is resumed first; the ledger records `terminated_while_suspended ... resumed_compute: false`.
- A replacement scheduler (after guardian recovery) boots paused from the ledger (fail closed; a torn ledger counts as paused;
  an accepted stop is also sticky), gets a new session and `pause_id`, and needs a fresh resume. Old attempts were killed with
  the old tree and are recovered as `scheduler_interrupted`.
- Any suspend/resume uncertainty (`PauseFault`) blocks the campaign and terminates the trees, never leaves a half-suspended tree.

Patch content (4 files): `resilient_training_scheduler.py` (WorkWatch, `Scheduler.pause/cancel`, `tick`->`_tick` wrapper,
gates, summary/heartbeat fields, block/run teardown), `resilient_training.py` (import, `SCRIPTS` freeze entry, parsers,
dispatch before `check()`), `resilient_training_guardian.py` (one event field), `docs/UNATTENDED-TRAINING.md` (new
"Pause, resume and stop" section). `resilient_training_pause.py` is also reached by the frozen-closure walk through the import.

## Tests (real disposable workers)

Workers are plain Python children started through the real `OwnedProcess` (wrapper + Job Object); a tree mode adds a
grandchild. "Compute" is a byte appended to `spin.bin` about every 10 ms, so a frozen file proves a frozen tree. The scheduler
runs on a fake clock while real processes run, so stall/awake/cutoff timing is deterministic. Unrelated "bystander" processes
spawned by the test must keep computing through everything. Cleanup asserts every spawned PID is dead.

Coverage: several training workers + queued reserve lane; several final workers + queued final keys; failed final queued for
retry into free capacity while paused; stale/expired/future/replayed/wrong-session/wrong-pause-id requests; old-campaign
refusal; launch setup failure; suspension setup failure with rollback; unrecoverable rollback/resume failure; guardian
recovery (replacement boots paused, stale resume rejected, fresh resume works) and guardian event labelling; training and final
absolute cutoffs while paused; stop while paused; scheduler interruption while paused; both spy-checked so `resume` is never
called and `spin.bin` is byte-identical at termination; torn/sticky ledger; CLI round trip against a scheduler thread.

Mutation checks (one break at a time in a scratch tree; all KILLED): pause counted as stall, resume resets stall age, paused
attempt reaped, training launch gate removed, final launch gate removed, cutoff ignored while paused, cancel resumes first,
only wrapper suspended, session not checked, torn ledger boots running, stop not enforced, stop request ignored. Two
launch-gate mutants first survived because the defensive gate hid the partial side effects; tests for those were added.

## Commands and results

- Patched scratch tree (`runs/ach-1277/work/run/tools`, live `tools/*.py` copied + patch applied via `git apply`):
  `python -B test_resilient_training_pause.py` -> `Ran 33 tests ... OK` (26 s), three consecutive runs OK.
- Live tree (patch NOT applied): `python -B tools/test_resilient_training_pause.py -v` -> `Ran 33 tests ... OK (skipped=23)`;
  the 10 that run are the ledger/request and real `TreeSuspension` tests. After the patch is applied all 33 run.
- Mutation run: `python -B runs/ach-1277/work/mutate.py` (12 mutants, 0 survivors after the added tests).

## NOT run / limits

- Existing suites (`test_resilient_training_scheduler/_guardian/_process/_state`, `test_resilient_recovery_matrix`,
  `test_resilient_training`, `test_watch_resilient_training`, `test_report_output`) were not run, per the instruction to run only
  this file. After applying the patch, run them with named filters. The scheduler now writes `pause-state.json`/`pause-ledger.jsonl`
  and extra `status.json`/heartbeat keys; a test that lists a campaign root or compares exact keys could notice.
- `watch_resilient_training.py` and `analyze_resilient_training.py` do not yet read pause fields.
- The real `guardian.guard()` was exercised only with a stub scheduler process; no end-to-end frozen package run
  (`prepare` -> `run` -> `pause`) was made, because that needs a native trainer. Windows Job Object path only; POSIX untested.
- Suspension is of the scheduler's native attempts only; the scheduler/guardian are never suspended. A process that
  deliberately leaves the Job Object (breakaway) would not be covered; the job has no breakaway flag set.
- Single-thread scheduler: a request lands at the start of a tick, so there is no mid-launch straddle; a long tick delays
  acknowledgement (state freshness window 15 s).
- Windows `os.replace` races with an activity reader can deny a worker's atomic write; the test workers retry it.

## Integration

1. Re-hash the four base files against `runs/ach-1277/work/base-hashes.txt`; apply `ACH-1277-pause-resume.patch` from repo root
   (`git apply -p1`); then, if wanted, the ACH-1279 hook with GNU `patch -p1`.
2. Run the existing named resilient suites plus `python -B tools/test_resilient_training_pause.py`.
3. Only packages prepared after the patch freeze `resilient_training_pause.py`; do not retrofit or send controls to a running campaign.
