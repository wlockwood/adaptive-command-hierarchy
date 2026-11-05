# ACH-1120 report: opening pressure and construction safety

Owner: Claude. Scope kept to analysis: no Cargo, no native episode, no training, no edit to an existing run, no shared Rust change. New files are this report and `runs/ach-1120/` (four read-only Python scripts plus their saved outputs). Inputs are the eight Stage D `result.json` files, the two captured `replay.json` files (d-layout0-choke, d-layout1-fortress), the frozen catalog and the fixtures, all unmodified.

## Diagnosis in brief

1. **The forward choke LLT was lost to unsafe construction, not to bad luck.** At the dispatch tick (6990) the side-0 actor already held a current radar echo 157 units from the chosen site. The runner's primary-construction path has no threat check, so the commander walked 908 ticks into it. The commander, not a constructor, was the forward builder.
2. **The commander nearly died, and the horizon hides it.** Commander health went 3,700 to 611 (3,089 lost). It stood still for 1,080 ticks (7920 to 9000), 313 units from a Rocketeer whose range (475) beats its own (300). The decline was a steady ~40 HP/s at the end. The run ends with no outcome recorded for the commander.
3. **Defense is built last because of how it is gated, not because the plan says so.** The LLT was dependency-ready at tick 3237 and dispatched at 6990, 3,753 ticks later, in every case. Large-item starvation under the eight-second cash forecast fits the evidence; it is not instrumented (see "Open").
4. **There was almost no opposing pressure.** In 4 of 8 runs (layout 0 fortress; layout 1 no-defense, greed and fortress) the only damage is about 340 to 400 HP of early scout skirmishes and a 24 HP scratch on a solar. No completed extractor, factory or radar was damaged in any of the eight runs. Pressure existed only where the two raid pairs happened to meet at the central gap, around tick 7,900 to 8,900.
5. **Local defenses were never exercised.** All four fortress LLTs, and every home LLT, fired zero shots. The closest approach of opposing mobile units in the fortress replay is 1,461 units.
6. **The greedy fourth mex is a timing artifact.** It is dispatched at 6978, placed at 8936 (1,958 ticks of travel) and has 64 ticks of build time left before the horizon. It cannot produce income inside 9,000 ticks, so "greed" is untested rather than refuted.

## Evidence

### A. Choke construction failure (d-layout0-choke, side 0)

Source: `result.json` events/jobs, `replay.json` frames. Reproduce with `runs/ach-1120/choke_trace.py` and `victim_damage.py`; saved outputs are in `runs/ach-1120/out/`.

| Tick | Event |
| --- | --- |
| 3236 / 3237 | Radar (job 8) completes and activates; LLT (job 9) is dependency-ready. |
| 6690 | First current hostile echo within 595 of the site: unidentified, radar, error 32, at (2084,2086). The enemy Warrior (id 19) is already 189 from the site by 6700. |
| 6700 to 7860 | Enemy Warrior sits at about (2053,2050), 165 from the site, until ~7020; wanders west to (1823,1952) by 7200 (116 from the site); returns to (2044,2046) from 7440 to 7860. Enemy Rocketeer (id 25) stays near (2170,2046). |
| 6984 | Legal contacts include the unidentified radar echo at (2044,2067), age 0, 157 from the site, and a remembered echo at (2334,2306), age 7.7 s, error 1,053. |
| 6990 / 6991 | LLT dispatched and ordered. Commander at (977,1127), 1,135 units away (908 ticks at 1.25 u/tick). |
| 7800 | Echo resolves to an Armada Warrior by line of sight at distance 408 from the commander, which keeps walking. |
| 7866 | First damage to the commander. |
| 7899 | Frame placed (job 9). Commander at (1775,1934), 217 from the Warrior. |
| 7929 | Frame lost at 12.5% progress (30 ticks after placement). Sunk spend 11 metal / 88 energy. |
| 7950 to 7957 | Job 18 is requested on the same site (`predecessor_resolved` counts Lost as resolved), placed at 7951, lost at 7957 at 2.5% (2 metal / 20 energy). |
| 8205 | Enemy Warrior destroyed. The commander fired 22 shots and no other own unit in range fired; the kill is inferred, not attributed. |
| 8205 to 9000 | Commander does not move. The Rocketeer at (2081,2000), distance 313, keeps hitting it: 159 HP per 120 ticks, matching 157 damage / 3.8 s reload. |
| 9000 | Commander at 611 / 3,700. At the observed rate it would die about 460 ticks later. That is an extrapolation, not a recorded event. |

