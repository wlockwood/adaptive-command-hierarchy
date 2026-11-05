# Overnight learning review, October 25, 2026

The overnight learners completed useful work, but the latest checkpoint is not the best checkpoint. A matched review selects **parallel update 32** as an unpromoted starting actor for another campaign. Training has **not** been started again.

## Integrity and actual work

Both learners stopped at their frozen October 25, 07:00 Pacific deadlines. All 123 committed batch receipts, checkpoint chains, optimizer states, frozen inputs and policy pointers verified. There were no committed trainer failures, silent retries, nonfinite parameters or recoveries. Each learner's final unfinished batch was interrupted by the deadline during evaluation and was not committed.

| Campaign | Updates | Committed episodes | Sampled training rollouts | Native ticks |
| --- | ---: | ---: | ---: | ---: |
| `slope-overnight-2026-10-24` | 86 | 4,128 | 1,548 | 22,938,214 |
| `parallel-overnight-2026-10-24` | 37 | 9,472 | 3,552 | 53,089,364 |
| Total | 123 | 13,600 | 5,100 | 76,027,578 |

Committed episode counts include greedy training/development evaluations as well as sampled optimization rollouts. They are not 13,600 training rollouts. The two campaigns were independent learners; their update counts and weights cannot be merged.

## Matched checkpoint review

The frozen plan is `runs/ach-1094/review-plan.json`. Eleven distinct actors first ran the same 12 historical retention encounters: 132 compact calls. Selection then froze five actors before fresh outcomes: bootstrap, both raw final actors, and the best retention checkpoint from each track. Those actors ran 32 newly generated corrected-slope, funded encounters: another 160 compact calls. All 292 calls completed without errors, timeouts or rejected actions.

Ranking was declared in advance: actor-confirmed mission successes first, pooled source resource value lost second, completion time on common successes third. Resource value is metal plus energy divided by 60. Each matched comparison uses the same scenario, opponent, seed and frozen native runtime. Historical retention cases were exposed optimization material, not independent qualification. Fresh cases are now exposed selection data too; neither stage is production promotion or E3.

| Actor | Historical confirmed goals / 12 | Fresh confirmed goals / 32 | Fresh lost initial resource value |
| --- | ---: | ---: | ---: |
| Starting bootstrap | 9 | 18 | 42.68% |
| **Parallel update 32** | **9** | **20** | **33.63%** |
| Parallel final, update 37 | 8 | 20 | 34.97% |
| Slope update 64 | 8 | 19 | 37.62% |
| Slope final, update 86 | 5 | 16 | 23.72% |

Update 32 loses 148,562.83 weighted resource value versus bootstrap's 188,567.00: **21.21% less lost value**, or a 9.05 percentage point reduction in pooled loss fraction. It loses 348 units versus 422, although resource value is the more useful comparison. It rescues three confirmed missions and regresses on one. Against update 37, it exchanges two Raid wins for two losses; its ranking advantage is lower pooled loss, not dominance on every encounter.

The mission split matters:

| Actor | Defend / 16 | Raid / 16 |
| --- | ---: | ---: |
| Bootstrap | 15 | 3 |
| Parallel update 32 | 16 | 4 |
| Parallel update 37 | 16 | 4 |
| Slope update 64 | 16 | 3 |
| Slope update 86 | 16 | 0 |

The final slope actor preserves more value while failing every Raid. Low casualties alone therefore do not establish a better policy. Raid execution remains the main weakness. The sample supports experimental continuation, not statistical proof of general improvement. Fresh review sizes were sampled with a 1–128-per-side bound; transfer above that bound remains unverified even though training samples up to 256.

There is one actor/referee disagreement for update 32: fresh `train/0018` physically destroys the target at tick 4032 but fails to confirm destruction before the deadline at tick 6300. The target contact is a ghost at destruction; the actor reports `evidence_unavailable`. Bootstrap confirms its kill at tick 4332. The result stays excluded from confirmed goals: 20 confirmed, 21 physical successes. This warrants sensor/evidence review, not automatic relabeling or an established engine defect.

All 15 successes shared by all five actors are defenses, so the tied global timing statistic proves nothing about faster Raids. The two Raids completed by both bootstrap and update 32 change completion ticks from 3189 to 3111 and from 1309 to 1324. There is no broad claim of faster winning.

## Changes before the next run

1. Preserve and initialize from the selected [update-32 actor](../models/platoon/procedural-parallel-update32-2026-10-25.json), with [provenance](../models/platoon/procedural-parallel-update32-2026-10-25.metadata.json). Never pair these weights with the latest update-37 optimizer state. The new campaign transfers actor weights only and initializes a fresh critic, Adam states and random stream. Within the campaign, full learning state continues across batches.
2. Add opt-in `--diagnostics` to the procedural controller. It freezes native PPO diagnostics into new campaigns and records sampled actions, entropy, critic error, approximate KL and clipping. It does not add episodes or change rewards. Existing/default plans retain their previous serialization and `diagnostics:false` batch configuration; explicit resume overrides and malformed nonboolean plan values are rejected.
3. Use the previously qualified phase fusion and long-job scheduling controls, with 32 workers and 128 cases per batch. These reduce avoidable phase barriers; they do not guarantee continuous full CPU utilization when one long match remains.

