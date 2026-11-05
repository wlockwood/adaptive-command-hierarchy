# ACH-1237 report: independent review of cash-backed authorization renewal

Offline critique of the root's ACH-1239 design and current source (`design-docs/ACH-Cash-Backed-Authorization.md`, `crates/ach-core/src/budget_funding.rs`, `budget.rs` 29-110, `strategic_opening.rs` 297-362, `crates/ach-minibar/src/opening/funding_runner.rs`, `runner.rs` 2073-2096). I did not edit production source, run Cargo, native or preview calls, or start an optimizer. The live tree is mid-change by the funding root; line numbers may drift. Pure model and tests: `runs/ach-1237/`.

## Verdict

The root's choice is the right one among the alternatives, and the conservation argument holds in my model: authority never exceeds cash that has ever existed, a raise is net of unpaid holds, duplicate observations never credit twice, and refunds are credited exactly once. I found **no defect that should block the source slice**. I recommend six changes or tests, ranked below, and one real design question for root (gross-throughput versus net-outlay).

## What the rule really is

`backing = sum_i min(spent_i, hold_i) + min(stocks, capacity)`; the limit rises to `min(max_limit, backing)` per component when the gain is at least the minimum increment, never falls, keeps the original ID and expiry, and is applied by one paired controller+ledger commit.

Equivalent statement: **cumulative gross payments may not exceed cumulative cash that existed**. It is a conserved-stock rule, not an income rule. That is why it avoids the attribution problem (below), and why two properties follow that the design doc states only partly:

1. **Refunds are cash.** Reclaim, construction decay and factory cancel return resources to stock; the rule credits them once because paid is a high-water mark and stock rose. Spent is never un-spent in the ledger (`record_spend` requires monotone cumulative, `budget.rs` 192-209).
2. **The ceiling becomes a gross-throughput cap.** Build then fully reclaim leaves headroom unchanged (limit +C, used +C kept as paid), so the gross total can climb until `max_limit`. Lossy reclaim burns headroom. See model tests `build_reclaim_churn_is_headroom_neutral...` and `lossy_reclaim_churn_burns_headroom`.

## Engine facts that matter (RecoilEngine, read-only)

| Fact | Source |
| --- | --- |
| `GetTeamResources` returns current, storage, pull, income, expense, share, sent, received, excess; **allowed for allied teams**, so own-team binding must be explicit | `rts/Lua/LuaSyncedRead.cpp` 1841-1882 |
| `current` is exact now; `pull/income/expense/sent/received/excess` are `resPrev*` totals from the last 30-frame window | `rts/Sim/Misc/Team.cpp` 250-272, `GlobalConstants.h` 67 |
| Income of every kind (producers, reclaim, refunds) goes through `AddResources` into `resIncome`, so **income cannot be separated from reclaim/refund by this callback** | `Team.cpp` 130-146, `Unit.cpp` 1080-1108, 2200 |
| Stock is clamped to storage in `AddResources`; `SlowUpdate` clamps again every 30 frames and records excess, so for up to 1 s stock can exceed a just-reduced storage | `Team.cpp` 138-145, 342-355 |
| Build spend is `cost * step` per progress step, so cumulative spend on a project = cost * buildProgress | `Unit.cpp` 2021-2040 |
| Construction decay lowers progress and refunds **metal only** | `Unit.cpp` 1044-1056 |
| Factory cancel refunds **metal only**, `cost.metal * buildProgress` | `Factory.cpp` 316-321 |
| Unit reclaim refunds `cost * reclaimUnitEfficiency` and charges `reclaimUnitCostFactor` (energy), not necessarily 100% | `Unit.cpp` 2076-2105 |
| Repair also spends (`cost * step * repairCostFactor`) but is not a ledger project | `Unit.cpp` 2058-2068 |
| `GetUnitIsBeingBuilt` returns `beingBuilt, buildProgress` for units in LOS | `LuaSyncedRead.cpp` 4246-4255 |
| Team-sharing in `SlowUpdate` moves excess stock to allies and records sent/received | `Team.cpp` 274-335 |

## Refund, reclaim, cancel conservation

| Event | Stock | Ledger | Backing | Result |
| --- | --- | --- | --- | --- |
| Pay build step | -d | spent +d | unchanged | no credit (matches doc and Core test) |
| Unpaid hold added | unchanged | used +hold | unchanged | no credit |
| Cancel before pay | unchanged | used falls to spent | unchanged | headroom returns, no new cash |
| Cancel after partial pay, factory | +metal spent (energy lost) | used falls to spent | metal +spent, energy 0 | metal fully recovered, energy correctly not |
| Construction decay | +metal only | none | metal + | credited once; re-spend needs fresh headroom |
| Reclaim own unit (efficiency e) | +e*cost | none | + e*cost | headroom changes by e*cost; churn loses (1-e) per loop |
| Reclaim wreck | + | none | + | external income, legitimate cash |
| Overflow at cap | clamped | none | none | not credited (test exists) |
| Storage destroyed | clamped within 1 s | none | `min(stock, capacity)` | clip prevents credit for the transient |
| Non-ledger spend (upkeep, repair) | - | none | falls | permission is not lowered; see R5 |
| Ally transfer in/out | +/- | none | +/- | policy question, see R7 |