Own forces during the window (referee positions): Warrior id 18 (Raid platoon 3) sat at (1627,1438), about 500 from the commander, full health, zero shots. Pawns were at (659,777), (976,769) and (868,1930). No objective covers a construction frame or the commander; Defend objectives exist only for extractors and factories.

Accounting caveats from the task statement hold. The scorecard's casualty source costs for the two lost LLT frames are 170 metal / 1,360 energy. The sunk project spend is 13 metal / 108 energy. Neither number is a trade ratio. The native `CombatDamage` event has no attacker, so the Warrior and Rocketeer shares of the commander's damage are inferred from position, range and reload, not recorded.

Sources of the range comparison (catalog `simulation.weapons`): commander laser 300; Warrior 325; LLT 430; Rocketeer 475; Pawn 180; Flea 140. A lone Rocketeer out-ranges both the commander and the LLT. Whether the rocket actually does so in this geometry (accuracy, minimum range, arc) is untested here.

### B. Cross-case pressure (all eight runs)

`runs/ach-1120/out/cross_case.txt` has the full table. Damage is `referee.damage_received` per side.

| Case | Damage [side0, side1] | What was attacked |
| --- | --- | --- |
| layout0 no-defense | 1,768 / 2,481 | Raid pairs met at the gap; losses were mobile units only. |
| layout0 greed | 1,762 / 1,761 | Same; fourth mex frame unfinished at 9.6%. |
| layout0 choke | 3,358 / 1,761 | Commander 3,089; side-1 Warrior 1,576; both side-0 LLT frames lost. |
| layout0 fortress | 172 / 171 | Early scout skirmish only. Four LLTs fired 0 shots. |
| layout1 no-defense | 172 / 231 | Same. |
| layout1 greed | 172 / 231 | Same; side-1 fourth mex 9.5%. |
| layout1 choke | 1,762 / 1,237 | Side-1 LLT at (2208,1408) completed at 8548, lost at 8842; second LLT completed 8790, fired 9 shots; side-0 Warrior lost at 8914. |
| layout1 fortress | 172 / 231 | Same as no-defense. Four LLTs fired 0 shots. |

- In both replays the per-victim ledger (`victim_damage.py`) shows the same early harassment: side-1 constructor 171 HP and side-0 constructor 88 HP from tick ~3,110, a Flea killed at 5,910, a solar scratched for 24 HP at 6,150. The ledger is a lower bound: a unit that dies loses its last sample, which is why it misses the side-1 Flea in layout 1. All eight runs end with identical constructor and solar health (673 and 589 of 760; 316 of 340), so the same harassment happened in each.
- Final health shows no completed extractor, factory or radar damaged in any run. The two 26/270 extractors are unfinished frames at ~9.6%, not damage.
- Every raid objective ends `failed / evidence_unavailable` in all eight runs. Each targets the other side's constructor, which sits at an expansion mex.
- Energy is not scarce. Side 0 of the choke case generated 30,488 energy and overflowed 16,786. Metal is the scarce input in time: stored metal is 0.00 at tick 3,600, 15.92 at 5,400 and 83.27 at 7,200, yet 550 metal is unspent at the horizon.

### C. Raid pair behavior (two replays only)

In d-layout1-fortress the side-0 Rocketeer ends at (308,379), 1,700 units from the action, with 1 shot. It heads into the region where the side-1 scout is running (scout at (663,470) at tick 5,820, (47,162) at 6,540) and stops at (307,378) at 6,780, about 30 ticks after that scout dies (6,749). The Warrior parks at (1310,941). The side-1 pair parks at (2848,2011) and (2744,2763). The platoon's `combat_intent` destinations hop between (3149,2154), (3449,2171), (669,653), (1888,1312), (1440,864) and (1120,1120) within 270 ticks (5835 to 6060, owner 1034). I did not trace why; the combat controller is outside this task, but it governs how much pressure a raid applies.

