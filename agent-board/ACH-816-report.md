# ACH-816 report: bounded artillery firing-orientation feasibility

Status: DONE (Claude sub-agent). Scratch only under the ignored tree `runs/ach-816/` (about 30 MB after cleanup; the single Cargo target dir was `runs/ach-809/target`; at most three worker processes ran at a time). No product source, ACH-815 material, sibling MiniBAR, fixture, frozen campaign or input, model weight, other run directory or Git state was changed. Nothing was committed. Unit names were resolved through `asym/units.json -> units.names`: Shellshocker = `armart`, Pawn = `armpw`, Blitz = `armflash`, Rocketeer = `armrock`, Centurion = `armwar`, Bot Lab = `armlab`, Tick = `armflea`. Field meanings come from `asym/UNIT_FIELD_GLOSSARY.md` (`maindir`, `maxangledif`, `turret`, `tolerance`, `hightrajectory`); where it did not cover a mechanism the consumer source is cited below.

## 1. Verdict

**The orientation wait is real, source-backed and caused by the executor's own movement. A supported, bounded, cancellable actor-side workaround exists and it works mechanically. It does not clearly improve outcomes, it needs new own-unit facts, and the larger share of the measured delay is a MiniBAR model effect that should be fixed or validated first. Do not integrate the prototype now.** Evidence strength: strong for the mechanism and the replay verification; strong that the "range" gate is mostly a model artifact inside MiniBAR (unvalidated against Recoil); weak (one geometry, four scatter seeds, no held-out fixture) for any claim about the prototype's effect on outcomes.

1. **What happens (both selected-model raid traces, SHA `c1f4d116`).** The squad switches from Charge to Kite at tick 1290. The Kite stand-off is `0.85 x 710 = 603.5` elmos from the focus contact (`formations.rs:184-186`); the Shellshocker was at 530, so the executor sends it 73 elmos *backwards*. The Shellshocker cannot reverse (catalog `reverse_speed` 0), so it turns its hull 180 degrees in place and drives away with its back to the enemy, overshoots the stand-off point by 15 elmos, and stops with the hull pointing at 184 degrees. Every enemy contact is east of it, so every contact is directly behind the hull (bearing -173 to -176 degrees) and outside the mount's front hemisphere (`max_angle_difference` 180 means +-90 degrees about hull-forward). It stays stationary and reloaded, with contacts 559-620 elmos away (range 710), for 118 ticks until the formation executor happens to re-issue a Move 19 elmos east at tick 1545, which turns the hull; the first launch is tick 1587. Moving away and retaining that facing therefore does leave real, available firing time unavailable: 253 of the 276 pre-launch ticks (seed 31) and 225 of 268 (seed 43) have the selected target in the rear hemisphere, and during the 122/109 native "cone" ticks there was a front-hemisphere enemy inside range on only 1/0 of them (counting hidden truth), so changing the target would not have helped.
2. **Orientation is only part of the delay, and not the largest part.** Of the 276/268 ticks, the native counters attribute 122/109 to the cone, 108/113 to range, 32 to pitch and 14 to yaw. The "range" ticks are not geometric: on all 108/112 of them the real target distance (median 587/623) is inside the 710 range. The engine's lead-adjusted aim point is 790-959 away because the *published velocity of the target* is its stuck-at-maximum `speed` field (54 elmos/s for the red Shellshocker, 101 for the red Blitz), while its position does not move: on 79/108 and 92/112 of those ticks the published velocity is above 20 while the target's displacement is below 10 elmos/s. The red units are pressed against their own factory (MiniBAR keeps `unit.speed` when a step is rejected). With target lead removed for the blue side only (measurement counterfactual), the first launch is at tick 1323 on both seeds (delay 44, only the 44-tick pitch slew), because the shell is fired before the Kite retreat can swing the hull. With only the mount arc removed (open-fire control) it is tick 1407 on both seeds (delay 48-96).
3. **The only supported way to turn a hull is a Move.** MiniBAR turns a hull only while a Move destination exists (`engine.rs:2699-2715`); an Attack order does not turn a turret-mount hull (`world.rs:4082`, only `!w.turret` weapons steer the hull to the target); ACH-507's Attack lease is safe but only changes target focus (and suppresses automatic fire), so it cannot be a facing action. There is no pure "face this way" command in `StrategyAction` or in BAR's command set. The smallest supported action is therefore a replacement of an already-staged final-stand-off Move by a point at most 6 elmos further toward the contact the weapon would take, followed by the existing `CancelOrders` once the mount can fire. That keeps the stand-off point (the unit never ends closer to the contact than stand-off minus 6), the region and map bounds, mission authority, death/target-loss release and the scheduler as the single command writer.
4. **Measured effect of that action.** On the diagnosed raid (seeds 7, 19, 31, 43; the first two are scatter-only variants of the geometry): first launch 1610 -> 1460 on average (delay from first valid target 295 -> 145; the open-fire bound is 70), whole-run cone ticks 172 -> 69, Shellshocker launches 3.2 -> 4.2. Actions +2.5 per episode (134.5 -> 137.0), command churn unchanged (28.5), rejections 0, replay hashes verified. **But goals go from 4/4 to 3/4 (raw and qualified):** seed 31 ends with the Bot Lab at 39.7 of 2900 HP (1.4%) at the deadline; baseline killed it at tick 1937 of 1980. The open-fire control fails the same seed the same way (38.8 HP left), so this is a chaotic shift in who shoots the factory when, not a cost of the nudge itself, but it is a real marginal failure and I report it as such. Blue HP lost 469 -> 525. On the two original hard raids (`raid-crossfire`, `raid-open-road`) the nudge never starts and the states and actions are bit-identical (0/4 goals before and after; they remain hard failures). On five authored cannon geometries it shortens nothing at the first launch (46 ticks in every case; the first Move turns the hull before the pitch is ready) and trims whole-run cone ticks in four of five (299 -> 191, 269 -> 209, 259 -> 192, 275 -> 270, 213 -> 213) with identical goals and factory-kill ticks.
5. **Recommendation** (section 8): do not add an actor-side turn action. Ask root to (a) validate the stuck-speed target velocity against Recoil and, if it is a MiniBAR defect, fix it in MiniBAR (it removes the larger delay), (b) decide whether MiniBAR should model Recoil's idle/attack-order hull steering for turret mounts, which would make the orientation wait largely disappear without any actor input; and only if neither is done, (c) re-test the nudge after exporting hull heading and mount arc as first-class own-unit facts, with held-out fixtures that contain restricted mounts.

