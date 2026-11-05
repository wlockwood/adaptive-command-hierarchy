# ACH-1238 report: source-priced whole-job allocation inside an unchanged ceiling

Offline analysis. No production edits, Cargo, native or preview calls, optimizer, budget growth or campaign. The total lifetime ceiling stays as given (2200 metal); renewal belongs to ACH-1237. Prototype and tests: `runs/ach-1238/` (pure Python, no I/O).

## Result in brief

1. The category split does strand authority, but only in **one of the two** recorded cases. Resource stress: 58 metal of total authority remains, military headroom is 43.5, a 54-metal Pawn does not fit, and whole-ceiling funding would admit it. Normal: only 31 metal remains, below every qualifying frontline product, so no reallocation helps; that case is a ceiling, not fragmentation.
2. The cause is structural, not a bad number. Caps are recomputed every decision as `charges + free * share` (`strategic_opening.rs` 507-531), so a category's headroom is always `share * free`. A job of cost `c` in a category with share `s` is only admissible while `free >= c / s`, so up to `c / s - epsilon` of the ceiling can never be spent on it (Pawn at s = 0.75: up to 71.9 metal).
3. Recommended: a deterministic, opt-in **quote-floor reallocation of uncommitted headroom only**. The Quartermaster-side supply layer reports the source price of the cheapest product that already passes the request's role/capability/prerequisite/completion gates (ignoring money gates). Strategy returns a category's headroom if it is below that floor, and gives it to the demanded category whose floor it then covers, never exceeding the unchanged total.
4. Prototype reproduces the stress witness and 13 pure cases; all six mutations I tried are killed.

## Raw witness (read from the frozen ACH-1236 results)

Source: `runs/ach-bootstrap-economy-20261103/qualification-v1/{resource-stress-early,normal-early}/result/result.json`, side 0 `macro_strategy.decisions`, plus `remaining-spend-ceiling.json`.

| | Resource stress | Normal |
| --- | ---: | ---: |
| Posture at the end | reinforce_defense (economy share 0.25) | reinforce_defense (0.25) |
| Free lifetime metal (2200 - used) | **58** (used 2142) | **31** (used 2169) |
| Economy headroom (cap - charge) | 14.5 (369.5 - 355) | 7.75 (287.75 - 280) |
| Military headroom | **43.5** (151.5 - 108) | 23.25 (498.25 - 475) |
| Decision after which free stops changing | 5356 | 5120 |
| Defense shortfall reported by Operations | 351 | 105 |
| Metal stock | rises to the 1350 storage cap by 8506 | cap by 8120 |
| Metal overflow over the run | 255.2 | 415.5 |
| Last admission | Pawn at 5236 | Pawn at 5000 |

Catalog source prices (`inputs/catalog.json`): armpw 54 m / 900 e, armflea 21 m, armmex 50 m, armwin 40 m, armllt 85 m, armrock 120 m, armwar 270 m, armsolar 155 m.

What the data show:

- Stress: from decision 5356 to 9000 (3,644 ticks, 121 s) the caps do not change, the shortfall persists (351), and stock grows about 0.45 metal per tick until it saturates. Free 58 >= 54, so one Pawn is fundable under the total ceiling but not under the military cap. The economy 14.5 can buy neither a wind (40) nor a mex (50) either, so it is unusable in both directions.
- Normal: 31 < 54. The military headroom 23.25 would admit an armflea (21), which is exactly the scout-for-frontline substitution the ticket warns about; the supply layer already rejects it as `WrongCapability`.
- The supply records at those ticks list `LifetimeMetal` and `CategoryMetal` as simultaneous refusals for the large products (147 stress / 44 normal records among the retained ones; the supply record list is truncated). That is consistent with both gates binding; the records do not carry per-product costs, so I do not attribute individual refusals beyond this.
- The ceiling effect is bigger than the fragmentation effect: one Pawn is worth 54 + 900/60 = 69 source value (this equals the recorded `pending_nominal_value` 69) against a 351 shortfall, about 20%.

## Why the proportional split strands (`strategic_opening.rs`)

`decide` sets `free = lifetime_limit - (lifetime_used + pending unreserved cost)` and, for each posture, `caps.economy = charges.economy + free * economy_share`, `caps.military = charges.military + free * (1 - economy_share)` (early-economy mode gives economy 1.0). `available_new_allowance` (576-599) and `check_admission` (603-644) read those caps; the host's `capability_military_remaining` (`strategic_runner.rs` 208-241) additionally takes the min with lifetime free and feeds `SupplyContext.category_remaining` (`capability_supply.rs` 81), where `gate` (216-265) names `LifetimeMetal`/`CategoryMetal`.

