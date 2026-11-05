# Actionable terrain tactics implementation plan

Goal: make public terrain route choices executable under the existing hierarchy, then expose their measured candidate facts for a separately versioned learned selector. Qualify deterministic headroom before spending another terrain-learning campaign. This continues ACH-1054 and the approved terrain/outpost plan. User authorized autonomous implementation and delegation on October24, targeting at least three hours of useful work. Root began at23:33Pacific; target working window extends to approximately02:33October25. Work advances through implementation, mechanism qualification, review and follow-up fixes rather than waiting for that clock.

Spec: design-docs/ACH-Terrain-Outpost-Plan.md; agent-board/ACH-1054-terrain-choice-learning.md. Existing historical goals and training contracts remain binding. The two live overnight learners keep their frozen binaries/settings/checkpoints and7AM cutoff.

## Scope and ownership

1. ACH-1081 geometry helper owns crates/ach-core/src/terrain.rs and crates/ach-core/tests/terrain_obstacles.rs. Add public TerrainObstacle { center: Point2, radius: f32 }, segment_with_obstacles_passable(class,start,end,radius,obstacles), and route_with_obstacles(class,start,goal,radius,threats,obstacles). Existing route and segment methods retain exact empty-obstacle behavior. Validate finite nonnegative circles and cap obstacles1024. Obstacles represent actor-known own static bodies; hidden enemy occupancy is never supplied. Body/corner/segment safety and NoRoute/SearchLimit distinction remain. Root runs Cargo.
2. ACH-1082 fixture helper owns only tools/prepare-terrain-routing.py, tools/test_prepare_terrain_routing.py and examples/bar-terrain-routing/README.md. Fresh source-backed variable-size/faction cases, train/development split by topology ancestry, threatened choke versus bypass, own-structure obstruction, rough approach/all-terrain access and flat controls. Reuse v3-slope helper, funded resources and existing43-unit catalog; freeze existing stats. Distinguish diagnostics from teaching evidence. Generator runs no native training and never changes historical examples. Root predeclares native matrix after construction review.
3. ACH-1079 performance helper owns crates/ach-train/src/gradient_training.rs and a new focused schedule test file only. Start with per-case activity/timing and an opt-in longest-estimated-work-first schedule retaining canonical result accumulation and original RNG assignment. Defaults unchanged. Provide a bounded proposal before implementing scheduling. No Cargo/native/training by helper. Root verifies arithmetic/checkpoint parity. New source cannot be injected into either live campaign.
4. Claude owns ACH-1073 native elevation-range mechanics (separate sibling source and ACH projection contracts). Read source audit, announce precise source ownership, implement pure schema/query first and report permission/tool limits if any. Coordinate all Cargo/native work with root; no campaign mutation. ACH-1052 outpost analysis is a second independent task once this slice is handed off.
5. Root owns optional terrain_navigation configuration, mission-preserving persistent route executor, structured reports/trace, runtime integration, model-facing candidate feature contract, artifacts/identity and qualification. Defaults stay omitted/off. Initial explicit actions are shortest body-clear route and safer disclosed-threat route; unsupported/unknown evidence never invents passability or enemy range. Actual candidate use retains unit body, own static obstacles, authority, mission key, target, deadline/expiry, final objective, final formation and current fire-target semantics. Intermediate arrival never completes the mission. Existing coordinated spacing checks continue to own final commands. Bound/cache geometry work and invalidate on goal/owner/epoch/map/body changes. Reject harmful route detours using explicit travel/deadline constraints.

## Review focus

- Missing or uncertain map/contact/movement facts fall back safely and remain visibly unknown.
- Shared cells, mixed classes and own structures must not turn a route waypoint into a new clump or permanent blockage.
- A waypoint must never replace a Destroy/Protect/Reach goal or outlive ownership/mission authority.
- Current firing and scout/withdrawal lifecycle must not be overridden by a route preference.
- Work and storage remain bounded at singleton through hundreds, with true native timing rather than configured worker counts as performance evidence.

## Verification sequence

