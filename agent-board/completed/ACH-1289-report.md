# ACH-1289 report: implemented hierarchy versus the original architecture

Author: Claude board_1289. Date: 2026-11-13. Read-only study: no Cargo, no native
or World run, no training or optimizer, no source edits. Every claim below was
read from source, tests or board/design text; nothing was executed. Where I did
not open something, it is listed under "Unknowns" and not asserted.

Citation form is `path:line` relative to the repository root
(`d:\code\BAR\adaptive-command-hierarchy`). `HB` = `design-docs/Hierarchical-Brains-v2.md`,
`TW` = `design-docs/AI-Training-Workflow-v2.md`, `OP` =
`design-docs/ACH-Five-Minute-Opening-Plan.md`, `UL` =
`design-docs/ACH-Upper-Layers-Architecture-Review.md`, `SOR` =
`design-docs/ACH-Strategic-Opening-Results.md`.

## 1. Bottom line

1. The repository does not implement the original six-tier hierarchy as one
   system. It implements two stacks. (a) A single-platoon `HierarchyBot` whose
   Strategy, Operations and Quartermaster are small stubs. (b) A team/opening
   stack: `TeamRuntime` plus `OpeningOperations` plus `OpeningHost`, with an
   opt-in scripted Strategy (`StrategicController`) over one lifetime ledger.
   Stack (b) is where all real upper-layer behavior lives.
2. Platoon, Squad and Unit execution are mature, deterministic and tested.
   Learning exists only at three narrow seams: the 4-way platoon plan selector,
   the learned route/terrain head, and the 4-class opening investment head. There
   is no learned Strategy, Operations or Quartermaster, and no upper-layer
   trace schema fit for training one.
3. The opt-in scripted Strategy over Operations and Quartermaster is delivered
   as source and was exercised natively once (ACH-1226). SOR itself says the
   native result is engineering evidence only and that useful simultaneous
   Defend+Raid concurrency was not demonstrated (`design-docs/ACH-Strategic-Opening-Results.md:36-40`).
4. Recommended next milestone (section 7): a bounded, source-only, scripted
   two-front arbitration scenario that integrates existing pieces on a timeline
   with a resource shock, partial observation and three competing Strategy
   versions, and tests the criterion the native run missed (both objectives
   physically supported at once). Native work is a later, separately registered
   gate. It adds no network, optimizer or training, and claims nothing about full
   BAR.
5. This report does not release ACH-1240, ACH-1241 or ACH-1103. Section 6
   states what each still waits for and why S1 neither supplies nor substitutes
   for it.

## 2. Vocabulary used in the maps

| Label | Meaning here |
| --- | --- |
| DTO | Typed contract or record only; no decision logic. |
| PURE | Simulator-free function/service with source tests; no World. |
| WIRED | Called from a live runtime or Host path. Default state noted (default-off means a flag or `Option` must enable it). |
| SCRIPTED | Deterministic rule baseline. |
| LEARNED | A trained or loadable model that selects an action. |
| NATIVE-Q | Evidence from native MiniBAR episodes. I cite it from board/results text and did not re-verify it. |

## 3. Layer-by-layer map

### 3.1 Summary matrix

| Tier / service | DTO | PURE | WIRED | SCRIPTED | LEARNED | NATIVE-Q |
| --- | --- | --- | --- | --- | --- | --- |
| Strategy | yes | yes (new) | opt-in, opening only | yes, 4 postures | none | engineering only, no advantage shown |
| Operations | yes | partial | yes (opening, team) | yes, fixed heuristics | none | opening C qualified locally; Operations learning not qualified |
| Quartermaster | partial | advisory services | executor is OpeningHost | yes | investment-class head only | A-C qualified locally, D unmet; ACH-1240/1241 open |
| Platoon | yes | yes | yes | yes (4 plans) | 4-way plan selector exists | training campaign per SOR (not verified by me) |
| Squad | yes | yes | yes | yes (5 modes) | none | not separately re-checked |
| Unit execution | not inspected | not inspected | not inspected | not inspected | none | not inspected |
| Sensors / world model | yes | partial | yes | n/a | none | paired-hidden-world source tests only |
| Feedback protocol | partial | yes | partial | yes | none | partial |
| Resource authority | yes | yes | yes | n/a | none | opening A-C |
| Ownership | yes | yes | yes | n/a | none | opening A-C |

### 3.2 Strategy

