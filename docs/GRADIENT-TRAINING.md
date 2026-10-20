# Gradient training for BAR-backed platoon policies

These examples train the shared platoon policy on the existing BAR-backed curriculum. Run both commands from the repository root, in order:

```powershell
cargo run --release -p ach-train --locked -- --gradient-config examples/bar-platoon-curriculum/gradient-imitation.json --out runs/bar-gradient-imitation
cargo run --release -p ach-train --locked -- --gradient-config examples/bar-platoon-curriculum/gradient-ppo.json --out runs/bar-gradient-ppo
```

The imitation run starts with a direct scripted teacher. On the first iteration, the teacher controls each native episode. Later iterations run the current learned policy, then query the teacher on those learner-visited observations and add the labels to the dataset. This is DAgger-style aggregation over native episodes rather than a fixed offline trace. The PPO run starts from the imitation run's `best-policy.json`.

Both configs retain the campaign's training and development scenario paths, training seeds `7, 19`, development seeds `31, 43`, side `0`, eight workers, hidden width `8`, and top-level seed `1`. Imitation uses 8 iterations, 4 epochs, batch size 64, and learning rate 0.003. PPO uses 8 iterations, 4 epochs, batch size 64, actor learning rate 0.0003, critic learning rate 0.001, gamma 0.99, GAE lambda 0.95, entropy coefficient 0.01, and clip 0.2. Scenario and initial-policy paths resolve relative to each config file.

Training uses actual native MiniBAR rollouts to collect observations, actions, and terminal mission rewards. Backpropagation updates the policy and value networks; the engine and combat simulation are not differentiable. PPO updates the actor only for sampled decisions with more than one legal action. Forced decisions, including single-action dwell or withdrawal masks, are excluded from actor updates but still train the critic's value estimates.

Development scenarios select the saved best checkpoint. They do not feed gradient updates. Assessment and transfer encounters are not in either config and must remain outside checkpoint selection and hyperparameter tuning. `best-policy.json` is an unpromoted experiment artifact, not a production recommendation. These configs start a new gradient campaign; the older evolution-strategy (`--resume`) checkpoint format cannot be resumed with `--gradient-resume`.

To continue a gradient run, use the run directory and specify the number of additional iterations:

```powershell
cargo run --release -p ach-train --locked -- --gradient-resume runs/bar-gradient-imitation --iterations 4
```

Resume checks the runtime/source identity, scenario inputs, optimizer config, and initial-policy file hash. Keep those inputs unchanged. The PPO config's `initial_policy` points to `runs/bar-gradient-imitation/best-policy.json`, so finish the imitation run before starting PPO.

Progress reports distinguish the pre-update training rollout score and its behavior (`teacher`, `greedy` or `sampled`) from the post-update greedy development score. Resume trims history rows that were not committed to the checkpoint before an interruption. Training scenarios must leave `policy_sampling`, `policy_teacher_rollout` and `policy_trace` unset; the trainer controls them so evaluation remains deterministic.

Native policy traces are enabled by the trainer while collecting gradient rollouts. For on-demand decision logging in a scenario or replay, set the controlled bot's `policy_trace` field to `true`; the runtime then emits a `platoon_policy` event with legal inputs, logits, mask, selected action, teacher action, behavior, and log probability. Leave it unset or false for ordinary runs.

See [the BAR curriculum guide](../examples/bar-platoon-curriculum/README.md) for the source-backed scenario and unit-data limits.
