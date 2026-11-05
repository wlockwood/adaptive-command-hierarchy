# ACH-1144 report: live campaign health audit

Written for: root (parent [ACH-1136](ACH-1136-contested-opening.md)). Read-only. I launched and stopped nothing, ran no World/native/Cargo, edited no product, tool, or frozen file, and made no git commit. New files: this report and `runs/ach-1144/audit.json` (machine-readable snapshot).

Target: `runs/hybrid-training-20261029T071530260550Z`. Times are UTC (PDT = UTC-7). Sample A is 07:45:08 (status) and 07:45:20 (processes). Sample B is 07:48:26 (status) and 07:48:34 (processes). Final status is 07:50:12-07:50:27. The A to B gap is about 3.3 minutes, not 60 s, because I was reading in between.

Reads were bounded: the top-level control files, `registry.json` (1.5 MB), the retention journal (2.2k lines), `final-process.json` for about 300 random job folders, `result.json` for 240 random rolled-out jobs, and `du -sm` of the run root plus its top-level subfolders. I did not scan the run recursively and parsed no trajectories or `experience.json` files. I hashed the 61 plan-listed and 11 batch-plan frozen files (about 7 MB).

## Verdict

The campaign is healthy as an operation. All of the following held at every sample.

- The controller is `running` with no failed jobs, no disabled branches, zero failure streaks and zero stalls.
- Every frozen input still matches its hash: 61 of 61 for the plan and 11 of 11 for the batch plan.
- The experience and byte accounting reconciles, apart from one in-flight race.
- The initial actor is exactly the declared warm-start actor.

Three things are worth knowing. They matter for future source and for how the overnight results are read, not for the frozen run.

1. Most candidates score below the initializer on the fixed panel (details below).
2. About 25% of finished rollouts (309 of 1,269 finished matches at 07:50) are discarded as stale. In a 120-job sample from the retention journal, a stale rollout averaged about 2x the ticks of a consumed one.
3. Every batch cycle leaves the 16-slot batch pool about 87% idle for about 68 s, gated by the tail of the previous candidate's evaluation.

## Elapsed time and slots

| item | value |
|---|---|
| start (`stop_at` minus 24 h) | 07:15:30 UTC (00:15:30 PDT) |
| elapsed at final status 07:50:12 | 2,083 s (34.7 min) |
| `seconds_remaining` | about 84,400 s (about 23.4 h) at 07:48 |
| configured slots | batch 16 + pipeline 16 = 32 |
| host logical processors | 32 (Win32_Processor) |
| `max_observed_slots` | 32 (never above configured) |
| `batch_workers` / `pipeline_workers` | 16 / 16 |
| `job_seconds` timeout | 1,800 |

Occupied slots against configured:

- **Pipeline:** occupied 16 of 16 at every sample. `state.active` held 12 rollouts and 4 evaluations at 07:44, with a continuous refill.
- **Batch:** 16 of 16 while the batch trainer ran. It showed 1 of 16 at the 07:42:25 status, during the inter-batch evaluation tail described below.

Process counts, from `Win32_Process`:

- Sample A, 07:45:20: 16 `ach-train.exe` pipeline processes (1 evaluate, 15 rollout) plus 1 batch trainer (pid 84984, started 07:42:55).
- Sample B, 07:48:34: 14 pipeline processes visible (a call raced a process exit) plus the batch trainer.
- Pipeline rollout and evaluate processes are single-threaded, so there are at most 16 plus the batch trainer's threads.

Native CPU, from `status.json` and `state.native_resources`:

| time | batch cpu-s | pipeline cpu-s | total |
|---|---|---|---|
| 07:42:25 | 13,826 | 21,628 | 35,454 |
| 07:48:26 | 17,851 | 25,770 | 43,621 |
| 07:50:12 | 18,846 | 27,132 | 45,978 |