| Aspect | Evidence |
| --- | --- |
| Original role | Global priorities, doctrine, resource envelopes, approve/deny major requisitions; terminal layer (`HB:111`, `HB:246-250`, `HB:589-605`). Scripted macro first, learning last (M7, `HB:663-667`; `TW:278-290`). |
| Legacy stub (DTO + WIRED) | `StrategyController::update` copies `config.doctrine` and returns a fixed `AuthorizationId(1)` (`crates/ach-core/src/brains/strategy.rs:9-18`). `HierarchyBot` calls it only when no team `binding` exists, grants the authorization on the first step, and otherwise uses the result only as event text (`crates/ach-core/src/runtime/step.rs:152-165`). No operational consumer. |
| Opt-in scripted Strategy (PURE) | `StrategicController` (`crates/ach-core/src/strategic_opening.rs:238`): `decide` (:411), `check_admission` (:650), `admit` (:692), `reconcile_charge` (:723), caps derived once per decision epoch from uncommitted authority (:554-578), four postures with a fixed priority/demand-multiplier table (:561-566), posture rule `select_posture` (:793-838). Inputs are `StrategicInput` (:119-136); output `StrategicIntent` (:153-164). Fails closed on unknown accounting/feedback (:454-495). |
| WIRED | Per-side opt-in `macro_strategy_per_side` (`crates/ach-minibar/src/opening/runner.rs:253-254`, resolver :281-286). `refresh_strategic_inner` (`crates/ach-minibar/src/opening/strategic_runner.rs:297`) reconciles real ledger charges (:336-367), pulls Operations shortfalls (:369-373), builds a nominal streaming-energy forecast (:375-448), calls `decide` (:541-557) and pushes the intent to Operations only after the mandatory bootstrap latch (:573-579). Every new job crosses `strategic_job_allowed` (:582-623) and `record_strategic_dispatch` (:624-667). |
| Honest limits of the inputs | Two scalar shortfalls (defense, raid), a `visible_opportunity` bool, an `urgent_defense` bool and an anonymous-contact count (`strategic_opening.rs:131-135`). "Urgent" is "an armed, identified current contact within 400 + position error of `home`" (`strategic_runner.rs:455-464`). No enemy-strategy belief, sector control, regional intents, tech posture or requisition approve/deny with a reason beyond `AdmissionReason` (`strategic_opening.rs:204-215`). |
| SCRIPTED | Yes, as above. Two assignments `EconomyFirst` and `MilitaryFirst` (`strategic_opening.rs:9-12`). |
| LEARNED | None. |
| Source tests | `crates/ach-core/tests/strategic_opening.rs`: assignments change caps and admissions (:39), persisted round caps conserve authority (:61), cancellation frees only actual release (:98), feedback/dwell/interrupts (:119), missing feedback fails closed (:148), anonymous contacts create no pressure and hidden world is absent (:220), record truncation never changes control (:231). Host level: `strategic_runner.rs:939` (two assignments change real build and authored factory admission). |
| NATIVE-Q | ACH-1226, six episodes, five completed, one preserved failed control (`SOR:25-36`). SOR: "These are engineering results, not evidence of better strategy" (:36). |

### 3.3 Operations

| Aspect | Evidence |
| --- | --- |
| Original role | Where to fight, which force, reserves, capability and recon requests, revise on subordinate reports (`HB:553-569`; `TW:246-258`). Mission vocabulary was `CAPTURE/HOLD/DELAY/RAID/DEFEND/RECON/ESCORT/INTERDICT/DESTROY/INFILTRATE/WITHDRAW/SUPPORT` (`HB:160-163`). |
| DTO | `MissionKind` has only `Hold, Withdraw, Delay, Defend, Raid` (`crates/ach-core/src/contracts.rs:134-140`). `MissionOrder` (:263-285) carries intent, authority/constraints, deadline, priority and success condition. Recon is not a mission kind; it is a `ScoutJob` attached to a platoon's settings (`crates/ach-minibar/src/opening/operations.rs:291-330`). |
| Legacy stub (PURE, WIRED) | `OperationsController::order` creates one configured mission, then revises an `AtRisk` Hold into authorized Delay or Withdraw (`crates/ach-core/src/brains/operations.rs:5-74`). Wired on cadence in `HierarchyBot` when there is no binding (`runtime/step.rs:181-234`). Proven end to end at single-platoon scale by `crates/ach-core/tests/hierarchy.rs:28` (parent revises or authorizes delay) and :125 (stale squad cannot reclaim a transferred unit). |
| Team reserve allocator (PURE) | `allocate_reserves`: priority, then issue time, ETA, unit id; each unit allocated once; no partial result on error (`crates/ach-core/src/team/operations.rs:57-106`). Tests: `crates/ach-core/tests/team_operations.rs` (permutation invariance :152, single allocation :178, contested unit by priority :106). WIRED through `TeamRuntime::allocate` (`crates/ach-core/src/team/runtime.rs:585-697`) using `qualify_opening_reserves` when in opening mode (:591-598). |
| Opening Operations (WIRED, SCRIPTED) | `OpeningOperations::update` (`opening/operations.rs:121`) creates one Defend context per owned economic asset (:157-206), at most one Raid against a legally identified current contact ranked factory, then extractor, then other (:207-252, ranking :390-408), assigns scouts with an evasive recon job (:255-331), applies strategic allocation (:332-343). Caps of 32 missions (:175, :209). Order inside a Host poll: team step, Operations update, site security, then Strategy refresh (`runner.rs:1139-1157`). |
| Strategy-to-Operations seam (WIRED) | `set_strategic_intent` validates epoch/revision and rejects stale, conflicting or expired intents (`opening/strategic_operations.rs:65-95`). `reapply_strategic_allocation` changes only allocation priority and desired source value through `update_opening_allocation` (`strategic_operations.rs:139-184`; `crates/ach-core/src/team/opening.rs:62-93`), leaving mission key, membership and epochs untouched. Tests: `crates/ach-minibar/tests/opening_strategic_operations.rs:187` (intents change real reserve allocation between simultaneous contexts), :215 (keys, owners, epochs preserved), :371 (live construction guard keeps members), :424 (terminal context stays terminal). |
| Operations-to-Strategy feedback | `strategic_shortfalls` (`strategic_operations.rs:97-137`): known-zero only when the objective set is complete; unknown profiles propagate `None`. `supply_demand_views` (:5-58) feeds the capability advisor. Tests :255, :277, :321. |
| Not present | Candidate objective set and ranking (ACH-1290 READY), plan continuity/hysteresis policy (ACH-1291 READY), terrain-opportunity selection at the Operations level (the only terrain use in `opening/operations.rs` is a navigation setting for child platoons, :476), multi-sector graph, ETA-aware reinforcement choice in the opening, capability requests with recon/spec-ops alternatives. |
| LEARNED | None for Operations. |
| NATIVE-Q | Five-minute opening Stage C (contested multi-platoon opening) "qualified locally" (`OP:127`). Reserve-delivery supplied-force Operations is separate, default-off, refused for opening teams (`crates/ach-core/src/team/config.rs:11-12`), and its parent ACH-1103 is BLOCKED. |