## 2. Inputs and verification

- **Model and inputs.** `models/platoon/coordinated-ppo-2026-10-20.json` and `runs/coordinated-training-final-eval/candidate.json` both hash to `c1f4d116a0cea567...`. Fixture `bar-platoon-curriculum/development/raid-ringed-nest`, seeds 31 and 43, frozen catalog and map `runs/coordinated-combat-training-2026-10-20/frozen/inputs`, Coordinated execution for both sides. Replay inputs: `runs/current-status-review/best640-firing.json` and its siblings.
- **Replay verification.** The scratch harness (an ACH-813/809 tree at commit `69a1b72` plus scratch patches; the Coordinated path is unchanged by them) re-runs the exact episodes. For both seeds all 1980 state hashes are identical to the recorded `raid-ringed-nest-{31,43}-candidate/referee.json` and to `best640-{31,43}-hashes.json`, and the run digest, state digest and action digest equal `best640-{31,43}-native.json`. Every one of the 100 scratch episodes in `out/raids.jsonl` and `out/cases.jsonl` replayed with matching hashes and 0 engine rejections. The tracing diagnostics are read-only and unhashed (the baseline digests are unchanged with tracing on).
- **Claims checked rather than trusted.** `best640-firing.json` waits 276/268, gates 122/109 cone, 108/113 range, 32 pitch, 14 yaw, blockers null: reproduced exactly. "Source-backed front hemisphere": confirmed (section 4). "Zero friendly obstruction": confirmed (no friendly state for the Shellshocker). "Range gate 108/113": the count is right, but its meaning is not distance (section 3.2).

## 3. Diagnosis

### 3.1 What the hull, the target and the commands did (seed 31; seed 43 is identical until the launch)

| Ticks | Hull | Movement | Selected automatic target and range | Commanded movement | Native gate |
| --- | --- | --- | --- | --- | --- |
| 1155-1289 | about +10 deg, facing the enemy | advancing at 54 | none until contact | Move to (2392, 816) at 1155 (Charge advance) | none |
| 1279-1307 | 10 -> 47 | braking | red Shellshocker at 530 | Kite at 1290: Move to (1744, 714), 73 elmos behind the unit; re-issued at 1305, 1350, 1365 | range (lead) 29 ticks |
| 1308-1332 | 49 -> 101 | turning in place | red Shellshocker at 530 | same | range, pitch 16 (target still in front until about 1331) |
| 1333-1426 | 103 -> 184 | driving away | red Shellshocker, then Blitz at 559-573 | Move to (1738, 730) at 1395 | range 44, pitch 16, yaw 14 (target switch 1393), cone 20 from 1407 |
| 1427-1544 | 184, stationary at (1723, 729), 15 short of the Move point | stationary | Blitz / Pawn 577-620, bearing -173 to -176 deg | none re-issued (scheduler suppresses an unchanged destination, `scheduler.rs:41-49, 68-98`) | **cone** about 98 ticks, range 6 |
| 1545-1586 | 184 -> 93 | turning, then moving 19 elmos | red Shellshocker at 623 | Move to (1742, 731) at 1545 (the Kite point followed the contact) | range (lead) 38 (from 1545), cone 4 |
| 1587 | 93 | stationary | red Shellshocker at 623, bearing -88 | none | **launch** (4 launches, damage 469, all of it on the factory by the end) |

