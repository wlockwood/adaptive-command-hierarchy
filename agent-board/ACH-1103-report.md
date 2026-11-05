# ACH-1103 report: why the Operations pilot lost, and a bounded next design

Author: Claude, 2026-10-26. Read-only diagnosis. No Rust, Python or viewer edit, no Cargo, no native episode, no training, no receipt or frozen-input change; this is the only file written. The 32-call budget stays exhausted and the single-platoon campaign is untouched. Labels: **observed** (read from the retained records), **source** (read from code), **inferred** (consistent with the evidence, not proven), **proposal**.

Evidence: `runs/ach-1097` full captures `A-m1-s1-adaptive`, `A-m1-s1-fixed`, `B-m1-s1-adaptive`, `N4-early-raid` (`decisions.jsonl`, `actions.jsonl`, `summary.json`, `replay.json` frames at 4-tick stride) and the compact `result-comparison-*` metrics; scenarios under `examples/bar-multiple-platoons/scenarios`; source under `crates/ach-core/src/team`. Replay positions, health and shots are referee data and are used for evaluation only. **B-m2-s1 (the lost-defense pair) has compact evidence only; nothing below is a replay diagnosis of it.**

## 1. Answer in brief

1. **The allocator spends the reserve on chip damage, in whole units, on the first platoon to be hurt.** In A-m1-s1 six allocations answered shortfalls of 32, 77, 6, 36, 3.5 and 119 value units with 125, 205 (two units), 152, 322, 152 and 152: **1,107 credited against 273 requested (4.1x)**, and the entire 7-unit reserve was gone by tick 1260 while the Raid platoon was still near full strength (7,980 total health at tick 480, 9,025 at 960). Nothing was left for later pressure, and no rule keeps anything back for the Defend platoon.
2. **The destination Operations prices is not where the unit is sent.** ETA and "arrival" are measured to a fixed assembly circle (3216,1424, radius 96). After the reset, the receiving platoon's own brain orders the unit to its tactical stations. By tick 720 the Raid platoon had drawn back west (centroid x 2613 against the assembly at 3216), so reinforcements walked 400 to 1,250 elmos alone toward a place the platoon had left.
3. **Delivery was slow and uneven, not just far.** At the public ETA the units had covered a median 59 percent of the straight-line distance (range 10 to 81 percent). Three units sat in place for 288 to 620 ticks after a clean native reset because the platoon's spacing logic could find no spaced waypoint and ordered them to hold their own position (`spacing_wait`).
4. **Failed delivery and legitimate combat support are different things and the event stream cannot tell them apart.** Of 10 distinct genuine transfers (A: 7, B: 3), **3 died alone in transit with 0 to 3 shots** (A), **3 joined and fought and died with 9 to 26 shots** (B), **4 reached the platoon and survived** with 1 to 44 shots (A). Only **1 of 10** was ever observed inside the assembly circle (N4 adds slot 14 at tick 3691, 1,270 ticks after its ETA).
5. **The adaptive arm fed a losing Raid.** In A-m1-s1 the Raid failed in both arms. Adaptive lost 721 more value than fixed: 331 are the three units lost in transit, the remaining 390 is one more original member lost. Not a statement about Operations in general.
6. **Proposal (section 6):** a minimum-benefit and best-fit allocation rule, a declared holdback for protected-asset platoons driven by legal threat evidence, delivery to the receiving platoon's live position with a separate "joined" event, batched rather than trickled transfers, and a small set of compact counters. All parameters are pre-registered placeholders for root; none is tuned on these eight pairs. The new evaluation is a stratified, varied-size suite (section 7), not a fixed 20v20.

## 2. What the evidence can and cannot support

- Eight preregistered pairs, one deterministic run per cell. Three captured with `adaptive` arms (A-m1-s1, B-m1-s1, N4); the `fixed` twin of A-m1-s1 is captured. Nothing here estimates variance, and ACH-1071 showed a 74-unit difference in where an idle unit stood can flip a result.
- **N4 is not independent of A-m1-s1.** Its first seven transfers, events and positions are identical through about tick 2400; it diverges later (one unit, slot 14, reaches the assembly at 3691). Count it as a replicate for transfer-level statistics. "18 transfers" in the results is 7 (A) + 4 (B, one of them the documented tick-0 numeric artifact) + 7 (N4, a replicate of A).
- The recorded Raid failure reasons differ per arm (`evidence_unavailable` for side 0 in A, `lost_force` elsewhere) and are not analyzed here.
- Wall cost per call is small (compact about 1.0 s, full capture about 6.3 s, from `native-calls.jsonl`); the limit on new evidence is the registered budget, not compute.

