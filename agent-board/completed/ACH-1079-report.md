# ACH-1079 report: training phase tails (diagnosis and proposal)

Author: Claude, 2026-10-24. Status: DIAGNOSIS AND PROPOSAL ONLY. No source edit, Cargo build, native run, process control or write inside any `runs/` campaign directory was done. Every number below comes from read-only inspection of `runs/slope-overnight-2026-10-24` and `runs/parallel-overnight-2026-10-24` while both were live, or from reading `crates/ach-train/src`. Anything not measured is labeled unknown.

## 1. Answer in brief

* The live pipeline runs **four barrier-separated phases per batch**, each a `par_iter().collect()` join: initial development evaluation, initial train evaluation, sampled rollouts, post-update development evaluation. A phase cannot finish before its single longest match, regardless of worker count. That is the tail ACH-1078 saw.
* **Only 18 of the 48 episodes** per slope batch (96 of 256 in the parallel campaign) produce gradient data. The other 30 (160) are evaluations: 24 (128) initial greedy ones before the update and 6 (32) after it. About 62% of the "committed episodes" counter is therefore evaluation, not gradient data.
* Of the four joins, **three have no data dependency on each other** (initial dev, initial train, rollouts all use the same starting actor). Only the post-update development evaluation depends on the PPO update. Merging the three into one pool is a scheduling-only change that can be proven bit-equal.
* Reordering jobs inside one phase (largest-first) is **not** the main lever: each phase is already bounded by its single longest match.
* The expected size of the gain is **not quantified here**. My case-size model failed its own check (section 4), so there is no honest speedup number until per-job timing exists. Telemetry comes first.

## 2. Measured (from existing artifacts)

Method: batch start = mtime of `batch-N/training.json`; batch end = mtime of `learning-000/training.jsonl`; loop time = `elapsed_seconds` in that row (rollouts + PPO update + post-update development evaluation, as timed at `gradient_train_loop`); pre-loop = wall minus loop (process start, `prepare_cases`, the two initial evaluations, checkpoint save). Ticks come from `checkpoint.json` counters. mtime resolution is about a second; start-of-process time inside the batch is not separated from pre-loop.

| Campaign (workers) | Batch | Wall | Pre-loop | Loop | Pre-loop episodes / ticks | Loop episodes / ticks | Ticks/s pre-loop / loop |
| --- | --- | --- | --- | --- | --- | --- | --- |
| slope (8) | 0 | 552 s | 275 s (50%) | 277 s | 24 / 136,157 | 24 / 137,074 | 495 / 495 |
| slope (8) | 1 | 450 s | 243 s (54%) | 208 s | 24 / 138,658 | 24 / 121,994 | 572 / 587 |
| slope (8) | 2 | 244 s | 107 s (44%) | 137 s | 24 / 134,835 | 24 / 126,370 | 1,259 / 920 |
| parallel (24) | 0 | 593 s | 309 s (52%) | 283 s | 128 / 697,445 | 128 / 721,758 | 2,254 / 2,546 |

Observations:

* Pre-loop and loop each take roughly half of every batch, in both campaigns, for about the same tick volume. That is what four equal-weight barrier phases would produce.
* Same worker count and near-identical total work (about 261k to 273k ticks) gave 495 ticks/s on slope batch 0 and 1,069 ticks/s on batch 2. Throughput is set by the case mix, not by capacity.
* 3x the workers and 5.3x the work per batch gave 2,394 aggregate ticks/s on parallel batch 0, against 495 to 1,069 on the three slope batches: 2.2x to 4.8x, depending on which slope batch is the reference. More jobs per phase plausibly fill idle cores better, which is consistent with the ACH-1078 choice of 128-case batches. One parallel batch is not enough to separate that from case-mix luck, and it does not remove the tail.
* Not measured: wall time per individual phase, per-job duration, active-job count over time, CPU seconds. The batch controller keeps only the final `activity.json` snapshot.

## 3. Source map of the work in one batch

`fork_run` (batch 1 and later) and `initialize` (batch 0) share the shape; line numbers are from `crates/ach-train/src/gradient_training.rs` as inspected.