All rows are reproduced in `runs/ach-1237/test_cash_backing_model.py` except engine-specific percentages.

## Same-tick paid/stock/capacity

The rule is exact only if paid and stock describe the same instant. Model result: if **paid is read before** the frame's spend and stock after, backing is understated by that spend (safe). If **stock is read before** the spend and paid after, backing is overstated by exactly the frame's spend (`test_skew_direction_decides_conservative_or_not`, +-30 in the case). The overstatement is bounded by one frame of total build spend, far below the 25 metal minimum increment for these builders, but not zero.

MiniBAR: `runner.rs` 2073-2096 records spend, cancels, then captures capacity in the same function; `refresh_cash_funding` additionally demands `physical_tick == snapshot.tick` and capture tick equality (`funding_runner.rs` 73-76). That proves tick equality, not intra-tick order. Full BAR: read `GetTeamResources` and the `GetUnitIsBeingBuilt` progress of every ledger project inside **one** synchronous callback; never combine a progress cache from an earlier frame with a fresh stock read.

## Full-BAR observation mapping

| Field in `FundingObservation` | MiniBAR source | Full BAR callback | Caveat |
| --- | --- | --- | --- |
| `stocks` | `snapshot.resources` | `Spring.GetTeamResources(myTeam, "metal"/"energy")` index 1 | own team only; allied teams readable too |
| `capacity` | `w.teams[side].economy.capacity` | same call, index 2 | stock may exceed it for up to 30 frames after storage loss |
| `paid` per project | native `job.spent()` | `cost * GetUnitIsBeingBuilt().buildProgress`, tracked as a high-water mark per ledger project | decay lowers progress, so keep the maximum; repair, upkeep and unreserved builds are not paid |
| unresolved jobs | bridge state | widget's own order/ownership bookkeeping | no callback gives per-order cumulative spend |
| excess | not used | `GetTeamResources` index 9 (`resPrevExcess`) | window total, diagnostic only |
| income | deliberately unused | n/a | cannot be split from reclaim/refund |

I did not find a RecoilEngine callback that returns cumulative per-project spend; the progress-times-cost derivation follows from the build-step code above and should be validated by an in-engine fixture before any full-BAR claim.

## Alternatives

| | Cash-backed (ACH-1239) | Income-funded monotone amendments | Large fixed ceiling | Per-epoch grants |
| --- | --- | --- | --- | --- |
| Needs attribution of producer vs reclaim vs refund | no | **yes, not obtainable from `GetTeamResources`** | no | partly |
| Permission follows cash | yes, ratcheting | yes if attributable | no | step-wise |
| Duplicate-credit risk | none by construction | needs unique monotone receipts | none | grant reuse |
| Spent/held carry-over | preserved, one grant | needs explicit ledger | trivial | needs new grants; ledger refuses multi-grant funding, spent could reset |
| Cancel/unresolved accounting | existing ledger rules | needs refund distinction | existing | per-epoch cutoffs |
| Keeps root ceiling meaningful | `max_limit` | needs its own cap | defeats the ceiling | per-epoch caps |
| Failure surface | small, 4 added outcomes | large | none | medium |

A large fixed ceiling is the simplest baseline and should be kept as a control arm: it measures what the rule adds beyond "permission is no longer binding".

## Findings, ranked

**R1 (medium) Burst.** One amendment can license the whole stock. In the ACH-1236 stress end state `used 2142`, `stock 1350` gives `limit 3492`, headroom 1350 in one step. That is the intended effect, but it lets one posture spend the entire reserve at once. In the recorded runs the burst is an artefact of a fixed ceiling; with the rule on from the start, an upper-bound replay (paid <= used) puts the first raise at tick 5656 (stress, stock 100) and 5270 (normal, stock 87), then a drip of roughly 67 metal per 150 ticks. Recommend an optional `max_step` or `retain` (a stock floor never licensed) in the config and a test for it, default off.

**R2 (medium) Intra-tick order.** See above. Add a Host test that fails if capacity/stock are captured before spend reconciliation, and document the single-callback requirement for full BAR.

**R3 (low) Trust boundary.** `FundingIncrease` has public fields and `StrategicController::apply_funded_authorization` is public. The ledger checks previous limit, paid, revision and that the limit is covered by the request's own `stocks`/`capacity`, but it cannot verify those two. Any in-process caller can forge them. Fine for the adapter; keep the type out of every learned-policy action space and consider making construction `pub(crate)` with `FundingPolicy::poll` the only producer.

