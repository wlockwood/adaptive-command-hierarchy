# Adaptive Command Hierarchy First Milestone Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Build a runnable MiniBAR-hosted ACH POC with six deterministic controller responsibilities, persistent formations, meaningful upward feedback and real factory reinforcement delivery.

**Architecture:** `ach-core` owns typed contracts, legal actor facts, persistent command authority, deterministic controllers and scheduling. `ach-minibar` translates observations/actions and hosts native-tick episodes; `ach-runner` loads scenarios and writes evidence. Strategy and Quartermaster begin as small executable rule-based providers; neither training nor full BAR integration is required.

**Tech Stack:** Rust edition 2024, Cargo workspace, `serde`, `serde_json`, MiniBAR package `visigoth-simulator` as dependency alias `minibar`; PowerShell bootstrap and validation helpers. Hash artifacts with PowerShell's SHA-256 support through an optional source-manifest preparation step, and use a documented stable FNV-1a-64 content fingerprint in the portable Rust runner; never label that fingerprint SHA-256.

**Spec:** [ACH-First-Milestone.md](ACH-First-Milestone.md), approved by the user on 2026-10-19. Read it before this plan, including the revision/expiry, formation invalidation and safety fallback rules.

**Status:** first milestone complete and committed as `8e0df61`; the original detailed unchecked bullets below are historical instructions, not an active queue. See [results and declared limits](ACH-First-Milestone-Results.md) for delivered scope and verification. Subsequent inspector, contested objectives and initial S1 formation comparisons are complete. The [current checkpoint](ACH-Plan-Checkpoint.md) records the active plan position: S1 headroom qualification next, with the native parallel training path deferred in [TODO](../TODO.md).

## Global Constraints

- Core types carry `schema_version = 1`, integer simulation ticks and explicit world-space distance units.
- Operations and Quartermaster are peers under Strategy.
- The core consumes a side-specific snapshot, public map facts, identified unit definitions, prior legal contact history and its own contracts.
- It never receives `World`, enemy live entity storage, omniscient metrics or a lookup that can turn an unidentified radar contact into a known unit type.
- Unknown HP/type are represented as unknown rather than zero or a guessed catalog entry.
- Builders never join battlefield squad rosters in this milestone.
- The selector has exactly five mode choices; selecting the current one means continue.
- A same-mode selection with the same assignment does not reset slots, phase or dwell.
- The core geometry should remain independent of MiniBAR types.
- The bot's runtime state is per instance; no mutable process-global controller state.
- Advance native ticks; capture events and decisions after every tick because their lists are replaced.
- A timeout does not become a win through shaped progress.
- Synthetic fixture stats must be labeled as illustrative rather than real BAR unit facts.
- Preserve existing/concurrent edits; do not merge, push or install a BAR AI as part of this milestone.

## Review Focus

1. Invalid/non-finite scenario input, unknown schema versions, zero cadences and impossible deadlines must produce errors before any world mutation (Tasks 1 and 7).
2. An enemy disappearing from the actor view is not a verified death; pending targets and reports must remain observation-legal (Tasks 1 and 6).
3. Valid replacement messages, rejected replacement messages and engine rejection have different effects; retry cannot revive obsolete ownership (Tasks 1, 3 and 6).
4. Queue acceptance, nanoframe completion, activation and delivery are distinct; a canceled or blocked factory job cannot become a fabricated reinforcement (Tasks 5 and 6).
5. Interleaved instances, repeated runs and existing output paths must preserve per-instance determinism and earlier artifacts (Tasks 5 and 7).

## File ownership and dependencies

