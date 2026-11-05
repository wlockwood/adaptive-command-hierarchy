# Independent terrain-positioning source review

Scope: frozen `terrain_positioning.rs`, combat-positioner integration, runtime/config integration and tests. Read only; no Cargo, native execution, source edits or training by reviewer. Root owns native probes.

## Findings sent promptly to root

1. **Fallback can stop units instead of retaining their ordinary job.** When at least one refuge is selected, `combat_positioning.rs:913` marks every nonfixed known-class mover as `terrain_touched`. At `:956-980`, failed route/passability validation deletes an allocated position, marks it unplaced and clears its refuge. The command stage at `:1326` then emits CancelOrders. Thus one unit's successful optional refuge can trigger stops for ordinary peers whose baseline allocator goal is statically invalid or route-limited. Also, the second global allocation after rejected refuge restoration can move another previously accepted refuge; that unit is removed rather than receiving an ordinary fallback. Existing two-peer happy-path test does not cover either route-failure or second-allocation displacement. If the desired contract is an optional improvement with ordinary fallback, restore/revalidate an ordinary legal goal or retain the original authorized progress command; do not claim universal no-stall fallback from current tests. Repeated stop on an invalid goal may be the correct safety choice when no legal fallback exists, but it must be distinguished from a complete fallback implementation.

2. **Returned terrain route does not enforce inherited threat/path constraints.** `TerrainPass::reachable` calls `service.route(..., &[])`, retaining only endpoint passability and route length. `geometry_legal` checks request exclusion zones against the direct start-to-goal chord, not every segment of the actual route. A route that detours around blocked terrain can enter a disclosed threat/exclusion ring even though its direct chord does not. Existing final travel-waypoint checks call the same reachability routine and do not close that gap. Validate returned route segments against inherited exclusion/path guards (including the existing allowed escape depth when starting inside a ring), or reject detours that cannot retain those constraints. Passing disclosed threats to the route scorer alone would change cost, not enforce a hard no-entry guard.

## Checks that inspect correctly

- Off is the default, omitted during serialization, and invalid Legacy/Historical combinations are rejected by constructor validation. Runtime configures the positioner before processing. Existing campaign defaults remain opt-out.
- Mission changes and loss of reposition authority clear terrain state. Cached candidates bind unit, owner, epoch, mission, terrain borrow identity, focus ID and bounded focus displacement. Every retained point is rechecked against current height, class passability, region/firing/movement constraints, route length and available deadline travel.
- Per-pass reachability memoization is scoped to an immutable snapshot and uses unit/destination. Candidate route work is capped at 14 attempts per unit with two checks reserved for final validation. Terrain route search itself caps expansions at 65536. Actual worst-case cost still scales with eligible unit count and map size; high-ground enumeration scans the elevation grid for each candidate unit, so this is a finite bound, not a throughput guarantee for hundreds of units.
- Candidate selection uses only own movement facts, disclosed terrain and current legally selected focus data. It does not award high-ground damage/range bonuses. Final allocation must preserve the exact selected refuge coordinate or the request is restored for the second allocation.
- `exclusive` means blocked for at least one other map movement layer, not necessarily blocked for the observed enemy's movement class. The feature is an authored mobility distinction; avoid claiming an enemy-specific sanctuary until such a class comparison is implemented. A high position may still be threatened by ranged weapons.

## Precise additional probes

- Make one successful refuge candidate and a nearby ordinary peer with an impassable ordinary allocation; check that the optional feature does not produce an unexplained perpetual CancelOrders loop when a legal ordinary alternative exists.
- Use three competing refuge requests so restoring one changes the allocation of another; assert either an exact safe refuge or an ordinary legal fallback for every affected unit.
- Place a static wall between a legal direct chord's endpoints so the only body-clear route enters a known superior-force exclusion ring; verify rejection without exposing the unit to that ring.
- Keep focus ID/owner/epoch constant while changing known range, hold state, movement class and mission deadline; verify immediate reevaluation and documented fallback. Current source checks appear to handle these, but native evidence is separate.

No native claim is made by this review. Findings concern untested branches visible in source, not observed failures in root's probes.

## Re-review after fixes and approach support

The initial two findings are resolved in the revised source: ordinary allocation is established first; the terrain transaction restores all original requests/allocation if a refuge is displaced or a newly changed peer fails validation. Unchanged ordinary peers are not subjected to new route cancellation. Actual route segments now enforce inherited minimum firing rings, exclusion rings, movement leash, forward limit and mission region. Intermediate cardinal cell centers may lie outside maximum weapon reach while approaching; final combat stations still retain their useful maximum range. This distinction avoids treating a small outward route quantization step as an illegal station.

New approach support uses only the ordinary current focus or a **current** disclosed contact matching the explicit Raid/Destroy target, bounded position error and mission region. It does not infer enemy profile, strength, range, class or LOS from radar. Approach hops retain inherited guards, an own-range-derived minimum ring, at least 32 units of endpoint target progress on initial selection, bounded route/time/deadline travel, and release on arrival or 330-tick TTL. Consumed peaks avoid repeatedly capturing the same approach waypoint; combat positioning may retain a still-valid hill after approach becomes engagement.

No additional critical blocker found in this final source pass. One small concrete identity issue was sent directly to the implementer/root: the approach arrival/TTL branch initially tested `old.approach` and arrival/age before matching old owner/epoch/focus. A stale expired point could therefore be marked consumed under a new token/focus. Add those identity guards before consuming a point. Native useful selection and actual ordinary-peer progress remain root verification; preserving an already impassable ordinary baseline is compatibility, not a general navigation guarantee.

Final guard recheck: the implementer added owner, epoch, focus ID and bounded focus-position checks to the arrival/TTL branch and a new-epoch-before-expiry regression. Reviewer reread the final guard and confirmed those checks are present. No remaining critical source finding from this review; test/native execution remains root-owned.

## Observer, local search and direct-corridor re-review

Reviewed the final small patch after root's native probes exposed a lost-observer outcome. Current-LOS focus protection caps a sole geometrically useful observer's candidate endpoint to own known sight minus contact error and 16 units. An independent peer must currently be active, healthy and within its own known sight radius; radar-only reach is not substituted. A peer already assigned a terrain destination must also remain geometrically within sight at that destination. This preserves a geometric witnessing opportunity; it does **not** prove terrain-occlusion LOS at every future position and should not be described as such.

High-ground enumeration is now centered on the actual unit, bounded by its existing travel allowance (at most 384), rather than a potentially distant ordinary flank destination. This changes search location without relaxing eligibility or route limits.

The new `TerrainService::segment_passable` is a narrow wrapper over the existing full circular-body `segment_clear`, including static mask and map-bound checks. `TerrainPass::reachable` accepts the exact straight corridor only when that full-body proof, `route_safe` hard minimum firing rings/exclusions/leash/forward guard and mission-region endpoints all pass. Straight segments inside the circular authority region stay within it. Missing classes remain unknown and cannot pass. If direct proof fails, the unchanged global router plus full returned-route validation remains the fallback. The direct path length is exact and inherently meets the detour ratio bound. No hard-ring bypass was found. Root owns the actual coarse-grid regression test execution and final native probes.

No remaining critical source finding in this final small-patch review.

## Tracking summary (2026-10-24)

Status: COMPLETE / REVIEW FIXES VERIFIED. Owner: GPT-6.1 Sol Medium.

[Terrain positioning review](ACH-1070-terrain-review.md); allocation fallback and actual-route threat guards.
