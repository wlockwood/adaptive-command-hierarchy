# ACH-890: completed positive-warmup qualification

Status: COMPLETE. **No safer-and-faster external candidate qualifies.** Both raw trainer selections fail ordinary per-cell safety, and neither predeclared raw fallback cohort yields a faster safe replacement. No full captures, model/default promotion, campaign extension/resume, or source/build/Git changes.

## Frozen completion and selection

Both ACH-888 runs completed exactly **512 committed iterations and 5166 episodes**. Each final checkpoint, report, best policy and final history row agree on completion and selected iteration. Selected policies match checkpoint/report model parameters at native float32 precision. Their raw bytes were copied coherently before evaluation, with hashes and original-file closure preserved.

| Arm | Native training ticks | Raw selected iteration | Own-profile best development score | Selected policy SHA-256 |
|---|---:|---:|---:|---|
| Legacy | 7597169 | 493 | 1019.9819047619047 | `096f3b3b3a2815d130b92a247b2a04b6fdad4a0ee9dce68375b8ad5607fc3e3b` |
| success_time_v1 | 7708298 | 448 | 1020.8525440917107 | `222d69dfd2a1ba3eaa6911758a4eaf6a1a84b5242ead2379825b8d8dded47d55` |

The exact training processes were unavailable when checked after completion. **Their exit codes were not recoverable and are not reported as zero.** Completion is established from coherent final artifacts, row512 and empty stderr. Process/image receipts and raw-actor preservation are retained under ACH-888.

Before any new native outcome, [cohort.json](../../runs/ach-890/cohort.json) fixed both final selected policies and **16 evenly spaced periodic raw actors per arm**, including earliest iteration0 and latest512, chosen from each arm's 33 archived entries. Cohort SHA-256: `f2b7aa4d1e88a6e5154555194e7437de5fd5e3c41ddc0af0c92f4b7012b70abb`.

Legacy raw iterations: 0,32,65,96,144,176,208,242,273,304,338,369,417,449,481,512. New-profile raw iterations: 0,34,64,98,145,177,208,242,273,305,336,369,416,448,480,512. Models/receipts were copied byte for byte and checked against their capture/launch hashes. No cohort was changed after results.

## Ordinary selected-policy results

All runs use the **frozen ACH-882** runner SHA-256 `ac3d4cf67439f7b62f161dd75eca3ed0b65274d260315df9a001b60287355100`, nominal Assigned/stable/All/surround_transit Off. The exact formation232 Off controls from ACH-882 provide per-cell reference outcomes, loss budgets, first-success ticks and native hashes. Every evaluated cell verifies identical compiled build, unchanged resolved opposition, matching catalog/map fingerprints, and resolved native configuration equality except model/resource relocation. No current executable/source edits were used.

Each entry below is **first referee-success tick / combat losses**. Failed goals have no invented completion time.

| Raid case | Seed | Formation232 reference | Legacy493 selection | success_time_v1 448 selection |
|---|---:|---:|---:|---:|
| Favorable training | 7 | 991 / 1 | FAIL / 2 | 1254 / 2 |
| Favorable training | 19 | 991 / 1 | FAIL / 1 | 1137 / 2 |
| Moderate training | 7 | 1278 / 2 | 1942 / 1 | 1361 / 1 |
| Moderate training | 19 | 1311 / 1 | 1848 / 1 | 1541 / 2 |
| Development ringed nest | 31 | 1208 / 2 | 1777 / 1 | 1188 / 1 |
| Development ringed nest | 43 | 1212 / 2 | 1772 / 1 | 1188 / 1 |

Defend31/43 succeeds at clock1800 with zero losses and Withdraw31/43 at clock827 with zero losses for both selections and reference. Withdraw episodes last1350 because the opposition continues; that horizon was not substituted for side-specific completion time.

Legacy493 wins **8/10 ordinary cells** and fails both favorable training goals. Its successful moderate/development Raid clocks are slower by +664,+537,+569,+560 respectively. It is rejected despite fewer casualties in several development cells and its higher raw development score.

The new-profile selection wins **10/10 goals**, but adds one casualty each on favorable7, favorable19 and moderate19. It is slower on the four positive training Raids by **+263,+146,+83,+230** first-success ticks, while development Raid31/43 improves by20/24 ticks and one casualty each. Its total six-Raid first-success sum is **7669 versus reference6991**, 678 ticks slower, about9.70%. It fails safety and speed; improved development alone is not usable overall progress.

## Predeclared fallback cohorts

Both selected policies failed safety, so both fixed fallback cohorts were evaluated with four positive Raid guards first and six development cells only for guard-passing actors.

| Arm | Raw actors | Rejected on positive guards | Rejected on development | Fully safety-qualified | Faster than reference |
|---|---:|---:|---:|---:|---:|
| Legacy | 16 | 13 | 2 | 1 | 0 |
| success_time_v1 | 16 | 15 | 0 | 1 | 0 |

The only fully safe actor in each arm is **iteration0**, reproducing the initializer's six-Raid sum6991 and exact final native hashes on all ten reference cells. Equal initial behavior is not a learned gain. Legacy raw417 passes the positive guards but adds two losses on development Raid31 (clock1583); Legacy raw512 passes guards but fails both development Raid goals. Every other nonzero fallback fails at least one positive guard. Faster-but-costlier cells remain rejected; no casualty allowance was widened after outcomes.

The complete [guard table](../../runs/ach-890/guard-table.md), [per-actor assessments](../../runs/ach-890/assessments), and [all case results/rejection reasons and time/loss deltas](../../runs/ach-890/result.json) preserve each evaluated slowdown and safety failure. Across ordinary selected/fallback evaluations there are48 extra-loss cells, including21 faster-but-costlier cells; none buys eligibility through an aggregate mean.

## Unchanged hard negative controls

Both selected policies were also run on original hard crossfire/open-road seeds7/19: **eight report-only metrics episodes**, not qualification cases or new training targets. Both selections fail all four hard goals. Crossfire losses remain5 for both seeds/selections/reference; the new-profile selection records small target damage0.05425 versus reference0, still no goal. On open road, Legacy loses4/4 versus reference4/3 and damages the target about0.514/0.514 versus0.235/0.143. The new-profile selection loses2/2 but damages only0.1149/0.1149, also no goal. These partial damage/survival changes do not establish successful transfer or justify revised goals.

## Verification and disposition

The review completed **180 native metrics episodes**, maximum two workers with a1GiB free-space guard:20 selected ordinary,128 fallback guard,24 fallback development,8 selected hard negative. All child invocations returned success and produced exact metrics; native order rejections and actual actor/referee completion disagreements are both zero. Goal failures remain failures even when actor and referee agree they are incomplete.

`qualify.py prepare` froze selections/cohorts before outcomes; `qualify.py execute` completed the fixed protocol; `summarize.py` independently checked the result count, empty candidate ranking, exact actor/source/input byte closure and per-cell table. [verification-after.json](../../runs/ach-890/verification-after.json) and [analysis.json](../../runs/ach-890/analysis.json) verify **133 original files and95 frozen files unchanged**, including completed ACH-888 checkpoints/reports/policies/history/logs, launch/source/model/config/executable bytes, original archive model/receipt pairs and native reference inputs. The current root source archive/receipt also remain unchanged.

This is exposed positive-training/development postselection, not sealed assessment/transfer or proof of a causal time-reward effect. The new profile changes casualty credit/debt and action penalties as well as time. No usable nomination is available for full replay approval. Preserve both completed campaigns and all raw evidence; do not promote the raw development winner or extend512 based on these results.