Strategy never sees a price. Its inputs are aggregate `defense_shortfall`/`raid_shortfall` (`StrategicInput`, 116-133). So the share cannot depend on whether the demanded category can actually buy something.

## Options compared

| Option | What it does | Fixes stress | Fixes normal | Main risk |
| --- | --- | --- | --- | --- |
| O0 status quo | fixed share of free | no | no | permanent stranding at the tail |
| O1 minimum-feasible-job feedback only | cap the demanded category at no less than its quote when total free covers it | yes | no (31 < 54, correctly) | takes headroom from a category that could use it unless donor is protected |
| O2 return unusable allowance only | headroom below the category's cheapest qualifying quote goes back to the pool | partly (needs a receiver rule) | no | an undemanded category's headroom is "returned" with nobody to receive it |
| O3 selective reallocation of uncommitted caps | move only uncommitted headroom; never touch charges, holds, pending obligations | yes | no | needs a priority rule when both categories are short |
| **O4 (recommended) = O1 + O2 + O3 with a donor guard** | quote floor defines "unusable"; unusable headroom is returned; the receiver is the highest-priority demanded category it makes fundable; a donor keeps the amount its own fundable demand needs | yes | no | one extra input and one extra record per decision |

Rejected: O5 "raise the total ceiling" (arbitrary number, hides the issue, and is ACH-1237's question); O6 "let the cheapest fitting product through" (substitutes a scout for a frontline unit, which the ticket forbids).

## Recommended rule (O4), stated as data flow

Quartermaster supply (peer of Operations) returns, per demanded request, the minimum source cost among candidates that pass the role, capability, health/range/speed, prerequisite and completion-time checks of `candidates` (`capability_supply.rs` 267-504), computed **before** the money gates at line 446. That value is a catalog fact, not a fabricated quote. Strategy receives optional `job_quotes: Vec<Quote { category, definition, cost, observed_tick, valid_until, catalog_revision }>`.

Per decision tick:

1. `free` and baseline caps exactly as today (pending mandatory obligations stay protected).
2. Keep only fresh quotes: `observed_tick == tick`, `tick < valid_until`, `catalog_revision` matches, and `cost` equals the host's `profile.cost` for that definition. `strategic_offer_allowed` already rejects mismatches (`strategic_runner.rs` 605-624); the same comparison applies.
3. For each demanded category take the cheapest remaining quote (per component).
4. A category is **unusable** when it is demanded and its headroom is below that floor. Headroom of an undemanded category is also returnable.
5. The receiver is the unusable demanded category with the highest `priority` that returned plus own headroom covers. The donor's amount is its headroom minus what its own fundable quote needs.
6. Assert `sum(new caps) <= sum(charges) + free`; charges and holds are never altered.
7. If no receiver can be covered, report `ceiling_below_quote` and change nothing. That is the normal case, and it is the trigger for ACH-1237's renewal question, not for more splitting.

Properties: componentwise metal/energy, deterministic, no new authority (caps only move between two categories under the same ceiling), no command to Operations or Quartermaster, no placement/producer/route/ETA knowledge in Strategy.

## Stale and infeasible offers

- Stale tick, expired `valid_until`, wrong catalog revision, a price different from the source cost, or an unqualified product: quote dropped. If no fresh quote remains the result is today's caps (`no_fresh_quote`).
- Unknown quote (`None`): no floor; never a fabricated zero.
- A quote makes a category usable only for the **current decision tick**; reallocated headroom becomes a normal charge on admission, otherwise it reverts at the next decision. Because `new_work_authority` already requires a decision within one interval, a stale reallocation cannot be used later.
- Feasibility of placement, producer availability, route and ETA stay with the Quartermaster: an offer that passes the quote can still be refused by `candidates`' later gates, and then the headroom was merely held for one interval.

## Resource value, time and lost opportunity

- Value of a job: the allocator's existing source-value convention `metal + energy/60` (`capability_supply.rs` 413), capped at the request's `unmet_source_value`; usable only if `completion < min(request expiry, authorization expiry)` (line 438). Time cost: cash lead time is `max(0, (cost.metal - stock) / income)`; with stock at the cap (as here from 8506) that is zero.
- Economy versus military when authority, not cash, is binding: extra income only matters if it can still be spent. With free 58, a mex (50) can add at most `free - 50 = 8` metal of spendable headroom, even though a mex can yield about 2.0 metal/s (one sample: in the separate ACH-1232 refill V3 stress run, side 1 `armmex` generated 565 metal over about 282 s; it is not from the ACH-1236 results above). So a "lost economic opportunity" argument for the economy share is weak exactly when `free` is below projected cash; an economy quote should carry value `min(extra income over remaining horizon, free - cost)`. I record this as the evaluation rule; I do not claim it is tuned. The 2.0 metal/s figure comes from the native generation record, not an actor-legal estimate; a real implementation would use own-side observed income only.
- The remaining stock of idle metal in both cases (1350 at cap, overflow 255 and 415) is the observed cost of stranding, not a measured benefit of the Pawn.

## Tie to the original architecture

- `Hierarchical-Brains-v2.md` section 3.5 gives the path: Operations aggregates need, Strategy authorizes scarce resources, **Quartermaster returns feasible compositions and costs**. The quote is that return channel. Section 1.2 (bidirectional command) and 1.4 (learned judgment, deterministic mechanics) are respected: the learned/scripted posture still chooses priorities and shares; the quote floor is a deterministic mechanics step after it. Section 1.6 (honest partial observability): unknown quote means no floor.
- `AI-Training-Workflow-v2.md`: masks and downstream authority checks are unchanged; the reallocation does not create actions, only reshapes caps that `check_admission` already enforces. It should be evaluated as a separate arm (evaluation before optimization), not folded into any training run.

## Exact source hooks

| Purpose | Location |
| --- | --- |
| cap arithmetic to extend | `crates/ach-core/src/strategic_opening.rs` 507-531 (`decide`) |
| input struct to extend (`job_quotes: Option<..>`) | same file 116-133 (`StrategicInput`) |
| admission readers (unchanged) | same file 576-644 |
| quote source (min qualifying cost before money gates) | `crates/ach-core/src/capability_supply.rs` 267-504 (`candidates`), before line 446 |
| host input assembly | `crates/ach-minibar/src/opening/strategic_runner.rs` 480-496 |
| source-price consistency check | same file 605-624 (`strategic_offer_allowed`), 521-559 |
| category definition | same file 123-131 (`category`) |
| remainder to supply layer | same file 208-241 |

## Pure boundary cases (all implemented in `runs/ach-1238/test_whole_job_allocation.py`)

| Case | Expected |
| --- | --- |
| baseline reproduces recorded 14.5/43.5 and 7.75/23.25 | exact |
| stress witness, Pawn quote | `reallocated_military_from_economy`; military headroom 58; total unchanged |
| scout (unqualified) alone | no floor; baseline kept |
| normal, free 31 < 54 | `ceiling_below_quote`, caps unchanged |
| stale tick / expired / wrong revision / price not equal to catalog | quote refused |
| `None` quotes | baseline |
| demanded category already fundable | unchanged |
| donor has its own fundable demand (free 140) | donor keeps 54 |
| both demanded, total 60 < 54 + 50 | higher-priority category wins |
| free from 54 to 300 sweep | charges never reduced, total never grows |
| reversed quote order | identical result |
| large energy cost | energy component independent |
| after admitting the Pawn (free 4) | `ceiling_below_quote`, no re-split flapping |

Verification: `python -B -m unittest test_whole_job_allocation` in `runs/ach-1238`: 13 tests OK. Mutation checks, each killed: remove price check; remove `qualifies` filter; remove donor guard; remove freshness check; reverse priority order; do not shrink the donor. Not covered by the prototype: held/spent job charges beyond the single charge vector, expiry/dwell timing, multiple concurrent requests per category beyond the cheapest quote, and any Rust compile.

## Smallest prospective qualification (not run)

1. Core unit tests mirroring the table above, plus a regression that default-off caps are byte-identical to today's.
2. One paired replay pair on the frozen resource-stress scenario, same seed and same unchanged 2200 ceiling, flag off versus on. Pre-declare: expected observable is one additional admitted Pawn after 5356 and no change before it; failure accounting counts any admission that exceeds a prior cap, any reduced charge, any extra native rejection, and any change before the first decision where the quote matters. A diverging run cannot be joined by raw ID after the first difference.
3. Normal scenario is a control that must show `ceiling_below_quote` and identical output.

Root owns registration, budget and Cargo. No new native allowance is requested here.

## Not done / limits

- No Rust, Cargo or native execution; Rust behaviour is inferred from reading the code and recorded results.
- Only two episodes. The stranded 14.5 metal and the one-Pawn effect are witnesses, not a frequency estimate.
- The supply records do not record per-product costs, so the share of refusals due specifically to the category gate versus the lifetime gate is not separable.
- The prototype models one metal-denominated quote per category; real quotes may need a bounded list per request.

## Next action

Root decides whether to add `job_quotes` and the O4 step under a separate source window; ACH-1237 owns what to do when the report says `ceiling_below_quote`. No blocking dependency for this analysis.
