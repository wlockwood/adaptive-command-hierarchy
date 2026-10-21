# ACH-844: frozen motion runtime versus policy controls

Completed 12 ordinary episodes, with at most two concurrent processes, on `raid-ringed-nest` seeds 31 and 43. The physical842 runtime gives fixed Pincer one additional win, but does not improve fixed Direct's win rate. The geometric-headroom candidate wins both seeds under both runtimes; physical842 increases its losses by one unit in each seed and slightly increases completion time. These controls do not support either a uniform motion improvement or an explanation based entirely on the older learned policy's adaptation.

## Provenance and scope

- v10 executable: `runs/ach-838/frozen/ach-runner.exe`, SHA-256 `70a9d17e5d4d761d0621bdda46f400b75b5052a8629c2b0164bb71dc71d5c439`.
- Physical842-alone executable: `runs/ach-842/ach-runner.exe`, SHA-256 `a46b211f3b6f90a0f14a86b4d95ce33660a86f735d1f1bde103b5e736e6a29cb`.
- Source scenario: `examples/bar-formation-combat/development/raid-ringed-nest.json`, SHA-256 `5d0dd6b683c839d5d07ae343802bc2eec12392745184e72c4fdbff4a289a5c6f`.
- Candidate: `models/platoon/geometric-headroom-candidate-2026-10-20.json`, SHA-256 `fa41e63c6059ce75f621e6804f4e63afd346c91d0b61d7933babe0d005259b2a`.

Inputs were copied byte-for-byte under `runs/ach-844/snapshot`, preserving the scenario's relative catalog/map paths. Every spawned definition has no flight definition (`armart`, `armflash`, `armflea`, `armlab`, `armpw`, `armrock`, `armwar`), so the earlier 842 executable's lack of the subsequent explicit ground-eligibility hardening does not introduce aircraft into this comparison. Both executable hashes and all copied input hashes were checked again after execution and remained unchanged. The current target executable and ACH-843 source were not used.

Artifacts: [manifest](../../runs/ach-844/manifest.json), [exact commands](../../runs/ach-844/commands.json), [matrix](../../runs/ach-844/matrix.json), [verification](../../runs/ach-844/verification.json), [bounded harness](../../runs/ach-844/probe.py), ordinary replay directories under `runs/ach-844/episodes`, and 16 observer audit JSON files under `runs/ach-844/audits`. No source changes, training, assessment, transfer, or promotion were performed.

All runs use coordinated execution and learner side 0. Direct/Pincer are fixed platoon policy controls; candidate uses the copied model. The defending side also runs the selected runtime, so these are complete runtime comparisons rather than an attacker-only motion intervention.

## Full-episode results

Goal and actor completion agree in every row. Losses count the initial six combat units plus the recon Flea. Launches are native launch-event counter differences retained in replay, rather than combat orders or inferred damage. Target damage is the referee's `raid_target_damage_fraction`.

| Runtime | Policy | Seed | Goal / actor | Ticks | Losses | Target damage | Observed launches | AoE exposure (s) | Minimum pair distance |
|---|---|---:|---|---:|---:|---:|---:|---:|---:|
| v10 | Direct | 31 | fail / fail | 1980 | 6 | 21.96% | 105 | 0.00 | 107.17 |
| physical842 | Direct | 31 | fail / fail | 1980 | 5 | 21.96% | 106 | 0.00 | 107.17 |
| v10 | Direct | 43 | fail / fail | 1980 | 5 | 65.43% | 107 | 0.00 | 107.17 |
| physical842 | Direct | 43 | fail / fail | 1980 | 5 | 9.88% | 105 | 0.00 | 107.17 |
| v10 | Pincer | 31 | fail / fail | 1980 | 5 | 69.17% | 110 | 0.00 | 93.89 |
| physical842 | Pincer | 31 | win / complete | 1603 | 4 | 100% | 140 | 0.00 | 93.89 |
| v10 | Pincer | 43 | win / complete | 1429 | 4 | 100% | 136 | 0.00 | 97.88 |
| physical842 | Pincer | 43 | win / complete | 1489 | 4 | 100% | 141 | 0.00 | 97.88 |
| v10 | candidate | 31 | win / complete | 1327 | 1 | 100% | 185 | 0.87 | 69.43 |
| physical842 | candidate | 31 | win / complete | 1333 | 2 | 100% | 172 | 2.97 | 53.68 |
| v10 | candidate | 43 | win / complete | 1435 | 2 | 100% | 164 | 13.57 | 41.64 |
| physical842 | candidate | 43 | win / complete | 1459 | 3 | 100% | 188 | 5.27 | 50.05 |

