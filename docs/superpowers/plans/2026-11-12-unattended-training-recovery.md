# Unattended Training Recovery Implementation Plan

> **For agentic workers:** Use superpowers:executing-plans for inline implementation; use one fresh whole-change reviewer after integration.

**Goal:** Recover useful bounded PPO training after process crashes and hangs, with prepared reserve lanes and protected final evaluation.

**Architecture:** A guardian supervises a journaled scheduler; the scheduler runs bounded trainer chunks and exact final jobs. New frozen packages reuse the fixed PPO preparer without changing old experiments. A narrow native publisher repair handles transient Windows locks.

**Tech Stack:** Python standard library, Windows Job Objects, existing Rust trainer.

**Spec:** `docs/superpowers/specs/2026-11-11-unattended-training-recovery-design.md` (approved by user: Go, November 12).

## Global constraints and rulings

- Preserve live trainers, unrelated checkout edits, frozen evidence and old budgets.
- Process recovery only; guardian termination and machine reboot are outside automatic relaunch scope.
- New finite episode/attempt budgets; charge before spawn; never refund failed work.
- Two active lanes and four reserves by default; two consecutive recovery attempts without a commit; sixteen recovery attempts per lane overall; eight scheduler recoveries overall.
- Use awake clocks for 300-second no-progress, 1800-second chunk runtime and 60-second scheduler leases. Absolute cutoffs remain wall time. Defaults are adjustable only during new preparation and subject to measured canary checks.
- Ruling: implement in the supplied dirty workspace using new isolated modules and a narrow compare-before-write native edit. A clean worktree would omit the approved uncommitted trainer dependencies and active source fixes. No unrelated files are staged or committed.
- Ruling: user Go authorizes execution of this plan; do not impose a second plan-approval round.

## Review focus

- Scheduler heartbeat thread alive while scheduler loop hangs: expired loop lease still kills/restarts its tree.
- Crash after durable precharge or after native commit: spend remains and work is neither duplicated nor skipped.
- Optional telemetry read failure/phase churn: cannot reset no-progress age.
- Final result published before scheduler death: validated result is adopted without repeating a valid outcome.
- Disk exhaustion or unknown child cleanup: fail explicitly rather than activate duplicate work.

### Task 1: Durable accounting and native publication

**Files:** `tools/resilient_training_state.py`, `tools/test_resilient_training_state.py`, `crates/ach-train/src/atomic_publication.rs`, narrow `crates/ach-train/src/lib.rs` delegation.

**Interfaces:** `Journal(root, limits).commit(state, event, **fields)` publishes hash-chained complete snapshots; `.state` reconstructs the last committed state; `reserve(state, job, limits)` charges and records a pending job before launch. Native `atomic_publication::write(path, bytes)` replaces the old private publisher.

- [x] Write/run failing tests for replay, malformed/torn journal refusal, concurrent lock exclusion, reserved-budget exhaustion, same-job charge identity, transient Windows retry and unchanged prior native publication.
- [x] Implement serialized fsynced journal records, strict hash/counter verification, single-writer locks, bounded publication retry; reuse completed native temporary bytes.
- [x] Run Python state tests and focused native publication tests; record exact evidence.

### Task 2: Preparation and owned process boundary

**Files:** `tools/resilient_training.py`, `tools/resilient_training_process.py`, `tools/test_resilient_training_process.py`, `tools/test_resilient_training.py`.

**Interfaces:** CLI `prepare/check/run`; `prepare(args)` creates lane packages and pinned resilient manifest/contract; `check(root,digest)` verifies identities/limits; `OwnedProcess(argv,cwd,folder,env)` owns a Popen and Windows kill-on-close tree, `.stop()` proves the tree empty before reuse.

- [x] Write/run failing tests for bad settings/no output, no-launch check, measured work/storage sufficiency, tamper detection, exact duration cutoffs and real owned descendant cleanup.
- [x] Freeze all resilient helpers and fixed lane inputs; derive finite training/final budgets from chunks, retry allowances and lane counts. Use one-update chunks by default to bound repeat reservations. Reserve final attempts separately.
- [x] Implement suspended-by-handshake scheduler activation, native ownership, bounded cleanup and scheduler loop leases.
- [x] Run real Windows child/descendant controls and preparation tests.

### Task 3: Recovering lane scheduler and guardian

**Files:** `tools/resilient_training_scheduler.py`, `tools/resilient_training_guardian.py`, `tools/test_resilient_training_scheduler.py`, `tools/test_resilient_training_guardian.py`.

