# ACH-972: completed ringed-coverage training outcomes

**Complete: no safe changed raw actor and no faster-safe raw actor in either arm. Both selected actors also fail ordinary casualty gates. No promotion or automatic seed-73 replication trigger.** P2 and P3 fail. P1's favorable goal-failure bounds pass, but its loss-trend mechanism receives only mixed directional support in InitialReference and none in GAE.

This final report covers the predeclared [ACH-966 translated-family coverage study](ACH-966-ringed-training-coverage.md), with the old qualified v3 separated executor and shared fire target absent/Off. Root completed the original automatic qualification and ran the unchanged final analyzer. Only these reports and the compact tracked qualification summary were edited during final reporting; no model, source, input, setting, training or native run was changed or added.

## Completion and evidence closure

| Arm/process | Actual exit | Finished UTC, 2026-10-21 | Updates | Episodes | Native ticks | Selected iteration |
| --- | ---: | --- | ---: | ---: | ---: | ---: |
| InitialReference | 0 | 20:27:11.119712 | 2048 | 24,630 | 37,711,608 | 1742 |
| GAE | 0 | 20:25:33.295536 | 2048 | 24,624 | 35,859,797 | 2 |
| Owned outer orchestrator | 0 | 20:28:10.619496 | — | — | — | — |

All three exits are owned `Popen.wait()` receipts, not PID-disappearance inference. Checkpoints, reports and all 2048 history rows per arm agree; exact raw 0/latest/selected model and archive metadata closure passes. Full training used **49,254 episodes and 73,571,405 native ticks**. Earlier one-update smokes (126 episodes) and two separately approved ACH-972 reference checks are separate costs.

Each arm supplies 65 raw archives (0..2048 step 32) plus its exact selected actor: **132 logical actors × 10 ordinary cells = 1320**, plus **8 selected hard report-only cells = 1328**. All cells were retained. There are **1318 unique metrics paths: 1308 newly executed with actual exit zero and 10 reused initializer paths**, representing 20 logical initializer cells across the arms. No sparse subsampling or early safety stop was used. Final bound-input hashes and no training/qualification overlap were verified.

## P1: sampled behavior and the actual translated reference

The actual translated initial greedy reference is **3 losses on both seeds 7/19**, not the original ringed reference 2 assumed in the original prediction. Root approved two serial compact checks after ACH-971's40 jobs exited and before ACH-966 qualification started. They used the original translated fixture, actor0 and old frozen runner. Both actual exits were zero. Episode ticks1249/1231 and outcome-derived scores1026.981303030303/1026.9829826839828 match the stored trainer reference exactly, with zero reward-score error. Losses are direct native outcomes; none were inferred from reward. Configuration/model comparison normalizes schema f32 values and existing omitted Legacy/Coordinated defaults; integer losses/ticks remain exact. No safety threshold was changed.

Each cell below is **mean losses / qualified failure count**. Failure uses the original training diagnostic `qualified_success` definition. Quarter windows contain 256 episodes per family per arm; the first 512 total contains 1024 per family. Iteration 0 is the reference, not a sampled update.

| Arm | Iterations | Episodes/family | Favorable | Moderate | Translated ringed |
| --- | --- | ---: | --- | --- | --- |
| InitialReference | 1–128 | 256 | 1.4453125 / 7 | 1.5703125 / 11 | 3.34765625 / 43 |
| InitialReference | 129–256 | 256 | 1.32421875 / 11 | 1.42578125 / 31 | 3.203125 / 40 |
| InitialReference | 257–384 | 256 | 1.28515625 / 6 | 1.56640625 / 7 | 3.27734375 / 23 |
| InitialReference | 385–512 | 256 | 1.37890625 / 5 | 1.4140625 / 12 | 2.8984375 / 31 |
| InitialReference | 1–512 | 1024 | 1.3583984375 / 29 | 1.494140625 / 61 | 3.181640625 / 137 |
| GAE | 1–128 | 256 | 1.49609375 / 1 | 2.05078125 / 1 | 3.98046875 / 30 |
| GAE | 129–256 | 256 | 1.53125 / 3 | 2.52734375 / 0 | 4.203125 / 25 |
| GAE | 257–384 | 256 | 1.640625 / 0 | 2.9140625 / 0 | 4.234375 / 34 |
| GAE | 385–512 | 256 | 1.49609375 / 2 | 2.859375 / 0 | 4.23046875 / 31 |
| GAE | 1–512 | 1024 | 1.541015625 / 6 | 2.587890625 / 1 | 4.162109375 / 120 |

