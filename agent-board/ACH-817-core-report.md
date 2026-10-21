# ACH-817 witnessed destruction core handoff

Implemented the P1 core slice. `AdapterFeedback` now has a serde-defaulted, empty-skipped `destructions` field carrying `WitnessedDestruction { victim, tick, position, role }`. `EvidenceBook` retains up to 256 events, ignores invalid positions and events later than the current snapshot, de-duplicates by victim while preserving the earliest tick, and is available through the core crate exports.

`PlatoonController::consume_destructions` only ingests events. Its existing `report` signature now checks exact-target `Destroy` and distinct `Combat` victims within an `Attrition` region and the inclusive issued-to-deadline/expiry window. Qualifying evidence reports `Completed / ObjectiveMet`, including when the assigned force has been lost or a timely event arrives after the deadline. Missing contacts keep the existing unresolved behavior. No wreck inference, radar death inference, policy changes, or runtime integration were added here.

Added focused tests for exact target versus decoy, issue/deadline boundaries, future-event rejection, late delivery after force loss, combat-role/region attrition, duplicate retention and capacity, vanished-contact uncertainty, and legacy feedback JSON. Updated only existing `AdapterFeedback` literals in core tests.

Validation:

- `cargo test -p ach-core --test witnessed_destruction` passed (6 tests).
- `cargo test -p ach-core` passed the existing suites and witnessed destruction tests, then failed the two concurrently added `witnessed_runtime` tests because `BotConfig.destruction_evidence` is not yet present. This belongs to the root-owned runtime/config integration.
- `cargo fmt -p ach-core` completed.
