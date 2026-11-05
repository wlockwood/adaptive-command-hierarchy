# ACH-1066: costly raid encounter audit

Read-only audit of `runs/procedural-overnight-2026-10-23-review`, generator, adapter and controller sources. No training, Cargo, native execution or source changes. Case numbers below are zero-based comparison indices, not filenames: case 9 is `development/0000.json`.

## Main result and resource setup confound

The final policy adds **4329.33** metal-equivalent loss across all 12 paired cases (`metal + energy / 60`). Cases 2, 4, 8 and 9 contribute **4202.67**, or **97.1%** of that increase. All four are raids. These metrics distinguish outcome changes from tactical causes; they do not contain the per-decision evidence needed to attribute those losses to a particular plan or execution behavior.

**The requested 100000 starting energy is effectively capped at 1000.** The scenario and captured configuration request 100000, but `crates/ach-minibar/src/runner.rs:714` supplies starting resources while retaining default `WorldConfig.base_storage`. MiniBAR `src/world.rs:252` clamps starting resources to base storage; its default base storage is 1000 (`:302`). These metrics show zero energy generation and per-side energy spent plus stored equal to 1000. This is a concrete setup limitation, shared by both policies, whose tactical consequences depend on composition and firing choices.

Case 9 makes the limitation especially visible: its only attacker, **legsrail / Arquebus**, has an 850-damage, 850-range railgun costing **400 energy per shot**, reload 7 seconds, sight 700, and move speed 42 in the frozen catalog. Both policies spend 800 energy and end with 200; with no generation, that pool cannot fund another rail shot. The source weapon resource gate refuses shots without enough resources (`MiniBAR src/engine.rs:3516`). This supports investigating energy starvation; it does not by itself prove when the shots occurred or why the final policy died. Value parity in purchase costs is not sustained combat capability parity under this budget.

## Encounter facts

| Case | Own / enemy | Resource ratio enemy/own | Terrain / horizon | Squads, scouts own/enemy | Additional own value lost |
|---|---|---|---|---|---|
| 2 | Legion 9 / Armada 37 | 1.1488, parity | ridge, 5400 ticks / 180 s | 1/3 squads; 0/3 scouts | 1086.67 |
| 4 | Armada 160 / Legion 52 | 0.8981, parity | flat, 8700 ticks / 290 s | 15/5 squads; 4/1 scouts | 1102.00 |
| 8 | Legion 42 / Armada 50 | 1.1365, disadvantage | flat, 5400 ticks / 180 s | 14/7 squads; 2/1 scouts | 1014.00 |
| 9 | Legion 1 / Armada 7 | 1.0657, parity | choke, 3900 ticks / 130 s | 1/4 squads; 0/0 scouts | 1000.00 |

Case 8 targets a 1.3179 enemy/own value ratio with 15% tolerance around that target; its realized 1.1365 is inside that tolerance. Its disadvantage label does not mean a realized 25% minimum disadvantage. No sampled case here establishes balanced matchups in HP, DPS, range, weapon resource demand, or formation geometry.

- **Case 2:** Own roster is two legaskirmtank and one each legavroc, legcen, leggat, leggob, leglob, legmed and legsrail. Enemy is 10 armpw, 8 armrock, 6 armfast, 4 armart, 3 armflea scouts, 2 armstump and one each armfido, armflash, armham, armmanni. Both raids fail. Initial loses 7/9 units and 2768.67 value, damages the asset 0%; final loses 8/9 and 3855.33 value but damages the asset 17.26%. Enemy losses rise from 19 to 30. This is greater engagement/progress with greater cost, not simply uniformly weaker combat.
- **Case 4:** Own roster contains 33 armfast, 25 armpw, 21 armmanni, 21 armstump, 19 armfido, 14 armrock, 9 armwar, 8 armart, 4 armham, 4 armflea scouts and 2 armflash. Enemy is 15 legmed, 10 legsrail, 8 legavroc, 5 legstr, 4 legkark, 3 legaskirmtank, 2 legcen, 2 leggat, and one each legaheattank, leglob, legscout. Both raids fail with zero target damage and near-total value loss: 58952.33 becomes 60054.33 out of 60782.33 initial value. Final loses fewer bodies (155 versus 158), but retains less value (728 versus 1830); cheap survivors can invert the count-based impression. Flat terrain rules out a central choke as the shared explanation for these two failures. Large formation arrival, firing access and resource constraints remain hypotheses.
- **Case 8:** Own has 8 leggat, 6 legcen, 5 legaskirmtank, 4 legaheattank, 4 leggob, 3 legkark, 3 legsrail, 2 legstr, 2 legscout, and one each legavroc, leglob, legmed, legmrv, legrail. Enemy has 11 armflash, 10 armmanni, 10 armstump, 7 armfast, 3 armfido, 3 armwar, 2 armham, 2 armrock, 1 armart and 1 armflea. Both succeed and destroy the same 49/50 enemy units. Final succeeds **916 ticks / 30.53 s earlier** (3106 versus 4022), but loses 18 versus 13 units and 4479.67 versus 3465.67 value. This is a real speed/casualty tradeoff in the metrics; logs are needed to distinguish deliberate earlier commitment from poor exposure management.
- **Case 9:** One legsrail faces armart, armflash, two armham, armpw, armrock and armstump. Initial survives without target damage; final loses the sole 1000-value unit, still without target damage. Initial ends `evidence_unavailable`, final `lost_force`. Choke pathing, exposure, target selection and the two-shot energy budget are precise competing explanations to inspect, not established causes.

