# ACH-1048 report: scale and armed-support review

Author: Claude, 2026-10-25. Read-only analysis of the preserved ACH-1046 evidence plus source reading. No Cargo build of the ach workspace, no native call, no shared-source edit and no write under `runs/` was done for this task. Every number below regenerates with `python -I agent-board/ACH-1048-evidence.py` from the repository root (it only reads `runs/ach-1046/native/10v40-supported-withdraw-a-default-full/{replay.json,manifest.json}` and the pinned catalog). Frozen inputs and results are untouched. Claims are labeled **proven** (read from the recorded run), **source-verified** (read from code, not yet observed running) or **unproven**.

## 1. Summary

1. **The stranded Rocketeer is a real, undetected stall, not a distance or support problem.** It reached contact with an own HLT at tick 730, stopped moving by tick 882, and stayed 663.8 from the rally for the remaining 2,718 ticks while the nearest hostile was 1,082 away. The command hierarchy never proposed a second command for it, the positioning layer never reported a blocked unit, and the whole withdrawal was scored a failure (`deadline_exceeded`, progress 8/9) because of that one unit.
2. **The router and the physical collision model disagree about clearance around structures**, which explains why the unit was in contact at all (source-verified). It then stayed stopped because its active destination lay on the far side of the HLT body and no order ever times out (proven by the recorded heading plus the engine's heading rules). How that waypoint arose is **unproven**; one recorded field would settle it.
3. **The 10v40 opponent does not "stall in pursuit".** It is a `raid` bot that loses every live contact at tick 518 and then keeps only remembered ghosts. Pressure on the retreat lasts about 500 of 3,600 ticks, so this case cannot show sustained pursuit pressure.
4. **The fixture geometry puts the retreat route through the own HLT screen**: 4 of the 10 straight-line orders pass inside physical contact distance of an HLT.
5. A concrete, small **armed-refuge selection contract** is proposed in section 6; it complements ACH-1044 (escort and release) and ACH-1047 (offline fixture validator) and does not overlap them.

## 2. The stranded Rocketeer (id 4294967302), proven facts

| Fact | Value | Source |
| --- | --- | --- |
| Only command ever issued to it | tick 0, destination (1422.03, 1536.0), 0 later entries in `proposed`, `suppressed`, `order_acks`, `feedback`, `closures`, `deferred` | `decisions` in `replay.json` |
| Speed on approach | 20.28 units per 12 ticks, equal to its 50.7 max speed | frames |
| First contact with own HLT 4294967348 at (1880, 1536) | tick 730, centre distance 30.0 = Rocketeer radius 12 + HLT radius 18 | catalog radii |
| Second body in contact | own Armart 4294967298, about 29 to 31 away over ticks 708 to 780 (radius sum 29.5), side by side in the same lane; it later left (not listed as a neighbor from tick 804) | frames |
| Behavior after contact | position pushed to z 1565.8, heading swings through about 360 degrees, speed decays by half every 12 ticks, no position change after tick 882 | frames |
| Final state | (1863.36, 1560.96), centre distance 30.000 to the HLT, heading 5.300363 rad | frames |
| Final heading | equals the bearing to that HLT (5.300390 rad, error 2.8e-5); the bearing to its destination is 3.198 rad and to the rally 3.179 rad; the next-closest candidate in the whole roster is 0.54 rad off | script section 1 |
| Remaining distance to rally | 663.8 against an arrival radius of 420 | replay |
| Own mission progress | 8 of 9 survivors arrived by tick 918; progress stayed 0.889 with `blocker: execution_drift` until the mission failed with `deadline_exceeded` at tick 3600, `recommended: null`, `feasibility: unknown` | `reports` |
| Positioning layer | zero `combat_positioning` events on side 0 reported any blocked unit during the whole run | script section 2 |
| Threat | nearest hostile 1,082.4 from any own unit from tick 900 on; no combat involved | frames |

The unit also survived (614 of 720 health), so the loss is entirely one of execution, not combat.

## 3. Why the unit was in contact: router versus physical clearance (source-verified)

- `minibar/src/routing.rs` `is_cell_passable` accepts a cell when its centre is free and, for radius above half a cell, when other cell centres within the radius are free. With radius 12 and 16-unit cells the perimeter test only reaches orthogonal neighbours at 16 > 12, so it never rejects anything beyond the cell's own blocked state.
- The HLT footprint is 2x2 cells, blocked-cell centres at z = 1528 and 1544. The first free row centre south of it is z = 1560, which the router accepts. That is also the lane the Rocketeer followed (z 1555 to 1562 on approach).
- At that lane the centre distance to the HLT is 24.0 while the collision model (`separate_unit_pair`, circles) needs 30.0. The overlap is 6.0 units, so contact and a push are guaranteed at x near 1880, and a second body in the same lane (the Armart) removes the room to slide.
- The 16-unit cell size is taken from `WorldConfig`'s default and the runner's `enable_combat(.., 16.0)`; the manifest does not record it, so confirm it before relying on the arithmetic.
- This explains the contact and the lane. Section 4 explains why the unit then stayed stopped.

## 4. Why it stayed stopped (mostly settled, one link unproven)

**Settled by source plus the recorded heading.** A ground unit's heading is written only at spawn or insert and by `turn_toward` toward its active destination (`engine.rs` lines 1721, 2323, 2685 and 2742); collision separation never rotates it. So the final heading, which equals the bearing to the HLT within 2.8e-5 rad, means the unit's active destination lay on the ray from the unit through that HLT's centre when it came to rest. That rules out two explanations I had listed as candidates:

- **Hull-alignment fallback (ruled out).** World gives a zero-throttle destination for hull alignment only when a mount is not a turret or has a yaw limit (`world.rs`, the `KeepPointingTo` branch). The Rocketeer's `MissileLauncher` is `turret: true` with no yaw limit, so that branch cannot apply.
- **Steering at the original waypoint (ruled out).** A unit steering at (1422, 1536) would converge to about 3.2 rad, not 5.30.

**What fits every recorded fact: the unit is pinned by a waypoint it can never reach.** Movement-order waypoints are consumed only when the unit comes within 0.5 units of them (`world.rs`, `distance_squared < 0.25`, then `pop_front`), and nothing at the World layer times out an order that makes no progress. A waypoint at or behind the HLT body cannot be entered, so the unit presses toward it and rests at exactly the contact distance (30.000), speed decaying as collision resolution cancels the motion, and the order never ends. This also explains why no command was ever re-proposed: the hierarchy sees an unchanged active order.

**Unproven: where that waypoint came from.** The replay does not record `movement_orders`, the route status or the commanded destination. Candidates are a smoothed route whose clearance check has the same radius weakness as section 3, or the endpoint of a `Partial` route: `rebuild_movement_order` calls `find_route` with `allow_partial(true)`, keeps a `Partial` route's waypoints and discards its status.

**One record settles it:** per tick, for this unit, the front and length of `movement_orders`, the last `RouteStatus`, the commanded destination and throttle, and the engine's `motion_blocked`. A single re-capture of this case with that record added would do it. It needs root's native window and disk (the existing capture is 271 MB); it is not requested here. Whatever the origin, the stall class is real and independent of it: an unreachable waypoint plus no progress timeout.

## 5. Findings, ranked

**F1 (high): no stall detection or recovery anywhere in the hierarchy.** One unit stalled for 2,718 ticks (90 s of game time) with no hostile within 1,082, and nothing noticed. The data the detector needs is already in the legal snapshot: own positions every tick and the active order. The platoon did report `execution_drift` for the mission and at least one squad stayed at quality 0.0 in every sampled record from tick 600 to 3000 (I did not map squads to units, so I do not claim that squad held this unit), but nothing classified a stalled unit, changed an order, or put a recommendation in the mission report. Under the whole-roster Reach contract this converts "9 of 10 preserved, 8 of 9 survivors home" into a failed mission (see ACH-1044 on roster-scoped obligations).

**F2 (high): router clearance is smaller than physical separation for any unit adjacent to a structure footprint** (section 3). This is a default-behavior change if fixed in the router, so it needs a declared runtime identity or an opt-in option.

**F3 (medium): the opponent produces no sustained pressure after tick 518.** Evidence: the opponent's contacts go from `{radar 5..10, line_of_sight 1..4}` to `{remembered 4}` at tick 520 and stay that way until the end; its `combat_positioning` has `focus: null`, phase `formation`, `enemy_to_own_power: 0.0` from tick 600; the force settles at centroid (3128.8, 2034.4) by tick 1500 and does not move again; its mission progress is 0.0 until it fails with `evidence_unavailable`. The gap to the nearest own unit is frozen at 1,082.4 from tick 900. Total hostile launches in the case: 6 from 6 units. This is the designed behavior of a raid bot that has legal ghost contacts only; it is not a tracking bug.

**F4 (medium): the fixture geometry routes units through the own HLT screen.** HLTs sit at (1200,1536) and (1880, 1236/1536/1836), i.e. a screen 680 east of the rally and outside the 420 arrival radius, with 300 between structures. For the 10 combat units, the minimum clearance of the straight line from start to destination against any HLT (centre distance minus contact distance) is:

| Unit | Clearance | Note |
| --- | --- | --- |
| Rocketeer ...302 | -30.0 | line runs through the HLT centre; this is the stranded unit |
| Armart ...298 | -23.2 | the second body in the contact |
| Pawn ...299 | -19.3 | arrived (106.9 from rally) |
| Rocketeer ...297 | -17.2 | arrived (112.5) |
| Flash ...300 | +17.4 | arrived |
| the other five | +26.6 to +78.8 | arrived |

So 4 of 10 depend on the router finding a detour; 3 of those 4 made it, and the one that did not was the one whose line passes through the centre.

**F5 (low): support contribution is unmeasured because the pressure vanished.** The structures launched 3 times in total; with no sustained attack that says nothing about armed refuge value. Do not describe this case as evidence that withdrawing toward armed structures works.

**F6 (info): what this review did not cover.** The 20v20 Raid is not re-analyzed beyond the root summary (448 versus 329 launches, all eight fast units lost despite objective success). The opponent's `sensors` entries read `sight 0.0, radar 0.0` in the manifest; I could not tell from the recorded configuration whether that means "no override" or "no sensors", so the radar contacts above are described as recorded, not as a sensor-configuration claim.

## 6. Smallest runtime follow-ups for root, ordered by cost

1. **R1 observability (no behavior change).** Record, per tick for each own unit with an active order: `movement_orders` front and remaining length, last `RouteStatus`, commanded destination and throttle, and `motion_blocked`. Settles section 4 and makes every later stall diagnosable. Test: the record is absent when the option is off and the default hashes are unchanged.
2. **R2 stall detector at the unit tier, legal data only.** Flag a unit when it has an active move order, is farther than the arrival tolerance from its goal, and its displacement over a declared window is below a declared epsilon, excluding intentional holds and in-formation waits. Output a typed `StalledUnit{unit, since, touching: [bodies within contact distance + margin]}` into `combat_positioning.blocked_units` and the platoon status (`blocker: stalled_unit`, with a recommendation) instead of `execution_drift`. Declare the window and epsilon before running; do not tune them on this one case.
2b. **R2b World-level order progress timeout (smallest engine fix for the stall class).** If the front waypoint of a movement order has not been consumed and the unit's realized displacement over a declared window is below epsilon while it is within contact distance of an obstacle, drop that waypoint and rebuild the route from the current position with the corrected clearance (R4), or end the order with a recorded `Stalled` status that is surfaced to the caller instead of being swallowed. Keep the old behavior selectable so historical hashes still reproduce. Test: a unit whose waypoint lies inside a static body must either reroute or report `Stalled` within the window, never rest indefinitely.
3. **R3 bounded recovery.** On detection, when touching an own structure issue one short clearing move along the contact normal to a point with the full contact distance of clearance, then re-issue the original destination so the router replans from there. Cap attempts; after the cap escalate to Operations as `StalledUnit` so a roster-scoped release (ACH-1044) can decide, never a silent sacrifice.
4. **R4 router clearance consistency (root-owned, default-changing).** Make routing clearance at least the circle contact distance to a structure footprint, or add a configurable margin, and add tests for radii 11, 12, 15, 17.5 against a 2x2 footprint in the adjacent lane. Keep the old behavior selectable so historical hashes still reproduce.
5. **R5 fixture validator.** In the scale-fixture generator, reject or flag any unit whose straight-line order passes within contact distance of an own structure unless a clear detour of at least that clearance exists. 4 of 10 in ACH-1046 would have been flagged. Also keep armed structures out of the corridor between spawn and rally.
6. **Pursuit.** Pick one and declare it as a new arm, never an edit to the existing opponent: (a) a search behavior that continues toward a ghost's last known position with a declared timeout and radius; (b) a radar or air-sight asset on the retreat route for the opponent; (c) a persistent-contact scripted opponent for pure teaching-pressure fixtures. Report `pressure_ticks` (ticks with any live hostile contact) and hostile launches after a declared tick, and qualify a case only on a threshold declared in advance.
7. **Scale-aware deployment.** Derive structure positions from force size instead of fixed offsets: station capacity at 96 spacing inside the arrival circle is 1, 6, 12, 18, 25 per ring at r = 0, 96, 192, 288, 384 (62 within 384), which comfortably holds 9 to 40 units; the binding constraint is the corridor, not the arrival disk. Place the armed screen on the flanks of the straight route with at least `2 x largest unit radius + spacing` of clear width.

## 7. Armed-refuge selection contract (proposal, not implemented)

Today Operations uses an authored rally; all own mobile Combat units are leased into one platoon, so independent mobile relief cannot be claimed (unchanged from ACH-1047). A runtime refuge choice should be a typed assessment, parallel to ACH-1044's `RescueAssessment`, built only from the legal snapshot:

```text
RefugeCandidate {
  id, position, kind: ArmedStructure | MobileCombat,
  weapons: [{ range, damaging, ground_capable, manual_or_stockpile }],   // legal profile facts
  health_fraction, observed_at
}
RefugeAssessment {
  mission, roster_revision, observed_at, evidence_expires,
  candidates: [{
    candidate,
    covers_arrival_disk: Covered | Uncovered | Unknown,   // one damaging range disk contains the whole disk, as in ACH-1047
    covers_entry:        Covered | Uncovered | Unknown,
    station_capacity:    { fits, needed },
    route:               KnownClear | Blocked | Unknown,   // public terrain + own occupancy, with R4 clearance
    exposure:            Unknown | Bounds                  // no probability unless a calibrated model exists
  }],
  recommended: Option<candidate id>,
  no_useful_support: Option<Reason>   // NoArmedFriendly | ArmedButUncovered | CapacityInsufficient | RouteBlocked | ExposureUnknown
}
```

Rules: an unarmed structure, a radar marker, a role or a name never qualifies (ACH-1047 semantics); missing weapon facts stay `Unknown`; nominal range certifies geometry only, never fire, survival or arrival; unknown enemy identity or movement class is uncertainty, not permission for a hidden lookup; reassess when a candidate is destroyed or disabled, with hysteresis so the destination does not flip every cadence; Operations must emit `no_useful_support` explicitly instead of silently using the authored rally, and a Withdraw with no useful support is a separate decision for the parent, not a failure of execution. Tests: each `no_useful_support` reason; radar-only and factory-only rejection; partial versus full-disk coverage; destroyed-candidate reassessment; no flip-flop inside the hysteresis window; byte-identical behavior when the contract is off.

## 8. Unknowns and limits

- Where the unreachable waypoint came from (section 4) is unproven; R1 resolves it. The existence of the stall class does not depend on the answer.
- The router arithmetic assumes 16-unit occupancy cells.
- The hostile launch count and the 3 structure launches come from the root capture summary; I did not re-derive them.
- Nothing here changes any frozen input, result, objective or label. The old ACH-1043 results stay diagnostics.

## 9. Codex takeover: P0 offline armed-definition export (November 2, 2026)

Implemented only the approved P0 from [ACH-Armed-Refuge-Progress.md](../design-docs/ACH-Armed-Refuge-Progress.md): [export_armed_definition_table.py](../tools/export_armed_definition_table.py) and [its pure tests](../tools/test_export_armed_definition_table.py). The exporter invokes the existing `armed_support.validate_armed_support` definition aggregation and `_weapon_fact` per mount; it does not create a second eligibility model or change the helper. Output preserves definition/weapon source facts, exact source path/version/bytes SHA256, helper/exporter hashes, and eligible/rejected/unknown reasons/ranges. Unsupported catalog schemas are refused explicitly; absent requested definitions and unsupported/missing weapon facts remain unknown. Manual-fire/stockpile mounts remain UNKNOWN and contribute no eligible range, exactly as the helper requires. Paralyzer/interceptor-only and air/sub-only definitions remain rejected.

CLI: `python tools/export_armed_definition_table.py --catalog CATALOG.json --out NEW-table.json [--definition NAME ...] [--source-db RAW.json]`. The output path is exclusive and an existing file is never overwritten. Optional raw database bytes/version metadata are pinned separately; their derivation relationship to the catalog is explicitly UNVERIFIED. The actual catalog's `game_version` is a source claim, not independently verified upstream history.

The [four-definition source-backed example](../runs/ach-1208/armed-definition-p0-example.json) uses the existing wind-inputs catalog (SHA256 `e92377097eff2e496a5e3f9e556b232c4e5fa3be482ecb1fae24c4e3eb17c096`): armllt eligible nominal range 430, armguard eligible nominal range 1220, armrad and armlab rejected explicitly unarmed. Example SHA256 `d50ea609ad27605a15bc7b21178a7aaac3189eda5f9f5518b6d28d987084bbe4`. These facts confer no current health, readiness, coverage, route, ownership/release, firing or rally-choice authority.

RED: focused exporter test import failed before implementation (`ModuleNotFoundError`). GREEN: `python -m unittest test_export_armed_definition_table test_armed_support` from `tools` passed 23 tests in 0.037 seconds; scoped diff check passed. Synthetic tests cross-check actual helper outputs, including mixed supported/unknown mounts, EMP/interceptor/air/sub exclusions, manual/stockpile readiness, malformed facts, missing definitions, role-only false positives, source pins, deterministic ordering and exclusive output. No Cargo, Rust edit, native process, World, optimizer, outcome read or budget mutation occurred. Runtime table loading, current observation assessment, refuge choice, recovery/application and native qualification remain open. [Durable P0 handoff](../runs/ach-1208/armed-definition-p0-handoff.md).
