# ACH-1319 Observe purchased capability delivery

Status: REVIEW. Owner: Codex delivery_1319. Priority: P1.

Claimed 2026-11-20. Source scope: crates/ach-minibar/src/opening/capability_delivery_facts.rs and its focused tests.

Next action: review the source delivery for ACH-1322. Ten isolated Rust tests passed against current Core source. ACH-1322 owns host mounting and must source exact native contribution attribution. [Handoff](ACH-1319-delivery-facts-report.md).

Blocking dependency: none.

Own new `crates/ach-minibar/src/opening/capability_delivery_facts.rs` and its focused tests. Give root a small mounting patch and document how to consume the helper in the [milestone](../docs/superpowers/plans/2026-11-20-operations-capability-delivery.md). Use the current scheduler, ledger, source capability classifier and handoff pipeline.

- Join `DemandBinding`, request revision, producer, job and native sequence to one released full-generation UnitId. Distinguish release, reserve enrollment, reset pending, assignment to the current mission, observed assembly/arrival, actual effect, diversion and own confirmed loss.
- Expose an observed delivery disposition and age/deadline facts for ACH-1320. Keep unknown loss and arrival explicit. Pending work can deduplicate a job without reducing a live ready-force shortfall. A release after revision/expiry stays accounted for under its historical binding and may serve later objectives only through normal authority.
- Verify a current matching mission, owner/epoch and appropriate ground-combat capability before credit. Treat a launch as native combat contribution only after handoff with related current hostile pressure. Preserve the source observations so the offline verifier can reach that conclusion independently.

Acceptance tests cover release for the wrong mission, stale reset ACK, reused object slot, duplicated report, product still outside assembly, pre-handoff fire, loss and diversion. Static projection tests may use authored snapshots and ACKs. Root integrates scheduling/shared entry points in ACH-1322.
