# ACH-998: unplaced learned raid pawn

Read-only diagnosis, 2026-10-21. No builds, native launches, or source edits.

The learned ringed seed31 pawn 4294967300 encounters **incomplete station search with a persistent stop fallback**, rather than genuine infeasibility of its current allocator constraints. A legal firing station exists on every blocked decision from 960 through 1095. This establishes a correctness/coverage limitation in bounded station enumeration; it does not establish that taking the witness would win or avoid all physical transit problems.

## Exact chain

1. The learned direct plan assigns squad3 Support (displayed requested mode `hold`). Runtime includes `ExecutionIntent::Support` in engagement membership, so this pawn participates in firing geometry despite that mode label (`runtime.rs:1094`, `1320`). Its configuration uses coordinated execution; pacing requires synchronized execution (`runtime.rs:1300`), and no approach-pacing events occur. Thus the pawn is not a paced held unit.
2. At focus acquisition/change, `prepare_flanks` sorts and balances the cohort. Pawn7300 receives side -1 ordinal0, pawn7296 side -1 ordinal1. Their angles are -35 and -65 degrees. The exact observed pawn7296 station independently matches that derivation.
3. At tick960, focus7304 is at `(2426.904053,879.096802)`. The pawn has range180, radius11, boundary margin32. It requests preferred `(2301.745605,957.334595)` with firing annulus135 through176.4 (`combat_positioning.rs:410–429`, `486–500`). This engaged, non-held pawn has no exclusion zones, movement circle, or forward half-plane. Superior ratio is0.76024, so stronger-line exclusions do not apply.
4. Previously reserved station `(2606.796631,885.711609)` is180.014153 from the new focus, outside176.4; preserving it would violate the existing range guard. Old station reuse is therefore correctly rejected (`combat_positioning.rs:473`). At915, when spacing rose96→111, the prior nearer-side station was already displaced to that far-side station; it remained there through945.
5. `formation_slots.rs:139–236` first reserves legal preferences and then searches anchor plus468 radial candidates: 12 rings at spacing111.012565, 6×ring spokes. **Only the anchor lies in the135..176.4 firing annulus.** The anchor conflicts with pawn7296 at `(2357.632568,1009.431885)`. Every other sampled point fails the annulus before pair spacing matters.
6. The circle-overlap fallback (`formation_slots.rs:236–251`) does not fix this. There are only authority/firing circles; their interior witness is the focus center, forbidden by the135 minimum firing distance. This fallback handles circle intersection, not an annulus.
7. The allocator reports7300 unplaced. `combat_positioning.rs:828–831` replaces the intent with CancelOrders and deletes the stored station. The same blind spot repeats on all ten decisions960,975,…,1095. There is no alternate station search or progress-recovery fallback here.

## Feasible witness under unchanged guards

At960, `(2257.658447,895.095215)` is170.000071 from the observed focus, and its minimum distance to **all five other allocated stations** is119.236616, above111. It is inside the map32-margin rectangle and the authority circle. It lies on the approach side and is176.281 units from the pawn's observed position, rather than requiring a station beyond the enemy. Catalog radii are11,15.5,12,15,11,17.5, so111 dominates every radius-sum-plus8 constraint.

The independent annulus sampling found7462–7547 legal points among14400 samples at radii140,150,160,170 for each blocked decision. These are witnesses, not a claim of exhaustive packing or safe engine trajectories. Allocator path checks only attach to exclusion zones, which are empty for this pawn. Physical movement, firing obstruction, avoidance, and future enemy movement still need actual integration validation after a future fix.

Reproduce analysis with `python runs/ach-998/station_geometry.py`. It reads existing evidence, reconstructs f32 geometry, enumerates the original469 candidates, and writes `runs/ach-998/station-geometry.json`. This is a pure Python geometry check, **not a Rust test or engine replay**. Reconstruction is source-backed; preferred request internals are not directly logged.

## Minimal future regression case

Two SlotRequests suffice, map3072×1536, authority center1536,768 radius2100, separation111:

- Fixed lower-ID request at `(2357.632568,1009.431885)`, radius11, margin32.
- Movable request7300 preferred `(2301.745605,957.334595)`, radius11, margin32; firing center `(2426.904053,879.096802)`, max176.4, min135; no exclusions/movement/forward guards.

The current469-point lattice has no legal candidate although the witness above satisfies both requests. The overlap fallback emits the forbidden center. This case can become a small Rust regression test before changing any search. No such test was added or run during the source freeze.

## Cross-case scope

All four existing side0 decision streams were inspected for blocked station reports:

| Run | Blocked report counts | Pawn7300 blocked |
|---|---|---|
| learned-ringed31 | pawn7297:2; pawn7300:10 | 960..1095 every15 ticks |
| baseline-ringed31 | pawn7297:11 | never |
| learned-moderate7 | pawn7299:15 | never |
| baseline-moderate7 | pawn7299:15 | never |

Other blocked units have not been geometrically diagnosed here. Shared moderate behavior and baseline's own blocked reports show that this is an existing allocator limitation exposed differently by trajectories, not evidence that the learned policy alone introduced a source bug. Pawn7300 had valid stations through945; baseline's different geometry avoids this particular blind spot.

## Bounded next step

Keep the frozen replication comparable and record this limitation. Before substantially expanding search, add the two-request regression and extend bounded candidate coverage specifically for firing annuli, preserving the existing legality and spacing predicates. For example, a small bounded angular sample on interior annulus radii, tried only after the existing search, directly addresses the established missing candidates. Establish its explicit work budget and test unchanged hard guards. Do not remove standoff/spacing constraints, force every unit to fire, or reinterpret CancelOrders as proof of necessary safety. A successful station allocation still requires transit and replay qualification.

The independently qualified time/loss benefit remains valid evidence about those measured outcomes. It cannot establish adequate participation or universally improved spacing. This diagnosis is a reason to fix station coverage before a larger training search, rather than reward a no-progress artifact or add reward/mask changes.

Source files inspected (SHA256): `combat_positioning.rs` A91C95FA35CD2A007D202F4A194ED6E1ED15C1A76D48410C0361D93BACBE8564; `formation_slots.rs` AB399CD06CEDF2F54708D313084F2881A00578C510F3EC8E79EB702B5F63B288.