### 3.4 Quartermaster

The original treats Quartermaster as a peer of Operations below Strategy, with
requests/ETAs and an arbitration path (`HB:105`, `HB:246-250`, `HB:571-587`).
The implementation splits this into four pieces that are not the same thing:

| Piece | Class | Evidence |
| --- | --- | --- |
| Legacy `QuartermasterController` | DTO + PURE + WIRED (single-platoon only) | One active `SupplyJob` with reservation, queue/cancel feedback, transit and handoff (`crates/ach-core/src/brains/quartermaster.rs:63-152`, `update` :252). Driven by `HierarchyBot` only when no team binding exists (`runtime/step.rs:252-265`). Tests: `crates/ach-core/tests/production_planner.rs`. |
| Opening Quartermaster = `OpeningHost` | WIRED, SCRIPTED executor | Builds and queues through `OpeningBridge`/`PendingActions`, team roster authorization and one lifetime `BudgetLedger` (`opening/runner.rs:1103-1172`). Commands are issued as QM-owned proposals (`ControllerId(3)`, `crates/ach-core/src/team/opening.rs:386-408`). Continues the authored factory sequence with a fixed recipe (`OP:83-91`; `UL:31`). |
| Capability supply advisor | PURE, advisory, default-off | "Advisory only. No commands, job IDs, reservations, spending, delivery credit or factory scheduler" (`crates/ach-core/src/capability_supply.rs:1-2`). Hard limits: 16 requests, 32 producers, 128 products, 256 offers, composition of at most 4 (:12-16). Capability vocabulary is four values (:21-26). Wired by the `feasible_supply` flag (`strategic_opening.rs:21-23`; `opening/capability_runner.rs:466-475`). |
| Whole-job cap allocation | PURE, advisory, default-off | "No grant, command, cash or completion credit" (`crates/ach-core/src/whole_job_allocation.rs:1-2`); bounded quote counts (:10-14). Flag `whole_job_allocation` (`strategic_opening.rs:32`). This is the ACH-1241 mechanism. |

Streaming resources: the ledger reserves a product's full cost against one
lifetime authorization (`crates/ach-core/src/budget.rs:137`, `used` :212) while
a separate cash gate checks streaming demand against stocks, income and
upkeep (`crates/ach-core/src/opening_policy.rs:20`, `CashFlow` :48; tests
`crates/ach-core/tests/opening_cash_flow.rs:13` start above storage-sized
cost, :22 metal and energy cannot pay for each other, :81 forecasts do not
credit projected income). Strategy's caps are permissions on top of both; they
do not replace either (`SOR:9`).

LEARNED: the only learned QM-adjacent model is the investment head with actions
`defer/mex/power/llt` and 51 inputs (`crates/ach-core/src/opening_investment.rs:15-26`),
trained by a pure PPO kernel (`crates/ach-train/src/opening_ppo.rs:1-8`). It
chooses the class of the next commitment only; site, builder and safety stay
with the Host (`opening_investment.rs:1-9`). It is not a scheduler, composition
planner or build-power allocator.

NATIVE-Q: opening Stages A-C qualified; Stage D defense-comparison gate unmet;
no policy promoted (`OP:125-132`). ACH-1240/1241 evidence is negative or
partial (section 6).

### 3.5 Platoons, squads, units

