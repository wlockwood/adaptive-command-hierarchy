# ACH-1128 protected construction Operations handoff

Status: source implementation ready for root validation. Root observed the tests-first unresolved-type/method RED before authorizing implementation. This helper made no Cargo, native, runner, builder-work, commit, or further-agent calls.

## Implemented API

`opening::ProtectedSiteRequest { job, builder, definition, position, frame, finished }` and `opening::ConstructionSecurityConfig { home_center, home_radius, escort_radius, min_escort_value, deadline_ticks }` are exported through the existing Operations reexport. No root `mod.rs` edit is necessary. `OpeningOperations::update_construction_security(&mut self, &mut TeamRuntime, &ActorSnapshot, &[ProtectedSiteRequest], &ConstructionSecurityConfig) -> Result<Vec<DecisionEvent>, CoreError>` is opt in; existing `OpeningOperationsConfig` literals remain compatible.

Call `TeamRuntime::step`, ordinary `OpeningOperations::update`, then construction security for the same observation. Protected mode uses `AllocationPolicy::Fixed`: this method fills guards first and ordinary opening objectives from remaining route-qualified non-scout armed combat reserves. The ordinary default path is unchanged. Reauthorize already-created commands after Operations because transfers invalidate epochs.

## Implemented behavior

- Forward jobs receive a stable real Hold/OccupyUntil site objective with full transit authority. The exact site is the occupation region and squad anchor. Home requests create no construction guards.
- Guard desired value is configured; priority 220 exceeds raids at 180. Eligible combat has actual own/profile armed capability, known speed/body/movement class and a public body-clear route within the deadline. Constructors and named scouts are excluded.
- An owned raid can be retired to release combat. Its troops return to reserve through normal ownership transfer; guard transfer waits for the existing native-reset acknowledgment pipeline. New raids are suppressed while an active protected request exists. The method explicitly fills ordinary objectives afterward so Fixed mode still uses remaining combat.
- A late frame identity is not treated as an observed asset. Once the matching real frame is seen, the same mission/context revises to Defend the active builder. Inactive nanoframes never become ProtectUntil targets. Mission revision preserves member owner/epoch.
- Completion, builder loss, frame loss/identity mismatch, changed assignment, removed requests, terminal missions and the absolute job deadline retire protection. Deadline/terminal jobs are suppressed while the request remains, preventing perpetual mission recreation. Completed active assets receive normal existing economic Defend via ordinary Operations.
- Events distinguish staging, allocation, observed guard presence, pending arrival/reset/insufficient force, retirement and inability. Creation/allocation never authorizes builder dispatch: root must gate on real own combat actually near the site and its own route/threat checks.

## Files touched by this helper

- `crates/ach-minibar/src/opening/operations.rs`
- `crates/ach-minibar/src/opening/protected_sites.rs` (new)
- `crates/ach-minibar/tests/opening_operations.rs`
- `crates/ach-core/src/team/{opening,config,platoon,qualification,runtime}.rs`
- `crates/ach-core/src/brains/platoon.rs`
- `crates/ach-core/src/missions.rs`
- `crates/ach-core/src/runtime.rs` (only opening legal-target dispatch edits; shared file)
- `crates/ach-core/src/runtime_team.rs`

Core changes allow Hold only through opening TeamConfig validation; normal supplied-force validation still rejects it. Only explicitly opening subordinate bindings use the expanded active-builder target table. Ordinary MissionBook target rules remain stationary and have a regression assertion. Hold targets remain None, with no fabricated entity.

## Verification and remaining work

Six added pure tests cover the real mission/anchor, actual transit proposals after reset acknowledgment, scout exclusion and ownership epochs, late/inactive frame and stable builder protection revision, builder-loss cleanup, home/default behavior, bounded no-force waiting, completion/removal cleanup and ordinary asset defense, plus raid retirement/reset/transfer ordering and normal MissionBook authority. These tests require root compilation/execution before any passing claim.

Helper ran `rustfmt --edition 2024 --config skip_children=true` on the owned implementation/test files except shared `runtime.rs`; it passed. An initial edition-2021 formatting attempt encountered an existing Rust-2024 let chain and was rerun with the correct edition. Path-limited `git diff --check` passed with only existing LF/CRLF advisory messages. The checkout contains many preexisting changes and untracked opening files; no broad staging or unrelated cleanup was performed.

Runner dispatch integration, native guard movement, threatened-site outcomes, economic competition, replay inspection and any claim that escorts improve construction survival remain root-owned and unverified by this helper. The source implements the escort mechanism; it is not native qualification evidence.

## Follow-up construction safety review and fixes

Root subsequently assigned this helper ownership of `opening/security.rs` and new `tests/opening_security_regressions.rs` to fix four source-review findings. Identified current and remembered enemy static structures now contribute legal conservative body/placement obstructions including disclosed position uncertainty. Every builder stance, including an already-in-range stance, must pass actual public terrain/body clearance against existing geometry and the prospective rotated target footprint. Completed own factories retain construction reservations for every plausible source facing because OwnUnit does not expose facing. Factory exits remain traversable movement space: their lanes reserve placement only. Escort source value now scales with actual health and uses the same armed-profile eligibility as guard allocation.