## 3. Causes, with source pointers

### C1. Shortfall is health-adjusted, so any damage opens a request (source, observed)

`team/qualification.rs:90-104` sets `shortfall = desired_combat_value - assigned_value`, where `assigned_value` is source value `(metal + energy/60) x health_fraction` summed over current members (`:202-215`). Any scratch lowers it. Units are indivisible (`team/operations.rs:7-8,88-103`): candidates are taken in ascending ETA until the credited value reaches the shortfall, each at full value, so the last unit can overshoot arbitrarily. Candidate choice does not look at the size of the gap.

| Tick | Shortfall | Credited (units) | Ratio |
| --- | --- | --- | --- |
| 660 | 32.1 | 125.0 (armflash) | 3.9 |
| 720 | 77.3 | 205.7 (armpw 69.0 + armrock 136.7) | 2.7 |
| 840 | 6.0 | 151.7 (armham) | 25 |
| 900 | 35.7 | 321.7 (armwar) | 9.0 |
| 1140 | 3.5 | 151.7 (armham) | 44 |
| 1260 | 118.8 | 151.7 (armham) | 1.3 |

Total 1,107.3 credited against 273.4 requested. The most valuable reserve unit was spent on a 35.7 gap. Because reassigned units count toward `assigned_value` the moment they are transferred (`members(Some(platoon))`), a shortfall closes before anything arrives, so a small gap and a large gap look identical to the sender afterwards. B-m1-s1 shows the same: shortfalls 143.9 and 114.7 each consumed a 446.7 unit.

### C2. Raid-first, no holdback, repeated requests (source, observed)

Requests are served by descending priority then age (`operations.rs:64-65`), but priority only orders simultaneous requests. The Defend platoon (priority 6) had no shortfall, so the Raid platoon (priority 4) took everything first. `allocate` (`team/runtime.rs:420-517`) has no notion of value to keep for a platoon that has not yet been attacked. After the reserve was empty, `reserve_request` fired 94 times and `reserve_blocked` 88 times in A-m1-s1 (206 Operations events, mostly repeats; max shortfall 1,009), which is a logging cost, not information.

In the compact B-m2-s1 pair the adaptive side lost its whole force (12 of 12, Defend `target_lost`, Raid `lost_force`) while the fixed twin kept the Defend objective with 4 survivors (and 2 reserve units lost in place). That is **consistent with** the reserve being consumed away from the Defend platoon, but the compact record has no transfer log, so it is **inferred only**. A replay or the counters in section 6.5 would settle it; I do not claim it.

### C3. ETA and arrival target a static region the platoon may have left (source, observed)

`qualify_reserves` prices a body-clear route to the spec's `assembly_region` (`qualification.rs:139-179`); `observe_arrivals` marks arrival only when the unit is "observed inside assembly" (`runtime.rs:535-536`). Neither is where the unit is commanded: after the native reset, the receiving platoon's tactical brain chooses stations around its live focus. The recorded move orders confirm it: slot 15's orders after the reset target (2043,1216), then (1900,1105), then (3097,2176) and (3159,1961); slot 18's alternate between (1816,1334)-(2020,1354) and (2945,1846)-(3000,1891) every 15 to 30 ticks.

Platoon 1's live centroid: tick 480 (3135,1451), 720 (2613,1658), 1200 (2472,1627), 1440 (2283,1559), 1680 (2511,1593). The assembly stayed at (3216,1424). Slot 15 was "observed inside assembly" at tick 1454 with the platoon's other members roughly 800 to 1,000 elmos away, and was dead at 1768 with 0 shots; slots 13 and 17 died 498 and 452 elmos from their platoon with 0 and 3 shots. This is the cleanest mismatch in the data: Operations reported a success event for a unit that was alone.

### C4. The ETA ignores what is actually in the way (source, observed)

The route uses static own and disclosed hostile structures only (`static_bodies`, `qualification.rs:217-253`), no mobile units, no known threat, and divides length by disclosed speed plus one tick (`:179`). It is compared only with the mission deadline (`:180-184`). Observed against it, over the 9 transfers with a measurable ETA:

| Statistic | Value |
| --- | --- |
| Straight-line progress at the ETA tick | median 0.59; 0.10, 0.18, 0.34, 0.56, 0.59, 0.60, 0.61, 0.80, 0.81 |
| Ticks to first move of 100 elmos | 72, 81, 93, 93, 96, 96, 104, 288, 432, 620 (and 813 for the tick-0 artifact) |
| Slot 15 (the one arrival) | ETA 17.65 s, observed 26.5 s (+50 percent) |

The long holds are explained by the platoon's own navigation: slot 13 had status `spacing_wait` in 7 to 8 samples per 120 ticks for its first 480 ticks, with its first move order equal to its own position (1535.9,1407.7). `terrain_navigation.rs:782-797` (`spacing_wait`, "do not invent a passable detour when local capacity is exhausted") sets the waypoint to the unit's current position when no spaced waypoint is found; `:846` is the cascade. New members still standing inside the dense reserve cluster are the units most likely to hit it. That mechanism is **inferred** (the status and the hold position match exactly; I did not replay the spacing geometry). It is a platoon-side behavior that Operations does not price.

### C5. Reinforcing a platoon that was already losing (observed)

A-m1-s1: platoon 1 fell from 9 members and 9,025 health at tick 960 to 4 members and 2,883 by 2640 (2,707 from 3120) and then stayed there, idle at (3277,1936) from about 3840 to the end. Its objective failed in both arms. Fixed lost 6 of its 7 original members (1,058 value); adaptive lost all 7 originals and 3 reinforcements (1,779). The extra loss (721) is 331 reinforcements and 390 for the seventh original member. Piecemeal arrival (seven units over 600 ticks, each walking alone) is the pattern, not a coordinated reinforcement; I did not test whether a batch would have survived.

### C6. What is, and is not, a delivery failure (observed, referee classification)

Rule applied to every genuine transfer, from replay frames: **lost alone** = died more than 400 elmos from the receiving platoon's live centroid with at most 3 shots; **fought and lost** = died after 9 or more shots within 600 of the platoon; **joined** = ended within 300 of the platoon's centroid.

| Case | Slot (T0) | Result | Shots | Health lost | Distance to platoon at end/death | Assembly event |
| --- | --- | --- | --- | --- | --- | --- |
| A | 15 (660) | lost alone, dead 1768 | 0 | 649 of 730 | 878 | arrived 1454 |
| A | 13 (720) | lost alone, dead 2092 | 0 | 294 of 370 | 498 | none |
| A | 17 (720) | lost alone, dead 1984 | 3 | 598 of 720 | 452 | none |
| A | 16 (840) | joined, alive | 1 | 77 of 1000 | 70 | none |
| A | 18 (900) | joined, alive | 44 | 1027 of 1590 | 201 | none |
| A | 19 (1140) | joined, alive | 12 | 779 of 1000 | 231 | none |
| A | 14 (1260) | joined, alive | 5 | 0 of 1000 | 104 | none (N4: 3691) |
| B | 9 (420) | fought and lost, dead 1698 | 26 | 938 of 940 | 440 | none |
| B | 11 (540) | fought and lost, dead 1005 | 9 | 907 of 940 | 209 | none |
| B | 8 (720) | fought and lost, dead 3627 | 26 | 1089 of 1100 | n/a | none |
| B | 10 (0) | tick-0 numeric artifact (documented) | 0 | 0 | 226 | none |

So in the long flat battle (A) the failure is delivery (three units lost alone) while four others became useful members long after and far from the assembly circle; in the choke battle (B) every reinforcement joined and fought, so those losses are the price of fighting, not a delivery failure. The current events label all seven non-arrivals in A and all three in B the same way ("reinforcement lost before assembly arrival" or "ETA elapsed ... not credited as arrived"), which is the evidence gap section 6.5 closes. **Legitimate combat support** is therefore: reaching the receiving platoon's live fight and firing. **Failed delivery**: dying or standing far from it without engaging.

## 4. What I am not claiming

- No replay diagnosis of B-m2-s1. The cause of that loss is open.
- No claim that Operations cannot help: the allocator was never given a threat estimate, a holdback or a join target, so these results measure those omissions.
- No thresholds. Every numeric parameter below is a pre-registered placeholder for root.
- `spacing_wait` as the cause of the holds is inferred (section C4). The 4.1x overshoot, 1-of-10 arrival, 59 percent median progress and the class table are observed.

## 5. Design constraints carried forward

