# Multiple Platoons Implementation Plan

> **For agentic workers:** Use superpowers:executing-plans for root integration and superpowers:subagent-driven-development for independent owned pieces. Follow the existing shared agent-board workflow; do not create an unrelated clean worktree that omits the current uncommitted implementation.

**Goal:** Run and replay simultaneous, independently owned platoon missions with deterministic reserve allocation under one Operations commander.

**Architecture:** One team host and authoritative team services; persistent platoon execution contexts reuse the existing coordinated pipeline. Add team mode explicitly and preserve the omitted/default single-platoon path. Scenario resolution, referee tracking and replay grouping are first-class parts of the implementation.

**Tech stack:** Existing Rust/Serde workspace, MiniBAR Strategy host, Python fixture tooling and JavaScript replay inspector. Reuse the existing Cargo cache at `runs/ach-809/target`.

**Spec:** [ACH-Multiple-Platoons-Spec.md](ACH-Multiple-Platoons-Spec.md).

## Global constraints

- Running `runs/parallel-continuation-2026-10-25` remains frozen and uninterrupted. New executables are copied to a new qualification directory; never replace a live executable.
- Native sides remain0 and1; each has exactly one native command sequence stream and one destructive sensor-event drain.
- All dynamic decisions use legal snapshots and trusted feedback. Referee truth is evaluation-only.
- Legacy omission preserves serialized config, action/decision ordering, RNG consumption and exact native controls.
- Team mode initially uses supplied forces, no production commitments and no Operations training. Reject unsupported configuration explicitly.
- Root owns shared runtime/contracts/adapter/inspector integration and Cargo/native reservations. Claude receives separate files only after interfaces freeze. Preserve unrelated dirty work; no commit/push is part of this request.

## Review focus

- Full team visibility must not auto-enroll siblings; deleting siblings from the snapshot must not remove real LOS witnesses, support, occupancy or the protected asset. Task2 pins this distinction.
- Delayed feedback and transfers at the same tick must never restore a stale owner's authority. Tasks1–3 pin recipient, epoch, identity and routing behavior.
- One objective's completion must not truncate its sibling's deadline or reset its success latch. Task4 pins horizon and final-observation behavior.
- Unsupported team Reach/occupation must be rejected rather than evaluated against the whole side; deaths/transfers must not multiply or erase team losses. Task4 pins rejection and attribution.
- Existing inspector assumes one record per side/tick; team evidence must not overwrite another platoon or break legacy captures. Task5 pins import, grouping and reconstruction.

## File ownership and interfaces

Use existing `PlatoonId`, `MissionId`, `MissionKey`, `UnitId`, `ControllerId` and `ProposalId`; do not add duplicate ID types. Public team structures live under a new `ach_core::team` module; simulator-specific spawn-name resolution lives in `ach_minibar::team`. New structs deny unknown fields and use checked identity allocation. Exact struct fields are introduced with their owning task and consumed unchanged thereafter.

Core configuration types: `TeamConfig { schema_version:u32, platoons:Vec<PlatoonSpec>, reserve:Vec<UnitId>, reserve_region:Region, allocation:AllocationPolicy, operations_interval:u64, budget:ResourceAmount }`; `PlatoonSpec { id:PlatoonId, settings:BotConfig, members:Vec<UnitId>, priority:u8, objective_region:Region, assembly_region:Region, desired_combat_value:f64 }`; `AllocationPolicy::{Fixed,ReserveByShortfall}`. Settings carry the existing mission/deadline/target and tactical options; `request_reinforcement` must be false, `budget` zero and sampled/teacher rollout disabled. Assembly region canonically supplies rally/arrival radius; settings.region remains broad authority. Both local regions must be valid and contained by authority; the resolved named target must lie in objective_region. The team budget is authorized once, with no jobs in this milestone. Root issues distinct mission/recipient IDs in sorted PlatoonId order while reusing existing order construction and validation, applying configured priority. Initial team mode supports only Raid/Destroy and Defend/ProtectUntil; reject other mission/success kinds explicitly. Team mode supports2..32 configured platoons, positive unique PlatoonIds, nonempty initial combat membership and a positive finite desired value. Every initial own living combat unit must appear exactly once in a platoon or reserve; embedded scout jobs may name only their platoon's members. Unexpected later own combat units explicitly enter reserve with an event. Empty membership after losses is a runtime report, not a configuration rewrite.

### Task1: authoritative assignment registry and recipient-aware missions

