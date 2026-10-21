# ACH-604 report: BAR role execution audit

Owner: Claude (sub-agent), read-only audit. Date: 2026-10-20 (04:00-04:35 Pacific).
Scope read: `examples/bar-platoon-curriculum/{inputs,provenance.json,roles.json,training,...}`, BAR checkout `138018b` (unit files, `gamedata/alldefs_post.lua`, `modrules.lua`), RecoilEngine `57a2de1`, sibling `minibar` (`3d758b0`) sources and ACH product crates. Nothing in the curriculum, trainer, engine checkout or the active overnight runs was touched. Probes live in `runs/ach-604/` (scripts, scenario variants, outputs; probe binary `runs/ach-604/ach-runner-probe.exe` is a copy of `target/release/ach-runner.exe` taken at 04:13, ach fingerprint `4c5f0a7530876b1c`, minibar `24850bc6e5114c95`). Unit names were resolved through `asym/units.json -> units.names`: Pawn=armpw, Blitz=armflash, Rocketeer=armrock, Centurion=armwar, Shellshocker=armart, Tick=armflea, Bot Lab=armlab (Bot Lab is ambiguous with corlab in that file; the curriculum uses the Armada one).

## 1. Verdict

1. **Export fidelity: PASS.** Health, metal/energy cost, build time, speed, acceleration, braking, turn rate, sight, weapon damage/range/reload/burst/burst rate/projectile speed/gravity/AoE/edge, beam duration and wreck/heap data in `inputs/catalog.json` match the BAR source (after `alldefs_post.lua`) for all seven units. Checked by script (`runs/ach-604/check_catalog.py`): every compared field is within rounding; the only differences are intentional or irrelevant (section 2). The unit-DB freshness record is `up_to_date: true`, all seven source SHA-256 values and the name/DB hashes still match the files on disk.
2. **Shellshocker (armart) is a true artillery representative in the data and in the native kernel's ballistics**: high-trajectory cannon, 710 range (next longest is Rocketeer 475), 4.3 s reload, 75-diameter splash, 248.4 elmo/s^2 gravity, 600 elmo/s muzzle speed, which makes the shell fly a ~75-86 degree arc for ~4.7-4.8 s. It is not a renamed generic gun. **But the shared executors do not exploit or even preserve that role** (section 5), and one native approximation (below) makes the two rapid-fire plasma roles roughly four times weaker than their source stats.
3. **Headline finding (measured, high impact): MiniBAR applies splash falloff from the target's centre, so tiny-AoE rapid-fire guns lose about 75% of their damage.** Against a Bot Lab on flat ground Pawn realises 23.3 dps and Blitz 21.3 dps against paper 90 (26% and 24%); Rocketeer, Centurion, Shellshocker and Tick realise 96-105% of paper. With the Pawn/Blitz AoE set to 0 in a probe catalog copy they realise 88.8 and 85.8 dps, confirming the mechanism. In real Recoil a projectile that collides with the unit is at surface distance ~0 and does full damage. The overnight bundle therefore trains on a Pawn/Blitz that is weaker than a 26-resource Tick (38 dps). This changes every role-usefulness conclusion and needs a root decision (follow-up F1).
4. **Role usefulness in the sampled replays is limited by the executors, not the catalog**: squads are formed from spawn order in pairs, every unit receives the same stand-off rule scaled only by its own range, fire is automatic nearest-target, and the policy features cannot tell an artillery squad from a skirmisher squad (sections 5-6).
5. Two of the four root replays I could sample are invalid as role evidence (no unit moved because `map_path` was null; section 4.1). They were superseded by root's 04:09 runs, which use `inputs/map.json`.

Follow-up tasks for root are in section 8 (F1-F10).

## 2. Export fidelity: source facts versus catalog

All BAR numbers are from `Beyond-All-Reason/units/...` at commit `138018b` unless another file is named. Conversions are defined in `minibar/scripts/make_catalog.py` and `prepare_from_replays.py`.

