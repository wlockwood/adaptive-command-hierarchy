# ACH-1044: Parent-authorized escort rescue and survivor release

Status: DONE / ROOT ACCEPTED. Owner: Codex rescue_parent_policy; accepted by Codex root November 3, 2026.

Current state: Bounded implementation and corrected exposed comparison delivered; root acceptance pending. The actual opt-in assessment-driven Operations parent, explicit unknown/value priority, immutable named goals and independent post-loss child execution are implemented. Final canonical Core1407/Host285 (2 ignored), policy11 and execution15 pass. Corrected v3 completes six separately registered calls with zero native rejection: only-fast child arrives709/book Completed714; uncertain child arrives764/book Completed768 despite explicitly abandoned artillery loss130/71. Actual residual Failed/LostForce receipts charge135 metal/2200 energy once under unchanged189/3100 cap; original full-named goals independently fail900. All controls and retained policy output are byte-identical to the preserved v2 negative window. [Final report and limitations](../../runs/ach-ready-rescue-parent-20261103/final-report.md), [frozen v3 receipt](../../runs/ach-ready-rescue-parent-20261103/source-freeze-v3/receipt.json), [closed corrected window](../../runs/ach-ready-rescue-parent-20261103/native-v3/controller-v3/closed.json), [independent corrected audit](../../runs/ach-ready-rescue-parent-20261103/corrected-v3-summary.json).

Next action: None for this bounded implementation and exposed development comparison. Root reviewed the source/loss correction, stronger physical-arrival acceptance, all six outcomes and independent reconstruction. Archive the task while preserving both separately spent six-call windows and the earlier four-call v5 protocol evidence. The policy remains opt-in.

Remaining work: None within the accepted bounded scope. Limits remain explicit: the prospectively viable escort cell loses artillery in both arms, all original full-named goals fail, no useful own fire is demonstrated, and uncertain policy loses81 more metal/1300 more energy than control while preserving the specifically prioritized Pawn. The v3 result qualifies bounded independent child rescue execution and honest paired outcomes, not general tactical/resource superiority, calibrated risk, learned Operations or default promotion. All native allowances are spent/closed. Broader strategic quality belongs to the continuing ACH-1217 work.

This summary is authoritative for current workflow. Dated progress and previous status labels below are history; their test results do not mean this parent task is finished or currently running.

---

November 3 next milestone: the immutable original seal now validates a named survivor/residual dry-run with finite independent orders, exact protected-abandonment/unknown-consent accounting, checked transfer epochs and partitioned child metal caps. A full-original-name Reach observation stays independent of child arrival. Fourteen focused obligation tests and the full334-test Core library suite pass with plain rustc; this creates no worker, transfer, mission closure, loss enforcer or Release authority. [Implementation, exact evidence and remaining shared transaction hooks](../../runs/ach-board-20261103/rescue-scale-next/README.md). Parent stays open; no native budget was opened.

November 2 source coordination: root has applied the separately prepared ACH-1213 bounded pure ledger. The non-Claude ACH-1048 support slice adds actual default-off progress reset/replay/stop handling and actor refuge evidence, but it never submits a rescue directive, changes a roster obligation or grants abandonment authority. The full parent input, fresh assessment, prepared atomic named-child transaction and stop/quarantine barrier remain separate ACH-1044 integration work. See [source report](../../runs/ach-1217/armed-refuge-progress.md); no new native/training budget was spent.

Independent P1 review then corrected full-ticket binding, checked same-tick receipt authority, post-commit release currency, immutable original mission/parent/cohort accounting and the explicit 128-member bound. The old partial matcher was observed accepting a forged after-revision in a controlled mutation check, restored byte-identically, and the final ledger target passes all 27 tests. Public effect receipts now require the checked APIs; actual post-transfer authority/child application remains unavailable and fails closed. See [independent ledger review and exact verification](../../runs/ach-1217/review-rescue-ledger.md). No v1 rescue contract, native budget or runtime abandonment policy changed.

Claim (Claude, 2026-10-30): new files `crates/ach-core/src/team/rescue.rs`, `crates/ach-core/tests/rescue_policy.rs`, `design-docs/ach-1044-rescue-contract.md`; exactly one registration line `pub mod rescue;` in `crates/ach-core/src/team/mod.rs` (no other agent page claims that file). No runner/Operations/runtime edits. No native episodes.

### Delivery (Claude, 2026-10-30)