## Hypotheses, sorted

| Hypothesis | Verdict | Evidence |
| --- | --- | --- |
| Poor timing | **Supported** | LLT dependency-ready 3237, dispatched 6990 in every case, 13 ticks after the last other opening job. The enemy was at the gap about 1,200 ticks before the frame was placed (6,700 vs 7,899). The cause of the wait is not instrumented; see Open. |
| Unsafe construction | **Supported, main cause** | No threat check on the primary path (`runner.rs:604-849`). `builder_work.rs:125-147` has a per-contact reach model for utility work only. `placement.rs:423-445` uses contacts as static obstacles, never as threats. Frames die 30 and 6 ticks after placement; the retry reuses the site. |
| Missing escort / area security | **Supported** | No objective covers a frame or the commander. Nearest own combat unit idle ~500 away while the commander took 3,089 damage. |
| Blind approach coverage | **Not supported** for the central gap | The base radar (radius 2,100) held the unidentified echo from tick 6,690, 1,370 away. The failure is that the echo was ignored, not unseen. Identity stayed unknown until line of sight at 7,800. |
| Weak opposing pressure | **Supported** | Table B. 4 of 8 runs: scout skirmish only. Defenders' fire counts are zero. Raid targets are constructors, not extractors, and pairs park or chase scouts. |
| Physical routing | **Partly supported** | The LLT builds in 239 ticks (placed 7032, done 7271 at the home site). The commander's trip to the choke was 908 ticks (3.8x that); layout 1 side-1's was 1,318 ticks (5.5x). The fourth-mex constructor trip was 1,958 ticks (dispatch 6978, placed 8936). |

Site choice is also weak by its own diagnostic. The Approach policy picks the candidate nearest the declared focus (`runner.rs:669-676`). Both lost choke sites report "covers 0 asset approach(s) and 0/12 public avenue probes", yet were built. The home sites report 2 approaches and 5 to 6 of 12 probes. Coverage is a diagnostic and must stay one (see the retain rule below), but a site that covers nothing, 1,135 units from the commander, is hard to defend as a design.

## What the evidence does not show

- It does not show a defense champion or that LLTs are useless. One layout-1 LLT fired 9 shots and the enemy Warrior died 72 ticks after the first LLT was lost; with no attacker attribution the LLT's share cannot be stated.
- It does not show that an escort or a safety gate would have saved the frame. The commander won its duel with the Warrior and lost HP only to the Rocketeer.
- Seeds, layouts and fixtures are fixed and not matched side swaps; nothing here generalizes.
- The two non-replayed layout-1 choke and layout-0 greed cases are read from `result.json` only (no trajectories).

## Proposed prospective comparison (Stage P)

For root to review and register. Nothing here has been run, and it needs a separate native allocation: Stage D's eight calls stay spent and the six-capture quota is exhausted.

### Pressure fixtures (opponent side only)

Pressure must reach defender assets without telling the defender where they are. The attacker is a scripted opponent whose plan and Raid target are declared in the attacker's scenario input, as the current opponent's plan already is. The defender's input, snapshot and decision log carry none of it, and the report labels the opponent as scripted.

- **PL1:** attacker's current plan, with its Raid target declared as a defender extractor (the second or third mex) instead of the constructor.
- **PL2:** PL1 plus the attacker's Warrior and Rocketeer production moved ahead of its third and fourth mexes (an `after` reorder), pulling arrival from about tick 6,700 to roughly 4,500. Arrival is an estimate; calibration decides.

### Defender arms (same choke-battery investment, 2 LLT, in all)

- **C0:** current controller.
- **C1:** safety gates only (below).
- **C2:** C1 plus a SecureSite escort objective (below).
- **L:** the existing local-LLT baseline (no forward site), as the control.

### Controller changes under test

