# ACH-982 report: what stops long training from being useful, and the next causal experiment

Status: DONE (read-only analysis, Claude sub-agent). No build, launch, native run, source edit, Git write, or change to any frozen run/input/binary. No transfer/assessment data was read. Everything below is parsed in place from ACH-966 and ACH-978 outputs; the tiny scripts and JSON outputs are in `runs/ach-982/` (524 KB, no replays copied; run with `python -I runs/ach-982/<script>.py`). Pointers use `runs/ach-978/training/<job>/training.jsonl` (row i = iteration i), `runs/ach-978/qualification/results.json` (`actors[k].cells[j]`, fields `summary.outcomes[0].losses`, `objective_success_ticks[0]`) and `runs/ach-966/qualification/result.json`. Jobs: T1-gae, T025-gae, T1-initial_reference (T1-ref), T025-initial_reference (T025-ref). I do not duplicate root's math helper (lr/temperature coupling, KL/clip theory); I use only the observed magnitudes.

## Verdict

1. The ACH-978 greedy picture is **one global time-for-casualties axis, not independent per-scenario learning**. Of the 12 changed actors (raw 32/64 + selected, 4 jobs), 11 lose at least one extra unit in moderate on some seed (the cap is the initializer's 1), 7 improve ringed on some seed, and the **only** one that keeps moderate clean (T025-ref raw64: fav 1/1429,1/1393; mod 1/1607,1/1608; ring 2/1491,1/1470; sum 8998 vs 7077) pays +397/+308/+256 ticks in fav/mod/ring. ACH-966's 64 reference-arm actors say the same over 2048 updates: of the 8 actors with better ringed losses, 3 (iterations 1792/1856/1920) keep moderate clean only by being 786/680/755 ticks slower in fav/mod/ring, and 5 lose 1.0-1.5 extra units in moderate (two of them also 338-466 ticks slower in fav); none is faster or equal in time and clean in both (`runs/ach-982/long966.py`).
2. **The reward the optimizer sees is casualty-led and time-blind, but that is by design** (`reward.rs`: one loss = 12/N = 2.0 points, max time bonus B = 3/N = 0.5). What fails is that the sampled gradient has a strong, visible casualty channel in ringed (corr of Screen share with ringed loss/delta = -0.65/+0.65 in T025-ref) and none for the cost it imposes elsewhere: in favorable, Screen share has corr +0.05 with losses but +0.78 with success ticks (T025-ref). Nothing pushes back, so Direct erodes in favorable too (sampled Direct share 0.96 -> 0.43, T025-ref updates 1-8 vs 57-64), lagging ring (0.82 -> 0.43 by 33-40) by roughly 16-24 updates and moderate (0.86 -> 0.67 by 33-40) by about 8-16.
3. **Sampled improvement exists in exactly one place and costs the others.** OLS slope over the run (qualified episodes): T025-ref ringed losses -1.69 +-0.31 (z -5.5) while favorable ticks +214 +-33 (z +6.4), fav losses +0.28 (z 1.8), mod losses +0.54 (z 2.3). T1-ref moves nothing on ringed (+0.38 +-0.38) but fav +0.49 (z 2.9) and mod +0.64 (z 3.0) get worse: pure drift. GAE shows no significant loss gain except T025-gae ringed (-0.69, z -2.2); T1-gae ringed ticks fall -181 +-78 (z -2.3) with losses flat.
4. **The greedy actor is churning, and cooling did not calm it.** Development outcome (score, ticks) changes between consecutive updates in 35/63 (T1-gae), 40/63 (T025-gae), 62/63 (T1-ref), 60/63 (T025-ref) updates. Six consecutive greedy ringed failures (updates 48-53, dev score 682-686, both seeds) in T025-ref coexist with 14 sampled translated-ringed episodes in 48-54 that had zero qualified failures and 2.0 mean losses (translated fixture and different seeds, so this is mapping evidence with a confound, not proof).
5. **Update direction is mostly noise outside the final layer.** Cosine between the first-half and second-half base-parameter displacement is -0.26 (T1-gae), -0.17 (T025-gae), -0.21 (T1-ref), +0.39 (T025-ref); final-layer displacements agree across independent jobs in five of six pairs (cos 0.41-0.81, e.g. T1-ref vs T025-ref 0.73; the sixth, T1-gae vs T025-gae, is 0.13) while hidden-layer displacements mostly do not (-0.00 to 0.54). GAE advantage sd is 22-32x the return sd (critic error dominates). In the reference arms the effective number of independent episodes per update is 2.0 (T1) / 2.8 (T025) of 6.
6. **The E2 sparse-deviation story is only partly true.** T=0.25 cut qualified failures 85% in the reference arm (41 -> 6 of 384) and 36% in GAE (11 -> 7), but sampled episodes still have a mean of 5.9 (ref) / 6.9 (GAE) deviations from the traced argmax (4.8% / 6.9% of unforced decisions), switches are about 1.7-1.8 x deviations, and only 6.8% / 4.9% of episodes have <= 2 deviations. The ACH-901 mean-centering hazard did **not** appear: exact-zero reference deltas are 2 of 384 episodes (212 of 46,923 eligible samples, 0.45%, made positive). Not a defect here. ACH-901 E2's 512-update dev-cliff prediction (<= 16/511) is still untested; 64 updates cannot test it.
7. **Recommended ONE experiment (section 4):** single-context isolation at T=0.25 reference (RING-ONLY and FAV-ONLY, 3 optimization seeds each) against a replicated FULL control. It is config-only on the ACH-978 frozen binaries, costs about 8 one-minute training jobs plus compact qualification, and separates "credit does not exist", "credit exists but leaks across contexts", and "n=1 noise" with explicit thresholds.
8. **LR compensation (raising lr by about 1/T) is not sufficient and, without a diagnostic, is another blind sweep** (section 5): the T=0.25 runs did not shrink the base-space step, the sampled KL did not rise, and the greedy actor already changes outcome nearly every update.

## 1. Greedy per-cell results (measured)

Initializer (raw 0, identical in all four jobs, `qualification/results.json`): fav7/19 1 loss/1014; mod7 1/1276, mod19 1/1323; ring31 2/1229, ring43 2/1221; Defend and Withdraw constant (0 losses; 1800, 827). Caps: ringed initializer 2 / C1 3, fav and mod 1/1, Defend/Withdraw 0. Cell = losses/first-success tick; `*` = a loss cap fails. All 4 Defend/Withdraw cells stay 0 loss, 1800/827 in every actor. T1 rows were rechecked against ACH-966 raw 32/64 at the six Raid cells and are identical (`runs/ach-982/long966.py` tail, true for gae and initial_reference at 32 and 64).

| Actor | fav7 | fav19 | mod7 | mod19 | ring31 | ring43 | six-Raid sum |
| --- | --- | --- | --- | --- | --- | --- | ---: |
| T1-gae raw32 | 1/884 | 1/884 | 3/1367* | 2/1112* | 4/1499* | 4/1514* | 7260 |
| T1-gae raw64 | 1/1014 | 1/1014 | 3/1264* | 4/1330* | 4/1602* | 4/1563* | 7787 |
| T1-gae sel (it 2) | 1/1014 | 1/1014 | 2/1257* | 1/1345 | 2/1167 | 1/1167 | 6964 |
| T025-gae raw32 | 1/965 | 2/1122* | 3/1367* | 2/1356* | 1/1283 | 3/1505* | 7598 |
| T025-gae raw64 | 1/1429 | 1/1393 | 2/1439* | 2/1439* | 2/1307 | 2/1302 | 8309 |
| T025-gae sel (it 52) | 1/1014 | 1/1014 | 3/1264* | 4/1330* | 1/1259 | 1/1214 | 7095 |
| T1-ref raw32 | 1/1493 | 1/1467 | 2/1801* | 2/1799* | 2/1702 | 1/1397 | 9659 |
| T1-ref raw64 | 1/1428 | 2/1194* | 2/1439* | 2/1439* | 2/1307 | 2/1302 | 8109 |
| T1-ref sel (it 62) | 2/1083* | 2/996* | 2/1280* | 2/1289* | 1/1259 | 1/1214 | 7121 |
| T025-ref raw32 | 1/1014 | 1/1014 | 2/1248* | 2/1526* | 4/1852* | 4/1852* | 8506 |
| **T025-ref raw64** | 1/1429 | 1/1393 | 1/1607 | 1/1608 | 2/1491 | 1/1470 | 8998 (safe) |
| T025-ref sel (it 26) | 1/1014 | 1/1014 | 3/1366* | 4/1426* | 1/1257 | 1/1257 | 7334 |

Pointer: `runs/ach-982/greedy_cells.json` (all 16 actors x 10 cells with losses, ticks, issued actions, gates, metrics SHA). Observations (all measured):

- Context outcomes are discrete modes reached by different jobs: fav (1/1429,1/1393) in two jobs; mod (2/1439,2/1439) and ring (2/1307,2/1302) in T1-ref raw64 and T025-gae raw64; mod (3/1264,4/1330) in T1-gae raw64 and T025-gae sel. Fav equals the initializer in 5 of 12 changed actors; mod and ring are never identical to the initializer (`axis.py`, inline counts).
- Across the 12 changed actors, fav and mod tick shifts co-move (Pearson +0.86, Spearman +0.79, n = 12) while ring is independent of both (+0.02, +0.25); n = 12 from four dependent trajectories, descriptive only.
- Opposite signs in the same actor are common: T1-gae raw32 is 130 ticks faster in fav at equal losses but +1.5 mod and +2.0 ring losses; T025-gae raw32 improves ring31 (1 loss) but ring43 loses 3 and fav19 loses 2. Two seeds of the same scenario disagree in the same actor, which is the cliff behaviour of ACH-901 M4.

## 2. What the sampled policy is rewarded for versus what greedy does (measured)

All from `training.jsonl` `diagnostics.training_episodes[*]` (fields `losses`, `ticks`, `plan_switch_count`, `unforced_action_counts`, `reference_score_delta`, `reference_actor_advantage`, `unforced_count`), `sampling_temperature.{greedy_deviations,unforced_decisions,actor_advantage,reference_delta}` and `development_score/ticks`. Replicating `train_ppo` standardization (weights = unforced counts) reproduces the logged `raw_actor_advantage` mean/stddev/count to 2.4e-8 in both reference jobs (`credit.py`).

**2a. The gradient only sees deviations.** At T=0.25 a sampled episode has about 100-122 unforced decisions of which 5.9 (ref) / 6.9 (GAE) are not the traced argmax (4.8% / 6.9%); mean per case (T025-ref): fav 4.3, mod 7.6, ring 5.7, minimum 1 / 2 / 3 per episode. Within a case, deviation count explains little of the reward difference: Pearson with `reference_score_delta` -0.20 (fav), 0.00 (mod), -0.13 (ring); Spearman -0.32, -0.07, -0.32 (n = 128 each). In favorable the extra-loss rate is large and mostly unattributed: 51 of 128 sampled fav episodes lose 2 units against the greedy 1 (T025-ref), and no sampled fav episode ever has 0 losses (0/256 across both reference jobs), so every fav z contrast is "1 versus 2 casualties".

**2b. Credit exists on a macro axis, per context, with opposite value.** Within-case correlation of Screen share with losses / success ticks (qualified-success episodes; `share_credit.py`):

| Job | fav: losses / ticks | mod: losses / ticks | ring (translated): losses / ticks |
| --- | --- | --- | --- |
| T1-gae | -0.14 / +0.40 | -0.35 / +0.43 | -0.41 / -0.21 |
| T025-gae | +0.04 / +0.20 | -0.40 / +0.32 | -0.48 / -0.37 |
| T1-ref | -0.09 / +0.37 | -0.36 / +0.38 | -0.30 / -0.04 |
| T025-ref | +0.05 / **+0.78** | -0.19 / +0.39 | **-0.65** / -0.09 |

Screen reduces casualties in ring and (weakly) mod and costs time in fav and mod; in fav it buys nothing. This is the same finding as ACH-901 M6 now replicated in four fresh jobs.

**2c. The advantage pools contexts and is dominated by one or two episodes.** T025-ref: ring carries 48% of `w z^2` energy (mod 27%, fav 25%) and is the top-energy episode in 35 of 64 updates; one episode holds > 60% in 19/64 updates (T1-ref: 36/64), median participation ratio 2.78 of 6 (T1-ref 1.99). Per-case weighted mean z: fav -0.06, mod -0.31, ring +0.34 (T025-ref); +0.14, +0.20, -0.28 (T1-ref, where failures carry 40% of energy; T025-ref 7%). Raw-negative samples made positive by centering: 11,402 raw-positive vs 23,420 standardized-positive of 46,923 (T025-ref), i.e. about 25% of samples (12,018 including the 212 exact zeros) are not better than the greedy reference yet are reinforced. That is a standard consequence of a batch baseline, not by itself a defect; it matters only because the batch mixes contexts whose z means differ in sign.

**2d. Sampled shares, in the same job, move ahead of the greedy outcome (T025-ref, updates 1-8 / 17-24 / 33-40 / 49-56 / 57-64):** Direct share fav 0.96 / 0.92 / 0.92 / 0.65 / 0.43; mod 0.86 / 0.71 / 0.67 / 0.45 / 0.45; ring 0.82 / 0.62 / 0.43 / 0.36 / 0.42 (`shares.py`). Implied mean base Direct-Screen gap T x ln(pD/pS): fav +0.81 -> -0.05, mod +0.45 -> -0.01, ring +0.39 -> -0.06. This is a state-averaged inference (hypothesis-grade for individual margins), but a mean margin near zero is consistent with the observed greedy cliffs. In T025-gae the average fav gap stays positive (0.77 -> 0.32) while greedy fav at raw64 is still +397 ticks, so the mean share under-states per-state flips.

**2e. Mapping sampled movement to greedy outcomes (T025-ref, the one arm with a real sampled gain):**

| Context | Sampled first 16 -> last 16 updates | Greedy raw32 | Greedy raw64 | Sign agrees? |
| --- | --- | --- | --- | --- |
| ring | losses 3.78 -> 2.56 (greedy translated ref 3) | 4/4 (1852) | 2/1 (1491/1470) | at 64 yes; at 32 no |
| fav | ticks 1024 -> 1196, losses 1.31 -> 1.53 | 1/1014 (unchanged) | 1/1429,1393 | direction yes, size 2.3x |
| mod | losses 1.69 -> 2.03, ticks 1473 -> 1478 | 2 losses | 1/1607,1608 | loss: no; time: greedy only |

So the sampled-to-greedy map is sign-consistent at one checkpoint for two of three contexts and inconsistent at raw32 (greedy worse than sampled on every contested context). Sampled ring success in 48-54 coexists with greedy ring failure (above). Confounds: translated ring versus original ring, seeds 7/19 versus 31/43.

**2f. Mean-centering zeros.** T025-ref `sampling_temperature.actor_advantage` totals: raw_zero 212 (2 episodes with exactly zero delta in 2 iterations), zero_raw_made_positive 212, made_negative 0; T025-gae raw_zero 0. Negligible; I do not recommend E2b.

## 3. Update magnitudes (inputs to the LR question)

`movement.py` (archives iteration 0/32/64; `actor_optimizer.step` in `checkpoint.json`), `ppo_stats.py`:

| Job | Adam steps | base L2 displacement (total / final / hidden), ||theta0|| = 7.06 | max abs param change | cos(half1, half2) final / hidden | median approx_kl | median clip frac | adv sd / return sd (median) |
| --- | ---: | --- | ---: | --- | ---: | ---: | ---: |
| T1-gae | 5585 | 0.63 / 0.35 / 0.52 | 0.154 | -0.03 / -0.34 | 0.00195 | 0.0186 | 0.0646/0.0020 = 32 |
| T025-gae | 5379 | 0.56 / 0.17 / 0.53 | 0.103 | -0.13 / -0.17 | 0.00150 | 0.0239 | 0.0416/0.0019 = 22 |
| T1-ref | 6325 | 0.55 / 0.25 / 0.49 | 0.085 | -0.29 / -0.19 | 0.00325 | 0.0283 | 0.38/0.38 = 1.0 |
| T025-ref | 5415 | 0.81 / 0.34 / 0.73 | 0.133 | +0.29 / +0.46 | 0.00120 | 0.0174 | 0.0015/0.0017 = 0.9 |

The straight-line bound per parameter is steps x 3e-4 = 1.6-1.9; the largest realized change is 5-9% of that and the mean per parameter 1-3%. Cooling did not reduce the base-space step (ratio T025/T1: total 0.88 GAE, 1.47 ref) and did not raise sampled KL (medians 0.0015 vs 0.00195, 0.0012 vs 0.00325); median clip fraction rose slightly in GAE (0.024 vs 0.019) and fell in the reference arm (0.017 vs 0.028). `development_score`-based churn is in Verdict item 4.

## 4. Recommended experiment: ACH-982-E1, single-context isolation (config-only)

**Question.** Is the casualty gain that exists in ringed (T025-ref slope -1.69) transmitted to favorable/moderate greedy through shared parameters (interference), does a context improve in isolation (credit), or are the ACH-978 trajectories seed noise? Nothing in the board has more than one optimization seed per arm.

**Change (config only; frozen ACH-978 trainer `e6619efa...`, runner `48bef74a...`, initial policy `a4069e0c...`, reward `success_time_v1`, hidden 8, epochs 4, batch 64, lr 3e-4/1e-3, clip 0.2, entropy 0, gamma = lambda = 1, `sampling_temperature` 0.25, `actor_advantage_baseline` initial_reference, 64 updates, diagnostics on, development list/seeds 31/43 and the ten ordinary cells and both caps unchanged, original scenario/catalog/map bytes unchanged):

| Arm | `train` list | Training seeds | Opt. seeds | New jobs |
| --- | --- | --- | --- | ---: |
| FULL (matched control) | fav, mod, ring-zplus128 (ACH-978) | 7, 19 | 67 (exists), 68, 69 | 2 |
| RING-ONLY | ring-zplus128 | 7, 19, 23, 29, 37, 41 | 67, 68, 69 | 3 |
| FAV-ONLY | favorable | 7, 19, 23, 29, 37, 41 | 67, 68, 69 | 3 |

Single-context arms use six training seeds so episodes per update stay 6 (disclosed difference: per-context sample count is 6 instead of 2). Set `actor_archive_interval` to 16 in the three new arms (the FULL replicates too) so raw 16/32/48/64 are archived; this is config-only and does not touch the 0/32/64 bytes. Cost: ACH-978's 64-update jobs took 49-55 s each; 8 jobs about 8 minutes with two workers, plus 4 new actors per job x 10 cells (about 320 compact cells, actor-content reuse for raw 0). A seed in 23/29/37/41 must be disjoint from development seeds 31/43 and from other train seeds, which the trainer already enforces.

**Pre-registered readouts** (per optimization seed): (R1) own-context sampled slopes (OLS over qualified episodes, per 64 updates, as `trend.py`); (R2) greedy Delta ticks and Delta losses vs the initializer at raw 16/32/48/64 for all six Raid cells (mean of two seeds per context); (R3) dev change count per 63 updates and half-to-half displacement cosines (`dev_traj.py`, `movement.py`); (R4) sampled Direct share per 8-update window (`shares.py`).

**Predictions and decision rule (all must be evaluated, none replaces the ten-cell caps):**

- **Validity gate first (FULL replicates).** Premise holds only if at least one of seeds 68/69 reproduces the seed-67 signature: ring loss slope <= -1.0 and fav tick slope >= +100. If neither does, every n = 1 conclusion in ACH-901/966/972/978 is seed noise: stop interpreting single trajectories; adopt n >= 3 as a standing requirement; do not read the isolation arms for mechanism.
- **P1 (casualty credit in isolation).** RING-ONLY ring sampled loss slope <= -1.0 in >= 2 of 3 seeds (FULL-67: -1.69 +-0.31). Rejects if < 2 of 3: then the ring gain needed the other contexts or was luck.
- **P2 (sampled to greedy in the same context).** RING-ONLY greedy ring mean loss <= 2.0 (initializer) at >= 3 of the 4 archived points in >= 2 of 3 seeds. FULL-67 passes 1 of its 2 postinit points (raw32 4.0, raw64 1.5), so failure here is credit/greedy mismatch, not interference.
- **P3 (spillover = interference).** RING-ONLY fav greedy Delta tick >= +150 at raw64 or mod loss > 1 at raw48/64, in >= 2 of 3 seeds (FULL-67: +397 / mod 1). **Contrary:** fav Delta tick within +-75 and mod losses = 1 at raw48 and raw64 in >= 2 of 3 seeds, which rejects ring-to-fav/mod transmission and says the FULL damage is fav/mod's own gradient or noise.
- **P4 (time credit in isolation; ACH-901 predicts failure).** FAV-ONLY: fav sampled tick slope >= -60 and greedy fav Delta tick >= -50 at equal losses in >= 2 of 3 seeds at every archived point. **Contrary (time is learnable when alone):** greedy fav Delta tick <= -100 at equal losses in >= 2 of 3 seeds. Then check the other contexts of that actor: any mod loss > 1 or ring loss > 2 means improving one scenario moved another scenario's greedy plan choice.

| Outcome | Reading | Next step |
| --- | --- | --- |
| P1, P3 hold; P4 fails | casualty credit works and leaks; time credit absent | design time credit inside casualty strata plus a fav/mod anchor; not lr, not longer runs |
| P3 contrary, P4 fails | not interference; credit/SNR bound | raise SNR first (episodes per update, per-context standardization), then lr |
| P4 contrary (with spillover) | pooled batches and shared parameters hide time credit | per-context protected updates; the isolation arm is the proof of principle |
| Validity gate fails | n = 1 noise | replicate everything before any further design |

**What would reject this experiment as uninformative.** Fewer than 2 of 3 seeds completing with coherent artifacts; RING-ONLY losing ring credit entirely (P1 fails) so P3 has no signal; or the FULL replicates differing from each other by more than the isolation effect (between-seed sd of fav Delta tick at raw64 > 150 ticks), in which case 3 seeds cannot resolve a +-75 tick contrast and the arm count, not the hypothesis, is the problem.

**What it does not do.** No reward rescaling, no change of caps/goals/legal inputs/identities, no new source, no assessment/transfer data. Results are in-sample regression on development fixtures; claims limited accordingly. A faster-safe finding still needs the full ten-cell gate.

## 5. Is config-only learning-rate compensation sufficient?

No; without the diagnostic below it is another blind sweep.

- **The premise is not supported.** Raising lr by 1/T assumes cooling shrinks the effective step. Adam's per-parameter step is about lr irrespective of gradient scale (ACH-976 report: the 1/T pull-back changes only the gradient the optimizer normalizes). Measured: base-space displacement at T=0.25 is not smaller (total L2 0.56 vs 0.63 GAE, 0.81 vs 0.55 ref), approx_kl is not larger (0.0015 vs 0.00195; 0.0012 vs 0.00325) and the median clip fraction is mixed (0.024 vs 0.019 GAE; 0.017 vs 0.028 ref). That is not a step that needs raising. (The arithmetic 1/T logit gain per unit base move is exact; why KL does not grow is hypothesis: 95%+ of sampled actions are the argmax with p near 1, so their log-probabilities barely move.)
- **The greedy actor lives in base space and is already moving every update.** Dev outcome changes in 60/63 reference updates at lr 3e-4. If displacement scaled linearly, a 4x lr gives 4x base displacement (roughly 2.2-3.2 L2, 31-46% of ||theta0||), and KL about quadratically (an extrapolation, order 0.02 against 0.003 at T=1); it does not change which direction the cumulative displacement points.
- **The direction is the problem, not the distance.** First/second-half displacement cosines are <= 0 in three of four jobs, so most of the path is a random walk (stepping scale lr x sqrt(steps) vs lr x steps); a bigger lr scales signal and noise equally. The one persistent direction is Screen-ward and slow (Verdict item 1; ACH-966 reference windows 32-512 / 544-1024 / 1056-1536 / 1568-2048: mean fav Delta tick +82, +132, +264, +314 and mod +57, +129, +54, +206, while mean extra ringed losses are +1.44, +1.62, +1.47, +0.38 and ring ticks +67, +245, +235, +392). More lr only reaches that corner sooner.
- **Settling diagnostic (config-only, and it falls out of E1):** (a) with archive interval 16, consecutive-16-update displacement cosines per job; (b) pairwise cosines of 64-update final-layer and hidden-layer displacement across the three optimization seeds of the same arm; (c) the fav/ring sampled slopes of the FULL replicates. Signal-limited (lr could matter) only if segment cosines are >= 0.3 in most segments, cross-seed cosine is >= 0.5 for both layers, and own-context slopes reproduce in direction in >= 2 of 3 seeds. Noise-limited (lr is moot, SNR first) if hidden-layer cross-seed cosine stays <= 0.1 and segment cosines are <= 0, which today's single-seed numbers already suggest (hidden cross-job cos -0.00 to 0.54; final layer 0.13 to 0.81). A source-level gradient audit (two independent batches at fixed theta, per-context gradients, cos(g_fav, g_ring)) would be the sharper tool but is not needed first.

## 6. Measured versus hypothesized

| Statement | Status |
| --- | --- |
| Greedy outcomes of changed actors lie on a time-for-casualties axis; 11/12 changed actors break moderate | measured (section 1) |
| Ring gain at T=0.25 reference costs fav/mod in the sampled objective and in greedy time | measured for seed 67 only |
| The cost is transmitted from ring to fav/mod through shared parameters | hypothesis; E1 P3 |
| Time is learnable in isolation but invisible when pooled | hypothesis; ACH-901 predicts the opposite for isolated fav; E1 P4 |
| Fav Direct erosion lags ring and moderate | measured (shares); causal order unproven |
| Cooling fixes dev cliffs | measured false at 64 updates (35 -> 40, 62 -> 60 changes /63); the 512-update prediction is untested |
| Mean-centering zeros are a defect | measured false here (0.45% of samples, T025-ref; 0 in GAE) |
| GAE gradient is dominated by critic error | measured ratio (adv sd 22-32x return sd); effect on learning not isolated |
| Noise walk dominates hidden-layer movement | inferred from cosines (n = 4 jobs, one seed each) |

## 7. Negative findings preserved

T=0.25 failed both mechanism predictions (median switches 12 and 10, not <= 6; failures 7/384 and 6/384, not <= 1% = at most 3). No cooled actor is faster-safe; the single safe changed actor (T025-ref raw64) is 27% slower on the six-Raid sum (8998 vs 7077). All four selected actors fail at least one casualty cap, each on moderate (fav too for T1-ref); dev selection never sees fav/mod. T1 histories and raw 0/32/64 reproduce ACH-966 exactly; initializer physical parity passed. ACH-966 (2048 updates x 2 arms): 0/128 postinit raw actors safe, 0 faster-safe. ACH-901 E1 as executed in ACH-966 (translated ringed coverage) failed P2 and P3 and no replicate was triggered.

## 8. Limits

One optimization seed per arm everywhere; 12 changed actors from 4 dependent trajectories; the fav/mod/ring sampled slopes use 128 episodes per case and ignore failed episodes; deviation counts use the traced (tempered) argmax; state-averaged shares are not per-state margins; the translated ring training scenario and the original development/qualification ring differ in position, seeds and greedy anchor (3 vs 2 losses); compact metrics cannot show firing participation; no per-decision greedy-margin trace exists, so how the movement maps onto greedy decisions per state is inferred, not measured.

## Artifacts (`runs/ach-982/`)

`greedy_cells.py/.json` (16 actors x 10 cells), `axis.py/.json` (context deltas, correlations), `long966.py` (ACH-966 128-actor context deltas, ring-improved list, parity check), `dev_traj.py/.json`, `sampled.py` (+ `sampled_eps.json`, 2304 episodes), `credit.py/.json`, `share_credit.py`, `shares.py`, `energy.py`, `trend.py`, `movement.py/.json`, `ppo_stats.py/.json`.