| Tier | Evidence |
| --- | --- |
| Platoon (SCRIPTED, LEARNED selector exists) | Complete-plan planner `Direct/Screen/Pincer/Regroup` with lifecycle override and 60-tick dwell, live contacts only (`crates/ach-core/src/brains/platoon_plan.rs:1-60`). Policy enum includes `Learned` (`crates/ach-core/src/runtime.rs:79-88`); the learned selector has 4 actions and feature schemas v1-v3 (`crates/ach-core/src/platoon_policy.rs:100-102`, :142). Reports built in `crates/ach-core/src/brains/platoon.rs:21`. |
| Squad (SCRIPTED) | Five fixed formation modes under `FormationExecutor`; selector is `Heuristic`, `Tactical` or a fixed mode, with no learned variant (`runtime.rs:46-55`; `crates/ach-core/src/brains/squad.rs:2-27`, `scripted_mode` :53). `SquadReport` separates requested, accepted and executing mode (`contracts.rs:500-509`), which is what `TW:35-36` asks for. This matches the "learn selection last" stance (`HB:533`). |
| Unit execution | `crates/ach-core/src/brains/unit.rs` exists (352 lines). I did not read it. |
| NATIVE-Q | SOR:60-62 describes a separate overnight campaign training the platoon actor. I did not check whether it is still running or its outcome. |

### 3.6 Sensors and the shared world model

| Aspect | Evidence |
| --- | --- |
| Legal projection (DTO) | `ActorSnapshot` is a per-tick, side-scoped projection: own units, contacts, profiles, optional terrain and static blockers; absence means unknown (`crates/ach-core/src/observation.rs:193-235`). `Visibility` includes `Ghost` and `Remembered`; `Contact` carries age and position error; only LOS/Radar/Sonar are `current()` (:6-30). |
| Where belief memory lives | The adapter maps native observation entities to contacts, including Ghost/Remembered, age and error (`crates/ach-minibar/src/observation.rs:121-139`). The memory/aging logic is in the sibling `visigoth-simulator` crate (`crates/ach-minibar/Cargo.toml:11`), which I did not read. `ach-core` has no belief registry, threat map or sector-control layer (no match for belief/threat-map/sector-control/contact-registry/contact-memory terms in `crates/ach-core/src`). So HB §5.1's "shared enemy belief registry and spatial maps" is, in this codebase, the native adapter's projection plus per-feature terrain facts. |
| Consumers' honesty rules | Raid target must be an identified current contact (`opening/operations.rs:217-222`, `target_available` :545-553); an anonymous contact never creates a Raid (`opening_strategic_operations.rs:283`, :299); Ghost/Remembered never become targets (`platoon_plan.rs:45-52`). |
| Recon (SCRIPTED, WIRED) | `ScoutController` only acts under an explicit `ScoutJob`; decision ladder escape, bounded peek, orbit, search (`crates/ach-core/src/scouting.rs:1-30`). `OpeningOperations` issues the job over a declared public survey prior, never a live position (`opening/operations.rs:34-38`, :314-322). |
| Tests | Paired hidden worlds against the real `OpeningHost`: legal snapshot identical while the raw observation carries the hidden world, host must not diverge (`crates/ach-minibar/src/opening/paired_hidden_worlds_tests.rs:1-14`). It does not exercise the referee-to-legal projection itself (:14-15). |
| Not present | Persistent upper-layer belief of enemy strategy, expansion or tech; scout information-value metrics (ACH-1298 READY, offline only). |

### 3.7 Feedback protocol (HB section 3)

| Original element | Implementation |
| --- | --- |
| Order five parts | Mostly present in `MissionOrder` (`contracts.rs:263-285`): success, intent, authority (`PermittedDeviation`), constraints, validity. |
| Report five parts | `MissionReport` has status, progress, feasibility, one blocker, a recommended mission kind and terminal reason (`contracts.rs:457-468`). It has no ETA, expected loss, confidence, list of alternatives or capability request, so HB §3.2's "cost and ETA" and "alternatives" are absent from the typed report (`HB:145-153`). |
| Capability request/offer | Core DTOs are minimal (`contracts.rs:705-729`: product, deadline, rally; offer id/revision/expiry). The richer, bounded structure is `capability_supply.rs` (section 3.4). |
| Acks, revisions, closures | `OrderAck` (`contracts.rs:419-431`), `MissionClosure` (:451-456); team closures kept in `opening_mission_closures` (`team/opening.rs:382-384`). Strategy never receives closure reasons: `StrategicInput` has no outcome field (`strategic_opening.rs:119-136`). Terminal contexts simply stop contributing to shortfalls (`strategic_operations.rs:110-116`). |
| Escalation and objection | Single-platoon objection/revision loop is tested (`tests/hierarchy.rs:28`). In the team stack the only upward signals are shortfalls, `reserve_blocked` events with residual value (`team/runtime.rs:692-694`) and admission deferrals. |
| Decision log | `DecisionRecord` (`contracts.rs:669-690`); strategic records are bounded (`max_records` 1..4096, `strategic_opening.rs:61`) and truncation is proven not to change control (`tests/strategic_opening.rs:231`). |

