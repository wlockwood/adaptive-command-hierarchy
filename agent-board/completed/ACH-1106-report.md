# ACH-1106: commander opening native capability audit

Source audit, 2026-10-25. Proposal evidence only; no Cargo, native, simulation or training calls. Only this new report was written. MiniBAR/BAR source, existing fixtures, executables and campaign artifacts were read only. Root owns design and any implementation approval.

**Conclusion:** native primitives cover a commander opening, but ACH cannot currently command construction, and the current terrain catalog is not an opening catalog. Start with a new, finite Armada opening fixture and deterministic teacher, then qualify Cortex. Legion needs exporter/menu and cluster-weapon qualification. A 9,000-tick horizon is approximately 300 seconds (`minibar/src/model.rs:7-8`); it does not establish that every branch is affordable or completed.

## Catalog and real build graph

Three distinct artifacts must remain distinct:

- `../minibar/data/units/bar_units.json` is the source inspection database: `units`, nested costs/builders, source commit `138018b6b2005cac07b4389d750c9d1f0273c0a4`. It is not the native `unit_catalog` input schema (`../minibar/src/catalog.rs:854-865`). It lacks the native economy fields needed here. Its per-unit `source_file` is useful provenance, not an executable catalog.
- `examples/bar-terrain-battles/inputs/catalog.json` currently has 14 units, no commanders, no MRPC units, and starting resources **1,000,000 metal / 1,000,000 energy**. Do not reuse its starting economy or silently broaden this frozen diagnostic artifact.
- `../minibar/scripts/prepare_from_replays.py:178-248` demonstrates source-derived native fields and filtered menus. Its `prepare()` selects a bounded unit set, requires historical metadata, rejects unsupported gadget weapons, exports `level_ground=false` explicitly, and defaults extractor range to 500. It is evidence for an export approach, not an already qualified commander exporter.

The actual BAR definitions support these edges. Costs are metal / energy / build-power time; the commander is supplied, so its own 2,700/26,000 cost is not a starting expenditure.

| Faction | Commander options relevant here | Factory -> constructor / combat | Constructor -> additional defense |
| --- | --- | --- | --- |
| Armada | `armcom` -> `armmex`, `armsolar`, `armlab`, `armllt` | `armlab` -> `armck`, `armpw` | `armck` -> `armllt`, `armguard` |
| Cortex | `corcom` -> `cormex`, `corsolar`, `corlab`, `corllt` | `corlab` -> `corck`, `corak` | `corck` -> `corllt`, `corpun` |
| Legion | `legcom` -> `legmex`, `legsolar`, `leglab`, `leglht` | `leglab` -> `legck`, `leggob` | actual `legck.lua:38-67` -> `leglht`, `legcluster` |

Commander menus are `Beyond-All-Reason/units/armcom.lua:61`, `units/corcom.lua`, and `units/Legion/legcom.lua`. Constructor files are `units/ArmBots/armck.lua`, `units/CorBots/corck.lua`, `units/Legion/Constructors/legck.lua`. Factories/structures are identified by each inspection-database `source_file`.

**MRPC is not a direct commander option.** Armada/Cortex must produce a constructor before `armguard`/`corpun`. Legion `legcluster` is a different, cluster-munition defense; its source has `cluster_def` and `cluster_number=5`. `prepare_from_replays.py:290-296` explicitly rejects `cluster_def`. Do not equate a generic Cannon export with that gadget's behavior.

**Database defect:** `bar_units.json` reports `legck.can_build=false` and an empty menu, but the actual Lua source has 29 implicit-index menu entries. This is a source-parser/export discrepancy, not a missing real constructor ability. Verify implicit and explicit Lua arrays before creating Legion native input; never infer unavailable capability from that database row alone.

| Unit family | Armada | Cortex | Legion |
| --- | --- | --- | --- |
| Mex | 50 / 500 / 1,800 | 50 / 500 / 1,870 | 50 / 500 / 1,880 |
| Solar | 155 / 0 / 2,600 | 150 / 0 / 2,800 | 150 / 0 / 2,800 |
| Bot lab | 500 / 950 / 5,000 | 470 / 1,050 / 5,000 | 470 / 1,050 / 5,000 |
| Constructor | 110 / 1,600 / 3,450; power 80 | 120 / 1,750 / 3,550; power 85 | 100 / 1,600 / 3,250; power 75 |
| Cheap combat bot | `armpw`: 54 / 900 / 1,650 | `corak`: 43 / 820 / 1,250 | `leggob`: 30 / 420 / 900 |
| Light defense | 85 / 680 / 2,400 | 90 / 700 / 2,500 | 70 / 550 / 2,200 |
| Later plasma branch | `armguard`: 1,250 / 12,500 / 19,300 | `corpun`: 1,300 / 13,500 / 17,400 | `legcluster`: 850 / 11,000 / 17,400; unsupported gadget caveat |