**Root files:** new `crates/ach-core/src/team/{mod,assignments,identity}.rs`; `crates/ach-core/src/{lib,missions}.rs`; tests `crates/ach-core/tests/team_assignments.rs`, existing `authority.rs`/`hierarchy.rs`.

**Interfaces:** `TeamAssignments` wraps a map `UnitId -> Option<PlatoonId>`, checked controller-to-platoon bindings and assignment history; ownership tokens remain in the one `Roster`. `ControllerIds::allocate() -> Result<ControllerId,CoreError>` and a checked proposal allocator produce team-unique IDs. `MissionBook::with_recipient(ControllerId) -> MissionBook` retains existing Default recipient10. `TeamAssignments::transfer(unit, expected:OwnershipToken, destination:Option<PlatoonId>, destination_owner:ControllerId, tick, roster:&mut Roster)` checks that destination_owner is already bound to destination and validates before mutation; it returns a serializable `AssignmentTransfer` containing old/new membership and epochs. Reserve controllers bind to None; squad/scout controllers bind to their actual platoon. Arbitrary caller-supplied ownership cannot override this map.

- [ ] Write tests for duplicate/foreign/noncombat assignment rejection; stale source token; wrong destination controller/platoon binding; atomic failure leaving registry/roster unchanged; epoch increment; reserve-to-platoon and platoon-to-platoon transfer; overflow; recipient mismatch; unchanged legacy recipient behavior.
- [ ] Root observes RED using `cargo test -p ach-core --test team_assignments --locked --offline --target-dir runs/ach-809/target` before implementation.
- [ ] Implement registry, checked identities and explicit MissionBook recipient. Parent remains Operations2. Do not derive identities arithmetically from arbitrary squad IDs.
- [ ] Verify focused tests, current roster/authority/mission tests, serialization and formatting. Freeze interfaces for Tasks2–3.

### Task2: persistent platoon execution contexts under shared services

**Root files:** new `crates/ach-core/src/team/{platoon,runtime}.rs`; refactor bounded tactical helpers from `runtime.rs`; tests `crates/ach-core/tests/team_runtime.rs`.

**Interfaces:** `TeamRuntime::new(TeamConfig) -> Result<Self,CoreError>`, `step(&ActorSnapshot,&AdapterFeedback) -> Result<TeamStep,CoreError>`, `observe_final(&ActorSnapshot,&AdapterFeedback) -> Result<TeamDecision,CoreError>`. `TeamStep { commands:Vec<CommandProposal>, decision:TeamDecision }`; `TeamDecision { tick:Tick, side:u8, operations:Vec<DecisionEvent>, platoons:Vec<PlatoonDecision>, transfers:Vec<AssignmentTransfer> }`; `PlatoonDecision { platoon:PlatoonId, decision:DecisionRecord }`. Each `PlatoonRuntime` receives the complete snapshot, explicit assigned squads, its MissionBook and mutable shared roster/proposal services. It never independently grants team budget or creates a Quartermaster. Keep per-mission Scheduler state and a final team roster/epoch/mission authorization pass.

- [ ] Capture read-only legacy control inputs and expected decisions/actions/hashes before source changes. Use representative Raid, Defend, Withdraw and scout/final-observation cases; native control execution belongs to Task6's frozen budget.
- [ ] Write two-context tests with opposing destinations; full sibling LOS/own protected asset; no sibling enrollment or command rights; independent revision/expiry; independent policy/formation/navigation state; unique proposal IDs; independent acknowledgments and witnessed-death ingestion.
- [ ] Extract the current tactical pipeline rather than implement a simpler alternate combat loop. Preserve legacy call order, fixed defaults, sampler stream and final-observation semantics. Separate local assigned-force feature calculations from full-team observation services explicitly; membership filtering must not erase legal observers or collision reservations.
- [ ] After an atomic transfer, issue CancelOrders and SetFireTarget(None) under the new ownership epoch before any receiving tactical orders. Mark the unit transferring and exclude it from tactical emission until both reset acknowledgments succeed; failed/unknown resets remain blocked. Prune old scheduler/fire/navigation state without dropping the native reset obligation. Test off-cadence transfers, delayed prior receipts, reset rejection, unrelated contexts and empty/lost cohorts. Native moving/firing transfer regression is part of Task6's frozen budget.
- [ ] Verify core tests and exact single-context parity. Unsupported experimental settings must fail clearly rather than silently fall back. No learning schema change in this task.

