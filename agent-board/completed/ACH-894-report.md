# ACH-894: completed matched reward campaigns

Status: DONE read-only completion audit, 2026-10-21. Owner: Codex campaign-results helper. No new native evaluations, source/build/Git changes or active-run modifications.

Both frozen old-Line reward arms have completed 8,192 iterations in their persisted artifacts. Legacy still selects its initializer; success_time_v1 still selects iteration 2,217, already qualified under ACH-876/877. Recorded continuation PIDs are absent, but their exit codes were not captured and are not inferred to be zero. The separate turn-aware Assigned campaign remains active and is reported as a live snapshot only.

## Coherent final artifacts

| Matched old-Line arm | Legacy | success_time_v1 |
| --- | ---: | ---: |
| Completed iterations | 8,192 | 8,192 |
| Completed episodes | 180,282 | 180,282 |
| Native ticks | 287,430,979 | 286,506,789 |
| Selected iteration | 0 | 2,217 |
| Best development score, own reward scale | 1019.640857 | 1020.861838 |
| Incumbent-change iterations | none | 2,217 only |
| Final report timestamp, UTC | 15:04:54.187715 | 15:04:42.964573 |

For each arm, report and checkpoint agree on completed iterations, episodes, ticks, best iteration and best score. The selected policy matches report `best_model` and checkpoint `best_actor` at runtime float32 precision. History contains exactly 8,192 valid rows, sequential iterations 1..8,192 without malformed/truncated lines. The final row matches the completed counts and selection and has ETA zero; continuation stdout reaches `8192/8192`. Both initial and continuation stderr logs are empty. All saved milestone-512 files still match their continuation receipt hashes.

Legacy selected SHA-256 remains `8b744f4629313b99ff34705e6c55b9a6f1260edbcf6ae3176348cada46591995`, byte-identical to the initializer. Success-time selected SHA-256 remains `0d18f949db24ef0f8397e601aa8173b22a31947a91a19106a1d9506d9ccf6463`, identical to the ACH-876 selection. No new selected-model replay evaluation is necessary to describe this unchanged final selection, and none was run by this task.

At 15:07:21 UTC, exact continuation PIDs 68616/80568 and original 512-run PIDs 74188/75400 are absent. The old `process.json` running labels are stale receipts. Completion is supported by the coherent terminal artifacts above, not by process disappearance. Exit status remains unobserved.

## Frozen identity and matching-input proof

Every file in both launch SHA-256 manifests matches its recorded bytes. Both arms use runner `662077fdddc6abbe0f05807d608f02a17f4348026402b62e7779f7d6c2d0b4d0`, trainer `3de1b9c54e5b3d119067272dd4d09907e5730464234620f9799098ae2372d21d`, and shared source archive `12826711857eaf4bad589e1b840eb7bf3ba022663725652829ff86f48daa2918`. Embedded training build identity is ACH `f81e559b9ea5c02b`, MiniBAR `6425aad742f1fb46`.

Initial weights, scenarios, map, catalog and executables are byte-identical across arms. Only frozen `ppo.json` and its receipt differ. Normalized final report configurations match except reward profile and their separate frozen path roots. They share seeds, opponent, motion settings and hyperparameters. The frozen config retains its original 512-iteration launch budget; each recorded exact optimizer continuation adds 7,680 iterations, and final checkpoint/report configuration records 8,192. No config was rewritten by this audit.

The separate reward input fingerprints, complete config hashes, file checks, final artifact hashes and continuation commands are retained in the receipt. Own-scale development scores must not be treated as directly comparable behavior scores: success_time_v1 also changes casualty credit and action cost, alongside its bounded time bonus. This is not an isolated time-bonus ablation.

## Timing window and throughput

| Approximate wall measure | Legacy | success_time_v1 |
| --- | ---: | ---: |
| Sum of initial-512 and continuation running segments | 8,962.28 s | 8,954.87 s |
| Episodes per segment-wall second | 20.116 | 20.132 |
| Native ticks per segment-wall second | 32,071 | 31,995 |
| Initial launch through final report, including pause | 9,626.30 s | 9,614.81 s |
| Pause between segments | 664.02 s | 659.94 s |

These windows use recorded process starts and report modification timestamps, include initialization/baselines, and exclude the between-segment pause only in the first three rows. Both arms ran concurrently with other workspace activity; these are observed campaign throughputs, not isolated performance benchmarks. Per-history-row elapsed time is not total campaign wall time.

## Scoped result and separate live campaign

This final pair belongs to the original nominal Line/flattened-Pincer runtime. It does not include later corrected-Line, mask or separated-transit source. ACH-876 already showed the unchanged selected 2,217 policy reaches 10/10 ordinary goals versus initializer 8/10 in that exact old runtime, with a moderate-seed-19 casualty regression. ACH-877 separately showed that transplanting it into current nominal Assigned wins 10/10 but regresses time/losses against C1. This audit adds no new gameplay qualification and implies no promotion.

The third `turn-aware-success-time-ppo-2026-10-21` campaign was coherently observed at 15:06:54 UTC: 6,701 iterations, 147,480 episodes, 233,631,218 native ticks, best iteration zero and selected SHA-256 `bf5d63e032f07581a2a041488eb27292d8da9780ebe9a80e383c5001e6be37a1`, unchanged from its turn-520 initializer. At 15:07:21, PID 35180 is active with exact image path in that campaign's `frozen/ach-train.exe`, SHA-256 `53ed3875e2e98fef34190700b9cad5ca248012ab23617f72a7f8248ca466ee85`, and matching recorded start time. This is separate Assigned turn-aware training with different source/initializer, not a third matched reward arm. No wait for its completion was performed.

Evidence: [completion/config/hash/history receipt](../../runs/ach-894/completion-receipt.json), [exact PID/image audit](../../runs/ach-894/process-audit.json), [read-only audit script](../../runs/ach-894/audit.py). Existing run files remain untouched; only this task's receipt/report artifacts were written.