| Task | Sole write scope | Depends on | Deliverable |
| --- | --- | --- | --- |
| 1 / ACH-101 | Root Cargo workspace, `ach-core` manifests/lib, `contracts.rs`, `missions.rs`, `observation.rs`; protocol tests | Approved plan | Typed boundary and revision-aware lifecycle |
| 2 / ACH-102 | `ach-minibar` manifest/lib, probe tests/fixtures, bridge audit/patch artifacts; coordinator updates workspace membership | 1 | Executable movement/target semantic qualification |
| 3 / ACH-103 | Core `roster.rs`, `budget.rs`, `scheduler.rs`; authority tests | 1 | Single writer, standing budget and acknowledgment-aware scheduler |
| 4 / ACH-104 | Core `formations.rs`, `brains/{mod,squad,unit}.rs`; formation tests | 3 | Five persistent deterministic formations |
| 5 / ACH-105 | Core `brains/{strategy,operations,quartermaster,platoon}.rs`, `runtime.rs`; hierarchy tests | 4 | All six POCs connected in a pure-core feedback loop |
| 6 / ACH-106 | Adapter `observation.rs`, `commands.rs`, `runner.rs`, `evaluation.rs`; adapter integration tests | 2, 5 | Playable native-tick episodes and real production handoff |
| 7 / ACH-107 | `ach-runner`, `examples`, `tools`, runnable docs and evidence | 6 | Runnable CLI, scenarios, bootstrap, traces and validation report |

Tasks 2 and 3 may proceed independently once Task 1 interfaces are frozen. Do not assign both tasks root Cargo/lib edits: the coordinator integrates module declarations and workspace membership after each handoff. Other tasks are sequential. Assign implementation owners on the agent board only after the plan's execution handoff; external board agents may continue read-only audits now. Only one writer edits any shared file at a time.

Use core integration tests under `crates/ach-core/tests/`, adapter tests under `crates/ach-minibar/tests/`, and CLI tests under `crates/ach-runner/tests/`. Test fixtures live beside their owning test suite. Each task ends with focused diff review and a path-limited commit when Git writes are available; preserve unrelated edits and staged content. Record a completed task without claiming a commit if sandbox Git writes are unavailable. Do not commit other agents' work incidentally.

## Interface conventions and initial settings

Task 1 defines `Tick(u64)`, `UnitId(u64)`, distinct ID newtypes, `Point2 { x: f32, z: f32 }`, `ResourceAmount { metal: f64, energy: f64 }`, closed mission/message enums and `CoreError`. Positions use MiniBAR world units with heading `(cos(theta), sin(theta))` mapped to `(x,z)`; resource quantities use finite nonnegative `f64`. All collections affecting decisions use stable IDs and deterministic ordering. Validate serialized floats, intervals, revisions and IDs rather than silently clamping malformed data.

Initial configurable defaults at MiniBAR's inspected 30 ticks/second: Strategy every 150 ticks, Operations 30, Quartermaster 15, Platoon 6, Squad selection 15, formation execution 3, minimum mode dwell 30. Unit command scheduling and expiry/ack processing run every native tick. Use 4-world-unit destination coalescing tolerance, 8-unit slot tolerance and map-bounded 32-unit fixture spacing. These settings are experimental defaults, not qualified runtime budgets. Include them in manifests and test the boundary ticks.

The core API consumes `ActorSnapshot` plus `AdapterFeedback`, never a simulator object. `ActorSnapshot` has tick/side/map extent, resources, sorted own units, disclosed contacts, legal resource sites and public identified definitions. Own units include active status, role and optional own production state. Contacts retain visibility, age, position error and optional identity/health. `AdapterFeedback` contains only side-authorized `CommandResult` and `ProductionEvent` records; referee events have a separate type in the adapter evaluator.

`CoreCommand` variants are `CombatIntent { unit, destination, target, pursuit }`, `QueueProduction { factory, definition, job }`, `CancelProduction { factory, job }`, and explicit order cancellation. Proposals carry proposal ID, owner/epoch and mission or job revision. `pursuit` defaults to forbidden unless the current assignment authorizes it; a movement intent is distinct from automatic target acquisition. `BotStep` contains command proposals and a serializable decision record. The adapter maps a proposal to one or more engine actions and retains that mapping until all results are known.

### Task 1 / ACH-101: Contracts, legal facts and mission lifecycle

