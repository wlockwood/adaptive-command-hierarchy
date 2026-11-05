# Adaptive opening and builder work results

The opt-in Armada opening now selects power from source map wind, clusters early power under one source LLT, continues factory production and allocates spare builders to safe funded assistance, repair and useful observed reclaim. This is a deterministic baseline with a recorded temporal fitness contract. No opening optimizer or extended training was started.

The frozen final runner is `runs/ach-1123/ach-opening-acceptance.exe`, SHA256 `ca958aeb9895d30001be0e057a08870402e04b40b682cf9cbb91a32a55e74fff`. Native utility patch: [minibar-builder-utility.patch](../patches/minibar-builder-utility.patch). It was applied to the sibling MiniBAR checkout; a fresh installation must apply this after the existing opening protocol patch. Defaults retain legacy repair costs; the opt-in opening declares current BAR zero metal / zero energy repair, consuming build time.

## Final five-minute cases

All six sides completed the initial construction/production plan through tick9000, with zero rejected native actions and zero unresolved jobs. Follow-on production remains bounded by cash, lifetime investment and the five-minute horizon; censored tail jobs are not counted as initial-plan failures. These small deterministic cases establish integration, not learned superiority or statistically reliable win rates.

| Map wind | Initial power after first mex | Later top-up | Replay |
| --- | --- | --- | --- |
| 0 / 0 | 2 solar | 2 solar | [No-wind replay](../runs/ach-1123/no-wind-final/replay.html) |
| 0 / 20 | 1 solar + 2 wind | 3 wind | [Variable-wind replay](../runs/ach-1123/variable-wind-final/replay.html) |
| 20 / 20 | 1 solar + 1 wind | 2 wind | Compact results only |

All final power/mex footprints retain one source LLT coverage and line-of-fire solution, factory/exit reservations and placement gaps. Actual source LLT nominal range is430. Wind eligibility uses BAR arithmetic mean>=5, expected generation uses BAR lookup/fallback capped25, and MiniBAR wind coefficient is normalized1. The0..20 map produces14.9 expected energy per active turbine, not25 times map wind. Gusts are not simulated.

## Useful work and remaining inefficiency

| Case | Side | Productive builder-seconds | Travel builder-seconds | Unassigned builder-seconds | Reclaimed M | Native repaired HP |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| no-wind-final | 0 | 193.7 | 220.5 | 110.4 | 50 | 137.7 |
| no-wind-final | 1 | 166.2 | 111.8 | 247.4 | 50 | 0.0 |
| variable-wind-final | 0 | 124.3 | 147.6 | 253.0 | 0 | 0.0 |
| variable-wind-final | 1 | 124.3 | 96.6 | 220.7 | 0 | 0.0 |
| high-wind-final | 0 | 162.9 | 290.0 | 76.0 | 50 | 172.4 |
| high-wind-final | 1 | 108.6 | 144.7 | 275.1 | 64 | 0.0 |

Both no-wind sides reclaimed50metal; live repair and additional construction are observed. The separate registered synthetic protocol proved actual zero-stock repair, feature-only reclaim metadata, resource payout/removal, and faster assisted construction in one physical world. Energy reclaim was mechanically proved there; full openings had sufficient energy and correctly did not reclaim trees merely to look busy.

Productive capacity is a conservative target-progress/eligible-task clock, not an exact allocation of fractional nano work: native enabled/powered state, task and build range are checked; a final completion interval may be omitted. Assigned work is explicitly distinguished from proven progress in the replay. The native aggregate repair counter can overcount simultaneous workers when healing reaches the health cap; it is diagnostic, not a fitness channel.

Idle time remains material. Unidentified contacts currently make utility selection fail closed across the actor view; spare builders also have no reason to spend into full banks or accelerate unaffordable work. Commander travel can increase when chasing wrecks or doing useful field repair. This iteration does not claim to have solved economic scheduling or whole-opening travel minimization. The compact planner travel estimate covers the mex/power/LLT subsequence, excluding interleaved factory/radar jobs and utility. [ACH-1125](../agent-board/completed/ACH-1125-builder-efficiency.md) defines the follow-up.

## Temporal fitness and resource accounting

Physical-tick acquisition/overflow integrals credit the same useful metal or energy earlier. Active completed mobile combat contributes nominal DPS-seconds and surviving HP-seconds, beginning the interval after release; incomplete units and a release exactly at the horizon earn no instantaneous army bonus. Starting stock, transfers and refunds are excluded. Native pool.generated includes reclaim deposits, so producer income plus separately recorded reclaim must reconcile to acquired totals; reclaim is never fabricated as producer income.

Optional `temporal_scoring` exposes four declared normalization/weight channels and records every weighted component plus total. Example scales are300000metal-seconds,300000energy-seconds,30000DPS-seconds and300000HP-seconds, unit weights, explicitly fixed before final acceptance. These are baseline scales, not fitted weights or a claim that nominal DPS/HP exactly measures combat strength. The existing platoon learner/reward is unchanged. [Scorecard](../runs/ach-1123/scorecard/report.md) reports the measured vector.

## Verification and retained failures

Focused verification:41Rust checks/tests (including one registered native utility episode),18Python tests,16Node opening-panel tests; all-target compilation for ach-core,ach-minibar,ach-runner. The wind exporter reproduces the checked-in source bytes. Actual Edge playback and six sought frames were checked; historical utility rows hide future assignments and final metrics appear only at the horizon. Browser and scorecard perform zero native calls.

The prospective12-call/3-capture-attempt budget is exhausted and unchanged. Failed calls2,7,8,9 remain on record: solar source represents generation as negative upkeep; reclaimed deposits were missing from reconciliation; two wind layouts initially lost all feasible LLT positions during greedy pruning. Final corrections have pure source regressions for both sides and all three wind cases; calls10-12 passed. Capture2 failed before producing frames, so only two full replays were retained. No retries were hidden or relabeled.

Deferred fidelity: source death explosions/chain damage, gust-dependent reliability/storage, mature-base cluster/spread decisions, richer economic construction choices, safe local bounds for unidentified threats, and learned work/travel allocation.