1. **Contact-threat bound for primary construction.** Block dispatch of a forward Build, and abort an in-flight trip, when any current contact (radar, line of sight, or remembered within a stale-growth bound) lies within `range + position_error + builder radius + margin` of the site or of the route segment. Unknown identity takes the maximum mobile weapon range in the declared catalog (475 here), never a guessed identity. This is the same primitive ACH-1125 item 1 needs for utility work; build one shared pure helper and have both consume it.
2. **Lost-frame memory.** After a placed frame is lost, record (site, tick) as own history. The replacement step must pick a different site or wait for a cooldown plus a clear-contact check. `predecessor_resolved` keeps its meaning for scheduling; only the siting reads the memory.
3. **Commander tether.** The fixture pins the LLT's `producer_definition` to `armcom`, so the plan itself has to allow a constructor producer for this arm. Do not use the commander as a forward builder while a constructor exists or can be produced, unless the site is inside an explicit distance bound of owned combat cover. Add an under-fire fallback: if the commander is damaged with no build task and an attacker is observed beyond its own range, close or withdraw beyond the attacker's cataloged range. No standing still.
4. **SecureSite (C2 only).** Before sending a builder to a forward site, require a Defend-style objective on the site with a minimum number of own combat units in cover range, using the existing exact-asset Defend objective machinery from Operations. A frame in progress becomes protectable until completion.
5. **Cash-gate diagnostics.** Record the blocking term (metal or energy forecast, builder busy, siting empty) per plan step per tick, diagnostics only. This resolves "Open" below without changing behavior.

### Matrix and budget

| Stage | Calls | Content |
| --- | --- | --- |
| P0 calibration | 2 | L-arm on layout 0 under PL1 and under PL2. Pass if an attacker mobile unit comes within 475 of a defender economic asset and at least one defender extractor, factory or radar loses health. Pick the lowest passing level before P1; if neither passes, stop. Root may adjust the fixture once before P0 starts, never after outcomes. |
| P1 main | 6 | Layouts 0 and 1 x {C0, C1, C2} at the chosen level. |
| P1 control | 1 | L on layout 1 at the chosen level. |
| Reserve | up to 3 | Registered repeats or replacements of failed or invalid calls, kept in the ledger, never hidden. |

Total at most 12 native calls, 9 planned. Captures: at most 2 (the C0 and C2 runs on layout 0). The rest use the compact scenario, 9,000 ticks each. No training, no extended opening learning.

### Retain-evidence rule

Per (layout, arm), report separately and never combine into a scalar:

1. Defender economic assets attacked (any referee health loss), lost, and HP lost, per class. "Attacked" comes from per-victim `CombatDamage`, with no attacker attribution assumed.
2. Forward projects: frames placed, completed, lost; sunk metal and energy of lost frames (from project spend, not source cost).
3. Commander minimum and final HP; builder travel ticks and idle seconds.
4. Defender structure `shots_fired` and enemy mobile losses, reported but not credited.
5. The existing economy columns, plus completion ticks of the economy chain.
6. A "pressure exercised" flag: at least one defender asset attacked. A cell without it reports "not exercised" and earns no credit.

C1 or C2 is retained as a candidate only if, in every exercised cell, commander minimum HP is not lower than C0's, sunk metal in lost frames is not higher, economic-asset losses do not rise, and economy-chain completion is not delayed by more than 600 ticks. At least one exercised cell must show a positive difference. Retention authorizes a later replication on new seeds, layouts and orientations under its own registration; it declares no champion and promotes no policy or weight.

**Coverage never scores.** The "covers k asset approaches / n probes" fields stay siting diagnostics. The scorecard and retain rule read only referee outcomes and project accounting, and a test (below) fails if coverage appears in an outcome column.

## Recommended ownership boundaries