- Average native CPU is 45,978 / 2,083 = about 22.1 cores of 32, or about 69%.
- The controller-reported `native_cpu_percent_of_slot_budget` read 46.3% (07:42), 77.9% (07:45), 80.6% (07:48). It is a live-job-inclusive figure whose denominator I could not reproduce. Treat the 69% above as the reliable average.
- The pipeline pool is near-saturated: sampled job `cpu_seconds / wall_seconds` is 0.87 for rollouts, 0.80 for evaluations and 0.86 for updates. The batch trainer averaged 12.3 cores in my CPU delta between samples A and B (1,725 to 4,114 cpu-s over 194 s, against 16 slots).
- Whole-machine CPU load read 100% at one instantaneous sample at 07:44, so the 32 logical processors are saturated when both pools are busy.

## Progress

| item | 07:42:47 | 07:45 | 07:48 | 07:50 |
|---|---|---|---|---|
| pipeline model version / updates | 25 / 25 | 26 | 28 | 30 |
| used episodes (32 per update) | 800 | 832 | 896 | 960 |
| used ticks | 3,566,365 | | 4,041,660 | |
| completed matches | 1,058 | 1,126 | 1,212 | 1,269 (960 used + 309 discarded, excluding queued) |
| discarded experiences | 258 | 271 | 290 | 309 |
| batch updates / completed batches | 3 / 3 | 3 / 3 | 3 / 3 | 3 / 3 |

- The pipeline makes one PPO update about every 1.6 min.
- The batch branch completed 3 batches of 256 episodes each, with 1.37M to 1.48M ticks each. Cycles are 529 s, 408 s and 430 s of trainer wall time, with 4.3M committed ticks.
- Batch best development scores were 608.4, 770.8 and 736.4. The batch dev success rate for batch 2 was 0.72.
- Those batch scores are on fresh sampled development cases and are not comparable to the fixed-panel scores below.
- `production_promoted` is false throughout.

## Batch tails and stall risk

Per-job wall times in a random sample of 300 job folders (all with exit code 0):

| kind | n | p50 | p90 | max |
|---|---|---|---|---|
| pipeline-rollout | 196 | 2.4 s | 47 s | 353 s |
| pipeline-evaluate | 80 | 1.4 s | 30 s | 90 s |
| batch-evaluate | 14 | 4.0 s | 26 s | 31.5 s |
| pipeline-update | 6 | 2.1 s | 2.8 s | 3.9 s |

The maximum observed rollout wall (353 s) is 20% of the 1,800 s timeout. The longest live process I saw was about 190 s of CPU. Stall risk is currently low: `consecutive_stalls` is 0 and no job has failed.

The inter-batch idle gap is a throughput finding, not a stall. Batch trainer `start`/`finish` times from `jobs/batch-batch-*`:

- Batch 0: 07:16:41 to 07:25:30.
- Batch 1: 07:26:41 to 07:33:29.
- Batch 2: 07:34:38 to 07:41:47.
- Batch 3: started 07:42:55.

Between each finish and the next start there is a gap of 71 s, 69 s and 68 s. In that window the 16 batch-evaluate jobs for the just-finished batch candidate run. Fifteen finish within about 30 s and one long case finishes about 62 to 65 s after the batch ended (wall 63 to 65 s; its job id is the 10th of the 16, i.e. case-0009). The next batch is a cost-16 job that needs the whole batch pool, so it waits for that last evaluation.

In that window about 15 of 16 batch slots are idle for about 65 s, roughly 975 slot-seconds per batch. That is about 13% of a roughly 9-minute cycle. Combined with trainer CPU/wall of 9.6 to 9.9 cores out of 16 over each batch (5,236, 3,958 and 4,145 cpu-s over 529, 408 and 430 s), the batch pool runs at about 54% of its theoretical cores.

## Pipeline experiences used and discarded

Reconciliation at 07:48:41 (all three identities close exactly):

- Completed matches: 1,212.
- Used episodes: 896 = 28 updates x 32.
- Discarded: 291.
- Ready (queued): 25.
- 896 + 291 + 25 = 1,212.