| Field | Source (file:line) | Catalog | Verdict |
| --- | --- | --- | --- |
| Health | armart.lua:14 620; armflash 730; armflea 60; armlab 2900; armpw 370; armrock 720; armwar 1590 | identical | exact |
| Metal / energy / buildtime | armart.lua:21,10 135 / 2200, 3000 etc. (all seven) | identical | exact |
| Speed | armart.lua:30 54; armflash 101; armflea 132; armpw 87; armrock 50.7; armwar 45 | `max_speed` identical | exact |
| Accel / brake | `maxacc`/`maxdec` x 900 (armart.lua:17-18 -> 24.543 / 90) | identical | exact |
| Turn rate | `turnrate` x 30 x 360 / 65536 (armart 393.8 -> 64.9 deg/s; armflea 1807 -> 297.78) | identical | exact |
| Sight | armart.lua:29 364; armflea 600 (Tick); armpw 429 | identical | exact |
| Burst / burst rate | armpw.lua:104-105 3 / 0.1; armflash.lua:108-109 3 / 0.1; armflea.lua:103 burstrate 0.2 (burst defaults to 1) | identical | exact |
| Reload | armpw.lua:120 0.3 (rounded to whole frames by `alldefs_post.lua:90`); armart.lua:122 4.3; armrock.lua:117 3.8; armwar.lua:111 0.3; armflea.lua:118 0.6 | identical | exact |
| Range | armart.lua:121 710; armrock.lua:116 475; armwar.lua:110 325; armpw.lua:119 180; armflash.lua:122 180; armflea.lua:117 140 | identical | exact |
| Damage (default) | 182 / 157 / 55 / 9 / 9 / 24 | identical | exact |
| AoE radius | def value is a **diameter**, engine halves it (`WeaponDef.cpp:71`): armart.lua:108 75 -> 37.5; armrock.lua:101 48 -> 24; armpw/armflash 8 -> 4 | 37.5 / 24 / 4 / 4 | exact |
| Beam-laser AoE | `alldefs_post.lua:1069-1072` rewrites `impactonly = 1` beam lasers to AoE 11, edge 1 | armflea, armwar: radius 5.5, edge 1 | exact (the DB applied the post-process) |
| Edge effectiveness | 0.15 default | 0.15 | exact |
| Gravity | armart.lua:118 `mygravity` 0.276 x 900 = 248.4; others standardised to 0.1445 by `alldefs_post.lua:1055-1067` = 130.05 | 248.4 / 130 | exact / 0.04% |
| Projectile speed | armart.lua:128 600; armrock startvelocity = weaponvelocity = 190 (armrock.lua:127,133) so acceleration (131) never matters; armwar 950 | identical | exact |
| Beam damage duration | `beamtime` armflea 0.1, armwar 0.12; `BeamLaser.cpp:104-106` spreads damage over `int(beamtime x 30)` frames | `damage_duration` 0.1 / 0.12 | exact |
| Turret speeds | `customparams.turretspeedx/y` armart 40/110, armpw 300, armflash 240, armwar 200 | same (yaw=y, pitch=x) | exact; armrock/armflea resolved from scripts |
| Wreck / heap | `alldefs_post.lua:554-570` standardises: wreck metal 0.6 x metalcost, heap 0.25, damage = unit health | corpse metal armart 81, armflash 66, armpw 32, armrock 72, armwar 162, armlab 300; heap 33/27/13/30/67/125; corpse health = unit health | exact |
| Wreck/heap radius, blocking | `collisionvolumescales` of `dead`/`heap` | match (armart 19.6, armflash 15, armflea 9.16; heap radii match) | exact |
| Build options | armlab.lua `buildoptions` (8) | filtered to supported (armpw, armrock, armwar, armflea) | intended; Bot Lab cannot build Blitz/Shellshocker |

Intentional or irrelevant differences:

- `max_slope` is exported raw (armart 15, armpw 17...), whereas `alldefs_post.lua:573-575` multiplies it by 1.5 (23, 26...). In Recoil unit `maxslope` governs build placement; movement uses the movedef. On the published map (all-zero 2x2 heightfield, every movement class `true`) it has no effect. It will matter for any non-flat map.
- Movement classes (`bot2`, `bot3`, `sbot2`, `tank2`, `tank3`) are exported as names; their slope/speed modifiers are not modeled by the flat map.
- `catalog.starting_resources` 1,000,000 (manifest) versus the episodes' 2000/10000 requested resources and a native cap of 1000 each (`provenance.json` supply note); nothing in these scenarios consumes resources.
- Not consumed by MiniBAR (`minibar/scripts/audit_catalog.py:222-229` and a grep of `src/`): `reaimtime` (Pawn 2, Blitz 6, Centurion 6, Tick 2), `fastautoretargeting`/`fastquerypointupdate` (Centurion, Blitz), `cylindertargeting`, `canareaattack`, `stompable`/crush (Pawn, Tick), `overrange_distance`/`projectile_destruction_method` (Rocketeer rocket, a BAR gadget), `kickback`. None changes a number in the tables above; reaim latency means aim response is slightly optimistic.
- `provenance.json` records `source_sha256` per case for the pre-injection source scenario, not for the published file (all 21 published files hash differently because recon spawns were added). `catalog_sha256` and `map_sha256` do match the files on disk. Add the published hash if the receipt is meant to verify files byte-for-byte (F9).