**Files:** create root `Cargo.toml`, `.gitignore`, `crates/ach-core/Cargo.toml`, `src/{lib,contracts,missions,observation}.rs`, `tests/{contracts,observation}.rs`. Ignore `target/` and generated `runs/`; keep scenario configs and lockfile tracked.

**Interfaces produced:** `ActorSnapshot::validate(&self) -> Result<(), CoreError>`; `MissionBook::apply(&mut self, order: MissionOrder, now: Tick) -> OrderAck`; `MissionBook::report(&mut self, report: MissionReport) -> Result<(), CoreError>`; `MissionBook::expire(&mut self, now: Tick) -> Vec<MissionEvent>`; typed conditions, constraints, capability messages and squad assignments from spec section 4. Expose `Revision`, `MissionKey`, `AssignmentKey`, `FormationMode`, `CoreCommand`, `CommandProposal`, `CommandResult`, `AdapterFeedback`, `DecisionRecord` and `BotStep` here so neighboring tasks do not invent incompatible types.

- [ ] Write `contracts.rs::stale_duplicate_and_rejected_revision`: accept v1, accept identical v1 without state change, reject conflicting v1, accept v2, reject stale v1 report; reject invalid v3 while keeping v2 active, and accept a valid v2 progress report. Assert every ack names proposed and active revisions.
- [ ] Write tests for cancellation/expiry at the exact boundary tick, terminal immutability, one objection per revision/blocker change, and every closed condition/constraint/deviation/blocker serialization. Request/offer tests reject expired offers and offers referencing a canceled or superseded request.
- [ ] Write `observation.rs::unknown_contact_is_not_a_unit_definition`, `nonfinite_and_unknown_schema_rejected`, and `lost_contact_is_not_a_death`. Assert absent identity/HP stay absent through JSON round-trip and cannot resolve an identified-definition entry by hidden unit ID.
- [ ] Run `cargo test -p ach-core --test contracts --test observation`; first run must fail for missing implementation or asserted behavior. Add the smallest workspace/manifest setup needed to reach these tests; do not count a manifest typo as the behavioral red result.
- [ ] Implement the contracts and mission book. Distinguish invalid-order rejection, valid-but-infeasible report, hard-authority refusal and cancellation reason. Apply accepted revisions atomically; invalidate old message authority without automatically discarding compatible formation geometry.
- [ ] Rerun the focused tests, run `cargo fmt --all -- --check`, inspect the diff, and commit only Task 1 paths.

### Task 2 / ACH-102: Probe MiniBAR movement and targeting semantics

**Files:** create `crates/ach-minibar/Cargo.toml`, initial `src/lib.rs`, `tests/command_semantics.rs`, `tests/support/mod.rs`, and `design-docs/MiniBAR-Bridge-Qualification.md`. Coordinator adds the workspace member. Alias dependency `minibar = { package = "visigoth-simulator", path = "../../../minibar" }`. Do not copy physics into ACH.

**Interfaces consumed:** Task 1 `CoreCommand`, `UnitId`, `Tick`. **Produced:** executable capability tests and `BridgeCapabilities { independent_move_and_target: bool, bounded_no_pursuit: bool }` plus a qualification report identifying required backend revision/patch. These capability flags report measured support; they do not waive constraints.

