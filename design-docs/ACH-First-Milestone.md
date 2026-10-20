# Adaptive Command Hierarchy: first implementation milestone

Date: 2026-10-19. Status: approved by the user on 2026-10-19; implementation planning in progress.

This specification turns [Hierarchical Brains V2](Hierarchical-Brains-v2.md) and [Training Workflow V2](AI-Training-Workflow-v2.md) into an initial runnable project. The V2 documents remain the source of responsibility boundaries and longer-term training direction. This document scopes the first implementation; it does not claim that code, training, or BAR validation already exists.

## 1. Intended outcome and scope

The user requested a repository containing the ACH bot, initial POCs of every brain type, and an adapter for MiniBAR, followed later by full BAR integration.

The first milestone will deliver a deterministic bot that can run both sides of small MiniBAR scenarios, execute distinct mission assignments through a persistent hierarchy, report blockers upward, and write inspectable decision traces and outcomes. Every controller has real, bounded behavior under a shared contract. Neural policies are optional future replacements for these baselines.

Implement Strategy, Operations, Quartermaster, Platoon, Squad, and Unit Execution as separate responsibilities. Operations and Quartermaster are peers under Strategy. Start with one front and a small number of stable squads, while permitting multiple platoons in the data model and ownership tests. Do not describe this as competitive full-game play.

The milestone includes a small production demonstration with synthetic units and a factory, plus prebuilt-force combat scenarios. It excludes PPO, evolutionary training campaigns, learned evaluators, live BAR loading, special abilities, arbitrary replay snapshots, team-game coordination, and a general economic/tech planner. Synthetic fixture stats must be labeled as illustrative rather than real BAR unit facts.

## 2. Approach and alternatives

**Selected proposal: Rust core, in-process MiniBAR adapter, separate runner.** MiniBAR is already Rust and exposes both stateful strategy and integrated world APIs. A core with no MiniBAR types can later be hosted by another adapter without moving hierarchy decisions into either simulator.

An external JSON process bridge would allow independent languages and process isolation but adds transport, synchronization, and failure handling before those are needed. Embedding hierarchy code in MiniBAR would reduce initial glue but would put the bot in the wrong repository and couple its contracts to one simulator. Keep both as alternatives rather than first-milestone requirements.

Proposed layout:

```text
Cargo.toml                         # workspace, shared dependencies
crates/ach-core/src/
  contracts.rs                     # versioned orders, reports, capabilities
  observation.rs                   # actor-visible facts, unknown values
  roster.rs                        # persistent groups and exclusive ownership
  runtime.rs                       # clocks and bidirectional update loop
  scheduler.rs                     # coalescing, dwell, revisions, results
  brains/{strategy,operations,quartermaster,platoon,squad,unit}.rs
  formations.rs                    # five deterministic execution modes
crates/ach-minibar/src/
  lib.rs                           # MiniBarStrategy implements Strategy
  observation.rs                   # filtered snapshot -> core facts
  commands.rs                      # core commands -> StrategyAction
  runner.rs                        # World setup, stepping and outcome capture
crates/ach-runner/src/main.rs       # scenario CLI and artifact writing
examples/                          # versioned scenario configurations
tests/                             # integration fixtures where appropriate
agent-board/                       # claims, handoffs, review findings
```

Use `serde` and `serde_json` for typed artifact serialization, matching MiniBAR's existing dependencies. Avoid an ML runtime, async stack, or remote service in this milestone. The bot's runtime state is per instance; no mutable process-global controller state.

## 3. Six executable baseline controllers

| Responsibility | Initial POC | Observable evidence |
| --- | --- | --- |
| Strategic Director | Select defend, raid, or authorized delay doctrine from scenario intent and visible own-force readiness; issue operational priorities and a bounded production authorization. | Changed doctrine changes an order or spending envelope under otherwise identical conditions. |
| Operations | Assign mission contracts to available platoons; consume their reports; request a missing combat capability; revise or cancel an infeasible assignment rather than silently changing its success condition. | Issue -> acknowledgement -> execution -> blocker -> revision/cancel/confirmation -> terminal report trace. |
| Quartermaster | Match a requested capability to a small configured catalog of producible candidates; reserve authorized metal/energy once; queue one feasible factory job; report unavailable prerequisites or late delivery; hand off a completed unit. | Request/offer/reservation/job/release/handoff IDs and a delivered reinforcement in a production fixture. |
| Platoon | Turn one active mission into complete squad assignments with stable roles, anchors, protected units and a retreat destination. Aggregate feasibility and progress. | Same forces behave differently for HOLD, WITHDRAW and authorized DELAY. |
| Squad | Select or retain CHARGE, HOLD, ORBIT, ENCIRCLE or KITE with a mission-aware heuristic. Maintain assignment, slots, direction, mode age and interruption state. | Requested, accepted and executing modes remain distinguishable; repeat selection preserves state. |
| Unit Execution | Convert formation intent to sparse legal moves/targets; enforce group ownership and hard constraints before emission; use explicit no-target and withdrawal fallbacks. | One owner per unit, deterministic commands, suppression and failure records. |