All commanders have build power 300 and build distance 145; labs have build power 150. Nominal Armada commander mex/solar/lab durations are 6 / 8.67 / 16.67 seconds, factory constructor 23 seconds, cheap combat bot 11 seconds, constructor LLT 30 seconds. These are lower bounds before travel, activation, placement and resource stalls. A complete one-of-each Armada mex+solar+lab+constructor+bot+LLT costs **954 metal / 4,630 energy**. Adding one `armguard` raises that to **2,204 / 17,130** and needs 241.25 constructor-seconds by itself. This is a later pressure branch, not a guaranteed 300-second milestone.

## Economy that must actually run

`../minibar/src/world.rs:3635-3676` derives economy from active, enabled, powered entities plus explicit base income/storage. `../minibar/src/economy.rs:92-118,173-225` gathers, caps storage, records overflow, and allocates a common resource-limiting fraction within each priority tier.

- Each real commander produces **2 metal/s and 30 energy/s**, with **500 metal and 500 energy storage** (BAR commander definitions). With commander alive throughout 300 seconds, that is up to 600 metal and 9,000 energy generated, separately from starting stock, mex income, spend or overflow. A commander-only no-build control therefore has nonzero income.
- Each solar adds 20 energy/s via `energyupkeep=-20`, not `energymake`; each mex requires 3 energy/s and adds 50 metal storage. Armada/Cortex constructors generate 7 energy/s; Legion 5; each adds 50 energy storage. Lab storage is source-derived as well.
- World defaults are 1,000/1,000 base storage, zero base income (`world.rs:304-305`); commander storage is additional. Starting stock is separate and clamped to available capacity. ACH already has explicit starting-resource wiring (`crates/ach-minibar/src/runner.rs:807-815`); choose and record a real opening stock/capacity instead of inheriting a diagnostic million-resource bank.
- Upkeep is priority 100, builder Build dispatch uses priority 0 (`world.rs:2593,3764-3795`). Shortages scale construction progress/spend, and insufficient upkeep makes an extractor unpowered. Income is refreshed before the tick's upkeep allocation, so first/last productive tick attribution must follow actual engine ordering; do not reconstruct it from a final bank balance.
- Extraction is `0.001 * map.metal_yield_at(snapped_site, range)` for these mexes. `map.rs:999-1013` returns the maximum of the raw metal field and eligible discrete-node yield, not their sum. Confirm map yield units: an authored node value of 2 yields 0.002 metal/s under this formula, not automatically 2 metal/s.
- `placement.rs:658-684` checks metal at the snapped site and reserves the **first authored eligible node**; income can use the richest eligible node. Preserve node order and report both reservation and actual yield. `extract_range=500` is an exporter fallback, not declared in these BAR mex source files.

Authorization budgets are permissions, not native stores or guaranteed income. Keep metal/energy limits, cumulative project spend, generated income, overflow, upkeep, losses and remaining authorization distinct. Whole-side generation cannot prove an individual mex's first income once commander/other generators exist. `outpost_outcome.rs` is accounting, not a native evidence producer.

## Native gaps rechecked against current source