### 3.8 Resource and command ownership

| Mechanism | Evidence |
| --- | --- |
| Single lifetime authorization with conserved category charges | `StrategicController` reconciles charge exactly from the original ledger; unknown keeps the full hold (`strategic_opening.rs:723-`; test `tests/strategic_opening.rs:98`, `:559`). |
| Ownership tokens and epochs | `Roster::transfer`/`authorize` (`crates/ach-core/src/roster.rs:75`, :111); `TeamAssignments`; QM proposals authorized against the roster before emission (`team/opening.rs:406`). |
| Reserve handoff | `transfer_reserve` is the only reserve path, requires the reserve owner, a non-terminal destination and a reset (`team/runtime.rs:142-207`). Tests: `tests/opening_teams.rs:239` (active members cannot be stolen), `tests/authority.rs:3`, `tests/hierarchy.rs:125`. |
| Priority metadata without ownership churn | `update_opening_allocation` (`team/opening.rs:62-93`); `tests/strategic_opening.rs:338`, `opening_strategic_operations.rs:215`. |

## 4. Gap map against the original architecture

"Reuse" names the existing mechanism that must be extended or consumed before
anything new is proposed.

| # | Original requirement | Current state | Reuse before replacing |
| --- | --- | --- | --- |
| G1 | Strategy owns ranked effects and approve/deny of major requisitions (`HB:246-250`, `HB:111`) | Four postures, caps, priorities; admission defer reasons only | `StrategicController`, `AdmissionReason`, config-scoped versions |
| G2 | Operations ranks candidate objectives and keeps plans stable (`HB:553-569`, `TW:246-258`) | Fixed Defend-per-asset plus one Raid; no ranking, no hysteresis | `OpeningOperations`, `allocate_reserves`; ACH-1290 and ACH-1291 pure modules when delivered |
| G3 | Capability requests in effects, QM returns compositions/ETAs, Strategy authorizes (`HB:3.5`, `HB:4.2`) | Advisor offers exist, four capability values, bounded; ETA unmeasured | `capability_supply`, `commitment_policy`, `OpeningHost` executor; ACH-1292/1293 |
| G4 | Reports carry cost, ETA, confidence, alternatives (`HB:145-153`) | `MissionReport` lacks them; shortfall scalars only | `MissionReport`, `strategic_shortfalls`; add only with versioned optional fields |
| G5 | Mission outcome propagates to later strategic decisions (`HB:822-823`, step 9) | Only implicitly through shortfalls; closure reason does not reach Strategy | `opening_mission_closures` |
| G6 | Shared observation-legal world model with confidence and threat maps (`HB:312-351`) | Adapter projection plus terrain facts; no ACH belief layer | `ActorSnapshot`, `Visibility`, paired-hidden-world tests |
| G7 | Build-power, queue priority and composition scheduling (`HB:571-587`) | Executor with fixed recipe; advisory allocators | `OpeningHost`, `builder_work.rs`; ACH-1294 |
| G8 | Operations to Platoon to Squad with supplied forces is "the preferred first full vertical slice" (`HB:655`) | Supplied-force delivery mode is default-off and refused for opening teams (`team/config.rs:11-12`); ACH-1103 BLOCKED | Do not re-derive; treat as separate track |
| G9 | Learned upper layers need matched benchmarks and candidate lists with masks (`TW:324-328`) | None of the upper tiers records candidate lists and masks; training pipeline rejects team scenarios (`crates/ach-train/src/lib.rs:908`) | Existing investment-head schema as the pattern for versioned masks |
| G10 | Module replacement and versioned bundles (`HB:709`, `TW:69-82`) | Strategy version = config serialization; `StrategicOpeningConfig` has no version field (`strategic_opening.rs:16-35`); lower tier settings are code constants (`opening/operations.rs:459-482`) | ACH-1296 planner (REVIEW, not inspected by me); source hash plus config hash in every scenario record |
| G11 | Useful concurrent objectives (acceptance of `UL:62-72`) | Native run missed it (`SOR:38`); later source mechanisms exist but native re-qualification is unknown | `commitment_policy`, executor bypass |

Source mechanisms already present for the two misses recorded in SOR (empty
Raid while all units were leased to Defend contexts; military allowance 113.25
below a 120 product cost, `SOR:38-40`):

* Selective commitment: `commitment_policy.rs` (parent-permitted, new force only),
  test `crates/ach-minibar/src/opening/commitment_policy_tests.rs:183`
  (a new free ground member prefers the Raid without stealing existing primary
  defenders).
* Affordable alternative: `capability_host_tests.rs:512`
  (`real_executor_bypasses_unaffordable_authored_rocket_without_rewriting_it`).

I found no native evidence that either mechanism has since produced physically
supported concurrency. The archived ACH-1227/1228 task pages were not restored,
so that status is unknown.

## 5. Existing mechanisms that constrain any proposal

