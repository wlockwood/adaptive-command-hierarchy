# ACH five-minute commander opening

Status: approved by the user on 2026-10-26; implementation in progress. User selected **commander-start opening, built in stages**. Source audit: [ACH-1106](../agent-board/completed/ACH-1106-report.md). Coordination: [ACH-1104](../agent-board/completed/ACH-1104-five-minute-opening.md); independent fitness/placement review assigned to Claude under [ACH-1105](../agent-board/completed/ACH-1105-opening-fitness-defense-review.md).

## Purpose and delivery

Make the first 300 simulated seconds of a land game useful for development and eventual training: start with a commander, build a working economy, produce builders and fighting units, expand, protect valuable assets and contest the opponent. At 30 native ticks/second the full horizon is 9,000 ticks. This extends the working multiple-platoon host; it does not replace platoon training with a disconnected economy toy.

The delivered milestone is a runnable, deterministic opening baseline on both sides, construction/economy evidence, produced-unit assignment to persistent platoons, a finite qualification suite and review replays. Economy and Operations initially use explicit policies. Existing qualified combat policies remain frozen. Learning new opening decisions and running a complete-controller league follow qualification; this design does not claim that existing PPO can train every brain.

## Approaches and scope decisions

The user chose a commander start built in stages over an outpost-only first milestone. The narrower outpost approach would prove extraction sooner but defer factory production and normal opening constraints. Implementing an unrestricted opening league immediately would conceal missing construction and accounting behind noisy match outcomes. The selected approach proves each prerequisite while retaining one integrated commander-start destination.

The following are implementation recommendations, rather than additional choices already made by the user:

- Begin with Armada versus Armada on land. Add Cortex after the same catalog/build/economy gates pass. Legion follows correct implicit Lua menu export and qualification of its gadget-dependent weapons. No fabricated cross-faction equivalence.
- Begin with mexes, solar, a bot lab, constructors, an actual mixed bot roster, LLTs and radar. Candidate mobile types include `armflea`, `armpw`, `armwar`, `armrock`, and `armart`, subject to source/menu/mechanic checks. Solar makes initial energy supply reproducible; wind and reclaim are separate extensions.
- Include the `armguard` plasma branch after constructor production and cash flow work. It is an optional investment, not a required five-minute completion. The commander cannot build it directly; its 1,250 metal / 12,500 energy cost and nominal 241.25 constructor-seconds make it expensive.
- No air, water, T2, resurrection, reclaim economy, repair or assisting builders in the initial acceptance target. Unsupported commander special weapons must be declared; contested cases cannot be presented as BAR-equivalent until relevant combat mechanics pass.

## Verified starting point

MiniBAR supports building placement, construction progress, activation, factory production and resource allocation. ACH currently bridges production but has no builder Build command or construction lifecycle feedback. Its Quartermaster and budget ledger are useful foundations, not an opening executor. The existing pure `outpost_outcome` module validates one builder/mex record; it neither creates native evidence nor controls construction.

The current terrain catalog has no commanders and starts with one million metal and energy. Create a new opening catalog and scenarios; preserve frozen combat fixtures and the running campaign. The inspection unit database is not native catalog JSON. Export from actual BAR source, retaining source commit/file hashes, build-menu closure, footprint, movement, weapons, costs and economic facts. Both implicit and explicit Lua array forms must work.

Native issues to address before relying on construction:

1. Build execution discards the `issue_build` result after action validation. Acceptance alone cannot establish that a project exists.
2. Unplaced projects cannot be canceled through the current strategy entity-targeted operation. Canceling builder orders merely detaches the builder.
3. Late placement failure retries indefinitely. Builder routing can fall back to direct travel after an unreachable route.
4. Placement preview and action validity use authoritative occupancy. Exposing those as an actor candidate oracle leaks hidden obstacles.
5. Construction events are cleared each physical step; decision-rate polling can miss them.

These are bounded native/adapter protocol work, not reasons to simulate success in ACH. Keep reproducible native changes/patch receipts in this repository; applying necessary sibling MiniBAR edits follows workspace permissions. A locally blocked sibling write must be reported explicitly rather than bypassed with privileged adapter calls.

## Starting resources, map and fidelity