| Step | Where | Parallel? | Role |
| --- | --- | --- | --- |
| Case preparation | `prepare_cases`, `lib.rs:901`, called `:777-778` | **No. Serial map over all cases** | Parses scenarios and builds `PreparedEpisode` (map and catalog). Cost unknown. |
| Initial development evaluation | `fork_run :786`, `initialize :646` | Yes, one join | Seeds `best_development_score`. Needed to say whether the update beat the start. |
| Initial train evaluation (greedy) | `fork_run :787`, `initialize :647` | Yes, one join | Seeds `best_train_rollout_score_before_update` **only**. Diagnostic. No gradient, no controller use. |
| Optional initial reference | `collect_initial_reference :407` | **No. Serial loop of matches** | Inactive in live runs (`actor_advantage_baseline` default GAE returns `None`). Would be fully serial if enabled. |
| Sampled rollouts | `collect_training_rollouts :1924` | Yes, one join | The only gradient data. Sample seeds drawn from `checkpoint.rng` in job order **before** the join. |
| Rollout post-processing | `:2023-2101`, `episode_ppo_samples :2127` | **No. Serial on main thread** | Critic forward per decision, reward totals. Cost unknown. |
| PPO update | `train_ppo :2369` | No | 4 epochs, batch 128, hidden 8, 652 actor parameters. Expected small; unmeasured. |
| Post-update development evaluation | `gradient_train_loop :1819` | Yes, one join | Defines the batch's `best_actor`. Depends on the update. |
| Artifacts | `save_gradient_artifacts :1900` | No | Small. |

Facts used by the proposal:

* Evaluation reduction runs over `results` in input order (`:883`), and `par_iter().map().collect()` preserves input order, so floating point accumulation order is deterministic and independent of finish order.
* Evaluation consumes no sampler RNG. Rollouts draw one `next_u64` per job in input order (`:1954`). Merging phases is RNG-safe as long as exactly those draws happen in that order.
* The controller reads, per batch, only `completed_*`, `actor_optimizer.step`, `raw_actor`, `best_iteration`, `best_development_score` and `best_actor` (`tools/run-procedural-training.py :287-291`). The greedy train score is not consumed. `raw_actor` is what the next batch continues from; `best_actor` is review-only.
* `iterations_per_batch` is a controller argument (default 1), which is why every update re-pays both initial evaluations.

## 4. What I modeled, and why it is not trusted

