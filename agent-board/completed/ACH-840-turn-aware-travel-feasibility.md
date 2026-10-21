# ACH-840: legal own kinematics and turn-aware travel feasibility

Status: source investigation and proposed bounded design only. No implementation, builds, native probes, model selection or new agents. Current ACH-839 source was not changed. The priority-hint pilot's firing/progress regression is supplied task evidence; I did not rerun that pilot. A lower AoE exposure score alone is insufficient acceptance evidence.

**Feasible first route:** expose optional own heading through the existing owned-data adapter, estimate realized velocity from consecutive legal own positions at the native observation cadence, and use those observations to initialize bounded turn-limited candidate trajectories. Keep the current formation-only scope and all authority/threat checks. This requires no new native mechanics patch. It can address the specific instantaneous-heading assumption, but does not provide a complete native movement model.

## What the APIs actually expose

| Location | Available fact | Meaning / limitation |
| --- | --- | --- |
| `ach-minibar/src/observation.rs::from_observation` | Own `minibar::Entity` and catalog definition after `visibility == Own` and `owner == o.side` checks | Existing legal owned-data supplement; can read hull heading here without looking up enemy truth |
| `minibar/src/world.rs::Entity.heading` | Current own hull heading | `apply_combat_state` copies tactical `UnitState.heading` into the entity after combat movement |
| `minibar/src/strategy.rs::ObservedEntity` | Position, side, identity, health/visibility metadata | No heading or velocity field in the strategic observation itself |
| `ach-core::OwnUnit.speed` | `def.movement.max_speed` | Nominal catalog maximum, **not measured current speed** |
| `ach-core::CombatProfile.turn_rate_degrees` | `d.movement.turn_rate` | Nominal maximum hull turn rate in degrees/second; already available |
| `CombatProfile.reverse_speed` | Catalog reverse speed | Useful capability, not current signed drive speed |
| `minibar::UnitState::velocity()` | Hull forward vector times signed drive speed | Intended navigation velocity; collision response can change realized motion |
| `UnitState::observed_velocity()` | Drive velocity unless `motion_blocked`, then zero | Published target-prediction velocity; **not general displacement-over-time velocity** |
| `World.combat` | Private runtime | Adapter cannot currently call `CombatStepper::combatant` through World; public turret/shot exports do not expose own velocity |

The blocked-target-velocity patch exists at `patches/minibar-blocked-velocity.patch`. `tools/bootstrap-minibar.ps1` includes it among the seven required qualified layers. Current sibling source contains `record_realized_motion` after collision resolution, `motion_blocked`, and the regression `sliding_along_an_occupant_keeps_the_requested_velocity`. I inspected source, not a new bootstrap/build run.

That patch records only whether a ground unit with nonzero drive speed realized essentially no displacement: both per-axis displacements at most1e-4. It deliberately preserves the requested drive vector when a unit slides along an occupant. Therefore naming its `observed_velocity()` result “realized velocity” would be wrong. Aircraft also deliberately retain published drive velocity at map edges. Enemy tactical target-prediction velocity exists internally, but this task does not authorize exporting enemy hidden state into actor observations.

## Coordinates and timing

`minibar/src/model.rs::Vec2` is `(x,z)` in world distance units/elmos. Heading is **radians**: forward is `(cos(heading),sin(heading))`; inverse heading is `atan2(z,x)`. Heading0 points+x, headingπ/2 points+z. Native headings can accumulate outside a single revolution; use wrapped angular differences, not a requirement that raw heading lie in `[0,2π)`.

`SIM_HZ=30`, `DT=1/30` seconds. Native ground turning uses `movement.turn_rate.to_radians()*DT`. Speeds are distance/second; acceleration and braking are distance/second². The ACH episode runner and replay reconstruction call `World::step()`, so adjacent ticks in these qualified hosts are adjacent1/30-second steps. `World::step_seconds(seconds)` increments `World.tick` once for an arbitrary duration, however; a generic host must supply the correct elapsed simulation time rather than assuming every World tick everywhere means1/30 second.

