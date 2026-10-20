# ACH-506 narrow-center RAID control probe

No tested movement intervention passed the named factory-destruction gate, so I removed the staged-bypass implementation and its test. `crates/ach-core/src/brains/platoon_plan.rs` and `crates/ach-core/tests/platoon_plans.rs` now match the Claude 505 snapshot under `runs/claude-505-probe/ws/`; the baseline planner suite passes 25/25.

Four seed-53 native runs failed the RAID objective:

| Probe | Factory HP at tick 600 | Learner survivors | Finding |
|---|---:|---:|---|
| Original coordinated/pincer control | 368/760 | 1/4 | Partial damage after heavy losses; no destruction |
| Centroid tangent bypass | 454/760 | 2/4 | Reached commit at tick 390; too little time to finish |
| Tangent bypass with Hold firing point | 454/760 | 2/4 | Final Hold did not increase damage; Charge pursuit was not the limiting factor |
| Spread-aware own-side lane plus Hold | 510/760 | 1/4 | Safer first approach geometry did not preserve enough force or damage |

All three intervention runs completed 600 ticks with zero rejected engine actions. Full evidence is under `runs/raid-narrow-investigate` and `runs/raid-narrow-investigate-bypass*`. Assessment v1 also reports zero successful destructions for all four seeds across the compared policies.

The current executor contract limits the planner to movement and formation modes: `UnitExecutor::propose` emits no explicit target, and MiniBAR chooses weapon targets automatically. The planner cannot force fire onto the RAID factory or suppress its 220-range artillery. The geometry probe also showed that a route based only on force centroid understates initial spread; adding an own-side lane avoided that simplification but did not rescue the native result. This is a known control-capability/matchup bottleneck, not a successful trainer intervention or a passed regression gate.

## Native map-edge rejection

The transfer-v2 RAID replay exposed a separate actionable boundary bug. The native decision feedback identifies the rejections as `InvalidPosition`: in `runs/platoon-transfer-raid-diagnosis/decisions.jsonl`, proposals 3 and 4 are rejected at tick 1 while their emitted destinations are `(706.91675, 512.0)` and `(738.91675, 512.0)`. The same two units repeat the invalid edge destination, totaling 32 rejected actions. MiniBAR validates positions through `Map::contains`, which requires `x < width` and `z < depth`; ACH geometry's `Point2::clamp` permits equality at map size.

I fixed the final movement boundary in `FormationExecutor::execute` (`crates/ach-core/src/formations.rs`) by clamping to each map dimension's adjacent lower `f32` value. The new native regression at `crates/ach-minibar/tests/platoon_boundaries.rs` reproduces the seed-53 pincer transfer and asserts both zero total rejections and no `InvalidPosition` feedback. It failed before the fix with 32 `InvalidPosition` results and passes afterward.

**Validation:** `cargo test -p ach-core --test platoon_plans` passes 25 tests after restoring the planner snapshot. `cargo test -p ach-minibar --test platoon_boundaries pincer_formation_does_not_emit_map_edge_destinations` passes; it runs the full native 750-tick case with zero rejected actions. No fixtures, runner/runtime, trainer, or MiniBAR files were changed.

## Accepted edge goals can still stall movement

The half-open rejection fix prevents `InvalidPosition`, but it does not make a border goal reachable. A native `World` probe used the southbound fixture's actual tick-165 raider position `(536.9, 462.9)` and issued otherwise identical Move orders to `(389.1115, 511.99997)` and `(389.1115, 480)`. Both actions were accepted and `World::planned_route` retained the requested endpoint. After 180 ticks, the edge-goal unit remained about 22.5 units from its goal, while the inset-goal unit reached about 7.5 units away (normal movement tolerance). This establishes an accepted-but-short movement outcome at the map edge. The complete southbound combat replay also includes enemy pressure, so the observed later death is not attributed to the edge alone.

`FormationExecutor` now aims 32 units inside map bounds where that point also lies within the assignment's 32-unit-inset authority region. If that overlap is empty, it holds a unit at its current location when that location remains authorized and in-map, reports `NoRoute`, and otherwise emits only a constrained point that satisfies both map and mission bounds (or no intent if none exists). This preserves the StayWithin authority; the tiny-region regression checks the blocker and hold fallback. The pincer native regression also asserts emitted learner destinations keep the 32-unit map margin.