- [ ] Write a synthetic flat-map helper with known fixture-only unit definitions and explicit filtered observations; construct `World`, spawn generation-aware entities and call `World::enable_combat`. Use `StrategyController` for action sequences. No real BAR stats are needed.
- [ ] Write `move_replace_clears_attack`, `attack_replace_clears_move`, `move_then_attack_append_preserves_destination`, and `hold_after_route_completion_does_not_pursue`. The last test observes a stationary anchor and a disclosed enemy beyond weapon range for at least 90 native ticks; it asserts no chase beyond 8 fixture units and no per-tick movement-order reissue. Also test KITE retains its explicit destination while firing at a current contact.
- [ ] Run `cargo test -p ach-minibar --test command_semantics -- --nocapture`. Record legacy behavior separately from required behavior; capture a genuine assertion failure where the current backend cannot meet authority. Pin MiniBAR SHA, dirty state and relevant source fingerprints in the qualification report.
- [ ] First try legal composition of existing commands: move replacement followed by non-replacing target assignment, with results mapped to one core proposal. Do not fix a failed HOLD by endlessly canceling/reissuing paths, disabling weapons or accepting an authority violation.
- [ ] If no-pursuit control is missing, create a separate board task with the failing probe and a proposed small opt-in backend patch. Preferred API: `World::set_auto_pursuit(side: u8, enabled: bool) -> Result<(), WorldError>` with default `true` preserving legacy behavior, disabling automatic pursuit destinations while retaining target acquisition and fire. Explicit ACH movement still drives CHARGE/KITE/etc. Include clone/init semantics and legacy/enabled/disabled tests. Keep the proposed patch artifact under `integrations/minibar/` until its cross-repository scope has been reviewed; do not silently edit the shared MiniBAR checkout.
- [ ] Rerun the behavior suite against the qualified backend and record results. If a required backend change cannot yet land, leave ACH-102's strict compatibility gate open and continue independent core tasks; do not mark five-mode integration complete. Review and commit the adapter probes/report and any approved ACH-contained patch artifact.

### Task 3 / ACH-103: Ownership, budgets and scheduler

**Files:** create core `src/{roster,budget,scheduler}.rs`, `tests/{authority,budget,scheduler}.rs`; coordinator adds lib declarations.

**Interfaces produced:** `Roster::transfer(&mut self, unit: UnitId, from: OwnershipToken, to: ControllerId, now: Tick) -> Result<TransferAck, CoreError>`; `Roster::authorize(&self, proposal: &CommandProposal) -> Result<(), CoreError>`; `BudgetLedger::reserve(&mut self, request: ReservationRequest, now: Tick) -> Result<ReservationId, CoreError>`; `BudgetLedger::commit(&mut self, reservation: ReservationId, now: Tick) -> Result<(), CoreError>`; `BudgetLedger::cancel(&mut self, reservation: ReservationId) -> Result<ResourceAmount, CoreError>`; `BudgetLedger::record_spend(&mut self, reservation: ReservationId, cumulative: ResourceAmount) -> Result<(), CoreError>`; `Scheduler::submit(&mut self, proposal: CommandProposal)`; `Scheduler::drain(&mut self, now: Tick, roster: &Roster) -> Vec<CommandProposal>`; `Scheduler::acknowledge(&mut self, result: CommandResult) -> Result<(), CoreError>`. `record_spend` is idempotent for equal cumulative spend; cancel releases remaining reservation, never reverses spend. This task defines `OwnershipToken`, `TransferAck` and `ReservationRequest` alongside their services; shared resource/ID types come from Task 1.

- [ ] Write crossing-roster, handoff, casualty and old-generation tests. Assert exactly one owner/epoch per unit; a late pre-transfer command is rejected. Verify a bounded reflex lease cannot emit forbidden actions or outlive its expiry, and builders cannot enter squad rosters.
- [ ] Write standing-envelope tests with 100 metal/200 energy authorization and requests of 60 metal/100 energy each: exactly one reservation succeeds. Repeated cancel releases once; recorded partial expenditure remains spent. Expired authorization blocks new commitments without erasing existing accounting.
- [ ] Write command tests: equivalent acknowledged proposal is suppressed; failed action can retry with a new proposal/engine sequence; expired/old-revision/old-epoch proposals cannot retry. Commands outside the allowed region or beyond resource authorization fail before emission. Assert coalescing does not treat a meaningful change in target or authority as equivalent.
- [ ] Run `cargo test -p ach-core --test authority --test budget --test scheduler` and inspect failing behavioral assertions.
- [ ] Implement deterministic roster/lease/ledger services and scheduler. Track proposed, suppressed, issued, accepted and rejected independently. A multi-action proposal is accepted only when all required constituent actions succeed; a partial result triggers explicit reconciliation rather than optimistic success.
- [ ] Rerun the focused tests, inspect the diff, and commit only Task 3 paths.