These are six decision responsibilities, not six independently trained neural networks. Role conditioning and future model sharing do not change ownership. Quartermaster's economic control covers assigned factories/builders; combat command authority transfers to a squad only after delivery acknowledgment.

## 4. Core contracts and authority

Core types carry `schema_version = 1`, integer simulation ticks and explicit world-space distance units. Runtime configuration records ticks per second. Use distinct ID types for units, controllers, platoons, squads, missions, requests, authorizations and jobs. Unit identifiers preserve MiniBAR's generation as well as slot, preventing accidental reuse after death.

An order contains mission ID/revision, parent/recipient, mission kind, desired effect, typed intent, issue/expiry/deadline ticks, priority, target region/contact, assigned roster revision, geographic envelope, protected units, allowed deviations and loss allowance. Implement HOLD, WITHDRAW, DELAY, DEFEND and RAID for the first scenarios. Do not imply other mission enums have functional executors.

Mission lifecycle: PROPOSED -> ACCEPTED -> ACTIVE -> COMPLETED/FAILED/CANCELED, with ACTIVE <-> AT_RISK/BLOCKED when circumstances change. Rejected initial orders receive a reason without becoming active. Reports reference the exact mission revision and include measured progress, coarse feasibility, blockers, optional ETA interval, observed losses and proposed alternatives. Unknown forecasts remain absent. An objection does not redefine the mission or automatically authorize refusal.

Use a separate `OrderAck` result for ACCEPTED/REJECTED and typed rejection reasons. A closed revision records its terminal state and reason, including SUPERSEDED or EXPIRED under CANCELED. `ReportKind` distinguishes STATUS, RECOMMENDATION and REFUSAL. Expiry is enforced by the runtime before any controller or scheduler step; a refusal does not close a still-valid assignment without the contract's explicit authority rule. Parent cancellation and confirmation reference the same mission/revision as the report being answered.

Reject older revisions. Exact duplicates are idempotent; conflicting content under the same identity/revision is an error. A replacement revision invalidates prior squad assignments, queued commands and report authority atomically. Terminal revisions cannot reactivate. Cancellation releases unspent reservations and delegated command ownership; actual expenditure remains recorded. Expiration cancels authority and selects a defined safe fallback; deadline failure is evaluated against the original objective.

Only an accepted replacement supersedes the active revision. Reject an invalid replacement with the proposed revision, typed reason and `active_revision`; keep the previously accepted assignment active. Old-report legality is judged against the active revision, not the highest rejected proposal. Invalid identity/authority/target is an order rejection; a valid but difficult or impossible effect produces a blocker/recommendation while pursuing feasible authorized effects. There is no discretionary refusal of costly authorized missions in this milestone. `REFUSAL` is reserved for a hard authority/legality prohibition and reports the enforced constraint.

Standing safety authority defines expiry fallbacks: HOLD/DEFEND retain the last legal anchor without pursuit; RAID/DELAY withdraw toward the last authorized safe rally; WITHDRAW continues toward that rally without extending the objective. If no valid rally/route exists, use bounded no-pursuit behavior and report the blocker. No fallback may cross a standing hard prohibition. These behaviors depend on the adapter movement-authority probe in section 6.

Hard prohibitions are enforced before command issue. Expected-loss allowances are risk authorization, not guarantees that damage can be bounded. A DELAY mission must explicitly permit the relevant sacrifice; confirmation cannot invent a missing weapon or route. Repeated equivalent objections are bounded to one report per revision/blocker change.