### Task3: deterministic Operations reserve allocator

**Independent files, Claude after interface freeze:** new `crates/ach-core/src/team/operations.rs` and `crates/ach-core/tests/team_operations.rs`. Root owns `team/mod.rs` registration and runtime calls.

**Interfaces:** pure `allocate_reserves(requests:&[ReserveRequest], candidates:&[ReserveCandidate]) -> Result<Vec<ReserveAllocation>,CoreError>`. `ReserveRequest { platoon:PlatoonId, mission:MissionKey, priority:u8, issued:Tick, shortfall:f64 }`; `ReserveCandidate { unit:UnitId, platoon:PlatoonId, value:f64, eta_seconds:f64 }`; `ReserveAllocation { platoon:PlatoonId, mission:MissionKey, unit:UnitId, credited_value:f64 }`. Absence of a candidate pair means no root-qualified route/time/capability. Inputs reject duplicate requests/candidate pairs, unknown recipient platoons, conflicting values for the same unit, nonpositive shortfall/value and nonfinite/negative ETA. Sort requests by descending priority, then issued tick/platoon/mission; sort candidates by ETA then UnitId; allocate each unit at most once until request shortfall is met. Caller calculates residual shortfall from returned credited values and never drops an unfulfilled request.

- [ ] Write tests for priority/ETA/stable ties, input permutation determinism, empty/insufficient reserves, one-unit-one-recipient, no route-qualified pair, invalid inputs and overshoot by one indivisible unit. Report residual shortfall; do not invent fractional units.
- [ ] Root observes RED, then Claude implements only these files. Root performs Cargo checks; Claude does not consume the shared build/native slot.
- [ ] Root constructs requests from legally observed health-adjusted assigned source value, qualifies armed candidate profiles/body-clear route/deadline using TerrainService, and applies allocations through Task1's atomic transfer. Skip unknown geometry with a blocker. Retain fixed-allocation control.
- [ ] Test unchanged requests do not transfer repeatedly, insufficient time stays blocked, a reserve cannot be stolen from Defend, and reserve holding uses separated formation stations. Source-value sizing remains a disclosed heuristic, not inferred combat power.

### Task4: optional MiniBAR team host, scenario resolution and outcomes

**Root files:** new `crates/ach-minibar/src/team.rs` and `crates/ach-minibar/src/team_runner.rs`; `runner.rs`, `lib.rs`, `evaluation.rs`, `evidence.rs`, `commands.rs`; tests `crates/ach-minibar/tests/team_{config,episodes,outcomes,feedback}.rs`. `ach-train` scenario validation rejects team mode for current PPO.

**Interfaces:** `EpisodeConfig.teams: [Option<TeamScenario>;2]`, omitted when both None. `TeamScenario { schema_version:u32, platoons:Vec<ScenarioPlatoon>, reserve:Vec<String>, reserve_region:Region, allocation:AllocationPolicy, operations_interval:u64, budget:ResourceAmount }`; `ScenarioPlatoon { id:PlatoonId, settings:BotConfig, members:Vec<String>, target_name:Option<String>, priority:u8, objective_region:Region, assembly_region:Region, desired_combat_value:f64 }`. `TeamScenario::resolve(&self, names:&BTreeMap<String,(u8,UnitId)>, snapshot:&ActorSnapshot) -> Result<TeamConfig,AdapterError>` resolves members/targets, requiring correct own/hostile role and initial legal enemy disclosure. Team settings require `settings.target=None` before resolution. On a team-enabled side, legacy `bots[side]` does not create another mission and legacy `mission_targets[side]`/`scout_assignments[side]` must be empty. One Strategy host enum owns either legacy HierarchyBot or TeamRuntime under one native side controller and PendingActions stream.

- [ ] Write legacy omission/roundtrip tests and refusal tests for unknown/foreign/noncombat names, duplicate members/objectives, conflicting legacy/team mission settings, missing initial target disclosure, invalid authority/assembly regions and unsupported production/learning settings.
- [ ] Preserve existing legacy branch; add explicit team host path. Collect owned supplements/actual displacement once per team. Drain destruction events once, legally distribute them, and route globally unique command feedback to its originating context. Team factories/builders remain quartermaster-owned, never combat members.
- [ ] Add keyed per-objective referee state with independent revision, violation, success latch/tick and final observation. Stop only when all required objectives on both sides terminate, or the declared maximum horizon. Do not erase completed objective evidence during later transfers.
- [ ] Reject team Reach/occupation/Withdraw/Hold/Delay until a separately reviewed arrival/occupation cohort contract exists; test rejection so the old all-side evaluator cannot accidentally grade them. Scope losses to assignment at destruction and retain one side-level combat/economy total. Test missing initial coverage, sibling scout-job forgery, reserve transfer and lost units, exact Defend deadline, one early Raid and one continuing Defend, and truncation distinct from failure. Legacy Reach/occupation retain existing parity controls.
- [ ] Ensure all team policies/options/assignments enter provenance and fingerprints. Current PPO rejects team scenarios rather than interpreting two objective rewards as a legacy episode.