### Task 4 / ACH-104: Five persistent formations and execution

**Files:** create core `src/formations.rs`, `src/brains/{mod,squad,unit}.rs`, `tests/formations.rs`; coordinator adds exports.

**Interfaces produced:** serializable `FormationState`; `FormationExecutor::select(&mut self, mode: FormationMode, assignment: &SquadAssignment, roster: &[UnitId], now: Tick) -> SelectionResult`; `FormationExecutor::execute(&mut self, snapshot: &ActorSnapshot) -> FormationOutput`; `SquadController::update(&mut self, assignment: &SquadAssignment, snapshot: &ActorSnapshot) -> SquadOutput`; `UnitExecutor::propose(&self, output: &FormationOutput, context: &ExecutionContext) -> Vec<CommandProposal>`. Formation output separates desired slots, current accepted mode, measured quality and blockers. Task 1 defines shared `FormationMode`; this task defines execution state/output.

- [ ] Write geometric tests for CHARGE/HOLD/ORBIT/ENCIRCLE/KITE with explicit fixture positions, map extents and allowed regions. Assert finite, legal destinations and stable unit-ID slots; use tolerance comparisons for trigonometry. No target invokes scripted transit/regroup/withdrawal behavior rather than inventing a contact.
- [ ] Write `same_mode_preserves_orbit_phase`, `deadline_revision_preserves_geometry`, `target_revision_replans`, `casualty_keeps_survivor_slots`, `reinforcement_uses_vacant_slot`, `dwell_and_emergency_recovery`, and `formation_state_json_roundtrip`. Restored controller state supplied with identical subsequent legal observations must produce equal next 50 execution steps.
- [ ] Write a mission-versus-mode test where a HOLD mission legitimately selects KITE within its region. Write an execution-quality test where accepted HOLD orders are followed by observed drift and the report flags poor execution rather than echoing acceptance. Unknown opponent range never becomes zero or a fabricated known range advantage.
- [ ] Run `cargo test -p ach-core --test formations` and inspect failures before implementation.
- [ ] Implement deterministic preset geometry with bounded spacing/range and persistent orbit phase/direction. Adapt MiniBAR geometry only after source comparison and credit it in comments/report. Use assignment-aware heuristics rather than a claimed universal formation ranking. Unit reflexes may request the configured low-health retreat only when the assignment permits it; authorized DELAY cannot be overridden by an unconditional survival rule.
- [ ] Rerun formation tests and earlier core tests, inspect the diff, and commit Task 4 paths.

### Task 5 / ACH-105: Connect all six controllers and the report loop

**Files:** create core `src/brains/{strategy,operations,quartermaster,platoon}.rs`, `src/runtime.rs`, `tests/{hierarchy,production_planner}.rs`.

**Interfaces produced:** `StrategyController::update(&mut self, snapshot: &ActorSnapshot, reports: &[MissionReport]) -> StrategicDirective`; `OperationsController::update(&mut self, input: &OperationsInput) -> OperationsOutput`; `QuartermasterController::update(&mut self, input: &SupplyInput, ledger: &mut BudgetLedger) -> SupplyOutput`; `PlatoonController::update(&mut self, order: &MissionOrder, snapshot: &ActorSnapshot, reports: &[SquadReport]) -> PlatoonOutput`; `HierarchyBot::new(config: BotConfig) -> Result<Self, CoreError>`; `HierarchyBot::step(&mut self, snapshot: &ActorSnapshot, feedback: &AdapterFeedback) -> Result<BotStep, CoreError>`. Runtime owns roster/ledger/books/scheduler and controller state. Inputs/outputs are typed structs defined next to the producing controller, with no MiniBAR imports.