Capability requests specify an effect, quantity, delivery point and useful deadline. Offers identify composition, estimated readiness interval, resource requirements and missing prerequisites. Strategy grants resource envelopes; a reservation ledger rejects overcommitment. Reserve -> commit -> complete/cancel has explicit identity and releases unused authorization exactly once. Operations cannot spend the Quartermaster's reservations independently.

The runtime owns the budget ledger as a shared service. `Authorization` contains ID, granting controller, scope, metal/energy limit and expiry; `Reservation` contains ID, owner, authorization ID, reserved amount, committed amount and state. Existing commitments remain accountable after envelope expiry; expiry blocks new commitments. Operations and Quartermaster may negotiate within a granted envelope without a new Strategy message for every request. A request has its own monotonically increasing revision and REQUESTED/OFFERED/ACCEPTED/IN_PROGRESS/DELIVERED/CANCELED/REFUSED state. Each offer has a distinct ID, source request revision and expiry tick. A late offer for a superseded or canceled request cannot reserve resources. Job progress and handoff acknowledgments reference both request revision and reservation/job identity.

Group membership is persistent rather than recomputed from proximity. Formation crossing cannot merge platoons. Ownership transfers remove the old owner's pending commands before the recipient may emit; acknowledgments make the handoff observable. A casualty removes its roster membership and pending commands. New units remain with Quartermaster until their delivery is acknowledged.

The ownership table is `UnitId -> {command_owner, ownership_epoch, since_tick}`. Squad assignment delegates task authority without giving every ancestor low-level write access. Unit Execution submits on behalf of that owner; a reflex is a bounded override lease with allowed actions and expiry, not a second writer. The scheduler validates owner and epoch immediately before emission. Constructors remain under Quartermaster in this milestone; field-engineer squads, lending, split/merge workflows and mixed-role squads are deferred. Multiple homogeneous squads and explicit whole-unit transfers are sufficient initially.

Builders never join battlefield squad rosters in this milestone. Delivery acceptance checks role eligibility as well as exclusive ownership.

Use the following closed vocabulary and typed edges rather than free-text authority checks:

| Contract | First-milestone content |
| --- | --- |
| `SuccessCondition` | Occupy region until tick, reach withdrawal region, destroy a specified legally identified objective, or hold/delay through a deadline. Actor evidence and referee completion are separate. |
| `HardConstraint` | Stay within region, preserve specified unit, do not pursue beyond leash, do not commit resources outside authorization. |
| `PermittedDeviation` | Reposition within region, emergency retreat, change formation, request reinforcement; defaults deny unspecified deviations. |
| `Blocker` | No suitable weapon/capability, insufficient assigned force, no validated route, invalid/expired authority, production prerequisite missing, budget unavailable, delivery too late, target not currently observed. |
| `SquadAssignment` | Mission/revision, assignment ID/revision, owner epoch, roster revision, role, anchor/target, allowed region, support relation and expiry. |
| `SquadReport` | Assignment identity, requested/accepted/executing formation, readiness, measured progress, execution failure and blocker. |
| `CapabilityProgress` | Request/revision, offer/job/reservation, scheduled/building/assembling/delivered state, measured completion and optional ETA interval. |

All edges use acknowledgments/cancellation keyed to their own identities. Strategy sends envelopes and operational priorities; Operations sends platoon missions and capability requests; Platoon sends squad assignments; Squad submits formation intent to Unit Execution; reports return along those edges. Quartermaster sends offers/progress/delivery to Operations without commanding its platoons. Feasibility uses UNKNOWN/FEASIBLE/AT_RISK/INFEASIBLE with RULE or HEURISTIC basis. ETA/loss forecasts, if present, carry low/high bounds and basis. No numerical probability or calibration claim is required.

## 5. Observations, formations and command scheduling

The core consumes a side-specific snapshot, public map facts, identified unit definitions, prior legal contact history and its own contracts. It never receives `World`, enemy live entity storage, omniscient metrics or a lookup that can turn an unidentified radar contact into a known unit type. Map data may describe public terrain, never hidden dynamic occupiers. Unknown HP/type are represented as unknown rather than zero or a guessed catalog entry.

Preserve visibility class, contact age and positional error. Remembered mobile contacts and building ghosts are not current live targets. The first adapter uses only current LOS/radar/sonar contacts for entity targeting; ghosts may support explicit position targets. Candidate generation and all derived features obey the same limits. Outcome evaluation may inspect authoritative state in a separate evaluator that cannot feed the actor.

