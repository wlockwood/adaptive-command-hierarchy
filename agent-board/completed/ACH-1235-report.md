# ACH-1235 report: an investment-opportunity curriculum with real class tradeoffs

Offline analysis of the recorded ACH-1233 side-scoped evidence. No Cargo, native or preview calls, optimizer or campaign, and no production edits; old allowances stay closed. Helper and tests: `runs/ach-1235/opportunity_coverage.py`, `test_opportunity_coverage.py`.

## Answer in one paragraph

The selector never faces a class choice because **the three classes are gated by three different, mostly disjoint world conditions that the current fixtures never make true together**, and the one class that is routinely open (mex) is open for only 2-6 of ~76 decisions. In all four recorded selector episodes: 0 decisions offer two non-defer classes; 4 / 6 / 2 / 6 decisions offer one (a build-versus-defer timing choice); the other 69-73 decisions are forced defers. Power is never needed (net energy is non-negative in 77/77 and 75/75 teacher decisions), LLT needs a current contact near an asset (present in 4 of 77 and 3 of 75 decisions), and after the two home mexes the remaining nodes are 1,159 or more elmos away and reach the selector only if their vacancy was observed. The fix is not to loosen those gates; it is a small, varied set of **initial conditions** (resources, roster, opponent timing, map geometry) under which two classes are genuinely needed at once, measured against a coverage contract fixed before any new native evidence.

## What is recorded (all from the consumed ACH-1233 results)

Rows are side 0 `investment_decisions` (51 inputs, mask over defer/mex/power/llt), decision clock every 90 ticks.

| Episode | Decisions | Forced defer | One class legal (timing choice) | Two or more classes legal | Chosen non-defer |
| --- | ---: | ---: | ---: | ---: | --- |
| normal Teacher (V4) | 77 | 73 | 4 (mex x2 at 3240-3330, llt x2 at 6480-6570) | **0** | 4 |
| normal Sampled (V5) | 77 | 71 | 6 (mex at 3240-3690) | **0** | 2 |
| stress Teacher | 75 | 73 | 2 (mex at 5220-5310) | **0** | 2 |
| stress Sampled | 75 | 69 | 6 (mex at 5220-5670) | **0** | 2 |

Sampled arms choose defer 4 of 6 times while a mex is legal: **360 ticks (12 s) of deferral delay** in each, with uniform logits. That is a timing effect on one class, not class selection. With only `{defer, mex}` open, an optimizer can only learn when to build the single available extractor.

## Why the offer sets collapse (stage by stage)

The legal set is built in `adaptive_runner.rs` 506-660 and `economy.rs` 366-644, and only the post-filter set is recorded. The table gives what the recorded globals prove false (computed by `necessary_failures`) and what stays unknown.

| Stage | Source | Evidence in the 77 + 75 teacher rows |
| --- | --- | --- |
| cadence, one unsubmitted step blocks new offers, <64 plans, an armck or ready bootstrap | `adaptive_runner.rs` 506-519 | not recorded per row; every row is a post-gate decision |
| builder availability (`!busy`) | `economy.rs` 404-406 | no idle builder in 12 of 77 and 9 of 75 rows (all classes) |
| **power needed** (`energy_net < 0` and low energy stock) | `economy.rs` 399-401, 474 | **false in 77/77 and 75/75**: energy net >= 0 every time; both fixtures are energy-rich (native energy overflow 17,326 normal and 15,698 stress, of 35,609 and 31,498 generated) |
| **LLT needs a current contact within 1000 of a mex/factory**, no tower within 300, <3 towers | `economy.rs` 499-527 | no contact near an asset in 73 of 77 and 72 of 75 rows; only 4 and 3 rows have one |
| mex only if metal income < 12/s (or stock < 50% with spend > income), <7 mexes | `economy.rs` 446-451 | income 3.3-5.7/s, so this does **not** remove mex |
| remaining lifetime authorization covers cost | `economy.rs` 438 | stress: below the cheapest metal cost in 19-24 of 75 rows (authorization falls to 19 metal by tick 7290); normal: never below it |
| node eligibility: unclaimed, no mex within 160, no contact within 120, yield > 0 | `economy.rs` 452-467 | home nodes (1152,768) and (768,1152) are taken by about tick 3330; the remaining 10 of 13 nodes are 1,159-3,458 elmos from home |
| **observed vacancy** of the node | `expansion_runner.rs` 170-184, `observed_expansion_sites` on in V3+ | remaining nodes are far outside the commander's reach of observation unless a unit or radar sees them; knowledge ledger is not in the rows, so **unknown** |
| travel <= 45 s, 35 s productive time left | `economy.rs` 597-602 | commander speed is not in the catalog fields I inspected, **unknown** |
| parent: category cap and lifetime authorization | `adaptive_runner.rs` 615 | not recorded per row |
| quotas 6 mex / 3 llt / 4 power | `adaptive_runner.rs` 628-644 | not the binding limit (mex count 3, llt 0-2) |
| factory egress | `adaptive_runner.rs` 650-654 | not recorded |