- Files: `crates/ach-core/src/team/rescue.rs` (v1 contract, validation, serde, `compare_options`, `effect_at`), `crates/ach-core/tests/rescue_policy.rs` (19 tests), `design-docs/ach-1044-rescue-contract.md` (contract, enforced rules, Operations integration needs, limits). One line `pub mod rescue;` added to `crates/ach-core/src/team/mod.rs`.

- API: `RescuePolicyMode` (default Disabled), `RescueAssessment`/`OptionAssessment`/`RescueDirective`/`RescueContext`, `validate_directive`, `compare_options`/`OptionVerdict`, `AcceptedRescue::effect_at` returning `RescueEffect`, `ReleasePlan::revalidate`, `RescueRefusal::core_error`.

- Commands (serialized under `runs/ach-809/cargo.lock.d`, `CARGO_TARGET_DIR=runs/ach-809/target`, `-j2`): `cargo test -j2 -p ach-core --test rescue_policy` gives 19 passed, 0 failed. `cargo clippy -j2 -p ach-core --lib --tests -- -D warnings` reports nothing in the new files; it fails on an unrelated existing test (`opening_investment`, clippy::type-complexity) that this task does not own. Scoped `rustfmt --edition 2024` applied to the two Rust files.

- Limits: pure contract only. The existing event-only escalation is still not an implemented parent decision; nothing is wired into Operations, runtime or an executor; there is no native evidence; validation checks consistency, not the truth of caller-supplied bounds. See the design note.

- Native budget: the six-call paired experiment below is NOT authorized by this delivery. It needs a separately approved bounded budget after Operations integration exists (assessment builder, `OperationsInput`, roster-scoped obligation, mission-revision acknowledgment).

Remaining action: Develop and freeze the typed parent authorization/directive/revision/lease contract and pure acceptance cases for retaining escorts versus releasing named survivors. Do not treat the existing event-only escalation as an implemented parent decision or authorize native comparisons implicitly.

This is the current review disposition. Earlier status, owner and source-window notes below are historical; preserve frozen evidence and obtain a new bounded contract before additional native work.

---

Status: PROPOSAL, NOT IMPLEMENTED. Scope: decide whether to continue escorting slow assets or release named survivors, using resource value, loss risk and escape feasibility. ACH-1040 remains default-off execution; ACH-1043 owns fixture/opponent repair. No source, training, objective or frozen-input changes are authorized by this document alone.

**Current gap.** `OrderlyWithdrawalReport` escalations are serialized into `DecisionEvent`; they do not enter Operations as a typed input or cause a release/replan. `OperationsController::order` currently receives a `MissionReport` and largely forwards configuration, with a scripted Hold-at-risk transition. Neither event logging nor switching to Escorted mode learns when to withdraw or authorizes abandonment.

## Proposed typed contract

Add these versioned, validated messages, with no executable release until parent acceptance:

```text

RescueAssessment {

  mission: MissionKey, roster_revision, observed_at, evidence_expires,

  protected: [UnitId], escorts: [UnitId], candidate_survivors: [UnitId],

  continue_escort: OptionAssessment, release_survivors: OptionAssessment,

  uncertainty: [UnknownFact], escalation: [Reason]

}

OptionAssessment {

  escape: KnownFeasible | KnownBlocked | Unknown,

  loss_risk: Unknown | CalibratedIntervals { model_id, horizon, per_unit },

  loss_value: Unknown | ResourceLossBounds { metal: [low, high],

                                         energy: [low, high] },

  evidence: [LegalEvidenceRef]

}

RescueDirective {

  schema_version, authorization_id, parent: ControllerId,

  mission: MissionKey, roster_revision, directive_revision,

  issued, expires, assessment_digest,

  protected: [UnitId], released_survivors: [UnitId],

  decision: ContinueEscort | ReleaseNamedSurvivors | ReplanGroup,

  allowed_region, authorized_destination, latest_review_tick,

  loss_budget: { metal, energy }, valuation: SeparateResources | ParentWeights,

  unknown_fallback: ReplanGroup | ReleaseNamedWithExplicitUnknownRiskConsent,

  abandoned_protected: [UnitId], reason

}

```

Require current parent ownership, exact mission/roster revisions, active leases and a monotonic directive revision. Named protected/released sets must be disjoint, observed own members; a release must list every protected asset whose escort obligation is relinquished. `ParentWeights` must declare units, weights, provenance and validity period; there is no default energy-to-metal conversion. `EmergencyRetreat`, deadline proximity, nominal force ratio and doctrine alone are insufficient. Expired/replayed directives cannot start or extend release; an acknowledged mission revision governs any release already executed.

