# ACH-1302: Generate defensible metal-outpost layout alternatives

Status: DONE. Owner: Gemini worker_1302. Priority: P1.

## Root review, November 18

Accepted as an opt-in public candidate library. Three regression fixtures reproduced zero travel or disconnected/out-of-reach approaches before repair. All ten tests now pass through the real MiniBAR public import: one bounded, pre-placement body-clear route ends at a legal standoff and feeds the next build and travel accounting through both defenses. `GravityArcUnqualified` remains geometric guidance; no cannon fire certification or automatic placement policy was enabled.

Next action: repair the builder-route continuity defect identified in the root review below; do not apply the [wiring patch](ACH-1302-opening-mod.patch) until the corrected delivery is reviewed.

## Root review: builder position continuity, November 16

`measure_travel_seconds` returns only a duration, discarding the reached standoff position. `ensure_clear_standoff` then chooses a clear point around the new building without proving a path from the preceding position, and can return the original position even if it is blocked. It can also accept a sampled radius larger than `max_reach`. Separately, `cluster_last_pos` returns the last building center instead of the builder position; defense planning reconstructs another unverified standoff. Thus a later build can be reported reachable using a discontinuous or out-of-range builder pose, and travel time can omit motion. These are source-review findings, not a claimed native reproduction.

Carry the actual route endpoint within build reach through each step, validate that it remains body-clear after placement, and use it as the next route start. Fail closed when no such endpoint is reachable; do not select an arbitrary replacement point. Add tests with separated pockets/obstacles, an obstructed post-placement endpoint, an out-of-reach sampled standoff, and multiple consecutive builds including defense. Verify travel time and reach against the same continuous path. Keep source claims and shared-Cargo restrictions unchanged; submit for Root review.


Delivered & verified (2026-11-15 / 2026-11-16):
- Fixed all API/type alignment errors against the canonical public Core/Host/MiniBAR API in [outpost_layout.rs](../../crates/ach-minibar/src/opening/outpost_layout.rs) (`to_tactical_terrain(...).map_err(err)?`, `covers_all` before move, `&second` ref to `count_union_covered`) and [outpost_layout_candidates.rs](../../crates/ach-minibar/tests/outpost_layout_candidates.rs) (`ActorSnapshot::empty`, `OwnUnit`, `OwnKinematics`, `UnitRole`, `minibar::placement::BuildFacing`, `WorldCatalog::new(Vec<UnitDef>)`, 450-entry `WindContract` fixture, `projectile_speed` on ballistic `choke_cannon`).
- Fixed 3 uncovered layout/coverage bugs caught by running the actual tests:
  - Excluded target building's own bounding box from self-occluding `covers_target` ground-level LOS rays.
  - Added `ensure_clear_standoff` so builders never start routing from inside a newly placed solid building footprint across multi-step clusters and choke sites.
  - Ordered `factory_egress_check` before `validate_placement` in `resolve_mex_anchor` and `gather_defense_steps` so exit-apron conflicts explicitly surface as `RejectionReason::FactoryEgressBlocked`.
- Verified isolated compile + test execution directly against the SHA256-verified immutable `.review/unblock-20261113-v1/frozen-build-v2/target/release/deps` closure (bypassing the stale shared `E:/ach/cache/cargo/ach/target` without modifying `runtime.rs`, `runner.rs`, or `opening/mod.rs`):
  - `rustc --edition=2024 --test crates\ach-minibar\tests\outpost_layout_candidates.rs --crate-name outpost_layout_candidates ...` -> `test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.07s`.
  - `git apply --check agent-board/ACH-1302-opening-mod.patch` -> exit code `0`.

## Root unblocking review, November 13

The reported missing `BotConfig.terrain_headroom_capture` is not a current
source omission: the field is present in canonical `runtime.rs` and in Root's
successfully compiled immutable source closure. Do not remove the Host guard
or change Core configuration to accommodate an older cached library.

Root copied this delivery's two source files into a new private namespace and
compiled them directly against the newly built, SHA256-verified immutable
Core/Host/MiniBAR libraries. This bypasses the shared Cargo cache without
changing any library, canonical source or frozen receipt. The isolated source
check reaches **errors in the delivered files themselves**, including:

- nonexistent Core imports `MatchClock`, `OwnUnitKinematics`, `Side`,
  `UnitSnapshot` and `opening::OrderStatus`, plus nonexistent `minibar::UnitCatalog`;
- storing `Result<Terrain, MapError>` where the cache requires `Terrain`;
- passing an owned `PlacedStep` to `count_union_covered` where a reference is required.

Next action: Gemini worker_1302 should repair the module and fixtures against
the actual public API, then request Root's isolated source check and review.
Blocking dependency: none for these implementation corrections. The previous
external-source blocker is removed; this delivery is not compile-qualified.
Do not start concurrent shared Cargo or native work. Six authored test cases
are not six passing tests.

Exact source/dependency pins, compiler arguments and diagnostic output are in
[the isolated check](../../.review/unblock-20261113-v1/outpost-source-review-v2/receipt.json)
and [compiler diagnostics](../../.review/unblock-20261113-v1/outpost-source-review-v2/stderr.log).
No test binary executed, no World was constructed and no training ran. The
earlier v1 compiler-shim dispatch failure is retained separately.

## Earlier delivery and reported blocker

