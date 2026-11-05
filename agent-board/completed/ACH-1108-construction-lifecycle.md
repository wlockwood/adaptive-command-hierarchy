# ACH-1108: pure construction job lifecycle

Status: DONE. Reviewed by Codex on October 30, 2026.

Review disposition: Pure construction lifecycle source and regressions are delivered and integrated. Completion, activation and actual income remain separate, history survives later loss, invalid evidence is checked before mutation, and missing receipts do not silently retry. ACTIVE task header is stale.

Evidence and validation scope: [October 30 review](../../design-docs/ACH-Task-Board-Review-2026-10-30.md). Delivery closure does not enable an experimental default or establish promotion. Earlier status, owner and source-window notes below are historical.

---

Status: ACTIVE. Owner GPT helper. User approved the opening design and implementation.

Own only NEW `crates/ach-core/src/opening.rs`, `crates/ach-core/tests/opening_construction.rs` and `ACH-1108-report.md`. Root adds exports, command variants and exhaustive matches. No Cargo or native stepping; root owns the build window.

Implement the frozen construction IDs/facing/event/job API from Task 1 of the [plan](../../design-docs/ACH-Five-Minute-Opening-Plan.md). Identity, cumulative spend/progress, monotone evidence, duplicates, missing receipts, cancellation and loss need atomic validation. A late real receipt may reconcile unresolved state without redispatch. Completion may later be lost. Actual income and activation are separate evidence.

Eight tests delivered first; root observed E0583 missing opening module on 2026-10-26 and released implementation. Preserve all unrelated shared files and frozen campaign artifacts.