I scheduled the observed per-case unit counts (from each encounter's `spawns`) through ideal dynamic FIFO versus largest-first queues, assuming match duration proportional to units^alpha. Case sizes are very skewed: the median case has 13 to 22 units, the largest 480 to 500. In the 8-worker slope runs the largest train case is 2.6x to 2.8x a worker's fair share of the phase and the largest development case 4.8x to 5.8x.

The check against reality failed. Measured wall divided by modeled makespan was 0.365, 0.240 and 0.155 on slope batches 0 to 2 and 0.308 on parallel batch 0, a 2.4x spread. Unit count is a poor proxy for match duration (matches end early at different ticks). Consequences:

* Do not quote any speedup from this model. Qualitatively it says merging same-actor phases removes whole tails while per-phase reordering barely moves them; both statements are structural, and the second also follows directly from "a phase is bounded by its longest match."
* Largest-first ordering by unit count is an untested heuristic. Dynamic merged scheduling does not depend on it.
* The script is `scratchpad/phase_model.py` in the session scratchpad, not a repository artifact.

## 5. Proposal

### Tier 0. Telemetry only (no change to arithmetic, RNG, seeds, outputs)

Optional `ACH_TRAIN_TIMING_FILE` (same opt-in style as `ACH_TRAIN_ACTIVITY_FILE`), appending JSON lines: phase begin and end wall times for `prepare`, `init_dev`, `init_train`, `rollouts`, `rollout_post`, `ppo_update`, `post_dev`, `save`; per job `{phase, case_index, seed, units, start_ms, end_ms, ticks, thread_index}`; and max-active-jobs samples. This is the missing evidence for every statement marked unknown above, including the serial `prepare_cases`, post-processing and update costs, per-phase straggler time and a better cost estimator than unit count.

### Tier 1. Scheduling-only, exact-equivalence (needs a fresh binary; new campaign identity)

1. **Parallel `prepare_cases`** with order-preserving collect. Same cases in the same order.
2. **One pool for initial development evaluation, initial train evaluation and rollouts.** Draw the rollout sample seeds first from the same RNG in the same order, then submit all jobs, then reduce each group sequentially in input order. Join count per batch 4 to 2. Pool size is unchanged, so concurrency and memory do not rise.
3. **Dynamic claim order** within that pool (atomic cursor over a sorted list rather than static rayon splitting), initially ordered by a cost estimate chosen from Tier 0 data. Results are re-ordered to input order before reduction.
4. **Parallel per-episode `episode_ppo_samples`** only if Tier 0 shows the serial post-processing is material; each episode is independent and the results are appended in episode order.

Contract preserved: same total job count, same current-case weighting, same resource-value reward, same `completed_episodes` and `native_ticks` accounting, same RNG consumption, same exact-resume provenance. Error behavior: define the surfaced error as the first failing job in input order so failures stay deterministic.

### Tier 2. Needs a new declared experiment (changes outputs, accounting or meaning)

* **Skip the greedy train evaluation** behind a versioned control. Saves 18 of 48 and 96 of 256 episodes. `best_train_rollout_score_before_update` becomes unavailable or null at iteration 0, and committed episodes and ticks no longer match older campaigns.
* **Skip the baseline development evaluation** (or reuse it). This changes how a batch's `best_actor` is chosen.
* **Pipeline the post-update development evaluation with the next batch's work.** Both use the identical post-update actor, so no actor versions are mixed, but it needs a single rolling process instead of one process per batch, and it defers each batch's incumbent decision.
* **More than one update per batch** (`iterations_per_batch > 1`) amortizes the initial evaluations but repeats fixed seeds on the same cases; it is a learning-dynamics change, not a scheduling one.
* **Native intra-match parallelism and asynchronous updates** remain out of scope; neither can be introduced silently.

## 6. Verification plan (no native work is run by this report)

Reuse preserved inputs read-only: slope `batch-000002`'s `training.json` and encounter files, with `batch-000001/learning-000` as the fork source. Outputs go to a new `runs/ach-1079/` directory. Run the frozen trainer and each new variant on the same inputs with the same worker count.

1. Equality, for each scheduling-only variant against the frozen trainer: actor, critic, both Adam states, sampler RNG, `best_*` fields and every non-timing field of `training.jsonl` must match. `checkpoint.json` also embeds `build_identity` and `input_fingerprint`, which legitimately differ between binaries, so the comparison tool must exclude exactly those two.
2. Counters: `completed_episodes`, `native_ticks`, job counts per phase unchanged.
3. Unit tests: merged-pool equivalence on a small fixed case set; reduction order independent of finish order; RNG draw count and order.
4. Timing: Tier 0 on frozen cases for old versus new, reporting per-phase wall, straggler time (last finish minus median finish per join), max active jobs and aggregate ticks/s. Repeat at least three times each because the baseline varies batch to batch; run old and new alternately.

Bounded budget: at most 8 trainer runs on the 8-worker inputs, roughly 4 to 10 minutes each (observed batch walls 244 to 552 s). No training campaign, no E3, no promotion.

## 7. Constraints and what is needed from root

* Both live learners must finish (7:00 AM Pacific Oct 25) before any timing run; a simultaneous run would perturb them and the measurement. The 32 configured workers already equal the 32 logical CPUs.
* Source edits touch `crates/ach-train/src/{lib.rs,gradient_training.rs}`, a shared file with other work. I will announce on the board before editing or starting Cargo, and reuse `runs/ach-809/target` only when root releases a slot.
* The live campaigns cannot adopt any of this: their executables are frozen (`frozen/ach-train.exe`, SHA recorded in each `plan.json`). Adoption means a new campaign with a new build identity.
* Nothing here changes the answer to "can I use more cores today": not without a restart. Larger batches, as the parallel campaign already uses, are the only no-code lever and the data above supports it.

## 8. Unknowns

Per-job and per-phase durations; CPU seconds and active-job counts over a batch; serial cost of `prepare_cases`, rollout post-processing and the PPO update; a usable cost estimator for scheduling; whether scheduling-only changes reach the expected tail reduction; sensitivity to hardware beyond this 32-thread host.
