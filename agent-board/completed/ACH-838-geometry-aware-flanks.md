# ACH-838: geometry-aware persistent flank prototype

Status: prototype implemented in `crates/ach-core/src/combat_positioning.rs`, with five focused regression tests in that module. Positioner tests pass. The changed preference exposed a real Defend bounded-slot-search miss described below; the root agent repaired it separately in `formation_slots.rs`, and the unchanged coordinated-engagement integration suite now passes 7/7. Root subsequently completed ordinary replay qualification; see [accepted results](../../design-docs/ACH-Geometric-Flanks-Results.md). The implementation helper did not perform those replay evaluations. No ordinary replay, release build, model promotion or frozen campaign change was performed by this task.

## Hypothesis and bounded behavior

The ACH-837 audit identifies a specific avoidable inversion: at tick 1080, the old UnitId-alternating assignment sends four nonambiguous units to the opposite lateral side of the focus-to-rally axis. Flash7297 and Peewee7300 subsequently approach within 26.499793 world units, essentially their summed collision radii. Separated endpoints do not ensure separated approach routes.

The prototype seeds the **entire newly eligible cohort together** whenever the existing focus/mission lifecycle has no cached assignment for a member. It computes signed lateral displacement `L = -axis.z*(own.x-focus.x) + axis.x*(own.z-focus.z)` using only current legal observations. Displacements within one world unit of the axis are treated as centered. New members are sorted by signed displacement, with stable UnitId ties. Among possible negative/positive splits, it first minimizes total flank-count imbalance (including cached survivors), then minimizes the sum of lateral distances assigned to the opposite side. Equal-cost centered splits favor the negative side deterministically.

Within each chosen side, new members closest to the axis receive the first vacant inner ordinal, with stable UnitId ties. Existing cached members keep their side **and ordinal** after displacement or casualties; holes do not renumber survivors. Existing cleanup and mission/focus invalidation remain unchanged. This is a geometric preference followed by the existing legal endpoint allocator, not a claim to solve the full path/slot assignment problem.

Only movers that would enter an existing flank-allocation branch are preseeded: engagement members, not synchronized-held units, with useful front-limited support excluded unless the superior-force branch already requires a screen. The existing range, firing distance, authority, protected-asset leash, lifecycle, stronger-enemy exclusion and station reuse rules remain binding. The same cohort rule applies to all currently eligible mission kinds. Nominal travel steering remains disabled during an active focus; no observation/native schema, unit statistic or mission change was made.

For the five audited lateral offsets `[+83.974, -74.068, +0.162, -58.764, +100.528]` in UnitId order7296–7300, the prototype assigns `[positive, negative, negative, negative, positive]`. Thus all four nonambiguous units keep their natural side, while the near-axis Rocketeer receives a deterministic negative inner slot. Reversing proposal order yields the identical assignment. This removes the old side inversion at the assignment level; actual moving-replay exposure has not yet been measured.

## Tests and integration finding

TDD red was observed: `flank_assignment_keeps_opposite_side_members_from_crossing_the_axis` fails on the old implementation because the first north-side member receives a south-side destination. The prototype passes and the two actual allocated stations remain on their original sides.

The five new tests cover:

- Opposite-side destinations through the complete positioner/allocator call.
- The audited five-member offset pattern, centered deadband, nearest-axis inner ordinal and independence from input order.
- Cached survivor side/ordinal retention after a casualty and displacement across the axis.
- Deterministic centered ties and minimum necessary crossing assignments for a one-sided cohort while maintaining balance.
- Exclusion of held and already useful front-limited support from the cohort.

With `CARGO_INCREMENTAL=0`, `CARGO_PROFILE_TEST_DEBUG=0`, `CARGO_PROFILE_DEV_DEBUG=0`, the latest `cargo test -p ach-core --lib combat_positioning::tests` passes **15/15**. `cargo clippy -p ach-core --lib --no-deps -- -D warnings`, focused rustfmt and diff whitespace checks pass. Focused integration tests pass asset defense **12/12**, combat profiles **3/3**, and coordinated engagement **6/7** before the separately owned allocator repair. After that repair, a fresh `cargo test -p ach-core --test coordinated_engagement` passes **7/7**, including the previously failing test without modifying its assertions.

The failing test is `legacy_defense_cannot_chase_remote_contacts_with_aggressive_selectors`, whose nonempty-destination assertion fails for Charge/Coordinated. An isolated core-only scratch workspace verifies that the committed original positioner passes and the all-mission prototype fails. This is a prototype integration regression, not an unrelated failure or a weakened test.

The test's one long-range member3 has a narrow but legal intersection between the protected-asset leash and its firing annulus. The new inner ordinal changes the bounded allocator's search origin; its existing eight projection passes and 469 finite candidates miss that intersection. Exact failing request:

`preferred=(-376.91034,733.9362); radius=16; boundary_margin=32; firing_limit=((100,400),695.8); minimum_firing_distance=532.5; movement_limit=((1000,400),256); path_start=(200,400); exclusion_zones=[]; fixed=false; forward_limit=None`.

Authority is circle `(600,400), radius700`; map is `(1400,800)`; pair spacing is96; the fixed protected asset is `(1000,400)`. The endpoint **(770,400)** is a concrete legal witness: enemy distance670 lies within `[532.5,695.8]`, asset distance230 satisfies the256 leash and96 fixed reservation, and authority distance170 is below700. No constraint needs relaxation. The root agent owns the generic legal-interior candidate fallback in `formation_slots.rs` and its separate tests. That separate repair now passes the original integration test and its focused legal-lens/disjoint-circle regression. Final behavioral qualification must retain this repair and the original hard guards; no replay improvement is inferred from the passing integration test.

## Limits and next evidence

Balance can force some members of a strongly one-sided cohort across the axis; the one-sided test explicitly exposes that tradeoff. Side persistence also does not guarantee safe transient motion: different ranges/angles can reverse within-side ordering, held artillery can obstruct a route, and moving/changing focus can cause turns. Final allocator displacement can differ from the geometric preference to satisfy hard constraints. The existing cache lifecycle can invalidate assignments when the focus, mission or current mover membership changes; this task did not extend those lifetimes.

Root qualification should compare the same ordinary development encounter against frozen v8, retaining goals/opponent/model/seeds. Report requested-goal success, losses, target damage, shots/firing, progress/turning, unplaced stations, all radius37.5 two-unit exposure intervals and minimum separation by pair. An assignment improvement or lower maximum disk occupancy alone would not establish safe movement or solve the earlier formation-phase nominal-velocity mismatch. No broader engagement travel predictor is enabled by this prototype.