**Decision evidence.** Compare both options over the same declared horizon: current own health, replacement costs, useful DPS/range and firing/movement gates; escort spacing/route blockage and measured progress; pursuer position/error, identified capabilities or unknown force; legal support at destination, travel/escape bounds, urgency and support arrival time. Missing contacts do not prove pursuer destruction. Native referee outcomes may evaluate a decision afterward, but cannot inform the actor's assessment. Declare which path/support facts remain unknown.

**Value and risk rule.** Replacement value remains separate metal/energy; remaining health changes risk and recovery prospects, not automatically the unit's resource price. Warrior costs 270 metal/3100 energy versus artillery 135/2200: risking the Warrior to save artillery requires an explicit justification of incremental escort losses versus protected value saved, including the rest of the group and mission utility. Compare *incremental* losses between options; do not compare only their total army prices. Accept robust dominance when one option's supported loss bounds improve both resources without violating mission constraints. If resources trade off, the parent must supply explicit valuation or choose deliberately; no hidden conversion. Uncalibrated tactical scores are not probabilities. Keep loss risk/value `Unknown` until a justified conservative bound or a calibrated, versioned model exists; the parent can explicitly accept unquantified risk, but must not label it an estimated probability.

## Delivery, timeout and objective accounting

Runtime must enqueue the latest typed assessment per active mission and pass it into an explicit `OperationsInput`, alongside mission status and the legal snapshot. Operations must consume/deduplicate it on its next eligible cadence, acknowledge the assessment and issue a parent directive/revised mission or an explicit pending response with `latest_review_tick`. Log submitted, consumed, decision, accepted/rejected and executed IDs; a DecisionEvent alone proves none of these transitions.

While risk is unknown, maintain bounded escort/reposition only until the parent's finite review deadline. At timeout, execute the *preauthorized* fallback: a supplied group replan, or a named survivor release with explicit acceptance of unknown risk and abandoned assets. A valid directive must contain enough authority/geometry for its fallback; reject one that merely schedules another indefinite wait. If no directive exists, the executor cannot abandon anyone: report unresolved parent authority and preserve current legal orders. This is an explicit incomplete-policy state, not a promise to solve permanent tethering locally. Immobility/stall alone never authorizes sacrifice.

A release requires an acknowledged mission revision and roster/lease updates. Preserve the original mission's completion/failure record; report protected assets left behind, their separate resource value and outcomes. Give released survivors an explicit Reach roster and assign any remaining protected group an explicit residual order. The current whole-roster Reach contract needs a roster-scoped success/obligation extension or equivalent explicit child missions. Do not silently remove a unit from the existing goal, expand its radius or claim original success from survivor-only arrival. Retain downstream native routing, spacing and firing gates.

## Bounded implementation and verification

1. Add schema/validation and roster-scoped obligation accounting; leave the policy opt-in. Wire assessment → Operations input → parent response → mission/roster acknowledgment → executor, including expiry and timeout handling.

2. Implement a deterministic parent rule using only justified feasibility/bounds and explicit unknown-risk consent. Keep learned Operations selection separate: choosing a Withdraw order/destination or learning a risk model is a later task, not credited to forced-order execution.

3. Test stale/wrong-parent/roster authority; disjoint named sets; separate resource dominance and conflicting tradeoffs; missing profiles/radar uncertainty; live disabled and dead protected units; feasible escort versus only-fast escape; finite unknown timeout; exact escalation consumption and execution acknowledgment; preserved original goal/leases; occupied destination/native spacing and useful fire participation. Check Warrior/artillery value justification explicitly.

4. One declared paired development experiment: three frozen exposed cases (viable escort, only-fast escape, uncertain force), one fixed seed, one fixed horizon, Escorted-only versus authorized policy: **six native calls, no retries**. Keep physical inputs/orders identical within each pair and record the policy intervention/revision as the sole intended difference. Report original and revised goal outcomes, all named survivors, protected/escort health and actual fire participation, realized separate metal/energy losses, arrival times, uncertainty and decision receipts. Predicted intervals must be distinguished from realized outcomes. No E3, reward changes, training or promotion; stop after this finite comparison for review.

## Tracking summary (2026-10-24)

Status: PROPOSAL READY. Owner: GPT-6.1 Sol Medium /root/orderly_withdrawal.

[Rescue/release contract](ACH-1044-rescue-policy.md); actual parent escalation, resource/uncertainty basis and explicit release authority; not implemented.

## Root staged contract check