Original favorable bounds hold over the full first 512 updates: **29/1024 =2.83203125% ≤3%** InitialReference and **6/1024 =0.5859375% ≤1%** GAE. These bounds concern requested-goal failures, not casualty safety; favorable sampled mean losses are 1.3583984375 and 1.541015625 despite those low failure rates. Raw goal-failure counts equal the qualified counts in these windows. Actor-incomplete counts are separately retained in the full analysis; over 1..512 they are 32/62/152 (InitialReference favorable/moderate/ringed) and 11/2/149 (GAE).

InitialReference ringed mean drops nonmonotonically from 3.34765625 in 1..128 to 2.8984375 in 385..512, near the measured translated reference 3; its entire first 512 mean is 3.181640625. GAE instead rises from 3.98046875 to 4.23046875, with full-window mean 4.162109375. This gives partial directional evidence for InitialReference relative to the actual 3 anchor, not confirmation of the original target 2 or a shared improvement across arms. No numerical slope/convergence criterion was predeclared, so no fitted binary trend verdict is added.

## P2 and P3: both fail

P2 uses the complete 65-raw screen and then the exact inclusive subset 512..2048 step 32: **49 actors × 2 original ringed seeds = 98 cells per arm**. Selected actors and translated sampled episodes do not enter it.

| Arm | Original-ringed loss sum / cells | P2 mean, threshold≤2.5 | Postinit raw actors | Safe on all ten | Faster-safe (<7077) |
| --- | --- | --- | ---: | ---: | ---: |
| InitialReference | 311 /98 | 3.173469387755102: fail | 64 | 0 | 0 |
| GAE | 415 /98 | 4.23469387755102: fail | 64 | 0 | 0 |

P3 has **0/64 successes in each arm**. Only raw iteration 0 is fully safe in either arm, at the unchanged six-Raid sum 7077; it is excluded from the postinit prediction and does not meet strict `<7077`. The safe-changed-raw list is empty. Lower unsafe clocks do not offset casualty, goal, actor-completion or disagreement failures.

## Selected actors are separate, and also unsafe

Both selected actors finish all ten requested goals with actor completion and zero rejects/disagreements. Their lower clocks do not satisfy the casualty gate: InitialReference 1742 has six-Raid sum **6190**, but favorable7/19 each lose 2 against both caps 1. GAE 2 has sum **6964**, but moderate7 loses 2 against both caps 1. Whole-episode sums are 12510 and 13284, reported separately from first-success clocks.

Selected Raid entries are **losses / first-success tick**:

| Case | InitialReference 1742 | Safety | GAE 2 | Safety |
| --- | --- | --- | --- | --- |
| Ringed-31 | 1 / 1128 | pass | 2 / 1167 | pass |
| Ringed-43 | 1 / 1138 | pass | 1 / 1167 | pass |
| Favorable-7 | 2 / 974 | FAIL loss caps | 1 / 1014 | pass |
| Favorable-19 | 2 / 968 | FAIL loss caps | 1 / 1014 | pass |
| Moderate-7 | 1 / 993 | pass | 2 / 1257 | FAIL loss caps |
| Moderate-19 | 1 / 989 | pass | 1 / 1345 | pass |

The four selected Defend/Withdraw cells per arm remain0-loss and safe. Defend31/43 first-success clocks are 1800 and episode ticks1800; Withdraw31/43 first-success clocks are 827 and episode ticks1350. Ringed loss caps are initializer2/C1 Off3; favorable/moderate caps are 1/1. Selected-only gains cannot satisfy P3, and these selected actors fail anyway.

## Raw casewise safety

Every row below contains all 64 post-initialization raw actors per arm. Safe includes both loss caps, requested goal, actor completion, zero rejects and zero disagreements. Loss ranges include failed episodes. Goal failures are separate counts and can overlap loss failures.

