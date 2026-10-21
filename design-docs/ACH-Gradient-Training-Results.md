# Intent routing and native gradient training

The approved gradient milestone is implemented. Supervised learning removes the selected overnight policy's raid hesitation in the new experiment, but the learned model matches its Direct teacher and PPO adds no development improvement. The model remains unpromoted. Full BAR hosting and role-aware features/executors remain future work.

## Behavior and mechanics

The old "short-range cover standoff" was scripted enemy weapon-range avoidance, not terrain cover. Runtime now gives movement an explicit Assault, Regroup, Withdraw, Hold or Support intent. Only Assault enters that helper. Emitted redirects record the threat identifier and weapon range, original and actual destinations, reason and intent. Regression tests cover the actual HierarchyBot path, including suppression of an equivalent in-flight proposal. On-demand `policy_trace` events expose the legal inputs, logits, mask and action used by the network.

MiniBAR now measures positive-radius splash from the modeled collision surface and applies the source falloff formula. Native dependency commit: `12c6356013df8399c8c18c62e982b2d2e6486f43`; portable patch and bootstrap are included. Controlled Pawn and Blitz probes now measure 88.8 and 85.8 DPS versus source 90, previously 23.3 and 21.3. The BAR catalog, source damage and source AoE are unchanged. MiniBAR's cylinder remains an approximation of Recoil's arbitrary collision volumes. See [mechanics report](../agent-board/completed/ACH-701-splash-report.md).

## Training and selection

Both algorithms use compact policy traces from the shared native simulator loop. The actor sees only legal current observations. Terminal mission outcomes reach training after the episode. The existing 43-input/four-action schema, reward weights, scenario geometry and retained-goal thresholds are unchanged. Engine, routing and optimizer changes mean these results cannot be attributed to backpropagation alone by comparing them with the older overnight scores.

Imitation uses an explicit Direct teacher: teacher-controlled native episodes in iteration one, then learner trajectories labelled by that teacher and aggregated over later iterations. The coordinated teacher is also supported. Eight iterations accumulated 15,288 unforced examples; first-iteration cross entropy fell from 1.0430 to 0.01633. This teacher deliberately teaches Direct outside forced withdrawal, so it establishes a competent initialization rather than evidence of adaptive tactical superiority. Hidden weights use Xavier initialization; a conditional-input learning regression guards against an inert zero-initialized hidden network.

PPO starts from the development-selected imitation policy and samples actions with a separate seeded RNG. Its analytic clipped policy loss, entropy, value loss, GAE and Adam run over native episodes. Forced steps remain in the critic/GAE timeline but never update actor parameters. Per-episode sampling seeds are assigned before stable-order parallel collection. Checkpoints preserve model, optimizers, RNG and imitation data; source/input guards refuse incompatible resume.

The two eight-iteration POCs completed 396 native episodes and 619,398 ticks including initial controls/evaluations. Training decisions use seeds 7 and 19; development uses 31 and 43. Imitation selected iteration one. PPO performed 1,432 actor Adam updates, but none improved development; its selected iteration zero is byte-identical to the imitation warmstart. These are short POCs. Lower supervised loss and actual PPO parameter changes do not establish stronger play. See the [runnable guide](../docs/GRADIENT-TRAINING.md).

## Matched evaluation

After development selection, each partition ran six scenario families and seeds 53, 67, 79, 97 against unchanged opponents. Both partitions compare the same selected model with six controls under the corrected kernel. All 336 comparison episodes have zero rejected engine orders.

| Policy | Assessment goals | Assessment losses | Transfer goals | Transfer losses |
| --- | ---: | ---: | ---: | ---: |
| Legacy | 9/24 | 46 | 12/24 | 62 |
| Coordinated | 20/24 | 34 | 19/24 | 21 |
| Direct | 20/24 | 24 | 19/24 | 25 |
| Screen | 12/24 | 26 | 15/24 | 29 |
| Pincer | 20/24 | 35 | 19/24 | 18 |
| Regroup | 12/24 | 14 | 11/24 | 21 |
| Learned | 20/24 | 24 | 19/24 | 25 |

Learned achieves 8/8 RAID and 8/8 DEFEND on both partitions. WITHDRAW is 4/8 assessment and 3/8 transfer, equal to Direct. The forced Withdraw mask exposes only Regroup, so changing actor weights cannot select a different withdrawal plan. Assessment `withdraw-double-pursuit` fails all four seeds; transfer `withdraw-southbound-column` fails all four and `withdraw-northeast-rally` fails seed 53. Preserve these failures and the existing survival/arrival gate. Qualifying meaningful withdrawal choices is the next prerequisite for training that behavior.

The formerly failing `raid-two-lane-breach`, seed 53, now succeeds with one friendly loss: [ordinary replay](../runs/bar-gradient-selected-raid/replay.html). Its browser-checked tick 195 shows Direct with raw logits. The [failed withdrawal replay](../runs/bar-gradient-failed-withdrawal/replay.html) remains available. Actor destruction confirmation is still a separate open task; referee mission outcomes and actor reports can disagree when legal confirmation is absent.

## Verification and artifacts

All 314 Rust workspace tests pass, including finite-difference gradients, conditional hidden learning, clipping/masks, controlled-side isolation, forced-step critic continuity, compact/full native parity, seeded sampling, source guards, exact split/resumed PPO and the retained ES resume test. Formatting and strict workspace Clippy pass. All 503 actual MiniBAR library tests pass; the isolated patch also passed nine focused release splash tests. The ordinary offline replay was checked in Chromium for tick 195, visible Direct/logits, no page errors and no network requests.

The [qualification receipt](qualification/2026-10-20-gradient-training.json) retains source fingerprints, configs, training histories, model SHA-256, evaluation aggregates, failures and DPS evidence. Portable inference data: [model](../models/platoon/bar-gradient-imitation-2026-10-20.json), [metadata](../models/platoon/bar-gradient-imitation-2026-10-20.metadata.json). Detailed local evidence is under `runs/bar-gradient-{imitation,ppo,assessment,transfer}`. The frozen overnight executable, inputs and rejected model were preserved.

Claude completed one independent review with no Medium or higher findings. The coordinator corrected development scenario flag contamination, rollout-score provenance, extreme-logit loss underflow and interrupted history recovery, with regressions. Lifecycle masks now match expired/lost-asset planner overrides as well. All campaigns, comparisons and ordinary replays were rerun under the final source identity; earlier pre-review runs are preserved under `runs/gradient-before-review`. Computing expert labels for ordinary typed decision records remains a documented cost-only optimization; teacher information never enters model inputs. No second external review is implied.