Use the source's default unmodified, single-player-per-side start: **1,000 metal and 1,000 energy**, no bonuses/reworks, one commander, no supplied army or prebuilt base. BAR's resource gadget resets total starting storage to **1,000 each** after commander creation. MiniBAR adds commander storage to base storage, so explicitly configure/qualify the starting total instead of accepting a default 1,500. Record any later storage-loss differences as approximation limits. Source: `../Beyond-All-Reason/modoptions.lua` and `LuaRules/Gadgets/game_team_resources.lua`.

The commander produces 2 metal/s and 30 energy/s. Solar contributes 20 energy/s; mex upkeep is 3 energy/s. Native source-derived upkeep, storage and construction rates remain authoritative. Starting stock, generation, spend, overflow, refunds and loss are distinct quantities. The no-build control has nonzero income.

Maps carry public height, slope/movement restrictions, metal fields/nodes and immutable geometry. Begin with open builder routes, then add qualified rough terrain, choke and expansion-cluster layouts. Node units must be explicit: native extraction here is `0.001 * metal_yield_at`; a desired 2 metal/s node needs the corresponding 2,000 field value in that contract. Verify actual production instead of inferring it from the authoring label. Preserve node order because native reservation and income selection differ. The exporter fallback extraction radius of 500 is an approximation requiring a recorded fixture contract, not a verified BAR constant.

Actor policies receive public terrain/resources and their own legal observations. No enemy stock, hidden project, hidden occupancy or referee route information enters decisions. Reporting may use referee outcomes in a separate channel. Mirrored starts use matched usable resource yield and traversable approach opportunities; whole layouts, not merely random seeds, are held out.

## Ownership and control

Keep a single authoritative team roster, proposal stream and shared economy account.

| Part | Opening responsibility |
| --- | --- |
| Strategy | Set bounded expansion, production and defense priorities; issue investment authorizations. |
| Economy policy | Propose jobs from legal resource, capacity, demand and site information; forecast shortages. |
| Operations | Maintain simultaneous scouting, attack and exact-asset defense objectives; request capability and prioritize reinforcements. |
| Quartermaster | Own builders/factories, lease each to at most one active job, reserve permissions, issue build/production commands and track receipts. |
| Platoons/units | Execute their assigned mobile combat missions using the existing tactical and unit policies. |

Noncombat ownership remains Quartermaster `ControllerId(3)`. Builders, including the armed commander, do not become combat platoon members automatically. Quartermaster may move its own builders for construction and safety. Commander weapon automation/safety and static-defense fire remain explicit owned behavior. Armed structures and commanders count in defensive capability even though their roster role is not Combat.

Production release registers the new entity once. Combat units enter reserve and use the existing epoch change/order-reset/arrival handoff before a platoon commands them; constructors and factories remain Quartermaster-owned. Destroyed builders lose leases; replacement jobs cannot inherit an old entity or proposal identity.

Extend the team host to create/update/retire persistent mission contexts when assets or threats appear, with stable objective IDs and bounded active-context counts. Do not require a fake pre-existing mex to configure a Defend objective. Asset loss and mission revision are explicit. Existing supplied-force mode stays available with unchanged behavior. An opening does not terminate merely because its current set of platoon missions is terminal.

## Construction and evidence contract

Add versioned builder Build and owned-project Cancel commands. Add opening-only capability/economy supplements rather than silently changing learned platoon input dimensions. Required public facts include build menu, distance/power, snapped footprint/facing constraints, generation/upkeep/storage and extraction contract. Own economy includes native stocks, observed rates, projects and actual spending.

Each job has stable team/job/project/frame IDs, builder lease epoch, proposed site/definition, authorization, reservation, deadlines, cumulative spend and terminal evidence. States distinguish proposed, authorized, dispatched, execution acknowledged, traveling, placed, progressing, stalled, completed, activated/productive, canceled, lost and unresolved. Completion does not imply income or useful defense.

The native bridge must correlate the submitted command with result-bearing project creation or execution rejection, support cancellation by owned project ID before placement, and provide confirmed terminal removal. A missing receipt becomes bounded unresolved state; it cannot trigger a duplicate project. Repeated blockers are deduplicated. Job/site deadlines cause explicit cancellation/replanning, never eternal WaitingForSite. An unreachable builder route must remain stationary or replan through legal routes rather than directly crossing terrain.

