# ACH-828 fresh integration review

Read-only integration review of the ACH-824–829 working changes above HEAD `1462dad`, performed 2026-10-20. Source files were changing concurrently; findings below identify the implementation inspected at discovery, with root's announced followups distinguished from verified fixes. This review changes only this report. No Cargo build, native mutation, training run, new playback, or assessment/transfer tuning was performed. The concurrent seventh shot-telemetry patch was excluded.

## Verdict

No Critical finding established. Five Important integration defects were found in the initial positioner integration. Root has received each finding; fixes and regression qualification remain root's work. Passing allocator/native unit tests alone do not establish final arrival, withdrawal completion, synchronized approach, or physically safe traversal.

## Important

### I1. Spreading withdrawal stations makes the declared default Reach objective impossible

`CombatPositioner::process` collects withdrawal movement like other movement and allocates globally separated destinations around the raw rally. `runtime.rs::BotConfig::default` sets `arrival_radius = 24`; `OperationsController::order` uses exactly that circle as `SuccessCondition::Reach`. `PlatoonController` computes Reach progress as the fraction of all live mission units currently inside it. There is no Reach-circle constraint in the initial `SlotRequest` construction.

Two points inside a radius-24 disk are at most 48 apart; the positioner requires at least 80. Consequently, two or more units stationed according to this integration cannot all satisfy the default objective. The four-unit `training/withdraw-west-rally.json` has no arrival-radius override and exercises this contract. This is an objective/lifecycle regression, not a native movement approximation.

Regression: run the coordinated withdrawal on a flat safe map with at least two live units, default radius 24, and sufficient time. Require actual mission completion under the unchanged declared objective. Also test the post-completion separated waiting state. Do not silently widen the objective to satisfy a positioning heuristic. Where simultaneous objective occupancy and desired spacing conflict, preserve and expose the actual contract rather than declaring separated endpoints a completion proof.

Status at discovery: sent to root; no fix or integrated completion result independently verified by this review.

### I2. The final movement pass overrides planner Regroup and navigation intent

The initial runtime invokes the positioner after assault navigation, withdrawal navigation, and pacing. The positioner receives only the parent mission and `terminal`; it independently chooses a combat focus for active Raid/Hold/Defend/Delay missions. With a comparable nearby enemy, it replaces each raw destination with a firing-ring station even when the planner deliberately chose Regroup/Assemble because of low strength. The planner's own `select_engagement` correctly excludes Regroup, but this second engagement selector does not share that guard.

Reproduction: active named Raid, fixed Regroup or heuristic weak-force Regroup, rally behind the platoon, and a precise identified combat contact within exchanging range. Inspect final issued destinations, not the planner report: the original integration sends the regrouping units toward the contact's firing ring. A navigation waypoint can likewise be superseded after its safety decision was logged.

Regression: compare final issued movement for Regroup, Withdraw, terminal, support, and assault intents with the upstream intent. Allow station deconfliction around a retained navigation goal without reinterpreting a retreat/regroup as an engagement. Preserve proposal ID, owner, epoch, mission and expiry.

Status: root announced an eligible-unit set based on Assault/Engage/Support and planned regressions. This review has not qualified that followup.

### I3. Endpoint exclusions do not stop a charge through the superior wall

The initial superior-force branch adds enemy range circles to `exclusion_zones`; `formation_slots.rs::legal` tests only the candidate point. Screen orientation is taken from focus toward the original rally, regardless of the unit's present side. A unit already on the opposite side can therefore receive a safe endpoint across the wall while its movement segment runs through the defended circles. Running this after navigation also discards the original safe route choice.

Reproduction: large open map, superior contact at `(1000,1000)`, rally to its west, and the friendly unit to its east but within the focus activation margin. The proposed west-side screen can be outside the enemy range while the direct segment crosses the enemy center. Check minimum distance from the entire segment to every relevant visible armed contact, not just endpoint distance. Include an already-exposed unit that must escape without moving deeper into a range circle.

Status: root announced hard segment-clearance constraints and an outward-only escape case. Those changes and native path behavior are not independently verified here. Terrain routing may deviate from a straight segment and must remain an explicit approximation limit.

### I4. Positioning can release a unit that synchronized approach explicitly holds

`ApproachPacer::pace` represents a hold by replacing `CombatIntent.destination` with the unit's own current position. The initial runtime then passes that proposal to the positioner, which does not know the held set. Any platoon focus causes the held goal to be replaced with a firing-ring station. The pacing report can still claim that the unit is held.

