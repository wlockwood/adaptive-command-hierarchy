# ACH-1084: optional initial-phase fusion

Status: DONE. Reviewed and swept by Codex on October 30, 2026.

The implementation is present in gradient_training.rs. Stored fusion-green.log records four passing integration tests; the retained final-v7 comparison reports exact equality for all 14 learning-state fields. ACH-1079 and the actionable-terrain results already record this qualification. This closes the stale compile/native handoff; it does not assert a new benchmark or fresh native execution.

Earlier handoff text follows for provenance.

---

Status: proposal reviewed by root and bounded implementation now present; awaiting root's compile/native verification. Root confirmed actual tests-first RED in `runs/ach-1080/fusion-red.log` (three unknown-field failures; one validation smoke pass) before authorizing source edits. This agent ran no Cargo/native/training commands and made no campaign changes or commits. Read against `agent-board/completed/ACH-1079-report.md` and the current `crates/ach-train/src/gradient_training.rs` with `execute_episode_jobs`, `EpisodeSchedule`, and optional activity telemetry.

Implementation handoff: only `gradient_training.rs`, new `tests/training_phase_fusion.rs`, and this note were changed by this task. Source is frozen for root builds. Four integration tests cover default/opt-in serialization, two-iteration reference/temperature PPO parity, split resume plus zero-update/direct/resumed fork, and unsupported configurations. Two additional unit tests cover deferred setup errors/clone-RNG/drop/mismatch and aggregate grouped activity/disabled telemetry. Direct targeted `rustfmt` and `git diff --check` completed; no passing Cargo/native claim is made. The detailed six-test verification categories below remain the intended broader validation, not a statement that every failure scenario has been exercised.

## Recommendation and limits

Fuse initial development evaluation, initial greedy train evaluation, and the first sampled PPO rollout into one invocation of the existing worker dispatcher. Keep post-update development evaluation separate. This reduces the four joins described in ACH-1079 to two for initialization/fork batches that actually request an update. Subsequent iterations already have only rollout and post-update evaluation joins. Scripted baselines and the optional serial initial reference remain additional work with their existing ordering.

Exact learning-state equivalence is feasible: native jobs use immutable prepared cases and a fixed starting actor, and do not need the critic, optimizers or initial-reference scores. Reference subtraction and critic/GAE processing happen later. Return canonical raw episode results from the fused pool, keep them in memory, and consume them at the original rollout collection point. Do not cache a preprocessed `RolloutBatch`.

This is a source-backed design, not a measured speedup or a completed proof. Useful overlap depends on case durations. Worker capacity stays `config.workers`; the pool gains independently executable jobs rather than idle worker configuration. Raw traces coexist with evaluation results for longer, increasing transient memory retention. Native panic/abort, OOM, concurrent input mutation and externally visible native side effects are outside the expected-`Result` equivalence claim; do not represent speculative execution as identical process behavior under those conditions.

## Explicit experiment control

Proposed field: `initial_phase_fusion: InitialPhaseFusion`, with snake-case enum values `separate` (default) and `dev_train_first_rollout_v1`. Use default deserialization and omit `Separate` on serialization, following `episode_schedule`. V1 requires `algorithm == Ppo` and `parallel_evaluation == true`; reject unsupported combinations during ordinary config validation rather than silently changing serial evaluation semantics. Both existing episode schedules remain available and independent of fusion.

The nondefault field participates in `gradient_fingerprint` automatically through serialized config, stays in checkpoint config, and must remain part of the fork semantic comparison. Do not remove it alongside fork-varying dataset fields. Ordinary resume cannot toggle it. No changes to fingerprint generation, checkpoint schema, identity validation or the runtime source identity contract are needed. Default serialization must remain byte-identical to pre-field serialization. Old artifacts stay untouched; new source builds still receive their normal changed build identity and cannot resume old-build checkpoints. Compare learning state across variants with a narrow identity/config projection, never weaken production identity checks.

## Proposed internal interface

Names below specify boundaries, not mandatory Rust spellings:

```rust
enum InitialJob { Development { local: usize }, Train { local: usize }, Rollout { local: usize } }
type RawRollout = Result<(usize, PolicyEpisode, RewardComponents), String>;
struct RolloutPlan { jobs: Vec<(RolloutJob, u64)>, rng_before: DeterministicRng, rng_after: DeterministicRng }
struct WarmRollouts { iteration: usize, plan: RolloutPlan, runs: Result<Vec<RawRollout>, String> }
struct InitialPhases { development: EvaluationStats, train: EvaluationStats, warm: Option<WarmRollouts> }
```

`runs` has an outer error for rollout-only setup failures such as `actor_view`; individual native errors remain in canonical slots. A warm cache belongs to the current actor/config/case vectors by construction and is moved once into the loop. It is neither serialized nor shared between runs. Scope types to avoid requiring `PolicyEpisode: Clone`.

Extract small shared helpers for canonical evaluation job enumeration, evaluation job execution, and the existing exact evaluation reduction; likewise for rollout planning, native execution, and the unchanged serial rollout reduction. Both separate and fused routes use the same helpers. The existing separate route must retain setup, RNG and failure ordering. Avoid changing numerical expressions, diagnostics, casts, case weighting, normalization or sample append order during extraction.

Pass `Option<WarmRollouts>` into `gradient_train_loop` (resume always supplies `None`). At the ordinary `collect_training_rollouts` call, consume the matching warm result or execute the ordinary route. The rest of the loop remains unchanged. Do not add a persistent checkpoint field.

## Execution and commit order

1. Keep validation, input fingerprint/manifest reads, case preparation, actor/critic creation and optional scripted baselines in their current order. For fork, retain source validation, initial-policy equality checks and transferred learning state exactly.
2. If fusion is enabled and the requested target is positive, enumerate development and train evaluation jobs in the current case-major/seed-major order. Clone the sampler RNG **after** actor/critic initialization (or clone the transferred fork RNG). Draw exactly one seed per rollout job from the clone in current case/seed order. Preserve temperature handling and all native bot settings.
3. Build one global canonical job vector `[development, train, rollout]`. Call `execute_episode_jobs` once with the existing `episode_schedule`; heuristic ties use global canonical index. Each result occupies its global slot regardless of execution or completion order. If rollout setup fails, retain that error for later and run both evaluation groups without rollout jobs.
4. Split results into canonical groups. Reduce development first, then train using the existing reduction, including validation errors. Preserve first error by **reduction order**, including an early case's invalid accounting before a later case's native error. Do not scan all errors first. Discard warm work if either group fails; do not create an output directory early.
5. Run `collect_initial_reference` exactly where it runs today, after both evaluation reductions. Its canonical row order, scenario/policy hashes, accounting and errors remain unchanged. It may use the same starting actor, but reference scores are needed only by subsequent serial rollout reduction. Do not reuse train evaluations as reference rows: their validations and table construction differ.
6. Build the baseline checkpoint with unadvanced real RNG and **evaluation/reference-only** counters. Preserve initial output-directory creation, fork-source write, baseline artifact save, optional iteration-0 archive and report order. No sampled episode/tick accounting enters this checkpoint. If reference or an artifact write fails, discard the warm cache and return the original error.
7. Enter the loop. At the original rollout collection point, verify iteration and RNG pre-state, advance the real RNG with the same one-draw-per-job loop exactly once, and verify the assigned seed sequence/post-state against the warm plan. Then expose deferred rollout setup/native errors and perform existing serial reduction. Advance before exposing rollout errors, as the original route already draws all seeds before `actor_view` and native execution. Never advance when producing or dropping the warm cache. Only after successful reduction does the existing loop add rollout counters, train PPO, evaluate development, write history and save the committed update.

For a fork with target zero, do not plan or execute speculative rollouts. It still performs both fresh evaluations, reference construction and baseline artifact/archive writes. V1 may fuse just its two initial evaluation groups, yielding one evaluation join; its first additional resume uses the ordinary rollout collector. Fresh initialization currently requires a positive configured iteration count and should retain that validation.

## Resume, failure and telemetry contracts

A crash after baseline save loses only uncommitted in-memory rollout work. Resume sees the original unadvanced RNG and zero committed iterations, deterministically redraws the same seeds, reruns rollouts and continues normally. Resume after an update likewise uses the ordinary path. Do not fuse new initial evaluations into resume, change reconciliation, or persist warm results. Exactness covers model parameters, both Adam states, RNG, scores/model selection, counters, reference rows and all non-time history fields; elapsed/rate/ETA and optional activity timings necessarily differ.

