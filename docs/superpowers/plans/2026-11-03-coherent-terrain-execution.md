# Coherent terrain execution implementation plan

> Continue the approved ACH-1054 scope. Implement in bounded slices; preserve existing controls and frozen evidence. Independent review precedes the shared runtime refactor and new native qualification.

**Goal:** choose Default, Shortest, Safer, Station or explicitly authorized Refuse for one complete movement group at one decision boundary. Choices must share the actor frame, original mission, controlled members, ownership epochs and final obligations. Separate route and station switches do not establish this contract.

**Current prerequisite:** explicit single-unit finite refusal is natively qualified. Accurate own occupancy and formation recovery are being completed in ACH-1048. Existing route experiments still have zero contextual learning headroom. No optimizer is part of this plan.

## 1. Establish the actual candidate boundary

Inspect `runtime.rs`, `combat_positioning.rs`, `terrain_positioning.rs` and `terrain_navigation.rs`. Squad planning, approach pacing and active-defense/withdrawal decisions run once. The fork begins immediately before combat positioning and ends after guarded terrain navigation, before final scheduling/shared fire.

Use an isolated transaction over the positioner and navigator state to construct alternatives without committing rejected candidates' station leases, route caches, ingress state or search cursors. A clone-based implementation is acceptable initially if bounded and measured; it must fork all mutable executor state and commit only the selected alternative. Avoid rebuilding an approximate parallel executor.

Default uses the existing executor configuration unchanged. Shortest and Safer preserve the same station requests and identical search/refresh schedule, differing only in applied route kind. Station uses the existing candidate generator, complete group allocation, lease and guarded movement. Fixed/prequalified/height-dependent commands retain their existing constraints. Other platoons, reserves and builders remain real body reservations.

**Review gate:** settle the exact fork/state ownership and prototype search/clone costs before changing the shared runtime. If an executor has external side effects or cannot be forked completely, expose prepare/commit instead. Do not synthesize several per-unit records into a group choice after commands have already been committed.

Independent source review found two additional mutable stages: `refuge_formation_commands` changes the refuge escape ledger between positioning and navigation, and `progress_recovery` can rewrite commands/state/proposal identities after navigation. The first coherent implementation must explicitly exclude SettleFormation/refuge execution and configurations with progress recovery enabled, preserving their existing paths. Later support requires transacting those states too. Positioning focus, squad quality, selected events and drained witnesses are also selected transaction outputs; rejected candidates must not publish or consume them.

November 4 source review found a further constraint in the real navigator. `TerrainNavigation::Shortest` deliberately does not search the safer route, and `CachedRoute` retains only the selected polyline. Calling the existing navigator twice with different modes would therefore change search work and refresh behavior. The old `TerrainRoutePin` also designates one unit, so it cannot serve as a complete-group intervention.

Prepare the shortest/safer geometry together for every named member under one bounded search schedule, retaining both polylines and one refresh stamp in the opt-in preparation. Then derive the two candidate command/state outputs from that same preparation. A previous selected route must not let one alternative reuse its cache while the other performs an extra search. Keep the legacy cache and all-off path unchanged. Default retains its actual configured pipeline; preparing alternatives must not install their search cursor, caches or witness drains into Default. Add a regression across a second decision frame, since matching first-frame search counts alone misses this cache asymmetry.

## 2. Make candidates refer to exactly the same decision

Add a typed context containing the current actor tick/context, complete original order, exact named movement-group membership, ownership tokens, movement classes and final destinations. Candidate producers receive that context; stale, partial, cross-unit or cross-mission candidates cannot enter the same choice.

Reuse the existing 92-input/five-slot schema. Document group aggregation: concurrent travel time uses the slowest member and longest relevant path rather than summed serial travel; disclosed exposure is aggregated over the same complete member set. Unknown gains and corridor capacity stay unknown. A symmetric clear tube is not a capacity or wave-spacing proof. Unknown body/terrain/route facts mask the affected alternative. Candidate commands must reconcile to the exact paths and allocation actually prepared.

Record no effective choice when admissible alternatives issue the same geometry/commands. No sample is earned by relabeling a cache hit, a hold, identical routes or an intermediate waypoint as a different outcome.

## 3. Execute only the selected transaction

First support deterministic/forced diagnostic selection; keep the option omitted/off by default and reject conflicting old forced settings. Commit only the selected state and proposal batch. Preserve the original mission/goal/deadline/expiry and existing final scheduler/authorization checks. Capture requested, selected, prepared, finally issued and actual accepted identities separately.

Refuse remains masked unless the parent explicitly authorizes every named member and finite duration. Extend the qualified reset lifecycle to the complete group with atomic preparation, exact per-member receipts and observations; one member's acknowledgment cannot ready another. This is real Cancel/clear-fire delivery, not suppression of new movement while old native orders continue. Expiry resumes the original mission. Intermediate station occupation never completes that mission.

## 4. Source checks, then native qualification

Write failing regressions for cross-context composition, partial group evidence, nonselected state leakage, fixed-guard preservation, whole-group reset/ACK boundaries, expiry, unknown geometry and exact all-off parity. Verify route-kind interventions retain identical searches. Measure bounded work on small and larger groups before recommending any broad sweep.

After source review/checks, freeze a new coherent executable/source/asset closure. Register a separate finite native matrix with original final goals, actual pressure, station occupation and participation, resource losses, completion time and failed-case accounting declared before execution. Include a useful station case, a hill decoy, a threatened choke/bypass and larger-group staging. Do not reuse old budgets or infer group passage from arithmetic alone.

## 5. Qualify coordinated staging and learning readiness

Derive the actual formation/body envelope and source-backed wave admission/spacing. Queue and release complete named groups with observed progress and finite aborts; preserve spacing at waiting and destination stations. Native evidence must show useful passage without new clumps or lost parent goals.

Only then revisit ACH-1092 readiness. Require opposing useful preferences/contextual headroom, complete candidate/application evidence and a separate actor/optimizer contract before training. A functioning dispatcher alone does not supply learning headroom.