Actors see their own units, public terrain and legal contacts only; the referee views above are for evaluation. Allocation changes roster ownership only: it must not edit mission records, reopen a terminal mission, remove a member from an active protected-asset platoon, or erase an objective. Reserve units are the only source. Economy, construction and learned Operations stay separate milestones; this is deterministic Operations only.

## 6. Bounded proposal

### 6.1 Request only for a real gap, and allocate best-fit

- **Minimum benefit.** A request opens only when `shortfall >= m x v_min`, with `v_min` the smallest qualified reserve unit's value (already computed as `minimum_initial_unit_value` in the compact outcomes) and `m` a declared fraction. Smaller gaps are logged as one deferred-request episode, not a request per interval.
- **Best fit.** Among qualified candidates choose the one that closes the gap with the least overshoot (value >= shortfall, smallest first; else the largest below it, then continue), with ETA and unit id as tie-breaks. Cap the credited-to-shortfall ratio at a declared `r` unless no smaller unit exists.
- **Credit on delivery, not on transfer.** Count a reinforcement toward `assigned_value` as pending (visible, not yet closing the gap) until it is "joined" (6.3), so a second request is not suppressed by a unit still standing in the reserve. This also removes the repeated requests.

### 6.2 Holdback for protected-asset platoons, from legal evidence

