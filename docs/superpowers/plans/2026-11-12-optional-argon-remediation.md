# Optional Argon Remediation Implementation Plan

**Goal:** Complete the optional refactors and hot-path changes requested after the required Argon remediation, then create scoped Conventional Commits.

**Architecture:** Preserve externally observable commands, authority checks, model rounding, and serialized data. Extract runtime stages and combat responsibilities without reordering their work. Remove redundant allocation/scanning using reusable private storage and synchronized internal indexes.

**Scope:** The user's 2026-11-12 instruction to do the optional work, plus the previous Argon checklist. Work stays in the existing dirty checkout because it depends on the already-verified remediation and current uncommitted integration code; unrelated work remains untouched.

## Constraints and review focus

- No campaign, registry, frozen evidence, or board changes; no new dependencies.
- Preserve optimizer rollback on every failure, exact f32 state transitions, and checkpoint serialization.
- Synchronize every scheduler index insert/removal; retain invalidated inflight receipts until ACK/pruning.
- Own-unit lookup must work for reordered and mutated public observation vectors without a stale cache.
- Preserve runtime phase order, feedback timing, cancellation barriers, output ordering, and scout/mission boundaries.
- Stage only task-owned hunks. Identify dependencies on pre-existing uncommitted features before including them.

## Tasks

- [x] **Adam allocation removal** â€” `crates/ach-train/src/gradient.rs`, `tests/adam_update.rs`. Validate scalar candidates before recomputing and committing; preserve arithmetic and atomicity. Tests cover zero heap allocations on successful updates, golden trajectories/resume, malformed state, and late overflow.
- [x] **Scheduler inflight index** â€” `crates/ach-core/src/scheduler.rs`. Index by unit and channel, maintain all receipt lifecycle paths, preserve duplicate/latest-fire/paired-cancel semantics. Tests cover index consistency, replacement, rejection, pruning, cross-unit/channel isolation, deterministic command order.
- [x] **Combat module split** â€” `combat_positioning.rs` and `combat_positioning/{geometry,flanks,observer,maneuver,tests}.rs`. Preserve the process pipeline; retain all existing source/byte/output regressions and fixture paths.
- [x] **Own-unit lookup** â€” `observation.rs` and narrow tests. Try binary lookup for ordinarily ordered unique IDs, fall back to linear lookup for arbitrary observation ordering; no stored index or wire changes. Test sorted/reordered/mutated vectors against the original lookup behavior.
- [x] **Runtime stages and allocation cleanup** â€” `runtime.rs`, `runtime/step.rs`, `roster.rs`, and narrow tests. Split validation, housekeeping, cadence/supply, planning/execution, scheduler dispatch, and trace construction. Reuse unit-ID scratch, eliminate per-tick owner-map and roster/dead-vector collection, and count station quality without a temporary vector.
- [x] **Review and verification** â€” focused tests followed by `cargo test --workspace --offline`, `cargo clippy --workspace --all-targets --offline`, and Python executor tests without concurrent Rust compilation. Record results under `target/argon-optional`.
- [x] **Conventional Commits** â€” group optimizer, runtime/lookup/scheduler, combat structure, and preceding remediation cleanup by concern. Inspect the staged patch and verify committed content; preserve unrelated edits.

## Execution record

Initial source/working diff and HEAD are captured under `target/argon-optional/start`, `start-worktree.patch`, and `start-head.txt`.

The Adam allocation regression failed before implementation: 12 allocations across four updates; the existing arithmetic/rollback tests passed.

## Final verification and commit boundary

The user delegated scope judgment ("Merge intelligently"). Commits contain task-owned changes and direct prerequisites. HEAD-compatible staging payloads keep the pending Station/refuge/headroom and unrelated integration work in the live checkout instead of absorbing those features. No board/archive, campaign/qualification ledger, or unrelated tool/document changes are staged.

- Live `cargo test --workspace --offline`: **3,176 passed, 14 ignored**, including all 26 formation_slots tests.
- Selected commit contents tested from a HEAD export: **2,973 passed, 14 ignored** across 269 suites.
- Live and selected-source `cargo clippy --workspace --all-targets --offline -- -D warnings`: **zero diagnostics**.
- Python executor suites: **62 passed**.

The selected-source test run used debug symbols/incremental compilation disabled after the first export build exhausted disk space. Only the regenerable debug incremental cache was removed. An existing test's ignored public map fixture was copied byte-for-byte into the export; its campaign/qualification ledgers were not copied or changed. Earlier environment failures and successful reruns are retained under `target/argon-optional`.

Independent review checked runtime phase ordering, observation lifetime and membership authority, scheduler receipt synchronization, and optimizer arithmetic/rollback. Adam's second validation/recompute pass removes update allocations but adds arithmetic; no end-to-end training throughput claim is made. Own-unit lookup remains a scan on binary-search misses and supports unique-ID validated snapshots without a stale cache. Existing invalid duplicate-ID snapshots remain rejected by validation.

The commit driver checks staged scope/whitespace and final payload identity and verifies that commit operations preserve live working-file bytes. Conventional Commit results are recorded in `target/argon-optional/commits.json`.
