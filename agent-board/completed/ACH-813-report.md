# ACH-813 report: support fire-lane feasibility

Status: DONE (Claude sub-agent). No product source, frozen training input, sibling MiniBAR, root run directory, other agent's file or Git state was changed. Everything is in the ignored scratch tree `runs/ach-813/` (about 28 MB; the single Cargo target dir was `runs/ach-809/target`, shared with the finished ACH-809). The PPO campaign (PID 64188) was not touched; at most three worker processes ran at a time.

Unit names were resolved through `asym/units.json -> units.names`: Pawn = `armpw`, Blitz = `armflash`, Rocketeer = `armrock`, Centurion = `armwar`, Shellshocker = `armart`, Tick = `armflea`, Bot Lab = `armlab` (the key `corlab` has the same friendly name; the curriculum uses the Armada `armlab`).

## 1. Verdict

**No supported improvement. Do not add a generic lateral firing-position change, and do not integrate the prototype.** Evidence strength: strong for the diagnosis, moderate for "the prototype does not help on average", weak (exploratory) for "it helps when obstruction is severe".

1. **Late support fire is mostly slow arrival, not obstruction.** Behind the force's first launched shot, the Rocketeer is late by 272 ticks (9 s) and the Centurion by 534 ticks (18 s) under the default Coordinated execution. 99% and 93% of that is arrival (the first tick a valid in-range target exists is that much later than the force's first shot); the wait after a target exists is 2 and 40 ticks. Pacing (the ACH-809 Synchronized prototype) removes most of the arrival part (lateness 27 and 54 ticks). The Shellshocker is different: 59% arrival, 41% turret and hull-cone aim latency plus lost targets, and it is the largest remaining participation delay after pacing (192 ticks).
2. **Friendly obstruction is real but narrow.** Across the BAR training/development raids, a longer-range unit's weapon is "ready but blocked by a friendly" for 10.0% of the Rocketeer's and 18.6% of the Centurion's opportunity time (Synchronized: 13.2% and 20.4%). It is concentrated in one development fixture, `raid-ringed-nest` (27.5% and 25.3%), and is essentially absent from the two original hard training raids (`raid-crossfire` 0.8% for the Rocketeer and 0 for the Centurion, `raid-open-road` 0). The original hard raids therefore remain failures that are not firing-geometry failures. Artillery is never obstructed (0.0%): its high arc passes over friendlies, as the source says (section 3).
3. **The best-case gain from removing obstruction entirely is small.** With the friendly line-of-fire check switched off for the blue side only (a native counterfactual, measurement only), no goal outcome changes in any fixture and the nest's blue HP lost falls by 10-30%; the Rocketeer's launched shots do not rise consistently.
4. **The bounded prototype works mechanically and does not help on average.** It halves support obstruction in the nest (support ready-blocked ticks 288 -> 147 per episode) and adds about 9% support shots, but total support attributed damage changes by +240 +- 124 (11 of 16 better), blue HP lost by -47 +- 90 (8 of 16 better), launched shots by -35 +- 15, large destination changes rise 19%, and on the hard `raid-crossfire` it lowers factory damage in every variant swept (-68 to -253). Pooled over the three raids (n = 48) no outcome moves by more than about two standard errors and the goal rate is unchanged (0.33 -> 0.33). The legal geometric predictor it needs has 33% precision and 65% recall against the engine's actual blocking (57% / 76% when the unit is at its station).
5. **Exploratory only:** in the 6 of 16 nest geometries whose baseline support obstruction was at least 375 ticks, the prototype cut obstruction by 372 +- 146 ticks, added 12 +- 3 support shots, +557 +- 210 support attributed damage and -329 +- 103 blue HP lost. That conditioning uses a quantity the actor cannot observe, so it supports a follow-up that needs an observable obstruction signal (section 8), not a change now.

## 2. Method and verification

