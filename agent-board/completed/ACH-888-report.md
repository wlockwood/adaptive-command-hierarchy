# ACH-888: matched positive-Raid timing warmup

Status: **COMPLETED at 512 iterations per arm; ordinary qualification rejected both selected policies.** No usable faster-safe candidate or promotion/default change. The startup observations below remain historical receipts; the two processes are no longer available.

Owned changes: new `examples/bar-efficiency/ppo-success-time-positive.json`; new `runs/positive-timing-comparison-2026-10-21/{legacy,success_time_v1}` bundles/training outputs; own `runs/ach-888/` launcher, process verifier, read-only actor preserver and receipts; this report. Existing campaigns, source, optimizer/checkpoints, board index and Git staging/commits were not changed.

## Completion update from ACH-890

Both checkpoint/report/final history rows agree on512 iterations and5166 episodes. Legacy completed7597169 native ticks and selected iteration493 (policy SHA-256 `096f3b3b3a2815d130b92a247b2a04b6fdad4a0ee9dce68375b8ad5607fc3e3b`, raw best dev1019.9819047619047); success_time_v1 completed7708298 native ticks and selected448 (SHA-256 `222d69dfd2a1ba3eaa6911758a4eaf6a1a84b5242ead2379825b8d8dded47d55`, raw best dev1020.8525440917107). Each arm preserved33 raw actors. The image-checked processes are now unavailable; their exit codes were not recoverable and are not inferred as0. Empty stderr and coherent completed artifacts establish the bounded completion observation.

[ACH-890 qualification](ACH-890-report.md) ran both selections and fixed16-raw fallback cohorts against ordinary formation232 Off reference cells. Legacy493 fails both favorable Raid goals. The new-profile selection adds casualties in three positive cells and is slower in total Raid first-success time. Only each arm's rawiteration0 fully passes safety, exactly matching the initializer rather than improving it. No candidate is nominated, no full replay has been captured for new weights, and no campaign was resumed/extended.

## Exact setup

Both fresh PPO arms start from formation232, SHA-256 **`a4069e0c50c418245fef5e3202a4ce3bae2c83afeca4e097112c38ba1fb67b68`**. Native mode is nominal prediction, Assigned, stable ordering, All plans, surround_transit Off, ordinary coordinated execution, original side-one opposition. Only the two original positive training Raid scenarios are sampled: favorable open road and moderate crossfire, seeds7/19. The three original development scenarios remain Defend eastern factory, Raid ringed nest, and Withdraw southwest column formation128, seeds31/43. Original goals, deadlines, rosters, unit statistics, map, catalog and opposition remain unchanged; the prior hard Raid cases are not rewritten or relabeled.

Both arms use **512 iterations, one worker each, PPO RNG seed67**, hidden8, epochs4, batch64, actor learning rate0.0003, critic rate0.001, gamma1, GAE lambda1, entropy0.01, clip0.2, diagnostics enabled, and identical model/native inputs. Legacy omits the default `reward_profile`; the other arm sets `success_time_v1`. The complete config/resource/model/executable parity preflight was written before either process launched: [matched-preflight.json](../../runs/positive-timing-comparison-2026-10-21/matched-preflight.json).

Each arm contains its own byte-verified frozen executables and source archive/receipt from ACH-882:

- Trainer SHA-256: **`a2ab83c5b03afa9fda8889ee966725c53b22197d7b68091722cbd27473582d7d`**.
- Runner SHA-256: `ac3d4cf67439f7b62f161dd75eca3ed0b65274d260315df9a001b60287355100`.
- Source archive SHA-256: `ee98440f0c07fe13f6b06008cb3f36fed64487060df4da4b0a71ae5cf1e1e944`.

This is the frozen v1 binary, before Claude's separate opt-in guard repair. Live source changes cannot alter these runs. Resume, if later requested, must use these same frozen executables/config/inputs.

## Startup and progress proof

The children were launched with Windows `CREATE_NO_WINDOW`, redirected stdout/stderr, and checked executable-image paths plus exit code259. Legacy PID **30500**, success_time_v1 PID **77112**. The independent read-only preserver PID is **23200**. These PIDs are observations, not durable identities; the verifier compares the actual process image every poll.

The immutable [startup-verification.json](../../runs/ach-888/startup-verification.json) records the exact check time and:

| Arm | Committed iterations | Completed episodes | Native ticks | Raw best iteration | Own-profile best dev score | Preserved actors |
|---|---:|---:|---:|---:|---:|---:|
| Legacy | 175 / 512 | 1796 | 2601984 | 170 | 1019.783905 | 11 |
| success_time_v1 | 170 / 512 | 1746 | 2606463 | 0 | 1020.282592 | 11 |

Both image-verified trainer processes and the preserver were running; all three stderr logs were empty. Later progress is in [live read-only status](../../runs/ach-888/status.json), and each arm retains its exact launch/process receipts, history, stdout/stderr, best policy, report and checkpoint.

Both initial greedy incumbents were iteration0, with own-profile development scores **1019.4638095238096** Legacy and **1020.2825917107583** success_time_v1. Their differing scales are reward contracts, not behavioral evidence. The first updated greedy evaluations remain 6/6 development success in both arms. Scripted initial baseline behavior/counts are exactly equal between arms after removing reward score/components. The preserver captured iteration0 in both arms; each parsed actor equals its byte-frozen formation232 initializer.

The already-qualified ACH-882 formation232 Off controls establish the known initializer wins10/10 under the frozen source: favorable Raid7/19 first-success991/991 with losses1/1; moderate Raid7/19 first-success1278/1311 with losses2/1; development Raid31/43 first-success1208/1212 with losses2/2. Defend/Withdraw both win at zero losses. These are reused identified controls, not newly generated warmup-policy results. Moderate7's two casualties remain a known limitation.

## Preservation and invariants

`runs/ach-888/preserve_actors.py` observes only these two process receipts. It records at most one raw actor per 16-iteration bucket, validates exact Windows PID image/exit state, checks a 512 MiB free-space threshold before saving, and stops after both matching processes exit. The initial launch required over 1 GiB free. It does not write campaign files or alter selection/RNG/optimizer.

Each preserved model is the **exact JSON actor-object substring from one atomically read checkpoint**, preserving its original floating-point text rather than re-encoding weights through Python. Its receipt includes capture time, committed iteration, model/checkpoint/launch SHA-256 and explicit raw/unqualified status. Startup verification confirmed capture in later buckets and all archived actor hashes. The startup check also freshly verified frozen input/executable/source hashes, original source recipe/scenario/resource/model hashes, matched config parity, and byte-identical source archives.

## Interpretation and next boundary

This warmup tests rewards where the starting greedy policy can already complete the two training Raid cases. It does not establish learning efficiency, cleaner formations, safer movement, convergence or transfer. A raw development best change (Legacy iteration 170 at the startup verification) is **selection telemetry only**; sampled pre-update training rewards and updated greedy development scores describe different actors/behaviors. Raw snapshots remain unqualified until ordinary matched goal, casualty and first-success timing checks.

The profile comparison is not a pure timing-bonus ablation: success_time_v1 also credits authoritative casualties, applies excess-loss debt/Withdraw qualification, and reduces the action penalty. Existing original hard Raid cases remain negative report-only controls for later bounded qualification; no transfer/assessment inputs were inspected. No model is promoted, no frozen previous run is resumed/modified, and no full replay qualification of new weights has occurred.