Gate counts before the first launch, native (matches `best640-firing.json`): cone 122, range 108, pitch 32, yaw 14 (seed 31); cone 109, range 113, pitch 32, yaw 14 (seed 43). Cross-tabulated by where the selected target was relative to the hull (entity positions):

| Seed | Pre-launch ticks | Target in rear hemisphere | of which hull moving / stationary | cone ticks: target in rear / moving / stationary | range ticks: real distance <= 710 | range ticks with phantom target velocity |
| --- | ---: | ---: | --- | --- | ---: | ---: |
| 31 | 276 | 253 | 94 / 159 | 119 of 122 / 20 / 102 | 108 of 108 | 79 |
| 43 | 268 | 225 | 68 / 157 | 107 of 109 / 20 / 89 | 112 of 112 | 92 |

Full output: `out/diag-tables.txt` (from `diag_tables.py`). The dependency chain is: the phantom target lead delays the first launch past tick 1290; the Charge-to-Kite switch then swings the hull away; the cone then binds. With the lead removed the cone is never reached (the unit fires at 1323, still facing the enemy).

### 3.2 Why the "range" ticks are not range

For `oor` ticks the harness recorded the engine's own numbers. Seed 31, ticks 1284-1578: actual target distance 530-623 (range 710); aim-point distance 721-1049; lead 105-477 elmos; published target velocity 54.0; the target's displacement 0 (for example the red Shellshocker stationary at (2343.6, 786.8) throughout ticks 1110-1350, 59.5 from its destination (2400, 768), which is the Bot Lab's own centre, with `speed` field 54.0). Source: the published contact velocity is `unit.velocity() = forward * speed` (`model.rs:990`, `world.rs:3982-3986`); the movement step does `if desired_vector.length_squared() < 0.25 { continue; }` without touching `speed` (`engine.rs:2699-2701`) and keeps the old position when `accepted_position` refuses a step (`engine.rs:2742-2749`), so a unit pressed against an obstacle keeps its commanded speed; the lead is then `target + v * flight_time * predict_speed_mod` for a 4.7-second arc, the aim point leaves the 710 range circle (`engine.rs:2999`, `4032-4077`, `3039-3049`). Over the whole seed-31 episode the red Shellshocker had a published speed above 20 with no displacement on 991 of 1664 ticks and the red Blitz on 1079 of 1497; the red Centurion and Pawn never did. **I cannot say whether Recoil does the same.** `CGroundMoveType::UpdateOwnerPos` also sets the owner's velocity from the requested speed vector before collision resolution (`GroundMoveType.cpp:3527-3529`), so a blocked unit may also read non-zero there; this needs a check against Recoil before it is treated as a MiniBAR defect. Engine physics were not changed; the controls are measurement counterfactuals only (`ACH816_NO_LEAD`, `ACH816_FREE_CONE`, side 0 only).

### 3.3 Factory-versus-combat target choice, attributed separately

MiniBAR automatic acquisition is "nearest current contact inside any weapon range" (`world.rs:4106-4150`). The Shellshocker's selected target during the interval went red Shellshocker -> Blitz -> Pawn -> red Shellshocker; each switch restarts the 14-tick yaw slew (seed 31 tick 1393, 14 ticks). First launch seed 31: at the red Shellshocker (combat); seed 43: at the Bot Lab at tick 1627, because the nearest combat unit (red Shellshocker) was in the lead-out-of-range state, dropped out of the contact set for one tick, and the factory became the only target in range; its first launch at a combat unit is tick 1968, 341 ticks later. This is a selection effect (nearest-first), not an orientation effect: every contact, factory included, was on the same side of the hull. In the cone window no enemy lay inside the front hemisphere (seed 31: 1 of 122 ticks; seed 43: 0 of 109), so target substitution could not have removed the cone wait and none was tried.

### 3.4 Launch and movement summary, selected-model baseline

| Seed | Launches (tick, target, range) | Gate ticks over the whole run | Hull rotation in the run |
| --- | --- | --- | --- |
| 31 | 1587 red Shellshocker 623; 1717 Bot Lab 618; 1847 Bot Lab 531; 1977 red Centurion 592 | cone 122, range 156, pitch 32, yaw 14 | 690 degrees |
| 43 | 1627 Bot Lab 660; 1838 Bot Lab 551; 1968 red Centurion 605 | cone 226, range 113, pitch 32, yaw 14 | 1070 degrees |

Seed 43 has 117 more cone ticks after its first launch: a second hull swing before launch 2 at tick 1838.

## 4. Command and weapon semantics (file:line)

MiniBAR is the sibling checkout at `12c6356` (`D:/code/BAR/minibar/src`); Recoil is `RecoilEngine/rts/Sim`.

- **The mount.** BAR `armart.lua:126, 130-131, 144-145` (`turret = true`, `turretspeedx/y` 40/110, `maindir = "0 0 1"`, `maxangledif = 180`); `hightrajectory` at `:15, 116`. Recoil: `maxAngleDif` is the full-width arc, half-angle cosine stored (`UnitDef.cpp:39-42`); turret mounts are checked against the mount axis, fixed weapons against the hull (`Weapon.cpp:886-907`); `onlyForward = !turret` (`WeaponDef.cpp:572`). MiniBAR: `weapon_mount_allows_target` (`engine.rs:3528-3571`), half-angle `max_angle_difference * 0.5`, axis `main_direction`, evaluated against the hull heading and the lead-adjusted aim point (`engine.rs:3127`). The gate order in the stepper is range (`:3039`), ballistic solution, yaw (`:3115`), pitch (`:3116`), cone (`:3127`); a high trajectory does not remove the cone. So a "range" tick can hide a latent cone tick (104 of the 108 seed-31 range ticks have the target in the rear hemisphere).
- **How MiniBAR turns a hull.** Only while a Move destination exists: `engine.rs:2699-2724` (heading steered toward the destination, turn-in-place above 90 degrees at the catalog turn rate 64.9 degrees/s, reversing only when `reverse_speed > 0`, which is 0 for the Shellshocker). With no destination the hull is not steered (`engine.rs:2685-2697`). For weapons, `world.rs:4082-4084` turns the hull toward a target only if the unit has a non-turret weapon.
- **Command effects** (`world.rs:2368-2395, 2450-2458`; unchanged since ACH-507): `Move(Replace)` removes the attack order and sets the route; `Attack(Replace)` clears movement; `Attack(Append)` keeps movement; `Cancel{Orders}` clears movement, goals and attack. ACH-507's verified lease interface (0 rejections in 48 runs) keeps current-LOS-contact focus inside 0.85/0.92 of range and clears it before native chase; it changes target focus and, while it holds, suppresses automatic acquisition (`world.rs:4039-4043`); the unbounded Attack control was harmful. Neither turns a turret-mount hull in MiniBAR, so the lease is not a facing action. The adapter additionally refuses a target without pursuit authority (`ach-minibar/src/commands.rs:36-40`) and `UnitExecutor::propose` always emits `target: None, pursuit: false` (`brains/unit.rs:35-36`).
- **Single writer and suppression.** `Scheduler::drain` rejects an out-of-region destination (`scheduler.rs:27`) and pursuit (`:30-34`), and suppresses a Move within 4 elmos of the last accepted one (`:41-49, 68-98`). That suppression is why the idle, rear-facing Shellshocker is never re-ordered: the formation's destination has not changed. `CoreCommand` has only `CombatIntent`, `QueueProduction`, `CancelProduction`, `CancelOrders` (`contracts.rs:492-511`). The existing `UnitWaypointSettler` (`brains/unit.rs:48-117`) already replaces near-station Moves with `CancelOrders` for Hold, which is the precedent for the stop used here.
- **What real BAR does differently (source reading, not run).** An idle Recoil mobile unit auto-generates an internal attack order on an in-range target (`MobileCAI.cpp:34, 348-350, 1175-1275`); `ExecuteObjectAttack` then, if the weapon could fire when the hull faced the target (`CWeapon::TryTargetRotate`, `Weapon.cpp:1185-1245`), stops and calls `KeepPointingTo` (`MobileCAI.cpp:708-768`; `GroundMoveType.cpp:3135-3170`), which steers the hull so the weapon's main direction faces the target. So Recoil would most likely turn an idle Shellshocker toward an in-range contact by itself, and MiniBAR does not model that for turret mounts. This is the most likely reason the 118-tick stationary rear-facing wait is a model effect rather than a BAR behaviour. Recoil's automatic target choice is also not cone-aware (`Weapon.cpp:763-765`). BAR's `armart.lua:23` sets `movestate = 0` (hold position), which I did not model.

## 5. Legal input/action contract and the prototype

**Question:** is a cancellable, bounded facing or focus action possible without chasing past the stand-off point or bypassing command authority? **Answer:** yes, as a bounded replacement of the already-staged Move; no, as a dedicated turn order (none exists, and I did not invent one).

**Legal inputs already available:** own position, range, health (`OwnUnit`, `observation.rs:53-63`); current shared contacts with position and error; legal armed-enemy profiles; the order's region, deadline and `Reposition` deviation; the formation executor's own destinations.

**Added own facts (scratch observation boundary; this is the complete list).** For each own unit whose weapon mount is a restricted turret (`max_angle_difference < 359` on a non-shield, non-manual turret weapon): (1) hull heading in radians (`atan2(z, x)` convention of the adapter positions), (2) mount axis relative to hull-forward in radians, (3) mount half-arc in radians. They are computed in `work/crates/ach-minibar/src/observation.rs` from the world entity heading and the catalog weapon, and published each snapshot into a process-global registry keyed by (side, tick) (`ach_core::publish_own_facing`); nothing else is exported and none of it is hashed. Units without a restricted mount publish nothing, so the stage is inert for them. A real adapter would put these on `OwnUnit`; the prototype avoids touching that struct. **No unit-name or role test exists** (`unit_names_never_matter`); no hidden enemy state, referee data, trajectory data, or target substitution is used.

**Action contract.** One post-processor stage (`work/crates/ach-core/src/brains/facing.rs`, hooked in `runtime.rs` after the staged proposals, off by default, enabled by the scratch parameter `face=1`) may modify a staged `CombatIntent` for a unit only when all hold: the unit has a restricted mount; the command is the unit's final stand-off station (within 8 of the executor's goal, never a navigation waypoint); the mission has `Reposition` authority and is before its deadline and expiry; the unit is within 24 of its station; the nearest precise (error <= 48) current contact within the unit's range, which is the contact native automatic fire would take, is outside the mount arc minus 5 degrees; at least 90 ticks have passed since the unit's last nudge. Then:

