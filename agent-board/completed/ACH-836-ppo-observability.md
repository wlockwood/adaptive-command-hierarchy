# ACH-836: opt-in PPO training diagnostics

Status: implemented and verified in `crates/ach-train`. The existing frozen 4,096-iteration campaign was neither modified nor stopped. No model, optimizer equation, reward, coefficient, action mask, RNG draw or batch-order rule changed. This supplies observability for a newly frozen experiment; it does not add historical detail to the existing run.

Set `"diagnostics": true` in a gradient training config to add one `diagnostics` object to each `training.jsonl` iteration row. The flag defaults to false and is omitted from serialized configs when false. Disabled history retains its existing field shape. Enabled diagnostics are persisted with the config/input identity like other experiment settings; existing source/checkpoint compatibility guards remain in force.

`diagnostics.schema_version` is 1. `action_names` declares the order `[direct, screen, pincer, regroup]`. `training_episodes` contains one object per actual collected training scenario/seed, in the existing deterministic job order:

- `scenario`, `seed`, `requested_mission`, `final_mission`, `raw_success`, `qualified_success`, `actor_completed`, `score`, `losses`, optional-valued `raid_target_damage_fraction`, and `ticks` come from the actual training episode/referee outcome and existing score/qualification functions.
- `trace_count`, `forced_count`, `unforced_count`, `unforced_action_counts`, `mean_unforced_entropy`, and `plan_switch_count` summarize controlled-side policy traces. Forced means a one-action mask. Counts and entropy exclude forced rows; a switch counts changes between consecutive chosen actions and excludes the initial plan selection. Entropy uses the recorded logits and mask without sampling. No decisions are reconstructed from greedy development evaluations.

For PPO, `diagnostics.ppo` reports aggregate statistics for the collected batch:

- `raw_actor_advantage` includes count, mean, population standard deviation, min/max and negative/zero/positive counts **before normalization**, restricted to sampled decisions with more than one legal action.
- `critic_value_before_update` and `critic_return_target` use the same statistic fields for all critic rows, including forced observations. `critic_mse_before_update` is the mean squared difference between the old critic prediction and the existing GAE return target; it is MSE, not half-MSE loss.
- `post_update.actor_sample_count`, `mean_probability_ratio`, `approx_kl`, `clip_fraction`, and `nonfinite_ratio_count` compare the final updated actor against recorded rollout log probabilities on the actor-eligible rows. The KL estimate is the sample mean of `exp(log_ratio) - 1 - log_ratio`; it is not exact distribution KL. Clip fraction is the fraction of ratios outside `[1-clip, 1+clip]`, not the fraction whose signed surrogate selected the clipped branch. This is measured once after all epochs, not per epoch. Stable log-softmax is used for observation only. Nonfinite ratios are counted and ratio/KL summaries become null rather than changing optimization.

Empty statistic means/std/min/max and empty mean entropy/ratio/KL/clip fractions are null, with explicit zero counts. PPO summaries are null when no PPO samples exist or for imitation; episode summaries still reflect the actual configured rollout behavior. No dense frame or per-decision trace export was added. Per-family advantage statistics, gradient norms, explained variance, tick-gap distributions and per-epoch KL are outside this bounded implementation.

The observer only borrows recorded episodes/samples/models and builds new summaries. The original training loop still performs exactly the same advantage normalization, shuffle, Adam calls and greedy development selection. A private read-only stable-log-probability helper was added alongside the existing gradient utilities; PPO loss and backward-pass code are unchanged.

Verification used `CARGO_INCREMENTAL=0`, `CARGO_PROFILE_TEST_DEBUG=0`, and `CARGO_PROFILE_DEV_DEBUG=0`, reusing the existing debug target without a release/native whole-workspace build:

- TDD red: the new seeded diagnostic test failed because the old config rejected the unknown `diagnostics` field.
- `cargo test -p ach-train`: **34 tests passed**, including existing gradient finite differences/clipping tests, training/resume tests and four new observer/credit tests.
- The enabled/disabled native parity test runs two actual PPO iterations. It verifies exact actor, critic, both Adam states, RNG, best actor, selection and episode/tick counters; disabled execution resumes between iterations while enabled execution runs uninterrupted. Actor and critic parameters both change between iterations, preventing a false pass from an update-free fixture. Existing history values match after removing only diagnostic and timing fields.
- A terminal-only gamma=lambda=1 test uses arbitrary nonzero critic predictions, irregular trace ticks and a forced intermediate mask. It verifies `A[t] = R - V[t]`, return targets `R`, and forced exclusion from actor eligibility. The existing forced-only optimizer test still verifies no actor step.
- A known-ratio test checks ratio 2, clip fraction 1, KL `1-ln(2)`, actor exclusion of the forced row, and critic MSE .625 with forced rows retained. Default config omission and empty statistic semantics are checked.
- `cargo clippy -p ach-train --all-targets --no-deps -- -D warnings` passed; focused rustfmt and diff whitespace checks passed.

No learning improvement or live-campaign diagnostic result is claimed. The new output makes the next experiment's per-family sampled Raid success and advantage/critic scales directly observable, rather than inferring them from aggregate scores.