The current execution replan cadence15 ticks is0.5 seconds. Artillery's64.9°/second limit permits only32.45° of hull turning between those commands, explaining why the large alternating avoidance demands cannot happen instantly. Current `steer_travel` instead assumes immediate nominal maximum velocity directly toward the supplied goal over1.25 seconds.

As a checked source-artifact witness from frozen v10 `runs/ach-838/raid-ringed-nest-31-learned-coordinated/replay.json`:

| Tick/unit | Position | Hull heading | Velocity from the preceding native-frame displacement |
| --- | --- | --- | --- |
|375 artillery7301 | `(1368.1292724609375,973.091064453125)` | `-0.2926609516` rad | `(51.705322265625,-15.57861328125)` units/s |
|405 artillery7301 | `(1417.1171875,987.8473510742188)` | `0.8400576115` rad | `(36.04248046875,40.213623046875)` units/s |
|375/405 parked Flash7297 | `(1503.5062255859375,993.8699340820312)` | `0.7231032252` rad | `(0,0)` |

The artillery displacement speeds are about54.00; tiny values above54 reflect quantized recorded coordinates. These are observed average velocities over the last1/30 second, not promises about the next frame.

## Minimal compatible data path

Add an optional `ActorSnapshot.own_kinematics: BTreeMap<UnitId, OwnKinematics>` sidecar with `#[serde(default, skip_serializing_if = "BTreeMap::is_empty")]`. Keep existing `OwnUnit` fields and the fixed learned feature vector unchanged. A minimal entry contains `heading_radians: f32`, optional `realized_velocity: Point2` and its positive `sample_seconds`; velocity is absent before a usable previous observation. This keeps “unknown” distinct from an observed stationary unit. The vector may have negative components and must not be clamped into point/map bounds.

Validation should require every map key to refer to a currently owned unit, finite heading/vector components, and a positive finite sample duration whenever velocity exists. Do not require vector magnitude at most nominal speed: collision displacement and coordinate precision can violate that bound without making the observation false. Large relocation/stale-history cases should invalidate the estimate or mark it unusable for prediction, rather than silently rewriting the observed vector.

`from_observation` can populate heading using the existing own-only lookup. For realized velocity, keep a private previous-pose map in `MiniBarStrategy` and update it in `supply_snapshot`, **before controller polling**. `runner.rs` supplies a snapshot for every side on every native tick, even when the execution tier is not due. Thus the estimator can use adjacent native observations rather than averaging only once every15 execution ticks. Use `(current_position-previous_position)/elapsed_simulation_seconds`; retain full generational UnitId keys, discard dead/missing units, clear on side/episode/reset changes, and handle repeated/nonmonotonic ticks without division by zero or accidental history advancement. `finish` needs no new steering; its final snapshot may omit velocity or use the same estimator safely.

This preserves the existing stateless `from_observation` API and legacy helper callers. Direct replay snapshots may contain heading only unless a replay-local history is explicitly maintained; if estimating there, update history on **every** replay step, including discarded display frames. Do not derive controller input from future replay frames.

Compatibility is precise: new code accepts old snapshots with an empty sidecar; an empty sidecar retains the old serialized shape. Old readers using `deny_unknown_fields` will reject a **nonempty** newly serialized sidecar. This is not bidirectional mixed-binary compatibility. Adding any field to `ActorSnapshot` also requires updating its Rust struct literals; leaving `OwnUnit` untouched avoids its many fixture literals. Source/checkpoint identities must advance for a new experiment; do not rewrite frozen training or retrofit historical observations.

For a missing legacy entry, missing velocity, zero/unknown turn rate, or unusable elapsed-time estimate, retain the old nominal predictor for that unit with an explicit fallback path. Do not interpret absent data as zero motion. A positioner-only previous-position cache is an even smaller alternative, but its0.5-second execution samples are a lagging average and cannot observe turn-in-place hull motion. It is a weaker fit to this failure than the adapter heading plus per-native-tick history.

## Bounded predictor proposal and approximation limits