1. The Move destination becomes the point 6 elmos from the unit's position toward that contact, shortened so the destination is never closer to the contact than (stand-off point minus 6), and discarded if the step is below 4.5 (the scheduler would suppress it), the destination leaves the region minus 32 or the map inset, or it is within 20 of another own unit. A first nudge is never farther than 24 + 6 elmos from the executor's station by construction; in every episode where it ran it was at most 8.1 elmos from it (3.6 in the diagnosed raid).
2. The same replacement is held while the executor's station stays within 12 of where it was (so the scheduler sees no change and the unit does not turn back).
3. When the mount can fire at the contact (or nothing is in range) the Move is replaced by the existing `CancelOrders`, so the mover cannot circle the sub-turning-radius nudge point (a first version without this stop made the authored rear case spin the hull continuously; the stop removed it).
4. The latch is dropped when the station moves more than 12, the unit is more than 54 from its station, the mission key changes, authority or lifecycle lapses, or the unit dies. Contact loss needs no release: with nothing blocked the unit is simply stopped. A stopped, blocked unit within 12 of its nudge point may be re-nudged after the 90-tick dwell, still inside the same bound.

Command identity (id, owner, epoch, mission, `valid_until`) is asserted unchanged; the scheduler remains the only writer and still applies its own region, lifecycle and ownership checks.

