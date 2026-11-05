# ACH-976 report: consistent sparse-deviation sampling temperature (trainer-only, source + tests + patch)

Status: **implemented in an isolated copy and delivered as a portable patch; not applied to the main tree.** No training, native campaign, Git write, ach-core change or MiniBAR change was made. Only this report and my own ACH-976 row in `agent-board/index.md` were written in the main tree; all other files are under `runs/ach-976/`.

Root continuation: that status describes Claude's original handoff. Root has now integrated the two reviewed files and completed fresh merged source/release checks under [ACH-981](ACH-981-temperature-integration.md), with actual-source review [ACH-980](ACH-980-temperature-source-review.md). Real training/default-parity and cooled evidence are still pending ACH-978. The actual bounded probe uses the completed ACH-966 seed67 coverage inputs with matched fresh default controls; the older seed73 proposal below is historical, not its input declaration.

## Verdict

`GradientTrainingConfig.sampling_temperature` (omitted/default exactly 1.0, skipped from serialization at 1.0) is implemented in `crates/ach-train/src/gradient_training.rs` only. For sampled PPO training one tempered copy of the *current* base actor (final-layer weights and biases divided by T, hidden layers unchanged) drives rollout sampling, the traced logits/old log-probabilities, PPO ratio/loss/entropy gradients and post-update probability diagnostics; final-layer gradients are divided by T and the optimizer steps the base actor. Everything else stays on the base actor. At T = 1.0 the code path uses the base actor by reference (`Cow::Borrowed`) and skips the pull-back; I verified byte-level parity with the pre-change source (below). All 87 `ach-train` tests pass in the isolated copy (46 lib incl. 9 new, 4 new integration), strict clippy and `rustfmt --edition 2024 --check` are clean on the owned files.

## Files, hashes, patch

| File | Before sha256 | After sha256 | Lines |
| --- | --- | --- | ---: |
| `crates/ach-train/src/gradient_training.rs` (modified) | `258b9e9e64fab200561aba9daaff8c223a93fd9a9d16e51a648c1ae0ced2e0e3` | `b4363bbd3b2bc4e845ac080c2f97db0befa9987961968f498c92ef985d62895f` | 2508 -> 3411 |
| `crates/ach-train/tests/sampling_temperature.rs` (new) | absent | `bdbe5e1bf4827a6b1d893d538febb25964526ead1c826b393cb46c7f2eb344c1` | 405 |
| `runs/ach-976/ach-976.patch` | | `882cc33b189ac082ee30ee1999fa2c3f751600fab71273a57bcd947375663223` | 1503 |

