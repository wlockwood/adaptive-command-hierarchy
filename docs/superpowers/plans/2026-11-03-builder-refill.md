# Completion-driven builder refill implementation plan

> **For agentic workers:** Execute inline with superpowers:executing-plans. This implements the standing commander-continuity requirement under ACH-1217; preserve other workers' files and frozen evidence.

**Goal:** Eliminate periodic selection waits after completed work or a newly available builder while preserving useful work, authorization and streaming-resource checks.

**Architecture:** An opt-in host latch observes validated owned bridge lifecycle and current owned active builders. It wakes existing economic, incremental and utility selectors once for new readiness, cancellation, rejection or loss. Periodic retries remain; authored primary work runs before utility. MiniBAR construction remains a singleton task, with future jobs in the host DAG.

**Tech stack:** Rust, existing OpeningHost/OpeningBridge/StrategyController; Python for bounded evidence checks.

**Spec:** Standing requirement in ACH-1217 and design-docs/ACH-Board-Progress-2026-11-03.md; completion-driven follow-up in runs/ach-board-20261103/queued-lookahead-review/audit.md.

## Design decisions and constraints

- Keep the existing periodic mode as the serialized default; add `builder_scheduling.event_driven_refill`, omitted when false.
- Observe a completed job only after activation, so primary successors have first opportunity to dispatch. Canceled/lost/rejected jobs can wake immediately. Progress, income and accepted receipts alone cannot wake.
- A newly active owned builder wakes once. Current selection still checks the producer, lease, owner/epoch, retreat, factory exit, route, placement, quotas, authorization and resources.
- No native build FIFO, speculative Build dispatch, cash reservation or automatic budget renewal.
- Reject the combination with the bounded learned investment policy until additional decision opportunities are accounted for in its contract.
- Preserve all old qualification inputs and ledgers. Any native comparison receives a new explicit bounded contract.

## Review focus

Activation delayed beyond completion; duplicate observations; same job later lost; inactive/dead builders; authored successors versus utility; default serialization; exhausted authorization; learned decision bounds.

## Tasks

### 1. Actual host regressions

- [x] Add tests in new `opening/refill_wake_tests.rs`, included by adaptive_runner's existing real Host fixture.
- [x] Observe failures for off-cadence economic/utility work after readiness; verify default periodic behavior and activation gating.
- [x] Test duplicate consumption, fresh builder activation and repeated income/progress without extra wake.

### 2. Host integration

- [x] Add opt-in scheduling field and configuration incompatibility validation.
- [x] Implement a small `opening/refill_wake.rs` lifecycle latch without native World access.
- [x] Wire it once per actual host update into adaptive economy, incremental extractor and utility scheduling. Keep primary dispatch first.
- [x] Run focused pure host/config checks and workspace compilation under an owned Cargo lock.

### 3. Bounded evidence and handoff

- [x] Review the complete change for lifecycle, ownership and no command churn.
- [x] If source checks pass, freeze inputs/binary and register a new small control/treatment native comparison before execution.
- [x] Report actual completion/income/idle/resource differences, including neutral or adverse results, and update ACH-1217. No extended campaign or policy promotion.
