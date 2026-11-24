# Unattended training recovery

Date: 2026-11-11. Status: approved by user (Go), 2026-11-12; implemented and fault-tested.

## Intent and agreed scope

Prepare useful platoon PPO training for tonight and a later three-day absence.
Recover from trainer/controller process failures and hangs without losing
committed learning or leaving available training time idle after one lane fails.
The user selected checkpoint recovery plus reserve lanes. Automatic relaunch
after Windows reboot or power loss is explicitly outside this request.

This work prepares and verifies the workflow. It does not start tonight's long
run: its actual start time, end time and finite campaign contract are set at
launch. Small bounded verification runs are part of implementing readiness.

## Current evidence

- `tools/overnight_fixed_training.py` has awake-time stall detection, scoped
  Windows sleep prevention, absolute wall deadlines, output/free-space limits,
  process ownership, a precharged ledger, and paired held-out evaluation.
- It deliberately rejects any attempted run with an existing ledger. Its
  continuation error path returns before final evaluation. Those safeguards
  are appropriate to its original contract but do not provide recovery.
- `gradient_training::resume_run` preserves actor, critic, Adam states and RNG,
  checks input/build identity, and reconciles trailing uncommitted history and
  actor archives. Checkpoints are written after each completed update.
- Rust `ach-train::atomic_write` publishes through a temporary and rename but
  lacks the Python publisher's bounded Windows sharing-error retry.
- The current 14 fixed-controller and 13 runtime-control Python tests pass.
  They do not prove unattended crash recovery or three-day operation.
- Historical November 10 failures and spent budgets remain closed evidence.
  A newer mini-run has a completed receipt, but that is not recovery proof.

## Approaches

1. Restart the existing attempted controller unchanged. Rejected: it refuses
   prior ledgers, has no retry allowance, and can skip final evaluation.
2. Add checkpoint recovery alone. Viable and smaller, but a deterministic
   failure can exhaust retries and leave the rest of the window unused.
3. Add checkpoint recovery and prospectively prepared independent reserve
   lanes. **Selected by the user.** More scheduling and accounting work, but a
   repeat failure has a useful fallback without editing samples or old runs.

Build on the current fixed PPO recipe and native resume implementation. Do
not switch to the older hybrid/procedural learning recipe merely to reuse its
launcher. Reuse small proven ownership, clock, retry and telemetry helpers.

## Components and ownership

Introduce a new, frozen, versioned resilient campaign controller and CLI with
read-only `check`, new-output `prepare`, and pinned-contract `run` operations.
Legacy fixed campaigns retain their behavior and frozen bytes. Prefer separate
Python modules/tests to reduce overlap in this dirty shared checkout; any
shared Rust publication repair is narrow and independently tested.

A lightweight guardian owns a scheduler subprocess through a Windows Job
Object. The scheduler owns its trainers, commits campaign transitions and
publishes a heartbeat independently of native work. Each heartbeat includes
the scheduler loop's last completed poll/transition sequence and awake-time
lease. Only the scheduler loop may advance that sequence or renew its lease;
a separate publisher must not renew it simply because its own thread is alive.
Blocking operations have bounded leases. The guardian detects a scheduler exit
or expired loop lease even if heartbeat files keep changing, stops and joins
the exact owned process tree,
and restarts that scheduler against durable state with bounded backoff. Never
start a replacement while the prior child tree is alive or its cleanup is
unknown. Guardian death/explicit user termination ends its owned tree; automatic
relaunch of the guardian is outside the process-recovery boundary.

The scheduler owns bounded concurrent lanes. A lane has its own frozen inputs,
optimizer, activity file, attempt directories, progress, ledger and evaluation.
No mutable publication temporary is shared between lane threads/processes.
All executable, helper, native source and input identities are frozen and
verified before work starts and before recovery. An exclusive campaign lock
prevents two schedulers from recovering the same output.

## Lane state and recovery rules

Persist explicit states: prepared, startup, first-update validation, training,
recovering, training-stopped, final-evaluation, completed, failed or blocked.
Every transition and native attempt has an immutable identity and durable
receipt. Reconstruct pending work from state plus the append-only ledger.

