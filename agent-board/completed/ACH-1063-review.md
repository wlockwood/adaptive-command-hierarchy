# ACH-1063 independent controller and gradient-fork review

Reviewer: Codex helper, 2026-10-23/24. Scope: read-only source review of the controller, focused Python tests, gradient fork/evaluation implementation and runnable plan. No source edits, Cargo, or native simulations performed.

## Re-review after controller fixes

**No remaining critical blocker found in the revised controller.** The three findings below are historical and now addressed: `run_owned` checks cutoff immediately before Popen and emits a no-child receipt; abandoned preparation directories are preserved while retry uses a new directory with the same batch seed; the mutable entrypoint verifies and hands execution to the frozen controller, whose constructor also checks its own hash. KeyboardInterrupt has distinct exit provenance and recovery; reused PIDs are distinguished by creation FILETIME; failed construction closes the output lock; completed target checkpoints survive live or recovered deadline termination.

Re-review validation: `python -m unittest discover -s tools -p test_procedural_training.py -v` completed **19 tests, all passed**, including the real Win32 current-process creation identity/probe test on this host. Root separately owns real Windows job/deadline and native two-batch smokes. This review does not claim those smokes passed. The short create-to-job-assignment crash window described below remains an acknowledged hardening opportunity, not an observed failure in this review.

## Findings sent to root before launch

1. **P1: cutoff can be crossed during launch preparation and a child still starts.** `tools/run-procedural-training.py:119-125` creates the job directory, hashes the executable and persists prelaunch metadata before an unconditional `Popen`. The caller's prior deadline check does not cover this interval. An already-expired deadline passed directly to `run_owned` also starts a child. Recheck the absolute deadline immediately before launch and persist an explicit no-child deadline receipt. Add a fake-clock test proving Popen is never called when preparation crosses cutoff.

2. **P2: an interrupted batch-generation stage cannot resume.** `prepare_batch` creates `batch-N` before generation/config writing but only saves `pending` after all that work (`tools/run-procedural-training.py:220-236`). If the controller dies or receives an interruption in between, `next_batch` remains N with no pending batch; resume calls `mkdir(exist_ok=False)` on the existing directory and stops. Persist a preparation intent and recover incomplete preparation, or publish a staged batch atomically. Preserve interrupted artifacts under a new attempt if needed. Test an interruption between directory creation and pending-state commit.

3. **P2, conditional on launch command: frozen controller bytes are not necessarily executed.** The plan hashes the copied `frozen/scripts/run-procedural-training.py`, while `Campaign.verify` only verifies those stored paths. Running the mutable repository controller against an existing campaign can execute changed orchestration code even when the frozen copy passes. Launch and resume via the frozen script, and document that command, or validate the running controller against the frozen identity. The frozen generator and identity-query helper are loaded from frozen paths as intended.

## Contracts inspected

- Fork transfers raw actor, critic, both Adam states and RNG by ownership without consuming the retained RNG during fresh deterministic evaluations. New batch-local best selection and counters reset, and parent checkpoint hash/counters are recorded. Semantic config comparison excludes only data/seed/iteration/initial-policy controls; ordinary resume retains the existing fingerprint checks.
- Parallel evaluation prepares independent episode configurations, uses each case's configured seed overrides, gathers results in indexed job order and accumulates serially. This preserves deterministic reduction order. ResourceValueV1 accounting is validated before accumulation in this new path.
- Fresh batch seeds are domain separated and deterministic; generated scenario/catalog/map/config/initial-model bytes are bound before child launch. Raw learner continuation is separate from per-batch best export; no global qualification or promotion is claimed.
- Process receipts retain actual `Popen.wait()` exit values; unobserved exits are explicitly marked unobserved. Root was already addressing KeyboardInterrupt recovery, PID reuse, constructor lock closure, and committed-at-cutoff handling, so these were not reported again as new findings.

## Validation and limits

`python -m unittest discover -s tools -p test_procedural_training.py -v`: **8 passed** during review. These are mocked/process-contract tests and do not establish real Windows Job Object behavior or native fork execution. Existing `gradient_fork.rs` tests explicitly compare actor/critic/optimizers/RNG across transfer and compare fork-resume with uninterrupted training; this reviewer inspected but did not run them.

Additional hardening opportunity: Windows job assignment occurs after Popen, leaving a short controller-death window before job ownership attaches. A suspended-create/assign/resume sequence would close it. This is separate from normal deadline polling and was not validated on Windows by this review.

## Tracking summary (2026-10-24)

Status: COMPLETE / DIAGNOSTIC MIXED. Owner: Codex.

[Runnable procedural training plan](../../design-docs/ACH-Runnable-Procedural-Training-Plan.md); v3/value integration, full optimizer transfer across fresh sampled batches, exact resume and hard 7 AM Pacific cutoff.

## Board handoff history

Historical coordination snapshots moved from the board on 2026-10-24. Later dated task evidence supersedes earlier launch restrictions, ownership and pending statements. These notes do not authorize new work.

**Overnight training COMPLETE (October 24, 07:00 Pacific):** campaign `runs/procedural-overnight-2026-10-23` ran 7h49m and stopped exactly at deadline; owned controller exit0. 92 PPO updates, 4,416 committed episodes, 24,528,613 ticks, 2,208 fresh scenarios spanning1..256/all nine faction pairings; 91 fork lineages and frozen hashes verified. No errors/recoveries; last unfinished batch terminated at cutoff, final committed checkpoint preserved. **Fresh paired diagnostic (12 cases, 24 native calls): initial8/12 vs final8/12 goals; losses190→193 and source-cost resource losses +6.2%; three successful raids 6–23% faster. No demonstrated overall gain or promotion.** Results `runs/ach-1063/overnight-results.json` and `runs/procedural-overnight-2026-10-23-review/comparison-summary.json`. Root completed compact review; next useful work is common-scenario checkpoint comparison and costly-raid diagnosis, rather than an unchanged extension. E3 untouched.
