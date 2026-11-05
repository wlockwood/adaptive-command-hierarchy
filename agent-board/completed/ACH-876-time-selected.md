# ACH-876: first selected success-time model qualification

Status: DONE bounded ordinary qualification, 2026-10-21. Owner: Codex campaign-results helper. No promotion.

The matched success_time_v1 campaign's iteration-2,217 selection wins 10/10 ordinary cases versus its initializer's 8/10 in the exact frozen old-Line runtime. It improves development raid timing and fixes both favorable training failures. It also adds a casualty on moderate seed 19, so it is not uniformly casualty-safe. This is the first changed selected model from that new-profile campaign, not the latest training actor and not a result under the current corrected-Line source.

## Consistent selected snapshot

At 2026-10-21 13:42:25 UTC, captured complete `best-policy.json`, `report.json` and `checkpoint.json` bytes from `advance-line-reward-comparison-2026-10-21/success_time_v1`. Report and checkpoint agree on 3,764 completed iterations, best iteration 2,217 and best development score 1020.8618377425042. Best-policy parameters match report `best_model` and checkpoint `best_actor` exactly at runtime float32 precision; checkpoint's latest `actor` differs.

Selected model SHA-256: `0d18f949db24ef0f8397e601aa8173b22a31947a91a19106a1d9506d9ccf6463`. Initial geometric-6,479 policy: `8b744f4629313b99ff34705e6c55b9a6f1260edbcf6ae3176348cada46591995`. Exact snapshot hashes and bytes are retained in this task's evidence directory. The active training run was never modified.

## Matched ordinary replays

Each cell shows episode ticks / losses. Both models achieve actor/referee-agreed retained goals except the two initial favorable cases marked failed.

| Frozen ordinary case | Seed | Initial geometric 6479 | Selected iteration 2217 |
| --- | ---: | ---: | ---: |
| Development defend eastern factory | 31 | 1,800 / 0 | 1,800 / 0 |
| Development defend eastern factory | 43 | 1,800 / 0 | 1,800 / 0 |
| Development raid ringed nest | 31 | 1,297 / 1 | 1,111 / 1 |
| Development raid ringed nest | 43 | 1,375 / 2 | 1,129 / 1 |
| Development withdraw southwest column, formation128 | 31 | 1,350 / 0 | 1,350 / 0 |
| Development withdraw southwest column, formation128 | 43 | 1,350 / 0 | 1,350 / 0 |
| Training favorable open-road raid | 7 | 1,800 / 1, failed | 1,273 / 1 |
| Training favorable open-road raid | 19 | 1,800 / 0, failed | 1,423 / 1 |
| Training moderate crossfire raid | 7 | 1,729 / 1 | 1,507 / 1 |
| Training moderate crossfire raid | 19 | 1,603 / 1 | 1,495 / 2 |

All twenty runs have zero rejected actions and zero actor/referee completion disagreements. Resolved opponents match in every pair; executable and embedded build identities match exactly within all pairs.

Development remains 6/6 while its two raids improve by 432 ticks total (2,672 to 2,240), with losses decreasing three to two. Moderate training raids improve by 330 ticks total, but seed 19 adds one casualty. Favorable seed 19 changes from a zero-loss failure to a one-loss victory; it is a changed success/casualty trade, not a casualty-neutral win.

Overall selection totals 10/10, seven losses and 14,238 episode ticks versus initial 8/10, six losses and 15,904 ticks. That aggregate includes two failed controls and is not used as a matched-success speed percentage. Restricted to the eight cases both models win, selected ticks decrease from 12,304 to 11,542 (6.19%), with total losses unchanged at five but redistributed across cases.

## Objective destruction clocks

The ordinary frozen summary does not serialize the training `SuccessClock`. Measured an observer-only clock from every referee replay frame: first tick when the initially alive named target becomes absent or has nonpositive health. This is distinct from episode completion/actor polling.

| Raid | Seed | Initial target nonliving tick | Selected target nonliving tick |
| --- | ---: | ---: | ---: |
| Ringed nest | 31 | 1,293 | 1,110 |
| Ringed nest | 43 | 1,373 | 1,123 |
| Favorable open road | 7 | not destroyed | 1,270 |
| Favorable open road | 19 | not destroyed | 1,422 |
| Moderate crossfire | 7 | 1,726 | 1,502 |
| Moderate crossfire | 19 | 1,599 | 1,494 |

These clocks confirm earlier actual objective destruction in all four successful Raid pairs, rather than merely a change in post-kill episode termination. Native cumulative launch counters show five of six original main units fire on ringed-nest seed 31: the second Pawn records zero launches. All original main units fire in the other five selected Raid runs. Launch events do not establish damage attribution or casualty safety.

## Source, reward and scope limits

Used only the campaign's original frozen runner `662077fdddc6abbe0f05807d608f02a17f4348026402b62e7779f7d6c2d0b4d0` and unchanged frozen cases/map/catalog. Its shared source archive SHA-256 is `12826711857eaf4bad589e1b840eb7bf3ba022663725652829ff86f48daa2918`. This is the earlier nominal Line implementation with flattened Pincer treatment, not the later corrected Line/M1/Pincer source. No execution, mask or opposition overrides were added; only side 0's learned model differed.

All original launch-manifest hashes match before and after qualification. Twenty full ordinary episodes ran with at most two native workers. Free space decreased from 2,922,627,072 to 2,036,232,192 bytes, remaining above 1 GiB. All full replays and invocation receipts are preserved, with no active-run files repaired or rewritten.

The success_time_v1 profile changes casualty credit and action cost as well as adding the bounded completion-time bonus. These results therefore do not isolate pure time-bonus causality. The model was selected on development cases; replaying those cases is verification, not independent held-out evidence. Training-positive controls expose the moderate-seed-19 casualty regression. No assessment or transfer cases were inspected, no current-source transplant was tested, and no model/default was promoted.

Evidence: [selected snapshot/hash receipt](../../runs/ach-876/snapshot-receipt.json), [selected policy](../../runs/ach-876/snapshot-best-policy.json), [report](../../runs/ach-876/snapshot-report.json), [checkpoint](../../runs/ach-876/snapshot-checkpoint.json), [paired outcomes and target clocks](../../runs/ach-876/paired-results.json), [selected native launches](../../runs/ach-876/selected-native-launches.json), [qualification script](../../runs/ach-876/qualify.py).
