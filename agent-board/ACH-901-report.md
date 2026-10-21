# ACH-901 report: why tempo learning produced no qualified faster-safe update, and the smallest next causal experiment

Status: DONE (read-only review). Owner: Claude sub-agent. No source, campaign input, policy, model, MiniBAR, Git, index (other than this task's own row), native run, assessment/transfer input, training, or cargo build was touched. Everything below is parsed from existing outputs in place; the tiny analysis scripts and their JSON outputs are in `runs/ach-901/` (161 KB, no replays copied). All numbers are reproducible with `python -I runs/ach-901/<script>.py`.

## Verdict

1. The failure is not "learning cannot find faster wins". On the cells it trains on, it did. Four archived actors (GAE 1088, 2560, 2912; reference 2144) are safe and faster than the initializer on all four *training* cells with unchanged casualties: the GAE trio is -9.9% on the favorable+moderate sum (4169 vs 4627; favorable 884/884 vs 1014/1014, moderate 1167/1234 vs 1276/1323, all at 1 loss, same as the initializer); reference 2144 is -7.3% (`runs/ach-901/training_cell_winners.json`). All four lose 3-4 units on the ringed-nest cells (budget 2; reference 2144 also fails both ringed goals) and so fail the ten-cell gate. The same positive-cell behaviour recurs at three separate iterations (GAE 1088, 2560, 2912 have identical positive-cell results but different ringed results), so ringed behaviour is a free-floating, un-anchored variable.
2. Ringed nest has never been a training scenario in any gradient campaign on the board. Every config I could find (`runs/ach-898/*/frozen/ppo.json`, `ach-904`, `ach-910`, `ach-926`, the older 6-8 scenario `ach-845/851/855/884` configs, `runs/ach-892..949/wt/examples`) lists `raid-ringed-nest` only under `development`. The v3 initializer (formation-v8 iteration 232, ACH-870) is itself a development-selected raw actor, so its ringed competence was *selected, not trained*, and nothing in the gradient sustains it. Development selection sees only ringed (+ invariant Defend/Withdraw); training sees only favorable+moderate. The two sets never intersect, which is the structural reason no archived actor is good on both.
3. Reward attribution makes timing nearly invisible to PPO, but this is secondary: casualty variance is 97.8-100.8% of within-case sampled-score covariance; the time bonus is 1.2-2.0% (favorable) and about 0% (moderate). A 100-tick change is 0.033 (favorable) / 0.025 (moderate) points; one loss is 2.4 / 2.0 points, a 72:1 / 79:1 price ratio. Standardization preserves timing exactly (affine map) but timing carries a median 0.15% of the standardized advantage energy in the 73.5% "loss-scale" iterations and 1e-8 in the 13.9% iterations with a failed episode; it carries about 93-99% only in the 12.6% "small-scale" iterations (`runs/ach-901/timing_retention.json`).
4. Executor geometry sets the time/casualty exchange rate on contested cells. Four independent routes land at about -210 to -330 ticks per +1 casualty on moderate/ringed-type cells (details in the table below). That bounds what plan timing alone can buy there, but it does not explain the observed failure, because the failing actors are *worse on both axes* on ringed (slower and costlier), i.e. off the frontier.
5. Plan masks are not the cause and not the lever: two mask-only probes (ACH-865 NoScreen, ACH-929/930 CurrentScreen) reshuffle which plan cycles. The third, ACH-871's assault-staging latch, was recommended but never run (grep: only ACH-871 report and the completed index mention it). I do not re-recommend it: it is a plan-mask probe and the user asked for more than that.
6. Recommended next experiment (config-only, zero source change): **ACH-901-E1, ringed-nest coverage arms**, two matched 2048-iteration arms (GAE and initial_reference, seed 67) identical to ACH-926/ACH-910 except that a byte-identical copy of the ringed-nest scenario is added as a third *training* case (seeds 7/19; dev and the ten ordinary gating cells unchanged). Details, numeric predictions, gates and invalidation are in section 6. If E1 fails, the next step is the one-factor temperature-sharpened exploration arm E2 (section 7).

## 1. What I read and which experiments I checked (so root can verify non-duplication)

Board: ACH-923 (three endpoints), 926 (+937 audit), 917, 924, 936, 947, 888/890, 891/893/896, 898/902, 886, 861/871/874/878 (earlier reports), 927, 929/930, 935/939/946, 865 and the completed index rows for 913-922, 934-945.
Source (working tree, HEAD `ef4f336` at review time; `gradient_training.rs`, `gradient.rs`, `reward.rs`, `platoon_policy.rs`, `platoon_plan.rs` are unmodified by the current Codex edits, `runtime.rs` and `combat_positioning.rs` are in motion so their line numbers are indicative):

- `crates/ach-train/src/gradient_training.rs`: config 64-100, validate_shape 138-215 (train/dev must be path-disjoint, 211-213), `generalized_advantages` 484-501, `apply_initial_reference_advantage` 1154-1168, selection `dev.score > best` 1238-1245, `collect_training_rollouts` 1327-1491 (sampling seed per job 1354-1370; advantage assignment 1465-1476), `actor_eligible` 1500-1503, `episode_ppo_samples` 1505-1536, `training_episode_diagnostics` 1590-1656, `train_ppo` 1750-1847 (standardization 1767-1778; actor gradient averaged over eligible examples in a 64-sample minibatch 1814-1817; reference zero-gradient skip 1822-1833).
- `crates/ach-train/src/gradient.rs`: `ppo_loss_and_gradient` 113-176, `Adam` 194-280.
- `crates/ach-train/src/reward.rs`: formula 11-23, `time_budget` 242-244, `score_components` 295-377 (time bonus 351, survival 355).
- `crates/ach-core/src/platoon_policy.rs`: `probabilities` 50-76, `sample_action` 78-98, `action_mask` 187-216 (60-tick dwell 208-214), `action_mask_with_raid_plan_mask` 222-238, `features` 240-370.
- `crates/ach-core/src/runtime.rs` Learned arm about 975-1040 (one mask for greedy/sampled/teacher/trace/PPO at about 993; sampling at about 1028-1035).
- `crates/ach-core/src/brains/platoon_plan.rs`: `MIN_PLAN_TICKS` 64, `STAGING_TIMEOUT_TICKS` 68, `URGENT_TICKS` 70, `advance` 1051-1080. `combat_positioning.rs` travel steer gate about 728, `superior` 208.

Experiments already done (not repeated, not re-proposed):

| Family | Done | Outcome |
| --- | --- | --- |
| Plan mask | ACH-865 NoScreen; ACH-929/930 CurrentScreen | NoScreen wins favorable but loses 4-5 units on ringed; CurrentScreen fails ringed43 (Pincer/Regroup 60-tick cycle, 0/6 main units fire) |
| Plan mask | ACH-871 assault-staging latch | recommended, never executed (still open; mask family, not proposed here) |
| Executor/motion | ACH-878/882 v1 transit (neg), 900/905 v3 (qualified), 909, 913/915/916/918/919/921/922 turn-check (rejected), 934/935/938/939/941/942/946 Screen-search coordinated/paced (casualty gate fails) | v3 is the baseline; no prototype shifts the frontier |
| Estimator/reward | ACH-849..858 success_time_v1; 888/890 positive warm-up (entropy 0.01); 891/893/896 frozen-reference advantage; 898/902 matched entropy-zero 512 GAE vs reference; 904/907 old 8192 pair; 910/923 reference 4096; 926/937 GAE 4096; 924/936 full 129-actor screens both arms; 947 seed 73 | no faster-safe in any; ACH-947 not duplicated |
| Training set | **none** includes ringed nest in training | new in E1 |

## 2. Measurements (with data pointers)

All sampled-training numbers come from `runs/ach-910/training/training.jsonl` (initial_reference, seed 67, 4096 its, 16,384 training episodes) and `runs/ach-926/training/training.jsonl` (GAE, same seed/config), parsed by `analyze.py`, `share_corr.py`, `switch_terciles.py`, `score_trend.py`. Greedy archived-actor numbers come from `runs/ach-924/result.json` and `runs/ach-936/result.json` (`frontier.py`, `training_cell_winners.py`, `dev_vs_external.py`). Greedy initializer reference scores/ticks: `runs/ach-910/training/checkpoint.json` `initial_reference.rows`: favorable 1029.8264/1015 (both seeds identical), moderate 1030.386/1279 and 1030.394/1327.

**M1. Training cells were improved at unchanged casualty cost, rarely.** `training_cell_winners.json`: GAE 3 of 128 actors and reference 1 of 128 are safe on all four positive cells and faster (above). Per cell, within both budgets and strictly faster than the initializer (`frontier.json`): favorable7/19 GAE 122/121 of 128 (884 vs 1014, -12.8%), reference 32/29 (best 766-883); moderate7/19 GAE 3/7, reference 4/4; ringed31/43 GAE 0/0, reference 6/2. Actors that are faster-safe in k of 6 Raid cells: reference k=0..3 = 82/18/25/3, GAE k=0..4 = 6/1/114/4/3 (the three k=4 actors are the winners above). Never k>4, never 6. Per-cell best fast-safe times across both arms sum to 5992 (-15.3% vs 7077) from six different actors, an upper bound on the prize, not an achievable claim.

**M2. The untrained cell is where every faster actor breaks.** Mean greedy ringed losses of archived actors by 512-iteration window: reference 3.0-4.2, GAE 3.6-4.1, vs initializer 2 and gating budget min(2,3)=2 (`frontier.json greedy_windows`). Mean positive-cell losses recover toward the initializer in the reference arm (moderate 1.69 -> 1.12, favorable ~1.1) while ringed does not. GAE favorable is exactly 1.00 loss in every window from iteration 544 on while moderate sits at 2.2-2.5 and ringed at 3.6-4.1.

**M3. Development selection is informative about exactly one cell family.** Joining each row's `development_score` to the archive screens at k=32..4096: reference arm AUC for "ringed safe" 1.00 (13 vs 115 actors; mean dev 1020.57 vs 849.58), for "positive cells safe" 0.52 (30 vs 98; 868.2 vs 866.6) (`dev_vs_external.json`). GAE has no ringed-safe actor, dev AUC undefined; its best dev point (1019.16 at 160) is unsafe on all three groups. The top six archived dev scores in the reference arm are all ringed-safe and positive-unsafe. Incumbent changes: reference [39, 646, 725, 757, 889, 1026]; GAE [136] only. So selection is blind to training cells by construction, but the full 129-actor screens show even oracle selection would find nothing; selection is an amplifier, not the root cause.

**M4. The greedy policy is on a cliff landscape.** Development score flips between about 1019-1020 and 680.86 (both ringed seeds fail) in 1274 of 4095 consecutive-iteration transitions in the reference arm (31%; first flip at iteration 10) and 512 (12.5%) in GAE (first at 7); ACH-947 seed 73: 63/511 and 30/511. Rows with dev < 900: reference 2071 of 4096 (51%; 61% in seed 73 first 512), GAE 858 (21%). The sampled-policy movement per iteration is small (median `approx_kl` 0.0024, median clip fraction 0.75%, reference arm) yet greedy outcomes jump, so the sampled objective being optimised and the argmax policy being evaluated are poorly coupled.

**M5. Sampled behaviour is far from the greedy initializer.** Greedy formation232 on favorable7 (ACH-905 full capture `decisions.jsonl`): Direct@0, Screen@60, Direct@120, Commit@143, then Direct to the end = 2 plan switches. Sampled reference-arm episodes: plan switches median 20, minimum 9 over 16,384 episodes (0 episodes with fewer), mean unforced entropy 0.87 at the start and 0.41-0.51 at 4096; sampled fail rate 2.0-6.1% per case over the run (4.9% in the first 512 iterations); sampled favorable first-success tick 1192 -> 1099 vs greedy 1014; sampled score is -26 to -50 points below the greedy reference on average, almost entirely failure outliers (`score_trend.json`). GAE sampled behaviour collapses to Direct: share 0.85 (its 1-512) -> 0.98-0.99, entropy 0.31 -> 0.02-0.15 by iteration ~600; 22% of all GAE training episodes (39% of favorable) have zero plan switches, favorable window means 900-948 ticks (`analysis.json sampled_windows`, `switch_terciles.json`).

**M6. Switches control time; casualties control reward.** Within-case correlation of sampled success tick with plan switches is 0.90-0.95 (reference) and 0.66-0.83 (GAE); success tick versus episode score is only -0.27 to +0.15 (reference) and -0.50 to +0.02 (GAE), because score is 97.8-100.8% casualty covariance and casualties are weakly related to switches on favorable (|r| <= 0.27 reference, up to 0.40 GAE) (`analysis.json within_case`, `share_corr.json`). On moderate, Direct share correlates +0.21 to +0.35 with losses and Screen share -0.22 to -0.44, so Screen is genuinely protective in contested contexts; on favorable Direct is free speed (tick vs Direct share -0.21 to -0.71, loss vs Direct -0.27 to +0.06).

**M7. The critic adds no within-batch information, but nothing indicates a defect.** GAE raw actor advantage: median sd 1.2e-3, median mean -8e-5 (centered). Critic pre-update MSE exceeds the batch return variance in 73% of GAE iterations (median MSE/variance 2.2; 10th/90th percentile 0.53/99.9), so `V(s_t)` carries error as large as the casualty-driven return spread; in the reference arm the critic is not used for actor advantages (MSE/variance median 265). The only identifiable signal in a four-episode batch is the casualty count of each episode, which any baseline leaves. This agrees with ACH-891/893/896/708: I found no sign of broken GAE, backprop, masking or sampling mismatch (I did not re-derive the finite-difference audit).

**M8. Exchange-rate cluster on contested cells.** Moderate, raw actors: reference 448 mod19/7 990/982 at 2 losses vs 1323/1276 at 1 (-333/-294 ticks, +1 loss); GAE 160 same 990/982 at 2 losses (`frontier.json fastest_complete_raid_actors`). Real C1 ringed43: Coordinated -290 ticks (1508 -> 1218) and Paced -214 (1294), each +1 loss (ACH-946). Ringed archived actors are *not* on this line: reference 448 ring 1348/1181 at 4 losses (slower and +2), GAE raw 160 ring 971/966 at 4 losses (faster, +2).

## 3. Attribution of the observed failures

| Observed failure | Category | Measured | Hypothesis (not shown) |
| --- | --- | --- | --- |
| Faster actors lose 3-5 units on ringed nest in both arms (M1, M2) | (e) selection/coverage mismatch | Ringed never in training; dev sees only ringed; four trained-cell winners all fail only ringed | The initializer's ringed competence is selected, so unanchored gradient noise erodes it; E1 tests this directly |
| Dev score does not identify positive-cell safety (AUC 0.52) | (e) | M3 | none needed |
| Reference arm still cycles 16-24 switches/episode and holds entropy 0.4-0.9 for 4096 its; GAE collapses to Direct by iteration ~600 (M5) | (a) learned plan timing | switches explain 90% of tick variance (M6) | collapse is early commitment on the favorable gradient, reinforced by lack of any penalising context (ringed) in training; the reference arm's per-case offset (mean z fav +0.33/+0.37, mod -0.15/-0.21) pushes down all sampled actions in moderate and delays convergence |
| Timing improvement is a by-product, not a target | (c) reward attribution | 1.2-2.0% of covariance (fav), ~0% (mod); timing carries 0.15% of standardized energy in 73.5% of iterations | A lexicographic casualty-then-time objective would raise this; that is a reward change and is not proposed first |
| Greedy outcome cliffs (M4), 60-tick Screen/Pincer cycle in sampled play | (a)/(b) | cliff rate, M5 | tiny argmax margins at free decisions plus T=1 sampling of a near-flat softmax; E2 tests it |
| Faster options on contested cells cost about 1 casualty per 210-330 ticks (M8) | (b) executor geometry | four routes, ACH-939 vanguard-before-support chain, ACH-946 | the frontier is executor-set; learning cannot move it, only choose a point on it. Needs ACH-949..957-style executor work |
| Mask-only probes do not help | (d) action masking | ACH-865/930; training uses one shared mask (`runtime.rs` about 993), so the mask is not a training bug | Regroup is never sampled (share 0.00), so effective action space is 3; the 60-tick dwell forces about 80-85% of decisions (iteration-101 sample: 198, 184, 235, 228 forced of 233, 231, 295, 285) |

Boundary of what is shown: M1-M3 are exact over the 129-actor archives and the 4096-iteration histories; M4-M6 are sampled-rollout diagnostics (T=1), so they describe training episodes, not greedy play; M8 mixes learned and executor routes and is a four-point cluster.

## 4. Do reference advantages and batch normalization retain the timing differences?

Checked by reproducing `train_ppo`'s standardization (`gradient_training.rs:1767-1778`, weights = unforced counts) from the logged per-episode `reference_score_delta` and `unforced_count`: for the first 2000 iterations my mean, stddev and count match the logged `raw_actor_advantage` in every row (max error < 1e-7). Results for the reference arm over all 4096 iterations (`standardization`, `timing_retention.json`):

- Order and ratios are preserved: the map is affine, the f64 subtraction happens before the f32 cast (ACH-893/896 verified), and the only erasure case (all four deltas equal) hits the zero-gradient skip. So nothing is *lost* by normalization.
- What is lost is *scale*. Splitting each episode's delta into timing (time bonus minus the reference time bonus) and the rest, the timing share of standardized advantage energy is: 569 iterations (13.9%) with a failed episode: median 1.3e-8; 3010 (73.5%) with a >=1-point delta (about half a casualty) and no failure: median 0.15%, never above 25%; 517 (12.6%) "small-scale" iterations: median 93%, and `z` correlates +0.70 with -(success tick - case mean) and +0.65 with -switches there. Over all iterations timing exceeds 25% of the energy in only 12.6%.
- One of four episodes holds more than 60% of the `w*z^2` mass in 2315 of 4096 iterations (56.5%), because per-iteration batches are four episodes with episode-constant advantages.
- Mean-centering is not neutral: mean `z` by case is +0.33 (fav7), +0.37 (fav19), -0.15 (mod7), -0.21 (mod19), because sampled moderate episodes lose about 0.5 more casualties than the greedy reference. This is a systematic push-down of all sampled actions in moderate states (an entropy-raising bias) that is not an action-quality signal. Per ACH-891 this also means uniform deltas standardize to zero.
- Each 64-sample minibatch contains about 11 actor-eligible samples (927 samples and 161 eligible per iteration on average); Adam (`gradient.rs:215-279`) is scale-invariant, so the update size does not shrink when the signal does.

Conclusion: the advantages and normalization are correct and retain timing in the strict sense; they simply make timing the deciding term in about one update in eight. For GAE the same casualty dominance holds (cov share 97.8-100.1% casualties, `analysis.json`), with a critic that adds no within-batch information (M7).

## 5. What I would not do next

- More iterations, more seeds or longer training on the same setup: ACH-910/926 (4096), 904/907 (8192), 947 (seed 73) already show the same pattern, and M1 shows why.
- Reward rescaling of the time term as the first move: with casualties at 72:1, a rescale that makes timing visible also buys faster-costlier trades unless the casualty term is made lexicographic, and that changes the objective.
- Another Raid plan mask or search/pacing prototype: the mask family is 0 for 2 on ringed, and the four rejected executor prototypes (913, 919, 934, 941) each failed a casualty or time gate.

## 6. Proposed smallest causal experiment: ACH-901-E1, ringed-nest coverage

**Hypothesis.** The missing ingredient is gradient exposure to the one context where the faster behaviour is lossy and where the initializer's competence was only selected. With ringed nest in the training distribution, the same optimizer and reward will keep ringed losses at the initializer's level while retaining trained-cell speed, yielding at least one archived actor that passes all ten ordinary cells with a lower six-Raid first-success sum.

**Change (config only, no source, no rebuild).** For each arm, a new frozen bundle identical to ACH-910/ACH-926 (`runs/ach-910/frozen/ppo.json` and `runs/ach-926/frozen/ppo.json`) except:

- `train`: append `train/02-raid-ringed-nest.json`, a byte-identical copy of `development/01-raid-ringed-nest.json` at a different path. The path-disjointness check at `gradient_training.rs:211-213` compares normalized paths, so a copy passes; this is a deliberate, receipt-recorded exception (assert SHA equality), not a bypass of any seed rule: training seeds stay 7/19 and development seeds stay 31/43.
- `iterations`: 2048 (the matched control actors 32..2048 are already archived and fully screened by ACH-924/ACH-936).
- Nothing else: seed 67, hidden 8, epochs 4, batch 64, learning rates 3e-4/1e-3, gamma = lambda = 1, entropy 0, clip 0.2, teacher direct, `initial_policy` `a4069e0c...`, reward `success_time_v1`, diagnostics on, archive interval 32, development list and seeds unchanged. Arm A = omitted (GAE) baseline; Arm B = `actor_advantage_baseline: initial_reference` (six frozen-reference episodes instead of four, auto-counted by the trainer).
- Frozen executables unchanged: trainer `32299108d801d8dcfb817d977ba387e25385c7c3ff57bac99fa09eca7203cb57`, runner `62b8fd167baa2b2a040913928eeba98d8cb31875656cac5c8178cd30082dc7fa`, source archive `4793c546a326b3245964094a82769f24846207c3bab79a9091105306afa70b12`, native MiniBAR `6425aad742f1fb46`. The new input fingerprint will differ (train list); record it.

**Matched baselines.** Arm A vs ACH-926/936 actors 32..2048; Arm B vs ACH-910/924 actors 32..2048. Same cases, seeds, initializer, trainer, runner, and gates. One uncontrolled difference: six training episodes per iteration instead of four (intrinsic to adding a case; I record it rather than hide it). A seed-73 replication, using the ACH-947 recipe, is required before any nomination.

**Pre-registered predictions (falsifiable).**

- P1 (mechanism, readable from training logs before any qualification): sampled ringed episodes in the new arms show losses falling toward the greedy ringed reference (2) over the first 512 iterations, and favorable sampled behaviour is not worse than control (reference arm fail rate <= 3%, GAE <= 1%).
- P2 (the key discriminator): mean greedy ringed losses of archived actors at iterations 512..2048 are <= 2.5 in at least one arm (controls: GAE 3.9-4.1, reference 3.0-4.2).
- P3 (headline): at least one of the 64 archived actors per arm passes every safety cell (both loss budgets, goal and actor completion, zero rejects/disagreements) with a six-Raid first-success sum below 7077; I expect 6600-6900 if trained-cell speed survives. My estimate of success is about one in three; P2 is likelier than P3.

**Validation.**

1. Receipts before launch: bundle/input byte parity (only the one added file), ringed copy SHA equal to the development scenario, ppo.json diff = {train list, iterations}, trainer/runner/archive/initializer SHAs above, a one-iteration smoke per arm with an observed process exit code 0 (use the ACH-937 owned-Popen supervisor so exits are real, as ACH-947 did).
2. Training: at most 2 workers, >=1 GiB free guard on D: (now 1.9 GB), no replays kept. Expected cost per arm: about 24.6k native episodes (12.3k training + 12.3k development), about 20-30 minutes at the ACH-947 throughput of about 22 episodes/s, 15 MB.
3. Qualification: the ACH-936 `screen.py` logic on the new archives (64 actors x 10 ordinary cells, exact reuse by actor-content SHA, two workers, about 640 new compact episodes per arm, about 14 MB), safety = every requested goal + actor/referee completion, zero native rejects/disagreements, losses <= min(initializer, C1 Off) per cell; faster-safe = safe AND six-Raid first-success sum < 7077 (whole-episode ticks reported separately). Selected actors get the four report-only hard controls.
4. Coordinated shooting: any actor that passes goes to a separately authorised full capture with ACH-930's checks (all six main units launch, all-friendly pair gaps no worse than the initializer, no harmful repeated reversal). Compact screens carry no firing counters, so they cannot establish this.
5. Hygiene: unchanged scoring, selection and gates; ringed is now a training case, so results are in-sample regression like favorable/moderate (not transfer); no transfer/assessment inputs read; claims limited to development fixtures.

**Invalidation and decision table.**

| Outcome | Interpretation | Next |
| --- | --- | --- |
| Receipt mismatch, nonzero smoke exit, any native reject, trainer diverges, or ringed copy hash differs | experiment invalid | fix and rerun, do not read outcomes |
| P2 fails (ringed losses still >= 3.5 in both arms despite training on it) | coverage is not the bottleneck; optimisation/credit or an executor-set frontier on ringed | run E2 (below); read ringed sampled tick/loss vs the ring executor frontier first |
| P2 holds, trained-cell faster-safe actors vanish (0 of 64 positive-faster-safe) | interference: one 388-parameter policy cannot hold both | E2, then per-context capacity analysis |
| P2 holds, trained-cell speed holds, but the six-Raid sum >= 7077 because ringed retention costs time | frontier on ringed (Screen hold) is the limit; plan timing cannot be faster at equal casualties there | stop training experiments; executor work (ACH-949..957 line) |
| P3 holds on seed 67 | candidate | seed-73 replication, then full capture, then root review; no promotion implied |

## 7. Follow-up if E1 fails: E2, one-factor sparse-deviation exploration

Not proposed first because M1 shows credit already works well enough on trained cells. If P2 fails, M5 and M4 become the leading explanation: T=1 sampling of a near-flat softmax gives at least 9 (median 20) deviations from a 2-switch greedy path, so the paired reference delta cannot be attributed, and the greedy argmax sits on cliffs. E2 adds `sampling_temperature` (omitted = 1.0, skip-serialised like `actor_advantage_baseline`) to `GradientTrainingConfig` in `gradient_training.rs` only: (i) `collect_training_rollouts` hands the rollout a copy of the actor with the final-layer weights and biases multiplied by 1/T (runtime computes log-probabilities from that tempered model, so no `ach-core` change); (ii) `train_ppo` and `ppo_diagnostics_after_update` evaluate the same scaled copy and multiply the final-layer gradient entries by 1/T; greedy dev and archived actors are untouched (argmax is invariant). Tests (new `crates/ach-train/tests/sampling_temperature.rs`): omitted-equals-explicit-1.0 byte-identical checkpoints, scaled logits = logits/T, finite-difference check of the T=0.25 PPO gradient, validation bounds, and first-16-row parity against ACH-947 with the new binary and T omitted. Predictions: median plan switches <= 6 and sampled fail rate <= 1% in the first 64 iterations (ACH-947 seed 73: 20, 5.1%), dev cliffs <= 16 of 511 (ACH-947: 63 reference, 30 GAE). Hazard to pre-declare: with sparse deviations most deltas are exactly zero and mean-centering would give those episodes positive advantage (reinforcing greedy), so log per-episode `z` and add the scale-only variant as E2b only if that appears.

## 8. Limits

- Four training cells and effectively three distinct reference trajectories (favorable seeds 7/19 are identical); one 4096-iteration seed per arm plus one 512-iteration replication. M1's winners are rare (1-3 of 128) and may be partly luck of a drifting trajectory.
- Everything here is development/regression data; repeated use makes it optimistic. No transfer or assessment data was read.
- M8's cluster is four points from different mechanisms; the ringed archive actors do not follow it.
- The claim that the initializer's ringed competence is "selected" rests on ACH-870's description and the configs' scenario lists; I did not reconstruct the formation-v8 campaign's selection history.
- The per-case `z` bias and the cliff mechanism are hypotheses (E1/E2 would show them), not measurements.

## 9. ACH-886 handoff

I hold no ACH-886 source or diff. Main is root-owned at `619163c` plus Codex's in-progress edits; my earlier outputs on that thread are `ACH-874-report.md` and `ACH-878-report.md`, both already integrated through ACH-900/905. Nothing outstanding to return.

## Artifacts (`runs/ach-901/`)

`analyze.py`/`analysis.json` (sampled windows, within-case variance decomposition, standardization, logged PPO stats, dev trajectory), `frontier.py`/`frontier.json` (per-cell and cross-cell faster-safe structure, greedy windows), `training_cell_winners.py`/`.json`, `dev_vs_external.py`/`.json`, `share_corr.py`/`.json`, `switch_terciles.py`/`.json`, `score_trend.py`/`.json`, `timing_retention.py`/`.json`, `seed73_baseline.py`/`.json`.
