# ACH-831: bounded PPO health diagnosis

Status: diagnosis complete; no product changes, builds, optimizer runs, promotion, assessment or transfer evaluation. The existing 8,192-iteration frozen campaign was left running. Two ordinary development episodes were authorized for this diagnosis.

## Finding

The current policy has a measured behavior regression, while the development-selected best remains protected. The strongest identified training weakness is short terminal credit combined with repeated forced dwell observations and normalization of critic residuals. This investigation found no reversed policy-gradient sign, wrong clipping branch, or wrong entropy-gradient sign. It does not establish one exclusive cause of the regression.

The initial model is not an always-Direct controller. On the matched successful raid below, it spends most unforced decisions choosing Screen. The failed current model largely alternates Pincer and Regroup. Better low-level physics/execution makes the plans more meaningful, but does not establish that PPO can assign their long-term credit.

## Frozen evidence and bounded reproduction

Campaign: `runs/formation-combat-ppo-probe1-2026-10-20`, training families Defend/Raid only, train seeds 7/19, development seeds 31/43, actor seed 47, width 8. Frozen runner SHA-256 `c16774998d00789ac3908d780bd01598ce9b9057ab6d0e7b978090f46729aafa`. Checkpoint build identities: ACH `16a0f8bcb3a28f05`, MiniBAR `6425aad742f1fb46`.