No reward, learning-rate, temperature or mission-label changes are justified by this review. The next campaign keeps `resource_value_v1`, the funded nominal catalog, mixed faction pools, corrected slope masks, mostly resource parity and deliberate disadvantage cases. It does not enable experimental terrain navigation, height positioning, elevation-range catalog changes, idle alignment or outpost learning. Those require separate qualification.

The previously proposed dense-match profiler is still a proposal, not a measured internal performance fix. Raid failure diagnosis is delegated on [ACH-1095](../agent-board/completed/ACH-1095-funded-raid-diagnosis.md).

## Start the prepared campaign

Prepared directory: `runs/parallel-continuation-2026-10-25`. All ten frozen file bindings and the plan/state hash verify. State is `ready`, with no batches or running trainer. The absolute cutoff is **October 26, 2026, 07:00 Pacific**. Start before that cutoff, from the repository in PowerShell, and leave the terminal open:

```powershell
python -B tools/run-procedural-training.py --resume runs/parallel-continuation-2026-10-25
```

In another terminal, inspect progress after launch:

```powershell
Get-Content runs/parallel-continuation-2026-10-25/status.json
```

The plan uses 32 workers, 128 new encounters per batch (96 train, 32 development), sizes 1–256 per side, seed 2026102503, diagnostics enabled, `longest_estimated_work_first_v1` scheduling and `dev_train_first_rollout_v1` fusion. Native episode counters include evaluation work. There is a 10 GiB free-disk floor and a 12 GiB campaign-artifact ceiling. Approximately 25 GiB remained free during preparation. Do not launch the old slope and parallel runs: their deadlines have expired. The older `fused-campaign-ready` directory has a different initializer and no diagnostics; use this newly prepared directory.

If starting after this prepared cutoff, make a **new** directory with a future cutoff instead. This command prepares and launches another campaign, preserving the selected initializer and controls:

```powershell
$cutoff = (Get-Date).AddHours(12).ToString("o")
python -B tools/run-procedural-training.py --out runs/my-next-training --stop-at $cutoff --trainer runs/ach-1080/native-v7/ach-train.exe --initial-policy models/platoon/procedural-parallel-update32-2026-10-25.json --sampling-config examples/bar-procedural-training/parallel-128.json --workers 32 --seed 2026102503 --episode-schedule longest_estimated_work_first_v1 --initial-phase-fusion dev_train_first_rollout_v1 --diagnostics
```

Use an unused output name and a new explicit seed if you want an independent encounter stream. Reusing the same seed reproduces batch generation; it does not create independent evidence. The [training guide](../examples/bar-procedural-training/README.md) explains interruption/resume, progress and frozen settings.

## Evidence and verification

Six explanatory full captures compare bootstrap/update 32 on a rescued Raid, the sole confirmed-goal regression and the first common successful Raid. Every capture's final native state hash exactly matches its compact counterpart. The review artifacts occupy approximately 0.78 GiB. Replays were generated and their telemetry checked; this review does not claim a new browser playback inspection.

- Rescued 4-v-15 Raid: [bootstrap](../runs/ach-1094/result-capture-rescue-bootstrap/replay.html), [update 32](../runs/ach-1094/result-capture-rescue-parallel-032/replay.html).
- Target destroyed without confirmation: [bootstrap](../runs/ach-1094/result-capture-regression-bootstrap/replay.html), [update 32](../runs/ach-1094/result-capture-regression-parallel-032/replay.html).
- Common successful Raid: [bootstrap](../runs/ach-1094/result-capture-common-raid-bootstrap/replay.html), [update 32](../runs/ach-1094/result-capture-common-raid-parallel-032/replay.html).

Diagnostics tests were observed failing before implementation. Focused controller tests now pass **29/29**; the full Python tool suite passes **256/256**. A four-episode, one-update smoke on frozen v7 exercises the selected actor, diagnostics, scheduling and fusion: 12,712 native ticks, 63 eligible actor samples, finite checkpoint and diagnostics, no nonfinite probability ratios. Its learned output is not used as the next campaign initializer. Independent read-only audits verified both overnight integrity and comparison aggregation, plus prepared-campaign readiness. Current Rust sources were not rebuilt or requalified in this review; the next campaign uses the previously qualified frozen v7 executable.

Frozen plans, 292 compact receipts, six full captures and the four-episode smoke are retained under `runs/ach-1094/`. The review consumed its declared 302 native-episode budget. No extended training, production promotion, commit or push occurred.