Formations use deterministic geometry and stable unit-ID slots. CHARGE closes to an assignment-constrained contact/region; HOLD retains assigned slots; ORBIT advances a persistent angular phase/direction around a legal contact; ENCIRCLE assigns stable ring slots; KITE maintains a conservative desired range with retreat bounded by mission authority. Transit, regroup, no-contact and withdrawal are explicit lifecycle behaviors, not extra learned modes. Clamp destination candidates to the map and allowed region; report failed routes instead of claiming a clamped point is reachable.

The heuristic uses assignment intent, own readiness and disclosed range/mobility information. Unknown enemy stats remain masked and lead to conservative uncertainty handling. No fixed ranking among formations is assumed. Report execution quality from observed slot/range/progress tolerances, separately from the accepted mode label; a successful command acknowledgment is not proof that the formation was executed.

Adapt existing MiniBAR orbit, kite and envelopment geometry where suitable, preserving credit and documenting any changed semantics. Existing built-in per-unit policies and static starting formations do not already provide a persistent squad executor. The core geometry should remain independent of MiniBAR types.

Selection and execution clocks are separate, configurable integer tick intervals. A same-mode selection with the same assignment does not reset slots, phase or dwell. Assignment revisions deliberately refresh relevant state. Enforce minimum mode dwell, allow only configured emergency overrides, and log recovery. These are initial experiment settings, not performance claims.

The selector has exactly five mode choices; selecting the current one means continue. There is no sixth `CONTINUE` action. If no mode is active, selection initializes it; a deferred initial selection uses the scripted lifecycle fallback. Trace fields namespace `mission.kind`, `platoon.posture` and `squad.formation` so a HOLD mission is never conflated with HOLD geometry.

Serializable `FormationState` contains assignment/target/preset identities and revisions, selected/accepted/executing modes, anchor, unit-slot map, orbit direction/phase, mode start tick, dwell-until tick and an optional interrupt/return state. Replay from the start remains the required world replay mechanism. Round-trip just this controller state in a unit test; this does not promise restoring a MiniBAR world snapshot.

| Change | Persistence rule |
| --- | --- |
| Same mode and identical assignment | Preserve slots, direction, phase and dwell. |
| Deadline/priority/loss-allowance-only revision | Acknowledge new revision and invalidate pending old messages; retain compatible geometry unless the new authority forbids it. |
| New target/anchor/allowed region or formation preset | Recompute affected geometry and start a deliberate new maneuver; preserve unaffected roster slots where valid. |
| Unit casualty | Remove that slot without renumbering surviving slots. |
| Reinforcement | Allocate an unused stable slot; preserve surviving slots and orbit phase. |
| Mode switch | Initialize mode-specific geometry and dwell; keep assignment/ownership identity. |
| Temporary emergency | Retain return state, log lease start/end and revalidate assignment before recovery. |
| Cancellation/expiry/ownership transfer | Invalidate maneuver and pending commands; enter the defined fallback or new acknowledged assignment. |

One scheduler combines all command proposals for a side and one adapter allocator assigns MiniBAR sequences. Coalesce unchanged destinations/targets within declared tolerances. Log proposed, suppressed, issued, accepted and rejected commands; a rejected action must not become an acknowledged persistent plan. Keep generation, ownership and mission revision on pending proposals so stale commands cannot cross a handoff. Distinguish engine validation acceptance from later placement, path or production failure.

## 6. MiniBAR bridge and source findings

Read-only source baseline: MiniBAR SHA `8994234ef8ec954c729a3d4fb72664337949964b` inspected on 2026-10-19. Its checkout has staged deletions under `ach/` and an untracked `.claude/`; preserve them. No MiniBAR builds, tests or game runs were performed during this specification audit.

Verified source entry points:

| Source in `D:/code/BAR/minibar` | Consequence |
| --- | --- |
| `Cargo.toml`, `src/lib.rs` | Package is `visigoth-simulator`, edition 2024, with a public Rust library. |
| `src/strategy.rs::Strategy` | Stateful `update(observation, emitter)` is the primary adapter interface. |
| `StrategyController::poll`, `ActionEmitter::emit` | One controller owns side-level cadence and sequence allocation. Do not create an allocator per brain. |
| `World::observation`, `World::set_observation_policy` | Configure `Filtered` on the world itself so observation and command-validation policy agree. The default is omniscient. |
| `StrategyObservation`, `ObservedEntity` | Current surface has contacts, resource state, map extent and resource sites, but lacks full own-unit build progress/queue details and cooldowns. A narrow own-side supplement may be needed. |
| `World::step`, `World::events`, `World::action_decisions` | Advance native ticks; capture events and decisions after every tick because their lists are replaced. Redact events before actor feedback. |
| `World::enable_combat`, `World::prepare_combat_commands` | Integrated combat is available, with built-in auto targeting and pursuit that must be included in executor semantics. |
| `StrategyAction`, `World::execute_action` | `Move(Replace)` removes attack orders; `Attack(Replace)` removes movement orders. Naively emitting both can destroy the intended formation. |
| `World::prepare_combat_commands` | With no movement destination, automatic targeting can generate pursuit outside weapon range. A HOLD intent alone does not guarantee stationary execution. |
| `WorldEvent::FactoryReleased`, `ProjectCompleted`, `EntityActivated` | Delivery needs completion/activation evidence; queue acceptance is not delivery. |
| `EntityId::{to_raw,from_raw}` | Preserve generation-aware identity across the bridge. |

The adapter implements MiniBAR's `Strategy` and delegates to `ach-core`. The runner owns `World`, translates legal observations, polls one controller per side, enqueues actions, advances exactly one native tick, then captures acknowledgments and authorized feedback. It records authoritative outcomes separately. Supplement own-unit production facts only after checking ownership; do not expose raw cross-side events or failure strings that disclose hidden state.

### Integration risk to resolve first

MiniBAR's current auto-pursuit and replacement semantics need an executable probe before promising strict HOLD/KITE authority. First test combinations of explicit movement and targeting, stationary anchors and completed routes. If they cannot preserve formation authority with sparse orders, add a narrowly scoped, opt-in movement/pursuit control at the MiniBAR boundary rather than repeatedly canceling orders or silently weakening constraints. Preserve default legacy behavior and test both paths.

Any necessary MiniBAR API patch must be recorded as a separate board task and reviewed for its cross-repository scope. This specification does not assume that a new API already exists. If required, make that patch an explicit prerequisite to the five-mode integration exit gate. The contract/core work and the adapter translation work can proceed independently of that probe; strict formation compatibility cannot be claimed until it passes.

### Dependency and distribution

For this machine, the adapter uses Cargo package alias `minibar` for `visigoth-simulator` at sibling path `../../../minibar` from its crate directory. Keep that environment detail in the adapter's Cargo manifest. The core builds and tests without importing MiniBAR.

Provide a bootstrap script that places MiniBAR at a caller-selected sibling location, checks out the recorded revision in a new clone, and reports existing checkout mismatches without resetting them. Document Git, an edition-2024-capable Rust toolchain and Cargo commands. Preserve an existing sibling checkout and its dirty changes. Later packaging can use a pinned Git dependency once the appropriate remote revision and any bridge patch are available. Record Cargo.lock and hashes of relevant local sources when running against a dirty checkout; Cargo.lock alone does not pin path-dependency contents.

## 7. Runnable scenarios and evidence

The CLI will support selecting a versioned scenario, seed, maximum ticks, side doctrine and output directory, with a command such as `cargo run -p ach-runner -- --scenario examples/hold.json --seed 7 --out runs/hold-7`. This is a proposed command until implementation lands. Use self-contained synthetic maps/catalogs for first-run smoke tests; support explicit external catalog/map paths without silently inventing missing data.

Start with paired HOLD/WITHDRAW/authorized DELAY fixtures using identical forces, a reachable RAID/DEFEND fixture, an impossible-capability fixture and one factory reinforcement fixture. Include head-on, crossing and overtaking approaches and initially separated forces outside firing range. Cover neither side detecting the other, one-sided detection and mutual detection, with radar versus LOS distinguished. Add a synthetic developed-base start to avoid assuming every future scenario is an opening; replay-derived late-game snapshots remain later work.

Episode outcomes use scenario-specific measurable conditions and report success, failure, cancellation and time-limit truncation separately. A timeout does not become a win through shaped progress. Independent metrics include mission completion/time, losses, protected-unit violations, formation switches, order churn, blocker/report response and delivered capability timing. No learning reward is needed in this milestone.

