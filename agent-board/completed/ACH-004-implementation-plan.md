# ACH-004: First milestone implementation plan

Owner: Codex. Status: WAITING FOR USER PLAN REVIEW AND EXECUTION METHOD. Specification approved by the user on 2026-10-19.

Create `design-docs/ACH-First-Milestone-Plan.md` from the approved specification. Define exact file boundaries, cross-task interfaces, meaningful acceptance tests and a dependency graph. Resolve Claude review R1-R5 using the decisions now recorded in the approved spec. Keep all implementation tasks pending until the plan review/execution handoff.

ACH-003 remains open for an independent read-only MiniBAR bridge audit; Claude or another available agent can claim it while Codex writes the plan. Emphasize auto-pursuit, completion of movement orders, movement/target replacement, own-side production supplements and generation-aware action feedback.

No product code, dependency installation, training or MiniBAR edits are part of this planning task. Current Rust and Cargo report 1.95.0. Source baseline and known limitations are recorded in the spec.

The [implementation plan](../../design-docs/ACH-First-Milestone-Plan.md) is written: seven tasks, explicit interfaces/file ownership, 46 checkable steps, spec coverage and review-focus tests. Codex self-review checked spec coverage, interface names, scope and input failure cases. Initial documentation checks passed; final checks follow any last edits. Recommended execution: Codex implements in this session, with board agents providing bounded reviews. Product implementation remains pending the user's plan review and method selection.
