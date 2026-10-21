# ACH-812 synchronized runtime review

Scope reviewed: the pending diffs in `runtime.rs`, `brains/platoon_plan.rs`, `artifacts.rs`, `execution_identity.rs`, and `tests/synchronized_execution.rs`, plus the ACH-811 integration contract. The `sync_approach` module is absent from this checkout, so pacer internals and a full build are not reviewable yet. No product files were changed.

## Findings

1. **High — pacing activation does not enforce mission authority.** `crates/ach-core/src/runtime.rs:981` enables pacing from execution mode, nonlegacy policy, nonterminal status, and numeric plan indexes 0/2 alone. It does not require a RAID order, a matching `Destroy` target, or `PermittedDeviation::Reposition`. Fixed `Direct`/`Pincer` policy can be requested independently of mission kind, and the planner records those plans in `plan_context`; a synchronized nonlegacy Hold/Defend order could therefore enter the pacer and have its movement changed without raid/reposition authority. Add the mission, success-target, and deviation checks to the gate (and test a Direct/Pincer non-raid plus a raid with Reposition removed).

2. **High — the active integration test does not reach combat or prove the pacer's coordination contract.** `crates/ach-minibar/tests/synchronized_execution.rs:55` caps the raid at 180 ticks, while the supplied seed-31 training replays first record main-force combat shots around ticks 448–452. The test requires a pacing event and different final hashes, so it establishes early behavioral divergence, but it does not test combat exposure/firing exemptions, which commands were held/released, or shared engagement while pacing. Add at least one longer deterministic run that reaches firing, proves holds/releases and preserves proposal authority, and reports meaningful combat/survival evidence.

3. **Medium — lifecycle and revision cancellation are not covered at the runtime boundary.** The runtime calls `pace(..., pacing_enabled)` on each execution cadence, and a changed mission key resets the planner before command generation. This is a useful path, but the new native tests do not switch an active synchronized raid to Withdraw/expiry or a newer revision and prove held orders are released immediately. The external pacer module is not present, so I cannot verify that its disabled path clears state. Add a paired transition test that first establishes a hold, then changes lifecycle/revision and asserts the next output uses the original unpaced command and current mission authority.

4. **Medium — historical command equivalence is not tested.** The batching change in `crates/ach-core/src/runtime.rs:836` stages commands and submits them after the squad loop. The visible loop still preserves the prior squad/command ordering, and synchronized-ineligible tests compare actions and state hashes against Coordinated. However, no integration test compares Historical output ordering/semantics against its pre-change baseline. Add one small deterministic Historical comparison or a captured expected command sequence, especially because `coordinates_engagement()` now controls multiple runtime/planner branches.

## Positive evidence

- Coordinated remains the default, while Synchronized is explicit and `coordinates_engagement()` makes its planner and observed asset-defense behavior match Coordinated. Historical still returns false from that helper. The planner change is limited to choosing the shared engagement path for executions that coordinate engagement.
- The artifact manifest explicitly writes each bot's effective `combat_execution`, including the default that is skipped in serialized input configs. The Synchronized identity uses distinct bundle/executor versions, and the runner test asserts distinct fingerprints from both Historical and Coordinated for Legacy and Direct policies.
- The ineligible native cases (defend, withdrawal, regroup, screen, and legacy) compare both state hashes and action lists against Coordinated, which is good control evidence. Add the missing non-raid Direct/Pincer and no-Reposition cases alongside the activation fix.

## Recommendation

Tighten the runtime gate before integration, then add a combat-reaching test and a hold-to-withdraw/revision release test once Claude's pacer module arrives. Existing mode defaults and artifact identity look sound from the reviewed diffs; the remaining evidence does not yet qualify pacing as active in combat or prove the complete lifecycle contract.


## ACH-811 pacer module first pass (follow-up)

Reviewed `crates/ach-core/src/brains/sync_approach.rs`, `tests/sync_approach.rs`, and the runtime lifecycle tests in `src/runtime_pacing_tests.rs`. The earlier note that the module was absent is now superseded; this pass is limited to pacer internals.

1. **Medium — a transient cohort shrink clears a hold without latching the unit as released.** In `sync_approach.rs:113-115`, fewer than two eligible movers clears `held` and returns before adding the held IDs to `released`. The later cohort shrink path does latch members excluded from the cohort (`:132-143`), but a currently held member that remains the sole mover/cohort member also falls through to `held.clear()` without a latch. Commands are immediately restored on that call, yet when a second member/goal returns under the same mission, the former holder can be newly held again. This violates the module's stated “released unit is never re-held” contract and the leave/rejoin behavior tested at `tests/sync_approach.rs:345-379`. Latch the currently held IDs before clearing on either small-set return, and add a test for held pair -> one mover (or one-member cohort) -> pair restored.

The core authority and safety checks look sound in this pass: pacing is gated on enabled named-target RAID/Destroy + Reposition and live deadline/expiry; the runtime tests establish a real hold before testing Reposition removal, Withdraw, and expiry; threat-range estimates require current, identified, sufficiently precise armed-combat contacts; holds use the executor's region/map legality and have both stall and 45-second release paths. The module test file covers these paths, though the transient-small-cohort release case above is missing. No other substantive module defect found in this bounded review. No product files were changed; tests were not rerun per task scope.