Mex has no observable falsifier in 65 of 77 and 49 of 75 teacher rows, yet is legal in only 2 of each. So the dominant mex removal is in unrecorded stages: **observation, travel/safety or node geometry** (all legitimate gates; I do not infer which). This is the one place where a one-off instrumentation request to root would resolve the question: a per-row stage census (candidates removed per stage) as an extra recorded field, not a gate change.

Delayed timing versus class selection: timing opportunities are the 2-6 rows per episode with one legal class; class selection needs two legal classes and is **0 of 304 recorded rows**. Co-occurrence needs low metal income AND (an energy deficit OR a contact near an asset) AND an idle builder AND (for mex) a reachable, observed vacant node AND remaining authorization, at the same decision.

## What not to do

No removing gates, no referee observations, no padding the mask. The selector must keep seeing only what survived `strategic_offer_allowed`, quotas, egress and every downstream safety check; the scripted parent keeps budgets and posture (`ACH-Side-Scoped-Opening-Learning.md`). The preceding ceiling work (ACH-1237/1238) is separate: in the stress fixture the authorization is itself a cause of collapse after tick ~6400, so curriculum cells must record `remaining_authorization` per decision and use an explicit, stated ceiling rather than being quietly shaped by it.

## Curriculum: initial conditions, not special cases

Everything below is a parameter of the scenario (faction/unit/resource/map data), not a coded 20-versus-20 design. Each cell targets one necessary condition above; none removes a gate.

| Cell | Varied parameters | Targeted condition | Expected co-legal classes |
| --- | --- | --- | --- |
| C1 energy-constrained | starting energy low (for example 100-300 of capacity 1000), low-wind map variant, same prepared prefix | `power_needed`: `energy_net < 0` and stock below 15 s of deficit | mex + power |
| C2 early contact pressure | opponent roster/timing: an early scout or raider (the opponent is a frozen consumed configuration) so a contact is within 1000 of a mex/factory while metal income is still low | LLT contact gate | mex + llt |
| C3 builders and observation | starting roster adds a second constructor and/or a radar or scout so far nodes become observed vacant earlier; map variants with a third node inside sight | builder availability, observed vacancy, travel | mex + power / mex + llt per builder |
| C4 negative control | the current normal fixture | none | none (kept as the known-zero control, per Workflow section 4.6 "keep easy/common cases") |

Variation inside a cell is by seed and by parameter jitter (starting resources, node jitter, opponent arrival tick), split into development and sealed families by scenario family and map geometry as in `AI-Training-Workflow-v2.md` section 3. A cell examined in diagnosis becomes development/regression evidence, not sealed test.

Not available from what I inspected: a second faction. The catalog used here contains only Arm unit definitions, so "faction" variation is limited to unit-set and roster variation until Core-faction data exists.

## Predeclared opportunity coverage and failure accounting

Implemented as `CONTRACT` and `evaluate()` in the helper; thresholds are proposals for root, not tuned on any native result.

