# ACH-817: witnessed destruction, P1 implementation

Status: DONE, root integration plus two focused helpers. This implements the existing [ACH-603 design](ACH-603-report.md) P1 only. Claude independently owns ACH-816 artillery orientation.

User intent: keep developing functional platoons; a raid that visibly destroys its target should report completion. The actor currently hard-codes Destroy/Attrition progress to zero. Contact disappearance is not proof, so the correction needs a real observation channel rather than referee results or a reporting override.

Design decision: MiniBAR captures a side-scoped completed hostile-unit destruction only when its actual event-time sensor test is LOS (or the host explicitly uses omniscient observation). A bounded persistent queue delivers victim ID, tick, position and legally known definition. Simultaneous combat removals use one pre-removal sensor batch. Existing memory removal, physics and state hashes remain unchanged. The adapter maps legal events to core feedback, retaining them until consumed, including the final observation. A bounded core book evaluates exact-target destruction and distinct in-region combat attrition against the order's inclusive event-time window; accepted success precedes LostForce. Missing contacts, radar vanish, features, cancelled construction and unwitnessed kills never count.

Configuration: `BotConfig.destruction_evidence` is `off` by default and omitted when default; explicit `witnessed` enables the channel. Existing fixtures, old radius-24 failures, executors, policy inputs/action masks and model weights are unchanged. New evidence changes terminal behavior only when enabled, so record fresh source/config identities and do not resume frozen campaigns across the change. Wreck association is deferred P2.

Review ruling: retain the referee's existing step-start region-membership convention for Attrition. The typed event carries optional `pre_step_position` from the same side's exact LOS contact at `event.tick - 1`, never a hidden authoritative lookup. Missing prior LOS keeps regional Attrition unconfirmed even when the death itself was witnessed. Named Destroy uses the exact victim/event time independently. See [review resolution](ACH-817-resolution.md).

Ownership and steps:

- [x] Core helper: typed `WitnessedDestruction`, default-compatible feedback field, bounded idempotent evidence book and platoon reports, focused RED/GREEN tests. Own contracts/evidence/platoon and core tests only. [Handoff](ACH-817-core-report.md).
- [x] Native helper: isolated copy under `runs/ach-817/native/`, native queue/tests and portable `patches/minibar-witnessed-destruction.patch`. Sibling checkout stays untouched during development. [Handoff](ACH-817-native-report.md).
- [x] Root: opt-in config/runtime ingest, adapter mapping/feedback accumulation/final delivery, bootstrap support, source identity and native integration tests. Apply the concrete reviewed native patch only after isolated native tests pass.
- [x] Root: off-mode byte parity, visible-kill/no-wreck/unseen/radar/deadline and compact/full qualification, ordinary replay with matching actor/referee success, workspace/fmt/Clippy/release checks, one fresh integration review, results and focused commit.

Ruling: retain the approved shared checkout for coordinated board work; helpers have disjoint owned files and isolated native scratch. Keep the native patch portable with the repository's existing routing/splash bootstrap workflow. Never use the referee LossLedger to populate actor feedback.

Final qualification: [results](../../design-docs/ACH-Witnessed-Destruction-Results.md), [receipt](../../design-docs/qualification/2026-10-20-witnessed-destruction.json), [fresh review](ACH-817-review.md) and [root resolutions](ACH-817-resolution.md). 393 Rust / 19 viewer tests, 514 native library / 2 binary tests, strict checks, nine byte-identical default controls, two ordinary witnessed raids and visible browser checks passed.