- Resume from the latest validated committed checkpoint, with its actor,
  critic, optimizer, RNG and input identity intact. Target remaining updates,
  not another copy of the original iteration count. Recognize an already
  committed target after a crash instead of rerunning it.
- Preserve initial-state evidence and verify the first-update learning gate
  even if a crash occurs during that phase. Never treat a restarted optimizer
  or changed actor lineage as exact continuation.
- If startup dies before a resumable checkpoint, retain that directory and
  charge the failed startup; a bounded fresh attempt uses a new directory.
- Retry process failures or hangs with bounded backoff. My proposed defaults
  are two recovery attempts without a newly committed update and a finite
  campaign-wide retry allowance. Commit progress resets the consecutive
  failure count, but cannot reset the campaign-wide allowance.
- A repeat failure at the same committed update, invalid checkpoint, exhausted
  retry allowance or failed learning gate retires that lane. Preserve its
  negative evidence and move the slot to the next prepared reserve.
- Reserve lanes have independent predefined seeds and panels, the same task
  distribution and initial approved warm-start actor, and fresh optimizer
  state. They are independent studies, not a claimed continuation of a failed
  lane. Do not silently drop a problematic case, shorten its horizon, alter
  reward or reset learning state under the same identity.
- Normal iteration-cap completion or the existing identical-actor stop also
  frees capacity for an unused reserve while meaningful training time remains.
  Do not use held-out final results to decide which reserve starts.

Predeclare the lane count, active slots, seeds, panel sizes, update targets,
worker allocation, recovery limits and aggregate resource bounds. My initial
default is two active slots and four reserves, with total workers constrained
to the selected machine budget. Exact dimensions remain a preparation choice;
they must be printed by `check` and recorded in the pinned contract.

## Liveness and bounded work

Use awake time for no-progress ages, attempt runtime caps and backoff. Keep
wall time for the absolute training and final cutoffs. Hold the existing scoped
idle-sleep request in the guardian while owned work is active; release it on
all exits. Explicit suspension must not trigger a false stall on resume.

Monitor actual completed episodes/native work and committed updates. A changing
heartbeat or phase name alone cannot prove useful training. Temporary telemetry
read errors retain the last valid counters and do not create synthetic progress.
Use both a no-progress bound and a finite per-attempt runtime bound, so endless
phase changes or tiny amounts of activity cannot defeat supervision. Separate
legitimate optimizer/startup phases from episode barriers using bounded phase
allowances. Calibrate defaults with measured canary timings; do not just raise
the existing stall threshold to hide hangs.

Scheduler heartbeat and guardian checks must remain independent of potentially
slow status reads, directory scans and native waits. Cap cleanup waits and
report unknown ownership rather than repeatedly launching duplicate work.
Keep expensive optional reporting off the scheduler's lease-renewal path; a
blocked scheduler loop must never be disguised by its reporting thread.

## Publication, checkpoint integrity and accounting

Add bounded replacement retry to Rust publication for Windows errors 5, 32 and
33, reusing the same completed temporary payload. Other errors fail promptly.
Retain atomic replacement and serialize writers; never turn an invalid or
partial checkpoint into a valid one. No need to promise power-loss durability
for this process-only scope.

Charge each native attempt durably before launch, including startup retries,
uncommitted work repeated after a crash, guardian-triggered recovery and final
evaluation attempts. No refunds. Keep committed episodes distinct from charged
episode ceilings. A fresh contract reserves extra attempts/episodes for recovery;
the original fixed contract's allowance must not be reused or silently enlarged.
A repeated partial attempt is charged for its prospectively bounded possible
work, even if observed completions were lower. Prefer bounded update chunks
to avoid reserving the whole remaining three-day run for every restart.

Ledger entries must be ordered and serialized with unique attempt IDs. On
recovery validate the chain and counters. An incomplete final append may be
preserved/quarantined only under an explicit tested recovery rule; ambiguous
charging means stop safely, never assume unused credit. Check absolute deadlines
again after blocking validation/publication and immediately before launch.

