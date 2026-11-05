# ACH-1173 Repair training and run until 07:00

Status: DONE. Root reviewed delivery on November 1, 2026; historical notes follow.

Plan: integrate the delivered cohort and reporting repairs, recover disposable build caches, run focused tests and qualify the new controller. Select cohort mode through the prepared profile and launcher, with explicit sampling temperature 1 instead of the previous value of 4. Preserve historical frozen campaigns and contracts. Warm-start the strongest initial actor with fresh critic and Adam state. No automatic promotion.

The campaign freezes each cohort before launch, retries the same declared member within its limit and halts the pipeline if a member exhausts that limit. It keeps other eligible work busy and reports idle reasons. Reports retain actual PPO diagnostics and use profile-aware success. The initial actor and candidate evidence remain independently available; monotonic improvement is not promised. Reward coefficients, model schema and optimizer mathematics are unchanged. Exact resume preserves optimizer state and the deadline.

Qualification contract: focused Python and Rust tests, tiny native pipeline integration checks, then an end-to-end controller pilot under a separate limit of 128 episode calls, one capture and 20 minutes. Verify updates, diagnostics, cohort identity, source hashes and exact resume. Historical diagnostic and opening budgets remain untouched. Launch the authorized overnight campaign after readiness and the physical pilot pass.

Disk maintenance: drive D initially had 149,626,880 bytes free. With no Cargo or linker processes active, root checked absolute containment and removed only `runs/ach-809/target/debug/incremental` and generated `debug/deps/*.pdb`. The exact file list is in `runs/ach-1173/build-cache-cleanup-preview.json`. Free space afterward was 59,612,643,328 bytes. All run evidence, models, checkpoints and frozen binaries were preserved. Root reused the existing target and disabled incremental compilation.

Root owns launcher/preparation/plumbing and source/native build window. Claude can continue disjoint source work, but no Cargo/native until root completes freeze/validation. No reset, unsolicited commit/push or historical-run cleanup.

## Validated repairs and overnight launch

Integrated [ACH-1171](ACH-1171-unbiased-pipeline-cohorts.md) and [ACH-1172](ACH-1172-pipeline-reporting-diagnostics.md): preselected rollout cohorts, profile-aware success and actual PPO diagnostics. Added explicit profile/launcher controls, sampling temperature 1 in both branches, absolute cutoff support and inherited controls for derived profiles.

Independent review found three defects, now covered by passing regression tests: pending cohort inputs were not protected from cache retirement; recorded input hashes were not enforced against consumed bytes; and a legacy global failure breaker overrode member retry policy. The new profile binds the rebuilt and physically qualified trainer.

Verified: 95 focused Python hybrid tests, 16 case-cache tests, eight Rust reporting tests and four native pipeline integration tests passed. The live controller pilot completed three cohort updates with actual PPO diagnostics. Exact resume preserved the plan, deadline and optimizer state. The starting and known-regressed raid actors reproduced their previous results on the new trainer. Qualification reserved 93 slots under a separate 128-episode contract. Historical exhausted budgets were untouched.

- [Trainer qualification](../../runs/ach-1173/trainer-qualification.json)
- [Controller pilot and exact resume](../../runs/ach-1173/cohort-qualification-result.json)
- [Independent source review](../../runs/ach-1173/integration-review.md)
- [New profile](../../runs/hybrid-ready-20261031-0700/profile.json)
- [Readiness check](../../runs/ach-1173/readiness.log)
- [Deadline wrapper](../../runs/ach-1173/background-process.json)

The profile uses 32 slots (16 batch, 16 pipeline), at most two attempts per cohort member, and whole-pipeline halt on an exhausted member. No faster replacement or partial-cohort update is permitted. Other eligible batch and evaluation work can continue. Sampling temperature is 1, seed is 20261031, and the evaluation panel has 32 newly generated cases. Policy improvement remains unverified; there is no automatic promotion.

The wrapper launched at 23:44 PDT. It owns its child processes, preserves the deadline on bounded exact-resume attempts, and schedules a review after shutdown in `runs/ach-1173/review-after-0700`. Launcher history maintenance precedes native workers; actual worker/checkpoint progress must be verified before declaring a healthy campaign.

Automatic retention: 4 GiB soft working threshold, 12 GiB session ceiling, 20 GiB managed history and 10 GiB free-disk floor. Existing pins and protected historical evidence remain authoritative. The frozen campaign permits disjoint source work; coordinate Cargo through the existing lock and target, avoiding large debug PDB/incremental-cache regrowth during training.

## Native launch verified

Active campaign: `runs/hybrid-training-20261031T064441800615Z`. Native workers started after approximately five minutes of managed-history accounting. History was within its 20 GiB budget (2,060,212,951 bytes); no historical run was compacted or deleted at launch. All 93 frozen input hashes, the source actor, new trainer identity, absolute cutoff and sampling controls were verified against actual campaign files.

At 23:52 PDT, 93 jobs had completed, including 31 of the first 32 cohort games; none were discarded and neither branch was disabled. The remaining initial-panel games still occupied workers. This is observed progress, not evidence of policy improvement. See [launch verification](../../runs/ach-1173/launch-verification.json), [live status](../../runs/hybrid-training-20261031T064441800615Z/status.json) and [wrapper state](../../runs/ach-1173/wrapper-state.json).

The source freeze/build reservation is released. Claude may continue claimed source tasks and narrow checks through the shared build lock. Keep the campaign's frozen files untouched and avoid broad debug builds that could recreate the roughly 55 GiB of discarded build cache.


## Root closure

Delivery reviewed against live receipts and immutable hashes. See [combined review](../../design-docs/ACH-Overnight-Review-2026-11-01.md). No production model was promoted. Source correctness, selection evidence, fresh evaluation and native qualification remain distinct; stated limitations and failed attempts are preserved.