## Opponent, defense and legal observations

The paired comparison keeps the same scenario, seed and opponent in each arm; captured metrics identify side 0 as learned and side 1 as **legacy**, with both sides using `combat_execution=coordinated`, supported station recovery and separated surround transit. This is fair for the paired policy change. It does not isolate learned versus scripted plan selection alone: `runtime.rs:1472` routes Legacy through bounded defense commands, while non-Legacy uses plan directives and additional navigation. The opponent is one fixed scripted system, not a broad adversary population.

All five learned-side Defend cases succeed with either model, but completion counts alone do not prove tactical activity. ProtectUntil can complete by keeping an asset alive until deadline (`brains/platoon.rs:72`); no enemy destruction requirement is implied. Confirm actual incoming threat, damage, shots and defense movements before calling these defense improvements. Conversely, the four audited enemy defenders are not universally passive: case 4 kills nearly the entire attacking force; case 8 loses its asset. Metrics do not show how actively they repositioned.

All scouts listed above have explicit `reconnaissance` jobs from tick 0 through horizon, with evasive scouting enabled. They are excluded from normal platoon/formation orders by the scouting contract, rather than silently used as chaff. Mobile-budget totals include them. Count parity therefore also differs from the number of attached combat units (e.g. case 4: 156 attached attackers versus 51 attached defenders).

Each side has a physical radar 320 units from the protected asset; frozen catalog radar radius is 2100. The attacker radar is a forward fixture near the enemy asset, recorded outside the mobile budget. This gives legal initial radar coverage of the target, but does not guarantee identification, LOS, health knowledge or witnessed destruction. Scenario sensor fields of zero do not erase source catalog sensor ranges: `runner.rs:313` loads catalog definitions, while the synthetic sensor override is only in its no-catalog fallback. Catalog sight, terrain LOS and physical radar destruction still matter. All four pairs have zero engine rejections and zero actor/referee completion disagreements, which rules out those reported failure classes, not blocked motion or blind fire.

## Questions for paired full captures

1. Case 9: At what ticks are the railgun's first two shots fired, at which targets, and with what results? Does remaining energy drop below 400 before any asset firing opportunity? Does the final policy then keep advancing into multiple enemy ranges? Compare the first differing learned decision, legal action mask, plan/stage/dwell and target contact identity.
2. Case 2: Is extra asset damage bought by a different commitment timing or focus choice? Which additional expensive unit dies, where, and while facing which enemies? Does the mixed single squad force short-range members to expose long-range or energy-limited members?
3. Case 4: Do the 15 squads arrive piecemeal or crowd a shared firing envelope? Compare formation/station goals, arrival spread, fire obstruction, unit ranges and deaths by definition. How many useful shots do the many energy-using units get before the shared pool depletes? Are expensive units stranded while cheap scouts survive?
4. Case 8: Locate the five additional casualties relative to initial asset-destruction time and the final policy's earlier commit. Are they early exposure losses or deaths avoided in the slower run through different focus/spacing? Check whether completion timing changes the available combat interval.
5. Across cases: track own energy alongside shots, identified enemy value share, unknown-contact fraction, target_current_los and target_health_known. Distinguish radar position from identified tactical strength and witnessed objective evidence. Compare terminal reason with actual target survival rather than interpreting `evidence_unavailable` as a sensor bug.