## 3. Shellshocker: artillery or renamed gun?

Source facts (armart.lua): `hightrajectory = 1` on the unit (l.15) and weapon (l.116), `mygravity = 0.276` (l.118), `weaponvelocity = 600` (l.128), `range = 710` (l.121), `reloadtime = 4.3` (l.122), `areaofeffect = 75` (l.108), `accuracy = 175` (l.107), `onlytargetcategory = SURFACE`, `sightdistance = 364` (l.29, **half the weapon range**), turret pitch 40 deg/s (l.130).

Derived (ballistic solution of `engine.rs:3478-3523`, high root; `runs/ach-604` arithmetic):

| Range | high-arc launch | flight | apex | low-arc flight |
| --- | --- | --- | --- | --- |
| 300 | 84 deg | 4.80 s | 717 | 0.50 s |
| 461 (its stand-off) | 80.7 deg | 4.77 s | 706 | 0.78 s |
| 710 | 75.3 deg | 4.67 s | 678 | 1.22 s |

Compare the other roles' flight: Pawn/Blitz 180 / 600 = 0.3 s, Rocketeer 475 / 190 = 2.5 s, beam units 0 s. Paper dps: Shellshocker 42.3, Rocketeer 41.3, so the Shellshocker's distinguishing properties are range (1.5x Rocketeer, 3.9x Pawn), splash radius 37.5 (1.6x Rocketeer, 9x Pawn), arc (shells clear friendly units; `first_unit_blocker_in`, `engine.rs:3701`, tests the arc height against unit vertical bounds), and a flight time long enough to miss anything that keeps moving. Splash falloff is tuned to artillery (0.15 edge).

Measured in the native kernel (probe p1, Shellshocker + one Tick spotter against a lone Bot Lab 900 elmos away, seed 7):

- The Shellshocker walked to x = 1341-1347 and stopped, 453-459 elmos from the lab, i.e. the Charge stand-off 0.65 x 710 = 461.
- Eight large damage events, spaced 132, 128, 130, 130, 130, 130, 130 ticks apart (reload 4.3 s = 129 frames), each 147-169 damage (mean ~160 against nominal 182, see 4.2). The first impact is at tick 328, after about 105 ticks of walking into range, aiming and the ~140-tick flight.
- 8 shells x ~160 = ~1290 of the lab's 2900 hp, the Tick supplied the rest at its own steady 38-39 dps; the lab died at tick 1336.
- Clean-bearing DPS probe (p4): Shellshocker adds 40.5 dps (96% of paper 42.3).

So the weapon is faithfully artillery-shaped. What it is not (yet) is *used* as artillery:

- Fire control is automatic, nearest visible enemy within any weapon range (`world.rs:4106-4150`, `.min_by(distance)`), because `commands.rs:35-40` refuses explicit focus-fire and the executors only issue Move. Recoil instead ranks targets by distance, health, damage-versus-armour and unit power (`RecoilEngine/rts/Game/GameHelper.cpp:740-775`). An artillery piece will therefore lob 4.7 s shells at the nearest sprinting Pawn instead of the grouped or stationary threat.
- Probe p6 (defend a lab with Shellshocker + Tick against three Pawns rushing from 600 elmos, coordinated, seed 7): the Shellshocker scored **0 damage** on all three Pawns (each finished 0/370 damaged); the Pawns then took the lab to 2243/2900 damage. The same slot held by a Centurion killed all three Pawns and the enemy Tick and lost 140 hp, the lab took zero damage; held by a Pawn the lab took 2104 and the Pawn died. Single seed, single geometry: this is an existence demonstration, not a rate.
- In the same probe the Shellshocker did not stay near the asset: its Kite stand-off point (0.85 x range from the contact, `formations.rs:184-186`) runs away along the contact-to-unit ray as the Pawns advance, and it ended at (80, 1092) in the map corner with 162 hp lost. With the authority region equal to the whole map nothing stops this.
- Sight 364 < range 710: it can only shoot what a teammate or the recon Tick sees. The 4.7 s flight means a spotter loss also strands shells in flight. The platoon features do not know this.