Concrete one-dimensional cohort: enemy at x=1200, enemy range 180; fast unit at x=700, own range 180, speed 100; slow unit at x=200, range 325, speed 20; artillery at x=500, range 710. All are in the pacer's 1000-unit cohort. Fast ETA is 3.2 s versus slow ETA 33.75 s, and the fast unit is outside its own firing range and enemy range plus 40, so pacing holds it. The artillery at distance 700 activates positioning focus using its 710 range plus 48 margin. Positioning then sends the held fast unit to approximately 0.82 of its own range from the enemy.

Regression: execute the composed runtime in Synchronized mode and assert the fast unit's **final issued command and actual motion** honor the hold until release. Passing the pacer's isolated tests is insufficient. Either retain explicit hold authority through positioning or pace the final tactical destinations with consistent goals and reporting.

Status: sent to root; no composed fix independently verified here.

### I5. Allocator-displaced waiting stations are not actually retained across roster loss

The initial positioner retains a previous station only when `old.point.distance(preferred) < 12`. For identical raw waiting/rally goals, every displaced station is at least approximately 80 from that preference and fails this condition. Repeated deterministic allocation masks the missing persistence while the roster is unchanged. Removing the lowest-ID occupant frees its raw-goal slot; surviving units then shift into earlier slots despite their own previously legal, separated destinations remaining available.

Regression: process six identical waiting goals; advance observations to those stations; remove the lowest-ID member; process the unchanged mission/raw goals again; require each surviving legal station to remain unchanged. The allocator's existing survivor test supplies old positions directly as preferences, so it does not test the actual positioner caller. Store enough goal/phase identity to distinguish an unchanged raw goal from a displaced station, while still invalidating stations on genuine goal/authority changes.

Status: sent to root; no caller-level fix independently verified here.

## Minor / bounded followups

- **Separate formation permission:** the initial positioner uses Reposition alone to change final movement into a surround, while `PlatoonPlanner::mode` deliberately preserves Charge/Hold when ChangeFormation is absent. Clarify and test whether offensive reshaping is authorized in this case. Footprint deconfliction and changing the selected formation are different decisions. No owner/epoch/mission/expiry metadata corruption was found.
- **Cancelled units are absent from allocation:** incoming CancelOrders proposals do not enter `movers` and their stations are pruned when other movers exist. A post-Reach latched unit can therefore stand at a point another mover receives as its station. Native collision resolution still applies; the allocator's whole-platoon separation guarantee does not cover that situation. Test mixed stationary cancellations and moving escape/station proposals using actual final spacing. This is distinct from deliberately returning `unplaced` when a bounded search fails.

## Sound changes and limits

- Contact selection uses the legal shared current-contact stream and supplied catalog profiles; no authoritative world-state read was found in the core positioner. Nominal DPS remains distinct from per-hit damage. The square-root health/DPS force score is a heuristic, not a validated combat-outcome estimator; zero/unknown nominal DPS deserves conservative reporting.
- The native arrival patch preserves physical braking/coast and the existing small completion tolerance, and fixes zero-throttle reverse-facing selection. Its source-derived mechanism is consistent with the recorded endpoint failure. This review did not repeat the helper's native qualification or establish complete Recoil navigation parity.
- The turret patch carries an explicit optional script yaw limit, preserves separate firing-cone legality, couples the actual turret pose to hull rotation, rejects unsupported rear aim before yaw/pitch updates, and uses existing parked-hull orientation without replacing a Move order. The armart source guard supports the exported inclusive +/-90-degree limit. Full BOS restoration/scheduling remains an explicitly documented approximation, not an unreported regression.
- The new catalog diff contains exactly one addition: armart weapon 0 `turret_yaw_limit_degrees = 90.0`. I independently checked all **29** preserved curriculum artifact hashes against the recorded provenance: zero mismatches. `python -B tools/test_build_bar_curriculum.py` passed both tests. No old campaign identity was rewritten by this review.
- The bootstrap layered scratch preflight is appropriately conservative about unknown edits in affected source files and preserves unrelated dirty files. No additional blocking bootstrap defect was established from the inspected diff. The telemetry helper is changing the layer set concurrently and was deliberately excluded.

Root's acceptance evidence still needs actual user-visible playback and composed execution observations: unchanged objective completion, surviving stations after roster changes, minimum physical pair spacing and AoE cluster counts, held-unit motion, superior-line traversal, actual armart barrel yaw/shot direction, firing participation, heading churn, target progress and casualties. Report losses and unresolved approximation limits alongside successful checks.