**Tests.** `cargo test -p ach-core --test facing`: 17 pass (rear contact nudged within the bound; front contact, unrestricted mount, missing facts, disabled, waypoint commands, travelling unit, out-of-range or blurry or remembered contact untouched; unit names irrelevant; unit already in front of its station not pushed past the bound; illegal and crowded destinations rejected; hold, stop and dwell behaviour; station-move release; deadline and no-authority inert; determinism). The whole `ach-core` suite (261 tests, including the ACH-809/813 ones) passes on the scratch tree, re-run on the final code. `python mutate_face.py` applies 12 mutations (no stand-off clamp, step bound x3, no legality check, no crowd check, no dwell, blocked ignored, no settle gate, no deadline gate, no latch drop, no range filter, never cancel, both waypoint guards removed); all 12 are caught. One dead safety check (an enemy-envelope test that cannot bind for steps of at most 8) was removed rather than kept as decoration.

## 6. Results

Controls on the diagnosed raid (all measurement counterfactuals for side 0 only, scratch engine): **open-fire** = mount arc removed (`ACH816_FREE_CONE=0`); **no-lead** = target velocity lead removed (`ACH816_NO_LEAD=0`); **both**. Raw = `outcome.success`; qualified = raw, requested mission kept and 0 rejections (the evaluation rule in `ach-runner/src/platoon_eval.rs:91-95`; the survival clause applies to WITHDRAW only).

### 6.1 Diagnosed raid, per seed (`raid-ringed-nest`, selected model c1f4d116, frozen inputs)