| Issue | Current evidence and consequence | Smallest bounded remedy/gate |
| --- | --- | --- |
| ACH has no construction bridge | `crates/ach-core/src/contracts.rs:493` and `ach-minibar/src/commands.rs:30-128` emit movement/fire/queue/cancel only. `UnitProfile` carries cost/power/menu but no footprint/build distance/economy capabilities (`ach-core/src/observation.rs:44`). | Add explicit owned builder Build and project cancel contracts, capability supplement and lifecycle evidence. Keep Assist/Repair optional until a stage actually needs them. |
| Accepted action is not execution ack | `minibar/src/world.rs:2582-2594` discards `issue_build` result; Assist also discards `assist` errors. `commands.rs::feedback` reports action-decision acceptance only. | Retain correlated action/proposal -> `ProjectOrdered` -> placed frame -> completion/activation. Missing ack becomes bounded unknown, never success or an automatic second Build. Native result-bearing execution would provide a stronger contract. |
| Unplaced cancellation remains inaccessible | `world.rs:2634-2650`: Orders removes builder task; Project resolves only through a nanoframe entity. `cancel_project(ProjectId)` exists at 1343, but has no strategy project-id operation or cancellation event. | For full pre-placement cancellation, native owned project-id cancel plus terminal receipt is required. A bounded adapter may stop orders and report abandoned/unresolved project, but must not claim native cancellation. Cancellation retains sunk spend, no refund. |
| Late site rejection still waits forever | `world.rs:3099-3107,3141-3158` leaves WaitingForSite and emits repeated `PlacementRejected` every step. | Job deadline and deduplicated blocker reporting immediately; native terminal failure/explicit cancel for clean lifecycle. |
| Hidden occupancy disclosure | `world.rs:1119` preview uses authoritative occupancy; strategy placement check at 5151-5182 also does. ACH `redacted_rejection` only rewrites InvalidTarget/TargetNotObserved. Even generic valid/rejected bits can reveal hidden occupancy. | Actor candidates use public terrain plus own/legally observed occupancy. Native validation remains authoritative, but unknown-site failures get coarse non-disclosing feedback; paired hidden-occupancy tests must cover preview and validity bits, not only strings. |
| Builder path fallback needs qualification | `world.rs:2941-2977` routes using authoritative occupancy; Unreachable/empty routes fall back to direct destination. `advance_builders` then directly moves along waypoints (`3070-3139`). | Do not promise blocked-constructor behavior based on ordinary combat routing. Qualify/fix native builder unreachable handling and collision/path legality before obstacle curriculum; first bounded smoke can explicitly use proven open terrain. Actor-visible routing also must not reveal hidden occupancy. |
| Events are ephemeral | `world.rs:2416` clears events each step; Ordered/Placed/Completed/Activated are at 348-366. ACH existing `supply_feedback` retains destruction events but replaces command/production state (`ach-minibar/src/lib.rs:106-119`). | Capture owned construction events every physical tick before clearing, retain until consumed/finalized, deduplicate by stable project identity. Add legal per-asset progress/spend/productivity evidence. |
| Team production is inactive | `ach-core/src/team/runtime.rs:354` passes empty production feedback to platoon workers; the Quartermaster field alone does not schedule opening economy. | Opening coordinator explicitly owns builder/factory jobs, shared ledger and produced-unit handoff; enable production evidence intentionally. Preserve supplied-force behavior for old scenarios. |

Native Build, Assist and Repair are real strategy variants (`minibar/src/strategy.rs:398-433`). Assist targets a placed friendly frame (`world.rs:1279-1302`); Repair inserts a target order at 2605 and is processed after construction. Their existence does not mean ACH can issue or observe them. Repair/assist failure and cost accounting require their own finite gates before being claimed; neither is necessary to prove the initial single-builder opening.

## Minimum implementation boundaries and qualification gates

No sibling fix is needed merely to write/review pure ACH state/evidence contracts. Honest **native qualification** needs either the native cancellation/ack/path improvements above or explicit restricted-fixture limits. Avoid wrappers that call private/authoritative project state to silently bypass the normal command/evidence contract.

1. New opening input preparation: bounded source-derived catalog with commander, mex, solar, lab, constructor, one combat bot and LLT; explicit stock/storage/base income, extraction units/range, source hashes, menu closure and unsupported-mechanic declarations. Parse the actual Lua menu forms. New map inputs preserve snapping, footprint/yard exit clearance, source node order and open builder routes; coarse replay terrain does not prove exact BAR placement.
2. Core deltas: `contracts.rs`, `observation.rs`, a bounded construction job/controller using the existing ledger/roster, and opening stage orchestration. Track accepted/unknown/ordered/travelling/placed/progressing/stalled/activated/productive/cancelled/lost separately. Lease builders separately from combat ownership; reserve authorization before command; hand released combat units to a named platoon once.
3. Adapter deltas: `ach-minibar/src/{commands,observation,lib,runner}.rs` plus team equivalents. Translate Build/cancel, carry owned capabilities, capture physical-tick events, correlate project/frame/activation, sample spend and actual per-extractor production without leaking enemy state, finalize at horizon. Existing factory queue translation/Quartermaster can be reused but needs the newly completed factory and production feedback.
4. Gates, in order: source/menu/cost export checks; pure state-machine/ledger rejection and missing/duplicate ack checks; finite native commander-only no-build control; mex+solar completion and measured income/upkeep; lab placement/activation/constructor release; combat release and ownership; LLT construction and actual legal firing; cancellations before/after placement, stall recovery, builder/frame loss, hidden occupancy, delayed polling/final tick; then blocked terrain after routing qualification. Compare paired no-build controls without erasing passive commander generation.
5. Only then add the MRPC branch and multiple builders/assist/repair. Demonstrate affordability and completion under that branch's actual income and 9,000-tick horizon. Legion cluster behavior needs an explicit native mechanic or honest exclusion. These gates are capability qualification, not permission to start or alter training.

## Audit receipt

Evidence consists of current source reads plus read-only Python JSON/source inspection and arithmetic. No tests or native behavior were executed. Rechecked the live task/board instructions immediately before creating this report; no shared board or sibling file was changed. Memory was used only for the board rule to keep detailed findings in a task report and preserve concurrent assignments (`MEMORY.md:1-3,17-22`), not for capability claims.