| Case | Initializer / C1 caps | InitialReference safe | Loss range | Goal failures | GAE safe | Loss range | Goal failures |
| --- | --- | --- | --- | ---: | --- | --- | ---: |
| Defend-31 | 0 / 0 | 64/64 | 0–0 | 0 | 64/64 | 0–0 | 0 |
| Defend-43 | 0 / 0 | 64/64 | 0–0 | 0 | 64/64 | 0–0 | 0 |
| Ringed-31 | 2 / 3 | 12/64 | 1–5 | 5 | 0/64 | 4–5 | 10 |
| Ringed-43 | 2 / 3 | 14/64 | 1–5 | 8 | 0/64 | 4–5 | 10 |
| Withdraw-31 | 0 / 0 | 64/64 | 0–0 | 0 | 64/64 | 0–0 | 0 |
| Withdraw-43 | 0 / 0 | 64/64 | 0–0 | 0 | 64/64 | 0–0 | 0 |
| Favorable-7 | 1 / 1 | 40/64 | 1–4 | 6 | 46/64 | 1–4 | 0 |
| Favorable-19 | 1 / 1 | 41/64 | 1–3 | 6 | 45/64 | 1–3 | 0 |
| Moderate-7 | 1 / 1 | 23/64 | 1–4 | 3 | 1/64 | 1–4 | 0 |
| Moderate-19 | 1 / 1 | 25/64 | 1–4 | 3 | 22/64 | 1–4 | 0 |

Across all 1320 ordinary logical cells there are **51 requested-goal failures,53 actor-incomplete cells,0 rejected actions and 2 actor/referee completion disagreements**. Both disagreements belong to **InitialReference raw 352, original ringed31/43**: the referee target goal succeeds, but the actor reports failed with `evidence_unavailable`; each has4 losses. These remain explicit safety failures. This is not a claim that all ordinary actors completed.

The selected hard controls are report-only and all 8 fail requested goals/actor completion, with no first-success clock. InitialReference selected loses 6/6 on hard crossfire7/19 and 3/3 on hard open-road7/19; GAE selected loses 6/6 and 4/4 respectively. They never affect ordinary acceptance, selection or tuning.

## Interpretation and next-step boundary

Adding translated ringed coverage did not produce a safe changed policy under this seed 67,2048-update budget. InitialReference's selected actor shows that improved original-ringed1/1-loss behavior and faster moderate clocks can coexist with favorable casualty regressions. GAE's postinit raw archives never satisfy either original ringed case: all have4–5 losses. Low sampled goal-failure rates therefore do not establish retention or whole-cohort competence.

The observations are compatible with interference, optimization difficulty or execution tradeoffs; they do not identify one unique cause or show learning is impossible. The experiment also changes sampled exposure from 4 to 6 training episodes/update, and the translated near-clone changes boundary distances and has a worse greedy anchor. This is familiar-family rehearsal, not held-out generalization. No P3 success occurred to trigger the predeclared seed 73 replication; root decides any separately bounded next step. No model/default was promoted. Compact metrics cannot establish firing participation or individual shot targets.

## Reproduction and hashes

```powershell
python -I runs/ach-972/analyze.py --check-ready
python -I runs/ach-972/analyze.py --out runs/ach-972/final-analysis.json
```

Root ran the full receipt-gated analyzer successfully. Its prepared schema/cache checks, hash-tamper rejection and Python syntax checks had already passed. The completed output now verifies counts, final actual exits, frozen inputs/scripts, actor identities, current/cached native metric provenance and every per-cell safety verdict.

- Analyzer SHA256: `0220fec7ea633a21fbba93a32f59d59de8015280b61995efa856c3ce6425727f`.
- Final analysis SHA256: `93dad5e7c208a5c79e67db784b7e6ddbc64e614c94fa9646fba04838f2c51aae`.
- ACH-966 predeclaration: `3b60dc428477dc53437d69645f034460132de84d6f8967c1819abce37f43ed49`.
- Frozen qualification cohort: `fb4c1a0865ff2100f74b0a275d9dab461bbf891d99f88286f90b5f3ae81ab4ec`.
- Qualification result: `d23bd849c9ffbf011397f3b29f6fb192e0de36e3319eeeff8f542b4a1a29dc22`.
- Qualification completion: `c6da2a49c88e4bfeb8084466d6d8d2ccc08bc17e1d0b785adf3501bada69f273`.

[Tracked compact qualification summary](../../design-docs/qualification/2026-10-21-ringed-coverage-training.json) preserves exact training/process/input/result/script hashes, P1 windows, P2/P3 counts, selected failures, raw casewise counts, hard controls and the empty safe-changed-raw list. Full1328-cell evidence remains under `runs/ach-966`; no massive cell dump was added to the tracked summary.
