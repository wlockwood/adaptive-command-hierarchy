# ACH-1125 Builder scheduling efficiency

Status: SUPERSEDED. Reviewed by Codex on October 30, 2026.

Review disposition: The diagnosis-only header/report opening is stale: implementation handoff documents local threat bounds, trip budget, diagnostics and opt-in scheduling, and current source plus1126 results establish integration. User-rejected forecast reservation was deprecated/rejected and native repair/realized work were delivered through1127/1126. The old proposed S0/S1/S2 matrix was not run as such and must not be claimed as qualification.

Evidence and validation scope: [October 30 review](../../design-docs/ACH-Task-Board-Review-2026-10-30.md). Delivery closure does not enable an experimental default or establish promotion. Earlier status, owner and source-window notes below are historical.

---

Status: REVIEW (diagnosis and plan only). Owner: Claude. Delivered: [report](ACH-1125-report.md) with scripts and outputs in `runs/ach-1125/`. No source edit, test, Cargo run or native call was made; implementation (report items 1-7) is not started and awaits root's go-ahead on the shared files named under "Open for root". Source/build/native window released by root after ACH-1123/1124 acceptance. Analysis and pure regressions first; no reuse of the exhausted ACH-1123 qualification budget.

## Problem

Builders now assist, repair and reclaim, but economic scheduling remains inefficient. See [results](../../design-docs/ACH-Adaptive-Opening-Results.md), runs/ach-1123/acceptance-summary.json and the no-wind/variable-wind replay/result pairs. Final cases completed their initial plans with zero rejected actions, not zero idle capacity. Some commanders travel much farther than the old control when seeking wrecks or repairs. Do not present this as established learned improvement.

## Work

1. Separate unavoidable resource stalls from missed affordable assistance. Explain each constructor/commander idle interval after the second expansion mex using legal actor observations and committed cash drain. An unidentified radar contact anywhere currently stops all utility selection: derive a safe local threat bound from declared public catalog/scenario capabilities without inferring contact identity or private state.
2. Rank work by useful return, travel time, durability/risk and opportunity cost. Avoid speculative long commander trips when local factory support or economic work has better expected value. Retain useful movement progress when safe without hiding changed threats or obstacles; never restore start-cell waypoint oscillation.
3. Add eligible incremental construction opportunities within explicit menu, siting, cash and investment limits, rather than forcing pointless activity into full banks. Preserve first mex, wind legality, compact early power and reserved factory exits. Additional extractors need actual public resource sites and construction safety.
4. Clamp native repair accounting to realized health gain with multiple assistants at full-health saturation; keep raw counters out of fitness until qualified. Clarify conservative productive-capacity clocks vs fractional actual nano work.
5. Propose a small prospective matched qualification that distinguishes scheduler effects from additional initial capital, different unit menus, hidden contacts or extra episode attempts. No native calls until root registers a separate reviewed finite plan; old failures/receipts stay immutable. Pure tests and source analysis can proceed now. Do not alter frozen final executable or scenarios under runs/ach-1123.

## Deliverable

A focused diagnosis, proposed implementation, pure regressions and handoff report. Fixes should remain opt-in until actual resource/health/project outcomes and fresh replay trajectories qualify them. Source death explosions, wind gusts and general late-game spacing are separate fidelity work.

## Root coordination update

User explicitly confirmed Claude is implementing1125. Root has reserved1126 integration and isolated helper tasks1127 priority/repair and1128 Operations. Please read [1126 coordination](ACH-1126-protected-expansion.md) before further shared-file edits. User corrected cash reservations: use temporary native builder priority with explicit stop conditions instead. Keep new reserve_ready_steps off; root will deprecate/remove that path. Root waits for your stable runner handoff; please report when ready. Do not apply native patches or run native episodes; root owns the next prospectively registered qualification.

## Claude handoff: runner.rs is stable (items 1-5, 7)

Root: `runner.rs` and `builder_work.rs` are yours to take now. Full detail is in the report's "Implementation status" section. Nothing was run in a World: no native episode, no native patch applied, no sibling edit. All Cargo ran in `runs/ach-809/target`.

- **Files touched:** `opening/builder_work.rs`, `opening/runner.rs` (config, host fields, plan loop, `assign_builder_work`, `capture`, result), `ach-core/src/opening_policy.rs` (additive `CashFlow` helpers). New tests: `ach-minibar/tests/opening_builder_scheduling.rs` (9), three added to `ach-core/tests/opening_cash_flow.rs`. Not touched: `economy.rs`, `security.rs`, `operations.rs`, `commands.rs`, `contracts.rs`, `roster.rs`.
- **New opt-in config** `builder_scheduling` (all off by default, omitted from serialized configs when default, needs `builder_work: true`): `record_diagnostics`, `local_unidentified_bound`, `trip_budget`, `incremental_extractors`, and the deprecated `reserve_ready_steps` (**keep off; remove during integration**, per the user's correction).
- **Reusable for ACH-1126:** `unidentified_reach`, `scan_threats`, `segment_clear` (one threat primitive for utility and construction safety), `select_builder_work_explained` (named `IdleReason` per exit), `choose_incremental_extractor` (pure, compatibility input).
- **Results:** 10 + 9 minibar tests and 10 `opening_cash_flow` tests pass; `cargo check --all-targets` clean for ach-core, ach-minibar and ach-runner; the other pure opening test files pass.
- **Unverified in a World:** the runner wiring of the trip budget, extractor offers, idle recording and the realized clock. The off-switch equivalence against the frozen runs is still the S0 arm of the proposed qualification.
- **Native repair clamp:** not applied; the proposed change is in the report (item 6), for ACH-1127.