## Evaluation and terminal behavior

Reserve a declared final-evaluation window and separate attempt/episode budget
before training. A stopped continuation with a validated checkpoint and passed
learning gate can still freeze its development-selected actor and evaluate it.
Failure does not erase the checkpoint or forfeit evaluation automatically.

Keep each lane's final cases sealed from optimization and development selection.
Evaluate the frozen initial and development-selected actors on the same paired
cases. A retry, if reserved, repeats the identical failed job with the identical
policy/case/seed and preserves prior receipts; it does not select a replacement
case or retry an unfavorable valid outcome. Reuse validated completed results
after scheduler recovery, keyed by complete job and policy identity.

Do not let early lane evaluations consume all training capacity. Schedule them
within the predeclared worker limit and bounded evaluation policy, with priority
at the final cutoff. No new training starts beyond the training cutoff, and no
owned work runs past the final deadline apart from bounded cleanup.

Publish an aggregate terminal result that distinguishes completed training,
retired lanes, recovery events, final completeness and remaining uncertainty.
A scheduler's clean exit does not imply successful training. On a nonrecoverable
disk floor, output cap, changed input, exhausted budget or unknown ownership,
stop affected work explicitly. Shared storage exhaustion cannot be repaired by
starting another lane. Preserve evidence; do not delete history to force progress.

## Visibility and launch experience

Provide one preparation/check/run entry point for either an overnight duration
or 72 hours, always resulting in explicit offset-bearing cutoffs and finite
contract limits. Check is read-only and never starts a trainer. It reports
source/build identity, lane/reserve counts, workers, disk headroom, attempt and
episode ceilings, final reserve and blocking conditions.

Durable status at least once a minute shows current phase, actual active
workers, committed updates/episodes, throughput, last commit age, recovery count,
retired/reserve lanes, latest error, next action and deadline. Detailed health
reviews occur at least every thirty awake minutes and after detected suspension.
Logs and status costs are bounded across a three-day window. Retain required
checkpoints, initial states, actors, histories, ledgers and failure receipts.
Use canary throughput and artifact growth to size update targets, lane count,
output ceilings and disk reservation for the requested duration plus recovery
allowances. Preparation must identify a finite work supply or storage allowance
that is projected to run out early and require a corrected profile before
reporting it ready. Existing frozen limits are never changed to accommodate it.

## Acceptance before claiming readiness

1. Focused state-machine tests cover startup failure, trainer crash before and
   after commit, repeated failure, reserve activation, cap completion, first
   update validation, finite charging, lock exclusion and no duplicate launch.
2. Tests cover missing/stale telemetry, false heartbeat progress, scheduler
   crash/hang (including a live heartbeat publisher with a frozen scheduler
   loop), blocked publication, sleep-clock gaps, cutoff races and terminal
   failure reporting. Include a real Windows reader-lock test for Rust writes.
3. Evaluation tests cover continuation failure, preserved completed pairs,
   identical-job retry, invalid outputs, partial final receipt and hard cutoff.
4. Run a real owned fake child to prove forced process cleanup and recovery;
   mocks alone cannot establish Windows ownership behavior.
5. Run a fresh small native PPO canary with frozen current inputs and a matching
   binary. Deliberately kill its owned trainer after a committed update, recover
   it, and observe another committed update and a complete paired evaluation.
   Compare deterministic state with an uninterrupted control where practical.
   Inject a repeat hang/crash to prove a reserve starts and commits useful work.
   All calls use a fresh finite verification budget; retain negative attempts.
6. Advance clocks through a simulated 72-hour schedule to prove finite retries,
   resource accounting and final transitions. This is not a claim that a real
   three-day soak has completed. Prepare/check both duration profiles.

Implementation details left to the builder: module names, state serialization,
precise bounded backoff and heartbeat intervals, chunk size, timing defaults
supported by the canary, and the smallest shared helper refactoring. Document
those choices in the implementation plan and final readiness report.