Capture owned lifecycle events every physical tick before clearing and buffer them across decision intervals. Record actual cumulative project spend, activation, loss and per-extractor production/uptime; team income alone cannot attribute first income to a mex. Finalize outstanding records at the horizon without turning unknown into success. Reuse the outpost evidence validator for its supported slice; add a separate versioned opening aggregate for multiple jobs and assets.

Actor site generation uses public terrain plus owned/observed occupancy. Native placement remains final authority. Unknown-site failures must not reveal hidden blocker identity, location or a predictive validity mask. A failed attempted order may still have a visible operational consequence; tests require identical pre-attempt actor inputs/candidates under paired hidden worlds, with no free preview probing. Document unavoidable information from attempted movement/building separately.

## Budget and cash flow

Metal and energy remain separate. The existing ledger reserves lifetime **authorization**, not native cash; do not reinterpret a large permission limit as resources in the bank. Give the opening strategy an explicit finite investment cap in the scenario manifest and account all simultaneous jobs against it. Cap selection is a policy parameter, not a source unit property.

Scheduling additionally uses a shared cash-flow forecast from actual stocks, generation, upkeep and remaining work. Full project cost need not fit storage at once: native construction streams resource use. Forecast income is marked forecast, never credited as generated resources or a refund. Use native priorities to resolve shortages; record stalls and forecast errors. The deterministic baseline pauses new discretionary commitments when projected upkeep/essential construction is underfunded, retains already progressing jobs and adds generation when feasible. It must not deadlock waiting to bank an energy cost above storage capacity.

Reservations retain sunk spend. Release unspent authorization only after confirmed cancellation/terminal reconciliation. Builder death can leave a valuable frame; detachment is not deletion. No repeated cancellation refunds, per-controller duplicate bank, double counting of observed income, or recycling of full project cost as new wealth. Native allocation enforces actual cash; authorization and forecasts only constrain policy.

## Placement and investment policy

Start with deterministic candidate generation and logged reasons, leaving later learning a bounded choice among legal alternatives. Compare expansion mexes, energy, production, mobile reinforcements and defenses under the same budget and builder time.

Candidate sites preserve building footprints, factory exits, builder access, movement-class routes and space for defending formations. A nearby metal cluster may need zero, one or two LLTs; a threatened choke may justify a concentrated battery. Evaluate additional coverage of economically important assets and plausible enemy avenues, redundancy, upkeep, travel/exposure and foregone economy/mobile force. Do not reward overlapping towers simply for existing, or force every cluster into the same template.

Defense evaluation uses native weapon reach, arcs/facing, target classes, LOS, terrain obstruction and actual firing opportunities. Prefer elevated plasma positions when their real range/shot geometry and access improve coverage. High elevation alone earns no fitness bonus. Artillery requires a firing test against relevant approaches; a hill with blocked shots, unreachable construction access or no protected value is a poor site. Keep fast defensive patrols and ranged facing behavior from existing platoon work.

## Measurement and eventual learning

Record at 60-second checkpoints and at the 300-second horizon:

| Metric | Definition/use |
| --- | --- |
| Metal output | Integral of native generated metal, split commander/extractors/other; initial stock, refunds and transfers excluded. Report gross and overflow/useful retained amounts. |
| Metal rate | Actual production over the trailing 30 seconds and productive extractor count/uptime; diagnostic of future capacity, not an independently double-counted income reward. |
| Energy health | Generation, upkeep, overflow, unmet demand and stalled work/time; no fixed metal-energy exchange rate. |
| Army | Completed, surviving mobile combat roster by role, source cost and health, plus losses and actual inflicted trades. Source-cost sum is a proxy, not proof of combat power. |
| Defense | Assets/income retained under real pressure, interception/damage/trades, time-to-response and coverage diagnostics; static cost alone is not defensive strength. |
| Execution | First income, factory/constructor/combat release times, idle builders, travel, failed jobs, unresolved receipts, blocked exits and illegal ownership events. |

