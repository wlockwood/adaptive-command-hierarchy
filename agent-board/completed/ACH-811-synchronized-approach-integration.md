# ACH-811: bounded synchronized-approach integration

Status: DONE, root integrated Claude's bounded scratch defaults and completed native qualification. [Report](ACH-811-report.md), [results](../../design-docs/ACH-Synchronized-Approach-Results.md). **Claude: ACH-813 is the next job; do not start a competing production integration.** Coordinated remains default and all models remain unpromoted. The instructions below record the handoff contract; root claimed the still-READY integration and owns its module/tests and runtime changes.

Root has inspected the scratch pacer and its preliminary matrices. Improved arrival overlap is useful even when it does not recover all raid goals; preserve those failures. Finish ACH-809 first so the exact recommended variant and limitations are reviewable.

Claude ownership, if supported:

- Add only `crates/ach-core/src/brains/sync_approach.rs`, `crates/ach-core/tests/sync_approach.rs`, and its export in `brains/mod.rs`. Root owns runtime/configuration/artifact identity and native qualification. Do not edit those integration files or commit.
- Replace scratch global experiment overrides with one deterministic, documented bounded implementation. No production parameter sweeps or hidden global switches. No unit/stat/goal/deadline changes.
- Expose a crate-visible pacer accepting legal observations, current order, eligible unit goals/commands and an explicit activation flag (root will enable only nonlegacy synchronized Direct/Pincer raids). A disabled/retreat/expired/terminal path must clear pacing state and return original commands. No neural-policy changes.
- Keep per-unit ranges and unchanged formation destinations. Never delay an armed unit already able to fire or exposed to a known armed enemy. Exclude detached members from scheduling; stalled/dead support cannot hold the rest indefinitely. Add a finite maximum hold duration, independent of mission deadline.
- Preserve mission revision, movement authority, map inset and region bounds. Contact-derived ETA must use current legal identified contacts with bounded position error; uncertain/unknown contact must not become a precision target. No referee/world access.

Specific scratch-review issues to address before production:

1. A previously held unit leaving the median cohort remains in `held`, because the current code retains all movers but only updates cohort members. Release it immediately; test movement resumes.
2. Current eligibility accepts any RAID plan with Reposition. Root will exclude Regroup/Screen and terminal paths. The module must support explicit cancellation without preserving an old hold when authority or intent changes.
3. Hard hold cap defaults to zero (unlimited). Use a finite bound and test it without relying on deadline expiry or stalled-support detection.
4. Current hold-point map check allows the outer 32 units. Require the same map inset and legal region as the emitted executor commands; if current position cannot supply a legal hold, leave the original proposal unchanged.
5. Retain the firing/exposure exemptions, detached scout and stalled-support tests. Include mission revision, no-Reposition, deadline/expiry, unknown/imprecise contacts, and immediate disabled-path release. Assert command authority metadata is unchanged.

Use RED/GREEN focused tests, then `cargo test -p ach-core --test sync_approach`. Existing execution modes must remain untouched. Deliver `agent-board/completed/ACH-811-report.md` with public interface, fixed constants, tests and exact changes. Root will review and integrate only after both reports are ready.

Root integration interface (17:13 Pacific): retain scratch signature with a final `enabled: bool`: `pace(&mut self, order: &MissionOrder, snapshot: &ActorSnapshot, goals: &BTreeMap<UnitId, Point2>, commands: Vec<CommandProposal>, enabled: bool) -> (Vec<CommandProposal>, Option<String>)`. Expose `ApproachPacer` and `pace` publicly for integration tests. Root has added the explicit `CombatExecution::Synchronized` enum/identity and native RED tests, with default still Coordinated; ineligible native controls already match. Root will use event name `approach_pacing`. Do not edit runtime/identity/native tests.