- While a Defend (protected-asset) platoon is active, the sum of reserve value released to Raid platoons may not reduce the reserve below `H = max(h x desired_value(Defend), threat_value)`. `h` is a declared fraction; `threat_value` is the source value of legal contacts (own observation only) within a declared multiple of the protected region, so a quiet protected asset costs little and a threatened one raises the holdback.
- A Defend request always outranks a Raid request regardless of age; holdback is released when the Defend mission is terminal or expired.
- Preregister `h` as a small arm grid (for example 0, 0.25, 0.5 of one platoon's desired value) evaluated together, not tuned afterward.
- **Never steal.** No member of an active protected-asset platoon is transferred; `allocate` leaves mission identity and revision unchanged. Property test in section 7.

### 6.3 Deliver to the live platoon, report "joined" separately

- Price and route to a **join point**: the receiving platoon's current legal centroid or its next station if known, chosen with the existing route service and known-threat cost, rather than the static assembly region. The assembly circle stays as a fallback and as a separate, retained event.
- Add events `reserve_joined` (own-observed: within a declared radius of the receiving platoon's centroid) and `reserve_lost_before_join` with a legal `fired` flag. Keep `reserve_arrived` unchanged for compatibility.
- Do not issue a join order that flips with each decision: a transfer carries one destination until joined, lost or the mission ends (no 15-tick oscillation).
- Do not send a unit whose route would pass through a known threat circle without an escort unless the receiving platoon is itself in contact. Unknown threat is not treated as safe.

### 6.4 Batch rather than trickle

Release reserve to a Raid platoon in groups of at least `b` units (declared), or after a declared maximum wait, so that arrivals are concentrated. Defend requests are exempt. This addresses the seven-unit, six-tick trickle seen in A.

### 6.5 Compact Operations counters (optional, no large logs)

One serialized record per team in the existing outcome, replacing per-interval request and blocker repetition. All fields are own-legal or already in the decision stream.

| Group | Fields |
| --- | --- |
| Requests | distinct request episodes, first and last tick, ticks open, max and mean shortfall, requests deferred by reason (below_minimum, holdback, no_qualified_reserve, route_blocked, eta_too_late, mission_terminal) |
| Allocation | transfers, credited value, overshoot (credited minus shortfall), by platoon, unit value min and max |
| Handoff | ticks reset-ready minus transfer, ticks to first order, ticks to first 100-elmo displacement, `spacing_wait` ticks |
| Delivery | `eta_elapsed`, `assembly_arrived`, `joined`, `lost_before_join` (split by `fired`), ticks transfer to join, damage taken before join |
| Exposure | ticks inside a known threat circle before join |
| Reserve state | value held back (min over time), reserve value at each request, ticks the reserve was empty while a request was open |

The first test of the counters is that they reproduce the numbers in this report from the four retained captures (section 7).

## 7. Acceptance, tests and evaluation (before any new outcome)

### 7.1 Pure and zero-tick tests

1. A shortfall below the minimum-benefit threshold creates no transfer and one deferred episode, not one event per interval.
2. Best-fit: with candidate values `[321.7, 151.7, 69.0]` and shortfall 35, no unit larger than the cap is chosen; with shortfall 140, the 151.7 unit is chosen before the 321.7 one.
3. Holdback: with an active Defend platoon, Raid allocation never leaves the reserve below `H`; a legal contact inside the declared radius raises `H`, one outside does not; holdback releases on terminal or expired Defend.
4. Priority: an older Raid request never beats a Defend request.
5. No stealing (property test over random sequences): no member of an active Defend platoon changes owner; mission ids, revisions and objectives are identical before and after `allocate`.
6. Pending credit: a transferred unit does not close the gap until joined; a second request is not suppressed by a unit still in the reserve; a unit lost before join reopens the request once.
7. Join semantics: `reserve_joined` requires own-observed proximity to the live platoon; `reserve_arrived` is unchanged; neither fires for a unit that is not alive; a unit that passes through the assembly circle alone is `arrived`, not `joined`.
8. Batch: a Raid platoon receives units in groups of at least `b` or after the maximum wait; Defend is exempt.
9. Counters reconcile: transfers = joined + lost_before_join + open; credited value equals the sum of unit values; nothing double counts a unit.
10. Determinism and parity: identical inputs give identical allocations (hash); omitted team settings keep supplied-force behavior byte-identical; the four legacy parity pairs and the dust regression (no whole-unit transfer for a sub-1e-6 shortfall) still pass.
11. Regression on retained evidence (offline, no native): the counters computed from the four retained captures equal the values in sections 3.C1 to C6 (overshoot 1,107 against 273, 1 arrival of 10, 3 lost alone, 3 fought and lost, 4 joined).

### 7.2 Proposed next native budget (needs a new authorization; the 32 are spent)

Compute is not the limit (compact calls about 1.0 s). Following ACH-1071's lesson that one deterministic run per cell cannot qualify a feature, the budget measures its own noise.

| Component | Calls |
| --- | --- |
| Existing 8 pairs, revised arm only (fixed and v1 baselines already exist and are deterministic) | 8 |
| 12 new cells (4 families x 3 roster-size strata) x 4 arms (fixed, v1 adaptive, revised, revised with a different holdback value) x 2 mirrors, 1 seed | 96 |
| Perturbation twins for the revised arm (spawn shifted by a declared offset) | 24 |
| Full captures (the rare classes below), compact otherwise | 4 |
| **Total** | **132** |

Families: long flat battle (A-like), choke (B-like), reserve in the enemy's path, and Defend pressure arriving first. Size strata are drawn per cell from 1, 2 to 4, 5 to 16 and 17 to 64 combat units per platoon, with reserve size 0, 1 to 2, 3 to 7 and 8 or more (including a zero-reserve control) rather than a fixed 20v20; faction mixes come from the existing pools. Rare classes included in the compact set and, where informative, captured: both objectives attacked at once, Raid target destroyed before any reinforcement is needed (reserve must stay put), blocked route (N1), ETA too late (N2), empty reserve (N3) and early Raid (N4). Expansion beyond this budget only if the paired difference exceeds the twins' noise floor in at least two strata, and only as a separate request.

### 7.3 Metrics and decision rules (placeholders for root to set before any call)

Report, separately and never merged: own resource value lost (metal and energy apart), losses by role and by group (original members, reserve, in transit), Raid and Defend objective results with their separate clocks, the section 6.5 counters, and the delivery classes in C6. A revised arm shows headroom only when it (a) never loses a Defend objective that the fixed arm keeps, (b) keeps the flat-battle failed deliveries near zero, (c) does not lose more value than fixed on the cases where the Raid cannot succeed (feeding a loss counts against it), and (d) leaves the supplied-force and legacy parity pairs unchanged. Thresholds for "meaningfully better" are root's, set before outcomes. This is not learned Operations and nothing here promotes a policy.

## 8. Limits

- Eight preregistered pairs, one run each; three captured arms; N4 replicates A. The classes and ratios above describe these runs, not Operations in general.
- Distances use the referee view and a platoon centroid, which is crude when a platoon is split; the 300, 400 and 600 elmo class cut-offs are mine for classification only and affect no code.
- `spacing_wait` as the cause of the long holds, and "consumed away from Defend" for B-m2-s1, are inferences.
- I did not trace why the platoon drew back west between ticks 480 and 720 or why orders alternated; those are platoon-side behaviors outside Operations and need their own diagnosis.
- Method: a read-only script streamed the retained `decisions.jsonl` and `replay.json` frames and joined them by unit; it lives in my scratchpad and wrote nothing under `runs/`. I can place it under `tools/` if root assigns the path.