Root independently ran cargo test -j2 --target-dir runs/ach-809/target -p ach-core --test rescue_policy: all19 passed, no World. This verifies pure contract tests only; parent input/directive execution, mission revision and lease changes remain unwired. Keep task open for review/integration rather than marking actual rescue behavior delivered. Native six-call comparison remains unspent and requires its separately frozen integration contract.

## Root review November 2, 2026

Delivered typed contract and19 retained pure tests accepted; runtime parent/lease/roster integration remains absent. [ACH-1204](ACH-1204-rescue-runtime-design.md) now specifies that exact integration and file ownership before source changes. Current mission roster revision is u64 while rescue uses u32: checked conversion or an explicit contract revision is required. No truncation or inference of abandonment authority. Proposed six native calls are not approved. See [review](../../runs/ach-1195/review-terrain-rescue.md).

## ACH-1217 execution update

The rescue ledger now rejects changed immutable tickets, stale authority and expired effects at public mutation boundaries. The actual parent/child mission and roster/lease transaction remains absent; no survivor abandonment or revised-goal success is enabled. Typed parent input is delegated in ACH-1221.

[Consolidated results and remaining gates](../../design-docs/ACH-Non-Claude-Results.md). Existing frozen evidence and prior native budgets are unchanged. Source validation is not tactical qualification.

## November 3 independent execution review

Reviewed actual acceptance and integrated the next bounded parent-input module through root-owned hooks. Independent review found and corrected late complete-ACK execution, oversized intake payloads, unsupported mission revisions and hash-only duplicate equality. The module exposes an Applying/Barrier/quarantine gate; root is validating its live integration. Operational rescue remains incomplete: no legal assessment builder, authenticated current-price/enforcement path, prepared atomic named-child release, original-obligation closure or native qualification. No budget was opened.

[Per-ticket acceptance, implemented corrections and verification](../../runs/ach-board-20261103/rescue-review.md). Source acceptance is not native or tactical qualification.

## November 3 P1/P2 freshness integrated; release remains open

Root authorized and reviewer applied the complete legal-evidence builder/current observation/typed posting/price binding/expected ACK follow-up. Actual-source direct-rustc verification passes421 tests. ACH-1221's bounded source delivery is accepted with default-off, real priced UnsupportedConstraint and conservative unavailable currency; actual release/child transaction, original-obligation closure, budget executor and native qualification remain open. ACH-1222's own-lifecycle reserve-delivery source scope is separately accepted without rerunning World.

[Canonical source acceptance and exact receipts](../../runs/ach-board-20261103/rescue-freshness/live-integration/README.md). Next source-only inspection targets the non-reserve atomic assignment prerequisite; it grants no Release authority or opening-host change.

## November 3: immutable original scope and prices integrated

Root reviewed and integrated the original-obligation seal. It stores the complete original order, exact original cohort and tokens, immutable per-ID definitions/prices and a single separate metal/energy replacement total. Read-only round and late population checks reject repricing, reduced membership, new units, stale tokens, budget renewal and authority expansion. Real source-price tests use Pawn and Warrior total 324 metal / 4000 energy. This is a callable prerequisite, not loss enforcement or a Release transaction. The default Withdraw cap still refuses real-priced sealing; no cap is silently raised.

[Source review, mutation test and precise remaining transactional boundary](../../runs/ach-board-20261103/rescue-obligation-source-review.md). Root current-source Cargo checks are in progress. Parent remains open for prepared workers/children/residual orders, original-outcome closure, post-transfer authority, actual dispatch/lifetime ownership, reset currency and native qualification.

## Current source verification and remaining execution boundary

Root integrated the borrowed atomic opening-context constructor. Preparation stages one new worker and simple registry/roster/identity state; dropping it aborts without mutation and commit has no fallible calls. Four actual legacy partial-state leaks have regression coverage, successful IDs/epochs/reset ACK behavior matches the old path, and independent peer review found no blocker. [Review](../../runs/ach-board-20261103/atomic-opening-platoon-independent-review.md).

A concurrent rescue_scale slice adds dry-run named-split and original-obligation observations. Independent review accepts its plan-only scope and immutable original cohort/prices/caps, not an actual survivor Release. [Review](../../runs/ach-board-20261103/foreign-rescue-obligation-independent-review.md). Global identity reservation, actual child/residual worker and mission commit, original closure, post-transfer currency, ledger consumption and priced-loss enforcement remain required. ParentDecision::Release is still refused. The integrated current Core suite passes 1316 tests; no actual split/native rescue is claimed.