- **New pure module** for the contact-threat bound, with `segment_distance` and the threat list moved out of `builder_work.rs`. It takes the snapshot's contacts, the catalog and a stale age; it returns blocked/clear with a reason. Module registration in `ach-core/src/lib.rs` is root's.
- **`ach-minibar/src/opening/runner.rs`** (plan loop at 604 to 849): gate hook, lost-frame memory, blocked-reason record. This file is shared with ACH-1123/1124/1125; coordinate before editing and keep hooks to a few lines.
- **`ach-minibar/src/opening/placement.rs`**: accept an optional exclusion list (lost sites, threat discs). Candidate scoring stays unchanged.
- **Operations** (`opening/operations.rs`, `brains/operations.rs`): the SecureSite objective. Its owner decides the objective shape.
- **Not touched:** `runtime.rs`, `combat_positioning.rs`, `terrain_*`, the native patch and existing runner artifacts. Raid-pair behavior (section C) belongs to the combat-controller owner.
- **Fixtures and tooling:** new `tools/prepare-opening-pressure.py` and `examples/bar-opening/pressure/`, derived from the placement fixtures by copy, never edited in place. A new report script rather than changes to `tools/opening_scorecard.py`.

## Pure regression ideas

1. Unidentified echo 157 from a site, error 32, age 0: site and route blocked. Same echo at 700: clear. Identified Flea (range 140) at 157 with a 30 margin: clear. Result is identical under paired hidden worlds with the same legal snapshot.
2. Remembered echo with age growing: bound grows by catalog max speed times age and stops blocking once it exceeds the declared limit. No identity inference.
3. Lost frame at S at tick t: replacement never selects S before the cooldown, and never when a current contact is inside the bound.
4. Commander is not chosen for a forward Build while a constructor exists. With none available, dispatch waits or requires cover.
5. Standoff geometry: own range 300, attacker 313 away with cataloged range 475, no task: action is close-in or withdraw beyond 475 plus margin, never hold.
6. Cash gate: with stock 0, income 4 m/s and an 85-metal, 8-second LLT demand of 10.6 m/s, `can_start` is false; a cheaper stream does not starve it once a reservation exists. Record the blocked reason.
7. Attacked-asset ledger: synthetic `CombatDamage` streams (victim, amount, remaining) yield attacked, lost and HP lost without attacker fields; an unfinished frame's sunk spend differs from its source cost.
8. A schema test that coverage and probe counts never appear in the retain-rule inputs.
9. An explicit paired-hidden-world runtime regression, still deferred in the plan, covering the new gate.

## Open

- **Why the LLT waits until 6990.** The LLT needs 85 metal over a floor of 8 s (build 2,400 / commander power 300 = 8.0 s), about 10.6 metal/s and 85 energy/s, against income of 4 to 6 metal/s. A mex needs about 6.25 metal/s on the same window when the commander builds it and about 2.2 when a constructor does. Cheaper items can pass the forecast at a stock where the LLT cannot, which would starve it until they are done. That fits the 13-tick gap, but the runner does not log the blocking term, so I have not confirmed it. Item 5 above would.
- **Why the enemy pair parks at the gap** between ticks 6,800 and 7,860. I did not trace it.
- **How much of the commander's damage came from each attacker.** Not recoverable without attacker attribution; position, range and reload agree with the Rocketeer for the long tail.
- **Whether the layout-1 choke LLT contributed to the Warrior kill.** Unknown.
- **Attacker scripting.** Declaring a Raid target in the attacker's input is a fixture choice. Root should confirm it is acceptable as "scripted opponent" and not a hidden-information leak.

## Reproduce

All commands run from the repository root and read existing runs only.

```
python -B runs/ach-1120/cross_case.py
python -B runs/ach-1120/dump_run.py runs/ach-1104/d-layout0-choke/result.json [--events]
python -B runs/ach-1120/choke_trace.py runs/ach-1104/d-layout0-choke/replay.json 6600 9000 0 60
python -B runs/ach-1120/victim_damage.py runs/ach-1104/d-layout0-choke/replay.json
```

Input SHA-256:

- d-layout0-choke `result.json`: `6d9d0adf2309caacb1306bb9ff4e78946cc9659e2c312ef84c1465dc04a1108b`
- d-layout0-choke `replay.json`: `4d6b4eeb46196314d38933e7df0bda73862a8cc916fa01d5ead64e401228111c`
- d-layout1-fortress `replay.json`: `9d630da95df1b6dff2c3dadd89bfb0d248e1dcd2a8afc7eacb716c94c9d43339`
- d-layout1-choke `result.json`: `2c726893991b8a24a70ce9cd9372769293f6de854f6ed8b30504e1859faa58a2`
