# ACH-1044 rescue/release contract (v1, frozen)

Source: `crates/ach-core/src/team/rescue.rs` (`ach_core::team::rescue`). Tests: `crates/ach-core/tests/rescue_policy.rs`. Pure data and validation; default `RescuePolicyMode::Disabled`; no Operations/runtime/runner wiring; no native evidence. Task: `agent-board/ACH-1044-rescue-policy.md`.

## Contract

- `RescueAssessment` (schema 1): mission key, roster revision, `observed_at`, `evidence_expires`, `protected`, `escorts`, `candidate_survivors`, per-unit replacement `unit_values` (separate metal/energy), two `OptionAssessment`s (`continue_escort`, `release_survivors`), a declared `uncertainty` list and the existing `WithdrawalEscalation` reasons as context. Each option has `escape` (KnownFeasible/KnownBlocked/Unknown), `loss_risk` (Unknown or `CalibratedIntervals` with model id, horizon and per-unit probability intervals), `loss_value` (Unknown or `Bounds` with horizon, basis and separate metal/energy intervals) and `evidence` limited to observation-legal `EvidenceSource`s. `digest()` is a deterministic FNV-1a over canonical JSON.
- `RescueDirective` (schema 1): authorization id, parent, mission key, roster revision, monotonic directive revision, issued/expires, `assessment_digest`, protected set, `decision` (ContinueEscort / ReleaseNamedSurvivors / ReplanGroup), released survivors, abandoned protected, allowed region + destination, optional `residual` order for protected assets that remain, `latest_review_tick`, `loss_budget`, `valuation` (SeparateResources or ParentWeights with units, provenance, validity), `unknown_fallback` and a reason.
- `validate_directive(mode, ctx, assessment, directive) -> Result<AcceptedRescue, RescueRefusal>` is the only acceptance path. `RescueContext` is supplied by the caller from legal own state: now, owning parent, mission key, roster revision, last accepted directive revision, consumed authorization ids, observed members (alive/mobile) and leases (holder, mission, expiry).
- `compare_options` returns an `OptionVerdict`. Escape feasibility comes first (RetainOnlyFeasible, ReleaseOnlyFeasible, NoFeasibleOption), then UnknownBasis, then robust dominance on *bounds* (separate metal/energy, or one weighted dimension under declared `ParentWeights`), else ParentChoiceRequired. There is no default energy-to-metal conversion.
- `AcceptedRescue::effect_at(tick)` returns a `RescueEffect`: ContinueBounded (until the review tick), Replan, `Release(ReleasePlan)`, ReviewDue (known basis only; preserves orders), Expired, or UnresolvedParentAuthority (`effect_without_directive()`). The plan is data. `ReleasePlan::revalidate(ctx)` must pass against the then-current roster and leases before any executor acts.

## Rules enforced (each has a test)

- Disabled mode refuses everything.
- Refused: wrong parent, wrong mission or roster revision, replayed authorization id, non-monotonic revision, expired directive, stale or future evidence, digest mismatch.
- Named sets are exact and disjoint. Protected equals the assessed set; released units are assessed candidates and never protected; abandoned units are a non-empty subset of protected for a release; remaining protected assets need a residual order, and a full abandonment must not carry one. All are observed and alive, released survivors must be mobile, and every named unit needs an active lease for this parent and mission through `expires`.
- Loss bounds need a basis, one shared horizon, priced units and legal evidence, and may not exceed the named units' total replacement value. Risk is a calibrated interval in [0,1]; there is no field for an uncalibrated score. Unknown facts must be declared exactly.
- A decision contradicted by the verdict is refused: releasing against robust retain dominance, continuing when only release can escape, anything but a replan when neither can. The chosen option's supported loss upper bound must fit `loss_budget`.
- While any fact is unknown a self-contained fallback is mandatory: a replan with geometry, or a named release with consent covering every declared unknown. A direct release under unknown risk must carry consent naming exactly that release. The review tick lies in (now, expires].
- Escalations (stall, immobile, deadline, pressure) never authorize on their own.

## Integration into Operations (not done; each step needs its own claim)

1. Runtime queues the latest `RescueAssessment` per active mission (built from the legal snapshot and `OrderlyWithdrawalReport`, with real unit prices, calibrated or conservative bounds, or Unknown) and passes it in an explicit `OperationsInput` beside `MissionReport` and the legal snapshot.
2. Operations deduplicates by digest on its next cadence, emits a directive (or an explicit pending response with `latest_review_tick`) and logs submitted/consumed/decision/accepted-rejected/executed ids. It records consumed authorization ids and the last accepted revision for the `RescueContext`.
3. On an accepted release: bump and acknowledge the mission revision, split roster and leases, give released survivors an explicit Reach roster and the remaining protected group `residual`, and keep the original mission's success/failure record. A roster-scoped obligation or child missions is required; the whole-roster Reach contract cannot silently drop a unit. Native spacing and firing gates stay downstream.
4. A timeout driver calls `effect_at` each cadence and `revalidate` before executing a fallback release.
5. A deterministic parent rule (or learned selection) that fills `decision` is separate work and is not part of this contract.

## Limits

Validation checks internal consistency, not that the numbers are correct; bounds are only as good as the caller's justification. A lease expiring before the directive does is refused conservatively (renew, then reissue). Weighted comparison uses interval endpoints independently (sound but conservative). The decision-versus-verdict check allows no mission-utility override of robust dominance; that needs a contract revision. Nothing here shows that a rescue or release is operationally good.