| Item | Rule |
| --- | --- |
| minimum decisions per episode | 20 |
| timing opportunities per episode (one or more non-defer class legal) | >= 6 |
| class opportunities per episode (two or more legal) | >= 3 |
| distinct class pairs across the matrix | >= 2 |
| forced-defer fraction | <= 0.85 |
| must be zero | native rejections, unresolved jobs, gates removed or bypassed |
| fail-closed | an episode with no decision rows is a failure, not a skip |

Evaluated on the four recorded episodes the contract returns **FAIL** with zero class pairs, which is the baseline this curriculum has to beat.

Paired costs, to be reported per cell and arm from existing result fields, joined within a cell only: deferral ticks while a class was legal (360 in the recorded sampled arms), first-income tick of each built job, metal generated, spent and overflow, idle builder seconds, first combat unit release tick and combat unit count at the horizon, losses, and objective outcomes. Targets and populations differ across arms and cells; do not pair raw IDs.

## Smallest qualification matrix and the new executor scope

1. **Offline now (done):** coverage census of the recorded runs (`python -B opportunity_coverage.py <result.json ...>`; 10 tests).
2. **Census, 4 episodes (C1-C4), Teacher behavior, identity logits, `policy_scope: candidate_side_fixed_opponent`**, opponent configuration fixed and bound by the source-template SHA (pair keys carry scope/opponent identity, legacy keys unchanged). A fixed opponent may react differently after candidate actions; identical opponent trajectories are not required. No learning claim and no optimizer.
3. **Conversion check, at most 2 episodes**, Sampled uniform arm in only those cells that pass step 2, to confirm real class-valued actor samples convert. Stop after step 2 if the contract fails.
4. Any later training is a separate decision; this matrix makes none.

Total: at most six new episodes, all needing fresh prospective registration and budget from root; I request none here and reopen no spent allowance.

## Reconciliation with the architecture documents

- `Hierarchical-Brains-v2.md` sections on the Quartermaster/economy tier: train in randomized economy sandboxes with domain randomization across resource states and enemy styles, while "strict legality and budget ownership stay in the scheduler even if priorities are learned". The cells vary resources, roster, opponent and map; the scheduler's gates stay.
- Same document, hierarchy/authority: Strategy filters offers and owns budget; the selector only chooses among legal classes. Unchanged.
- `AI-Training-Workflow-v2.md`: scenario families split into train/dev/sealed; evaluation before optimization; keep easy cases; matched baselines; report per-scenario, not per-decision, uncertainty. C4 and the contract implement those; no optimizer runs before coverage passes.
- Delayed timing versus class selection are reported separately (timing opportunities and deferral ticks versus class opportunities), as the task required.

## Verification

- `python -B -m unittest test_opportunity_coverage` in `runs/ach-1235`: 10 tests OK (synthetic rows, and the four recorded episodes: decisions 77/77/75/75, timing 4/6/2/6, class opportunities 0 in all, contract FAIL with no class pair, power never needed, 360 deferral ticks).
- Mutation checks, each killed: class threshold 2 to 1; reset of deferral accumulation; removal of required-zero rules; weakened power-needed test; removal of the forced-defer gate; removal of the class-pair gate. One survivor, the authorization saturation branch, is equivalent: a saturated reading (>= 1000 metal) exceeds every class cost either way.

## Not done / limits

- Per-stage attribution beyond the recorded globals is unknown (observation, travel, egress, parent filters). The rows hold only the post-filter set.
- Commander speed and the knowledge ledger were not available in the recorded artifacts, so I do not attribute the mex collapse to observation versus travel.
- Cells are hypotheses from reading the gates; no cell has been run, so co-legality is predicted by the conditions, not shown.
- The contract thresholds are placeholders for root to confirm.
- No Rust, Cargo or native execution; Rust behaviour is from reading source.

## Next action

Root decides whether to add a stage-census field and whether to register the 4 + 2 episode matrix. No blocking dependency for this report. ACH-1234 owns commander useful-work lookahead; nothing here proposes a builder gate.
