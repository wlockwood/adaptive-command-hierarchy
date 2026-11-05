# Five-Minute Opening Implementation Plan

> **For agentic workers:** Use superpowers:executing-plans for shared integration. Delegate independent files through the board after reading the approved specification. Steps use checkbox syntax.

**Goal:** Run a real commander-start economy, production and contested multi-platoon opening for 9,000 ticks with trustworthy accounting.

**Architecture:** Add explicit construction contracts and a Quartermaster-owned job state machine. A native result/event bridge records physical-tick evidence; a separate opening mode schedules deterministic investment and Operations policies without changing frozen platoon inputs or supplied-force scenarios.

**Tech Stack:** Rust, existing serde/serde_json, Python source exporters, MiniBAR native simulation.

**Spec:** [ACH-Five-Minute-Opening-Spec.md](ACH-Five-Minute-Opening-Spec.md), approved by the user on 2026-10-26, including implementation and up to 48 native qualification calls.

## Global constraints

- First horizon is 9,000 ticks at 30 Hz; preserve the current frozen campaign.
- Start one Armada commander per side, 1,000 metal/energy and qualified 1,000 total storage each; no supplied army.
- Keep metal/energy separate, ownership authoritative, and actor knowledge legal.
- Native calls: maximum 48 including failures/repeats; allocation A16/B8/C16/D8; maximum six full captures. Register calls before executing.
- Reuse `runs/ach-809/target`; do not create another large cache or replace a running executable.
- Preserve concurrent source/board work. No commits or pushes requested in this turn. Use the shared checkout because it contains required uncommitted integration and externally monitored board jobs; do not reset or migrate it.

## Review focus

- Lost, duplicate or late execution receipts must not create a second project: Task 1 tests job identity and unresolved deadlines.
- A destroyed builder or canceled frame must retain sunk spend: Tasks 1Ã¢â‚¬â€œ3 test cancellation/loss reconciliation.
- Decisions between physical ticks must retain completion and income events: Task 3 tests delayed consumption and final tick.
- Hidden occupancy must not become a free candidate/validity oracle: Tasks 2Ã¢â‚¬â€œ3 test paired hidden worlds before attempted commands.
- A project costing more energy than storage must still finish with income: Tasks 4Ã¢â‚¬â€œ5 test streaming cash flow and above-capacity costs.

## File responsibilities

- `ach-core/src/opening.rs`: construction IDs/facing/lifecycle evidence and bounded job state; no native dependency.
- `ach-core/src/contracts.rs`, `lib.rs`: Build/CancelConstruction commands and public exports.
- `patches/minibar-opening-protocol.patch`: reproducible native command acknowledgments, owned cancellation, route fix and generation evidence; native sibling application recorded separately.
- `ach-minibar/src/commands.rs`: command translation and coarse actor rejection.
- `ach-minibar/src/opening/{mod,bridge,runner}.rs`: opening configuration, owned native evidence and finite deterministic execution.
- `ach-runner/src/bin/ach-opening.rs`: standalone opening command, avoids changing existing CLI parsing.
- `tools/prepare-opening.py`, tests, `examples/bar-opening/`: new source-derived opening catalog/maps/plans with provenance.
- Later `ach-core/src/opening_policy.rs` and team runtime: investment choice, dynamic objectives and reserve handoff.

### Task 1: Pure construction contracts and job lifecycle (Stage A)

**Files:** create `crates/ach-core/src/opening.rs`; modify `lib.rs`, `contracts.rs`, and existing exhaustive command consumers; test `crates/ach-core/tests/opening_construction.rs`.

**Interfaces:** `ConstructionId(pub u64)`; `BuildFacing::{South,East,North,West}`; `ConstructionJob::new(job: JobId,builder: UnitId,definition:String,deadline:Tick)`; `apply(&mut self,event:ConstructionEvent)->Result<(),CoreError>`; `expire(&mut self,now:Tick)`; public read-only job state/spend/project/frame. Events carry job, tick, stable identities and cumulative `ResourceAmount`. Terminal states distinguish Canceled/Lost/Unresolved/Completed; Productive is evidence, not a terminal substitute for completion.

- [x] Write tests for dispatch acceptance without execution, stable project correlation, cumulative spend, duplicate evidence, invalid revisions, deadlines, cancellation retaining spend and lost builder/frame.
- [x] Run the focused core test and observe missing API failures.
- [x] Implement the pure job state and add `CoreCommand::Build {builder,definition,position,facing,job}` / `CancelConstruction {builder,project,job}`. Add `unit()` coverage; retain old serialization semantics.
- [x] Run focused core tests, existing ownership/production contract tests and compile all command matches. Expected: pass.

