# ACH-823: actual raid playback exposes unresolved movement defects

Status: diagnosis complete, fixes outstanding. User requested direct visual inspection of the ringed-nest replay at tick 1542, rather than further training or treating objective success as competent behavior. No product/native behavior was changed in this investigation.

Root played both recordings continuously in Chromium at 4x, captured the engagement, and visually inspected 1200, 1280, 1320, 1400, 1542, 1600, 1680 and 1800. The screenshot's recording is `runs/ach-817/final/witnessed-raid-ringed-nest-31-candidate/replay.html` (end 1939); current is `runs/ach-819/ordinary/raid-ringed-nest-31-witnessed/replay.html` (end 1903). All six main blue unit positions and body headings at 1542 are exactly equal in both recordings. The velocity correction changed weapon prediction; it did not resolve the visibly poor locomotion.

## Root causes

1. **A single near-goal Move makes the Rocketeer keep circling.** At tick 1395 it is at `(1942.07275,756.66565)`, heading `7.4217963` radians, with a Move to `(1936.9347,756.51154)` only 5.14 units away. There is no replacement command until 1665 in the old recording. It nevertheless rotates about 1879 degrees during that interval; closest approach is about 0.6645 units. This is not repeated neural tactical decisions.
2. **MiniBAR's completion/drive contract creates the orbit.** `world.rs:4174` passes the front route waypoint at full throttle. `routing.rs:236` returns the exact requested point even when both positions occupy the same routing cell. `world.rs:4331` and `4339` only remove the goal inside 0.5 units. `engine.rs:2715-2758` lacks distance-based braking: it requests full movement speed unless the turn-in-place angle gate stops it. The unit repeatedly turns, starts and brakes around a point it never reaches closely enough.
3. **ACH leaves this failure running in combat.** `UnitWaypointSettler` in `crates/ach-core/src/brains/unit.rs:69` only settles Hold or Withdraw. Kite is excluded. Its existing 18-unit near-waypoint cancellation therefore never clears this five-unit movement demand.
4. **The common engagement rule also causes avoidable turn-away orders.** `platoon_plan.rs:1111` changes every Direct/Pincer squad to Kite when Engaged, regardless of unit movement/mount capability. At 1290 all six receive new Move orders. `formations.rs:185` places each unit at 85% of its own range from the contact. The Shellshocker is already about 530 from the contact, so its 603.5-unit Kite radius commands it backward. Its reverse speed is zero; it turns the hull away, leaving enemies outside the restricted front firing arc. This is separate from the near-goal spinning and was not corrected by fixing target velocity.

## Isolated reproduction

Root loaded the frozen actual Rocketeer definition into the native `CombatStepper`, using the recorded 1395 pose and zero initial speed. One unit, no enemies, no policy, no other commands, flat terrain, no collision partners. In 270 ticks (nine seconds) the unchanged Move produces **1886.40 degrees of turning**, 45.91 units of travel, and a minimum distance **0.664529** from the goal: the same failure as the recording. Clearing the movement order at that already-near pose produces zero turning and zero travel. This is a diagnostic cancellation counterfactual, not a qualified combat fix or claim that 18 units is universally correct.

Reproduce with `cargo run --release --offline --manifest-path runs/ach-823/Cargo.toml --target-dir runs/ach-819/target`. Source `runs/ach-823/src/main.rs`, result `runs/ach-823/isolated-motion.json`, visual frames/playback logs under `runs/ach-823/{old,current}/`; focused helper detail is `runs/ach-823/motion-audit.md`.

Weapon headings alone do not prove shots. Independent firing diagnostics already show the artillery's lost mount-cone time, but this investigation does not invent firing counts from the viewer. Successful target destruction can coexist with broken movement and poor firing uptime. The previous mission/rejection checks were insufficient evidence of sensible execution.

## Priority before more training

Correct native arrival/braking with a source-backed movement regression, then qualify stable combat stopping and release/resume behavior in ACH. Separately replace unconditional all-role Kite with a firing stance that accounts for movement and mount capability. Preserve mission authority, true moving-target lead and original objectives. Judge the result with actual playback, turning/settling measurements and real firing evidence, alongside goals/casualties. Further PPO cannot repair the deterministic native arrival failure. ACH-820's hard-raid feasibility work remains useful, but this common locomotion failure takes priority.