## 4. Measured behavior

### 4.1 Sampled root replays

| Replay | What it is | Result |
| --- | --- | --- |
| `runs/bar-role-raid-smoke` (04:08) and `runs/bar-role-development-controls` (04:08) | `map_path: null` in the manifest; no map movement classes | **No unit moved in 1800 ticks** (path length 0 for all ten units; every development raid/withdraw scored 0 damage / `deadline_exceeded`). Not valid role evidence. Root's later runs fixed it. |
| `runs/bar-role-raid-moving-smoke` (04:09), raid-open-road seed 7, coordinated | uses `inputs/map.json` | Peak per-unit speeds equal the catalog values (Pawn 87.0, Blitz 101.0, Rocketeer 50.7, Tick 132.0, enemy Centurion 45 with brief transients, below). Plan: Pincer, squads 2/2/1. The Tick reached the lab at tick ~107 and was the only attacker until ~560. The lab reached 0 at tick 1148; all five raiders died by tick 1350 (the 5v4 force meets the defenders at the map centre; 297, 298, 299 die at ticks 264, 341, 540). Raid success rests on a 26-resource Tick plus one late Pawn. |
| `runs/bar-role-development-moving-controls` (04:09) | 6 fixed plans x 3 development scenarios | Legacy 2/3, coordinated 2/3, direct 2/3, pincer 2/3, screen 1/3, regroup 1/3; withdraw-southwest-column 0/6 (`deadline_exceeded`). This is root's table; I only note that raid success varies with plan on one seed. |
| My probe `runs/ach-604/probe-crossfire-coord` (frozen `training/raid-crossfire.json`, seed 7, coordinated) | the only sampled run with Shellshockers on both sides | Raid succeeds, losses 5. Squads (spawn-order pairs): 1 = Blitz+Pawn, 2 = Rocketeer+Pawn, 3 = Shellshocker+Centurion, 4 = Tick. Pincer then Direct. The Shellshocker spends ~1000 ticks walking to its stand-off, enters the enemy Centurions' reach (nearest enemy 320-400) between ticks 480 and 720 and drops 620 -> 79 hp, then stands at 446-468 from the lab (0.65 x range) from tick ~1020 and survives. The Rocketeer dies first (tick 456). The Blitz and one Pawn flank to the lab. Peak speeds equal catalog. |

Recon Tick: `recon-side-*` is an ordinary armed combat-role unit. It is counted in `initial_combat`, in survivor fractions and in the 75% withdrawal gate, it receives its own squad or joins one, and it usually becomes the objective's main damage source (p4: 38 dps, 95% of paper, equals Pawn+Blitz combined in this kernel). The fixture comment says it is for disclosure only; behaviour does not.

### 4.2 Measured DPS against the Bot Lab (flat map, seed 7, coordinated)

Method: unit + Tick spotter (the Tick placed on a bearing that does not block the line of fire), steady-state lab hp slope after both are in range, minus the Tick-alone baseline of 38.0 dps. Probes p4-*, `runs/ach-604/rate3.py`.

| Role | Paper dps (burst x damage / reload) | Realised | Ratio | Resource value | Realised dps / value |
| --- | --- | --- | --- | --- | --- |
| Tick (armflea) | 40.0 | 38.0 | 95% | 26 | 1.46 |
| Pawn (armpw) | 90.0 | 23.3 | **26%** | 69 | 0.34 |
| Blitz (armflash) | 90.0 | 21.3 | **24%** | 125 | 0.17 |
| Rocketeer (armrock) | 41.3 | 42.7 | 103% | 136.7 | 0.31 |
| Centurion (armwar) | 183.3 | 192.7 | 105% | 321.7 | 0.60 |
| Shellshocker (armart) | 42.3 | 40.5 | 96% | 171.7 | 0.24 |
| Pawn with AoE=0 (probe catalog) | 90.0 | 88.8 | 99% | 69 | 1.29 |
| Blitz with AoE=0 (probe catalog) | 90.0 | 85.8 | 95% | 125 | 0.69 |

