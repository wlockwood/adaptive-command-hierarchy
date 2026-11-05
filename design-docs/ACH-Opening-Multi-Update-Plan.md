# Opening multi-update campaign implementation plan

> Agent workers: use executing-plans for the root implementation and focused fake-child tests before production behavior. User asked root to select the next work and begin; no repeat approval checkpoint is needed for this bounded extension of the approved opening workflow.

**Goal:** run multiple paired opening PPO updates safely through the already qualified executor, with monitoring, a fixed final-checkpoint candidate and one locked heldout evaluation.

**Architecture:** one immutable campaign specification/schedule bound into the existing PilotLedger contract. Reuse PilotExecutor for every reference, rollout, update, checkpoint and evaluation; never fork/reset optimizer state or create another budget. A deterministic schedule makes exact resume skip finished work and reconcile interrupted updates by their registered episode IDs. One actor policy controls both sides; only the declared focal side trains.

**Stack:** Python standard library and existing frozen Rust opening/evidence/learn binaries. Root owns NEW tools/opening_native_campaign.py, tools/test_opening_native_campaign.py and docs. Claude owns preparation/fixture/watchdog jobs1196-1200. Shared dirty checkout remains in place because this implementation uses current integrated APIs and concurrent file claims; no reset, broad staging or old evidence edits.

**Spec:** approved five-minute opening/training designs, ACH-1194 PartB and current user direction. This first driver deliberately selects the final checkpoint in advance; earlier-version selection/rollback and concurrent learners are future work.

## Constraints and review focus

- Default check performs no process launch or target writes; full prerequisite preflight may use discarded system-temp metadata, described accurately.
- The schedule includes whole-layout mate pairs in each cohort and monitor/final group; seed and focal side match within a pair, action RNG seeds remain independent.
- Exact call cap = unique Teacher references + all learning episodes + initial/per-update monitoring + final heldout calls. Captures0, concurrency1 for the executor. Budget/deadline/outputs remain the existing ledger's authority.
- Bind schedule and executor spec to the frozen plan before any launch. Read, validate and execute one snapshot; changed prepared files refuse before state changes.
- Failed calls stay failed/spent. Stop on any failure, stale/incomplete cohort, nonfinite diagnostic or preregistered KL limit; settle unused ready pair episodes without re-running them. No model promotion or automatic day-scale run.
- Freeze final actor/checkpoint identity before heldout lock. Heldout scoring starts only after all declared updates and monitoring. Resume never changes this identity or creates more work.

## Tasks

1. **Immutable schedule and preparation.** Write failing tests for two-update exact caps, unpaired/duplicate input refusal, changed-spec rejection and missing native qualification. Implement prepare/check/create-plan using existing executor preflight and plan validation. All source/artifact hashes pinned, no fake qualification producer.
2. **Run and resume.** Write end-to-end fake-child tests counting actual fourteen launches for the minimal two-update case, two optimizer updates, final heldout pair, successful exact resume with unchanged ledger, and interrupted-update recovery. Implement by composing public executor APIs; preserve unknown-pid explicit recovery.
3. **Stop and freeze boundaries.** Add failed-mate, failed-evaluation, tampered schedule/evidence, KL early-stop and frozen-final identity regressions. Record durable stop/candidate receipts using exclusive writes; resume must not bypass an earlier stop or heldout lock.
4. **Review and integration.** Independent source/fake-child review, focused existing pilot/executor checks if shared assumptions change. No Rust change or broad adapter suite.
5. **Bounded native qualification.** Only after source review: NEW prospective <=14episode/4sample/2update contract on existing qualified inputs, fresh initializer budget4, conservative actor rate0.0006, fixed final candidate, no captures/promotion, exact resume. Failures remain charged; old pilots remain consumed.

Validation: focused Python unittest suite with controlled fake children, compilation checks, then actual owned-process receipts and immutable hashes for the optional native gate. Multi-update mechanism qualification does not prove economic benefit or day-scale stability.


## Bounded qualification correction November2

First registered14-cap attempt stopped after10 actual episodes and two valid updates: a finite sampled KL estimate of-0.000137 was wrongly treated as nonfinite by the driver. Learner source explicitly averages old_logp-new_logp, which may be negative. A new RED test reproduces the source defect; corrected20 campaign tests pass. First run/stop/frozen code remain untouched; exact resume makes no additional calls. Root now registers ONE separately identified corrected14-call attempt with fresh initializer, same actor/config/learning rates/seeds/maps and no scientific retuning. Cumulative window ceiling is24 physical episodes (10already spent+14new), at most4 updates total, no captures/promotion. This is a prospective finite source-correction check, not a refund/reset/retry inside the first ledger. Any new failure ends the current native window; it does not permit another fresh attempt automatically.