| Seed | Variant | First valid target | First launch | Delay | Pre-launch cone / range / pitch / yaw | Launches | Goal raw / qualified | Blue losses | Blue HP lost | Factory dead | Actions | Churn >64 | Rejections |
| --- | --- | ---: | ---: | ---: | --- | ---: | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 7 | baseline | 1279 | 1628 | 349 | 117 / 175 / 44 / 13 | 3 | yes / yes | 1 | 512 | 1916 | 133 | 29 | 0 |
| 7 | facing | 1279 | 1473 | 194 | 41 / 96 / 44 / 13 | 4 | yes / yes | 1 | 526 | 1901 | 135 | 29 | 0 |
| 7 | open-fire | 1279 | 1355 | 76 | 0 / 32 / 44 / 0 | 5 | yes / yes | 2 | 691 | 1890 | 136 | 29 | 0 |
| 7 | no-lead | 1279 | 1323 | 44 | 0 / 0 / 44 / 0 | 4 | yes / yes | 1 | 845 | 1842 | 171 | 23 | 0 |
| 19 | baseline | 1311 | 1599 | 288 | 118 / 113 / 43 / 14 | 3 | yes / yes | 1 | 478 | 1911 | 136 | 33 | 0 |
| 19 | facing | 1311 | 1471 | 160 | 41 / 62 / 43 / 14 | 4 | yes / yes | 1 | 644 | 1901 | 139 | 33 | 0 |
| 19 | open-fire | 1311 | 1370 | 59 | 0 / 16 / 43 / 0 | 5 | yes / yes | 1 | 519 | 1906 | 131 | 27 | 0 |
| 19 | no-lead | 1279 | 1323 | 44 | 0 / 0 / 44 / 0 | 4 | yes / yes | 1 | 497 | 1912 | 152 | 33 | 0 |
| 31 | baseline | 1311 | 1587 | 276 | 122 / 108 / 32 / 14 | 4 | yes / yes | 1 | 410 | 1937 | 135 | 23 | 0 |
| 31 | facing | 1311 | 1447 | 136 | 40 / 50 / 32 / 14 | 5 | **no / no** | 1 | 410 | not by 1980 (39.7 HP left) | 137 | 23 | 0 |
| 31 | open-fire | 1311 | 1407 | 96 | 0 / 50 / 32 / 14 | 5 | **no / no** | 1 | 410 | not by 1980 (38.8 HP left) | 137 | 23 | 0 |
| 31 | no-lead | 1279 | 1323 | 44 | 0 / 0 / 44 / 0 | 4 | yes / yes | 1 | 1192 | 1818 | 160 | 29 | 0 |
| 43 | baseline | 1359 | 1627 | 268 | 109 / 113 / 32 / 14 | 3 | yes / yes | 1 | 477 | 1925 | 134 | 29 | 0 |
| 43 | facing | 1359 | 1448 | 89 | 41 / 2 / 32 / 14 | 4 | yes / yes | 1 | 518 | 1906 | 137 | 29 | 0 |
| 43 | open-fire | 1359 | 1407 | 48 | 0 / 2 / 32 / 14 | 4 | yes / yes | 1 | 518 | 1906 | 138 | 29 | 0 |
| 43 | no-lead | 1279 | 1323 | 44 | 0 / 0 / 44 / 0 | 4 | yes / yes | 1 | 1041 | 1860 | 145 | 29 | 0 |

(The "both" rows are in `out/final-tables.md`; they equal no-lead on every seed except 43, where blue loses a second unit.)

### 6.2 Means over the four nest seeds

| Variant | First launch | Delay | Pre-launch cone ticks | Whole-run cone ticks | Whole-run range ticks | Launches | Goals raw / qualified | Blue losses | Blue HP lost | Factory dead | Actions | Churn | Rejections |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| baseline | 1610 | 295 | 116 | 172 | 147 | 3.2 | 4/4 / 4/4 | 1.00 | 469 | 1922 | 134.5 | 28.5 | 0 |
| facing nudge | 1460 | 145 | 41 | 69 | 151 | 4.2 | **3/4 / 3/4** | 1.00 | 525 | 1903 | 137.0 | 28.5 | 0 |
| open-fire (arc removed) | 1385 | 70 | 0 | 0 | 142 | 4.8 | 3/4 / 3/4 | 1.25 | 535 | 1901 | 135.5 | 27.0 | 0 |
| no-lead (phantom velocity removed) | 1323 | 44 | 0 | 330 | 0 | 4.0 | 4/4 / 4/4 | 1.00 | 894 | 1858 | 157.0 | 28.5 | 0 |

The nudge recovers about two thirds of the orientation-attributable first-launch gain (150 of 225 ticks; seed by seed 155, 128, 140 and 179 against open-fire gains of 273, 229, 180 and 220). No-lead is the largest lever and also raises blue HP lost (894, earlier engagement), which I did not investigate.

### 6.3 Hard-failure and unaffected fixtures (selected model, seeds 7/19/31/43)

| Fixture | Variant | Goals raw / qualified | Target damage | Blue losses | Blue HP lost | Actions | Nudge starts | States and actions vs baseline |
| --- | --- | --- | ---: | ---: | ---: | ---: | ---: | --- |
| `raid-crossfire` | baseline | 0/4 / 0/4 | 0.01 | 1.00 | 0 | 41.0 | - | - |
| `raid-crossfire` | facing | 0/4 / 0/4 | 0.01 | 1.00 | 0 | 41.0 | 0 | identical |
| `raid-open-road` | baseline | 0/4 / 0/4 | 0.32 | 4.00 | 1470 | 122.0 | - | - |
| `raid-open-road` | facing | 0/4 / 0/4 | 0.32 | 4.00 | 1470 | 122.0 | 0 | identical |

Both hard failures stay failures and are untouched (no restricted-mount unit settles with a rear contact in range in either), so the nudge neither hides nor repairs them. Training/development fixtures only; no assessment or transfer fixture was run.