Include a damaged-platoon objection fixture with two parent responses: revise HOLD to WITHDRAW, or confirm DELAY with explicit loss authority. The platoon uses a documented coarse rule based on own surviving HP/readiness, legally disclosed threat counts, known weapon compatibility and time remaining; unknown threat identity produces uncertainty rather than fabricated force strength. Configure thresholds as versioned heuristic settings. Test a comfortably feasible control where no objection fires, and ensure equivalent objections fire only once per revision/blocker change. No holding-time prediction is advertised as calibrated.

Record actor-reported completion and referee-scored completion separately, with disagreement counts. Debugging such a mismatch must not grant the actor access to referee truth.

Write `manifest.json`, `summary.json` and actor-view `decisions.jsonl` containing contracts/revisions, roster assignments, accepted/executing formations, proposals, engine results and upward feedback. Include seed, scenario and map/catalog hashes, ACH/MiniBAR revision and dirty-source identity, schema/executor versions, cadence, timings and known mechanics limitations. Write omniscient debugging data only in explicitly labeled separate artifacts. Replaying the same initial scenario and actions is supported; arbitrary world snapshot restoration is not promised.

## 8. Acceptance checks

1. All six POCs execute and leave observable evidence in an end-to-end scenario; unused controllers are not empty placeholders.
2. Contract tests cover duplicates, stale revisions/reports, rejected replacement retaining its valid predecessor, cancellation, expiry, terminal-state immutability and authorized sacrifice versus preservation. The damaged-platoon fixture proves both withdrawal and authorized-delay responses to an actual child objection.
3. Ownership tests cover crossing groups, casualty, reinforcement, handoff and rejected dual assignment. Reservations cannot be duplicated or released twice. With Strategy frozen, a capability request reserves within its standing envelope; two requests exceeding it yield a reservation and a typed budget refusal without a new Strategy message.
4. Five formation executors retain state under continuation, react deliberately to assignment changes, obey allowed regions and exercise dwell/interruption/recovery. Controller-state serialization round-trips mid-orbit with equal subsequent geometry under identical supplied observations; casualty/reinforcement tests preserve surviving slots. Strict movement authority passes the MiniBAR probe before being advertised.
5. Observation twin tests vary undisclosed enemy state while holding actor history constant; actor features, candidates, commands and reports stay equal. Unknown radar identity/HP never come from catalog lookup or raw events.
6. Adapter tests cover generation-aware IDs, current versus stale contact targeting, monotonic per-side sequences, replacement semantics, suppression and retry after rejection.
7. The production fixture demonstrates request -> offer -> reservation against a standing authorization -> real MiniBAR factory job -> activated unit -> acknowledged squad handoff. Missing/late capability cases produce a truthful alternative or blocker.
8. Same seed/configuration/action history reproduces normalized decision traces and selected world hashes/outcomes; wall-clock measurements are excluded from equality. Interleaved independent instances reproduce their isolated trajectories.
9. The runner captures intermediate native-tick events and action decisions, separates actor and evaluator data, and ends finitely with explicit terminal/truncation status.
10. Run core and adapter tests, Cargo fmt/check/Clippy as appropriate, `git diff --check`, and a release-mode smoke suite. Record actual results and profiling for selection, formation execution, world stepping and command volume separately. Report unrelated upstream failures rather than attributing them to ACH.

BAR fidelity remains unverified. First-milestone evidence proves a MiniBAR POC and its declared contract tests; it does not qualify Recoil pathing, geometry, command timing or combat rankings. Actual BAR encounter comparison remains a later mechanics gate before tactical learning/promotion claims.

## 9. Handoff and coordination

Use [the agent board](../agent-board/index.md) for claims and reviews. Codex owns the initial spec and integration audit. Independent reviews ACH-002 and ACH-003 cover contracts/scope and the MiniBAR bridge. Reviewers write reports rather than concurrently rewriting the spec. Resolve blocking findings before implementation task ownership is distributed.

After this written specification is reviewed, produce a concrete implementation plan in dependency order: contracts/observations/ownership, deterministic controllers and formation execution, adapter semantic probe, playable runner, production handoff and end-to-end evidence. Implementation tasks will name exclusive file ownership and test commands. Preserve existing/concurrent edits; do not merge, push or install a BAR AI as part of this milestone.