Write regression tests before implementation, observe RED, then focused GREEN. Reuse runs/ach-809/target. Root schedules Cargo in one shared window; helpers freeze source before final checks. Predeclare finite geometry/native comparison inputs and call/capture counts before outcomes. Compare real final goals, resource losses, completion time, issued/rejected actions and candidate selected/reached/blocker facts; preserve failures. Flat/historical controls must retain exact default final hashes. Browser-review selected full captures. Then workspace tests, strictClippy/fmt/release and independent source review. No E3, automatic promotion, live campaign edits or new long learning launch by this plan. If native range mechanics remain unavailable, qualify navigation separately and state that elevated firing tactics remain blocked.

## Progress ledger

- [x] Existing plans and live workers inspected; active learners preserved.
- [x] Geometry with own static obstacles: RED/GREEN and source review; guard-aware connector refinement underway.
- [x] Fresh routing topology generator: five offline tests and eight native construction checks accepted.
- [x] Terrain route execution: lifecycle, final objective, spacing and trace implemented; native regressions remain under active qualification.
- [x] Versioned candidate/action contract: 31-input/two-action optional shared model, seven focused checks.
- [x] Trainer phase timing/scheduling and opt-in initial fusion: canonical arithmetic parity, 73 unit and nine integration checks. Native120-episode comparison preserves14 learning-state fields exactly.
- [x] Finite native comparisons and replay review; regressions and timeouts retained.
- [x] Native elevation bridge and six-unit mechanism checks; full catalog nil bug remains ACH-1090.
- [x] Final checks and implementation checkpoint; remaining sibling formatting differences disclosed.

## Qualification checkpoint, October25 00:30Pacific

- Two39-call routing matrices frozen in runs/ach-1080/native-v1 and native-v2. Every construction accepted; default historical control hashes and summaries equal. Exposed singleton outcomes are mixed: useful development rescue exists but own-structure and flat-control regressions remain; these are not positive training evidence.
- Native replay review plus independent source review identified exclusion-ring path search, splash spacing, cached fallback and irrelevant radar cache churn. Actual RED/GREEN regressions cover those; 19navigation +21obstacle +7guard checks pass at v2. Endpoint connector conservatism near firing annuli remains under active repair rather than weakening mission goals.
- Three-arm finite performance comparison (16train/4dev,8workers,1update,120episodes total) ran on frozen v2 trainer. Whole process walls: baseline5.416s, priority5.239s, fused-priority2.819s; actor/critic/Adam/RNG/best selection/counters exactly equal. Small exposed cases, fixed order and concurrent campaigns limit generalization; no day-scale speedup claim. A review caught warm first-iteration throughput/ETA scope mismatch and helper is fixing reporting.
- ACH1087 readiness report narrows one-constructor→one-mex→first-income→exact-asset-defense bridge. Outpost construction remains unimplemented; distinct source/cancel/accounting gaps and Claude-sized tasks are recorded.

## Final implementation checkpoint, October 25

[Results and replays](ACH-Actionable-Terrain-Results.md) supersede the earlier snapshot. Native v6 crosses all topology/size bands in both partitions: 32 construction checks, 96 complete-match metrics calls, four diagnostic captures and two historical controls. Three Off calls time out; all failures remain visible. The separate v7 repair/inference matrix completes all 31 calls. Three historical controls retain exact hashes and summaries. Larger route results are mixed; neither preference is promoted.

Root observed actual RED/GREEN for late-hold destination convergence, outward/crossing recovery, height-dependent final stations, target identity, uncertain height facts and masked sampling. Final checks include 999 ACH and 641 MiniBAR tests, strict Clippy, six generator tests, source-backed weapon cases and browser playback. ACH formatting is clean; four sibling MiniBAR formatting diffs remain assigned to Claude. Native idle tests distinguish new legrail hull behavior from armart's existing yaw alignment.

The larger 96-episode performance comparison measures 609.30 seconds separate versus 310.84 fused, with all 14 learning-state fields equal. Final v7 small 120-episode requalification also preserves parity, at 6.787 versus 3.194 seconds. New fusion/telemetry controls apply only to new frozen campaigns; both live learners remain unchanged. A 32-worker, 128-case campaign is prepared but not launched.

The next route-learning boundary is explicit: a pure two-action sampler exists, but typed fresh-selection transport, one-intervention credit, separate actor/optimizer/checkpoints and deterministic headroom still precede route learning. Claude jobs cover the export nil fix (ACH-1090), outpost accounting (ACH-1091), route-learning review (ACH-1092) and dense-match profiling (ACH-1093). Frozen binaries/results remain immutable; never inject changes into live learners.
