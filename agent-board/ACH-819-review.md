# ACH-819 blocked-target velocity integration review

Reviewed the ACH-818 integration against `f099978`: `patches/minibar-blocked-velocity.patch`, `tools/bootstrap-minibar.ps1`, the applied sibling source, and independent all-four-patch reconstruction evidence. This is one fresh review of the bounded correction. No product or sibling edits, fixture/model/stat changes, or commits were made by this reviewer.

## Findings

No blocking correctness defect found in the stationary ground target correction.

1. **Minor: exact stationary-motion boundary differs from Recoil.** In the reviewed sibling `src/engine.rs:2784-2785`, `record_realized_motion` uses strict `< REALIZED_MOTION_EPSILON` for both axes. Recoil `GroundMoveType.cpp:583-590` calls `posDif.equals(ZeroVector, cmpEps)`; `float3.cpp:90-92` delegates to `epscmp`, whose normal implementation in `SpringMath.h:142-143` uses `<=`. `GroundMoveType.cpp:750` supplies horizontal `float3::cmp_eps()`, defined as `1e-4` in `float3.h:838`.

   Exact source-level reproduction: an alive nonflight unit with nonzero drive speed and displacement `(1e-4_f32, 0)` is classified as moving by the patch because `1e-4_f32 < 1e-4_f32` is false. Recoil's normal comparator classifies that displacement as stationary because equality with the epsilon is allowed. Use `<=` and add a boundary assertion, including a sample immediately above the bound. This is a tiny literal boundary mismatch, not evidence explaining the outstanding encounter failures. Root has accepted a single correction pass with RED/GREEN verification; this report reviews the source before that correction.

## Correctness assessment

- `update_movement` captures the origin before any movement branch. Both `CombatStepper::step` and the pooled `TrialWorkspace` path record the verdict after collision separation. They leave drive `speed`, heading, acceleration, braking, navigation, occupancy and weapon constraints intact.
- Live/oracle weapon estimates, standalone exact sensor contacts, world exact target contacts, and intercepted-target move-error speed use the published motion accessors. Freely moving targets retain their drive velocity; the change does not disable ordinary lead. Aircraft are excluded.
- The flag is initialized and reset, retained when the world resends an identical position, cleared by actual relocation, and included in deterministic hashing only when suppressing. The origin is scratch overwritten before each movement pass. No separate origin hash is needed for these paths.
- The remaining raw velocity in oracle guided-projectile `TargetEstimate` construction (`engine.rs:4171`) has no effect: that guidance code reads only the estimate's position and height. It is not a missed functional correction.
- Raw drive reads remain in cloak charging (`engine.rs:637`, `world.rs:1581`), shooter moving-accuracy selection (`engine.rs:3002`), and standalone tactical/air policy features. Those reads can affect their respective behaviors, but extending stationary suppression into them would broaden this published-target correction. They are not blockers or evidence of full BAR/Recoil motion equivalence. In particular, this review does not establish sliding, accumulated sub-epsilon motion, vertical motion, or complete movement-physics parity.

## Verification and limits

Independently ran the already-built reconstructed native test executable with `engine::lead_tests --test-threads=2`: **108 passed, 0 failed**, including all 13 new motion regressions and the surrounding lead, firing, flight, collision, sensor, projectile, reset and determinism checks.

The new direct tests cover occupancy pinning at small/large coordinates, normal/slow/ramping free motion, sliding versus pinning, ordinary idle/destination behavior, first-step/relocation/reset, hash state, standalone contacts, aircraft exclusion and integrated artillery firing in both movement paths. There are no direct new regressions for world-contact publication or intercepted-blocker move-error speed; those implementation call sites were reviewed and are correct. These are nonblocking coverage limits, consistent with the surviving mutation branches.

Read `runs/ach-819/native-qualification/inputs-and-source-hashes.json` and independently recomputed the recorded hashes: the reconstruction and sibling `src/engine.rs`, `src/model.rs`, `src/spatial.rs`, and `src/world.rs` were byte equal, and the patch hashes matched the evidence at review time. The evidence identifies reconstruction from `8994234` with routing, splash, witnessed-destruction and blocked-velocity patches combined. The sibling also passed a read-only reverse-application check for the velocity patch. Bootstrap checks all four patches before mutation and verifies all four afterward; its apply order matches the combined reconstruction. Full native library/binary checks and the matched 72-row candidate matrix are independently owned by the qualification helpers/root; their completion is not asserted by this review.

The original staged sibling `ach/` deletions were left untouched. Root's upcoming epsilon correction changes the qualified source identity and must receive refreshed hashes/tests; no second review is requested.