Why Pawn/Blitz collapse (`engine.rs:4670-4720`, `collect_impact_hits`): an impact with `radius > 0` damages every unit whose **centre** is within `radius + unit radius`, with factor `edge + (1 - edge)(1 - min(1, d/radius))`, where `d` is the distance from the impact point to the unit centre. With radius 4, edge 0.15 and a 6.5 degree spray cone at 100-130 elmos (lateral spread +-12-15 elmos), roughly two thirds of the pellets land farther than 4 elmos from the centre and are paid 15%. The expectation is ~0.29 (Pawn) and ~0.27 (Blitz), matching the observed 0.26 and 0.24. Recoil does the opposite: `GameHelper.cpp:132-149` measures `expDist` to the collision volume's **surface** (`GetPointSurfaceDistance`) and gives full damage when `expDist < 1`; a colliding projectile detonates on that surface. The same difference trims Shellshocker shells on the lab (mean ~160 of 182; the lab's 84-wide box has a surface well inside the shell's 37.5 splash).

Other measured and modeled interactions:

- **Flanking bonus (BAR modrule `modrules.lua:46-50`, default mode 1, min 1, max 2, modeled at `engine.rs:4331-4353`)** multiplies damage by 1.0-2.0 depending on the bearing relative to a slowly swinging per-unit direction. Against the stationary lab I saw 1.0 per-pulse for the first hits, 1.84x for a later bearing (Tick pulses 8.0 -> 14.7 per frame in the raid-open-road replay), and ~1.5x when the spotter attacks from 90 degrees to the main group. The first DPS design (p3) was biased by this by up to 1.57x; p4 uses bearings within ~30 degrees. The policy has no feature for bearing.
- **Allied line of fire**: with the Tick standing on the Rocketeer's line (probe p2), the Rocketeer fired once (tick ~26) and was blocked for the remaining 2100 ticks (`avoid_friendly`, `engine.rs:3200-3216`); the lab was then damaged by the Tick alone. Shellshocker shells arc over screening units (the height test), Rocketeer rockets do not. This is Recoil-faithful behaviour; the executor puts units on converging lines (section 5).
- **Friendly splash is off**: both `Impact` constructors set `hits_allies: false` (`engine.rs:3911,3951`), whereas Recoil only exempts the owner (`GameHelper.cpp:122`, `ignoreOwner`). Rocketeer and Shellshocker splash can never hurt their own squad in this kernel.
- **Movement transients**: per-tick speed exceeds the catalog maximum on ~1-2% of ticks (Centurion up to 67 against 45, Pawn up to 96 against 87, Shellshocker once 63 against 54), consistent with the collision-separation shove (`engine.rs:2844`) but not traced further. Fast units that arrive at a stand-off point (Tick, Rocketeer) keep rotating their hull at 2x catalog turn rate (10.39 rad/s Tick) with 0.5-4 elmos of drift per 100 ticks. Cosmetic for these weapons; noted for replay readers.
- Reload semantics match Recoil: reload starts at the first shot of a burst, the next burst waits for both the reload and the salvo (`engine.rs:3148-3154`, `Weapon.cpp:441-447,510`).

## 5. Limits in the shared squad executors and platoon planning

Read from `crates/ach-core/src` (line numbers current):

1. **Squads are spawn-order pairs, not roles** (`runtime.rs:419-421`: `SquadId(total_members / 2 + 1)`). Composition is whatever order the fixture lists spawns. In `raid-crossfire` that makes squad 3 = Shellshocker + Centurion (speeds 54 and 45, ranges 710 and 325, 330 elmos apart at stand-off) and leaves the Tick alone.
2. **One role-blind rule per mode** (`formations.rs:178-200`): Charge goes to `contact.toward(unit, 0.65 x own range)`, Kite to `0.85 x own range`, Orbit/Encircle to `0.70 x own range`; slots are a fixed 32-elmo grid (`:173`). Range is the only role signal. No unit-radius, speed, armour, splash or sight awareness.
3. **Converging stand-off lines** cause the friendly-fire blocking in 4.2: short- and long-range members head for different points on the same ray from the contact, so the Pawn or Tick stands in front of a Rocketeer's line.
4. **Kite is a pursuit-rate rule, not a retreat plan**: the stand-off point slides back along the contact ray as the threat advances, so slow artillery (54) loses to Pawns (87) and, with a whole-map region, retreats to the map edge (probe p6).
5. **No speed matching**: every unit moves at its own speed to its own point. In the `raid-crossfire` probe the Shellshocker was 550-780 elmos from the centroid of its allies (which include the far-ranging Tick and flankers) while crossing the map. The plan stages (`Staging` times out at 240 ticks, `platoon_plan.rs:67`) are far shorter than a 2000-elmo trip at 45-54 elmos/s (37-44 s = 1100-1300 ticks).
6. **Squad strength = sum of health** (`platoon_plan.rs:301`), used to rank squads for Spearhead/Flank slots; it ignores dps, range and cost, so a 1590 hp Centurion pair outranks everything.
7. **No target logic at all**: `assignment.target` is only a movement goal; weapons auto-fire nearest-first (section 3), so the named RAID target is hit only if nothing nearer is visible.
8. **Scoring and gates count units, not value** (`ach-train/src/lib.rs:173-195`, 12 x surviving fraction; withdrawal requires 75% of initial combat units): losing a 322-resource Centurion equals losing a 26-resource Tick, and the armed Tick is in the denominator.

