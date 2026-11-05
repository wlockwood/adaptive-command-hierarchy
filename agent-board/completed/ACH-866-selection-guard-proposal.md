# ACH-866: competence qualification versus development selection

Status: read-only diagnosis/proposal complete. Only this report was added. No trainer/config/runtime edits, builds, training, native episodes, frozen-run changes, staging, or commits.

Recommendation: keep ordinary postselection qualification as the immediate acceptance gate; do not change selection midway through the frozen comparison. Geometric6479's favorable-Raid failures already suffice to reject its promotion despite development 6/6. Fixing its action-selection failure is separate work (ACH-865), and a guard cannot make an incompetent policy learn. A future opt-in competence guard is useful if unattended campaigns must retain a usable candidate automatically, because current artifacts can discard competent intermediate policies that lose on the development scalar. It is not required to reach the present decision.

## What selection actually does

`gradient_training.rs:322` evaluates scripted baselines and the initial learned actor on the independent development partition. It also evaluates the initial actor greedily on training cases (`:329`), then initializes `best_actor` and `best_development_score` from development alone (`:343`). No initial competence veto applies.

Each iteration collects training rollouts, updates the actor, then evaluates the **updated greedy actor** on development (`:642`). Replacement is exactly `dev.score > checkpoint.best_development_score` (`:651`). Neither success per training scenario nor preservation of known training competencies participates. `EvaluationStats` averages scalar episode scores after accumulating them; it does not enforce a per-case goal/loss floor (`lib.rs:760`).

The logged `train_rollout_score_before_update` belongs to the previous actor's sampled PPO behavior (`gradient_training.rs:609`, `:768`), not to the selected updated actor running greedily. Its association with a new best checkpoint is historical telemetry, not a matched competence evaluation. A successful sampled trace, an aggregate training reward, or a low optimizer loss cannot establish that greedy deployment retains the positive Raid cases. This is a behavior/actor mismatch, not evidence that the training score itself was falsely computed.

`save_gradient_artifacts` overwrites `best-policy.json` with the raw development incumbent and saves a checkpoint containing that incumbent plus the latest actor (`gradient_training.rs:1341`). Training history records scores, not every actor's weights. Ordinary qualification of those two saved policies therefore protects promotion, but cannot recover every discarded intermediate policy afterward.

## Evidence and partition interpretation

- ACH-858's frozen 512 milestone has best iteration 0 in both matched reward arms. The unchanged policy is the earlier geometric6479 selection. Different reward scores and final-update episode times do not establish a selected improvement. The archived continuation receipt explicitly excludes later runtime fixes.
- ACH-861 reproduces geometric6479 failing favorable open-road training Raid seeds 7/19 with Screen/Pincer cycling, while fixed Direct/Pincer controls win. These are evaluated positive training regressions with a concrete learned-choice mechanism, not untouched transfer failures.
- ACH-862's turn-aware520 control passes the three development scenarios at seeds31/43 plus favorable/moderate Raid seeds7/19: ten agreed retained goals. Its later continuation selection also passes ten but slows both favorable raids and adds a casualty on moderate seed7. Goal-only qualification would not expose the latter as a rejection; case-level loss/time comparisons remain necessary.
- ACH-863 shows why qualification is tied to the exact runtime/options: the same turn520 weights pass all six Assigned Raid pilot cells but corrected Line fails one and adds casualties. A frozen competent policy is not automatically a competent anchor under a new executor or action mask.

The archived PPO config has eight training scenarios at seeds7/19 (16 sampled training episodes per update) and three development scenarios at seeds31/43 (six greedy selection episodes). The favorable/moderate Raids are already in training. Reusing them as explicit regression guards does not create new holdout evidence. The development partition is independent of training rollouts but repeatedly used for model selection; it is not an untouched final generalization test. Assessment/transfer remain uninspected and must stay outside guard design, threshold tuning, and incumbent choice.

## Minimal future guard, if automated candidate retention is needed

Use a **separate qualified incumbent**, leaving the original development score computation, raw best actor, and raw best report untouched. Do not blend guard rewards into the development average or relabel a constrained selection as the original raw winner. An external selector over coherent archived candidate checkpoints is also sufficient; it needs candidate weights preserved, not just scalar history.

Bound the optional first guard to the two already-known positive Raid training scenarios (favorable open road and moderate crossfire), seeds7/19, exact ordinary greedy actor, fixed side/opponent, requested missions/deadlines, and frozen input bytes. First qualify an explicit reference policy on the **same** executor/options as the proposed run. Existing old-runtime pass results are reference evidence, not substitutes for that launch qualification.

Pass each of the four guard cells only if the requested retained goal succeeds, actor/referee agree, there are no rejected/invalid orders, and combat losses do not exceed that cell's fixed reference budget. Check every cell: two goals or several losses cannot be traded against another case by a mean. Report first referee-success ticks for Raid/Withdraw and all per-case deltas; duration mission horizon is not a speed win. Do not add a timing veto or tune a slowdown tolerance implicitly. Any further rule about speed versus improved survival must be declared before the new run, keeping the safety and timing judgments visible.

Select the highest **unchanged development scalar among guard-passing candidates** as the qualified artifact. Keep its iteration, policy hash, development score, guard matrix, fixed reference identity, and rejection reasons separate from the raw development best. If none qualifies, emit no qualified candidate. Never call the unqualified initial raw winner a fallback qualified model.

Important trigger detail: run guards for actors that could improve the qualified incumbent, not only actors that set a new raw development record. Geometric6479 starts with strong development but fails the favorable guard; a competent updated actor with a slightly lower development score must remain eligible. Before any qualified actor exists, this can require four extra greedy episodes per update: at most 4 added to the current 22 episode jobs, about 18% more jobs, with wall-time cost depending on episode length. After one qualifies, skip the guard when the candidate cannot exceed its development score. Guard evaluation must consume no training sampler/optimizer RNG.

## Acceptance and risks for that future change

A bounded implementation should prove: default raw selection/checkpoint bytes and RNG behavior unchanged; a higher-development actor that fails one guard cannot replace the qualified actor; a lower-than-raw-best but competent actor can become the qualified actor; no qualified fallback when initial competence fails; exact qualified-incumbent resume with guard/reference inputs bound to identity; and report values distinguish raw, constrained, and ordinary qualification results. Guard changes require a fresh explicit run identity and cannot be applied to frozen runs or their optimizer continuation.

This guard protects four declared competencies, not all platoon behavior. It can encourage overfitting those seeds, reject useful tradeoffs through fixed casualty budgets, miss formation/participation problems despite winning, and add material evaluation cost. Existing ordinary matched replay qualification remains necessary for selected-model movement, losses, and time. Untouched transfer is still needed for later generalization claims. Current frozen evidence and archived milestones should remain immutable regardless of whether a guard is implemented later.

Sources inspected: current `crates/ach-train/src/gradient_training.rs` and `lib.rs`; archived `runs/advance-line-reward-comparison-2026-10-21/legacy/milestone-512/report.json` config; its `continuation-512.json` receipt; and ACH-858/861/862/863/865 board reports. No new result was measured in this task.