All 12 episodes exit successfully, with zero rejected commands and zero completion disagreements. No launch-counter resets occur. The failed Raid episodes reach the 1980-tick deadline; their actor reason is `evidence_unavailable`. No failure is relabeled as success because it dealt partial target damage.

Pincer win rate is 1/2 to 2/2; Direct remains 0/2. Candidate remains 2/2, but its total losses rise from 3 to 5. Pincer43 is 60 ticks slower with equal losses. Direct43's substantial damage regression shows that improved travel behavior in one encounter does not imply improved objective pressure throughout the episode. These two seeds establish observed differences, not a population success-rate estimate.

## Matched horizon, seed 31

Each comparison ends at `min(v10_end, physical842_end)` and includes tick 0. AoE exposure is time during which a radius-37.5 disk can contain at least two same-side unit centers; it is a geometric opportunity measure, not measured splash damage. Minimum distance uses same-side unit centers.

| Policy | Horizon | Metric | v10 | physical842 |
|---|---|---|---:|---:|
| Direct | 0..1980 | AoE exposure seconds | 0.000 | 0.000 |
| Direct | 0..1980 | Minimum pair distance | 107.173 | 107.173 |
| Direct | 0..1980 | Observed launches | 105 | 106 |
| candidate | 0..1327 | AoE exposure seconds | 0.867 | 2.967 |
| candidate | 0..1327 | Minimum pair distance | 69.434 | 53.678 |
| candidate | 0..1327 | Observed launches | 185 | 170 |

For candidate31, physical842 loses Pawn `4294967300` at tick 1236's last retained observation, while it survives to completion under v10. Its matched launch total falls from 60 to 38. Flash launches rise 65 to 69 and the other Pawn 32 to 34, so the aggregate reduction is not universal firing suppression. Physical842 records two additional launches after the matched horizon, reaching 172 in its complete episode.

The saved [candidate plan observations](../../runs/ach-844/candidate-plan-observations.json) contain only logged `platoon_plan` event observations; counts are emitted events, not dwell time or neural evaluations. Candidate31 requests the same Direct/Screen switch sequence in both runtimes: Direct0, Screen60, Direct138, Screen198, Direct858. Both later enter engaged Direct at1038. The early Direct commit stage begins139 under v10 and149 under physical842. Thus this candidate31 outcome cannot be explained by a different late Screen request like the older C1 pilot's; motion, state, executor and opposing runtime interactions still matter. Candidate43 does have different observed switch timings, so policy feedback can also affect comparisons.

## Interpretation and limits

The learned candidate successfully combines plans where fixed Direct fails; a single fixed plan is not an adequate proxy for the learned controller. Conversely, Pincer31's improvement demonstrates that physical forecasting can help without learned policy adaptation. Candidate31's worse matched packing and extra casualty establish that physical842 also has a policy/trajectory-dependent downside. Candidate43 improves aggregate packing and emits more launch events while still losing an additional unit. Retain these dimensions separately when judging a repair.

Replay launch totals are sums of positive differences in per-mount cumulative `shots_fired` counters. They measure actual native launch events, with one event potentially emitting multiple projectiles or damage pulses. A final launch between the last retained snapshot and removal may be unavailable. All these replays have counters and no resets; no hidden firing events were invented. AoE audits include the recon unit and are all-episode geometry, not enemy-fire-weighted exposure.

This is one existing development geometry and two seeds. The comparison makes no training, curriculum, candidate promotion, aircraft, or broad battlefield quality claim. The results support continuing the separate order-only/physical-only ablations and checking actual objective pressure and casualties alongside early pass clearance; they do not justify accepting the physical runtime solely from its earlier artillery clearance improvement.