* Do not add a second scheduler beside `OpeningHost` for the same builders and
  factories (`UL:32`). Strategy emits no unit commands (`strategic_opening.rs:1-2`).
* Do not mint fresh authorizations at strategic intervals. Caps are per-epoch
  permissions over the original authorization and the cash gate (`UL:43`;
  `tests/strategic_opening.rs:61`).
* Priority changes must not alter mission keys, membership or epochs
  (`opening_strategic_operations.rs:215`).
* Construction guards keep priority above ordinary strategic priorities and
  suppress new Raids while they protect work (`opening_strategic_operations.rs:371`).
* Pending, released and assigned force are distinct facts; pending value must not
  reduce the raw ready shortfall (`design-docs/ACH-Strategic-Supply-Integration-Review.md:15`).
* Legal inputs only: stale or remembered contacts never become targets
  (`platoon_plan.rs:45-52`; `opening/operations.rs:545-553`).

## 6. Blocked parents: what they still wait for

Preserved as written on their pages. This report neither lifts nor reinterprets
them.

| Parent | Status and blocking dependency (page text) | Relation to S1 |
| --- | --- | --- |
| ACH-1240 | BLOCKED. Next dependency: ACH-1253's public-only early paid-observation preparation must pass review, then a separately reviewed prospective runtime contract must prove admission, completion/activation, current LOS/vacancy and real competing classes. The unchanged 51-input/four-action head, coverage thresholds, anonymous-contact guard, prices and protected-bank completeness stay mandatory (`agent-board/ACH-1240-investment-opportunities.md:3-7`). | S1 does not touch the investment head, coverage thresholds or paid observation. A passing S1 is not multi-class native coverage and must not be cited as such. |
| ACH-1241 | BLOCKED. Missing finance evidence is a physically reached same-frame overlap of surviving economic work, complete current receiver/donor banks and a whole fundable protected donor; further development tracked by ACH-1253 (`agent-board/ACH-1241-whole-job-strategy-feedback.md:3-18`). | S1 leaves `whole_job_allocation` off. It does not qualify protected finance or whole-job transfer usefulness. |
| ACH-1103 | BLOCKED. Needs a lawful, actually affordable existing-pressure delivery with unchanged guardian geometry (`agent-board/ACH-1103-operations-pilot-followup.md:3`, :26). | S1 does not use supplied-force reserve delivery. |

The wave rule applies: "Keep the old blocked parents open until their actual
dependencies are resolved. This wave does not reset them"
(`agent-board/ready-work-2026-11-12.md:55-56`).

## 7. Recommended milestone: S1, two-front supplied arbitration

### 7.1 Definition

S1 is a deterministic, source-only timeline that drives the existing scripted
Strategy, Operations, Team/Platoon/Squad and (at Level B) the Host's
Quartermaster path with authored legal snapshots. It adds no policy. Its job is
to make the missing upper-layer behaviors observable and falsifiable on current
interfaces, and to act as the integration regression for ACH-1290 and ACH-1291
when those land.

Fixed across every run (the frozen lower layers, recorded by source hash):
platoon/squad/unit behavior, `make_spec` platoon settings
(`opening/operations.rs:459-482`), the cash gate, the ledger and the capability
advisor.

Varied: only the Strategy version (section 7.4), the supply level and the
situation.

### 7.2 Timeline (authored; tick numbers illustrative, at most 1,800 ticks)

| Phase | Event | Upper-layer behavior exercised |
| --- | --- | --- |
| P0 | Bootstrap latch passes; two owned economic assets, factory, 4 free combat units in reserve, finite stocks, streaming income, one lifetime authorization | Intent is withheld until the latch (`strategic_runner.rs:573-579`); prepared prefix is grandfathered |
| P1 | An identified current contact appears; Defend contexts exist per asset, Raid created | Operations Raid creation from legal contact only; Strategy posture per version; allocation order follows effective priority |
| P2a | Sufficient supply: reserve covers both desired values | Both nonterminal objectives get a reset-ready, active, damaging member (the criterion missed natively) |
| P2b | Scarce supply: reserve covers one | Lower-priority objective reports a typed blocker with residual value (`team/runtime.rs:692-694`), shortfall stays positive, no fabricated ETA |
| P3 | Energy income collapses | Posture and admission follow the shortfall; conserved charges; no new authorization |
| P4 | Contact loses LOS, becomes Remembered, then a second contact is anonymous | No Raid retargeting from a remembered or anonymous contact; no policy difference between hidden worlds |
| P5 | A produced unit is released (scripted `ProductionEvent::Released`), then reset ACK | Pending is not ready; reserve handoff once; epoch increments once |
| P6 | One protected asset is destroyed | Defend context terminal, retired, never revived by priority updates; next Strategy epoch sees the changed shortfall |

### 7.3 Two levels

