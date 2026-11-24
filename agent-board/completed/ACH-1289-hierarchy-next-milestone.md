# ACH-1289: Map the implemented hierarchy to the original architecture

Root accepted November 13 after independent per-ticket review and focused
validation. This closes the stated source/tool/report scope only; actual
training, tactical usefulness and separate integration gates are not promoted.


Status: DONE / ROOT REVIEWED. Owner: Claude board_1289. Priority: P1.

Delivered `agent-board/ACH-1289-report.md` (read-only study; no source edits, no tests/Cargo/native
run). It maps two stacks (single-platoon `HierarchyBot` stubs vs the team/opening stack), lists gaps
G1-G11, and recommends source-only milestone S1 (two-front supplied arbitration, Level A public-API
test file `crates/ach-minibar/tests/opening_upper_layer_scenario.rs`, Level B in-crate Host timeline
needing a root-owned mount line), with later native gates N0-N4 that confer no authority. The 90-tick
concurrency window is a proposal, untested. Coordinator spot-checked two citations
(`ach-train/src/lib.rs:908` team-mode rejection; Strategic-Opening-Results.md:38 Defend+Raid miss):
both match. Unverified per report section 9: Host fixture composition, native belief aging, test
pass status. ACH-1240/1241/1103 dependencies unchanged; this does not release them.

Next action: root review of the report and decision whether to open an S1 implementation task.
Blocking dependency: root review.

Next action: inventory actual call sites, contracts and tests for every tier;
produce a source-backed gap map and a small upper-layer milestone proposal.

Blocking dependency: none. Follow the [wave boundaries](../ready-work-2026-11-12.md).

Own a new architecture report/proposal only. Read
[architecture](../../design-docs/Hierarchical-Brains-v2.md),
[training plan](../../design-docs/AI-Training-Workflow-v2.md),
[opening plan](../../design-docs/ACH-Five-Minute-Opening-Plan.md),
[Strategy](../../crates/ach-core/src/brains/strategy.rs), and
[Operations](../../crates/ach-core/src/brains/operations.rs).

Distinguish DTO, pure service, live wiring, scripted baseline, learned selector
and native qualification. Map Strategy, Operations, Quartermaster, platoons,
squads, sensors, shared world model and feedback. Identify existing mechanisms
before proposing replacements. Preserve the meanings of blocked parents,
especially ACH-1240/1241, rather than claiming this planning work releases them.

Acceptance: cite concrete source/test evidence and clearly label unknowns.
Recommend the smallest integrated, scripted upper-layer scenario using current
interfaces, with a bounded source-first acceptance plan and later native gates.
Account for streaming resources, ownership, partial observation and policies
competing across versions. No new network, optimizer, automatic training launch
or full-BAR capability claim is required.

## Independent review (Codex review_queue_20261113, November 13)

Accepted the report-only deliverable in [the architecture report](ACH-1289-report.md). Independently checked the Strategy/Operations legacy controllers, opening Strategy and allocation seams, `OpeningEvidenceBinding`, and the current trainer refusal of team-mode scenarios at `ach-train/src/lib.rs:908`. The proposed S1 timeline is a future source deliverable; its 90-tick window and fixture composition remain explicitly untested. The report preserves the actual ACH-1240/1241/1103 gates. This review ran no Rust tests, Cargo or native work and makes no new qualification claim. Root can archive this task/report; opening an S1 implementation ticket is a separate action.