### Task 2: Native project protocol (Stage A)

**Files:** patch MiniBAR `src/{world,strategy}.rs`; retain patch and sibling baseline hashes under this repository. Helper owns patch preparation only; root applies authorized source changes with tool permissions.

**Interfaces:** result-bearing `WorldEvent::BuildExecuted {side,sequence,builder,project_id:Option<ProjectId>}`; owned project-ID strategy cancellation with confirmed receipt; per-entity actual generation event. Preserve existing variants and numeric rejection codes. Expose only side-owned evidence to ACH.

- [x] Write native integration tests through `ach-minibar/tests/opening_native.rs`: execution ack, unplaced cancellation, ownership rejection, cumulative spend retained, blocked builder route and generation/income units.
- [x] Observe failing API/behavior before applying the patch.
- [x] Implement native acknowledgment, owned project cancellation, generation capture at real gather time and safe unreachable builder behavior; preserve active completed worlds and existing movement mechanics.
- [x] Apply the reviewed patch; run focused native tests. Expected: pass without direct movement through blocked terrain or fake cancellation.

### Task 3: Command bridge and physical-tick recorder (Stage A)

**Files:** modify `ach-minibar/src/commands.rs`, create `ach-minibar/src/opening/{mod,bridge}.rs`; test `ach-minibar/tests/opening_bridge.rs`.

**Interfaces:** `OpeningBridge` records emitted job/proposal/native sequences and drains owned `ConstructionEvent`s plus per-asset production samples. Native progress and spend are read only for projects already proven owned; no authoritative placement preview enters actor candidate construction. Existing `PendingActions` translates explicit Build/cancel commands.

- [ ] Complete every bridge-boundary exercise: own-event filtering, stable receipts, buffering, leases and unresolved jobs pass. Pure siting has no World input and is deterministic from legal knowledge. An explicit paired-hidden-world runtime regression remains deferred; do not describe it as executed.
- [x] Observe failing bridge tests, implement event buffering/correlation, and run them plus existing command tests. Expected: pass.

### Task 4: Source-backed fixture and runnable construction smoke (Stage A)

**Files:** create exporter/tests, `examples/bar-opening/{inputs,scenarios}`, `ach-minibar/src/opening/runner.rs`, and `ach-runner/src/bin/ach-opening.rs`.

**Interfaces:** `OpeningConfig` serializes catalog/map paths, explicit resources/storage, horizon and deterministic builder steps; `run_opening(&OpeningConfig)->Result<OpeningResult,AdapterError>`. CLI `ach-opening --scenario PATH --out DIR` writes compact result, manifest and lifecycle evidence. No implicit training launch.

- [x] Export tests assert actual source commander income, solar negative upkeep, menu closure, missing source refusal, implicit menu support, extraction units and finite stock/storage. Native smoke assertions: no-build commander income, mex+solar completion and attributable income.
- [x] Observe failures; implement source export with hashes, actual native schema and declared approximation limits. New fixture never rewrites existing million-resource combat inputs.
- [x] Implement native runner using the same explicit owned commands; register Stage A episode IDs/expectations in `runs/ach-1104/qualification.jsonl` before each call. Unit mechanics tests with stepping count as native calls and are registered too; pure tests do not.
- [x] Run smoke, cancellation/stall/loss cases within Stage A's allocation. Expected: acknowledged builds, correct stocks/production, no missing physical-tick evidence. Write results and exact executable/source hashes.

### Task 5: Factory production and opening policy (Stage B)

**Files:** extend opening runner/bridge; create `ach-core/src/opening_policy.rs`; extend existing Quartermaster as needed; tests `opening_production.rs` / pure policy tests.

**Interfaces:** deterministic `OpeningPolicy` consumes legal own economy/capabilities/assets and emits prioritized investment jobs; factory release uses existing production protocol and stable job IDs. One authorization ledger per team, explicit cap distinct from native cash; forecasting does not credit unearned resources.

- [x] Tests assert lab/constructor/mobile release, distinct builder leases, no duplicate ownership registration, above-storage streamed energy cost, cash-starvation recovery and sunk costs.
- [x] Implement commander mex/solar/lab opening, constructor expansion and LLT; produce a source-supported role mix. Preserve own static/commander fire behavior; no builder membership in mobile platoons.
- [x] Register/run at most eight native calls; demonstrate LLT firing and mixed production. Expected: no idle deadlock waiting for total cost in bank and no invented income.

