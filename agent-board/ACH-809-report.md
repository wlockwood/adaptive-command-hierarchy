# ACH-809 report: synchronized approach and fire-support probe

Status: DONE (Claude sub-agent). No production source, frozen training input, sibling MiniBAR, other agent's file or Git state was changed. Everything was built and run in the ignored scratch tree `runs/ach-809/` (about 1.7 GB, one shared `CARGO_TARGET_DIR`).

## Verdict

**Mixed, mechanism-positive, outcome-inconclusive. Do not make it the default and do not claim a raid-goal improvement.**

- Question: can an observation-legal, range/speed-aware approach bring fast short-range members into combat alongside slower support, reducing the remaining staggered arrival and early losses?
- The staggered arrival is real and large (measured below): in the BAR training/development raids the first unit is in range of the defenders 234-578 ticks (8-19 s) before the last, and the fast short-range units die before the slow support arrives.
- A small post-processing pacer ("hold an ahead-of-schedule member where it stands until the slowest member's remaining travel time catches up") **does** reduce that stagger and raises concurrent firing opportunity, robustly, in every one of the 24 BAR and 40 authored perturbed pairs (first-in-range spread -182 / -158 ticks, 24/24 and 40/40 pairs better), and cuts destination-change churn by about a third.
- It **does not** produce a supported goal-success gain. On the three BAR training/development raids the success rate is unchanged (1/3 fixtures succeed with and without it) and blue casualties/HP are a wash (blue HP lost +48 +- 54, 6 better / 7 worse); the sign even flips by fixture. The casualty benefit is moderate and consistent only in my authored speed-heterogeneous cases (blue HP lost -405 +- 79, 27 of 40 better; early losses -0.35 +- 0.10), and the headline goal gain on the best authored case (`focus-medium`, 0.00 -> 0.88) disappears under a +-80-unit start perturbation (0.12 -> 0.12).
- Costs: the first shot of the force is delayed by 340-380 ticks (11-13 s) on average, total shots fall in the BAR set (292 -> 192), and the effect depends on a deadline-reserve gate and on the slack constant (sweeps below).
- Evidence strength: strong for "arrival overlap improves", moderate for "early blue HP loss falls in speed-heterogeneous fights against an asset-anchored defender with at least ~15 s spare time", weak/none for "goals improve", and not transferable to the old region-center defender. See limits: the fights are near-deterministic, so seeds are not independent samples, and effective independent fixtures are 3 (BAR) + 5 (authored, all from one training geometry).
- Recommendation: if root wants it, ACH-811 may add it as an explicitly experimental, opt-in `Synchronized` mode with the safeguards below, preserving Coordinated as default; no promotion without a viability gate for the engagement commit (ACH-808 M1) because pacing alone cannot rescue lopsided fights (the 4-unit `raid-open-road` is a clean example: the in-range spread falls from 234 to 22 ticks and all four units still die).

## 1. What was built

