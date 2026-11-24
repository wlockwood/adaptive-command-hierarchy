# ACH-1320 Mission feedback and Operations continuity

Status: REVIEW. Owner: Codex feedback_1320. Priority: P1.

Claimed 2026-11-20. Source scope: crates/ach-minibar/src/opening/operations_feedback.rs and its focused tests.

Next action: review the source delivery for ACH-1322. Six isolated Rust tests passed against current Core source. ACH-1322 owns lifecycle and report plumbing. [Handoff](ACH-1320-feedback-handoff.md).

Blocking dependency: none for the adapter and source tests. Use existing mission reports and authored delivery facts at the seam, then review the exact observed facts from ACH-1319 before live integration.

Own a new `crates/ach-minibar/src/opening/operations_feedback.rs` and its focused tests. Keep job scheduling, objective ranking and direct TeamRuntime mutation in their existing owners.

- Accept one current mission revision, current candidate information, typed mission report and exact owner-acknowledged lifecycle facts. Map to `CurrentPlanFact`, optional `SequencedReport` and a reasoned continue, recon/defer, or proposed revision. Keep source keys and ticks with the output.
- Use fresh success, known infeasibility, deadline expiry, proven loss or delivery refusal to change the next choice where warranted. Report unknown target status separately from confirmed destruction. A still-needed protected asset, active useful commitment or pending cancel barrier must remain stable across score noise and repeated polls.
- Reject stale/wrong-owner ACKs and reordered reports without taking authority. A request to revise must be followed by the owning lifecycle. A subsequent decision must name the current report or delivery disposition it consumed.

Acceptance exercises one stable continuation after a successful delivery and a meaningful different decision on a real blocker. Include an expired request that cannot restart, noisy alternatives and a delayed ACK. Deliver a reviewable patch plan for the shared runtime mounts.
