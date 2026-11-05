# Strategic Opening Implementation Plan

> **For agentic workers:** Use subagent-driven development or executing-plans task by task. Keep the independently frozen overnight campaign unchanged.

**Goal:** Add a real scripted Strategy parent to opening Operations and Quartermaster.

**Architecture:** A pure core controller emits persistent strategic intents and conserved category admission caps. The opening adapter consumes legal actor/mission/job feedback, updates allocation metadata through TeamRuntime and gates discretionary Build/QueueProduction under the original budget ledger.

**Tech stack:** Existing Rust workspace and MiniBAR adapter; existing Python owned-process tooling for bounded evidence.

**Spec:** [ACH-Strategic-Opening-Spec.md](ACH-Strategic-Opening-Spec.md).

## Global constraints

- Default off; omitted wire fields and legacy execution remain unchanged.
- Operations and Quartermaster stay peers; Strategy emits no engine command.
- Preserve actual full-cost authorization and independent streaming cash checks; never mint/reset lifetime budget.
- Preserve guard, ownership/epoch/reset, geometry and terminal-mission boundaries.
- Frozen overnight code/data remain immutable during live development.
- Root owns shared registration/index/build windows; serialized Cargo lock `runs/ach-809/cargo.lock.d`, release target `runs/ach-809/target`, `-j2`. No broad native test suite or old budget reuse.

## Review focus

1. Repeated reallocation after partial/canceled work must not reset charged authority.
2. Authored factory queues must cross the same gate as dynamic construction.
3. Reprioritizing missions must not reset tactical state or epochs.
4. No visible enemy opportunity must not become a hidden Raid target.
5. Truncated logs, unavailable feedback and failed bootstrap must remain explicit without invented success.

## Task 1: Pure strategic controller and opening allocation metadata

Files: NEW `crates/ach-core/src/strategic_opening.rs`; NEW `crates/ach-core/tests/strategic_opening.rs`; narrow `crates/ach-core/src/team/opening.rs`; module export in `lib.rs` (root).

Interfaces: agree exact types/signatures with root before adapter work. Public serializable config/posture/input/intent/decision/category types; deterministic stateful controller; category admission check and charged-work reconciliation. `TeamRuntime::update_opening_allocation(id, priority, desired_combat_value, tick)` changes only validated live opening allocation metadata, not mission or members.

- [x] Write behavioral RED tests for the spec's budget, feedback, dwell and metadata invariants.
- [x] Run only pure focused tests and observe the intended failure.
- [x] Implement the minimum controller and allocation metadata API; no MiniBAR/world dependency.
- [x] Verify focused tests, formatting and independent spec/code review.

## Task 2: Opening host and Operations consumers

Files: NEW `crates/ach-minibar/src/opening/strategic_runner.rs`; NEW focused host/config/Operations tests; narrow `runner.rs`, `operations.rs`, optional `adaptive_runner.rs` offer filtering, `mod.rs` exports.

- [x] Freeze the optional per-side config API and omission/validation behavior.
- [x] RED tests for both real Build and QueueProduction final-admission gates, bootstrap latch, post-cancel charges and ordinary failed-cash deferral.
- [x] Build input from current actor/team/bridge/ledger observations; compute exact held/spent category usage.
- [x] Set allocation metadata through existing team authority; use strategic priorities for new and live normal contexts while protecting construction guards.
- [x] Filter unaffordable dynamic offers without hiding legal alternatives; still enforce final admission for every discretionary job.
- [x] Add bounded omitted-when-off strategic decision/admission reports to results; no higher-layer PPO records.
- [x] Verify disabled parity, fixed opponent isolation and feedback affecting actual subsequent admission.

## Task 3: Demonstration and review

Files: NEW `examples/bar-opening/strategic-v1/` preparation/configs, NEW root-owned contract/controller under `runs/ach-1226/`, results report and board updates.

- [x] Prepare two assignments/two situations, disabled control and stress case without inspecting outcomes; pin exact inputs/criteria.
- [x] Build/freeze a new executable/source closure and register a fresh at-most-six-call contract with owned cutoffs and bounded captures.
- [x] Execute the declared cases; retain failures and distinguish source correctness from useful physical concurrency.
- [x] Independently review whole integration, reconcile findings, run required focused checks and document actual result/limitations.
- [x] Update board with remaining upper-layer and training follow-ups. No automatic policy promotion or commits outside the requested concern.

## Reconciliation ledger

Independent review completed against both originals. Root accepted and entered all four corrections: persisted per-decision-epoch caps; exact prepared-prefix exemption and real Build/Produce readiness with no pre-latch discretionary bypass; synchronized allocation metadata including guard handoff; conservative unknown accounting/feedback. Targeted tests belong to Tasks1/2. The reviewer explicitly permits proceeding after these clarifications, which are now part of the spec.

Ruling: implement script-first integration, per-side opt-in, mandatory-bootstrap grandfathering, original conserved lifetime authorization with reallocated free authority, fixed composition recipes and no live-job preemption. This demonstrates an upper-layer parent without claiming learned macro behavior. If insufficient for a later full strategic planner, its typed boundary is replaceable.

Ruling: continue in the existing shared dirty checkout with explicit file claims and serialized builds. The current feature depends on 449 frozen files of uncommitted work and a relative sibling MiniBAR path; a HEAD-only worktree would omit those dependencies. Training is isolated by its complete frozen executable/source/data/Python bundle, not by mutable live source. No reset/stash or unrelated file staging is allowed.


## Native findings and bounded source regressions

The original six-call comparison is CLOSED: five9,000-tick completions and one disabled-control failure at5481 with BudgetUnavailable. All four raw captures remain; only three regenerable HTML duplicates were compacted with source-hash receipts. Concurrency acceptance was missed: the captured Raid contexts had no damaging members. This verdict is not relaxed. Normal assignments produced identical physical outcomes; energy-stress Military dispatched one Warrior120ticks earlier with the same release tick.

Ruling: fix two directly reproduced defects before delivery: the legacy host must defer unaffordable authorization rather than abort, and non-actionable bootstrap energy emergencies must not exhaust strategic record storage before activation. Both behavioral REDs were observed; focused GREEN and independent re-review passed. No new budget, cash reservation or policy authority is granted by these changes.

Ruling: register a SEPARATE prospective two-call engineering regression against the new frozen source/executable, with the unchanged disabled and recovery inputs. Preserve the original failed control and all consumed calls. Both new calls are compact, max9000ticks each, per-attempt180seconds, global900seconds,512MiB working cap,20GiB free floor,no retries. The original6comparison+new2regressions are8 conservative attempts, never a reset/refund. Recovery physical mechanics are compared with the preserved original while allowing improved diagnostics; no strategic superiority claim or case tuning.


## Delivery status

Implementation tasks, independent review, focused checks and registered demonstrations are delivered. [Results](ACH-Strategic-Opening-Results.md) preserves the missed useful-concurrency criterion, unchanged normal outcomes and incomplete strategic histories; checked implementation steps do not mark those experimental gates passed. The new supply/regional-defense follow-ups remain open.