* Level A, public-API timeline. New test file
  `crates/ach-minibar/tests/opening_upper_layer_scenario.rs` using only public
  items (`StrategicController`, `OpeningOperations`, `TeamRuntime`,
  `AdapterFeedback`), in the style of `opening_strategic_operations.rs`
  (fixtures `competing()` :171, `team()` :53, `snapshot()` :85). Integration
  tests are auto-discovered, so this needs no manifest or `lib.rs` change.
  It covers Strategy to Operations to Team to Platoon/Squad ownership and
  feedback. It substitutes scripted production events for the Quartermaster.
* Level B, Host timeline. An in-crate test module for `OpeningHost` so the real
  executor, ledger, bridge and capability advisor take part. `OpeningHost` and
  its snapshot slot are private, so existing Host tests are mounted from an
  existing file (`paired_hidden_worlds_tests.rs:1-6`). The mount line is a
  shared-entry-point edit and belongs to root. Fixtures to reuse:
  `strategic_runner.rs` `ready_host` (:876), `capability_host_tests.rs`
  `executor_fixture` (:432), `whole_job_host_tests.rs` harness.

Level A is the smaller deliverable and should be accepted first.

### 7.4 Competing Strategy versions

Three versions run the same authored timeline under identical lower layers:

* V-E: `EconomyFirst`, defaults.
* V-M: `MilitaryFirst`, defaults.
* V-M+: `MilitaryFirst` with `feasible_supply` and `selective_commitment`
  (`strategic_opening.rs:21-26`). `selective_commitment` already requires
  `feasible_supply` (:62).

Rules that make the comparison valid:

1. Record the source hash and the serialized config hash with every run; a
   Strategy version here is a config, so unequal lower-layer source must fail
   the comparison (G10).
2. Compare paired on identical snapshot sequences. A source test cannot create
   side-order effects, but mirrored coordinates plus a side-swap check guard
   against accidental side asymmetry.
3. Start with the candidate against a fixed (null-config) opponent, using the
   existing per-side scoping (`runner.rs:247-250`, `macro_for` :281-286). Defer
   head-to-head version play until the paired fixed-opponent evidence exists;
   in a shared World both sides contest nodes, so head-to-head couples the
   policies (native work only).
4. A version must not be judged on one favorable timeline; the report counts
   every timeline run, including failures.

### 7.5 Source-first acceptance plan (bounded)

Bounds: 3 versions x 2 supply levels x 2 situations = 12 timelines at Level A,
each at most 1,800 ticks and at most 12 strategic polls at the default 150-tick
interval (`strategic_opening.rs:40`). No World, no native episode, no retries
tuned to pass, thresholds declared before the first run, fixtures authored
independent of outcomes (`ready-work-2026-11-12.md:38-40`). Runtime cost is not
measured; I expect it to be small but it is unverified.

Level A (all must pass; each is falsifiable):

| ID | Check | Why it is more than field mirroring |
| --- | --- | --- |
| A1 | In P2a, for a declared window of at least 90 consecutive ticks (3 s), both nonterminal objectives each have at least one member that is active, reset-ready (`opening_member_ready`, `team/opening.rs:54-58`) and has a damaging profile. An empty context, pending value or reset-pending lease does not count. | Tests the exact criterion native ACH-1226 missed (`SOR:38`; `design-docs/ACH-Strategic-Supply-Integration-Review.md:29`). |
| A2 | In P2b, the unmet objective has a `reserve_blocked` event with residual value and a positive strategic shortfall; with an unknown profile the shortfall is `None`, not 0 (`opening_strategic_operations.rs:255`). | Honest blocked/deferred versus fabricated delivery. |
| A3 | In P3, charges satisfy baseline + economy + military = used within tolerance at every poll; ledger authorization count stays 1; posture reflects the energy forecast; equivalent intent produces no revision churn (`opening_strategic_operations.rs:228-232` pattern). | Conservation across shocks and polling frequency. |
| A4 | In P4, two hidden-world variants with identical `ActorSnapshot` give identical intents, missions and events; a Remembered contact never keeps a Raid target "current"; an anonymous contact never creates one. | Partial observation at the Operations and Strategy level, not only the Host. |
| A5 | Over the whole timeline each unit has one owner at a time, epochs only increase, transfers occur only through reserve handoff, active members are never stolen, terminal contexts never revive (`opening_teams.rs:239`; `opening_strategic_operations.rs:424`). | Ownership under competing versions. |
| A6 | In P6, the closure is recorded with its reason, the Defend context is retired, and the next epoch changes accordingly. The test also records, as a finding rather than a failure, that Strategy cannot see the closure reason (G5). | Outcome propagation made visible. |
| A7 | Revision and allocation-update counts per decision epoch stay within a bound declared before running. | Churn bound (`HB:241`). |
| A8 | The three versions produce different intents and recipient orders, while A3, A5 and A7 hold for all; results do not depend on run order; a mirrored side-swap fixture gives symmetric results. | Version competition without confounded lower layers. |