Replace the straight `Trajectory` used for candidate scoring with a fixed-size piecewise trajectory initialized from current own pose and realized velocity. Recompute desired bearing toward each **candidate actually issued** and cap heading change by `turn_rate_degrees.to_radians()*dt`; do not jump the velocity direction to that bearing at time0. The same observed initial state must seed nominal and candidate comparisons. Use continuous closest approach between synchronized successive path segments, not only distances at sampled knots, so crossings between samples remain visible.

A five-segment polyline at0.25-second steps across the existing1.25-second horizon is a reasonable first bounded approximation to measure. It is not a native-equivalent integrator: turn/turn-in-place thresholds and speed limits can change inside each coarse step. Compare its forecast errors with actual30Hz movement in the small probes. If necessary, retain0.25-second scoring knots but integrate internally at1/30 second (at most38 steps including the shorter final step), or use finer scoring knots near a threshold. Piecewise chords also approximate curved paths, so merely checking their minimum separation is not proof that the continuous native arc clears an obstacle. Keep deterministic stable-ID reservation, explicit no-improvement fallback, and small candidate count. Hysteresis should only resolve near-ties after meaningful progress/clearance scoring, not suppress a much better route for an entire lease.

### Exact native ground-drive update to approximate

The reference is `minibar/src/engine.rs::update_movement` around2715–2802, with `MovementDef` in `model.rs:329` and `approach` in `engine.rs:4885`. These are private implementation functions, not a public API that the adapter can call on arbitrary borrowed World state. The available public small-probe API is `CombatStepper`, its public `combatant(key)` state accessor, and deterministic stepping.

For each native step of duration `DT=1/30` and throttle clamped to `[0,1]`:

1. A stunned unit sets speed tozero. An absent destination, or destination distance below0.5, keeps hull heading, approaches signed speed towardzero by `braking*DT`, then integrates the remaining coast. Do not snap to the goal or instantly erase velocity at arrival.
2. For a destination, set `travel_heading=atan2(goal.z-position.z,goal.x-position.x)`. Reverse is chosen only when throttle ispositive, reverse speed ispositive, and the absolute wrapped **current hull** difference to travel heading exceedsπ/2. Desired hull heading is travel heading+π in reverse, otherwise travel heading.
3. Compute `turn=abs(angle_delta(current_heading,desired_heading))` **before updating heading**. Advance heading toward desired by at most `omega*DT`, where `omega=turn_rate_degrees.to_radians()`, then recompute forward from cosine/sine.
4. `must_brake_to_turn = turn_in_place && turn.to_degrees() > turn_in_place_angle_limit`. Desired signed speed iszero if that gate holds, otherwise `-reverse_speed*throttle` in reverse or `max_speed*throttle` forward.
5. With braking `b>0`, cap its magnitude by `sqrt((b*DT)^2 + 2*b*max(distance-0.25,0)) - b*DT`; with `b==0` the stopping cap isunbounded. If pre-update `turn>1e-6`, also cap magnitude by `distance*omega*0.5`, otherwise that turning cap isunbounded. Preserve the desired speed's sign after taking the minimum of these magnitudes.
6. If desired/current signs differ and both magnitudes exceed1e-6, the acceleration target iszero and braking isused. Otherwise the target is desired speed; use acceleration only when `abs(desired)>abs(current)`, braking otherwise. `approach(value,target,amount)` adds/subtracts `amount=rate*DT` and clamps at the target; it does not overshoot or instantly reverse.
7. Integrate `position + updated_forward*updated_signed_speed*DT`. `accepted_position` can reject the candidate because of terrain, footprint/movement mask or map bounds. Collision separation runs afterward. Those operations are outside the proposed free-space turn predictor; actual displacement can differ from drive integration.

There is **no `MovementDef.turn_in_place_speed_limit` field** in this qualified source. The relevant serialized facts are `turn_in_place: bool` and `turn_in_place_angle_limit: f32` in degrees. The separate distance-times-omega speed cap is computed dynamically as above. A new core field with a similar name must clearly identify whether it means the angle gate or this derived cap; they are different mechanisms.