The light history snapshot contained iterations 1–775. The actual initial development score is **1022.1114285714285** (first history row's best score, best iteration 0); **1024.565857...** is a later incumbent at iteration 26. The best reached **1024.596857142857** at iteration 97. Iterations 201–400, 401–600, and 676–775 each have development success rate exactly 0.5 on every row. Their mean development scores are 514.8634, 513.8393, and 513.7575. This is loss of two of four greedy development successes, rather than a mere scale change. Training rollout means near 513 are sampled-policy results and must not be equated with greedy development scores.

An immutable diagnostic snapshot was taken at iteration **835** under `runs/ach-831/snapshot-checkpoint.json`, with its hash and runner identity in `snapshot.json`. The initial weights and current actor were run on the same frozen `raid-ringed-nest` development scenario, seed 31, opponent, objectives, unit catalog, executor and binary. The diagnostic scenario only resolves file paths and enables policy traces. Commands used ordinary `--scenario`, `--platoon-model`, `--seed 31`, `--out`; no comparison command or assessment defaults were used.

| Measurement | Frozen initial policy | Current actor, iteration 835 |
|---|---:|---:|
| Requested Raid success | yes | no |
| Episode ticks | 1339 | 1980 |
| Engine actions, both sides | 185 | 272 |
| Rejected actions | 0 | 0 |
| Controlled surviving units / losses | 3 / 4 | 6 / 1 |
| Target damage fraction | 1 | 0.1351416 |
| Policy trace records | 226 | 331 |
| Four-action records | 181 | 141 |
| Forced one-action records | 45 | 190 |
| Unforced greedy choices: Direct / Screen / Pincer / Regroup | 73 / 108 / 0 / 0 | 2 / 3 / 91 / 45 |
| Consecutive plan segments | 5 | 21 |
| Mean unforced softmax entropy, nats | 0.86946 | 0.64006 |
| Mean unforced probabilities: Direct / Screen / Pincer / Regroup | .38602 / .48027 / .07373 / .05999 | .02318 / .06892 / .58657 / .32132 |

The current policy's first probabilities still favor Direct (.79145), but its subsequent state-dependent choices diverge. Current switches begin at ticks 0 Direct, 60 Screen, 120 Regroup, 180 Pincer, 534 Direct, 594 Regroup. Thus a zero-input or initial-state probe would miss the regression. Initial switches are 0 Direct, 60 Screen, 738 Direct, 876 Screen, 948 Direct. The 60-tick dwell is working; the learner repeatedly selects incompatible long-lived plans once the dwell expires. This is policy behavior evidence, not proof that any one plan or switch caused failure.

Compact reproducible inputs, traces and measurements are in `runs/ach-831/{snapshot.json,current-policy.json,initial-policy.json,current-policy-traces.json,initial-policy-traces.json,diagnostics.json}`. Full ordinary episode artifacts are in `current-raid31` and `initial-raid31`. These are greedy development trajectories, not the campaign's unavailable sampled training traces.

## Equation and implementation audit

`crates/ach-train/src/gradient_training.rs:254` uses

`delta[t] = r[t] + gamma * V[t+1] - V[t]`

`A[t] = delta[t] + gamma * lambda * A[t+1]`, with terminal bootstrap zero, and value target `A[t] + V[t]`.

`episode_ppo_samples` puts **all** episode reward on the last controlled trace: `r[last] = score_outcome / 1000`; earlier rewards are zero. Side filtering precedes GAE. Forced traces stay in critic/GAE, but `actor_eligible` excludes them from actor updates and from actor-advantage normalization. This correctly prevents learning fictitious forced choices. It also means a forced 60-tick dwell usually consumes nine additional GAE transitions, even though the actor cannot change plan in that interval. Default platoon cadence is six ticks; these scenarios override only execution cadence to 15.

With gamma .99 and lambda .95, direct terminal-reward influence at distance `k` is `.9405^k`. Its e-folding horizon is **16.3 trace transitions**, about **98 native ticks** at ordinary cadence; half-life is 11.3 transitions (~68 ticks). It is .5415 after 10 transitions, .02521 after 60, .002167 after 100, and 1.02e-8 after 300. This is the direct GAE terminal component, not the full advantage: an accurate bootstrapping critic can carry reward earlier.

Actual current trace gaps are 328 six-tick gaps plus one one-tick and one five-tick gap. Initial gaps are 219 six-tick, two one-tick, two five-tick and two three-tick gaps, from membership/lifecycle-triggered extra decisions. The current first decision is 330 transitions from the terminal reward: coefficient **1.61586e-9**. The initial successful first decision is 225 transitions away: **1.01328e-6**. At the first trace at/after tick 300 those coefficients are **3.69067e-8** and **2.31436e-5**. Even a full unit success signal scarcely directly reaches approach choices.

For comparison the ordinary discounted terminal-return factors `.99^330` and `.99^225` are approximately .0363 and .1042. Lambda attenuation, not gamma alone, accounts for most of the additional loss of direct credit. Replacing gamma with a physical-duration expression alone does not repair the `.95^k` factor. The code's gamma/lambda semantics are consistently per trace transition; no declared per-native-tick contract was found. It is therefore unjustified to call `.99` versus `.99^dt` a proven implementation bug. The changing number of traces for the same physical duration is a real modeling/invariance limitation.

`train_ppo` normalizes advantages across all unforced sampled decisions in the eight-episode batch, so small critic prediction residuals can become order-one policy signals. The actor and critic have separate networks and optimizers; a large critic loss cannot directly overwrite actor weights. The success reward is roughly 1.0 after scaling, while survival, asset health, target damage and action costs provide only hundredths. There is no dense progress or plan-stage reward. Long episodes contribute more training rows than short episodes. Forced dwell fraction also changes minibatch actor counts and the amount of actor work per episode.

Offline evaluation of the **snapshot current critic** on the two actual greedy trajectories gives values .00054–.00872 on the failed current raid (mean .00323) and .000094–.00295 on the successful initial raid (mean .001386). Using that critic and the exact existing GAE recurrence, terminal scores are .01190055 and 1.02440286; the respective first advantages are **-.00027989** and **-.00033084**. The successful trajectory's early Direct choice receives negative advantage under this critic despite eventual success. That is a concrete illustration of the credit/critic problem, not a reconstruction of the initial campaign critic or its sampled training batch. Do not infer actual batch normalization, value explained variance, or training action frequencies from these episodes.

`crates/ach-train/src/gradient.rs:121` implements `L = -min(r*A, clamp(r,1-eps,1+eps)*A) - c*H`. The unclipped log-probability derivative is `-A*r`; the derivative is zero on the beneficial clipped side. Thus gradient descent raises the probability of positive-advantage actions and lowers negative-advantage actions until the appropriate bound. The entropy derivative `c*p*(log(p)-sum(p*log(p)))` has the correct sign. Masks are respected; one-action distributions have zero policy/entropy gradient. Adam subtracts the update and clips gradient norm to 1.0. No global cumulative trust region or target-KL early stop is implemented; the `.2` ratio clip constrains each rollout's surrogate, not total drift over hundreds of iterations. `teacher: direct` only produces labels in PPO traces; it adds no imitation anchor.

Existing tests inspect finite differences for actor, entropy and critic gradients; both advantage signs and clipping directions; single-action zero gradients; forced-step critic propagation and actor exclusion; deterministic resume and optimizer state. They were **read, not executed**, because this task prohibited Cargo/build/training work. The numerical audit and two native inference episodes add evidence without claiming those tests passed here.

## One next bounded experiment

Run **one matched 128-iteration terminal-credit ablation** from exactly this campaign's initial policy and fresh optimizer/RNG state: retain the same frozen executable, physics/executor, four training/two development scenarios and all listed seeds, actor/critic rates, clipping, entropy and batching; change **gamma .99 to 1.0 and gae_lambda .95 to 1.0**. Match it against the first 128 iterations of this existing campaign. Preserve the executable identity and hash the new configuration. This is one interpretable credit-contract change involving two explicit settings, not a one-parameter ablation. With zero intermediate rewards, the equations telescope to `A[t] = R_episode - V[t]` and critic targets exactly `R_episode`; this matches the undiscounted episode score and removes attenuation caused by forced or irregular trace subdivisions. It tests whether learned short-horizon bootstrapping is driving harmful early-plan credit. The existing long campaign may continue unchanged; this is a separate bounded diagnostic, not an assertion that Monte Carlo estimates will converge.

Using the unchanged frozen executable gives a clean immediate matched experiment, but its existing logs cannot establish the internal mechanism. For a subsequent diagnostic-capable executable, add logging that does not change optimization: per family/seed sampled success and terminal score; trace counts and physical tick gaps; forced fraction; unforced action probabilities/counts, entropy and switch count; raw advantage mean/std/sign by early/middle/late episode and normalized std; value-target scale, critic MSE and explained variance; actor/critic gradient norms; mean/p95 ratio and approximate KL plus clip fraction per epoch; greedy development results by scenario/seed. Preserve one sampled trace per family at predeclared iterations 0/1/16/64/128 rather than every world frame. Report both selected-best and current policy. For the measured successful initial raid and the snapshot critic, gamma=lambda=1 changes the first advantage from -.00033084 to approximately +1.02311886; the failed current raid changes to +.01061655 before batch normalization. This is offline equation evidence, not a prediction of the new training trajectory. Episode-length weighting and batch normalization remain potential sources of bias.

Useful deterministic regression tests, before implementing any different temporal contract: (1) terminal-only zero-critic episode with lambda 1 must yield `A[t] = gamma^(N-1-t)*R`, and gamma=lambda=1 with arbitrary critic values must yield `A[t] = R-V[t]` and value targets `R`; (2) retain the existing forced-step exclusion test; (3) if later adopting duration-based discounting, explicitly declare gamma/lambda time units and test equal physical-duration returns under insertion/removal of forced intermediate observations. That last invariant currently fails by construction, but is a contract change rather than evidence of a reversed PPO gradient. A broader action interface, reward shaping, entropy sweep or executor change should not be bundled into this ablation.

Success is not a tiny selected-score increase: require restored greedy raid success for both existing development seeds while retaining defense success, and report whether approach-stage advantages and plan switching changed. With only four development episodes this remains development evidence. Failure of this ablation would weaken the short-credit hypothesis and focus the next diagnosis on state aliasing, critic fit, and disruptive high-level plan selection; it would not justify blindly increasing campaign length.
