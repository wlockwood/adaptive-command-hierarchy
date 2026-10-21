# ACH-843: approach-ordered displaced station search

Status: bounded prototype implemented only in `formation_slots.rs`, with two focused tests in that module. No release/native/full-workspace build or behavioral comparison was run by this task. Root owns the v10+ordering and physical-forecast+ordering ablations; no improvement is promoted from this source/test result.

## Hypothesis and evidence boundary

The existing allocator tries each ring from its east spoke, regardless of a mover's observed approach. When a preferred station is occupied, that deterministic endpoint preference can send a rear approaching unit past a stationary anchor to an equally available far-side station. Existing endpoint separation does not prevent the approach segment from crossing the anchor's clearance area.

The requested single-mover regression proves this mechanism: origin `(300,620)`, preferred `(500,500)` occupied by a fixed member, pair spacing96, valid1000×1000 map and authority circle centered `(500,500)` radius450. TDD red is observed: old search selects east `(596.0101,500)`. Its direct approach passes only **36.0704** from the fixed anchor. The new ordering selects the unchanged ring's spoke2, approximately `(451.9950,583.1472)`, whose segment clearance is **96.0101**. Candidate radius, coordinates and legal constraints are unchanged; only enumeration order differs. The complete allocator regression asserts west-side selection, segment clearance at least96, no unplaced member and all existing endpoint checks.

Available recorded default Raid seed31 evidence, `runs/ach-838/raid-ringed-nest-31-learned-coordinated/decisions.jsonl`, shows formation-phase artillery station `(1696.0111,874.2960)` and Flash station `(1503.9889,994.2960)` at ticks300/375/390/405/420. These differ from the `(1648,768)` goal in the task's older witness. The log exposes final stations and temporary waypoints, not the raw SlotRequest preference or whether its result came from preference reservation, anchor, ring or lens fallback. Thus it is consistent with a far-forward endpoint/crossing risk but **does not independently prove east-first enumeration caused that particular native station**. The actual native cause and impact remain ablation questions; this task does not invent missing request provenance.

## Exact bounded change

For each ring, generate the exact existing `6*ring` points with the original angles, step radius and rounding bias. If `path_start` exists, sort that ring's points by f64 distance from the observed start, using original spoke index for equal-distance ties. Without `path_start`, preserve the old east-first order. Then run the unchanged hard legality and reservation/separation predicates in that order.

Ring order, the projected-anchor attempt and preferred-station reservation are unchanged. No per-unit rotation, new points, relaxed bounds, widened arrival region or added capacity is introduced. The core search still has one anchor plus468 radial candidates, at most469 checks; the already existing at-most-three lens fallback witnesses remain unchanged afterward. Stable UnitId reservation priority also remains unchanged: this addresses an orientation bias in displaced search, not global multi-unit assignment optimality. Each ring's closest legal candidate is preferred; a farther ring does not outrank an available nearer ring merely because it is closer to the approaching unit.

The second test verifies absent `path_start` retains the east spoke, the approached result stays on the same ring radius, and an already legal preferred station still wins even when it lies on the opposite approach side. Existing strict six-unit/radius128 packing,64-unit/casualty reuse, firing annulus, map edge, stronger-threat, illegal-input, request-order and narrow-lens tests remain active.

## Verification and limits

Using `CARGO_INCREMENTAL=0`, `CARGO_PROFILE_TEST_DEBUG=0`, `CARGO_PROFILE_DEV_DEBUG=0`:

| Focused check | Result |
|---|---:|
| Allocator unit tests | 16/16 |
| Positioner unit tests | 15/15 |
| Asset defense integration | 12/12 |
| Coordinated engagement integration | 7/7 |
| Synchronized approach integration | 14/14 |
| Strict core library Clippy | pass |
| Focused rustfmt / diff whitespace | pass |

These **64 focused tests** establish the search/guard contract. The change is a preference heuristic: nearest endpoints can still have unsafe curved/swept paths, multiple movers can cross, and native braking/turning can diverge from a straight segment. It changes only displaced searches; a legally reserved preferred station remains untouched even if its approach is poor. Full friendly path clearance is not added as a hidden hard constraint.

Root should test ordering alone against frozen v10 before attributing any combined gain to the physical forecast. Preserve requested goals, seeds, opponents, unit statistics and models, and compare target success, losses, timing, all firing participation, transient close-pair exposure and per-pair minimum clearance. Reject an endpoint/spacing improvement that stalls approach or suppresses firing. Neither synthetic clearance nor unchanged final packing proves native safety.