Intermediate checkpoint comparisons should use exactly the same 12 cases and fixed seeds/opponent. They can show when this observed regression emerged, but selecting a checkpoint on this sample consumes it as development evidence. No further training or promotion is authorized by this audit.

## Minimal opt-in storage correction proposal

Requested by root after the confound was reported; design only, no source edits in this audit.

- Add `EpisodeConfig.base_storage: Option<ResourceAmount>` with default `None` and `skip_serializing_if=Option::is_none`. On `None`, construct precisely the old `WorldConfig` default capacity. On `Some`, validate finite nonnegative metal/energy and pass that capacity into `WorldConfig` before constructing the world. This keeps existing scenario JSON, default behavior and identity serialization intact while binding an explicit new capacity into corrected scenario fingerprints.
- Procedural generation explicitly requests metal storage 1000 and energy storage at least 100000, alongside existing start metal 0 / energy 100000. Record requested start/storage and effective starting pools in the run receipt. A 100000 pool corrects this specific clamp but is still a finite experiment budget; it is not proof that hundreds of energy weapons remain supplied for the full horizon. If sustained fully supplied combat is the intended contract, compute a declared upper bound from roster weapon costs, reloads and horizon instead of assuming 100000 suffices.
- Do not use `World::set_team_starting_resources` alone: `MiniBAR world.rs:867-883` explicitly clamps to the team's current capacity. No public per-side capacity setter was found. `World.teams`, `WorldTeam.base_storage` and economy fields are public, but mutating these directly is unnecessary for the symmetric generator and can leave effective capacity or conservation baselines inconsistent. A shared constructor-level opt-in needs no MiniBAR source change.
- Exact resource path: adapter `runner.rs:714` -> `WorldTeam::new` clamp in `world.rs:252-262` -> `world.rs:3959-3989` copies current economy pools into `CombatStepper` each tactical tick -> `engine.rs:3516-3522` checks and debits weapon resources -> `world.rs:4005-4016` books the spent metal/energy back into team economy.
- Verification root should run: deserialize/serialize omitted field unchanged; old default fixture retains exactly 1000 starting energy and old summary/hash; explicit 100000 capacity yields **actual** starting energy 100000 on both sides; negative/nonfinite capacity rejected; a controlled fixed-cost 400-energy shooter fires **at least three** shots and spends more than 1000 with corrected capacity; the same fixture without the opt-in remains capped at two shots. Assert conservation against the effective initial pool, not just the requested config. A full-horizon metrics pair confirms corrected case9 behavior but does not replace the controlled resource-gate test.

The old overnight run and original diagnostic must remain intact and labeled as the 1000-effective-energy environment. Corrected-capacity diagnostic comparisons require a new immutable scenario identity and must apply the same correction to every compared policy.

## Future full-horizon resource banking

Source-only follow-up requested by root. The frozen pool contains **43 distinct definitions and 42 modeled mounts**, including combat, scouts, radars, assets and products. It has **no shield, stockpile or interceptor mounts, no metal-cost shots, no positive metal/energy upkeep and no positive cloak costs**. Its nonzero weapon energy costs are armmanni 1000/reload 4.7 s; corcan 45/0.8 s; corsumo 75/0.6 s; legaheattank 5/0.0333 s (engine clamps to DT); legsrail 400/7 s. These statements were checked against the frozen diagnostic catalog, not assumed from unit names.

Ordinary fire starts a burst of `max(burst,1)` only after `reload_until`; each emitted burst shot pays its resource cost, and advances `next_shot_at` by `max(burst_rate,DT)` (`engine.rs:3238-3248,3370-3378,3395-3398`). The `projectiles` count is **not** another cost multiplier: resource debit happens once before spawning that shot's projectiles. Interceptors pay per successful interception and advance reload (`:4063-4091`). Shields can pay up to `shield_power_regen_energy * DT` per tick while regenerating, bounded by missing charge (`:3466-3477`). Stockpile production pays one full configured cost when starting each item (`:3483-3498`); ordinary stockpile launches do not pay again. Summing a firing-cost term and a production-cost term for stockpile weapons would conservatively double count, not reflect exact semantics.

