# ACH-858: matched reward training results

Status: DONE analysis, snapshot 2026-10-21 12:43:59 UTC. Owner: Codex results helper. No source/build/training changes or promotion.

Both matched 512-iteration campaigns finished, and both retain the identical initial iteration-6,479 model. Neither produced a selected learned improvement. This report freezes the 512 milestone; the coordinator is preparing same-binary continuation to 8,192 and will retain each arm's milestone artifacts under `milestone-512`. The separate older turn-aware continuation stopped on disk exhaustion after 937 persisted iterations; its iteration-54 selection is different but still needs ordinary replay qualification.

## Completed matched comparison

| Nominal Line campaign | Legacy | success_time_v1 |
| --- | ---: | ---: |
| Completed iterations | 512 | 512 |
| Completed episodes | 11,322 | 11,322 |
| Native ticks | 18,020,236 | 17,912,221 |
| Selected iteration | 0 | 0 |
| Selected development score in own reward scale | 1019.640857 | 1020.555535 |
| Approximate launch-to-final-report seconds | 572.86 | 576.71 |
| Episodes per wall second | 19.76 | 19.63 |
| Native ticks per wall second | 31,456 | 31,059 |
| Final update development success | 6/6 | 6/6 |
| Final update development ticks | 9,512 | 8,816 |

Wall measurements use process start through final report modification time, including initialization/baseline work. Both ran concurrently; this is not an isolated throughput benchmark. Per-row `elapsed_seconds` measures an update, not total campaign duration.

Neither campaign ever changed its incumbent. Both selected-policy files are byte-identical to their initial model, SHA-256 `8b744f4629313b99ff34705e6c55b9a6f1260edbcf6ae3176348cada46591995`. Their report parameters agree at runtime float32 precision. The different initial scores reflect different scoring contracts, not different behavior. Final-update tick counts are not selected-model improvements. Updates during both campaigns sometimes fell to 4/6 or 5/6 development success despite returning to 6/6 at iteration 512.

The unchanged model's ordinary Line raid pilots remain seed 31: 1,297 ticks/one loss; seed 43: 1,375/two losses. These are execution behavior from old weights, not learned gains caused by the new reward, and the extra seed-43 casualty versus Assigned remains a safety limitation. This analysis did not run new ordinary replay evaluations or held-out assessment/transfer.

## Parity and actual reward telemetry

All files in both frozen launch hash manifests match. Matched runner SHA-256 is `662077fdddc6abbe0f05807d608f02a17f4348026402b62e7779f7d6c2d0b4d0`; trainer is `3de1b9c54e5b3d119067272dd4d09907e5730464234620f9799098ae2372d21d`. Source archive SHA-256 is `12826711857eaf4bad589e1b840eb7bf3ba022663725652829ff86f48daa2918`, a working-tree snapshot based on precommit HEAD `13e149a95364b442402d323bc098408df4f92e09`.

The frozen initial model, scenarios, map, catalog and executables are byte-identical across arms. Only `ppo.json` and its receipt differ. After normalizing their separate frozen path roots, all PPO settings other than reward profile match: training/development seeds, seed 47, two workers, 512 iterations and hyperparameters. Reward-specific input fingerprints appropriately differ.

`success_time_v1` changes more than elapsed-time scoring. It credits survivors as `min(survivors, initial_combat - losses)`, applies the Withdraw retention gate to that credit, charges additional loss debt beyond the initial roster, and reduces the action penalty. Successful, actor/referee-agreed Raid/Withdraw episodes can additionally earn `B * (1 - first_success_tick / effective_window)`, where `B = 3 / max(initial_combat,1)`. Duration missions receive no time bonus. The reduced action penalty is capped at `B/4`; the Legacy cap is 3. These changes preclude describing this experiment as an isolated time-bonus ablation.

Native sampled Raid diagnostics prove the bonus is exercised, not just configured. At iteration 1, favorable open-road seed 19 records one loss, four credited survivors, survival credit 9.6, primary 1000, raid progress 20, time budget 0.6, time fraction 0.897222, actual bonus 0.061667 and action penalty 0.0798: total 1029.581867. At iteration 3, the same fixture seed 7 earns bonus 0.125 with time fraction 0.791667. Across all 512 updates, 2,002 sampled Raid episodes receive a positive assessed time bonus.

At the final new-profile update, development means are primary 1000, survival 9.714286, asset 2.666667, raid progress 6.666667, time bonus 0.116985 and action penalty 0.029040, totaling 1019.135564. Four of six episodes receive a time award. These are the final update's diagnostics, not the unchanged selected model's component breakdown.

## Older turn-aware continuation and process state

The separate legacy continuation uses the older frozen turn-aware runtime, no Line, initialized from iteration-520 model `bf5d63e032f07581a2a041488eb27292d8da9780ebe9a80e383c5001e6be37a1`. It is not a matched arm of the reward comparison.

Its report, checkpoint and last complete log row agree on 937 iterations, 20,672 episodes and 32,807,205 native ticks. Stderr reports `There is not enough space on the disk. (os error 112)` and log row 938 is truncated; no completion claim is appropriate. The only incumbent change is iteration 54: development 6/6, 8,834 ticks, score 1019.992571, selected SHA-256 `ba7555a767a2c378092c852f88aa2130fef538891250ccc327e705604e9fcde1`. The final persisted update is only 5/6, 10,255 development ticks. Selected survival/tick improvement requires ordinary verification before any recommendation beyond retaining the artifact. No original run was repaired or overwritten.

At 12:43:59 UTC, PIDs 74188 (matched Legacy), 75400 (matched success_time_v1), and 78100 (continuation) are all absent. Their `process.json` files still say `running`; those receipts are stale, and no training process among these three remains active. The interrupted continuation's rough launch-to-report throughput is 17.78 episodes/s and 28,223 native ticks/s over 1,162.41 seconds, not a completed-campaign benchmark.

## Next bounded training decision

The coordinator is preparing checkpoint continuation of both arms for another 7,680 iterations, totaling 8,192, using the exact frozen executables/config/source above and preserving the 512 milestone separately. Later Line/M1 source edits do not apply to this frozen comparison. Keep matched opposition/seeds/hyperparameters and record the continuation receipt explicitly. Record any new seed replication separately. Gate selected candidates on ordinary matched success, loss and timing controls before assessment/transfer. Additional iterations are an experiment, not evidence that convergence or safer behavior is guaranteed.

Evidence: [machine-readable 512 snapshot, hash checks, rows and sampled rewards](../../runs/ach-858/campaign-analysis.json), [analysis script](../../runs/ach-858/analyze.py). The full analysis snapshot preserves the observed milestone rows independently of later training; coordinator milestone destinations are [Legacy milestone-512](../../runs/advance-line-reward-comparison-2026-10-21/legacy/milestone-512) and [success_time_v1 milestone-512](../../runs/advance-line-reward-comparison-2026-10-21/success_time_v1/milestone-512). PID observations above apply only to their stated snapshot time.
