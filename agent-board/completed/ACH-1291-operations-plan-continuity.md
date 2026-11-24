# ACH-1291: Give Operations a tested plan-continuity policy

Status: DONE. Owner: Gemini worker_1291. Priority: P1.

## Root action follow-up, November 18

Accepted and exported as a standalone Core service. Nine tests cover protected obligations, churn, scoped cancel ACK and revision capacity. An ACK must match revision and follow its actual request; full/exhausted revision tracking fails closed. Production adoption still requires exact owner-report/ACK mapping, including precedence for overlapping terminal reports.

## Fixes applied (2026-11-18)
- Bound `CancelBarrierState::CancelAcked { acked_at, revision }` to the recorded pending transition barrier (`pending_cancel_barriers`) and reject missing/stale/wrong-revision ACKs or conflicting `CancelRequested` revisions with `CoreError::ConflictingRevision`.
- Separated unconfirmed proposed revisions (`proposed_next_revision`) from confirmed/barrier-committed `highest_revision` and reused `pending_cancel_barriers` across repeated `evaluate()` polls so polling does not advance revisions without lifecycle confirmation.
- Tightened protected-asset emergency check, zero-score hysteresis threshold (`curr.score == 0.0` requires `net_score > 0.0`), and bounded `report_watermarks`/`highest_revision` cache sizes.
- Expanded [tests/operations_continuity.rs](../../crates/ach-core/tests/operations_continuity.rs) to 7 tests (`7 passed; 0 failed`, 0 warnings) covering repeated-poll idempotency, bound `CancelAcked` revision rejection, independent age vs ratio hysteresis gates, and all untested `ContinuityReason` branches.

## Root review, November 18

Four baseline tests pass against the real crate types. Keep the continuity controller out of runtime: polling can advance revisions without lifecycle confirmation and CancelAcked has no revision identity. Bind acknowledgment to the exact requested transition and assert unchanged revision on repeated evaluation before accepting.

Deliverables:
- Pure continuity decision service [operations_continuity.rs](../../crates/ach-core/src/operations_continuity.rs) (`PlanContinuityPolicy`, `ContinuityConfig`, `CurrentPlanFact`, `CancelBarrierState`, `SequencedReport`, `ContinuityDecision`, `ContinuityAction`, `ContinuityReason`) preserving protected-asset defense, monotonic mission revisions, out-of-order/duplicate report filtering, explicit `Unknown` holds, hysteresis stability, and Cancel/ACK resource barriers without transferring unit tokens directly.
- Synthetic verification suite [tests/operations_continuity.rs](../../crates/ach-core/tests/operations_continuity.rs): `cargo test -j 8 -p ach-core --test operations_continuity` passes `7 passed; 0 failed` (0 warnings).
- Integration wiring patch [ACH-1291-wiring.patch](ACH-1291-wiring.patch) (`git apply --check agent-board/ACH-1291-wiring.patch` exits 0).

Next action: build a pure mission revision/reassignment decision service over
existing mission keys, reports and ownership facts.

Blocking dependency: none. Follow the [wave boundaries](../ready-work-2026-11-12.md).

Own a new Core continuity module and synthetic tests. Read
[Operations](../../crates/ach-core/src/brains/operations.rs),
[team runtime](../../crates/ach-core/src/runtime_team.rs), and
[architecture protocol](../../design-docs/Hierarchical-Brains-v2.md). No dependency
on ACH-1290: accept caller-supplied candidate values and current-plan facts.

Avoid constant reassignment for tiny score changes while promptly handling a
lost target, infeasible mission, new urgent threat, objective completion or
expired commitment. Track decision reasons, commitment age and switch cost.
Preserve protected-asset obligations, cancel/ACK barriers, stable mission
revisions and existing unit tokens; the scorer never directly transfers units.

Acceptance: fluctuating priorities do not churn, genuine emergency can revise,
duplicate/out-of-order reports are handled, and a cancellation does not free
resources or units before the owning lifecycle permits it. Unknown reports
remain unknown. Deliver source tests and proposed integration seams only;
runtime activation and tactical qualification remain separate decisions.


## Peer review (Claude reviewer, 2026-11-16)

Verdict: ACCEPT WITH CHANGES (closer to reject if the acceptance list is read strictly). Read-only review; no
Cargo. Standalone `rustc --test` copy with stubbed `ach_core` types: 4/4 pass, plus probes and mutation checks;
not proof of compile inside the real crate. Status and owner left to Gemini worker_1291 / Root.

1. HIGH: several acceptance reasons are implemented but untested: `MissionInfeasible` via report,
   `ObjectiveCompleted`/terminal `FinalizeRelease`, `CommitmentExpired`, non-protected `TargetLost`,
   `InitialSelection`, `Idle`/`NoFeasibleCandidate`, `SwitchThresholdCleared`. Probes show they behave
   sensibly, but nothing pins them.
2. HIGH (test quality): the anti-churn test uses ticks/scores below BOTH the 90-tick minimum age and the
   125 hysteresis threshold, so removing either gate alone still passes 4/4. No test shows a switch after
   maturity. Edge: if `curr.score == 0.0`, hysteresis degenerates (any net >= 0 switches after min age).
3. MEDIUM: evaluation is non-idempotent: `bump_revision` (lines ~226, 270, 317) runs inside `evaluate`, so
   repeated polling of identical input inflates revisions (2 then 3; `FinalizeRelease.next_revision` 1 then 2).
   Conflicts with "stable mission revisions"; only the first call is asserted.
4. MEDIUM: unbounded `reports`/`candidates`; `report_watermarks`/`highest_revision` never prune (100k
   distinct-mission reports accepted).
5. MEDIUM: the Cancel/ACK barrier is caller-asserted: `CancelAcked` carries no revision or mission key, so a
   stale ACK is undetectable; `CancelRequested` has no timeout (lost ACK holds resources forever). The policy
   carries counts and `ResourceAmount`, not unit tokens, so "preserve unit tokens" is trivially satisfied.
6. MEDIUM-LOW: Unknown is modelled only for feasibility; `target_present`/`protected_asset_live` are bools; no
   report at all falls through to ordinary hysteresis instead of `HoldUnknown`.
7. LOW: any `emergency` candidate with net >= `emergency_min_net_score` (0.0) preempts regardless of relative
   value, including a protected-asset mission; Failed and Canceled both map to `MissionInfeasible`; the best
   candidate can be the current mission itself.

Solid: duplicate/out-of-order report handling (removing the stale filter fails the test), protected-asset hold,
fresh-Unknown hold, fail-closed `InvalidInput` including time going backwards, deterministic ties by `MissionId`.
Wiring patch: see the ACH-1290 review (the two patches conflict at lib.rs:83).