Level B (after A, with root's mount):

| ID | Check |
| --- | --- |
| B1 | A job larger than storage is admitted through the cash gate within strategic caps; splitting the same interval into more polls leaves caps and accepted work unchanged. |
| B2 | A product above the military allowance is deferred with `CategoryCap`; the advisor then offers an affordable ground alternative within the cap, or reports blocked; nothing is rewritten (`capability_host_tests.rs:512`). |
| B3 | Energy collapse drives admissions as in A3; cancellation returns only the actual unspent amount once (`tests/strategic_opening.rs:98`). |
| B4 | Released product to reserve to allocation order follows the version's intent; pending is never counted as ready (`capability_host_tests.rs:299`). |
| B5 | Disabled mode keeps old behavior and serialization (`crates/ach-minibar/tests/opening_strategic_config.rs:23`). |
| B6 | Hidden-world equivalence at the Host for the S1 snapshots (extends `paired_hidden_worlds_tests.rs`). |

Acceptance of S1 means these checks pass and a reviewer has read the traces. It
does not mean tactical usefulness, strategic superiority or learning readiness.

### 7.6 Later native gates (not requested here)

Each requires a fresh finite contract registered by root before any call, a
frozen executable and source/input hashes, and counting of failures and captures
in the budget. Earlier budgets (ACH-1097, ACH-1226) are closed and not reusable
(`UL:70`).

| Gate | Content | Success is counted as |
| --- | --- | --- |
| N0 | Level A and B pass, independent review, source freeze | Prerequisite only |
| N1 | Paired V-E/V-M on two authored situations (affordable two-front; shortage or shock) against a fixed opponent; a bounded capture set. Precedent shape: six episodes in `UL:70`; the size is root's to set. | Physically supported concurrency: both contexts with current damaging members at the same time, plus actual new Build/QueueProduction submissions and spend. Not empty leases or queue entries. |
| N2 | V-M+ versus V-M under the same situations; resource-shock family | Shock-driven change in later admissions; zero rejected/unresolved actions |
| N3 | Version-versus-version AB/BA with side swap, only after N1/N2 | Paired differences with all losses and failures reported |
| N4 | Only then consider upper-layer trace capture with candidate lists and masks for a learned selector (`TW:324-328`) | Data schema review; no training |

No gate claims full-BAR deployment, calibrated forecasts, general superiority or
learning gain.

## 8. Coordination with other tickets

* ACH-1290 (objective ranking) and ACH-1291 (plan continuity) are READY and
  own the pure modules. S1 should not pre-empt them. It should be written so
  their default-off hooks can be added as additional versions later, with S1 as
  the integration regression.
* ACH-1293 (large capability batches), ACH-1292 (ETA calibration) and ACH-1294
  (build power) feed B2/B4 later. S1 uses the current bounded limits unchanged.
* ACH-1295 (Quartermaster stress fixtures) overlaps S1's resource shock; reuse
  its fixture style once delivered, but S1 does not wait for it.
* ACH-1296 (versioned evaluation plans, REVIEW) is the likely home for N3
  version pairing; I read only its board page, not the tool.
* ACH-1286 (decision explanations) would help review A6; no dependency.

## 9. Unknowns and what I did not verify

1. No test was run. All test references are by reading names and bodies; some
   may currently fail in this shared dirty checkout.
2. Whether Host fixtures can sustain the combined Level B timeline without a
   World. The pieces exist (`ready_host`, `executor_fixture`, whole-job host
   tests) but I did not check that they compose.
3. Whether the archived ACH-1227/1228 mechanisms were ever natively exercised
   for concurrency after the ACH-1226 miss. Archived pages were not restored
   (`agent-board/completed/2026-11.md:343-351` lists them only).
4. Native belief aging (Ghost versus Remembered) lives in the sibling
   `visigoth-simulator` crate; not read.
5. `brains/unit.rs`, `refuge_formation*`, `withdrawal*`, `assault.rs`,
   `active_defense.rs` and `sync_approach.rs` were not read beyond names.
6. Whether the platoon training campaign in SOR:60-62 is still running, or its
   outcome. I did not inspect processes or `runs/`.
7. The content of ACH-1296's tool, ACH-1097 results, the strategic spec/plan
   and `runs/ach-1226/*`; I used the results document and the earlier
   architecture review.
8. Exact test counts quoted in SOR (30 strategic core tests, 278 core library
   tests) are SOR's statements, not mine.
9. S1's runtime cost and whether 90 consecutive ticks is the right concurrency
   window; the number is a proposal to be fixed before the first run.
10. The one-poll ordering effect: Operations updates before Strategy refresh in a
    Host poll (`runner.rs:1149-1157`), but `set_strategic_intent` re-applies
    allocation immediately (`strategic_operations.rs:94`). I expect at most a
    one-poll lag for contexts created in the same poll and did not verify it;
    A1 and A7 will expose it if it matters.

## 10. Limits of this report

Read-only study of source and text. Created only this file. No source, board
index, task page, Cargo manifest or run directory was touched. No Cargo,
native/World run, training, optimizer, staging, commit or push was performed.
Findings are a map and a proposal; none is a qualification result.
