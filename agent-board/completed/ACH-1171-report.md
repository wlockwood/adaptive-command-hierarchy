# ACH-1171 report: preselected-cohort pipeline sampling

Status: delivered for review. Source and pure tests only; no World, native, Cargo, training, campaign, model promotion or commit.

## Files

- `tools/hybrid_scheduler.py`: new `CohortQueue(PipelineQueue)` and `queue_from_state`. `PipelineQueue` and `SlotBudget` are unchanged.
- `tools/run-hybrid-training.py`: opt-in plumbing (prepare options, CLI, controller scheduling, recovery, status, idle accounting).
- `tools/test_hybrid_cohort.py` (new, 28 tests). Also green: `test_hybrid_training`, `test_hybrid_scheduler`, `test_hybrid_launcher`, `test_prepare_hybrid_training`, `test_review_hybrid_training`, `test_hybrid_registry` (100 tests total).

Command: `cd tools && python -m unittest test_hybrid_cohort test_hybrid_training test_hybrid_scheduler test_hybrid_launcher test_prepare_hybrid_training test_review_hybrid_training test_hybrid_registry`

## Design decisions

- **Mode.** `--pipeline-sampling legacy_first_completed_v1|preselected_cohort_v1`, recorded in `plan.json` as `pipeline_sampling`. Default stays legacy and the plan carries the ACH-1170 bias disclosure. A plan without the key (every earlier experiment) is legacy, and a persisted queue whose `sampling` does not match the plan is refused. Cohort options with legacy sampling, or cohort sampling with no pipeline workers, fail before the output directory is created.
- **Freeze before launch.** `open_cohort` draws all `update_episodes` cases, then freezes each member's scenario path and SHA256, case seed and sampling seed, plus the parent snapshot, checkpoint hash and actor hash. Each member and the cohort have a SHA256 identity. The manifest `pipeline/cohorts/cohort-NNNNNN.json` is written before the first member launches. Sampling seeds derive from cohort and member index, never from the global launch sequence, so launch order and interleaved jobs cannot change them.
- **Completion order is irrelevant.** The update receives experiences in member order. There is no replacement and no "first N completed". `can_update` needs every member complete. A member runs at most `max_attempts` (default 2) times with the same identity.
- **Strict on-policy.** A result whose snapshot hash differs from the cohort parent is refused and the attempt is charged. A duplicate or superseded result raises, as in legacy. A resumed cohort is re-verified against its frozen identities, and tampering is refused.
- **Failed-cohort disposition (explicit, visible).** A member that exhausts its attempts, whether by timeout, exit or stale result, permanently fails the whole cohort. Unlaunched members are cancelled and running children finish unused. There is never a partial update or a silent valid-subset update.
  - `halt_pipeline_v1` (default): the pipeline branch is disabled with a reason naming the cohort and member. The batch branch continues and evidence is kept.
  - `retire_cohort_v1`: once children exit, the whole cohort is discarded (counted in `discarded_experiences`, summary kept in `cohort_history` and `state.retired_cohorts`) and a NEW cohort with new identities opens from the same parent. Caveat: failures correlate with long games, so this policy can still bias retained data toward shorter games. It is opt-in and fully reported.
- **Utilization.** While the cohort or learner is the only thing outstanding, free pipeline slots take pipeline evaluations beyond the usual quarter-of-branch cap instead of idling. The batch branch is untouched.
- **Resume.** Interrupted attempts (deadline, controller stop, or a crash window with no active job) return to their member uncharged with the same identity. Persisted idle timing is reset so time between sessions is not counted as idle.
- **Reporting.** `status.json` gains `pipeline_sampling` (mode, `qualified: false` for cohort, disclosure) and, in cohort mode, `pipeline_cohort`: cohort index, hash, parent version, complete count, pending IDs, running members with seconds, retried, failed and cancelled IDs, waiting cause (`members` or `learner`), occupied and capacity slots, active jobs by kind, and idle slot-seconds by cause (`cohort_members_running_no_eligible_evaluation`, `learner_running_no_eligible_evaluation`, `storage_pressure`, `cohort_failed_halted`, `no_eligible_work`) plus busy slot-seconds.

## Tests (fake tasks, clocks and executables only)

Reversed completion order and completion times; very slow member (waits, cannot be replaced, launch or open refused); failed and timed-out members with same-identity retry and permanent failure; no reward-based replacement; exact resume mid-cohort and tamper refusal; duplicate, stale and superseded refusal; remaining work on other branches (evaluations fill free slots, batch not disabled by halt); legacy dispatch and legacy scheduling and failure behavior unchanged. During development one test exposed a double retirement of an orphan from a failed cohort. Fixed: the cohort now owns that disposition (`CohortQueue.is_unused`).

## Throughput tradeoff and readiness limits

- The cohort is a serial dependency: roughly one learner update waits for the slowest declared game (mean 8,710 ticks for the games legacy discarded versus 4,608 for those it consumed). Pipeline slots cannot all run rollouts during the tail. Evaluations fill some of this and the idle seconds are named, but full CPU is not promised. Real cost needs root's physical measurement.
- Cohort mode is selectable but unqualified. Not done here, and deliberately: no campaign, no real trainer, no default change.
- `review-hybrid-training.py`, `launch-hybrid-training.py` and `prepare-hybrid-training.py` are not owned by this task and do not yet pass or summarize the new options (the review reads `status`/`state` generically). Follow-up needed before a launch profile can select the mode.
- With `retention` enabled, orphans of a halted cohort are kept (evidence); under `retire_cohort_v1` they are retired through the existing `stale` path. Neither path was exercised against real retention beyond the existing mock.
- Coordinate with ACH-1172 (Rust pipeline reporting): no shared files.


## Root validation and closure (October 30, 2026)

Status: DONE. The delivered implementation is integrated into ACH-1173. Root fixed the independently reviewed pending-input retention, full input-hash enforcement and retry-policy issues. The new prepared profile explicitly binds the rebuilt trainer and corrected sampling controls. Historical profiles and receipts remain unchanged.

Verified: 95 focused Python hybrid tests, 16 case-cache tests, eight Rust reporting tests and four native pipeline integration tests passed. The physical controller pilot completed three preselected-cohort updates with actual PPO diagnostics. Exact resume preserved the plan, deadline and optimizer state; the known initial and regressed raid actors reproduced their previous outcomes on the new trainer. Qualification reserved 93 episode slots under a separate 128-slot contract.

Receipts: [trainer qualification](../../runs/ach-1173/trainer-qualification.json), [controller pilot](../../runs/ach-1173/cohort-qualification-result.json), [review](../../runs/ach-1173/integration-review.md). This qualifies the new controls for a bounded experiment; policy improvement remains unverified and there is no automatic promotion. Overnight ownership remains with [ACH-1173](ACH-1173-train-to-0700.md).