The retention journal lists 898 `consumed` and 292 `stale` intents against the status's 896 and 291. The journal runs ahead by one entry of each kind because the intent is written before the status snapshot, which I observed as a race and not a leak. Using the journal at 07:45:23: 832 consumed, 272 stale, 22 ready, summing to 1,126 completed matches.

Stale means the rollout completed against an outdated snapshot, per `run-hybrid-training.py:349` and `:357`. A rollout whose snapshot hash is no longer current at completion is retired as `stale` with its reason recorded, and so are ready items beyond the 32 selected for an update.

Waste measure, from a 120-job sample of each reason:

| reason | mean native ticks | mean `experience.json` bytes |
|---|---|---|
| consumed | 4,400 | 1.11 MB |
| stale | 8,740 | 2.32 MB |

- About 24.6% of finished matches are discarded.
- Stale rollouts are about twice as long as consumed ones, so by an estimate of 309 stale at about 8.7k ticks against 4,041,660 used ticks, about 40% of pipeline native work finished so far goes unused. This is an estimate from a sample, not an exact figure.
- Stale experiences also account for 632 MB of the 1.56 GB reclaimed at 07:45.

## Reclaimed versus retained bytes

Storage fields at 07:50:27 and the corresponding sanity checks:

| item | value |
|---|---|
| `reclaimed_bytes` | 1,787,104,327 |
| `retained_session_bytes` | 193,053,402 |
| `working_bytes` | 14,699,108 |
| `pending_delete_failures` / `pending_files` / `unreclaimable_jobs` | 0 / 0 / 0 |
| `backpressure` | false |
| `retained_bytes` / `eligible_bytes` | 0 / 0 |
| `remaining_session_bytes` | about 12.7 GB of 12.88 GB hard cap |
| `soft_bytes` | 4.29 GB |
| `free_disk_bytes` (D:) | about 18.37 GB; `minimum_free_bytes` is 10.74 GB |