### Task5: team evidence and review playback

**Root files:** `crates/ach-minibar/src/replay.rs`, runner artifact DTOs, `crates/ach-runner/src/inspector.rs`, existing viewer model/render/UI files discovered with `rg --files crates/ach-runner`; tests beside current inspector/viewer tests.

**Interfaces:** one legacy side-level decision per tick; optional `team` extension carries per-platoon decisions and assignment history. Optional `platoon_outcomes` contains side/platoon/mission/revision/status/physical success/actor confirmation/success tick/assigned losses. Native replay frames remain two team ActorViews. Empty extensions are omitted.

- [ ] Write importer/model tests for simultaneous missions, two local squad IDs from distinct platoons, transfer history, empty reserve, dead members and late mission completion. Legacy fixtures remain byte-compatible where serialization promises identity.
- [ ] Show all objective labels/rallies, stable platoon labels and membership selection, reserve status and Operations transfer/blocker events. Selecting a platoon filters decision context without hiding legal team contacts; do not add implementation detail to normal playback labels.
- [ ] Keep action-only reconstruction and verify every native state hash; no bot rerun during capture. Validate damaged/firing cues and fog remain intact.
- [ ] Browser-play one matched adaptive/fixed pair at initial assignment, first threat, reserve transfer, arrival, first damage, objective completion and final horizon. Retain screenshots/receipts and report anything unverified.

### Task6: finite end-to-end demonstration and qualification report

**Root files:** new `examples/bar-multiple-platoons/` manifest/scenarios/README; optional generator with focused Python tests; new results document and receipts under a unique `runs/ach-1097/` directory.

- [ ] Freeze fixture manifest, source/catalog/map/model hashes, exact runtime and acceptance before outcomes. Keep source-backed mixed-faction roles, adequate weapon funding and legal assembly capacity. No claimed superiority from passive/unequal opponents.
- [ ] Native budget: maximum32 episodes total, comprising8 legacy parity controls, up to20 team comparisons/negative cases, and4 full-capture/reconstruction calls. No unrecorded retry, overwrite or extra search. Each failure stays on record. Preregister exact case allocation before using this budget.
- [ ] Demonstrate at least two simultaneously active missions, nonoverlapping ownership, legal reserve transfer under changed pressure, explicit unfulfillable requests, correct per-objective outcomes and no rejected native actions in positive cases. Include one matched fixed-allocation control, two faction mixtures and varied force sizes; held-out broad Operations learning is future work.
- [ ] Run focused tests, then appropriate workspace tests, strict Clippy, formatting, Python/viewer checks and `git diff --check`; report unrelated failures separately. Use existing cache and a short coordinated source/build freeze, then copy qualified binaries before native collection. Current frozen campaign is untouched.
- [ ] Update board, guide and implementation status with actual results, replay links, remaining limitations and what can be run. Do not describe the first deterministic demo as learned Operations or general strategic superiority.

## Execution and review order

Root implements Tasks1–2 and shared seams. Claude may review fixtures/acceptance while those interfaces settle, then own Task3 only. Independent read-only reviews check authority/feedback and evaluation/playback boundaries before native qualification. Construction work stays disjoint under ACH-1091. Every implementation task needs an observed failing regression and passing verification before claiming completion; no broad rewrite or new full-game economy in this milestone.

## Implementation status - October25

Tasks1-5 are implemented and checked. Task6's finite32-call pilot is collected; legacy parity and reconstruction pass, while tactical results are mixed and conditional negative reason coverage is partial. The final numerical dust guard has focused regression plus40 initial-team checks; no second native campaign was collected after that correction. See [results and limitations](ACH-Multiple-Platoons-Results.md) and the [runnable guide](../docs/MULTIPLE-PLATOONS.md). Learned Operations and economy/construction execution remain later milestones.
