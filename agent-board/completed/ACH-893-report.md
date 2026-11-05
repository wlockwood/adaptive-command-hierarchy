# ACH-893: opt-in frozen initial-reference PPO actor advantages

Status: implemented, focused checks passed, source ownership returned to root. No release build, movement/default changes, campaign mutation, staging or commit. This implements a controlled ablation, not a cure or learned-gain claim.

Owned Rust paths: `crates/ach-train/src/gradient_training.rs` and new `crates/ach-train/tests/reference_advantage.rs`. No required `lib.rs` export change: the public enum is available at `ach_train::gradient_training::ActorAdvantageBaseline`. Evidence/logs and tiny test outputs are under `runs/ach-893/`.

## Configuration and exact actor contract

`GradientTrainingConfig.actor_advantage_baseline` accepts `gae` (default, omitted on serialization) or `initial_reference`. The reference mode requires PPO, gamma1, GAE lambda1, and an explicit `initial_policy`; invalid values/mode/discount/initializer combinations fail before output creation. Entropy remains a declared optimizer setting; root's planned matched ablation uses entropy0 in both arms.

Fresh reference runs greedily evaluate one **additional, explicitly counted** initial-model episode for every ordered training scenario/seed pair, before the first sampled rollout. This work is separate from the trainer's existing initial training-summary evaluation: a two-scenario/two-seed warmup adds exactly four reference episodes. Neither reference evaluation nor metadata construction touches the training sampler/optimizer RNG.

Only sampled multi-action actor-eligible raw advantages change:

`actor_advantage = ((sampled_terminal_score_f64 - frozen_reference_score_f64) / 1000.0) as f32`.

Existing GAE computation/critic return targets retain all controlled decisions, including forced decisions. Forced/greedy decisions remain excluded from actor updates. Actual masks, sampled actions, behavior log probabilities, PPO clipping, eligible-sample standardization, greedy development selection and optimizer settings are otherwise unchanged. In reference mode with entropy0, a completely zero actor-gradient batch skips actor Adam entirely, preserving parameters, stale moments and step count; the critic still updates. Default GAE retains its prior Adam behavior.

## Frozen reference identity and accounting

Reference checkpoints/reports expose `initial_reference`, containing schema1, bundled initial-policy SHA-256, existing input fingerprint, compiled build identity, controlled side, reward profile, ordered rows, a SHA-256 of those exact rows, reference episode count and native ticks. Each row stores logical `case_index`, source scenario-content SHA-256, seed, f64 score and native episode ticks. It does not bind an additional absolute scenario path.

Resume reuses the exact stored rows, without native recomputation from a trained actor. It rejects missing/unexpected reference tables, model/input/build/profile/side mismatch, invalid row count/order/scenario hash/seed/score/tick values, row integrity mismatch or inconsistent reference work counters. The existing bundled-input manifest also binds the initial-policy bytes and all scenario/map/catalog resources. No old/frozen run is changed or silently migrated.

Reference episode/tick work is added once to `completed_episodes`/`native_ticks` at fresh initialization and retained exactly on resume. History names the reference mode and cumulative initial-reference work explicitly; per-episode diagnostics expose frozen score, f64 score delta and mathematical actor advantage. Reports include the full reference table and actor contract. Default GAE emits none of these new fields and runs no reference episodes.

## RED/GREEN and focused verification

All Cargo checks used `--target-dir runs/ach-809/target`, `CARGO_INCREMENTAL=0`, `CARGO_PROFILE_TEST_DEBUG=0`, and `CARGO_PROFILE_DEV_DEBUG=0`.

- RED: the new integration target failed on missing `ActorAdvantageBaseline` and config field before implementation.
- RED: the stale-momentum regression with the skip disabled showed zero-gradient actor weights drifting from -0.01 to -0.013564046. GREEN: restoring the reference entropy0 zero-gradient skip preserved the complete actor/Adam state, while critic updates continued. The same test confirms old GAE momentum behavior remains and uniform positive reference deltas can standardize to zero.
- Final command: `cargo test -p ach-train --target-dir runs/ach-809/target --lib --test reference_advantage --test gradient_training --test reward_profile`: **56 passed, zero failed** (37 unit, 8 existing gradient, 5 new reference, 6 reward-profile tests). [Log](../../runs/ach-893/focused-tests.log).
- `cargo clippy -p ach-train --target-dir runs/ach-809/target --lib --tests -- -D warnings`: passed. [Log](../../runs/ach-893/clippy.log).
- Owned-file rustfmt and scoped diff checks passed. Root owns full workspace/release qualification.

Tests cover omission/unknown enum/strict validation; omitted versus explicit GAE identical complete checkpoints; matching sampler RNG, actor and critic on forced native traces; exact separate reference work counts; independently native-scored ordered case/seed references; actual sampled multi-action diagnostics and raw actor deltas; f64 subtraction preserving a tiny difference erased by premature f32 conversion; forced actor exclusion with unchanged critic horizon; exact Bernoulli baseline expectation; stale-momentum/step stability; missing/order/score/model/input/build corruption rejection without checkpoint mutation; and bit-identical uninterrupted versus split-resume checkpoints/reference rows.

## Portability and mathematical limits

The additional portability request was reconciled with the existing supported contract: a prepared bundle with relative config/input/model paths can move **before launch**, after which native reference collection and ordinary same-run resume succeed with the original bundle location removed. A dedicated integration test verifies this. Completed-run relocation is an existing base-trainer limit because resolved configuration/input fingerprints bind absolute paths; this change does not redesign fingerprinting or add completed-run remapping. Logical reference row binding introduces no additional absolute-path dependency beyond that existing contract.

The fixed reference is action-independent for the unclipped on-policy score-function estimator. The exact Bernoulli check confirms baseline cancellation to p(1-p). This does not prove equivalence under multiple clipped PPO epochs. Eligible-sample standardization can erase a common improvement or rescale small differences; episode-constant deltas supply no action-level temporal attribution. Critic learning remains active, and actor sampling variance/development-selection exposure remain. The matched entropy0 GAE/reference pilot and ordinary per-case goal/loss/first-success qualification are still required before interpreting results.