**Validation:** `cargo test -p ach-minibar --test platoon_boundaries` passes 3/3, including the native accepted-edge versus reachable-inset movement probe and the seed-53 pincer run. `cargo test -p ach-core --test platoon_plans` passes 25/25. `cargo fmt --check` initially identified formatting in the two owned files; formatting was applied and the boundary suite rerun successfully.

## Native route-cache first-waypoint stall (verified against nav5 development)

Source inspection identifies a deterministic cause for units circling a stale first waypoint. MiniBAR's `RouteCacheKey` in `D:/code/BAR/minibar/src/routing.rs` (`RouteCacheKey`, `RouteCache::get/insert`, `GridRouter::find_route`) identifies a route by movement class, start cell, goal cell, and quantized radius, not exact start coordinates. A fresh route is reconstructed with the exact `request.start` included as its first waypoint (`search_astar`, `raw_path.push(request.start)`). Therefore, two units sharing start and goal cells can receive the same cached waypoint list even though their exact positions differ. `World::advance_ordered_movement` follows/pops waypoints by movement distance, while post-combat cleanup only recognizes a waypoint within 0.5 units (`world.rs` around `advance_ordered_movement` and the `distance_squared(*destination) < 0.25` check). Engine collision separation runs after movement and can prevent two units from occupying the same start coordinate. The route does not replan merely because a unit is blocked by an ally.

A minimal native probe confirmed this without changing MiniBAR: two raiders at `(150,150)` and `(155,155)` received the same Move goal `(300,300)`. Both actions were accepted, but both planned routes began `(150,150)`; the second unit received the first unit's exact start rather than its own `(155,155)`. This is a real cache alias, not the previously suspected 2x2 map occupancy artifact. The recorded nav5 route-probe playback separately verifies the same tick/state hashes against the source episode and shows the `4294967296` unit retaining the cached `(89.42031,84.48095)` first waypoint while collision separation keeps it from reaching the 0.5 completion radius.

An ACH-side mitigation can avoid cross-unit cache aliases by ensuring simultaneously issued routes have distinct goal cells for units that may share a start cell, while keeping each destination inside both map and mission authority. This is only a candidate: formation slot offsets do not guarantee unique goal cells for Charge/Kite intents, and exact grid cell size/footprint constraints should be read from the active map before choosing spacing. A second possible mitigation is to stagger route creation until each mover has left its shared start cell, but it needs a native test because existing cache entries remain. Neither workaround has yet been validated on the nav5 case; a MiniBAR fix would instead preserve the exact-start validity check on cache hits or remove/replace the start waypoint when serving a cached route.

## Narrow-center RAID force-pacing probe

I compared fixed Pincer on the exposed narrow-center assessment scenario at seeds 53, 67, 79, and 97 using an isolated ACH workspace and the patched MiniBAR snapshot. The focused intervention was sensor-driven: both squads staged on the home side beyond the identified long-range gun's envelope and waited for the existing all-squad arrival gate; the guard/line vanguard then received the legally identified artillery contact as its assignment target while the raider/skirmisher squad held just outside range. Once the vanguard closed to 80 units of its staging anchor, both squads advanced with the artillery contact as target; after that contact disappeared, the existing Pincer assault resumed against the named factory.

| Seed | Baseline Pincer: factory HP / artillery HP / learner losses | Guard-front pacing: factory HP / artillery HP / learner losses |
|---:|---:|---:|
| 53 | 760 / destroyed / 4 | 760 / destroyed / 4 |
| 67 | 760 / 7 / 4 | 760 / destroyed / 4 |
| 79 | 760 / 7 / 4 | 760 / destroyed / 4 |
| 97 | 760 / 7 / 4 | 760 / destroyed / 4 |

The correctly target-bound pacing plan destroyed the covering artillery in all four seeds, versus one baseline seed, but all four learner units still died and the named RAID factory remained at full health in every run. This supports a narrow capability finding: legal sensor-driven platoon sequencing can focus the covering gun and improve threat suppression, but this timing intervention did not turn the fixture into a successful or survivable factory raid. The previous anchor-only experiment was not evidence of gun targeting because Charge follows the assignment's bound contact; its native commands still pursued the named factory. Do not promote this plan from the experiment.

Evidence is under ignored scratch outputs `target/raid-pacing-probe/patched-base-{53,67,79,97}` and `target/raid-pacing-probe/vanguard-advance-{53,67,79,97}`. The isolated ACH copy was `target/raid-pacing-probe`; the real fixtures, ACH source, and MiniBAR source were not edited for this probe.