### 6.4 Authored cannon cases

BAR catalog and map, a Shellshocker at 461.5 (its Charge stand-off, `0.65 x 710`) from an unarmed Bot Lab at angle theta around it, default hull heading +x, a Pawn and a scout, `coordinated`, seeds 7 and 19 (`gen_cases.py`). `front` = theta 180 (Bot Lab dead ahead); `oblique-front` = 120 (60 degrees off the nose, inside the arc); `oblique-rear-a/b` = 60 / -60 and `rear` = 0 (Bot Lab 120 / 120 / 180 degrees off the nose). The open-fire column uses a catalog copy in which only the Shellshocker's `max_angle_difference` is removed (`cases/catalog-free-mount.json`, authored scratch input, no engine change).

| Case | First launch (all variants) | Whole-run cone ticks: baseline / facing / open-fire | Launches: baseline / facing / open-fire | Factory dead: baseline / facing / open-fire | Goals (all variants) | Actions (baseline / facing) | Rejections |
| --- | ---: | --- | --- | --- | --- | --- | ---: |
| front | 46 | 299 / 191 / 0 | 3.0 / 4.0 / 5.0 | 577 / 577 / 577 | 2/2 raw and qualified | 20 / 19 | 0 |
| oblique-front | 46 | 269 / 209 / 0 | 3.0 / 4.0 / 4.0 | 550 / 550 / 541 | 2/2 | 21 / 20 | 0 |
| oblique-rear-a | 46 | 259 / 192 / 0 | 3.0 / 4.0 / 4.0 | 555 / 555 / 554 | 2/2 | 25 / 24 | 0 |
| rear | 46 | 213 / 213 / 0 | 4.0 / 4.0 / 4.0 | 611 / 611 / 557 | 2/2 | 20 / 20 | 0 |
| oblique-rear-b | 46 | 275 / 270 / 0 | 3.0 / 3.0 / 5.0 | 630 / 630 / 570 | 2/2 | 21 / 21 | 0 |

In these cases the first Move turns the hull before the 44-tick pitch slew finishes, so no orientation wait exists at the first launch and the nudge has nothing to fix there. The later cone ticks come mostly from the Kite retreat, during which the unit is moving at full speed with its back to the enemy; a settle-time nudge cannot act on a moving unit, which is why it recovers only part of them. I could not author a case that isolates a settled rear-facing unit through the supported fixture schema (a Hold mission did not hold the unit still), so the isolated mechanism is demonstrated only by the diagnosed replay and the unit tests.

## 7. Limitations (read before using any number)

- **Few, near-deterministic fixtures.** The effective sample is one development geometry (`raid-ringed-nest`) in two seed pairs whose seeds only change projectile scatter, five authored geometries, and two hard raids where the nudge never runs. Deltas of one factory kill, 18-40 ticks of kill time, or 56 HP are noise-sized here; the seed-31 goal flip is a 40-HP, 43-tick margin. There is no held-out fixture and nothing was tuned on one, but the 6-elmo step, 24 settle radius, 90 dwell and 5-degree margin were fixed before the measurements and not swept; the stop-on-facing rule was added after the first version circled in an authored case, so that part is post-hoc.
- **MiniBAR is an approximation.** The cone wait itself may be largely absent in real BAR (section 4, last bullet, source reading only). The stuck target speed may or may not reproduce in Recoil. Nearest-first targeting, a flat map and a launch-time friendly test are MiniBAR choices (ACH-813).
- **Counterfactual controls change a trajectory.** Open-fire and no-lead are scratch engine switches for side 0 (measurement only). They change who fires when, so their goal and HP columns are not comparable to a product change; they bound the first-launch delay, nothing more.
- **Scratch harness, not the product tree.** The harness is the ACH-813 scratch tree (commit `69a1b72` plus scratch patches, not the current product commit); the exact hash match on both selected-model traces is what shows the Coordinated path is equivalent for these runs. The ACH-811 production pacer was not used.
- **The prototype's observation boundary is a side channel.** The registry is process-global and assumes one episode per process; a product version would put the three facts on `OwnUnit` and bump the schema.
- **Not examined:** units other than the Shellshocker (all other catalog units have unrestricted mounts, so the stage is inert for them by data, not by name); Hold-position (`movestate = 0`) semantics; why no-lead raises blue HP lost; whether a Kite stand-off that does not retreat when already inside range (a stand-off semantic change) would be better. I did not change any of those.

## 8. Recommendation (bounded)