Base: git `69a1b72` (crates identical to the committed `89a6ed9` control; root's later dirty working tree was deliberately not used as a baseline). MiniBAR source `12c6356` (clean `src`).

| Path (all under `runs/ach-809/`) | Role |
|---|---|
| `prototype.patch` | exact diff of the prototype against HEAD `69a1b72` (843 lines, 4 modified files + 2 new files); verified by applying it to a fresh `git archive` extract (`applied/`) and running the whole `ach-core` suite (all green, 0 failures) |
| `work/` | HEAD + patch; the tree the harness is built from |
| `head/` | `git archive HEAD` extract = the unchanged control, built by `ctl/` |
| `minibar/`, `minibar-native-shots.patch` | scratch MiniBAR copy plus a small read-only accessor (`World::native_shots`, the native launched-shot counter); no physics change; used only by the measurement harness |
| `harness/` (`h809.exe`) | runs an episode, replays it tick by tick against the recorded actions and state hashes, and measures; every replay was hash-verified |
| `ctl/` (`ctl809.exe`) | digest tool built against the HEAD crates |
| `matrix.py`, `sweep.sh`, `gen_cases.py`, `equiv.py`, `summ.py`, `paired.py`, `gridsum.py`, `report_tables.py`, `repro.sh` | drivers and analysis |
| `out/*.jsonl` | raw results (5,696 episode rows) |

### Prototype design

`CombatExecution::Synchronized` (new variant; behaves as Coordinated plus the pacer). `ApproachPacer::pace(order, snapshot, goals, commands)` in the new `brains/sync_approach.rs` post-processes the movement proposals of all squads after the formation executors, waypoint settler and navigators have produced them:

1. `goals`: each moving member's unchanged formation destination (only squads whose plan intent is Assault/Engage/Support).
2. Eligible orders only: RAID with `Destroy{target}`, `Reposition` permitted, before `min(deadline, expires)`.
3. Cohort: armed combat units with speed and range, within 1000 of the median unit position. A detached scout neither sets the schedule nor is held; a held unit that leaves the cohort resumes immediately.
4. ETA per unit (own speed): to its own weapon range of the nearest current identified armed contact with `position_error <= 48` when one is known; otherwise to its formation destination.
5. A unit is held (its `CombatIntent` destination replaced by its own current position) only while `ETA + 1.5 s < slowest cohort ETA`. The slowest is never held. A released unit is never re-held.
6. Never held (and released): a unit that can already fire (any current contact inside its own range) or stands inside a known armed enemy's weapon range + 40.
7. Finite and bounded: hold cap 45 s per unit; a free-moving unit with no ETA progress for 6 s stops setting the schedule; everything is released when `time_left < slowest ETA + 15 s` (deadline reserve); the hold point must satisfy the executor's 32-unit map inset and region guard, else the proposal is untouched; `clear()` drops every hold and latch, called on the disabled/legacy/terminal path; a new mission key resets the pacer.
8. Never reads referee/world data, never invents a target, never alters unit stats, goals, deadlines, policy masks or any destination except the hold substitution; command authority metadata (id, owner, epoch, mission, `valid_until`) is unchanged (asserted).

Runtime seam (the entire change to `runtime.rs`): stage each squad's proposals instead of submitting them, collect `goals`, call the pacer once for the whole platoon, then submit (`prototype.patch` lines 1-101). The four integration hunks:

```diff
+    /// ACH-809 prototype: Coordinated plus range/speed-aware approach pacing.
+    Synchronized,
 ...
+    /// Shared engagement and observed asset defense (Coordinated or its superset).
+    pub fn engages(&self) -> bool { matches!(self, Self::Coordinated | Self::Synchronized) }
 ...
+    approach_pacer: crate::brains::sync_approach::ApproachPacer,
 ...
+                let mut staged: Vec<CommandProposal> = vec![];
+                let mut goals: BTreeMap<UnitId, Point2> = BTreeMap::new();
 ...                         (per squad, after the existing navigators)
-                    for command in commands { self.scheduler.submit(command); }
+                    if !terminal && matches!(intent_of(id), Assault | Engage | Support) {
+                        for intent in &output.formation.intents { goals.insert(intent.unit, intent.destination); }
+                    }
+                    staged.extend(commands);
+                }
+                if self.config.combat_execution == CombatExecution::Synchronized
+                    && self.config.platoon_policy != PlatoonPolicy::Legacy && !terminal {
+                    let (paced, note) = self.approach_pacer.pace(order, s, &goals, std::mem::take(&mut staged));
+                    staged = paced;
+                    if let Some(detail) = note { events.push(event(Tier::Platoon, "sync_pacing", Some(order.key()), detail)); }
+                } else { self.approach_pacer.clear(); }
+                for command in staged { self.scheduler.submit(command); }
```

plus `engages()` replacing the two `== Coordinated` checks in `runtime.rs` and the one in `platoon_plan.rs`, the module export, and `pub use ... set_sync_param` (experiment hook, drop on integration). The complete module and its tests are in the patch (`brains/sync_approach.rs`, lines 128-484; `tests/sync_approach.rs`, lines 485-843).

### Tests

`cargo test -p ach-core --test sync_approach`: 12 tests, all pass on the patched HEAD tree and in `work/`: fast member waits and slowest never held (authority fields unchanged); release when about on schedule and never re-held; firing / enemy-envelope exemption; only precise (`position_error <= 48`) identified contacts make a waiting place unsafe, blurry and unidentified contacts are never given a guessed range; detached unit excluded; held unit that leaves the cohort resumes; stalled slowest dropped from the schedule; finite hold cap independent of deadline and stall detection; hold points obey the map inset; `clear()`, no-Reposition, deadline/expiry and non-RAID orders are untouched; determinism and mission-revision reset. I mutation-checked four of them (cap -> 0, remove inset check, drop the contact-error bound, drop the cohort-leave release): each mutation fails exactly the matching test (the first inset test was too weak and was fixed after the first mutation passed it). The full `ach-core` suite (25 test targets) passes on the patched tree. The non-raid Synchronized-vs-Coordinated equivalence below covers the inert paths.

### Control parity and inertness (checked, not assumed)

- 192 episodes (6 raid fixtures x 4 seeds x Historical/Coordinated blue x Historical/Coordinated red x as/Direct policy): scratch Historical/Coordinated state-hash + action + summary digests are byte-identical to the unchanged `69a1b72` crates (`equiv.py`, 0 mismatches).
- 48 non-raid training/development episodes (all 6 defend/withdraw fixtures of both curricula, seeds 7/31, as/Direct): `Synchronized` is byte-identical to `Coordinated`.
- 5,696 measured episodes: 0 engine rejections (scheduler `rejected`), 0 replay hash mismatches.

## 2. Diagnosis of the staggered arrival (measured)

Source stats (BAR curriculum): Blitz 101 u/s, range 180; Pawn 87 / 180; Rocketeer 50.7 / 475; Centurion 45 / 325; Shellshocker 54 / 710; Tick 132 / 140. Straight-line time to each unit's `0.65 x range` firing ring around the factory in `raid-crossfire`: Blitz 18 s, Pawns 20-21 s, Shellshocker 30 s, Rocketeer 29 s, Centurion 41 s. The fast short-range units are about 23 s (690 ticks) ahead of the heavy unit, and short-range units are exactly the ones that must cross the defenders' longer envelopes (Centurion 325, Rocketeer 475, Shellshocker 710).

Why the current engagement does not fix this (code): every squad's formation executor sends each unit at its own speed to its own goal; the engagement trigger is "any one member within `max(own range, enemy range)` of an eligible contact", which commits the whole platoon to Kite positions at `0.85 x own range` from the focus (`platoon_plan.rs::select_engagement`, `formations.rs`). The first unit to arrive therefore starts the fight for everyone, and the `Pincer` staging stage only waits for arrival near the objective, not for the slow members.

Measured, control = current default (Coordinated blue vs Coordinated asset-centered red), policy as authored, 8 seeds, deterministic replicate (jit0):

| fixture | first-in-range spread | ticks with >=4 units in range | peak units in range | blue early losses | first shot |
|---|---:|---:|---:|---:|---:|
| `raid-crossfire` (train) | 578 ticks (19 s) | 0 | 3.0 | 3.0 | tick 552 |
| `raid-open-road` (train) | 234 | 0 | 3.0 | 3.0 | tick 561 |
| `raid-ringed-nest` (dev) | 456 | 669 | 5.1 | 0.9 | tick 455 |

Per unit, `raid-crossfire` seed 19, control (first tick in own range of a red combat unit / death tick): Blitz 548 / 692, Pawn 556 / 613, Pawn 602 / 791, Rocketeer 717 / alive, Shellshocker 719 / alive, Centurion 1171 / 1304. All three fast units are dead (613-791) 380-560 ticks before the Centurion is in range, and two of three before the Rocketeer or Shellshocker are. `raid-open-road` seed 7: Blitz 558 / 567, Pawns 563 / 648 and 566 / 679, Rocketeer 792: all three fast units are dead before the Rocketeer is in range at all (peak concurrent units in range 3 of 4; never 4).

What the prototype changes in the same run (`raid-crossfire` seed 19): the Centurion's ETA (44 s) sets the schedule; the Pawns are released at ticks 735 and 780 and the Blitz at 840 (the Rocketeer and Shellshocker earlier); first-in-range spread 623 -> 362 ticks, units in range together up to 5, ticks with >=4 in range 0 -> 116. It is not zero because the pre-contact ETA is to each squad's own destination, not to the unknown defender line: the slow unit crosses the defender band earlier relative to the fast ones than the ring ETA assumes. In `raid-open-road` the spread does close (234 -> 22 ticks, all four units fire within 40 ticks) and the force still loses because it is out-gunned.

## 3. Evaluation protocol

- Scenarios (training/development only; no assessment or transfer scenario was run, tuned on or opened): BAR `training/raid-crossfire`, `training/raid-open-road`, `development/raid-ringed-nest`; the three synthetic-curriculum equivalents (neutrality check, all units speed 50); five authored focused cases built from the BAR training `raid-open-road` geometry and catalog (`gen_cases.py`: `focus-light`, `focus-medium`, `focus-art` [artillery must not close], `focus-rush-heavy`, `focus-reverse-start` [fast units start behind]) plus `focus-straggler` (detached slow unit). Caveat: I wrote the authored cases after seeing the BAR fixtures' outcomes.
- Opponents: red = current asset-centered Coordinated defender and the old region-center Historical defender, both.
- Controls: unchanged Coordinated (the current default) and, as a reference, Historical blue.
- Seeds: 7, 19, 31, 43 (training/development campaign seeds) plus 5, 11, 23, 37; assessment seeds 53/67/79/97 not used. Two replicate modes: `jit0` (as authored; the 8 seeds are near-duplicates because the fights are almost deterministic: seeds only change projectile scatter) and `jit80` (every blue starting position displaced by a seed-derived +-80 units, so the 8 "seeds" are 8 distinct geometries). Policies: as authored (Coordinated platoon heuristic) and forced Direct.
- Measurements (native replay, hash-verified; referee data used only to measure, never fed to a controller): native launched-shot counter per unit (first shot, concurrent shooters in a 60-tick window), first tick each unit is within its own range of a red combat unit and ticks with >=4 units so, blue deaths (early = within 450 ticks of first contact), blue/red HP lost, factory damage and success from the referee summary, engine rejections, destination changes > 64 units per unit from the issued commands. Shot counters give launched shots, not impacts.
- Statistics: paired differences with +-SE and better/worse/tie counts. Counts and p-values are descriptive only (shared fixtures; see limits).

## 4. Results

Control = Coordinated (current default); prototype = Synchronized with the default constants above; policy as authored; `jit80` = 8 distinct start geometries per fixture. n = paired episodes. "better/worse/tie" counts pairs by direction of benefit.

### 4.1 Asset-centered (current) defender, jit80

BAR training/development (3 fixtures x 8, n = 24)

| metric | control | prototype | delta +- SE | better/worse/tie |
|---|---:|---:|---:|---:|
| goal success | 0.33 | 0.33 | +0.00 | 0/0/24 |
| target damage | 0.47 | 0.46 | -0.02 +- 0.02 | 6/10/8 |
| blue losses | 3.96 | 4.17 | +0.21 +- 0.17 | 2/4/18 |
| early losses | 2.08 | 1.83 | -0.25 +- 0.20 | 9/6/9 |
| blue HP lost | 1979 | 2027 | +48 +- 54 | 6/7/11 |
| red combat HP lost | 2026 | 2190 | +164 +- 96 | 9/7/8 |
| first-in-range spread (ticks) | 432 | 249 | -182 +- 18 | 24/0/0 |
| first-shot spread (ticks) | 490 | 237 | -253 +- 24 | 23/1/0 |
| peak units in range at once | 3.75 | 4.50 | +0.75 +- 0.24 | 15/6/3 |
| ticks with >=4 units in range | 263 | 243 | -20 +- 41 | 13/6/5 |
| ticks with >=4 distinct shooters (60-tick window) | 180 | 141 | -38 +- 39 | 14/7/3 |
| total native shots | 292 | 192 | -101 +- 33 | 9/15/0 |
| first shot of any unit (tick) | 514 | 890 | +376 +- 32 | 0/24/0 |
| dest. changes > 64 u | 56.9 | 36.9 | -20.0 +- 4.5 | 21/2/1 |
| engine rejections | 0 | 0 | 0 | |

Authored cases (5 x 8, n = 40)

| metric | control | prototype | delta +- SE | better/worse/tie |
|---|---:|---:|---:|---:|
| goal success | 0.75 | 0.70 | -0.05 +- 0.06 | 2/4/34 |
| target damage | 0.87 | 0.84 | -0.04 +- 0.04 | 6/8/26 |
| blue losses | 3.30 | 2.98 | -0.33 +- 0.12 | 11/3/26 |
| early losses | 2.00 | 1.65 | -0.35 +- 0.10 | 10/0/30 |
| blue HP lost | 2660 | 2255 | -405 +- 79 | 27/7/6 |
| red combat HP lost | 2393 | 2442 | +49 +- 51 | 11/8/21 |
| first-in-range spread | 390 | 233 | -158 +- 17 | 40/0/0 |
| first-shot spread | 436 | 217 | -219 +- 27 | 39/1/0 |
| peak units in range at once | 2.48 | 3.67 | +1.20 +- 0.12 | 32/0/8 |
| ticks with >=4 units in range | 2 | 75 | +73 +- 16 | 28/0/12 |
| ticks with >=4 distinct shooters | 5 | 47 | +42 +- 10 | 21/2/17 |
| total native shots | 136 | 150 | +14 +- 8 | 21/18/1 |
| first shot of any unit (tick) | 553 | 893 | +340 +- 28 | 0/40/0 |
| dest. changes > 64 u | 41.2 | 27.5 | -13.7 +- 1.5 | 35/3/2 |
| engine rejections | 0 | 0 | 0 | |

Per fixture (jit80, asset-centered red; control -> prototype means of 8 geometries)

| fixture | success | early losses | blue HP lost | red HP lost | in-range spread | first shot (tick) | ticks >=4 in range |
|---|---|---|---|---|---|---|---|
| `raid-crossfire` (train) | 0.00 -> 0.00 | 3.00 -> 1.62 | 3147 -> 3060 | 2091 -> 2711 | 562 -> 337 | 554 -> 1148 | 0 -> 144 |
| `raid-open-road` (train) | 0.00 -> 0.00 | 3.00 -> 3.00 | 1470 -> 1470 | 676 -> 549 | 272 -> 32 | 527 -> 809 | 0 -> 5 |
| `raid-ringed-nest` (dev) | 1.00 -> 1.00 | 0.25 -> 0.88 | 1319 -> 1550 | 3310 -> 3310 | 460 -> 380 | 460 -> 713 | 790 -> 579 |
| `focus-light` | 1.00 -> 1.00 | 2.00 -> 1.00 | 2345 -> 2029 | 1821 -> 1904 | 494 -> 229 | 518 -> 936 | 0 -> 148 |
| `focus-medium` | 0.12 -> 0.12 | 2.00 -> 1.75 | 3035 -> 2920 | 2307 -> 2491 | 492 -> 236 | 518 -> 946 | 0 -> 68 |
| `focus-art` | 0.62 -> 0.38 | 2.00 -> 2.00 | 2682 -> 2113 | 2328 -> 2306 | 384 -> 319 | 602 -> 1047 | 0 -> 24 |
| `focus-rush-heavy` | 1.00 -> 1.00 | 2.00 -> 1.75 | 3181 -> 2384 | 3550 -> 3550 | 453 -> 290 | 538 -> 874 | 0 -> 66 |
| `focus-reverse-start` | 1.00 -> 1.00 | 2.00 -> 1.75 | 2058 -> 1829 | 1960 -> 1960 | 129 -> 91 | 586 -> 661 | 12 -> 68 |

Reading: `raid-crossfire` improves the exchange (early losses 3.00 -> 1.62 in 8/8 geometries, blue HP -270, red HP lost +576) but still fails the goal and does less factory damage (0.22 -> 0.15) because the early dash that chipped the factory is gone. `raid-ringed-nest` gets **worse** under perturbation (early losses 0.25 -> 0.88, blue HP +252, 7/8 geometries worse; one Pawn is released early and fights alone), reversing the unperturbed jit0 gain (below). `raid-open-road` closes the stagger but cannot change the result. Gains in the authored cases are consistent in blue HP but not in goals.

### 4.2 Deterministic replicate (jit0) and unperturbed gains that did not survive

| fixture (jit0, asset-centered red) | success | early losses | blue HP lost | in-range spread | ticks >=4 in range |
|---|---|---|---|---|---|
| `raid-crossfire` | 0.00 -> 0.00 | 3.00 -> 2.00 | 3129 -> 3060 | 578 -> 362 | 0 -> 115 |
| `raid-open-road` | 0.00 -> 0.00 | 3.00 -> 3.00 | 1470 -> 1470 | 234 -> 22 | 0 -> 25 |
| `raid-ringed-nest` | 1.00 -> 1.00 | 0.88 -> 0.38 | 1338 -> 1051 | 456 -> 399 | 669 -> 757 |
| `focus-medium` | 0.00 -> **0.88** | 2.00 -> 1.00 | 3050 -> 1679 | 483 -> 249 | 0 -> 116 |
| `focus-light` | 1.00 -> 1.00 | 2.00 -> 0.00 | 2380 -> 1435 | 463 -> 224 | 0 -> 119 |
| `focus-art` | 0.88 -> 0.75 | 2.00 -> 2.00 | 2650 -> 1518 | 383 -> 297 | 0 -> 52 |

The single most attractive number, `focus-medium` 0.00 -> 0.88, is exactly the kind of fixture gain the task warned about: with +-80 start jitter it is 0.12 -> 0.12, and `raid-ringed-nest` flips from better to worse. The `jit0` rows are one geometry each; treat them as demonstrations, not evidence.

### 4.3 Old region-center defender (Historical red), jit80

| family | success | early losses | blue HP lost | in-range spread | ticks >=4 in range | first shot |
|---|---|---|---|---|---|---|
| BAR (24) | 0.33 -> 0.33 | 2.75 -> 2.50 | 2073 -> 1895 | 198 -> 225 | 125 -> 65 | 237 -> 390 |
| authored (40) | 0.78 -> 0.88 | 1.62 -> 1.00 | 2093 -> 1533 | 186 -> 206 | 17 -> 61 | 312 -> 444 |

Against the defender that stands in the map middle the contact happens early and the destination-based ETA is wrong, so the stagger does **not** shrink (BAR +26 ticks, 8 better / 16 worse) and BAR joint-range time falls. The BAR blue-HP gain (-178, 9 better / 2 worse) and blue-loss reduction (-0.46, 6/0/18) are real in these pairs but arise from delayed contact, not from synchronization. The authored cases do benefit (blue HP -560, 32/8, losses -0.82, 27/0/13; success +0.10, 6/2/32, not significant).

### 4.4 Forced Direct policy and neutrality on the synthetic fixtures

| setting (jit80) | success | early losses | blue HP lost | in-range spread |
|---|---|---|---|---|
| Direct, BAR vs asset-centered red | 0.33 -> 0.33 | 2.17 -> 1.83 | 2126 -> 2133 | 436 -> 229 |
| Direct, authored vs asset-centered red | 0.72 -> 0.65 | 2.00 -> 1.57 | 2598 -> 2133 | 396 -> 238 |
| as, synthetic-old vs asset-centered red | 0.29 -> 0.33 | 2.71 -> 2.58 | 586 -> 575 | 64 -> 62 |

The synthetic raids (all units speed 50, deadlines 630-690 ticks) are inert in all but the nest because the deadline reserve disables pacing. Without the 15 s reserve (sweep `reserve_s=0..10`) the same fixtures regress: synthetic `raid-crossfire` success 0.50 -> 0.00 (all 8 deterministic replicates), factory damage 0.92 -> 0.50, because the pacer delays the contact by about 55 ticks and the tight deadline then cannot be met. This is an essential gate, not a tuning nicety.

### 4.5 Sensitivity (jit80, policy as, asset-centered red; deltas vs control)

| setting | BAR d early | BAR d blue HP | BAR d spread | authored d success | d early | d blue HP | d spread | d joint4 |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| **default** (slack 1.5, cohort 1000, reserve 15) | -0.25 | +48 | -182 | -0.05 | -0.35 | -405 | -158 | +73 |
| slack_s = 0 | -0.21 | +71 | -116 | +0.10 | -0.72 | -492 | -111 | +55 |
| slack_s = 0.75 | -0.08 | -48 | -162 | 0.00 | -0.42 | -520 | -141 | +48 |
| slack_s = 2.25 | -0.38 | +34 | -198 | -0.05 | -0.12 | -283 | -167 | +44 |
| slack_s = 3 | -0.17 | -69 | -222 | -0.10 | -0.05 | -164 | -175 | +29 |
| slack_s = 4.5 | +0.04 | -68 | -207 | -0.05 | 0.00 | -84 | -158 | +13 |
| cohort_radius = 600 | -0.17 | +114 | -224 | -0.07 | -0.35 | -439 | -162 | +76 |
| cohort_radius = 1500 | -0.25 | +50 | -181 | -0.05 | -0.35 | -405 | -158 | +73 |
| cohort_radius = 2500 | +0.04 | -87 | -377 | -0.12 | -0.33 | -618 | -299 | +97 |
| reserve_s = 5 / 10 | -0.25 | +48 | -182 | -0.05 | -0.38 | -489 | -165 | +91 |
| reserve_s = 20 | +0.25 | +59 | -168 | +0.03 | -0.05 | -62 | -26 | +11 |
| depth = 100 / 200 (assume defenders ahead of destination) | -0.29 / -0.21 | +28 / +33 | -200 / -211 | -0.03 / -0.10 | -0.38 / -0.23 | -618 / -572 | -193 / -212 | +106 / +102 |
| arrive_slack = 0 / 60 | -0.21 / -0.17 | +43 / +139 | -180 / -186 | -0.03 / 0.00 | -0.33 / -0.38 | -399 / -501 | -146 / -171 | +55 / +77 |
| contact_eta = 0 (destination ETA only) | -0.33 | +10 | -218 | -0.07 | -0.17 | -333 | -164 | +60 |
| common_goal = 1 (pace to the median destination, exploratory) | +0.21 | +36 | -318 | +0.10 | -0.28 | -661 | -282 | +106 |
| max_hold_s = 15 | +0.29 | +18 | -293 | +0.03 | -0.07 | -297 | -242 | +36 |
| stall_s = 0 / 12; max_hold_s = 0 / 30 | success and early-loss deltas within 0.1 of default; spread -133 / -145 (stall) | | | | | | | |
| exempt_firing = 0, safe_hold = 0, threat_margin = 0/100, release_on_fire = 1 | **identical to default** | | | | | | | |

What survives parameter changes: the stagger reduction (every setting that leaves pacing enabled: BAR -116 to -377 ticks, authored -111 to -299), more concurrent firing in the authored set (+13 to +109 ticks), and the sign of authored blue-HP loss (-84 to -661 whenever pacing is active; 16-33 of 40 pairs better, fewer as slack grows, 16/17 at slack 4.5) unless pacing is switched off by the reserve or hold cap. What does not: goal success changes by -0.12 to +0.10 with no consistent sign; the authored blue-HP benefit shrinks monotonically with slack (-520 at 0.75 s, -405 at 1.5 s, -283 at 2.25 s, -164 at 3 s, -84 at 4.5 s), which supports the direction but makes the magnitude a tuning choice; BAR casualty deltas are noise-level (+-100 HP) at every setting; and the effect vanishes as soon as the reserve exceeds the spare time (`reserve_s = 20`). The firing/exposure exemptions never fire in these scenarios (identical results with them disabled), so they are verified by the unit tests only, not by native outcomes. Negative slack is invalid (a unit that arrives later than the slowest is held indefinitely); the prototype clamps it to 0. A small preliminary run on a pre-fix build had BAR blue-HP deltas of -237 at slack 0 where the final build shows +71: another sign that the BAR casualty deltas are noise.

### 4.6 Straggler / stall guard

`focus-straggler` (a slow Centurion 1,260 units behind the main group). Default: the straggler is outside the cohort, the force behaves as designed (first shot tick 536 vs 291 control, spread 185 -> 66, blue HP 2458 -> 1460). With `cohort_radius = 3000` the straggler enters the cohort, its ETA exceeds the deadline reserve and everyone is released at once (identical to control). With the cohort widened **and** the reserve, stall detector and hold cap all disabled, the force sits until tick 1377 before the first shot (vs 291): the failure the guards prevent.

## 5. Interpretation

- Supported: arrival overlap can be improved using only own position/speed/range, shared contacts and mission authority; it reduces command churn (about one third fewer large destination changes) and raises concurrent firing opportunity in every fixture where the stagger is large and the approach geometry is predictable. It costs 10-20 s of first-fire delay.
- Supported only in my authored speed-heterogeneous cases: lower early losses and blue HP lost against the asset-centered defender, with the magnitude set by the slack constant.
- Not supported: improved raid goals (0.33 -> 0.33 on the real training/development raids; authored -0.05 and +0.10 against the two defenders, neither distinguishable from zero); a general casualty reduction on the BAR training/development raids (+48 +- 54 HP, 6 better / 7 worse); any benefit against the old region-center defender; benefit when the fight is out-gunned.
- The dominant failure is not arrival timing: in `raid-crossfire` and `raid-open-road` the platoon is out-gunned by the credible defender and every variant dies, as ACH-808 M1 already found for the narrow raid (one member committing the whole platoon with no viability gate). Synchronization is a necessary mechanism for a favourable exchange, not a sufficient one.

## 6. Recommended integration (small seam, experimental, opt-in)

Recommendation: record this as the supported mechanism result and, only if root wants the experimental mode, let ACH-811 add `Synchronized` as an explicit opt-in with the default unchanged. Do not enable it for training, learned-policy evaluation or any default config, do not describe it as improving raid success, and do not use the old-defender numbers to justify it.

Seam: exactly the staged-commands wiring above. Module `brains/sync_approach.rs` exposing `ApproachPacer { pace(order, snapshot, goals, commands, enabled?) , clear(), held_units() }`; root's draft already uses an explicit `enabled` flag and a plan gate (Direct/Pincer); that is compatible. Constants to freeze (reasoned, then swept here): slack 1.5 s, cohort radius 1000, arrive slack 24, deadline reserve 15 s, hold cap 45 s, stall 6 s / 0.5 s, contact error bound 48, threat margin 40. Drop `SyncParams::current`, `set_sync_param`, `OVERRIDES` and the ablation fields (`common_goal`, `release_on_fire`, `depth`, `contact_eta`, `safe_hold`, `exempt_firing`, `max_hold_s = 0`) from the production module; keep `slack_s >= 0`.

The ACH-811 review points are already satisfied in the final scratch code and tests: held units leaving the cohort resume (test `a_held_unit_that_leaves_the_cohort_resumes_immediately`); finite default hold cap (45 s) tested independent of deadline and stall detection; hold point obeys the executor's map inset and region guard, otherwise the original proposal passes through; contact-derived ETA only from current identified contacts with `position_error <= 48`, unknown/blurry contacts never give a guessed range; `clear()` plus automatic reset on a new mission key; no-Reposition, deadline/expiry and non-RAID orders are untouched; command authority metadata unchanged. Still the caller's job: Regroup/Screen/Withdraw/terminal/neural-policy gating (the prototype only feeds Assault/Engage/Support destinations and calls `clear()` otherwise), explicit config identity and fingerprint, and native RED tests that `Synchronized` stays byte-identical to `Coordinated` outside aggressive raid plans (verified here for 48 defend/withdraw episodes and the 192 control episodes).

Follow-ups that would test the actual bottleneck rather than polish this one: an engagement viability gate (ACH-808 M1, Coordinated-only); the `common_goal` ETA variant (larger stagger reduction, -318 / -282 ticks, authored blue HP -661, but BAR early losses +0.21) as an exploratory ablation; and a target-aware (defender-line) pre-contact ETA, since the destination-based ETA is why the stagger is only halved.

## 7. Limits and honest caveats

- Near-deterministic fights: seeds only change projectile scatter, so the 8 seeds at jit0 are replicates, not samples. jit80 adds distinct start geometries but only 3 BAR and 5 authored fixtures (all from one training geometry), so p-values and better/worse counts are descriptive. An unfavourable fixture (the nest) flips sign.
- The authored cases and the pacer defaults were written by me with the BAR fixtures in view; the reserve gate was added after the synthetic `raid-crossfire` regression (a training fixture). No assessment/transfer scenario was opened.
- The metrics use MiniBAR native counters and referee positions after the fact. Launched shots are not impacts; "early losses" is deaths within 450 ticks of the first contact in referee geometry; "in range" uses referee positions of red combat units and is a measurement, not a controller input.
- MiniBAR is an approximation of BAR (flat map, averaged missile speed, synthetic mover without braking). Hold-in-place behaviour, pathing around the held units and the exact engagement ranges are not BAR-validated.
- Not studied: learned-policy interaction (the stage one-hot sees longer Approach/Commit dwell under pacing), Pincer-specific behaviour beyond what the heuristic selects, multi-platoon forces, friendly-obstruction effects on support fire (ACH-813), and real defenders with mobile reaction beyond the legacy bot.
- I did not run the workspace-wide suite or touch `ach-minibar` tests; I verified `ach-core` (25 test targets) on the patched HEAD tree and 240 control/inertness episodes natively.

## 8. Reproduction

```bash
cd /d/code/BAR/adaptive-command-hierarchy/runs/ach-809
bash repro.sh                 # builds, tests, control parity, full matrices, tables (about 10 minutes)
python equiv.py               # 192 control-vs-HEAD digest comparisons
python matrix.py out/x.jsonl all coord,sync,hist coord,hist as jit=80
python report_tables.py block as 80 coord "BAR train/dev (3)"
python report_tables.py perfixture as 80 coord
python gridsum.py out/final-jit80.jsonl out/grid80.jsonl --policy as
H809_TRACE=1 target/release/h809.exe - bar-platoon-curriculum/training/raid-crossfire 19 sync coord 2>&1 >/dev/null | less
(cd work && cargo test -p ach-core --test sync_approach)
```

Raw results: `out/final-jit0.jsonl`, `out/final-jit80.jsonl`, `out/grid80.jsonl` (final code), `out/prelim/` (earlier builds, superseded and kept for audit). Text summaries: `out/gridsum-*.txt`.