- [ ] Write a pure-core trace fixture that exercises all six responsibilities: Strategy standing envelope -> Operations mission/request -> Quartermaster offer/reservation -> platoon assignments -> squad selection -> unit proposals -> reported blocker -> revised or confirmed mission. Inject mock engine feedback only at the adapter boundary; label it a core protocol test, not an actual production result.
- [ ] Write the damaged-platoon branch tests from the spec. Initial heuristic: when a HOLD/DEFEND platoon's surviving friendly HP fraction is below 0.40 and current hostile contacts are at least as numerous as its active combat units, report AT_RISK once. A known lack of any compatible weapon reports INFEASIBLE; unknown enemy identity alone reports uncertainty. Use full-health and no-threat controls. Preservation doctrine revises to WITHDRAW; explicit sacrificial doctrine confirms DELAY with loss authority. Thresholds and basis are versioned config.
- [ ] Write supply tests for exhausted envelope, unavailable prerequisite, deadline too short, duplicate offer, canceled request, production rejection, partial expenditure and delayed activation. Use explicit per-job model ETA bounds based on known own build throughput; tag them HEURISTIC and leave absent if inputs are unavailable. A queue ack cannot create a delivered unit.
- [ ] Write update-order/cadence tests: apply current feedback and expire authority first; derive reports; update due Strategy/Operations/Quartermaster/Platoon/Squad; execute due geometry; authorize and drain commands last. Newly produced reports may affect the parent on its next due tick; record that latency. Same-tick cancellation must defeat stale proposals. Interleaving two bot instances must preserve their isolated traces.
- [ ] Run `cargo test -p ach-core --test hierarchy --test production_planner` and observe the behavioral failures.
- [ ] Implement the controllers and runtime. Doctrine defaults come from scenario intent; preservation can request withdrawal below the configured readiness threshold, while explicit delay authority preserves the authorized objective. Quartermaster serializes one job per factory initially, keeps transit units under its ownership and transfers only on acknowledged delivery. Protected-unit violations are blockers/metrics, not hidden changes to mission success.
- [ ] Run `cargo test -p ach-core`, inspect the six-controller evidence trace, review R1-R5 coverage, and commit Task 5 paths.

### Task 6 / ACH-106: MiniBAR adapter, episodes and real delivery

**Files:** create adapter `src/{observation,commands,runner,evaluation}.rs`, `tests/{adapter,episodes,production}.rs`; modify adapter lib exports. Preserve Task 2 probe tests.

**Interfaces produced:** `actor_snapshot(world: &World, side: u8) -> Result<ActorSnapshot, AdapterError>`; `redact_feedback(world: &World, side: u8, pending: &PendingActions) -> Result<AdapterFeedback, AdapterError>`; `MiniBarStrategy::new(bot: HierarchyBot) -> Self` implementing MiniBAR `Strategy`; `MiniBarStrategy::supply_feedback(&mut self, feedback: AdapterFeedback)`; `run_episode(config: &EpisodeConfig) -> Result<EpisodeResult, AdapterError>`. Core `BotConfig` is embedded in adapter `EpisodeConfig`; config also holds scenario spawns, map/catalog inputs, seed, tick limit and independent evaluator conditions. `EpisodeResult` carries normalized actor decisions, referee summary, state-hash samples and separate timing counters.