- **Harness.** The ACH-809 scratch harness (`harness/`, `h813.exe`) runs an episode, then replays it tick by tick against the recorded actions and state hashes. All 3,600 measured episodes in `out/` replayed with matching hashes and with zero engine rejections.
- **Diagnostics (read-only, never an actor input).** A scratch copy of MiniBAR (`minibar/`, from sibling commit `12c6356`, diff in `minibar-diag.patch`; the ACH-809 launched-shot counter patch is included) records, per weapon and tick, why a mount did not fire: no target, target beyond lead-adjusted range, no ballistic solution, yaw, pitch or mount-cone not ready, reloading, terrain blocked, friendly blocked, fired. It also records which unit blocks, the target, and applied damage per shooter. The new `WeaponState` fields are neither hashed nor read by the simulation: the control episodes' state hashes, actions and summaries are digest-identical to the ACH-809 outputs for the same configurations (96 of 96 in the final build; 288 of 288 between the two diagnostic builds).
- **Attributed damage** comes from the engine's own damage events per shooter id, accumulated per tick so a shooter that dies keeps its credit. It matches the referee's red HP lost within about 2% (the gap is in-flight shots after the shooter was removed). Shot counts are launches only; no damage is inferred from them.
- **One ordinary replay reproduced exactly.** ACH-810's development replay `raid-ringed-nest` seed 31 under the early learned candidate (`runs/coordinated-training-early-eval/candidate.json`, frozen catalog) is reproduced in the scratch harness with **all 1,980 state hashes identical** to the recorded `referee.json`, and the harness's per-unit first combat shots equal ACH-810's `participation.json` (Pawn 539/541, Blitz 452, Shellshocker 577, Centurion 1135, Rocketeer 1137).
- **Scenarios.** Existing BAR training/development only: the nine fixtures (`raid-crossfire`, `raid-open-road`, `raid-ringed-nest`, three defend, three withdraw), seeds 7, 19, 31, 43, 5, 11, 23, 37, each at jitter 0 (as authored; the seeds then only change projectile scatter, 8 near-duplicate replicates) and jitter 80 (every blue start displaced by a seed-derived +-80 units: 8 distinct geometries). Controls are Coordinated (current default) and the ACH-809 scratch `Synchronized` pacer (not Codex's product version in ACH-811). Assessment and transfer scenarios were not run, opened or tuned on. Red is the current asset-centered defender.
- **Statistics.** Paired differences with +-SE and better/worse/tie counts, descriptive only. Effective independent fixtures are 3 raids, of which only one has obstruction; seeds are not independent.

## 3. Which weapons can a friendly obstruct? (BAR source and MiniBAR model)

| Unit | BAR definition | Path shape in Recoil / MiniBAR | Friendly can block? |
| --- | --- | --- | --- |
| Pawn, Blitz | `Cannon`, `weaponvelocity = 600`, gravity standardised to 0.1445 (`armpw.lua:129-130`, `armflash.lua:132-133`, `alldefs_post.lua:1055-1067`); no `hightrajectory` | low arc, flight 0.3 s over 180 | Yes: `Cannon::HaveFreeLineOfFire` runs `TestTrajectoryCone` over the parabola (`Cannon.cpp:60-109`); a 30-high unit near the line is inside it |
| Rocketeer | `MissileLauncher`, `weaponvelocity = startvelocity = 190` (`armrock.lua:127,132-133`); no `trajectoryheight` | straight line: `CMissileLauncher::HaveFreeLineOfFire` falls back to `CWeapon::HaveFreeLineOfFire` when `trajectoryHeight <= 0` (`MissileLauncher.cpp:71-77`) | Yes: ray or cone test against every allied unit (`Weapon.cpp:1131-1176`, `TraceRay.cpp:529-592`) |
| Centurion, Tick | `BeamLaser` (`armwar.lua:119`, `armflea.lua:127`), hitscan | straight line | Yes, same test |
| Shellshocker | `Cannon` with `hightrajectory = 1` on unit and weapon, `mygravity = 0.276` (`armart.lua:15,116,118,127-128`) | high arc, apex about 700 for 300-710 range (ACH-604 section 3); Recoil tests the parabola height against each allied collision volume (`TraceRay.cpp:86-`, `TestTrajectoryCone` at `:594-`) | Practically never: a 24-30 high unit is only reached within about 5 elmos of the muzzle or target |

MiniBAR models this in the unpatched sibling `D:/code/BAR/minibar/src/engine.rs`: an ordinary shot is withheld when `first_unit_blocker` finds an allied unit with `blocks_fire` whose radius-expanded segment crosses the flight path inside the unit's vertical bounds and the weapon has `avoid_friendly` (`engine.rs:3222-3236`, `first_unit_blocker_in` `:3701-3765`, the height test at `:3754-3761`, `PROJECTILE_CLEARANCE = 0.5` at `:26`). Pawn/Blitz take the low root and the Shellshocker the high root of the ballistic solution (`ballistic_flight_path` `:3478-3524`, `weapon_flight_path` `:3573-3609`). The exported catalog sets `avoid_friendly = true`, `collide_non_target = true` and `blocks_fire = true` for all six units (`examples/bar-platoon-curriculum/inputs/catalog.json`). Measured: the Shellshocker was ready-and-blocked 0 ticks in every control episode (the engine blocked it on 0 of 4,508 station ticks evaluated in shadow mode), confirming the arc, even though a purely geometric lane test (which a legal actor must use, because it has no trajectory data) flags 12% of its station ticks.

Other MiniBAR facts that matter here: the stepper checks for a blocker only when the mount is ready (`engine.rs:3179` and following), so a blocked mount stays ready and retries every tick; it never switches to a more reachable target, because automatic acquisition is re-evaluated every tick as the nearest current contact inside any weapon range (`world.rs:4106-4150`), so a blocked mount keeps retrying the same nearest contact. The aim latency of the Shellshocker comes from `maxangledif = 180` (`armart.lua:145`), a turret mount cone of 90 degrees either side of the hull (`weapon_mount_allows_target` `:3528-3571`), pitch speed 40 deg/s against 75-86 degree launch angles (ACH-604), and the 710 range against 364 sight (targets must be shared contacts). The glossary already covers `avoidfriendly`, `collidefriendly`, `maxangledif`, `hightrajectory` (`asym/UNIT_FIELD_GLOSSARY.md` lines 57, 74, 76-77) but not how `avoidfriendly` is implemented (the ray, cone and parabola tests above); I did not edit it.

## 4. Diagnosis

### 4.1 Reproduction of a support participation failure in an ordinary replay

ACH-810, `raid-ringed-nest` seed 31, early learned candidate, Coordinated (state hashes identical to the recorded run). Per main unit, first tick the referee puts it inside its own range of a red combat unit, first tick the engine holds a valid in-range target, first launched shot, first shot at a combat unit (not the factory), and the unit's own state while it waited:

| Unit | in range of a combat unit (referee) | first valid target | first shot | first combat shot | waiting state before the first shot |
| --- | ---: | ---: | ---: | ---: | --- |
| Blitz | 450 | 452 | 452 | 452 | none |
| Pawn (north) | 535 | 539 | 539 | 539 | none |
| Pawn (south) | 540 | 541 | 541 | 541 | none |
| Shellshocker | 532 | 533 | 577 | 577 | pitch not ready 44 ticks |
| Rocketeer | 748 | 749 | 811 (factory) | 1137 | blocked by a friendly 12 ticks, then further blocked spells of 46, 1 and 43 ticks (and about 200 ticks reloading while obstructed) while it shot the factory |
| **Centurion** | 914 | 878 | 1135 | 1135 | **ready but blocked by a friendly for 257 consecutive ticks (878-1134)** |

The Centurion's blocker is a Pawn standing at its own stand-off (117 from the factory) 0.5 elmos from the Centurion-to-factory line (`H813_BLOCKTRACE=1`: Centurion at (2181, 795), Pawn at (2282, 783), factory at (2400, 768)); the Centurion first fires at tick 1135, when its line clears and a red Centurion becomes its nearest target. The Rocketeer's late *combat* shot is a target-selection effect (the nearest in-range contact was the factory until tick 1120), not an inability to fire. So ACH-810's late first fire is partly slow arrival (Rocketeer 749, Centurion 878 against 452 for the first unit), partly this obstruction (Centurion), partly nearest-first auto-targeting (Rocketeer).

### 4.2 Where each support unit's lateness comes from (Coordinated, 3 raids x 16 episodes)

Lateness is the unit's first launched shot minus the force's first launched shot. "Arrival" is the first tick the unit has a valid in-range target (minus the force's first shot); "wait" is the remainder, split by the unit's own state while waiting. Mean ticks (30 per second):

| Unit | n | lateness | arrival | wait | obstruction | turret/hull/pitch aim | target beyond range | no target |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Rocketeer | 48 | 271.8 | 269.4 (99%) | 2.3 | 2.3 | 0.0 | 0.0 | 0.0 |
| Centurion | 32 | 533.8 | 493.8 (93%) | 40.0 | 39.4 | 0.0 | 0.0 | 0.6 |
| Shellshocker | 32 | 249.8 | 146.1 (59%) | 103.6 | 0.0 | 60.3 | 9.8 | 33.5 |

Same table under the ACH-809 pacer (Synchronized): Rocketeer 27.2 (arrival 25.3, wait 2.0), Centurion 53.8 (50.7, 3.2), Shellshocker 191.8 (20.9, 183.6 = aim 121.3 + range 35.4 + no target 26.8). After pacing, the largest remaining support delay is the Shellshocker's aim latency, which a lane cannot affect. Per fixture (Coordinated): `raid-crossfire` and `raid-open-road` have 0 obstruction wait for every support unit; `raid-ringed-nest` has Rocketeer 7.0 and Centurion 78.8 of wait ticks.

Time spent after the first valid target (all unit-episodes, share of ticks): Rocketeer none 46%, reload 38%, ready-and-blocked 5% (plus 5% reloading while obstructed), beyond range 4%, fired 1%; Centurion none 49%, reload 37%, blocked 9%, fired 4%; Shellshocker none 42%, reload 22%, hull cone 18%, beyond range 9%, yaw 5%, pitch 3%; "none" is lost or absent contact. So a large share of post-contact time is "no target in range" (lack of range or visibility), which no firing position that preserves stand-off range changes.

### 4.3 How often and how much friendly units obstruct (ready-and-blocked ticks, Coordinated, 16 episodes per fixture)

| Fixture | Unit | opportunity ticks | ready-blocked mean (share) | episodes >= 90 ticks | lost-shot estimate |
| --- | --- | ---: | ---: | ---: | ---: |
| `raid-crossfire` | Rocketeer | 593 | 4.6 (0.8%) | 0 of 16 | 0% |
| | Centurion | 179 | 0 | 0 | 0% |
| `raid-open-road` | Rocketeer | 488 | 0 | 0 | 0% |
| `raid-ringed-nest` | Rocketeer | 590 | 162.2 (27.5%) | 12 of 16 | 23% of shots |
| | Centurion | 497 | 125.7 (25.3%) | 5 of 16 | 27% of shots |
| | Blitz / Pawn | 825 / 587 | 47.0 / 49.8 (5.7% / 8.5%) | 2 of 16 / 8 of 32 | 2% / 3% |

The "lost-shot estimate" is blocked ticks divided by the reload cycle, so it is an upper bound on lost launches. Who blocks whom (ticks, Coordinated, 3 raids): Rocketeer blocked by Centurion 57%, Blitz 24%, Pawn 19%; Centurion blocked by Pawn 60%, Blitz 40%; Pawn blocked by Blitz 99%. The nest's obstruction is therefore a mixture of short-range screens and a slower long-range unit standing on the same ray; 75% of the Rocketeer's and 76% of the Centurion's nest blocked ticks occur while the shooter is stationary (so a station change can in principle reach them).

### 4.4 Upper bound: what removing obstruction could buy

`ACH813_NO_AVOID=0` disables the friendly line-of-fire check for side 0 only (red unchanged; an earlier all-sides run was discarded because it also helped red). Coordinated, jitter 0 / jitter 80, 8 seeds each, control -> no friendly check:

| Fixture | goal success | target damage | blue HP lost | Rocketeer shots |
| --- | --- | --- | --- | --- |
| `raid-crossfire` | 0.00 -> 0.00 / 0.00 -> 0.00 | 0.21 -> 0.20 / 0.22 -> 0.20 | 3129 -> 3115 / 3147 -> 3140 | 9.1 -> 9.2 / 8.8 -> 8.8 |
| `raid-open-road` | 0.00 -> 0.00 / 0.00 -> 0.00 | 0.25 -> 0.25 / 0.20 -> 0.20 | 1470 -> 1470 / 1470 -> 1470 | 7.0 -> 7.0 / 7.2 -> 7.2 |
| `raid-ringed-nest` | 1.00 -> 1.00 / 1.00 -> 1.00 | 1.00 -> 1.00 / 1.00 -> 1.00 | 1338 -> 1201 / 1319 -> 921 | 4.2 -> 4.9 / 5.4 -> 4.8 |

Even a perfect, free lane would not change any goal and would act on one fixture. Caveat: in this counterfactual the shot simply passes through the friendly (MiniBAR has no friendly projectile collision beyond the launch test), so it is optimistic.

### 4.5 Can a legal actor predict the obstruction? (shadow mode, never acts)

The only legal geometry available is the straight segment from a unit's station to the contact, a single generic lane half-width, and the positions of other own units (the actor snapshot has no radii, weapon, trajectory or firing feedback). Run in a shadow mode that records predictions without acting (`lane=2`; state hashes of such runs equal the controls), compared with the engine's actual blocking on the same tick, over all station evaluations in the three raids (48 episodes):

| Predictor | precision | recall | precision at station | recall at station |
| --- | ---: | ---: | ---: | ---: |
| final: half-width 16, settled blockers only | 0.33 | 0.65 | 0.57 | 0.76 |
| half-width 16, moving blockers counted | 0.22 | 0.90 | 0.58 | 0.95 |
| half-width 30, moving blockers counted | 0.12 | 0.94 | 0.25 | 0.98 |
| half-width 30, settled only | 0.17 | 0.70 | 0.24 | 0.80 |

By unit (final predictor): Rocketeer precision 0.47 / recall 0.67, Centurion 0.35 / 0.95, Blitz 0.38 / 0.60, Pawn 0.59 / 0.28, Shellshocker 0 true positives against 562 false positives. The half-width of 16 was chosen from this table (the smallest width tested, 16, 24, 30 and 45, whose recall at station stays at 0.95), not from outcomes. The settled-only rule was added after the first outcome sweep (section 6.5), so it is a post-hoc design choice.

## 5. Prototype (scratch only)

`work/crates/ach-core/src/brains/fire_lane.rs` (417 lines) plus a small seam in `runtime.rs`/`lib.rs`/`brains/mod.rs`; the whole delta against the ACH-809 tree is `lane.patch` (879 lines), the diagnostics are `minibar-diag.patch` (288 lines). It post-processes the staged movement proposals after the ACH-809 pacer (when active) and before submission, like the pacer; it is enabled only by the scratch parameter `lane` and is off by default.

Design. For each armed combat unit whose command destination equals its formation executor's own final station (a navigation waypoint is never touched) and whose station is within its own range of the executor's focus contact (a current contact with `position_error <= 48`): predict that the station is shadowed when another own armed unit that is *settled at its own station* (within 24 of it) lies within the half-width (16) of the segment from the station to the focus, or to the nearest precise current contact inside the unit's range (the contact automatic fire would most likely take). If so, rotate the station about the focus contact in 6-degree steps, smallest angle first (alternating sides), so the unit's own stand-off range is preserved exactly, to the first position that: moves at most 96 elmos from the executor's station, is clear of every settled unit's lane, stays at least 28 from every other own unit or station, passes the executor's own map inset (32) and region guard, and does not enter any known armed enemy's weapon range (+40) that the original station was outside of. A shift is held for at least 120 ticks (hysteresis), dropped at once if the focus contact is lost or blurry, and everything is cleared on a new mission key, outside Reposition authority, after the deadline, or when the plan is legacy/terminal.

Legality. Inputs: own positions, ranges, roles and health from the actor snapshot, the executor's destinations and focus contact id, current shared contacts and the legal identified profiles (for armed-enemy ranges), and the order's region and lifecycle. No unit-name, role or definition test exists (`unit_names_never_matter` swaps the definition strings and asserts identical output; `definition` appears only in the shadow-mode log line); no collision, weapon or trajectory data, no referee data, no target substitution (the unit keeps its focus; only the destination moves). Command authority fields (id, owner, epoch, mission, `valid_until`) are asserted unchanged.

Tests (`work/crates/ach-core/tests/fire_lane.rs`, `cargo test -p ach-core --test fire_lane`): 15 pass, and the whole `ach-core` suite (including the ACH-809 pacer's 12 tests) is green on the scratch tree. They cover stand-off preservation and the 96 bound, clear line untouched, unit names irrelevant, dense front rejected inside the bound, a larger bound bypasses a 3-unit front only beyond 50, focus lost or blurry releases, dwell hysteresis, crossing movers ignored, map inset and region guard, enemy-envelope exposure, disabled/no-Reposition/after-deadline inert, waypoints untouched, determinism, and mission reset. `python mutate_lane.py` applies ten mutations (stand-off radius x1.15, no shift bound, no legality check, blurry focus accepted, no envelope check, moving blockers counted, no dwell, waypoints shifted, clear lines shifted, no deadline gate); all ten are caught. Two first-pass survivors were closed by strengthening tests (a bound test and a waypoint assertion) and one dead line was removed.

Inertness is measured, not assumed: whenever the lane never started in an episode, the state hashes and the issued actions are **bit-identical** to the control (every episode of the authored `lane-art`, `lane-centurion`, `lane-clear`, `lane-firing`, `lane-retarget` and `lane-rocket-*` cases; 16 of 16 episodes of `defend-eastern-factory` and the three withdraw fixtures; and the episodes in which it did not start of `raid-open-road` (11 of 16 Coordinated, 4 of 16 Synchronized), `defend-split-approaches` (11 of 16) and `defend-central-factory` (2 of 16)); there is no case where the lane never started and the state differs.

## 6. Results

Control = Coordinated, or Synchronized (ACH-809 pacer), per the label; test = the same plus the lane. Jitter 0 and jitter 80 pooled (n = 16 paired episodes per fixture, 8 near-duplicate plus 8 distinct geometries). Delta +- SE, then better/worse/tie pairs. Raw rows: `out/*.jsonl`; complete tables: `out/final-raids.txt`, `out/final-raids-pooled.txt`, `out/final-auth-*.txt`, `out/final-learned-*.txt`.

### 6.1 Coordinated (current default)

| Metric | `raid-ringed-nest` | `raid-crossfire` | `raid-open-road` |
| --- | --- | --- | --- |
| goal success | 1.00 -> 1.00 | 0.00 -> 0.00 | 0.00 -> 0.00 |
| target damage fraction | 1.00 -> 1.00 | 0.22 -> 0.19 (-0.02 +- 0.03, 7/9/0) | 0.23 -> 0.23 (0.00, 2/2/12) |
| blue losses | 3.00 -> 2.75 (-0.25 +- 0.34, 6/6/4) | 5 -> 5 | 4 -> 4 |
| blue early losses (450 t) | 0.56 -> 0.75 (+0.19 +- 0.10, 0/3/13) | 3 -> 3 | 3 -> 3 |
| blue HP lost | 1329 -> 1282 (-47 +- 90, 8/8/0) | 3138 -> 3163 (+25 +- 39) | 1470 -> 1470 |
| attributed damage, main units | 6144 -> 6148 (+3 +- 9) | 2719 -> 2534 (-185 +- 104, 6/10/0) | 1162 -> 1157 (-6 +- 7) |
| of which to the factory | 2900 -> 2900 | 624 -> 556 (-68 +- 85, 7/9/0) | 609 -> 611 |
| launched shots, main units | 619 -> 585 (-35 +- 15, 6/10/0) | 119 -> 119 | 62 -> 62 |
| support ready-blocked ticks | 288 -> 147 (-141 +- 76, 10/6/0) | 4.6 -> 0.0 | 0 -> 0 |
| support shots | 48.5 -> 52.9 (+4.4 +- 2.3, 11/4/1) | 32.8 -> 31.4 (-1.4 +- 1.5) | 7.1 -> 7.1 |
| support attributed damage | 2081 -> 2321 (+240 +- 124, 11/5/0) | 1991 -> 1806 (-185 +- 105, 6/10/0) | 694 -> 686 |
| support mean first fire (tick) | 770 -> 756 (-14 +- 10) | 931 -> 963 (+31 +- 11, 1/11/4) | 855 -> 855 |
| ticks with >= 4 distinct shooters | 451 -> 441 (-10 +- 18) | 1 -> 1 | 0 -> 0 |
| large destination changes (> 64 u) | 40.4 -> 47.9 (+7.5 +- 1.3, 1/14/1: +19%) | 83.4 -> 83.4 | 45.0 -> 44.9 |
| lane shifts started / candidates rejected / modified command updates | 8.1 / 5.4 / 26.6 | 5.1 / 0.5 / 11.6 | 0.3 / 0 / 0.4 |
| engine rejections, replay hash failures | 0, 0 | 0, 0 | 0, 0 |

Pooled over the three raids (n = 48): goal 0.33 -> 0.33 (0/0/48), target damage -0.01 +- 0.01, blue HP lost -7 +- 32, attributed damage -62 +- 36 (16/21/11), launched shots -12 +- 6 (14/18/16), support shots +1.0 +- 1.0, support attributed damage +16 +- 59 (18/18/12), large destination changes +2.5 +- 1.2 (12/21/15). The six defend/withdraw fixtures: `defend-eastern-factory` and the three withdraw fixtures are bit-identical to the control in 16 of 16 episodes (the lane never started); `defend-central-factory` (lane acted in 14 of 16) shows blue HP lost 528 -> 205 (-324 +- 297, 2/1/13), goal 0.94 -> 1.00 and launched shots 20.6 -> 13.1, and `defend-split-approaches` (acted in 5 of 16) +-1 HP; the central-factory difference is within the scatter of two or three episodes and I do not read it as a lane benefit.

### 6.2 After arrival pacing (Synchronized control)

| Metric | `raid-ringed-nest` | `raid-crossfire` | `raid-open-road` |
| --- | --- | --- | --- |
| goal success | 1.00 -> 1.00 | 0.00 -> 0.00 | 0.00 -> 0.00 |
| target damage | 1.00 -> 1.00 | 0.14 -> 0.16 (+0.02 +- 0.02) | 0.25 -> 0.20 (-0.04 +- 0.01, 1/11/4) |
| blue losses / early losses | 2.81 -> 2.56 (-0.25 +- 0.14, 5/1/10) / 0.62 -> 0.94 (+0.31 +- 0.12, 0/5/11) | 5 -> 5 | 4 -> 4 |
| blue HP lost | 1300 -> 1199 (-101 +- 120, 11/5/0) | 3060 -> 3060 | 1470 -> 1470 |
| attributed damage, main units | 6153 -> 6154 | 2783 -> 2800 (+16 +- 103) | 1188 -> 1157 (-31 +- 41) |
| of which to the factory | 2898 -> 2897 | 411 -> 462 (+51 +- 48) | 665 -> 539 (-126 +- 29, 1/11/4) |
| launched shots | 478 -> 448 (-29 +- 23, 3/13/0) | 108 -> 111 (+3 +- 3) | 52.5 -> 52.4 |
| support ready-blocked ticks | 411 -> 321 (-90 +- 82, 11/5/0) | 43 -> 29 (-14 +- 7) | 1.6 -> 1.3 |
| support shots | 69.1 -> 74.6 (+5.6 +- 3.7, 12/3/1) | 43.3 -> 42.3 (-1.1 +- 0.9) | 7.0 -> 6.9 |
| support attributed damage | 3299 -> 3494 (+194 +- 193, 12/4/0) | 2322 -> 2358 (+35 +- 100) | 824 -> 794 (-30 +- 42) |
| large destination changes | 38.3 -> 40.9 (+2.6 +- 1.4) | 35.1 -> 38.3 (+3.2 +- 2.1) | 33.2 -> 34.9 (+1.8 +- 0.4) |

Pooled (n = 48): goal 0.33 -> 0.33, target damage -0.01 +- 0.01, blue HP lost -34 +- 40, attributed damage -5 +- 36, support attributed damage +66 +- 73 (25/19/4), launched shots -9 +- 8. After pacing, obstruction is somewhat larger in the nest (support 411 ticks) and the lane removes about a fifth of it; the signs are the same as in section 6.1, and no goal or aggregate outcome moves.

### 6.3 Exploratory subgroup (severe obstruction)

Nest geometries split by *baseline* support ready-blocked ticks (a quantity the actor cannot observe, post-hoc, small n):

| Control | baseline blocked >= 375 | d blocked | d support shots | d support damage | d blue HP lost | else (< 375) |
| --- | --- | --- | --- | --- | --- | --- |
| Coordinated | 6 of 16 | -372 +- 146 | +12 +- 3 | +557 +- 210 | -329 +- 103 | 10 of 16: -3 +- 50 blocked, support damage +51 +- 126, blue HP +123 +- 97 |
| Synchronized | 8 of 16 | -302 +- 76 | +12 +- 3 | +469 +- 211 | -175 +- 231 | 8 of 16: +122 +- 103 blocked, -80 +- 305 support damage |

When obstruction is severe the lane does what it is meant to do; when it is mild there is nothing to fix and the lane is neutral to slightly harmful. Because the actor cannot tell the two cases apart, the average is flat.

### 6.4 Authored cases

`gen_lane_cases.py` writes ten cases on the BAR catalog and map from the training `raid-open-road` geometry (written after I had seen the nest numbers, so demonstrations and safety checks, not an independent test): `lane-rocket-{0,20,40}` (Rocketeer with a Pawn nearer the lab), `lane-centurion`, `lane-art` (Shellshocker), `lane-mixed` (Pawn, Blitz, Rocketeer, Centurion, Shellshocker), `lane-clear` (open clear line; a second unit far off the lane), `lane-dense` (three Pawns abreast ahead of Rocketeer and Centurion), `lane-retarget` (a red Tick dies mid-approach so the focus changes), `lane-firing` (Rocketeer already firing at red Pawns with a clear line). All 8 seeds of each give 8 distinct digests (scatter only) and the same outcomes. Results (Coordinated; Synchronized the same):

| Case | lane acted | goal | support obstruction (control -> lane) | other |
| --- | --- | --- | --- | --- |
| rocket support (`lane-rocket-*`) | never | 1.00 | 9-12 ticks (Pawn leaves the line) | state hashes and actions identical to the control |
| Centurion, artillery (`lane-centurion`, `lane-art`) | never | 1.00 | 0 | identical; the Shellshocker fires at tick 44 whatever the lane does |
| open clear line (`lane-clear`) | never | 1.00 | 0 | identical |
| already firing (`lane-firing`) | never | 1.00 | 0 | identical |
| lost contact (`lane-retarget`) | never | 1.00 | 0 | identical |
| dense friendly line (`lane-dense`) | 2 shifts, 3 modified updates | 1.00 | 42 -> 42 | no improvement: the Rocketeer is blocked at its start and en route (its executor station, 200 off the line, is not shadowed), which a station change cannot reach |
| mixed (`lane-mixed`) | 3 shifts, 7 updates, 2 rejections | 1.00 | 132 -> 131 | no improvement |

Honest limitation: the assault navigator curves units off the straight line in these small cases, so I could not build an authored fixture with a persistent, fixable shadow; the authored suite therefore shows the lane is inert and safe where nothing needs fixing, and shows no benefit where it acts. The unit tests (section 5) are what exercise dense, lost-contact, firing and artillery logic directly. Lane unit-test counterparts: dense front rejected inside the bound, focus loss released, clear lines untouched, names irrelevant.

### 6.5 Learned candidate and sensitivity

ACH-810 early learned candidate, 3 raids x 8 seeds (jitter 0, frozen catalog), Coordinated: nest blue losses 2.00 -> 2.62 (+0.62 +- 0.42, 1/6/1), support attributed damage 1785 -> 1623 (-163 +- 197), support obstruction not reduced (308 -> 406); crossfire and open-road target damage +0.03 and +0.12 (no obstruction there; movement perturbation). Under Synchronized the nest goal 1.00 -> 0.88 (one failure in 8). The lane does not help the learned candidate either (these are 8 episodes per fixture at jitter 0 only).

Sensitivity (nest 16 geometries; `python sweep_table.py`), delta against Coordinated control, mean +- SE:

| Variant | d support blocked | d support shots | d support damage | d blue HP | d large dest. changes | crossfire d target dmg / d factory dmg | open-road d target dmg |
| --- | ---: | ---: | ---: | ---: | ---: | --- | ---: |
| final (hw16, settled only, shift 96, dwell 120) | -141 +- 76 | +4.4 +- 2.3 | +240 +- 124 | -47 +- 90 | +7.5 | -0.02 / -68 | 0.00 |
| half-width 24 | -109 +- 65 | +3.9 +- 2.3 | +32 +- 104 | -135 +- 64 | +7.3 | -0.05 / -133 | -0.03 |
| half-width 30 | -115 +- 56 | +2.6 +- 3.0 | -26 +- 128 | -136 +- 75 | +7.8 | -0.04 / -118 | -0.02 |
| moving blockers counted | -115 +- 61 | +3.9 +- 2.5 | +274 +- 99 | +3 +- 91 | +7.6 | -0.09 / -253 | +0.01 |
| no nearest-contact prediction | -32 +- 62 | +2.8 +- 2.6 | +99 +- 104 | +75 +- 73 | +5.2 | -0.06 / -176 | 0.00 |
| max shift 48 | -148 +- 70 | +5.1 +- 2.6 | +216 +- 108 | +93 +- 66 | +0.2 | -0.04 / -107 | 0.00 |
| max shift 160 | -120 +- 60 | +3.6 +- 2.3 | +164 +- 96 | -11 +- 73 | +7.8 | -0.03 / -80 | 0.00 |
| dwell 60 / 240 | -142 / -164 | +3.9 / +3.4 | +135 / +229 | -75 / -20 | +6.6 / +5.4 | -0.03 / -80, -0.02 / -68 | 0.00 |

What survives every variant: fewer obstructed ticks (-32 to -164), +2.6 to +5.1 support shots, and a cost on `raid-crossfire` (factory damage -68 to -253 in all nine rows, target damage never positive). What does not: support damage (-26 to +274), blue HP (-136 to +93). The final variant was selected after this sweep from the same fixtures, so its numbers are optimistic; no assessment or transfer case was used.

### 6.6 Variance and brittleness

- Seeds only change projectile scatter: the eight jitter-0 seeds of a fixture give eight distinct digests but near-identical geometry. The 16 nest "episodes" are therefore 1 fixture, 1 near-deterministic geometry plus 8 displaced variants. Effective independent fixtures: 3 raids, of which 1 has obstruction.
- Per-geometry signs flip. Nest, Coordinated, change in support attributed damage over the 16 geometries: jitter 0 seeds 7/19/31/43/5/11/23/37 = +53, -634, +72, +713, +245, -471, -91, -42; jitter 80 = +393, +310, +634, +756, +284, -56, +250, +1432; change in support obstruction = -141, +329, +61, -135, +75, +54, -31, -291 for jitter 0 (the lane *added* obstruction in 4 of 8) and -251, -311, -113, -644, +19, -9, +52, -924 for jitter 80.
- The movement perturbation is as large as the claimed signal: on `raid-crossfire` and `raid-open-road`, where the control has essentially no obstruction, the lane still moves attributed damage by -185 +- 104 and Synchronized factory damage by -126 +- 29. Any benefit of order +-250 damage in the nest cannot be separated from this.
- Fixtures were authored before this study; the nest is a development fixture. The authored lane cases were written with the nest numbers in view.

## 7. Recommendation (bounded)

1. **No generic movement change and no integration of the fire-lane prototype.** The diagnosed firing problem (friendly obstruction of long-range support) is real, local to `raid-ringed-nest`, and worth at most a few percent of support launches; it is not what keeps support from joining the hard raids (slow arrival and, for artillery, aim latency are). The two original hard raids stay visible failures.
2. Keep ACH-811's pacer as the answer to the arrival component. After pacing the support's wait to first target is 2-3 ticks for Rocketeer/Centurion, so there is nothing left for a lane to recover there.
3. If root wants to continue on obstruction, the blocker is observability, not geometry: a legal lane must trigger on a unit that is demonstrably not firing. That needs a protocol decision (root-owned): expose an own-unit launch or readiness feedback in the actor snapshot (for example launched-shot count and "target held but no launch for N ticks"), then retest the prototype gated on it. Without a signal the geometric predictor is 33% precise and the lane perturbs unobstructed fixtures. Only then re-run the exploratory subgroup in 6.3 as a pre-registered test.
4. A separate, better-supported finding for later work (not tested here): the Shellshocker is the largest remaining participation delay after pacing, from the 90-degree hull cone, 40 deg/s pitch and shared-contact visibility. It needs its own diagnosis before any change, and must not be bundled into a lane.
5. Suggested glossary addition (not made): how `avoidfriendly` is implemented (ray, cone, parabola) for `Cannon`, `MissileLauncher` and beam weapons, with the file:line references in section 3.

## 8. Files and reproduction

All paths under `D:/code/BAR/adaptive-command-hierarchy/runs/ach-813/` (ignored by Git):

| Path | Role |
| --- | --- |
| `work/` | git `69a1b72` crates + ACH-809 `prototype.patch` + `lane.patch`; the tree the harness builds from. New: `crates/ach-core/src/brains/fire_lane.rs`, `crates/ach-core/tests/fire_lane.rs` |
| `lane.patch`, `minibar-diag.patch`, `minibar-native-shots.patch`, `patch_diag.py` | the prototype delta, the read-only MiniBAR diagnostics, the ACH-809 shot counter, and the script that applied the diagnostics |
| `minibar/`, `harness/` | scratch MiniBAR copy (diagnostics + `ACH813_NO_AVOID` counterfactual) and the measurement harness (`bin/h813.exe`) |
| `matrix.py`, `sweep_lane.sh`, `gen_lane_cases.py`, `cases/lane-*.json` | drivers and authored cases |
| `lateness.py`, `timeline.py`, `obstruction.py`, `diag_summary.py`, `cf_table.py`, `compare.py`, `sweep_table.py`, `mutate_lane.py` | analysis and mutation checks |
| `out/` | 3,600 episode rows (`base-*`, `lane-*`, `auth`, `learned-*`, `cf-*`, `sw/*`, `shadow/*`) and the final text tables |
| `repro.sh` | everything below in order |

```bash
cd /d/code/BAR/adaptive-command-hierarchy/runs/ach-813
bash repro.sh          # builds, 15 + 12 tests, 10 mutations, all matrices and tables (about 15 minutes at 3 workers)
python lateness.py out/base-jit0.jsonl out/base-jit80.jsonl --mode coord
python obstruction.py out/base-jit0.jsonl out/base-jit80.jsonl --mode coord
python compare.py --ctl out/base-jit0.jsonl out/base-jit80.jsonl --test out/lane-jit0.jsonl out/lane-jit80.jsonl --base coord --fixture raid --by fixture
python sweep_table.py
# the ordinary-replay reproduction (state hashes identical to the recorded ACH-810 run):
H813_DUMP_HASH=out/cand31-hash.json H813_STATES=1 bin/h813.exe /dev/null bar-platoon-curriculum/development/raid-ringed-nest 31 coord coord as \
  model=../coordinated-training-early-eval/candidate.json frozen=D:/code/BAR/adaptive-command-hierarchy/runs/coordinated-combat-training-2026-10-20/frozen
# traces: H813_BLOCKTRACE=1 (who blocks whom), H813_LANE_DEBUG=1 (prototype decisions), H809_TRACE=1 (positions)
```

## 9. Limits and caveats

- MiniBAR is an approximation: flat map, nearest-contact automatic targeting (Recoil ranks targets by distance, health, damage and power, `GameHelper.cpp:740-775`), a launch-time blocker test with thin segments and radius + 0.5 (Recoil tests cones of spread plus the whole collision volume), and no friendly projectile collision. Obstruction rates in real BAR would differ; the diagnosis of which units *can* be blocked is source-backed, the rates are not.
- Launched shots are not impacts. Attributed damage is a lower bound (about 2% of damage is unattributed because the shooter had been removed); per-unit values are exact only for single-weapon units, which all of these are.
- The control for "after arrival pacing" is the ACH-809 scratch pacer, not Codex's ACH-811 production module, which was being integrated concurrently and was not edited or read for results.
- The final prototype's settled-only rule and 16-elmo half-width were chosen after looking at fixtures of the same curriculum; the half-width from predictor precision, the settled rule from an outcome sweep. The report's numbers for it are therefore optimistic and still show no aggregate gain.
- No assessment or transfer scenario was run or tuned on. The learned-candidate rows use an early, unpromoted, development-only model.
- Not done: any change to the actor snapshot, any held-out test of the severe-obstruction subgroup, a Shellshocker aim-latency study, and a viability gate for the engagement commit (ACH-808 M1).
