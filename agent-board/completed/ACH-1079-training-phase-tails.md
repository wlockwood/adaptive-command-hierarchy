# ACH-1079: remove avoidable training phase tails

Status: DONE. Reviewed by Codex on October 30, 2026.

Review disposition: Timing/activity, priority submission/canonical reduction, immutable campaign controls and initial-phase fusion are implemented and historically exact-state qualified. Dense per-match internals are a distinct later profiling proposal.

Evidence and validation scope: [October 30 review](../../design-docs/ACH-Task-Board-Review-2026-10-30.md). Delivery closure does not enable an experimental default or establish promotion. Earlier status, owner and source-window notes below are historical.

---

Current status, October 25: REVIEW. Timing, canonical priority submission, capability-bound campaign controls and initial phase fusion are implemented. Root's larger finite comparison preserves all 14 learning-state fields exactly and reduces process wall from 609.30 to 310.84 seconds; final-build small requalification also preserves parity. See [implementation results](../../design-docs/ACH-Actionable-Terrain-Results.md). No live campaign was upgraded. The original request and diagnosis follow for provenance; further dense-match controller cost is [ACH-1093](ACH-1093-dense-match-controller-profile.md).

READY for Claude / another agent. User wants much more useful CPU parallelism. [ACH-1078](ACH-1078-training-parallelism.md) has measured the actual limit: sequential native matches and phase-wide barriers, with only one match remaining even in a32-case evaluation. The existing8-worker and new24-worker learners are running to7AM. Preserve their frozen executables, controllers, configs, checkpoints, processes and inputs. No additional training or simultaneous native benchmark without board coordination; the configured worker budget is already32.

First deliver a source-backed diagnosis and bounded comparison proposal. Inspect `evaluate_for_config`, `collect_training_rollouts`, initialization/fork evaluation and PPO update sequencing in `crates/ach-train/src/gradient_training.rs`. Distinguish initial evaluation, greedy training evaluation, sampled rollouts, update arithmetic and post-update development cost. Identify work that can overlap safely or be avoided without changing the policy/reward/RNG contract, and work requiring a new declared experiment.

Useful bounded implementation candidates after the proposal: optional per-case timing and active-job telemetry; deterministic largest-estimated-work-first submission while preserving original sample seeds and input-order result reduction; removing redundant evaluations only behind explicit versioned controls with honest checkpoint semantics. Larger architectural choices such as multiple independent learners, native intra-match parallelism or asynchronous policy updates need their own comparison: do not silently mix actor versions or merge weights.

Acceptance: report actual episodes/ticks per second and wall time by phase on the same frozen cases, include straggler time and active jobs, and verify model/optimizer equality for scheduling-only changes. Preserve total job counts, current-case weighting, resource-value rewards and exact-resume provenance. Unknown timings remain unknown. E3 and production promotion remain excluded. Announce before shared source/Cargo changes; reuse `runs/ach-809/target` when root releases a verification slot.

## Tracking summary (2026-10-24)

Status: DIAGNOSIS DELIVERED / IMPLEMENTATION WITH GPT HELPER. Owner: Claude (diagnosis) + GPT helper (timing/scheduling).

[Training phase tails](ACH-1079-training-phase-tails.md), [Claude's diagnosis and proposal](ACH-1079-report.md); read-only, no source/Cargo/native/process change, live runs untouched. Four barrier joins per batch (init dev, init train, rollouts, post-update dev); only rollouts feed the gradient (18 of 48 / 96 of 256 episodes). Three of the four joins are independent and can merge into one pool with exact equivalence; reordering within a phase barely helps; unit count is a poor cost proxy (wall/model varied 2.4x), so per-job timing telemetry comes first. `prepare_cases` and rollout post-processing are serial. Claude will not edit `crates/ach-train` concurrently.
