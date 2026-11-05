# ACH-1125 report: builder scheduling efficiency (diagnosis and plan)

Owner: Claude. Delivered: diagnosis, proposed implementation, pure-regression list and a matched-qualification proposal. **Not delivered:** any source change, test or native call. Nothing under `runs/ach-1123` was modified. New files are this report and `runs/ach-1125/` (two read-only scripts and their outputs). Evidence covers `no-wind-final` and `variable-wind-final`, which have replays. `high-wind-final` has compact results only, so it appears only in the reported totals.

## Diagnosis in brief

1. **The unidentified-contact rule coincides with 60% of idle builder time, but it is not what limits idle time.** Across 7 builders in the two replayed cases, 527 of 884 reconstructed idle builder-seconds had an unidentified current echo somewhere in the actor view, which makes utility selection fail closed for every builder. In none of those seconds was the echo within 600 units of the builder; 96% had it 1,000 or more away.
2. **Metal is what limits it.** 74% of idle time (653 s) had less than 30 metal in stock. Only 131 s (15%) combined an unidentified echo with at least 30 metal, and 63 s (7%) had a clear view and metal. That 131 s is the most that a local threat bound could turn into funded work, and only if an eligible target existed. The logs do not say whether one did.
3. **The selector can only assist, repair and reclaim.** It cannot start anything new. In variable-wind the commanders idle 200 s each (67%) with no utility assignment at all, because nothing damaged, unfinished or reclaimable exists. A bound on threats cannot fix that.
4. **Long commander trips buy little.** No-wind side 0 spent 79% of its 4,029 units of travel on utility work: 1,241 units (35 s) to reclaim 50 metal, 1,136 units (36 s) on repair and 824 units on assist. Ranking ignores distance except as a tie-break.
5. **The idle log cannot be explained from results alone.** `select_builder_work` returns `Ok(None)` from at least ten places, and the runner records all of them as "no safe reachable affordable work with useful output".
6. **Native repair accounting overcounts, but only slightly.** The counter can exceed realized healing by at most (n-1) times one tick of repair per saturation event (0.35 to 3.8 HP per builder per tick for the catalog's targets). It does not explain any idle time.
7. **Adding incremental construction will worsen a starvation I found in ACH-1120** unless a reservation fix goes with it (see item 3 below).

## Evidence

### A. Idle time by what the actor could see (`runs/ach-1125/idle_intervals.py`)

A builder is idle in a 6-tick frame when it exists and has no live primary job and no utility assignment. Each idle frame is labelled by the side's current contacts (age 0, radar or line of sight) and metal stock. Reconstruction against the runner's own `unassigned_builder_seconds`:

| Case / side | Reconstructed idle | Reported unassigned | Difference |
| --- | --- | --- | --- |
| no-wind side 0 (commander 93.2, constructor 42.0) | 135.2 s | 110.4 s | +22% |
| no-wind side 1 (commander 182.4, constructor 90.2) | 272.6 s | 247.4 s | +10% |
| variable-wind side 0 (commander 201.6, constructor 74.2) | 275.8 s | 253.0 s | +9% |
| variable-wind side 1 (commander 200.6) | 200.6 s | 220.7 s | -9% |

The runner counts a moving builder as travel even without an assignment, and the script does not, which explains most of the gap. Treat the categories below as estimates within about 20%.

| Label | Seconds | Share of 884.2 |
| --- | --- | --- |
| Unidentified current echo present | 527.0 | 60% |
| Metal < 30 (any contact state) | 653.4 | 74% |
| Unidentified and metal >= 30 | 131.4 | 15% |
| No current contact and metal >= 30 | 62.6 | 7% |

Nearest unidentified echo while idle: 23.2 s at 600 to 1,000 units, 503.8 s at 1,000 or more, none under 600. The unidentified echoes are therefore far from the builders that they block. High-wind is excluded for lack of a replay.

Cross-check against build power: side 0 of no-wind had 108,144 builder build-power-seconds available and 35,731 credited as productive. The native stalled figure for the same side is 19,336. These do not partition the total (see C).

### B. Commander travel by work type (`runs/ach-1125/commander_travel.py`)

The reconstruction matches the reported `commander_travel` (4,029 vs 4,032 on no-wind side 0, within 4 units elsewhere).

| Case / side | Total | Reclaim | Repair | Assist | Primary jobs | Idle |
| --- | --- | --- | --- | --- | --- | --- |
| no-wind side 0 | 4,029 | 1,241 (35 s) | 1,136 (36 s) | 824 (25 s) | 808 (105 s) | 19 units, 93 s |
| no-wind side 1 | 1,061 | 368 (13 s) | - | 1 | 686 | 6 units, 182 s |
| variable-wind side 0 | 1,080 | - | - | - | 1,080 | none |
| variable-wind side 1 | 1,098 | 11 | - | - | 1,083 | 4 units, 201 s |

Return for the no-wind side 0 reclaim trips: 50 metal, equal to 8 to 12 s of that side's metal income (4 to 6 metal/s). Repair returned 138 native-counted HP (see D). These trips happened while the commander had 93 s of idle time anyway, so their opportunity cost in these runs was low; the risk is travel far from the base or from primary sites. Ranking in `select_builder_work` is priority first (assist 0, repair 1, reclaim 2), then urgency, then route length (`builder_work.rs:364-370`). A 1,241-unit reclaim ranks the same as a 50-unit one if nothing else differs.

### C. What the selector can and cannot do (`builder_work.rs`)

- Candidates are only Assist (unfinished own frames), Repair (damaged own units) and Reclaim (disclosed wrecks) (lines 242 to 363). No new construction.
- `affordable` uses `cash.can_start(amount, 1.)`, a one-second window (231 to 240). Zero-cost repair always passes.
- `Ok(None)` exits: busy primary (91), not an active builder (97), unknown definition (100), not a builder or no build power or distance (113), no known terrain (116), no movement class (120), no obstacles (123), an unidentified current echo (130), own position inside a threat disc (149), and nothing affordable, reachable and useful (371).
- Known-identity contacts already get a reach bound: `profile.range + position_error + body radius + 32` (133). Only an unidentified current echo aborts everything (127 to 131). The comment there rules out guessing an identity, which is right; the bound below does not guess one.
- The runner's `productive_build_power_seconds` credits the builder's full nominal power on any tick with progress (`runner.rs:1122-1124`). The native `stalled_build_power_seconds` is build power x dt x (1 - allocation fraction) summed over every construction project, including factories (`minibar/src/construction.rs:404-405`). The scopes differ and the first ignores the allocation fraction, so the two are not additive and neither is the true fractional work. A `realized_build_power_seconds` clock (build power x dt x allocation fraction, builders only) would settle it.

### D. Native repair counter (`minibar/src/world.rs:4990-5067`)

Each repairing builder clamps its repair to the target's missing health independently (5011 to 5023). Applied repairs then add to `health_repaired` unclamped (5064), while the target's health is clamped to its maximum (5062). With n builders on one target in the saturating tick, the counter can exceed realized gain by up to (n-1) x one tick of one builder's repair. For the catalog: commander on a Warrior 3.79 HP/tick, on a Pawn 2.24, on a Constructor 2.20; Constructor on a Warrior 1.01. The overcount is bounded by single digits of HP per saturation event, against 138 HP counted on the one case with repair. Resource charges use the same unclamped amounts, so legacy repair costs (factor 1/1) would overcharge by the same bound; the opening declares 0/0, so it does not today.

I tried to validate the counter against frame-to-frame health gains and discarded the check: frames also show health rising on units under construction (side 1 of no-wind has 51 HP of gain and zero repairs), so the two cannot be separated. The bound above is analytic; a native test is the right confirmation.

## Proposed implementation (all opt-in, default off)

1. **Idle reasons (diagnostics only, do first).** Make `select_builder_work` return the choice together with an `IdleReason` enum naming each exit above, plus counts for the final one (assist/repair/reclaim candidates seen, unaffordable, unreachable, unsafe). Keep the old function as a thin wrapper so existing tests stay valid. Record the reason per builder per assignment-poll in the result. This turns section A from an estimate into a classification.
2. **Local threat bound for unidentified echoes.** Replace the fail-closed return at line 130 with a threat disc of radius `R_max + position_error + body radius + 32`, where `R_max` is the largest weapon range among mobile armed definitions in the declared catalog (475 for the Rocketeer in this catalog; roughly 540 to 560 after the margins, depending on the builder's body radius). Known identities keep their own range. No identity is inferred. Remembered or stale echoes stay out of the utility path as they are today. Extract `Threat` and `segment_distance` into a shared pure module so ACH-1120's construction-safety gate uses the same primitive.
3. **Trip budget for ranking.** Keep priority order, but within a priority drop candidates whose round trip exceeds a declared bound or whose yield per second of commander time is below a declared floor, and break ties by distance before target id. Constants are declared parameters, set before any run, not tuned from outcomes. Retain movement progress along a proved clear route prefix (the code at 215 to 222) and never reintroduce start-cell waypoint targets.
4. **Incremental construction candidates.** Add a Build candidate class drawn from an explicit menu (extra power from the compact planner, extractors only at actual public resource sites), each requiring: the shared eight-second `CashFlow.can_start`, the investment limit, safe siting with the same threat bound, reserved factory exits, and a primary plan step that is not waiting on the same builder. Preserve the first mex, wind legality and compact early power. Because metal is below 30 for 74% of idle time, most such candidates will fail the cash check; the likeliest wins are earlier extractors (an idle constructor reached its fourth site 1,958 ticks after dispatch in ACH-1104's greed case and finished it too late to matter) and wind or solar top-ups once metal allows.
5. **Reservation for large items.** Item 4 will add small metal streams. In ACH-1120 I found the first LLT dependency-ready at tick 3237 but dispatched at 6990, consistent with a large item being starved by cheaper streams under the eight-second gate. Incremental work must not repeat that. A small reservation for the next primary step in each ready chain (reserved against the forecast, never credited as cash) belongs in the same change, with a pure test.
6. **Native repair clamp (root-owned, sandbox escalation).** In `advance_repairs`, track the remaining missing health per target while building the per-builder requests, so each request is `min(repair, remaining)` and `remaining` falls by that amount; the counter and resource demand then equal realized gain. Key the map on `EntityId::to_raw()`. I have not compiled this and have not written a patch file; the sibling checkout is not mine to edit.
7. **Clock clarification.** Add `realized_build_power_seconds` per builder from the construction receipts' allocation fractions, and document that `productive_builder_seconds` is a binary progress clock. Keep native repair, reclaim and the new clock out of fitness until a fresh replay qualifies them.

## Implementation status (after the user asked for the implementation)

Done, opt-in and pure-tested only; nothing has run in a World. Root's update changed one item: **item 5 (cash reservation) is deprecated.** The user rejected withholding forecast cash in favor of temporary native builder priority (ACH-1127). The code path exists, defaults off and is marked deprecated; root removes it during ACH-1126 integration. Item 6 (native repair clamp) is left to ACH-1127 as the proposal above; no sibling file was edited.

| Item | State | Where |
| --- | --- | --- |
| 1 Idle reasons | Done. Every `Ok(None)` exit now has a named `IdleReason`; the old function is a wrapper. Recorded when it changes if `record_diagnostics` is on. | `builder_work.rs`, `runner.rs` |
| 2 Local bound | Done. `local_unidentified_bound` prices an unidentified echo at the largest armed mobile range in the actor's own profiles; stays closed when no such profile exists. Shared `scan_threats` / `segment_clear`. | `builder_work.rs` |
| 3 Trip budget | Done. `trip_budget` bounds one-way seconds for every candidate and a per-channel reclaim yield floor over round trip plus one second. Constants are declared in the config, not tuned. | `builder_work.rs` |
| 4 Incremental extractors | Done as a compatibility input. The pure `choose_incremental_extractor` picks a public site; the runner offers it as an ordinary plan step through the existing cash gate, ledger and bridge, and expires an untaken offer after 15 ticks. | `builder_work.rs`, `runner.rs` |
| 5 Reservation | Implemented, **deprecated, default off.** | `runner.rs`, `opening_policy.rs` |
| 6 Native clamp | Not applied (ACH-1127). | n/a |
| 7 Realized clock | Done. `realized_build_power_seconds` = progress gained x target build time over frames built by builders, counted once across assistants; present only with `record_diagnostics`. | `runner.rs` |

Verification: `opening_builder_scheduling` (9 tests), the unchanged `opening_builder_work` (10), and `opening_cash_flow` (10, three new) pass in `runs/ach-809/target`; `cargo check --all-targets` is clean for ach-core, ach-minibar and ach-runner. The new tests cover every idle exit, the disc boundary just inside and outside, the unprofiled fail-closed case, trip and yield budgets, config validation, and each extractor exclusion.

Known limits: the extractor travel estimate is a straight line with a fixed 1.25 allowance (the native route is final); the realized clock attributes work to the side, not to a builder; and an extractor offer that the cash gate declines simply expires, so a starved offer is retried, not queued.

## Pure regression ideas

1. Unidentified echo just inside the computed disc (catalog maximum range + error + body radius + 32): blocks work whose route or target touches it. Just outside every point of the route: the same snapshot yields a choice. Identified Flea (range 140) at the same spot: not blocked. Paired snapshots with the same legal view and different hidden units give identical results.
2. Every `Ok(None)` exit yields a distinct `IdleReason`; the wrapper reproduces the old return values on the existing test snapshots.
3. Ranking: with two reclaim targets of equal yield, the nearer wins; a 1,241-unit reclaim of 50 metal loses to staying put when the declared yield-per-second floor applies; ties break by distance, then target id.
4. Incremental build: rejected when `can_start(8 s)` fails, when the investment limit is hit, when the site lies in a threat disc, when it would block a factory exit, or when the builder is reserved for a ready primary step; accepted otherwise. Flag off: no Build candidate ever appears.
5. Reservation: stock 0, income 4 metal/s, a ready 85-metal, 8-second step and a stream of small candidates: the large step is not starved once reserved. Shared with ACH-1120's cash-gate test.
6. Repair clamp (native): two builders on one target with 5 HP missing and 3.33 HP of repair per tick each: the counter reads 5.0, health reaches maximum, and with legacy 1/1 cost factors the charge equals 5 HP of cost. Control: one builder gives 5.0 as in the existing test at `world.rs:7185-7220`.
7. Flag-off equivalence: with every new option off, replaying the recorded snapshots from `no-wind-final` and `variable-wind-final` produces the same assignments as the frozen run.

## Prospective matched qualification (needs root registration)

Nothing here has run. The ACH-1123 budget of 12 calls and 3 capture attempts is exhausted and stays untouched; this is a separate plan with its own ledger.

- **Arms** (all with identical starting resources and storage, catalog and build menu, map, seed and plan, so the differences are scheduler flags): S0 flag-off; S1 idle reasons, local threat bound and trip budget; S2 S1 plus incremental construction and the reservation.
- **Cases:** the three frozen wind cases (no-wind, variable-wind, high-wind), both sides as before. That is 9 calls, plus up to 3 registered reserve calls for repeats or replacements, kept in the ledger. At most 12 calls and 2 captures (S2 on no-wind and on variable-wind).
- **S0 doubles as the off-switch check:** its `result.json` sides must match the frozen runs field for field (apart from paths). A mismatch stops the plan before S1 and S2 are read.
- **What it separates:** extra capital (none, same starts), different menus (none, same catalog and options; S2's menu is declared up front), hidden contacts (none; all arms act on the legal view), and extra attempts (one call per cell, no retries, no reseeding).
- **Report separately, no scalar:** metal and energy generated, usable and overflowed; the temporal integrals; builder seconds by productive, travel, assigned-nonproductive and unassigned, plus the new realized clock; commander travel by work type; primary job completion ticks; metal reclaimed; repaired HP; rejected actions; unresolved jobs; commander minimum HP.
- **Retain rule:** an arm is kept as a candidate only if, in every case, the initial plan completes with zero rejections and unresolved jobs, no primary job completes more than 60 ticks later than under S0, usable metal time does not fall, and unassigned builder time falls while productive builder time and the realized clock do not. Commander travel may rise only with a matching realized gain (reclaimed metal or repaired HP). Equal or better outcomes in one case do not offset a regression in another. Nothing is promoted to a default, and any later claim needs fresh seeds under its own registration.

## What this does not show

- Whether an eligible target existed in the 131 s of unidentified and funded idle time. That needs the idle reasons.
- Anything about high-wind beyond its reported totals.
- That earlier extractors or incremental work would raise income. The zero-cost cases and the metal shortage argue the gains are modest; this is a hypothesis for S2, not a result.
- Whether fewer or shorter utility trips change combat outcomes; the cases here do not exercise that.

## Open for root

- Approval to edit `builder_work.rs` and `runner.rs:850` for items 1 to 5. These files are shared with ACH-1123/1124 and the ACH-1120 gate; the shared threat module needs a `lib.rs` registration from root.
- Who applies the native clamp (item 6) and in which patch layer.
- Whether the constants for the trip budget are set by root or proposed by me before registration.

## Reproduce

All commands run from the repository root and read existing runs only.

```
python -B runs/ach-1125/idle_intervals.py no-wind-final variable-wind-final
python -B runs/ach-1125/commander_travel.py no-wind-final variable-wind-final
```

Saved outputs: `runs/ach-1125/out/idle_intervals.txt`, `runs/ach-1125/out/commander_travel.txt`.