Keep commander, factory and builder losses explicit. Finite economic qualification episodes run to the registered horizon; early mission completion does not shorten the measurement window. Commander loss is a recorded catastrophic event, not silently treated as a universal BAR victory rule. Later match game-end rules must be explicit and report terminal time plus censored checkpoints. Equal-outcome efficiency can favor earlier useful income/releases and less idle/stalled time; do not reward ending a losing economic episode early.

Initially publish a score vector and paired comparisons, not uncalibrated scalar reward weights. Validate useful tradeoffs with no-build, no-defense, local-LLT and choke-battery controls under identical starts/pressure. Include economy-only greed and fortress opponents so neither resource hoarding nor expensive inactivity passes as strength. Failure families remain on record.

Future learning adds a versioned economy action interface and finite pilot only after this baseline passes. Future league entrants freeze the complete controller manifest: economy, Operations, Quartermaster, platoon/unit weights, catalog, map contract, native build and observation/reward versions. Both sides are active. Evaluate paired side swaps and held-out opponent versions/layouts. Pre-register stage-conditioned measurements as situations arise; do not select successful snapshots after observing outcomes. No claim of emergent competitive evaluation from a placement heuristic's own score.

## Stages and acceptance

| Stage | Deliverable | Required gate |
| --- | --- | --- |
| A: protocol smoke | New source-derived Armada opening fixture, owned Build/cancel bridge, lifecycle and economy recorder. | Commander-only control; completed mex and solar; attributable first income; truthful failure/cancel/loss/unknown handling. Open terrain only until native builder routing passes. |
| B: opening chain | Commander builds economy and lab; lab produces constructor and mixed combat units; constructor expands/builds LLT. | Finite cash flow, real menu closure/production, each released unit assigned once, static defense actually fires under legal contact, no deadlock above storage-sized costs. |
| C: contested opening | Both complete deterministic controllers operate economy and multiple simultaneous objectives over 9,000 ticks. | Defense/attack traffic, dynamic asset missions, retained formation/routes, exact-asset outcomes, no observer leaks; compact records and a few full replays. |
| D: terrain and comparative baseline | Expansion-cluster versus choke investment cases, affordable optional plasma branch, mirrored/held-out layouts. | Useful defense demonstrated by real attacks and placement ablations; correct terrain/build accessibility and cannon mechanics. Ready for a separately bounded opening-learning pilot. |

After approval, write the implementation plan and implement A first, proceeding through gates without presenting later stages as already available. Unit/contract tests cover duplicate/missing/late receipts, ledger reconciliation, menu/profile export and legal knowledge boundaries. Native tests establish mechanics unit tests cannot prove.

Register **at most 48 new native episode calls** for this first implementation qualification: A up to 16, B up to 8, C up to 16, D up to 8. Counts include failures and repeats; a short aborted call still counts. Each call's expected checks, inputs and horizon are recorded before execution. No outcome-driven expansion, borrowed historical budgets or training hidden inside tests. Allocation can move to an earlier failing stage without increasing the total; report any later stage left unqualified. At most six full captures; compact accounting for the rest. Four complete 9,000-tick matches are a minimum C gate, with both side orientations represented. Broader training/generalization requires a later explicit campaign manifest.

Replays show construction frames/progress, builder destination/job, factory queues and released-unit platoons, own resource timelines and shortages, metal production, exact protected assets and per-objective results. Actor and referee views stay distinct. Preserve existing damage/firing blips and terrain overlays.

## Work boundaries and delegated review

Root owns shared contracts, native bridge integration and verification. Independent tasks can cover catalog/export provenance, pure accounting/state-machine checks, replay presentation, candidate placement and fitness audits after interfaces are frozen. Claude's ACH-1105 review remains useful and may refine metrics before Stage C; it does not authorize shared-source edits.

Protect the current frozen training process, inputs, binaries, logs and all historical failure artifacts. Do not rebuild its executable in place. Reuse the established `runs/ach-809/target` cache with current source mtimes; keep native patches, qualified executable hashes and commands in the result receipt. Do not create another large build cache or launch long training as part of design approval.

Remaining builder choices: file/module decomposition, exact candidate discretization and scheduling cadence, finite policy caps/thresholds recorded before outcomes, and precise test ordering within the registered budget. No choice may weaken lifecycle evidence, ownership, legal observations or the staged acceptance gates.
