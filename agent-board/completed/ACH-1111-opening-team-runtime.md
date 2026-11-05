# ACH-1111: dynamic opening team runtime

Status: DONE. Reviewed by Codex on October 30, 2026.

Review disposition: Opening-only zero-context initialization, dynamic context lifecycle, one roster/proposal allocator and reset-gated scout/reinforcement handoffs exist with focused regression coverage and Stage-C integration receipts. ACTIVE page is stale.

Evidence and validation scope: [October 30 review](../../design-docs/ACH-Task-Board-Review-2026-10-30.md). Delivery closure does not enable an experimental default or establish promotion. Earlier status, owner and source-window notes below are historical.

---

Status: ACTIVE. Owner GPT helper. Approved opening implementation, Stage C prerequisite. Root owns construction/native/runner integration and the Cargo window.

Own only `crates/ach-core/src/team/{runtime.rs,platoon.rs,mod.rs,config.rs}`, new `team/opening.rs`, `tests/opening_teams.rs` and a new report. No Cargo, native episodes or sibling changes. Root will observe failing tests then release implementation. Existing supplied-force configuration/behavior must remain unchanged.

Add an opening-only zero-force/zero-context constructor; create/update/retire persistent Raid/Defend contexts from asset lifecycle. Empty opening contexts wait for reserve allocation. New combat units register once as reserves; builders/factories/structures stay Quartermaster-owned. Preserve epoch changes, native resets and arrival gates on all handoffs. Retirement returns members through the same guarded reserve pipeline; do not take members from other active contexts.

OpeningHost must share the team's sole roster and proposal allocator. Expose bounded Quartermaster proposal and native-project enrollment methods; root already added Roster project authority that survives builder death. Root/helper agree exact signatures in messages before integration. Use 32-context bound. All observations stay actor-legal; no enemy hidden resource or referee target discovery.

See [approved specification](../../design-docs/ACH-Five-Minute-Opening-Spec.md) and [plan](../../design-docs/ACH-Five-Minute-Opening-Plan.md). Record scope decisions, pure tests and limitations. No training is authorized by this task.