Expected error precedence remains scripted baseline, initial development reduction, initial train reduction, initial reference, baseline output/archive/report, then rollout setup and rollout canonical reduction. A rollout error must leave the same baseline files that the separate route leaves. Speculatively running later groups can consume CPU before an earlier error is known; it must not commit learning state or artifacts. Do not cancel jobs on completion-order errors.

Use one aggregate `Activity` for the fused join, e.g. `initial_phase_fusion`, with unique global job indices and a group/local-index tag in each job record. Three `Activity` writers targeting the same file would overwrite one another and misreport active workers. Preserve aggregate failure/tick counts and the physical pool capacity. This telemetry describes actual speculative work, whereas checkpoint counters describe committed work. With `ACH_TRAIN_ACTIVITY_FILE` absent, preserve the disabled telemetry path and absence of optional `phase_timings`; telemetry write failures remain nonfatal. If phase timing is expanded, explicitly distinguish speculative collection wall time from consumption/reduction time; do not label warm consumption latency as episode execution time.

## Alternatives considered

- **Dev + train fusion only:** simpler three-to-two initial scheduling boundaries, no warm cache/RNG deferral; total joins become three rather than four for a one-update batch. This is the fallback if native jobs reveal shared mutable state/side effects or raw-trace retention is unacceptable. It is not presently required by a learning dependency.
- **Return a ready `RolloutBatch` or advance RNG before baseline save:** reject. It moves reference/critic/diagnostic failures across the baseline artifact boundary and changes the iteration-0 RNG semantics.
- **Skip evaluations or reference work:** reject for this task; counters and model-selection meaning would change.

## At most six targeted tests

Tests below are proposed only; no Cargo/native work was performed for this note. Root must authorize implementation and obtain the normal build/native slot before execution. Use isolated new outputs and no live campaign files.

1. **Two-iteration exact comparison:** tiny deterministic PPO fixture, separate versus fused, worker counts 1 and greater than 1, both schedules, nonuniform per-case seed overrides; compare raw/best actor, critic, both Adam states, sampler RNG, counters, baseline and final scores, initial archive, reference table where enabled, and history after excluding only timing/rate/ETA and declared identity/fusion-config differences. Include a temperature above 1 and initial-reference configuration with its required gamma/lambda settings as subcases.
2. **Split resume and discarded warm cache:** compare fused uninterrupted two iterations against one iteration + resume one; additionally simulate loss of cache immediately after iteration-0 save and resume two. Compare initial checkpoint RNG to the separate route, final exact state/history, archive selection and reconciliation; no warm field or sampled counters appear in the baseline checkpoint.
3. **Fork zero + additional:** from a committed PPO source built with the same runtime and matching control, compare separate/fused fork targets zero then resume two against positive-target fork two (using suitable source counterparts for each experiment control). Assert zero sampled jobs/RNG draws at fork zero, unchanged transferred raw state/Adam/RNG, identical baseline accounting, lineage transfer values, and exact final state apart from declared provenance.
4. **Canonical scheduling/RNG contract:** synthetic job runner forces reverse completion and tied costs; assert every tagged job runs once, group results reduce in original order, seed assignments match standalone planning, real RNG stays unchanged until warm consumption and advances only once. Cache drop and baseline/reference failure never advance it; deferred setup errors advance it at consumption as the separate collector does.
5. **Default/identity/telemetry contract:** missing field and explicit `separate` serialize identically and preserve the old semantic bytes; enabled fusion changes the fingerprint and cannot be toggled through resume/fork. Missing telemetry creates no file or timing keys; invalid telemetry path does not fail training. Aggregate fused activity has collision-free indices/group tags and peak activity no greater than worker count.
6. **Failure precedence and artifacts:** injected failures in multiple groups, early reduction validation versus later native error, reference failure, baseline save/archive failure, rollout setup failure and rollout native failure. Assert canonical surfaced error, output/iteration-0 archive presence matching the separate route, no committed sampled counters, no optimizer updates, and deterministic resume from any saved baseline. Use an internal injected runner/artifact boundary where possible instead of expensive native failures.

No speedup estimate is claimed. After exactness passes, a separately authorized fixed-input timing comparison can measure whether overlap outweighs transient retention and dispatch overhead.
