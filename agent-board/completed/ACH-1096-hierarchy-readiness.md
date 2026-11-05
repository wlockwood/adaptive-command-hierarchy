# ACH-1096: stalled tank trace and hierarchy expansion readiness

Status: SUPERSEDED. Reviewed by Codex on October 30, 2026.

Review disposition: Readiness/trace delivery is complete. The stalled-tank receipt documents default-off navigation rather than proving an enabled terrain-policy failure. Architecture and construction recommendations have explicit later implementation tasks; the page's tests-only outpost boundary is historical and now superseded.

Evidence and validation scope: [October 30 review](../../design-docs/ACH-Task-Board-Review-2026-10-30.md). Delivery closure does not enable an experimental default or establish promotion. Earlier status, owner and source-window notes below are historical.

---

Status: REVIEW. Owner: Codex. October25,2026.

User identified a stalled tank in `runs/ach-1094/result-capture-rescue-parallel-032/replay.html` at tick3374 and requested progress toward multiple platoons/economy/fabrication. This page records diagnosis and the next milestone recommendation, not an implemented multi-platoon runtime.

## Stalled tank: measured evidence

- Unit4294967296 is `legaskirmtank`, movement class `mtank3`, native circular radius20. It reaches its final position `(2287.5637,1293.0858)` in the frame at tick472, stays there through final tick3871 (113.3seconds), and fires zero shots.
- It receives47 native move orders through the capture. Formation/surround stations keep being selected beyond the ridge. At tick3375 the allocated station is `(3260.9771,1061.8004)`; the positioning report's `blocked_units` is empty. That field describes unallocated stations, not proof of traversable routes.
- Both `terrain_positioning` and `terrain_navigation` are absent/default-off in the frozen replay configuration. This is not an enabled high-ground preference choosing the plateau. The frozen ordinary executor emits objective/formation movement without routing around this terrain corner.
- The actual `mtank3` public mask has blocked cells at the ridge lip. A dense half-unit circular-body segment diagnostic rejects the straight segment from the tank to the tick3375 station. A staged detour through `(2240,1344)` and `(2880,1344)` is clear in that public static mask. This is a geometry diagnostic, not native steering/dynamic-occupancy qualification of that route.
- Receipt and repeatable read-only script: `runs/ach-1096/{trace-stalled-tank.py,stalled-tank.json}`. No new native episodes or replay edits.

The next routing repair should qualify minimum necessary route safety and progress reporting independently from high-ground preference or learned route selection. Reuse the existing exact capsule/rectangle TerrainService and mission guards. A passable endpoint is insufficient; validate the approach segment, use a bounded legal detour, and expose persistent failure to the parent. Preserve the failed capture and scaled-route regressions in [ACH-1080](ACH-1080-actionable-terrain.md); do not globally enable the experimental navigator from this trace alone. The ongoing frozen learner is unchanged.

## Verified implementation boundary

| Capability | Current implementation | Missing for expansion |
| --- | --- | --- |
| Multiple squads | Persistent per-squad controllers and member sets inside one platoon | These are not independently assigned platoons |
| Multiple platoons | `HierarchyBot` has one `MissionBook`, `PlatoonController`, planner/context and report/request state; runner has one bot per side | Team-owned mission/platoon registry, unit assignment and transfer, independent lifecycle/planner/execution state, common knowledge and arbitration |
| Operations | `OperationsController::order` creates MissionId1 and can revise the one active order | Objective ranking, simultaneous assignments, reserves and reassignment on reports |
| Factory fabrication | Native factory queue/cancel, resource reservations, cumulative spend, completed release, rally transit and handoff | Multiple competing capability requests, meaningful composition/priority decisions and delivery to a named receiving platoon |
| Economy simulation | Native metal/energy generation, spending, overflow and stalls; existing report counters | Economic investment decisions and attribution to a newly built asset |
| Constructor fabrication | MiniBAR supports Build/placement/construction/extraction; ACH public terrain and builder profiles partly exist | ACH Build/project-cancel mapping, owned builder lease, correlated project/frame/completion feed, attributable income and lifecycle handoff |
| Outpost accounting | ACH-1091 tests-only contract delivered by Claude | Implementation, root module registration and actual serde/workspace validation, then adapter integration |

Source anchors: `crates/ach-core/src/runtime.rs::HierarchyBot`, `brains/operations.rs::order`, `brains/quartermaster.rs`, `contracts.rs::CoreCommand`, `crates/ach-minibar/src/{commands,runner}.rs`. [ACH-1087](ACH-1087-outpost-readiness.md) details construction gaps. Existing source inspection does not qualify native multi-platoon behavior.

## Recommended next runnable milestone

Follow the existing design's **M5 Operations with supplied forces**, then M6 live production/economy. We need not finish every single-platoon tactic before building the larger hierarchy.

1. **Two simultaneous objectives, two independently owned platoons and an available reserve.** Preserve one shared team observation/budget/command arbiter; keep separate mission and planner state per platoon. Begin with deterministic Operations using the existing shared platoon policy. Demonstrate concurrent Raid and exact-asset Defend, reinforcement/reassignment when pressure changes, and no duplicate unit ownership or authority leaks. Compare against a fixed split that never reallocates. Introduce reachable terrain layouts and retain a separate trapped/unreachable negative case.
2. **Connect existing factory delivery to a named receiving platoon.** An Operations request must name its capability need, deadline and recipient. Track native spend, ETA, production release, transit and ownership handoff. Start with one factory job at a time; do not invent automatic free reinforcements or claim composition/economy RL.
3. **In parallel, finish the first construction slice.** One real constructor, one new extractor, first attributable native metal, then protection of that exact asset. Begin with no enemy and a matched no-build control, then add escort/raid pressure. Existing [outpost plan](../../design-docs/ACH-Terrain-Outpost-Plan.md) and ACH-1087 define the lifecycle and negative cases. Broad tech/build-order policy follows later.

This is a bounded architectural extension, not a configuration switch. Full economic strategy/technology planning is further away than a first working extractor. The construction slice can progress independently of the team/platoon runtime extraction if file ownership is kept disjoint.

## Work advanced in this review

Root observed ACH-1091 RED with `cargo test -p ach-core --test outpost_outcome --locked --offline --target-dir runs/ach-809/target`: E0432 unresolved `ach_core::outpost_outcome`, exactly the missing module documented by Claude. Receipt: `runs/ach-1096/outpost-contract-red.log`. Root acknowledged implementation in [ACH-1091](ACH-1091-outpost-outcome-contract.md), releasing the existing two-file assignment. The module has not been registered and no construction capability is claimed passing.

No runtime edits, new native episodes, training stop/restart, frozen campaign changes, commit or push in this review. `runs/parallel-continuation-2026-10-25` was observed running; all prospective fixes belong to a future frozen runtime/campaign. A user preference question about Operations-first versus construction-first is optional; Operations-first is the recommendation from the existing M5/M6 sequence.