Patch: `D:\code\BAR\adaptive-command-hierarchy\runs\ach-976\ach-976.patch` (git `a/`..`b/` paths, LF). `git apply --check runs/ach-976/ach-976.patch` against the current main tree succeeds (the main-tree `gradient_training.rs` still has the "before" hash; the main tree has other agents' uncommitted edits elsewhere, none touch these two paths). A `patch -p1` application onto a scratch copy of the pre-change file reproduces the isolated copy byte-for-byte. Net: 1321 insertions, 13 deletions; of the 916 `gradient_training.rs` insertions, about 270 are non-test code and about 645 are private unit tests; the new integration test file adds 405 lines.

Isolated tree (lean, no target dir): `runs/ach-976/work` (Cargo files, `ach-core`, `ach-minibar` src, `ach-train`, only `ach-runner/build.rs` for the shared build-identity script), `runs/ach-976/minibar` (src/viewer/examples copy of `D:\code\BAR\minibar`), `runs/ach-976/basework` (same tree with the pre-change `gradient_training.rs`, for parity), `runs/ach-976/gradient_training.rs.orig`. Scratch evidence: `runs/ach-976/parity_dump.rs`, `runs/ach-976/compare_parity.py`, `runs/ach-976/parity/`.

## Source / provenance facts (read, not hypotheses)

- `DensePolicy` layout (`ach-core/src/policy.rs` doc comment): hidden rows first `[bias, inputs...]`, then output rows `[bias, sources...]`; `hidden == 0` makes the whole model one output layer. Final layer starts at `hidden * (inputs + 1)`.
- The runtime computes the traced logits with `model.logits(&input)`, then `probabilities(&logits, &mask)`, samples with the separate SplitMix64 stream, and records `probabilities[action].ln()` as `log_probability` (`ach-core/src/runtime.rs:1034-1058`). Handing the rollout a tempered model therefore tempers sampling, trace logits and old log-probabilities at the source; no ach-core change is needed. The trainer's RNG is not consumed differently (`rng_after` equality asserted in a test).
- `ppo_loss_and_gradient`/`action_log_probability` (`gradient.rs:97-176`) differentiate softmax of the model they are given; `backward` (`gradient.rs:338-380`) sends the hidden gradient through `model.parameters[output weights]`, i.e. through the tempered weights if the tempered model is passed. This is why hidden gradients need no extra factor.
- `Adam::update` clips the global gradient norm to `max_grad_norm = 1.0` (`gradient.rs:215-280`, call sites pass `1.0`); the clip sees the pulled-back gradient.
- `build.rs` fingerprints `src/crates/Cargo.*` of both workspaces into `build_identity`; resume refuses a different identity (`resume_run`). Any source change, including this patch, changes the identity and the fingerprint. That is existing behavior, not new.
- Existing `plan_switch_count` (`training_episode_diagnostics`) counts changes of chosen action between consecutive controlled decisions, forced decisions included. I extracted that exact expression into `count_plan_switches` so ACH-947's "plan switches" and the new summary share one definition.

## Design (line numbers are in the patched file)

| Item | Where |
| --- | --- |
| `sampling_temperature: f32`, `#[serde(skip_serializing_if = "sampling_temperature_default")]`, `Default` = 1.0, container `#[serde(default)]`, `deny_unknown_fields` kept | 109-113, 149 |
| `tempered()` = `!= 1.0` | 156 |
| Validation: finite and `> 0`; non-1.0 requires `algorithm == ppo` | 220-225 (in `validate_shape`, so also on resume) |
| `final_layer_start`, `tempered_actor` (f64 divide, refuse non-finite or `> f32::MAX`, revalidate), `actor_view` (`Cow::Borrowed` at exactly 1.0), `pull_back_final_layer` (divide final-layer f64 gradient entries only, refuse non-finite/out of f32 range, length-checked) | 1175-1237 |
| Enabled-only diagnostics helpers `count_plan_switches`, `TemperatureEpisode`, `temperature_episode`, `actor_advantage_counts`, `temperature_summary`, `PpoUpdate` | 1239-1356 |
| Rollout actor chosen once per rollout batch (after the job RNG draws, so RNG order is unchanged) and cloned into each episode | 1583-1599 |
| Enabled-only per-episode mechanism counts from the existing trace | 1676 |
| `train_ppo`: tempered view rebuilt every minibatch from the current base actor; PPO loss/entropy gradient on that view; f64 averaging, then pull-back, then the same f32 cast and `Adam::update` on the base actor; post-update diagnostics on a fresh tempered view | 2041, 2077-2078, 2109-2111 |
| History row key `sampling_temperature` only when T != 1.0 | 1510 |

### Exact tempered / untempered boundary

| Use of the actor | Tempered at T != 1? | Evidence |
| --- | --- | --- |
| Rollout sampling (probabilities, SplitMix draw) | **yes**, via the tempered `platoon_model` | 1583-1599; private rollout test asserts traced `logits == tempered.logits(inputs)` and `== base_logits / T` |
| Traced `logits`, stored `log_probability` (old probabilities) | **yes**, produced by the tempered rollout, not re-derived | same test: `log_probability == ln(softmax(tempered logits)[action])`, within 1e-5 of `action_log_probability(tempered)` |
| PPO ratio, clipped loss, entropy term (gradient path in `train_ppo`) | **yes** (`sampled_actor` view, rebuilt each minibatch) | 2041; `tempered_update_steps_the_base_actor...` re-derives the update independently |
| PPO gradient delivered to the optimizer | final-layer entries `/ T`, hidden entries unchanged | 2077; `pull_back_*` and finite-difference tests |
| Post-update `ppo_diagnostics_after_update` (ratio, KL, clip fraction) | **yes** (fresh tempered view of the updated base actor) | 2109; `post_update_diagnostics_use_the_tempered_probabilities` (ratio 1 with tempered samples, control with base actor is not 1) |
| Per-episode `mean_unforced_entropy` | yes, because it reads traced (tempered) logits | existing code, unchanged |
| Optimizer target | **base actor** (`checkpoint.actor`) | Adam update unchanged, steps the untempered parameters |
| Adam first/second moments, `actor_optimizer` | base-parameter space | unchanged |
| Critic, GAE, returns, `value_loss_and_gradient` | no (critic never sees the actor) | unchanged |
| Frozen greedy initial reference (`collect_initial_reference`) | no, base initial actor, argmax invariant | line 574 call unchanged; public test compares rows/hash/ticks equal to a default run |
| Initial baseline evaluations (`evaluate_cases`) and per-iteration greedy development evaluation | no, base actor | lines 566/572/1444 unchanged |
| `best_actor` / best-policy.json | no, base actor | line 1459 unchanged |
| Actor archive files and metadata | no, base actor | line 1527; public test: iteration-0 archive bytes == initial policy; archives 1,2, checkpoint and best move by < 0.1 (an Adam step is about the learning rate 0.01; a stored tempered actor would be >= 0.2 away) |
| `checkpoint.json` actor, resume | no, base actor; resumed run is byte/value identical to a direct run | public resume test |
| Inference (`ach-runner`, MiniBAR, anything outside the trainer) | no | untouched |

## Enabled-only diagnostics

Added only when `sampling_temperature != 1.0`; no key and no extra work otherwise (byte parity verified). History row key `sampling_temperature` (schema_version 1), independent of the `diagnostics` flag:

- `temperature`, `episodes`.
- `plan_switches`: `per_episode`, `median` (average of the middle two for an even count), `mean`, `max`. This is the same quantity as the existing `diagnostics.training_episodes[*].plan_switch_count` (asserted equal in a test), the ACH-901/947 definition.
- `unforced_decisions` per episode and `greedy_deviations` per episode: unforced decisions whose sampled action differs from the first highest-logit enabled action of the traced logits (the M5 "deviation from greedy" quantity; derived only from existing `PolicyDecision` logits/mask/action, no new capture, no referee state).
- `reference_delta` (initial_reference mode, else null): `nonzero_episodes`, `zero_episodes`, `positive_episodes`, `negative_episodes` for (sampled score - frozen reference)/1000.
- `actor_advantage`: eligible sample counts before and after mean-centering/standardization (`raw_zero/nonzero/positive/negative`, `standardized_positive/zero/negative`, `zero_raw_made_positive`, `zero_raw_made_negative`). The last two measure the ACH-901 section 7 hazard directly (exact-zero deltas given a nonzero signal by centering).

Sampled failure rate comes from the existing opt-in `diagnostics.training_episodes[*].qualified_success`/`raw_success`/`actor_completed`, so the probe must keep `"diagnostics": true`. E2b (scale-only advantages) is **not** implemented.

## Tests (written first, RED, then GREEN)

Environment: `runs/ach-809/target` (debug, `CARGO_INCREMENTAL=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_PROFILE_DEV_DEBUG=0`), source mtimes refreshed, `df -h /d` before each cargo command; free space went 2.4 GiB -> 2.1 GiB, never near the 1 GiB floor. All commands run from `runs/ach-976/work`.

RED (before implementation, tests only):

- `cargo test -p ach-train --test sampling_temperature --no-run` -> 4 compile errors (`no field sampling_temperature`).
- `cargo test -p ach-train --lib --no-run` -> 35 compile errors (missing `tempered_actor`, `actor_view`, `pull_back_final_layer`, `count_plan_switches`, `TemperatureEpisode`, `temperature_*`, `actor_advantage_counts`, `PpoUpdate`, the config field and `RolloutBatch.temperature_episodes`).

GREEN (final run, after the last `rustfmt` pass, `cargo test -p ach-train --no-fail-fast`):

| Binary | Result |
| --- | --- |
| lib (`gradient_training` + others) | 46 passed (37 pre-existing + 9 new) |
| bin `ach-train` | 1 passed |
| `actor_archive` | 6 passed |
| `gradient` | 7 passed |
| `gradient_training` | 8 passed |
| `native_success_time` | 2 passed |
| `raid_mask_preparation` | 1 passed |
| `reference_advantage` | 5 passed |
| `reward_profile` | 6 passed |
| `sampling_temperature` (new) | 4 passed |
| `training_smoke` | 1 passed |

Total 87 passed, 0 failed. `cargo clippy -p ach-train --all-targets -- -D warnings` clean; `rustfmt --edition 2024 --check` clean on both owned files (the pre-change file was also clean, so the formatting diff is only my lines).

New private unit tests (`gradient_training.rs`): scaled logits for linear (hidden 0) and hidden (hidden 2) networks equal base logits / T, masked softmax equals softmax(logits/T), argmax invariant, hidden params untouched, `T == 1.0` is `Cow::Borrowed`; invalid T (0, negative, NaN, +/-inf), f32 overflow of a scaled final parameter, huge pulled-back gradient and wrong gradient length are rejected, and `validate_shape` rules; pull-back touches only final-layer entries; **finite-difference PPO gradient at T = 0.25** through every hidden and output parameter, for hidden 0 and 2, a legal mask with one disabled action, four branches (unclipped positive/negative; clipped positive/negative, where the policy term is verified inactive and only the entropy term remains), and a sensitivity check that the gradient without the 1/T pull-back is detectably wrong; `train_ppo` equals an independent re-derivation (standardize, tempered gradient, pull-back, Adam on the base) exactly, for hidden 0 and 2, and differs from the T = 1 update; post-update diagnostics use tempered probabilities; advantage-count and episode-mechanism definitions (including tie-breaking and the forced-decision switch); and a **native rollout** test showing the trace logits/old log-probabilities come from the tempered model at T = 0.25 and are the base ones at 1.0, the on-policy ratio is 1, and trainer RNG state after the rollout is identical for both temperatures.

New public tests (`tests/sampling_temperature.rs`): omitted vs explicit 1.0 serialize identically and the key is absent; 0.25 round-trips; invalid values (0, -0.25, 0.0, 1e39 -> inf, 1e-46 -> 0, null) and non-PPO with T != 1 are refused before any output directory exists; omitted vs explicit 1.0 give byte-identical `checkpoint.json`, `report.json`, `best-policy.json`, history rows and all archive files, and an explicit-1.0 run interrupted after one update and resumed matches; a T = 0.25 run (initial_reference mode, hidden actor) is deterministic across split/resume, has a different fingerprint and trajectory than the default run, keeps reference rows/hash/ticks identical to the default run, persists only base-scale actors (archive 0 equals the initial policy bytes; checkpoint, archives, best within Adam-step distance), and writes the diagnostics with consistent counts.

Mutation checks (temporarily broken, each caught, then restored; file restored byte-identical): rollout with the untempered actor -> rollout test fails; no pull-back -> optimizer-boundary test fails; post-update diagnostics on the base actor -> diagnostics test fails; PPO loss on the base actor -> optimizer test fails; pull-back also scaling hidden entries -> pull-back and finite-difference tests fail.

### Default-path parity against the pre-change source

Within the new binary: omitted vs explicit 1.0 (above). Additionally, the pre-change source (`basework`) and the patched source (`work`) were run on the same deterministic configurations (PPO GAE hidden 2, PPO initial_reference hidden 2, PPO GAE linear; each 2 updates + resume 1, epochs 2, batch 7, diagnostics on, archive interval 1, scratch Hold scenario). `python -I runs/ach-976/compare_parity.py runs/ach-976/parity` reports identical checkpoint (actor, critic, both Adam states, RNG, best, counters, initial_reference rows), report, best-policy bytes, all history rows (timing keys removed), and all 24 archive files, with only `build_identity`/`input_fingerprint` (and the metadata that embeds them) excluded; "OK 36 artifact comparisons". This is a debug-build comparison on a synthetic scenario, not on frozen ACH-966 fixtures.

## Assumptions

1. A non-default temperature with `algorithm: imitation` is rejected (the spec's "sampled training only"); explicit 1.0 with imitation is accepted and unchanged.
2. Pull-back is applied after the f64 minibatch average and before the f32 cast; for T = 0.25 (a power of two) this is exact, for general T it differs by at most f32 rounding from scaling per example.
3. The history `temperature` value is `f64::from(f32)` (0.25 prints exactly; 0.1 would print 0.10000000149011612). The config itself serializes the shortest f32 form.
4. "Greedy deviation" uses the traced (tempered) logits; their argmax can differ from the base argmax only under f32 rounding ties.
5. `sampling_temperature` participates in `gradient_fingerprint` only when != 1.0 (it is skipped otherwise), so default fingerprints are unchanged by this field; only the global source fingerprint changes.

## Hypotheses and risks (not measured)

- Effective step size: Adam steps are about learning-rate-sized in base-parameter space, and the tempered logit moves by roughly 1/T of that (4x at T = 0.25). The PPO clip fraction/approx KL in the existing post-update diagnostics (now measured on the tempered actor) will show whether 4x faster ratio drift makes clipping dominate; I did not tune anything.
- Global gradient-norm clip (1.0): the pulled-back final-layer gradient is 1/T larger, so clipping may bind more often. Unmeasured.
- Sparse deviations may leave many exact-zero reference deltas; mean-centering would then assign them a nonzero standardized advantage. The new counts measure this; E2b is deferred until they show it.
- The E2 causal story itself (T = 1 near-flat softmax causing 9-20 deviations from a 2-switch greedy path) is the ACH-901 hypothesis M5, not a result of this task.

## What root must do before any cooled experiment

1. Review and apply `runs/ach-976/ach-976.patch` (adds one new file, modifies one). Docs mentioning the config (for example `examples/bar-efficiency/README.md`, which documents `actor_advantage_baseline`) were out of ownership and are not updated.
2. **Default-behavior parity of the new binary against the completed coverage run.** `build_identity` changes with any source change, so the ACH-966 checkpoints cannot be resumed by the new binary. Instead start fresh with the new binary and the unchanged ACH-966 configs (both the GAE and initial_reference arms, `sampling_temperature` omitted), for a few updates, and compare against the first rows of the completed runs' `training.jsonl`: all keys except the four timing keys (`elapsed_seconds`, `episodes_per_second`, `ticks_per_second`, `eta_seconds`) must be equal, `checkpoint.json` fields `actor/critic/actor_optimizer/critic_optimizer/rng/best_*/initial_reference.rows` must be equal, and no `sampling_temperature` key may appear anywhere. Use the same release/native build conventions as the coverage run. My parity evidence is synthetic and debug-only.
3. Run the native/release checks root owns (workspace build, the other crates' tests) and keep the frozen inputs/models read-only.

## Pre-registered predictions for the bounded mechanism probe (declare before launching)

Probe: `sampling_temperature = 0.25` only (no sweep, nothing else changed), 64 updates, same training cases, seeds and initial policy as the ACH-947 seed-73 reference arm, `"diagnostics": true`, `initial_reference` and/or GAE as in that baseline. Baseline at T = 1 (ACH-901/ACH-947 seed 73): median plan switches 20, sampled failure 5.1%.

- **P-switch:** the median over all sampled training episodes in updates 1..64 of `sampling_temperature.plan_switches.per_episode` (same definition as `plan_switch_count`) is **<= 6**.
- **P-fail:** the sampled failure rate over the same episodes is **<= 1%**, where failure is `qualified_success == false` in `diagnostics.training_episodes` (raw failures and `actor_completed == false` reported separately, not hidden).
- **Greedy safety/time is a separate gate**, not part of this probe's pass/fail: the complete-case evaluation (all ordinary cells, every goal and actor/referee completion, frozen initializer and C1 Off loss budgets, Raid first-success clocks) applies to greedy actors from the probe, never to the sampled statistics.
- **Monitors (not gates):** per-update `actor_advantage.zero_raw_made_positive/negative`, `reference_delta.zero_episodes` and `greedy_deviations`. If most episodes have exactly zero reference delta and zero-delta samples receive a large standardized signal, that is the evidence required before E2b; otherwise do not build it.
- **Invalidation:** any nonfinite scaled parameter/gradient error, a default-parity mismatch from step 2 above, or a missing `sampling_temperature` summary in an enabled run.

## Claim limits

Verified: arithmetic/gradient/RNG/serialization behavior of the trainer code in a debug build on synthetic scenarios and the unit and integration tests above. Not verified: effect on learning, on the real ACH-966 fixtures, on release/native builds, or on any prediction above.
