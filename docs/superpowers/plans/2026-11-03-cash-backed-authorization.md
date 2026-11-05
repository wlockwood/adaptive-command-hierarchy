# Cash-backed authorization implementation plan

> **For agentic workers:** Execute inline with superpowers:executing-plans and one whole-slice independent source review. User delegated continued opening/Strategy implementation. Preserve shared work and frozen campaigns.

**Goal:** Turn observed own resources into bounded additional spending permission without resetting or double counting the original authorization.

**Architecture:** Pure funding policy reads a source-capped paid ledger snapshot and synchronized legal own cash/storage. A validated paired amendment preserves ledger/controller authority. Host capture and strategic alarms integrate it while defaults and all execution guards remain intact.

**Tech stack:** Rust BudgetLedger/Strategy and MiniBAR host, existing bounded native runner and replay evidence.

**Spec:** design-docs/ACH-Cash-Backed-Authorization.md.

## Constraints / review focus

- Same original authorization and expiry; all reservations, actual spent/held and pending prepared obligations persist.
- Actual paid plus stored resources, never held cost plus stocks, and no cross-currency conversion or predicted income.
- Exclusive root ledger, own-side same-tick capacity and reconciled spend; unknown data does not become zero credit.
- Atomic paired preflight, revision/expected-limit/paid guards, exact duplicate no-op and mandatory fresh arbitration after amendment.
- Default off, unchanged legacy ActorSnapshot/model/clock behavior; no broad BAR qualification or policy promotion.
- Explicit shared checkout source claims, serialized Cargo, before/after source fingerprints and immutable old artifacts; no commit/push in this slice.

### 1. Core paid backing and transactional authority

- [ ] Write RED tests in new Core tests/budget_funding.rs.
- [ ] Add Core budget_funding module, config/proof/policy/log types and ledger snapshot/guarded amendment internals.
- [ ] Add optional strategy config and atomic paired amendment, retaining refusal of raw input limit changes.
- [ ] Pass new and legacy ledger/strategic tests.

### 2. Host legal observation and admission integration

- [ ] Add RED actual Host tests in new opening/funding_tests.rs.
- [ ] Add funding_runner module/report, same-tick own capacity capture after ledger reconciliation and optional config validation.
- [ ] Poll only when due/parent bound, withhold unknown/unresolved source data, and immediately re-arbitrate accepted limit increases.
- [ ] Preserve bootstrap/military/execution gates and default output; run focused regressions and full Core/workspace checks.

### 3. Review, qualification and handoff

- [ ] Whole-slice independent review and necessary RED/GREEN fixes; freeze source/build/inputs.
- [ ] Register at most four native calls/two captures with explicit owned resource limits before execution.
- [ ] Audit source-backed amendments, actual spending/production and costs; publish results and opt-in runnable examples.
- [ ] Release claims and archive delivered scope only. Keep goal and remaining quality/training/allocation work active.
