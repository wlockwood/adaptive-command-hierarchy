# ACH-962: shared-focus source review

Status: **no blocking findings**. This is a read-only review of the ACH-959 runtime over the approved ACH-954 selector and ACH-953 transport. Review base is `ef4f3361082305dcd6ae519b097a3f790e32537d`; the tree was dirty with the reviewed ACH-959 and root-owned adapter/artifact changes. No source, native code, or build output was changed by this review.

## Findings

The runtime preserves the approved distinction between a missing positioner report and an explicit no-focus report. On an execution decision, `Some(report.focus)` wins even when the focus is `None`; the stationary-capable pure selector runs only when no report exists. A retained focus is checked every legal `step` against active scope, current contact visibility, error, region, health, mission permissions, deadline/expiry, and the current engagement cohort. At execution cadence the positioner or pure selector can replace it; off cadence the runtime only keeps or clears the existing choice. The focus selection does not feed movement or planning.

The engagement comes from owned members in `Assault`, `Engage`, and `Support` intents. Shooter filtering then checks current ownership/member status, alive Combat role, individual observed range plus contact error, known positive profile, approach-pacer hold, and `front_limited`. It does not require a movement proposal and does not exclude a CombatPositioner travel hold. Screen/Regroup/Withdraw remain outside the cohort, while `MissionKind::Hold` remains eligible. Contact selection reads current LOS/radar/sonar contacts; no retained search coordinate, remembered contact, or referee state enters the selector or trace.

Fire lifecycle state follows actual Scheduler output: `issued` is called with drained commands, not requested or suppressed proposals. Pending Set/Clear receipts are keyed by proposal ID; accepted/rejected, reordered, and late receipts cannot revive older state after a newer replacement or Clear. Every legal step invalidates FireTarget cache state on lost contact, ownership, shooter life, mission, or expiry while leaving Primary entries intact. Contact loss prunes the native preference without an unnecessary Clear, and the same ID must be requested again after legal reacquisition. Scope exit sends a standalone Clear with the current token; loss of control removes the managed entry without using stale authority. The expiry expression filters terminal missions before choosing the `now + 30` fallback, so terminal Clears get the short current window. `observe_final` consumes receipts but emits no command after the episode horizon, consistent with its API contract.

The new command channel does not alter movement proposals. A focus change issues Set(B) directly; repeated Sets are submitted at execution cadence and Scheduler owns deduplication. Because primary commands drain before the later fire proposals, an actually emitted Cancel can invalidate the FireTarget cache and allow the same focus Set to be reissued, while a suppressed Cancel does not. The runtime does not maintain a competing delivered-target cache. Runtime tests cover these cases, off-cadence scope exit and terminal/permission exit, same-ID loss/reacquisition, actual-issued-only tracking, current-token cleanup, late ACK orderings, replacement precedence, stationary cohorts, and explicit report-None behavior.

The Off path omits the new config field, emits no shared-fire event or proposal, and allocates no extra proposal IDs. The helper runs with empty lifecycle state and has no effect on existing state; the new diagnostic events are guarded by the enabled option. Tests compare omitted and explicit Off serialization/decision bytes and enabled-vs-Off primary command values. The method currently constructs empty policy collections even when Off; that is bounded bookkeeping overhead, not an observable behavior change. An early Off return could avoid that cost, but would need to preserve cleanup if callers intentionally mutate the public `bot.config` at runtime.

Adapter preflight rejects the opt-in when the MiniBAR backend lacks the declared Set/Clear capability or either side selects Synchronized execution; `HierarchyBot::new` rejects an enabled Legacy or non-Coordinated side before world creation. The adapter maps the additive command to one native `SetFireTarget` action and validates requested targets against current contacts, without converting it into Attack or movement. Artifact and compact metrics disclosure is per opted-in side, config-fingerprinted, and omitted for Off; it states the soft preference and launch limitations. The disclosure correctly treats `front_limited` as a skipped profile and does not claim that range eligibility guarantees a shot. The native probes supplied by root are described separately as two-shooter decoy discrimination and sole-target movement/launch-frame parity, not as broad combat superiority.

One non-blocking trace limitation: `shared_fire_selection` gives each skipped shooter a reason and own range, but does not attach the selected contact's distance/error to skipped records. The per-proposal event carries distance/error for Set requests, while Clear events have no target evidence. Eligibility behavior and artifact limits are still explicit; if the trace is used to diagnose individual skips, adding the focus contact's position error and shooter-to-focus distance to each unit record would make it complete.

## Independent verification boundary

This review inspected source and existing tests only; I ran no build, tests, native episode, or workspace validation. Root reported603 workspace tests and strict Clippy passing during review, and separately reported15 adapter library tests plus two native policy probes. Those are root-reported results, not runs performed for ACH-962.

SHA256 of reviewed working-tree files:

- `crates/ach-core/src/runtime.rs`: `8ed2c4f8577b3ded9dbce74952f9c736cb1a667cc850bf6a4a6dc3488f9b47d0`
- `crates/ach-core/src/runtime_shared_fire_lifecycle.rs`: `ffd3145448161151c42f3df8ce1ddd1cdce8f0ccc09a76590ca0a58365ca46e8`
- `crates/ach-core/src/runtime_shared_fire_target_tests.rs`: `a0f2cf293d5e041cee9a5ede0eac71b0d18fd60a56cb5d72eebd468839c249cf`
- `crates/ach-core/src/shared_fire_target.rs`: `83cd6a74057072babba83710a3d71a0946d9e1d7697d1fe0c57fec039b59cf5c`
- `crates/ach-minibar/src/runner.rs`: `86cfc38ac2b5983740eecc2183bf80d5138607594e24970e1737225cf1052f3a`
- `crates/ach-minibar/tests/shared_fire_target.rs`: `2e1dfa0486a582a8b73099ee6bddd4c78fc920f4199179d8542794f70aed2fd6`
- `crates/ach-runner/src/artifacts.rs`: `34cc28090b0aa8d7d5f7b3a0e355bdb842805dbccd50e0e2fc14b1a31f4817e2`
- `crates/ach-runner/src/main.rs`: `906fc2f956e23e286e74fa2d152e35e99431c4cc45b2ab4b47181e65b963e2ae`
- `crates/ach-runner/tests/shared_fire_target_artifacts.rs`: `586fe4d72569e9559944dde4115329607c65687ddb370f56973689502e25ba84`