**Interfaces:** `Scheduler(root, manifest, clock, wall).tick()` performs nonblocking scheduling, journaled attempt transitions, validated result adoption and status; `.run()` polls to terminal. `guard(root, digest)` owns/restarts a scheduler only after exact tree cleanup.

- [x] Write/run failing tests for startup/continuation crashes, commit-before-exit races, repeated hangs/reserves, initial gate recovery, missing counters, phase churn, deadline races, finite 72-hour transitions, controller restart and blocked cleanup.
- [x] Implement exact checkpoint continuation, independent reserve activation, bounded retries/backoff and monotone actual-work ages. Preserve startup failures in separate directories.
- [x] Implement paired immutable final jobs, retry only invalid/failed jobs, validate policy/scenario/seed identity, reuse completed valid pairs, and preserve failed lane evaluations.
- [x] Implement guardian lease recovery, aggregate status/terminal receipts, periodic durable reviews and meaningful exit codes.
- [x] Run complete resilient Python suite plus existing fixed/runtime regressions.

### Task 4: Native canaries, review and operator instructions

**Files:** `tools/verify_resilient_training.py`, `docs/UNATTENDED-TRAINING.md`, fresh ignored `runs/resilient-training-verification-*`.

- [x] Freeze matching current source/trainer; run native resume/publication checks and a small finite crash/recovery/control study with paired final evaluation.
- [x] Inject scheduler hang, trainer hang and repeated failure to prove owned cleanup and a reserve's actual committed update. All injections are external test harness actions against freshly owned verification processes.
- [x] Simulate a 72-hour schedule and check overnight/72-hour profiles. Report measured throughput/storage sizing and explicit remaining physical-soak limits.
- [x] Dispatch a fresh read-only code reviewer; fix material findings with regressions and rerun affected checks.
- [x] Document exact prepare/check/run commands and remaining qualifications; update this plan's progress without claiming a completed three-day soak.

## Execution ledger

Pre-flight: task 2 consumes task 1 Journal/locking; task 3 consumes both; task 4 uses the same CLI and frozen manifest. Source functions and CLI must match these interfaces.

Implementation and verification results are appended here as work proceeds.

2026-11-12: Tasks 1-3 implemented. Durable journal/locks, separately reserved
training/final budgets, exact resume, bounded retries/reserves, job-gated owned
trees, scheduler leases and terminal reconstruction have focused regressions.
Native publication passed three actual Rust tests, including a real Windows
reader lock. The frozen trainer's twelve gradient integration tests passed.

Ruling: freeze the transitive local Python import closure, not a fixed helper
list. A concurrent shared-controller change introduced
`overnight_training_control.py`; the first frozen launch exposed the missing
dependency before any native attempt. Preserve that negative package.

Ruling: small verification/calibration packages reserve smaller output caps;
long preparations may explicitly request a lower finite cap only if measured
storage still fits. Free disk fell from about 119 GiB to 18 GiB due to unrelated
workspace activity. No historical data or other process was changed to recover
space. Remaining-cap-plus-floor checks account for bytes already used.

Native study v3 passed under `runs/resilient-training-native-20261112-v3`:
the actual scheduler was suspended, its guardian proved the old tree empty and
restarted it; a native trainer was killed and committed learning recovered.
Actor, critic, both optimizers and RNG exactly matched the uninterrupted
control. Three further native kills retired a primary lane, and its independent
reserve committed three updates. Paired finals completed. All spent charges
are retained. Latest-code study v4 and the 128/32-case calibration are running.

Fresh read-only review identified and regressions fixed phase-counter reset
across multi-update chunks, skipped archive endpoints, terminal-journal/status
crash ordering, calibrated attempt feasibility, final retry-time sizing, and
final no-telemetry runtime sizing. No-progress calibration is now mandatory
and finite. Unknown cleanup has a sticky ownership error and terminal receipt;
no replacement can cross that boundary. Current focused resilient suite: 31
passing tests. Existing fixed/runtime suites: 14 and 13 passing tests.

2026-11-12 final: all four tasks complete. Latest native fault study v4 and
canonical CLI smoke passed; 128/32-case calibration completed three updates
and paired finals. Self-contained pinned profile v4 uses 1550 updates per
lane, a calibrated 5.5-GiB cap and the unchanged 10-GiB floor. Both 10-hour
and 72-hour launch checks pass. Review confirmed the actual trainer/panel/worker
recipe comparison and 704 copied source paths. Final focused evidence: 32
resilient Python, 14 fixed-controller, 13 runtime, 3 native publisher and 12
native gradient tests pass. See docs/UNATTENDED-TRAINING-READINESS-2026-11-12.md.
No long run started; no physical three-day soak or tactical improvement claimed.