**R4 (low) Poll slot consumption.** `poll` stores `last_poll` before it checks accounting (`budget_funding.rs` 195), so a transient unknown-accounting tick delays the next chance by `interval_ticks` (150). Acceptable as storm protection; note it as latency, not a bug.

**R5 (medium, by design) Ratchet.** A raise is not withdrawn if non-ledger spending later drains stock; permission may then exceed cash (`test_external_spend_after_a_raise...`). The downstream cash gates (`CashFlow::can_start`, `StreamMetal`, `capability_supply.rs` 216-265) must remain mandatory and unbypassed; add a Host test that a raised limit with zero stock still refuses admission on cash.

**R6 (low) Test gaps.** Core tests (`tests/budget_funding.rs`, 10 tests) cover held vs paid, duplicates, transfer, cancel, recovered deposit, clipping, componentwise max and atomicity. I did not find tests for: metal-only factory-cancel refund with unchanged energy backing; lossy reclaim and churn; storage loss before engine clamp; one-frame skew; ally receipt; unresolved-job interaction at the moment of a poll (partly covered in Host).

**R7 (question) Team games.** `SlowUpdate` shares excess to allies and auto-sends above the share threshold; received resources would count as cash. In 1v1 this is zero. Decide explicitly whether received transfers should back authority; if not, exclude by subtracting `received - sent` windows, which only exist as 30-frame totals.

**R8 (low) Energy.** Energy refunds differ (factory cancel and decay are metal-only); the componentwise rule handles it, but the original energy limit (100,000) is far above any backing so energy never raises in this setup. Not an issue for the planned runs.

## Open design question for root

Do you want the ceiling to bound **gross** payments (current behaviour) or **net outlay**? With the current rule, build-and-reclaim loops are neutral and legitimate cash recycling, which is probably right for an economy but means the number `max_limit` is a throughput cap. If a net-outlay bound is wanted, track `reclaimed = sum(stock inflows attributable to refund)` and the rule needs an attribution it cannot get from `GetTeamResources`.

## API and data flow (delta over ACH-1239)

Unchanged: `FundingPolicy::poll(FundingObservation) -> FundingDecision` producing a `FundingIncrease`, validated by `BudgetLedger::validate_funding_increase` and `StrategicController::apply_funded_authorization`, applied atomically.

Suggested additions, all default-off:

1. `CashBackedAuthorizationConfig.max_step: Option<ResourceAmount>` and/or `retain: ResourceAmount` (R1).
2. `FundingObservation.evidence: { frame, source_order }` recorded in `FundingDecision` so a report can prove paid and stock came from one callback (R2).
3. Seal `FundingIncrease` construction (R3).

## Adversarial pure-test plan

Implemented in the model (12 tests incl. 400 random sequences): duplicate polls; pay transfers; reclaim credited once; churn neutral and lossy; overflow not credited; storm of external spend; skew both directions; storage loss clip; pending obligations not double-licensed; random-sequence invariants (monotone limit, authority never above cash that existed, new permission covered by cash after unpaid holds).

To port to Core/Host: R6 cases above, plus `max_step`/`retain` if adopted, a Host ordering test, and an unresolved-job-at-poll test (`owned_jobs_known` already withholds growth, `funding_runner.rs` 77-89).

## Small prospective qualification design

Root has registered at most four 9000-tick calls (normal and stress, treatment versus the ACH-1236 early-economy control). Suggested additions under that same allowance, not more: (a) add the *large fixed ceiling* control only if a call remains after the registered pairs; (b) predeclare success as additional admitted suitable production after the first raise tick (upper-bound replay predicts tick 5656 stress, 5270 normal), not higher stock or spend; (c) failure accounting: any admission above a prior cap, any limit decrease, any amendment without an `Applied` record, any duplicate revision, any native rejection, any funding record whose evidence tick differs from its decision tick; (d) report paid, stock, capacity and revision at each amendment and compare overflow and idle metal with the control. Targets and populations differ between arms; do not pair raw IDs.

## Verification

- `python -B -m unittest test_cash_backing_model` in `runs/ach-1237`: 12 tests OK (includes 400 seeded random sequences).
- Mutation checks, each killed: paid counted from holds instead of spend (3 tests fail); minimum increment removed (2 fail); capacity clip removed (storage-loss test fails). Two further mutations change only the model's `inflow` bookkeeping and are equivalent for the backing rule.
- Engine behaviour was read from source, not executed. Rust code was read, not compiled or run.
- Replay estimates use `lifetime_used` as an upper bound for paid; in both ACH-1236 end states native `metal_spent` equals `lifetime_used` (2142 and 2169), so the bound is tight at the end but approximate earlier.

## Next action

Root decides R1/R2/R3 changes and the gross-versus-net question before freezing the build. No blocking dependency for this report. ACH-1238 covers the separate category question within an unchanged total.