## 6. Feature normalization (`platoon_policy.rs`, schema `ach-platoon-features-v1`, 43 inputs)

- Range inputs are divided by 512 and clamped (`:152-161`): Pawn/Blitz 0.35, Tick 0.27, Centurion 0.63, Rocketeer 0.93, **Shellshocker 1.00 (710 clamps)**. Rocketeer and Shellshocker are nearly indistinguishable and anything beyond 512 is invisible. `known_enemy_max_range_512` has the same ceiling, so an enemy Shellshocker reads as "range 512".
- Speed is divided by 100 and clamped (`:163-170`): Blitz 1.00 (101) and Tick 1.00 (132) are identical; Pawn 0.87; Shellshocker 0.54, Rocketeer 0.51, Centurion 0.45 are close together.
- `support_cohesion_fraction` uses `reach = longest member range` as its radius (`:228-235`). One Shellshocker makes the cohesion radius 710 for the whole platoon, so a column stretched over 500 elmos still reads fully cohesive.
- Missing absolutely: composition (how many artillery or skirmishers), absolute hp, firepower, cost and enemy hp/dps/cost. `UnitProfile.damage` is computed (`ach-minibar/src/observation.rs:97`, sum of per-shot damage ignoring burst: Pawn 9, Shellshocker 182, real dps 90 versus 42) but no feature reads it. Only counts, mean speed, min/max range, hp *fractions* and mission/stage flags reach the network. A 4v4 of Pawns and a 4v4 including Centurions and a Shellshocker are indistinguishable except through range/speed aggregates; outnumbered (raid-open-road value ratio 0.51) is not representable beyond `current_contacts_16`.
- The action set is four whole-platoon plans (`direct/screen/pincer/regroup`); even a perfect feature vector could not assign "artillery behind, infantry forward", because roles are squad slots, not unit classes.

## 7. Scenario value balance (paper stats, from the published files)

Resource value (metal + energy/60) of mobile combat units per side, learner = side 0: training raid-open-road 426 vs 837 (0.51, hp 0.53, paper dps 0.64, no Shellshocker or Centurion on the attacking side), raid-crossfire 919 vs 1009 (0.91), development raid-ringed-nest 919 vs 687 (1.34), assessment raid-narrow-center 678 vs 687, raid-two-lane-breach 919 vs 824, withdraw-double-pursuit 1340 vs 975 (1.37), defend-central-factory 596 vs 713 (0.84). The AoE issue (4.2) acts on top of these: it shifts real strength toward Centurion/Rocketeer/Shellshocker/Tick and away from Pawn/Blitz, which the paper ratios do not show. Re-derive these after F1.

## 8. Follow-up tasks for root (priority order)

