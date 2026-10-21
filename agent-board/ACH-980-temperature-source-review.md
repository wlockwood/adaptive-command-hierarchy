# ACH-980: independent review of ACH-976 sampling temperature

## Verdict

I found no source-level blocker in the ACH-976 temperature implementation. For a fixed positive temperature, it samples and optimizes the same tempered PPO policy, maps that gradient back to the persisted base actor correctly, and leaves the exactly-1.0 path structurally unchanged. This is a source/math review only: I ran no build, tests, native episodes, or training.

## Reviewed artifacts

- `runs/ach-976/ach-976.patch`, SHA-256 `882cc33b189ac082ee30ee1999fa2c3f751600fab71273a57bcd947375663223`.
- `runs/ach-976/work/crates/ach-train/src/gradient_training.rs`, SHA-256 `b4363bbd3b2bc4e845ac080c2f97db0befa9987961968f498c92ef985d62895f`.
- `runs/ach-976/work/crates/ach-train/tests/sampling_temperature.rs`, SHA-256 `bdbe5e1bf4827a6b1d893d538febb25964526ead1c826b393cb46c7f2eb344c1`.
- Compared the isolated patch against its stated pre-change base `32f0eb8`; the patch is limited to the trainer file and the new temperature integration test.

## Math and data-flow findings

`DensePolicy` stores the output layer after the hidden layer. `tempered_actor` divides every parameter in that final layer, including biases, by `T`; therefore its logits are the base logits divided by `T`. This remains true for a linear actor, where the output layer starts at parameter zero.

The PPO rollout gives the sampled policy that tempered actor. Its trace logits and old action log-probability are thus generated under the same masked distribution that the update uses. For each minibatch, `train_ppo` rebuilds the tempered view from the latest base actor, evaluates the PPO clipped policy term and entropy term on that view, averages the gradient, and divides only final-layer entries by `T` before updating base parameters. The hidden-parameter gradient already propagates through the scaled output weights, so leaving it unscaled is the correct chain rule. This includes the linear case and entropy-only clipped branches.

The sampled rollout actor is constructed after the existing trainer RNG draws, and temperature does not alter the sampler seed or RNG stream. At exactly `T == 1.0`, the view borrows the base actor and both the scaling and gradient pullback are skipped. The config field is omitted at its default, so it does not perturb serialized config identity or the existing default artifact shape. I found no new random draw on this path.

The update diagnostics rebuild a tempered view from the updated base actor. Critic/value training, GAE, the frozen initial greedy reference, greedy development scoring, best-policy selection, checkpoints, actor archives, and inference remain based on the untempered actor. The public tests explicitly compare default versus explicit-one artifacts and split/resume state, and verify persisted actor parameters remain in base scale.

## Diagnostics and remaining qualification

Temperature diagnostics are conditional on non-default `T`. They are derived from the controlled-side decisions already present in the rollout trace: episode switch counts use the same action-change expression as existing diagnostics; unforced/deviation counts use enabled mask entries and traced logits; advantage counts include only actor-eligible samples and compare the raw and standardized values; reference deltas report sign/zero counts. The delta is stored in raw score units while its comment describes score divided by 1000, but only equality-to-zero and sign are emitted, so this does not change reported counts.

There is no per-decision actor fingerprint field in the trace. The tests instead check that traced logits and old log-probabilities agree with the tempered actor, and that persisted artifacts retain the base actor. I found no claim in the implementation that a trace fingerprint exists.

The source review does not establish native release parity, behavior on the frozen coverage cases, or the proposed learning/safety predictions. Those remain separate qualification gates. The ACH-976 report records synthetic debug parity and its limits; root should retain its planned current-binary default-parity and native checks before any cooled experiment.
