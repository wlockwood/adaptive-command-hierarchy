# Correct execution intent and train platoon policies with backpropagation

Approved design: the user's 2026-10-20 "Sounds good, do it" approves explicit assault/regroup routing, supervised learning from competent scripted decisions (including learner-visited states), subsequent PPO evaluation, and the native damage correction discussed immediately before it. Execute inline with independent helpers; no repeat permission checkpoint for these authorized changes.

## Goal and limits

Make the logged waypoint redirects consistent with the active plan, qualify actual unit damage before learning, and add a reproducible gradient training path using the same portable policy schema and legal observations. Preserve all frozen overnight artifacts and the existing ES trainer/control. Do not equate supervised accuracy, training fitness or lower casualties with improved retained goals. Full BAR hosting, learned squad/strategic controllers and unrelated terrain mechanics are outside this change.

## Tasks and ownership

- [x] ACH-701 (helper): independently reproduce native splash failure, implement collision-surface falloff/direct-hit correction in an isolated MiniBAR copy, run regression and full native tests, deliver a patch. Root reviews/applies to the actual dependency with scoped filesystem authorization and updates portable bootstrap/provenance. No catalog damage/AoE fudges.
- [x] ACH-702 (helper + root): explicit `ExecutionIntent` and structured `NavigationRedirect`; only Assault enters the assault helper. Root maps actual planner squad roles/stages to intent, logs threat/range/original/actual destination and intent, and tests regroup preservation. Raw neural inputs, logits, legal mask and selected action are recorded on demand.
- [x] ACH-703 (helper): checked analytic backpropagation for the existing dense linear/tanh network, masked softmax/cross entropy, PPO clipped surrogate/entropy and value gradients, serializable Adam. Finite-difference and meaningful learning/clipping tests before integration.
- [x] ACH-704 (root): typed native policy decision traces and seeded stochastic sampling used only during gradient training. Shared physics/observation/feedback loop, compact traces without full replay export. Deterministic inference remains the ordinary default. Forced dwell/withdraw actions are excluded from policy updates.
- [x] ACH-705 (root): supervised initialization and DAgger-style aggregation over learner trajectories, labelled by the legal coordinated planner or explicit scripted control. Evaluate teacher and learned controls separately; record label origin and hold-out partitions. Actual native rollouts, not replay imitation without state feedback.
- [x] ACH-706 (root): PPO actor/critic, bounded batches/updates, advantage/return calculation from native retained-goal rewards, shuffled minibatches, gradient clipping and exact optimizer/RNG/input-bound checkpoints. Best model selection uses development only; checkpoint before comparison suites are inspected.
- [x] ACH-707 (root + fresh reviewer): qualify corrected BAR-backed controls, bounded imitation/PPO campaigns, matched assessment/transfer and ordinary failed/successful replays. Record source hashes/limits and commit only this concern, preserving other staged work.

## Interfaces and validation

Core `PolicyDecision` records only legal feature vectors/masks/logits/action, current mission/tick/context and teacher label. The adapter adds terminal authoritative reward to training output after the actor loop; it never feeds referee state into actor features. Native `PolicyEpisode` returns compact traces plus summary/final hash using the shared engine loop. Sampling has its own seeded state and does not change MiniBAR's RNG. The gradient trainer reuses native prepared immutable inputs and validates model dimensions/finite values.

Check deterministic trace/full parity, fixed-seed sampling reproducibility, no mutation of actor-ineligible features, teacher versus learner labels on off-teacher states, mask correctness and exact interrupted/resumed training. PPO updates must match the logged behavior probabilities and handle negative advantages/clipped ratios correctly. Teacher/data selection reads training only; development selects checkpoints; evaluation never trains weights. Keep original primary mission/survival thresholds and reject all episodes with engine-order failures.

Ruling: retain the current feature/action schema for the first algorithm comparison. Do not simultaneously add role features, change geometry, alter reward weights or weaken gates; those remain measurable follow-up experiments. The corrected kernel and explicit routing create a new source identity, so start new campaigns rather than resuming the frozen overnight checkpoint.