- **F1 (HIGH, before interpreting the overnight result): decide and fix the splash model.** Options: (a) patch `collect_impact_hits` to use surface distance (`max(0, d - unit_radius)`, full damage below 1 elmo, the Recoil formula `(R + 0.001 - s)/(R + 0.001 - s*edge)`) and a direct-hit branch for projectiles that collide with the target; add MiniBAR tests; or (b) accept and document the approximation and label the current campaign "MiniBAR-splash-v0". Either way, treat results from the in-flight bundle as measuring a world where Tick > Pawn+Blitz, and re-run the scripted baselines and fixtures after the patch (new campaign identity; scenario value ratios will shift, e.g. 3 Pawns versus a Centurion). Probes to reuse: `runs/ach-604/probes/p4-*`, `p5-*`, script `rate3.py`/`rate5.py`.
- **F2: expose per-unit firing and damage accounting in the referee/replay**: `battle.scores[].firing` (shots fired, ready checks, blocked_friendly, blocked_terrain, blocked_resources) and damage dealt per shooter definition. Without it role usefulness had to be inferred from hp curves.
- **F3: role-aware executors, first the cheap parts**: (a) form squads by role/speed class instead of spawn pairs, or at least assert composition per fixture; (b) separate stand-off bearings by range class so short-range units never stand on a longer-range unit's line; (c) a platoon-speed cap (slowest member) while staging, and a per-role arrival time for Staging; (d) artillery mode that holds a stand-off near the protected asset or anchor and refuses Kite retreat beyond the region guard (use the asset leash, not the whole map).
- **F4: fire control**: add Recoil-style weapon target priority to MiniBAR automatic targeting (`GameHelper.cpp:740-775`: distance, health, damage-versus-armour, power, in-front angle) or a bounded artillery rule (prefer stationary or clustered contacts, skip fast movers). ACH-507 shows unbounded Attack is harmful, so keep it out of the executors.
- **F5: feature schema v2** (bump `FEATURE_SCHEMA`, new campaign): normalise range and speed by catalog maxima or log scale (no clamping at 512 and 100), add per-class composition fractions (long-range, fast, heavy), absolute hp and realised-dps sums for own and known enemy, a cost/value ratio, remove the `reach`-inflated cohesion radius (use a fixed or median-range radius), and wire `UnitProfile.damage` to burst dps. Do not change features during the overnight run.
- **F6: friendly splash and recon accounting**: set `hits_allies` according to Recoil semantics for the BAR catalog (owner only exempt) behind a flag, add a Shellshocker/Rocketeer-on-own-line fixture; declare the recon Tick a scout (exclude from the withdrawal denominator or weight survival by resource value, `ach-train/src/lib.rs:173-195`).
- **F7: validate map presence**: the runner accepted `map_path: null` with an external catalog and produced zero movement (the 04:08 smoke runs). Reject external catalogs without a map that lists every catalog `movement_class` (there are `target/bar-curriculum-missing-movement-map` artefacts, so confirm the regression exists), and have supervisor smoke gates fail on `path == 0`.
- **F8: terrain and slope** (after the overnight run): the flat map hides what makes artillery and tracked/legged classes different (ridge blocking of direct fire, high-arc clearance, slope speed). Add at least one ridge fixture and publish the `maxslope x 1.5` and movedef modifiers.
- **F9: provenance**: add the published-file SHA-256 of each case beside `source_sha256`, and the probe/catalog freshness commit of RecoilEngine.
- **F10: glossary** (`asym/UNIT_FIELD_GLOSSARY.md`, per CLAUDE.md; I did not edit it): `beamtime` also spreads beam damage over `int(beamtime x 30)` frames (`BeamLaser.cpp:104-106`, `WeaponDef.cpp:143`), current entry says visual only; add the BAR `flankingBonus` modrule (`modrules.lua:46-50`, `Unit.cpp:1191-1220`), splash falloff from collision-volume surface (`GameHelper.cpp:132-149`), weapon target priority, and that `alldefs_post.lua:1069` turns `impactonly` beams into AoE 11.

Coordination with ACH-603: I did not re-derive destruction-evidence semantics. In the sampled runs `evidence_unavailable` on RAID appears alongside referee success exactly as ACH-603 section 1 describes; I treat it as that known cause, not as a role-execution defect. Kill-in-LOS frequency: in `bar-role-raid-moving-smoke` the Bot Lab was in line of sight of the Tick continuously from tick ~107 to its death (observation `line_of_sight` at tick 900).

## 9. Limits and assumptions

- Probes are single-seed (7) on one flat map; DPS tables are steady-state slopes with a Tick spotter and have a few percent error; flanking-bonus effects were controlled only by bearing placement.
- Artillery performance against moving targets was shown by one defend probe (existence, not rate); I did not measure hit rate against movers directly.
- The shared Rust/Python sources I read are the working tree at audit time (ach dirty, minibar dirty per the run manifests); the overnight binary may differ. All probe binaries are copies, none was rebuilt.
- Splash/ballistic statements about Recoil are from source reading plus the measured kernel; no running BAR game was captured.
- Overspeed transients and Tick/Rocketeer hull spin were observed but their cause was not traced into `separate_collisions`/the mover.
- Nothing was built or tested; CPU use was one ~1 s probe run at a time (about 35 runs).