For each actual side roster, include fixed radar/assets and all mounted weapons. Let K be the maximum native tactical steps through the requested horizon and `T=K/30`. A reload-based estimate `max(1,burst)*(ceil(T/max(reload,DT))+2)*cost` per ordinary mount is useful and conservative for these short fixtures, but a strict arbitrary-configuration guarantee must account for f32 timing and engine cadence rather than claiming the ideal real-number reload equation is exact. The mechanically simple guaranteed ceiling for current mounts is **K emitted shots per mount**: the loop can emit at most one ordinary shot per mount per tactical tick. This ceiling also safely covers the bounded stockpile-production/interceptor rate when supported. Sum `K*max(energy_cost,0)` and `K*max(metal_cost,0)` by side; shield mounts instead add `K*DT*max(shield_power_regen_energy,0)` with upward numerical margin. Burst/projectiles do not exceed the one-emission-per-tick ceiling. Explicitly reject unsupported or missing weapon fields instead of silently budgeting zero.

To make a tighter guaranteed bound, derive a lower bound on reload separation in engine ticks from its actual f32 time/reload implementation, use `min(K, burst_count * burst_start_bound)` and test fractional/clamped reloads. Keep the K ceiling as a fallback. Do not silently treat a reload-derived estimate as a proof for future engine revisions.

Current diagnostic reload-based estimates (including two extra burst starts) illustrate why a 100000 minimum alone is inadequate:

| Case | Side 0 energy estimate | Side 1 energy estimate |
|---|---:|---:|
| 2 | 11200 | 41000 |
| 4 | 1344000 | 219510 |
| 8 | 141640 | 410000 |
| 9 | 8400 | 0 |

The K-per-mount ceiling is deliberately looser. Choose and record a named, versioned bank contract with per-side weapon/regen/upkeep components, effective horizon/tick rate and numerical headroom. Shared symmetric resources can use `energy=max(100000,side0_bound,side1_bound)` and `metal=max(existing_metal_minimum,side0_metal_bound,side1_metal_bound)`; storage must be at least the corresponding bank. No metal/energy conversion is needed or justified. A tight estimate may be reported separately from the guaranteed ceiling.

If future pools add upkeep or cloak, include `T*sum(max(upkeep,0))` for every potentially active starting unit and `(ceil(T/0.5)+1)*0.5*max(cloak_cost,cloak_cost_moving,0)` for any unit allowed to cloak. `world.rs:3735-3741` accounts upkeep and `:1648-1662` charges successful half-second cloak checks. Negative upkeep is income, not negative demand; do not rely on optional income to fund the bank. If construction/reinforcements can introduce units, this starting-roster bound is incomplete: disable that mode for the guarantee or include all spawn/build and subsequent operating costs. Current scenarios request no reinforcements and start with zero metal.

## Final source review of implemented correction

The implemented `EpisodeConfig.base_storage` matches the proposed compatibility contract: `None` default, omitted serialization, finite/nonnegative validation, and exact old `WorldConfig` storage fallback. The new native test meaningfully isolates the correction with five 600-energy shots under explicit capacity versus one under legacy storage; other tests cover actual starting pools and invalid inputs. Root owns execution of these tests and native qualification; this reviewer inspected the tests but did not run Cargo/native.

The generator's implemented `(horizon_ticks+2)*energy_cost` per starting mount is a conservative bound for the **currently qualified 43 definitions**, with symmetric bank `max(100000, rounded per-side allowance)` and explicit matching storage. Bursts and projectile fanout are handled consistently with the one-emission-per-mount-per-tick source limit. **No critical blocker found in the qualified current path.**

Remaining extension limitation: `weapon_energy_allowance` does not itself reject unsupported shield regeneration, metal weapons, upkeep or cloak costs, and missing weapon energy fields silently mean zero. Its docstring restricts the promise to the qualified pool, but a future pool extension could violate that premise without an error. Before extending the pool, add a fail-closed supported-cost check or budget those sources explicitly. Do not describe the present implementation as a universal full-horizon guarantee for arbitrary catalogs. This is not a blocker for the source-qualified current pool, whose unsupported demand types were checked absent above.

## Tracking summary (2026-10-24)

Status: AUDIT COMPLETE. Owner: GPT-6.1 Sol Medium.

[Encounter/resource audit](ACH-1066-encounter-audit.md); source cost, railgun energy starvation and scenario assumptions.