- [ ] Write tests preserving `EntityId::to_raw/from_raw` generations, visibility/age/error and absent radar HP/type. Change hidden enemy type, position and raw death/damage events while holding the legal history equal; assert equal snapshots, controller decisions and actor feedback. Only include own-production detail after checking the entity's owner. For own deaths after removal, use the previous known own roster; hidden enemy deaths remain absent.
- [ ] Write action mapping tests: monotonic side sequences from one `StrategyController`, a rejected target retry, old-epoch discard, current contact versus ghost/remembered target legality, and multi-action partial rejection. Never collapse Move/Attack replacement into a false success.
- [ ] Write `native_tick_events_are_accumulated` and timeout tests. The loop observes both sides, polls controllers, enqueues actions, calls one `World::step`, captures all events/results immediately and supplies redacted feedback for the next tick. Referee outcomes run separately, never through `ActorSnapshot`. Inspect `World::action_decisions` even when empty so previous acks cannot be replayed.
- [ ] Write a real factory fixture: request -> offered synthetic product -> standing-budget reservation -> accepted factory queue command -> observed building progress -> `FactoryReleased`/activation -> travel to rally -> delivery acknowledgment -> squad ownership. Assert no delivery before readiness or arrival, no extra queued duplicate, and no second owner. Add blocked-exit, cancellation-during-build and too-late cases. Query `World::factory_state`/`construction_progress` and own job progress only through the own-side supplement; an owned factory's `Constructing/Releasing/ExitBlocked` project ID may resolve `world.construction.get(project_id)` without exposing unrelated projects. Separate budget commitments from actual construction expenditure; account partial spend from verified own-job progress and costs, not total side resource changes. Check this relation against MiniBAR's construction consumption in the fixture and retain the last known spend if a canceled project disappears.
- [ ] Run `cargo test -p ach-minibar --test adapter --test episodes --test production` against the Task 2 qualified backend and inspect failing assertions.
- [ ] Implement the translations, pending proposal-to-sequence tracking, native-tick runner and separate evaluator. Configure `ObservationPolicy::Filtered` on World before stepping; use explicit scenario sensor settings. Disable automatic pursuit only through the reviewed, qualified mechanism if Task 2 required it. Stop with a truthful diagnostic if the backend lacks required semantics.
- [ ] Rerun the adapter and full core tests; inspect one production trace and one mission-paired trace, record backend limitations, and commit Task 6 paths.

### Task 7 / ACH-107: CLI, bootstrap, scenario suite and evidence

**Files:** create `crates/ach-runner/{Cargo.toml,src/main.rs,src/artifacts.rs,tests/cli.rs}`, `examples/{hold,withdraw,delay,raid,defend,missing-capability,reinforcement,crossing,overtaking,radar-contact,developed-base}.json`, `tools/{bootstrap-minibar,validate-ach}.ps1`, `design-docs/ACH-First-Milestone-Results.md`; update root Cargo/lockfile and README. Additional awareness variants are fixture parameters rather than duplicated physics implementations.

**Interfaces consumed:** `run_episode`, `EpisodeConfig`, `EpisodeResult`. **Produced:** `ach-runner --scenario PATH --seed N --max-ticks N --doctrine VALUE --out DIRECTORY`; only scenario is required, seed/tick limit/doctrine may override config, and output defaults to an absent `runs/<scenario>-<seed>` directory. `write_artifacts(output: &Path, config: &EpisodeConfig, result: &EpisodeResult) -> Result<(), ArtifactError>` refuses existing nonempty output and writes complete manifests/results or returns an explicit failure. No automatic overwrite flag is needed initially.