### Task 6: Dynamic missions and contested opening (Stage C)

**Files:** extend team runtime/host and opening runner; tests in existing team suites plus `opening_teams.rs`.

**Interfaces:** stable-ID mission create/revise/retire on asset lifecycle; completed combat enters reserve then normal epoch/reset/arrival handoff. Opening horizon overrides supplied-force mission-terminal stopping only in opening mode.

- [x] Tests assert a newly built mex gains an exact-asset Defend objective, its loss revises it, each released unit gets one owner, zero initial combat does not end the episode, and existing supplied-force behavior is unchanged.
- [x] Wire deterministic economic/Operations priorities on both sides while preserving frozen platoon/unit policies; do not introduce opening PPO implicitly.
- [x] Register/run up to 16 calls, including at least four full 9,000-tick matches with both orientations. Expected: both economies and produced forces act simultaneously; report all failure families.

### Task 7: Defense placement, terrain and evaluation (Stage D)

**Files:** new opening candidate/scorecard modules, scenario generator and tests; reuse existing range/terrain helpers; incorporate Claude ACH-1105 review.

**Interfaces:** legal site candidates with costs, access, native weapon coverage and protected-asset IDs; 60-second checkpoint score vector and terminal result, no arbitrary combined reward.

- [x] Tests assert factory exit clearance, slope rather than elevation eligibility, useful cannon firing from elevated sites, unreachable hill rejection, separate starting stock/income/overflow and no double reward for metal integral/rate.
- [x] Compare no-defense/local-LLT/choke-battery/greed/fortress policies on fixed paired starts and held-out whole layouts. Optional MRPC branch only if actually affordable/completed. Controlled attack probes may use declared supplied forces but are not represented as commander-start matches.
- [x] Register/run at most eight calls; retain pressure and placement ablations, at most six full captures across all stages. Produce replays with projects/jobs/resources and existing combat/terrain layers.

### Task 8: Review and handoff

- [x] Fresh independent review of changed code and Stage AÃ¢â‚¬â€œD evidence; resolve important issues with focused regression tests.
- [x] Run relevant core, adapter and runner tests, formatter on changed Rust files and whitespace/link checks. Record unrelated baseline failures separately.
- [x] Update board, plan checkboxes and `ACH-Five-Minute-Opening-Results.md` with exact implemented stages and remaining gates. Provide runnable commands. Do not launch extended training before a qualified opening baseline and new training manifest exist.

## Execution ledger

- 2026-10-26: User approved design and implementation. Plan self-review maps all approved stages to Tasks 1Ã¢â‚¬â€œ8. No additional plan approval needed; prior authorization explicitly covers writing it and implementing.
- Ruling: work in the existing shared checkout, preserving all unrelated changes, rather than creating a worktree from committed HEAD that omits the multi-platoon integration. Use task-file reservations for helpers; no unrequested Git mutation.
- Pre-flight: Tasks 1/3 share Build/cancel and event types; freeze those signatures before implementation. Tasks 2/3 share native receipt names; native helper must deliver patch before bridge qualification. Tasks 3/4 share runner evidence; Tasks 5/6 share production ownership. Existing frozen campaign uses copied executable and inputs; never modify those files.

## Qualification disposition

A and B mechanics and C integrated opening are qualified locally. Task 7 implementation and all eight preregistered D calls are executed; the defense-comparison and opening-learning readiness gate remains **unmet**. Neither unattacked fortresses nor late unfinished greedy mexes are positive teaching evidence. The central choke loses both frames; the shifted choke engages. No policy is promoted, no extra D calls are authorized by the unused global remainder, and no opening training is launched. See [results and commands](ACH-Five-Minute-Opening-Results.md) and [ACH-1120](../agent-board/completed/ACH-1120-opening-pressure-safety.md) for the next bounded pressure/safety comparison. Checkmarks above record execution, not successful policy selection.

- Calls used: 33/48 total, with A15/B4/C6/D8; six of six full captures. Failures and repeats remain recorded.
- Source inputs used for Aâ€“C are retained. New terrain inputs correct static slope units and enable the existing height-aware envelope. The optional Guard probe initializes supplied activation explicitly and does not qualify economical construction or passive activation.
- The independent review identified factory reset, lost authorization, expired kill credit, missing compact casualty details, historical plan-completion loss and companion replay provenance. All material source fixes are integrated. Same-step unknown casualty metadata is now explicit, and completion history survives later losses.