1. **Do not integrate the facing nudge and do not add a turn order.** There is no supported dedicated turn command; the only available mechanism is a Move bounded to a few elmos, it needs three new own-unit facts, and on the one fixture where it acts it halves the first-launch delay yet leaves outcomes unchanged (3/4 versus 4/4, noise-sized, with the same loss under the open-fire control). It cannot address the retreat leg itself, where the unit is moving with its back to the enemy.
2. **Root should first check the stuck-speed target velocity against Recoil** (`GroundMoveType.cpp:3527-3529` versus `engine.rs:2699-2701, 2742`). If Recoil reports a blocked unit as stationary, the MiniBAR change is to stop publishing a velocity for a unit whose step was refused; that would remove most of the range-gate ticks and, indirectly, the whole cone window in these replays (measured with the lead removed: first launch at tick 1323 against 1587/1627). That is an engine change and outside this task.
3. **Root should decide whether MiniBAR models Recoil's idle and attack-order hull steering for turret mounts** (`MobileCAI.cpp:348-350, 708-768, 1175-1275`; `GroundMoveType.cpp:3135-3170`). It would make a settled rear-facing artillery unit turn toward an in-range target without any actor input, which is what BAR most likely does. Again an engine decision.
4. **If neither is done and the orientation wait matters**, re-test the prototype after promoting hull heading and mount arc to first-class `OwnUnit` facts, with fixtures that contain a restricted mount and a settled rear contact, a held-out comparison, and a pre-stated goal margin. The Kite stand-off that sends a long-range unit backwards when it is already inside 0.85 x range is a separate formation question that the nudge does not touch.
5. Suggested glossary additions (not made): how `maxangledif` becomes a half-arc and which hull the cone is measured against (`UnitDef.cpp:39-42`, `Weapon.cpp:886-907`), and that a turret mount does not turn the hull in MiniBAR but is hull-steered by Recoil's attack-order logic.

## 9. Files and exact reproduction

All under `D:/code/BAR/adaptive-command-hierarchy/runs/ach-816/` (ignored by Git):

| Path | Role |
| --- | --- |
| `harness/`, `bin/h816.exe` | measurement harness (ACH-813 harness plus `H816_ART` per-tick trace, `H816_SIDE`, `H816_DEF`, `face=` parameters) |
| `work/` | ach-core / ach-minibar scratch tree; new `crates/ach-core/src/brains/facing.rs`, `crates/ach-core/tests/facing.rs`, hooks in `runtime.rs`, `lib.rs`, `brains/mod.rs`, `ach-minibar/src/observation.rs` |
| `minibar/` | scratch MiniBAR copy at `12c6356` with the ACH-809/813 read-only diagnostics plus ACH-816 aim-distance, lead, velocity, speed accessors and the two side-0 measurement switches `ACH816_FREE_CONE`, `ACH816_NO_LEAD` |
| `facing.patch`, `minibar-816.patch`, `harness-816.patch`, `minibar-diag.patch` | deltas against the ACH-813 trees and the original diagnostics |
| `gen_cases.py`, `cases/` | authored cannon cases and the open-fire catalog copy |
| `run_matrix.py`, `diag_tables.py`, `final_tables.py`, `rle.py`, `summarize.py`, `mutate_face.py` | drivers, tables, mutation check |
| `out/` | `raids.jsonl` (60 episodes), `cases.jsonl` (40), `base-*`, `face-*`, `freecone-*`, `nolead-*` summaries, `final-tables.md`, `diag-tables.txt` (per-tick traces were deleted at the end; `repro.sh` regenerates them in minutes) |
| `repro.sh` | everything below in order |

```bash
cd /d/code/BAR/adaptive-command-hierarchy/runs/ach-816
bash repro.sh      # build, 17 + full ach-core tests, 12 mutations, the replay hash checks, diagnosis tables, both matrices (the debug test build re-adds about 1.5 GB to the shared target dir; the episodes themselves take about a second each)
# the ordinary-replay check on its own (prints whether all 1980 hashes match the recorded referee and the status-review hashes, per seed):
F=D:/code/BAR/adaptive-command-hierarchy
M="model=$F/models/platoon/coordinated-ppo-2026-10-20.json frozen=$F/runs/coordinated-combat-training-2026-10-20/frozen"
H813_DUMP_HASH=out/base-31-hash.json H816_ART=out/art-31.jsonl bin/h816.exe /dev/null bar-platoon-curriculum/development/raid-ringed-nest 31 coord coord as $M > out/base-31.json
# the prototype and the controls on the same replay:
bin/h816.exe /dev/null bar-platoon-curriculum/development/raid-ringed-nest 31 coord coord as $M face=1
ACH816_FREE_CONE=0 bin/h816.exe /dev/null bar-platoon-curriculum/development/raid-ringed-nest 31 coord coord as $M
ACH816_NO_LEAD=0   bin/h816.exe /dev/null bar-platoon-curriculum/development/raid-ringed-nest 31 coord coord as $M
```

Cleanup: the roughly 1.5 GB of debug test artefacts and incremental caches that my `cargo test` runs added to the shared `runs/ach-809/target` (2.0 GB -> 0.56 GB) were deleted at the end; its `release/` build of `h816.exe` was kept so `repro.sh` can run; the per-tick traces in `out/` were deleted. Nothing else outside `runs/ach-816/` was written.