The exact frozen artillery facts are max speed54 units/s, reverse speed0, turn rate64.9°/s, acceleration24.543 units/s², braking90 units/s², radius17.5, turn-in-place enabled with90° angle limit. A coarse0.25-second step permits16.225° of hull turning,6.13575 units/s acceleration and22.5 units/s braking. These are rate limits, not guarantees that those changes occur: the speed/direction/arrival gates still apply.

The **minimal** heading/rate/realized-speed model remains approximate. Current native ground movement also models acceleration, braking, reverse choice, turn-in-place angle gating, distance-dependent braking/turning speed, terrain routing and collision resolution. Turn rate alone cannot reproduce those effects. At rest, blindly integrating a constant measured speed of zero predicts no movement forever; immediately substituting nominal maximum speed recreates another bad discontinuity. A useful bounded predictor should therefore receive optional catalog movement facts for acceleration, braking and turn-in-place capability/angle, preferably as a default-omitted movement-profile supplement populated from `MovementDef`. Current heading, reverse capability and those facts can approximate startup/braking and the native reverse decision without inventing measured state.

Even then, realized velocity is not native signed drive speed. A pinned unit may have realized zero while its private drive speed remains high; freeing it can produce motion the estimate underpredicts. Exact drive initialization would require a small new **own-only, read-only** World accessor around the private stepper and a separately qualified native export patch. That is an optional fidelity extension, not something the existing blocked-velocity patch already provides. For the first bounded repair, record this uncertainty and qualify blocked/released probes explicitly instead of claiming native equivalence.

The scoring point must match the issued waypoint. Current caller extension lengthens a selected short-horizon bearing; native arrival braking and turning-speed caps depend on destination distance. Scoring a short waypoint and then extending it can change the actual native speed path. Move extension before final trajectory scoring, or re-score the extended candidate with the same legality checks.

Keep `focus.is_none() && !terminal` initially. Preserve stationary/held reservations and every authority, map, movement-leash, forward/pacing and threat-exclusion check. If a candidate path is curved, validate threat clearance against its **segments**, not only the old straight chord. Caller-only constraints must participate before final selection so rejection can try another legal candidate. This still has no terrain/global-route guarantee; native routing can select a different local waypoint around an obstacle or corpse.

## Small probes that can falsify the proposal

Before any full raid or training run, use exact frozen catalog movement definitions in deterministic native `CombatStepper`/small World scenes, with compact results only:

1. **Recorded artillery/parked-Flash approach.** Start from tick375 or405 poses above, reconstruct signed speed consistently with the heading, and compare nominal, failed priority hint, and turn-aware candidates for a short fixed duration. Measure actual closest distance, travel progress, total hull turning, stop duration and command-bearing changes. The predictor must distinguish the commanded direction from the immediately realizable one.
2. **Turn from rest and abrupt90° goal change.** One artillery and one fast ground unit, no enemies/obstacles. Verify angular-rate bounds, startup, braking and position error over the1.25-second forecast horizon. A predictor that becomes stationary forever or moves at full speed on its first step fails this probe.
3. **Blocked, sliding and released mover.** Pin against a stationary friendly, then release the obstruction. Compare displacement history, published `observed_velocity` and native drive velocity independently. This tests the precise blocked-patch semantics and exposes underprediction at release; do not accept a test that merely compares the two differently named drive-vector APIs.
4. **Crossing with a stopped peer and a leash edge.** Exercise opposite-side fallback with full caller constraints, continuous between-knot crossing checks, fixed/held reservations and preserved forward progress. Include a no-conflict parallel control that remains inert.
5. **Legacy/missing data and lifecycle.** Old JSON with no sidecar, first observation, repeated tick, casualty/ID generation change, external relocation, mission/focus/held/terminal transitions, and changed authority. Check deterministic fallback and no invalid/future/foreign-state reads.

Only after those probes support the model, run the existing matched ordinary encounter and Defend/Withdraw controls. Retain target success and timing, losses, all launch participation/counts, progress/stalls, native turn/bearing measures and exposure intervals. The failed priority pilot demonstrates why improving AoE time while destroying firing participation is not a movement fix. No improvement or native-parity claim is established by this feasibility note.