- [ ] Write CLI tests for valid run/help, missing scenario/catalog, invalid schema, non-finite or out-of-map coordinates, zero cadence, zero tick limit, deadline before issue, unsupported option and existing output. Assert nonzero exit plus actionable error and no partially started world for invalid config. Valid config produces `manifest.json`, `summary.json`, actor-view `decisions.jsonl` and separately labeled referee diagnostics.
- [ ] Write deterministic episode comparisons: same seed/config yields equal normalized traces and selected state hashes; alternate seeds are recorded; interleaved episodes match their isolated runs. Exclude wall-clock counters from equality. Record actual terminal/truncation/canceled outcomes rather than forcing victories. Include actor/referee completion disagreements and command-volume counters.
- [ ] Run `cargo test -p ach-runner --test cli` to observe failures, then implement parsing with standard library argument handling and typed JSON config. Reject malformed enum values and mutually inconsistent options rather than guessing. Implement deterministic content fingerprints with algorithm/version tags; optionally attach the prepared SHA-256 source manifest. Capture ACH and MiniBAR revisions/dirty identity, catalog/map/scenario fingerprints, executor/schema/config versions and declared approximations. Dirty-source identity fingerprints sorted relative paths and raw bytes of relevant `src/**/*.rs`, Cargo manifests and lockfiles, including relevant untracked source; exclude caches, outputs and agent configuration. A Git SHA plus `dirty=true` alone is insufficient.
- [ ] Implement `bootstrap-minibar.ps1` as an explicit opt-in clone of `https://github.com/wlockwood/minibar.git` at the spec SHA into the default sibling location, or a caller-selected sibling of a chosen ACH checkout. The Cargo path relationship remains fixed and must be checked. Existing checkout: report revision/dirty state and never reset, stash, delete or fetch without request. Missing checkout: clone to a new path and check the recorded revision. Check any required bridge patch identity. Validate paths with native PowerShell cmdlets and refuse collisions; do not manipulate global Git safe-directory settings. The first run's bootstrap is a user action, not a runner side effect.
- [ ] Add the synthetic fixture suite. Matched HOLD/WITHDRAW/DELAY share forces and map; crossing/overtaking begin outside firing range. Exercise neither-side, one-side and mutual detection with LOS/radar distinguished and a developed-base initial condition. Document fixture-only stats, mission goals and what each scenario verifies. External map/catalog paths fail clearly if unavailable; do not silently substitute synthetic data.
- [ ] Run `cargo fmt --all -- --check`, `cargo check --workspace --all-targets`, `cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, `git diff --check`, then `pwsh -NoProfile -File tools/validate-ach.ps1 -Profile Smoke -OutputRoot <new-directory>`. Script runs the release-mode scenario suite with fixed seeds 7 and 19, captures commands/results and verifies artifacts against the declared schema. Use an ACH-local target directory if another Windows process locks a binary; do not disturb MiniBAR training outputs. Classify unrelated upstream failures explicitly.
- [ ] Inspect representative actor-view traces for goal-dependent behavior, blocker/revision flow, bounded movement, all six responsibilities and actual factory handoff. Report measured selection/execution/world/artifact timings and commands separately; no invented throughput or strength claims. Record every acceptance check from spec section 8 with its command/artifact or remaining limitation. Document runnable setup, POC status and known limitations in README/results. Review and commit only Task 7 paths and coordinator-owned root updates.

## Coverage and completion gate

| Approved spec requirement | Owner/test evidence |
| --- | --- |
| Six POCs and bidirectional hierarchy | Tasks 4-6; pure-core flow plus real MiniBAR trace |
| Revision/expiry/refusal semantics | Task 1 lifecycle tests, Task 5 objection pair |
| Ownership, resources, constructor separation | Task 3 services, Task 6 production handoff |
| Five formations, persistence and measured execution | Task 4 tests plus Task 2/6 qualified movement |
| Observation legality across actors, features and feedback | Task 1 types, Task 6 hidden-world twins |
| Sequence/command replacement/coalescing/failure recovery | Tasks 2, 3 and 6 |
| Real production, partial spend, delivery/cancel/late cases | Tasks 5 and 6 |
| Native stepping, deterministic isolation, termination | Tasks 5-7 |
| Scenarios, source identity, trace/evaluator separation | Tasks 6-7 |
| Bootstrap and honest validation/reporting | Tasks 2 and 7 |

The milestone is complete only after the playable scenarios, strict movement-authority gate and real production handoff are verified. If a backend patch remains unavailable, report the completed core/probe work and the specific unpassed gate rather than presenting the full adapter as done. BAR/Recoil validation, tactical ranking validation and learning gains remain explicitly unclaimed.

## Execution handoff

Recommended method: Codex implements tasks in this session, using the agent board for bounded independent reviews and the read-only MiniBAR audit. Interfaces are tightly shared across seven tasks, so a single implementer avoids unnecessary coordination. An alternative is fresh implementer/reviewer agents per task, with more independent review and coordination cost. The existing external helper agents remain available under either method.

Before product implementation, the user reviews this plan and selects the execution method. On approval, mark ACH-101 READY/claimed, resolve or assign the ACH-003 audit, and follow the selected execution skill. Do not confuse approval of the specification with approval of this newly written plan.