- **Reclaimed matches the journal.** The journal's 1,104 intents summed to 1,556,927,010 B at 07:45:23 against status 1,554,725,170 at 07:45:08. Every intent was matched by a `deleted` entry except the in-flight ones. All 1,104 paths are `experience.json` and none is a duplicate.
- **Retained matches disk.** `du -sm` of the whole run root reads 206 MB against `retained_session_bytes` + `working_bytes` of about 208 MB. That includes about 80 MB `batch`, 58 MB `pipeline`, 43 MB `jobs`, 8.4 MB `candidates`, 7.0 MB `frozen`, 2 MB `panel`, 2.3 MB `requests` and 0.8 MB `retention`.
- **Reclaim is the dominant volume.** So far 1.79 GB was reclaimed against 0.19 GB retained, an order-of-magnitude saving, and the hard cap has ample margin.
- **Free disk on D: is falling and the cause is not this campaign.** `free_disk_bytes` went from 18.78 GB (07:42:25) to 18.37 GB (07:50:27), about 51 MB/min, while this campaign's own footprint (206 MB total) is flat. D: is shared with the dirty source tree, Cargo target dirs and other helpers' runs. If another writer sustains about 50 MB/min, the 7.6 GB headroom above `minimum_free_bytes` (where the campaign's own backpressure triggers) would last about 2.5 h. If the drop is a transient build, it will not matter. This is worth a watch, but the cause is unattributed and I did not investigate it further.

`runs/training-history` (the `history_root`) does not exist and `history_base_bytes` is 0, which is consistent with a first retention session. `case_cache` reports 0 archived bundles and 0 reclaimed bytes. Only `pipeline/case-history` holds bundle zips (about 0.4 MB each, 12 so far) with index files of about 38 KB.

## Initial actor provenance

| item | value |
|---|---|
| initial actor SHA-256 | `56b6ef1c65b3fb442c184dd5da4e7ae225c3cbdf81e02cc7febb9d1cae21bfe3` |
| source mode | warm start, `optimizer_state: fresh` |
| source campaign | `runs/hybrid-training-20261028T045757038550Z` |
| source candidate | `4e06138996242a35c9b26c6194b3e0556c1e4d9eea86a261d330ff388bf8d9bd`, pipeline version 45 |
| source panel identity | `32385ff8d07092ce1ce91b60e33f3a8580c03c00bf22027dd0cc06cff0f5dd98` |
| source mean score | 961.8308999443909, "best complete-panel learned actor in latest compatible completed lineage session" |
| feature schema | `ach-platoon-features-v3`, 76 inputs, hidden 8, 652 parameters |

I recomputed SHA-256 for four files and all four are the same value: the source candidate's `actor.json`, this run's registry candidate `1d581a4b...` (`candidates/.../actor.json`), `batch/frozen/initial-policy.json`, and `pipeline/models/version-000000/actor.json`. The batch `source-policy.json` has a different file hash (`80837b10...`) but identical `parameters` and `input_names`. The `--upgrade-platoon-policy` step wrote the initial policy as a byte-identical re-serialization of the source actor.

The v0 candidates in both branches are the initializer. Batch v0 (`1d581a4b...`) and pipeline v0 (`6bb97ffe...`) have different candidate ids but the same actor hash and the same per-case scores.

## Candidate full-panel scores versus the initializer, same panel

The panel (`panel_ids` case-0000 to case-0015: 12 train + 4 development) is identical to the previous campaign's panel. I compared `panel/manifest.json` file names and generation seeds with `hybrid-training-20261028T045757038550Z/panel/manifest.json` and all 16 match. The initializer's recomputed mean of 961.8309 equals the source campaign's stored mean to every printed digit, so scoring is reproducing deterministically across the two runs.

Scoring structure: each case scores about 1,020 to 1,034 on success and 18.9 on the one initializer failure, so one case flipping moves the mean by about 63.6 points. All 16 cases are scored for every candidate below.

Initializer: mean 961.83, 15 of 16 successes. The failing case is case-0010 (18.86 score, 2,400 ticks).

At 07:50, 32 of 34 registered candidates had a full 16-case panel result (one is evaluating at 15 of 16 and one is pending).

| version | mean | successes | failures |
|---|---|---|---|
| batch v1 / v2 / v3 | 834.23 / 834.50 / 898.15 | 13 / 13 / 14 | case-0005, 06, 10 / 04, 06, 10 / 06, 10 |
| pipeline v1 to v13 | 706.08 (v4) to 899.06 (v13) | 11 (v4) to 15 (v13) | case-0010 always, plus 04, 05, 06, 08 |
| pipeline v14 | 1025.46 | 16 of 16 | none |
| pipeline v15 to v17 | 896.79 / 834.60 / 896.89 | 14 each | |
| pipeline v18 / v19 | 960.98 / 961.22 | 15 | case-0010 only |
| pipeline v20 to v23 | 898.54 / 834.73 / 896.84 / 896.64 | 15 / 14 / 14 / 14 | |
| pipeline v24 to v28 | 769.35 / 707.59 / 833.0 / 768.61 / 768.8 | 12 / 11 or 12 | 04, 06 or 08, 10 |

Summary:

- 27 of 32 full-panel candidates are below the initializer by more than 2 points.
- Only pipeline v14 is above it: 1025.46 against 961.83, a delta of +63.63 on a 16-case panel, 8 wins and 2 losses by sign. All of the improvement is case-0010 flipping from failure (18.86) to success (about 1,033), a +1,014.7 swing. The other 15 cases move by 0.1 to 2.4 points.
- Pipeline v18 and v19 (960.98 and 961.22) land within 1 point of the initializer with the same single failure.
- `status.json` `comparison` reports the pipeline best as v14 at 1025.46 with success rate 1.0, against the batch baseline at v0 (the initializer), 961.83 with success rate 0.9375.
- Median pipeline v1+ candidate is 834.6. Worst is 706.08 (pipeline v4).

What this does and does not show:

- This is fixed-panel selection on exposed optimization data. The panel is 12 train and 4 development cases that are the same ones the initializer was previously selected on (a winner's-curse baseline: the initializer was chosen as best-of-lineage on this very panel, with panel identity `32385ff...`).
- It is not generalization, not a held-out result, and not promotion evidence. One case flip decides v14.
- It does show that the learner has not yet produced a robust improvement. Early updates regress the warm-started actor on this panel, and recovery is partial and noisy rather than monotonic.
- One plausible contributor is `optimizer_state: fresh` (the source optimizer state is not transferred) on a hand-selected best policy. I did not test this.

## Actionable issues for future source (the frozen run is not hot-swappable)

1. **Batch pool idle gap, about 13% of cycle.** Evaluation of the previous batch candidate gates the next batch (cost 16 needs every batch slot). Overlap the next trainer with candidate evaluation, either by reserving the evaluation slots outside the batch pool or by running those evaluations in the pipeline pool. Alternatively schedule evaluation cases longest-first (case-0009 at about 11,700 ticks is the long pole, about 63 to 65 s) so the tail shrinks. Evidence: `jobs/batch-batch-*` start/finish times and `jobs/batch-evaluate-*/final-process.json`.
2. **Stale rollout waste, about 25% of matches and about 40% of ticks (estimated).** Rollouts that finish after a newer snapshot are retired in full, and long episodes are far more likely to be stale. Consider cutting rollouts at a policy-lag bound, shorter or bounded rollout episodes, a bounded-lag importance-corrected PPO window, or scheduling long episodes earlier. Evidence: `run-hybrid-training.py:349,357`, the journal `stale` entries and the 120-sample tick means.
3. **Batch trainer CPU/wall of about 9.6 to 9.9 of 16 cores** across each batch trainer run, with a low-parallelism tail at the end of each batch. This is a straggler-bound parallel loop; the frozen `longest_estimated_work_first_v1` schedule is already on, so the remaining tail is likely the update or evaluation phase and the single longest episodes. `phase_activity` is `null` in `status.json` and `batch/status.json`, so no in-controller phase breakdown is available. Emitting it, or per-batch rollout/update/eval timing, would let the tail be attributed.
4. **Slot accounting is not observable.** `occupied_slots.batch` reports job count (1 during evaluations) while the batch job's cost is 16. `native_cpu_percent_of_slot_budget` swings 46% to 81% with an undocumented denominator. Report slot-seconds and wall-seconds per pool explicitly.
5. **Warm start from a single panel-selected actor with fresh optimizer state.** A warm start is not a baseline guard. Consider reporting paired per-case deltas against the initializer (done here by hand) and keeping a candidate-level rule for what counts as better than the initializer, such as a minimum number of non-initializer failures fixed or a held-out panel. This is a process, not an implementation, finding.
6. **Free-disk watch.** D: free space fell by about 400 MB in 8 minutes from unattributed writers. The controller backpressure threshold is `minimum_free_bytes` = 10.74 GB, leaving about 7.6 GB. Any heavy parallel build on D: during the 24-hour window could trigger backpressure and it should be coordinated, not guessed at.
7. **Minor.** The retention journal can run a few intents ahead of `status.json` for a moment. A consumer reconciling the two must tolerate a one-entry race, which is not a defect.

## Not examined

- Per-episode trajectories, `experience.json` content, or any trainer internals.
- Case archives (`training_case_cache.py`): `case_cache.archived_bundles` is 0 so far, and I only listed `pipeline/case-history`, which holds 12 bundle index/zip pairs.
- The batch branch's training internals (`report.json` was read only for summary scalars).
- Any attribution of the free-disk drop.
- Native CPU per episode or the number of simulated ticks per wall second.