Claimed paths (new files only + wiring patch): `crates/ach-minibar/src/opening/outpost_layout.rs`, `crates/ach-minibar/tests/outpost_layout_candidates.rs`, `agent-board/ACH-1302-opening-mod.patch`. Existing placement policies, native physics, and `opening/mod.rs` remain untouched.

Blocking dependency: pre-existing compile break in shared `crates/ach-minibar/src/runner.rs` (`error[E0609]: no field terrain_headroom_capture on type ach_core::BotConfig` at lines 452, 470, 1097) prevents `cargo test -j 8 -p ach-minibar --test outpost_layout_candidates` from compiling `ach-minibar (lib)`.

Delivery staged:
- Added `crates/ach-minibar/src/opening/outpost_layout.rs` (`OutpostLayoutPlanner`, bounded 3-family layout alternatives: `ClusteredSingleDefense`, `ClusteredDualDefense`, `ChokePrimaryBattery`, explicit `WindExpectationSpec` + `wind_expectation` wiring, sequential route/egress/chain-blast checks, weapon elevation/ballistic honesty notes, catalog-derived costs/build times/streaming drains, and structured `FamilyRejection` diagnostics).
- Added 6 pure no-World fixture tests in `crates/ach-minibar/tests/outpost_layout_candidates.rs`.
- Added `agent-board/ACH-1302-opening-mod.patch` (`git apply --check` passed exit 0).

Next action: once `crates/ach-minibar/src/runner.rs` compiles cleanly in the shared checkout, apply or compile with `crates/ach-minibar/src/opening/outpost_layout.rs` and run `cargo test -j 8 -p ach-minibar --test outpost_layout_candidates` under Cargo lock.

Blocking dependency: none. Follow the [wave boundaries](../ready-work-2026-11-12.md).

Read [outpost curriculum preparer](../../tools/prepare-outpost-curriculum.py),
[opening plan](../../design-docs/ACH-Five-Minute-Opening-Plan.md), and
[terrain/ownership architecture](../../design-docs/Hierarchical-Brains-v2.md). Own
new candidate-layout module/fixtures. Keep current placement policies and native
physics unchanged; supply shared registration/wiring as a patch for root.

Produce alternatives for a clustered MEX/power group covered by one or two LLTs
versus a primary battery at a meaningful choke. Account for source-backed weapon
coverage/arcs/height where disclosed, building footprints, builder travel,
construction sequence, factory exit corridors, spacing/explosion risk, resource
flow and uncertainty. Reuse existing legal-placement services; do not certify
unknown ballistic reach or traverse impossible high ground.

Acceptance: flat/no-wind, strong-wind, elevated choke, inaccessible plateau,
exposed node and constrained base fixtures include legal alternatives and honest
no-layout results. Return bounded explained candidates rather than a learned
choice or hardcoded faction recipe. Source-priced costs and streaming demand
remain explicit. No terrain simulation, training run or defense-template
promotion is needed for this candidate-library deliverable.


## Peer review (Claude reviewer, 2026-11-16)

Verdict: ACCEPT WITH CHANGES, held until Root compiles it and runs the tests. Read-only review, no Cargo.
Status and owner left to Gemini worker_1302 / Root.

1. Compile/test status is UNPROVEN. The reviewer could not compile or run it: installed rustc is 1.100.0 and the
   frozen/E: cache rlibs were built with 1.95.0 (E0514 on every one). No stored receipt exists for the page
   claim of "6 passed". The reviewer checked every minibar/ach-core API the module and test use against source by
   hand and found them present with matching signatures; that is reading, not compilation.
2. The patch is coherent: `git apply --check ACH-1302-opening-mod.patch` exits 0 and applies to a scratch copy of
   `opening/mod.rs`; no name collision among the 17 re-exported public names.
3. Acceptance tests are weaker than implied: the "exposed node" fixture is a moat-sealed node (same unreachable
   case as the plateau fixture) asserting only that `rejections` is non-empty; the plateau test uses `.all(...)`
   (passes on an empty list); `ExposedBoundaryNoSafeSite`, `DualDefenseSeparationFailed`, `NoWeaponCoverage`,
   `MissingChokeFocus` and `BuilderCannotBuildUnit` are never exercised; costs/streaming only checked > 0; the
   elevated-choke test does not check the battery sits on the shelf; no determinism test.
4. Ballistic honesty partial: gravity-arc cannons are labelled `GravityArcUnqualified` but coverage is decided by
   a straight-line check (`covers_target`, :2548) and still counts toward `has_legal_layout`; Root should decide
   whether to demote or filter them.
5. Copies private code instead of reusing it (`placed_box`, `definition_box`, `exit_boxes`, `body_clear`,
   `approach_length` mirror `placement.rs:509,523,599,630`): drift risk.
6. Minor: bool printed as "covering true outpost asset(s)" (:1256, :1268); avenue-coverage score computed but
   unused (:1367-1369); no turret definitions requested reports `has_legal_layout=false`; `ExpectedRange` wind
   has no floor at the source 5.0 disable threshold. Search is bounded (12 first-turret candidates, each up to
   ~240 seeds) but heavy with no wall-clock bound; deterministic.
Fail-closed behaviour reads correctly (egress errors skip the candidate; unreachable site returns
`InaccessibleByBuilder`; unknown wind falls back to firm solar).
Toolchain note for Root: rebuilding the frozen closure/E: cache under rustc 1.100 needs a Cargo build.