Six new pure regressions cover those cases, including current/remembered known unarmed enemy structures, an in-range builder overlapping existing geometry, a builder inside the prospective footprint, an active factory with no pending reservation, a nearly destroyed escort, and an enemy weapon reaching only the planned building's outer edge. Root authorized a separate site-envelope threat scan sized to the full source footprint circumradius; movement route threats remain sized to the builder's actual body. Correct-edition rustfmt and path-limited diff checks passed. Root reported and this helper fixed a test-fixture double-Arc compile error: `from_compiled_map` already returns Arc. Root still owns Cargo/native verification. These changes do not establish native construction survival or economic benefit.

Read-only economy review found no forecast cash credited to actual stocks. Root was informed that `max_power_topups` needs a runner-side cap, that blanket exclusion of every own unit within 120 of a metal node can suppress nodes near idle constructors/escorts, and that the original rolling-bootstrap filter retained the initial mex only when it occupied plan index zero. Root owns the economic fixes and their tests.

## Viewer priority and economic history

Root confirmed the 12 Operations tests and six security regressions GREEN before assigning this UI follow-up. This helper changed only `crates/ach-runner/viewer/opening.js` and `opening.test.js`, plus this report. The viewer projects recorded `final_sides.build_priority_events` and `economic_decisions` into the selected-time own-side or explicit referee perspective. It displays the latest priority per builder, project/job when already known, lease expiry, latest recorded reason and last clear reason. Expiry is enforced against the actual selected tick even if no clear event exists or the selection extends beyond the replay horizon; missing expiry fails closed to Normal. Previous projects/promotions do not become additional active leases.

Economic decisions show the latest 20 records per permitted side at or before the selected tick. Histories work without an economy sample. Project/job mapping uses only the selected historical sample until the final horizon is reached, avoiding future identity leakage from terminal job records. All replay strings render through textContent.

Tests-first Node execution observed 16 existing tests passing and five new tests failing on missing projections/rendering. After implementation, `node --test crates/ach-runner/viewer/opening.test.js` passed all 21 tests. Added cases exercise unsorted priority history, actual expiry boundaries without clear records, expired post-horizon selection, last-clear reasons, safe project/job identity mapping, missing/malformed records, same-tick clear ordering, own/referee filters, twenty-record limits, sparse samples and safe DOM text with rewind replacement. Path-limited `git diff --check` also passed. No browser screenshot, Cargo or native execution was performed by this helper.

## Call-13 public-route regression correction

Root's counted `runs/ach-1126/open-rolling` result exposed a real foundation failure: side zero could not admit its factory at tick 764, and side one later rejected a wind-generator site and left its constructor at the factory exit. This helper inspected that result/replay without running native code. Source inspection found that all future reserved plots were incorrectly treated as solid route bodies and existing rectangles were replaced by circumscribed circles. The actual constructor at `(2900.5, 3360)` has legal clearance from the lab at `(2976, 3360)`; the invented larger circle falsely rejected that stance.

`security.rs` now reserves future plots and factory exit lanes for placement only. Physical routes include actual own buildings, legally identified enemy static structures, public features, and the current prospective target. Builder segments use exact circular-body clearance against rectangles plus the public terrain service. Pure native `GridRouter` searches the public 16-unit occupancy grid with a 4,096-node bound; its search radius includes the cell half-diagonal to prevent sampled smoothing from grazing building corners, and every returned segment receives exact verification. No direct unchecked fallback exists. New crate-visible `security::body_route(snapshot, map, catalog, builder, goal, permit)` supplies the same existing-body-only route to root's retreat integration.

Two new pure regressions materialize the effective public source `prepare_energy_plan`/rolling bootstrap and reproduce side-zero factory admission with future reservations, side-one late wind admission, and the exact constructor exit stance. They also retain a negative placement check for an occupied reservation.

The initial pure rerun still failed both source cases. Env-gated diagnostics, subsequently removed, separated native router smoothing shortcuts from actual inherited body overlap. The side-one recorded commander at `(3361.928, 3366.099)` really clips the completed mex footprint at `(3328, 3328)`: native completed occupancy promotes its full footprint, while the smaller model collision radius does not justify approving the invalid stance. Root authorized explicit `ConstructionSiteStatus::NeedsReposition`, which is never dispatchable. Its route is an actual-start/clear-goal escape prefix. Every inherited rectangle overlap must have nonnegative initial radial derivative to the nearest rectangle point, proving nondecreasing distance along the convex-distance segment; terrain, whole-segment threat permission and all new bodies must clear. Goal and source-grid center must be fully clear. Deep interior overlaps and overlaps with the prospective target remain rejected. `body_route` can prepend this same proved egress before an otherwise fully clear route. Root must move, observe and reassess before building.

Root explicitly temporarily authorized this helper to run only the pure `opening_security_regressions` Cargo test while root paused Cargo. An initial root-supplied cache path typo omitted the hyphen and created `runs/ach809/target`; that pure test had finished before the requested Ctrl-C arrived. No deletion was attempted. All subsequent calls used the corrected existing `runs/ach-809/target`. Final command `cargo test -p ach-minibar --test opening_security_regressions --target-dir runs/ach-809/target` passed all eight tests with diagnostics removed (2.66 seconds test execution). Correct-edition rustfmt and path-limited diff checks passed. Root owns counted native requalification; this helper constructed no World and made no native calls. Cargo/cache ownership has been returned to root.

Root integration verification: native priority/repair mechanics, focused pure controller/transport/Operations/security tests, source-wide compile and corrected bounded openings are recorded in [ACH-1126 results](../../design-docs/ACH-Protected-Expansion-Results.md). Completed code delivery does not establish a defensive champion; qualification limits and retained failures remain explicit there. No remaining helper source/Cargo/native reservation.
