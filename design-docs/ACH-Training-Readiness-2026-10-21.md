# Training readiness handoff — October 21, 2026

**Results update — October 22:** the integrated recovery option passed qualification, and both optimizer seeds completed the bounded 64-generation campaign: 26,136 optimization episodes. Its fastest policy reached six-Raid time 6,676 with six losses, but fresh diagnostics exposed a westbound regression. A subsequent broader two-seed study completed 30,520 episodes; its selected policy passes all 40 exposed/stress cases, reaches six-Raid time 6,669 with the same six losses, and reduces expanded optimization losses from 35 to 34. Both starting and selected policies pass eight separately held-out cases with identical outcomes. That evaluation set is now consumed. See the [current results](ACH-Diverse-Training-Results-2026-10-22.md); no automatic day-scale extension or production promotion. Do not relaunch the completed [original campaign](../agent-board/completed/ACH-1007-supported-tempo-campaign.md).

The remainder records the October 21 handoff and is historical; the readiness update above supersedes its earlier pending status.

This records where work stopped on October 21. The existing default implementation was left unchanged, and no longer training campaign was launched. The next step is to integrate and validate the experimental recovery option before starting more training.

References such as **ACH-1008** are agent-board task IDs. They identify work and evidence; they are not software versions or numeric parameters.

## What is ready

Constrained evolution-strategy training produced an improved platoon policy. Two independent optimizer seeds, 67 and 73, reproduced the same results on the ten original cases:

- Total first-success time across the six raids fell from 7,077 to 6,819 simulation ticks.
- Total losses across the ten cases fell from eight units to six.
- Every original mission-success and casualty requirement still passed.

The experimental model is [safe-tempo-review-2026-10-21.json](../models/platoon/safe-tempo-review-2026-10-21.json). These cases have been used repeatedly during optimization; this does not establish performance on unseen scenarios.

## What the recovery experiments showed

The original firing-station search sometimes leaves a unit idle even though a legal firing position exists. Broadening that search unconditionally caused extra casualties, so that prototype was rejected.

A subsequent prototype permits additional station recovery only when a teammate already has useful firing range on the current enemy focus. It preserves all original casualty and mission-success requirements. However, its timing depends on the policy:

| Policy                 | Six-raid ticks before recovery | Six-raid ticks with supported recovery | Result                                            |
| ---------------------- | -----------------------------: | -------------------------------------: | ------------------------------------------------- |
| Older initializer      |                          7,077 |                                  7,193 | Slower; fails the default-integration requirement |
| Improved review policy |                          6,819 |                                  6,777 | Faster, with unchanged losses                     |

The prototype was therefore **not integrated as the default**. The two modified source files were restored to the [last qualified implementation](../agent-board/completed/ACH-995-constrained-tempo-integration.md). The [native comparison report](../agent-board/completed/ACH-1005-supported-recovery-native.md) retains both results.

Matched replay inspection confirms a useful participation change: the previously idle Pawn fires 19 shots and survives at full health. In the Ringed scenario, both simulations remain identical through tick 960, when that Pawn joins the fight. The Moderate scenario finishes 42 ticks sooner with unchanged losses and survivor health. The existing 45.11-unit close pass before engagement remains unresolved. See the [participation replay report](../agent-board/completed/ACH-1010-supported-participation-replay.md).

Those replay files are under `runs/ach-1010`. They were recorded using the supported-recovery prototype, before the explicit configuration option described below was added.

## What is implemented but not integrated

The explicit `StationRecovery` option is available as an isolated, reviewed patch:

- `Disabled` is the default and is omitted from serialized configuration. It is intended to preserve existing behavior.
- `Supported` enables the recovery behavior measured above.

The isolated patch passes 394 core tests, three boundary tests, strict Clippy and formatting checks. It still needs full verification in the main checkout and comparison using the ordinary MiniBAR runner.

The [portable patch](experiments/ACH-1008-station-recovery-option.patch), [implementation report](../agent-board/completed/ACH-1008-station-recovery-option.md) and [verification receipt](qualification/2026-10-21-station-recovery-option-isolated.json) are tracked in Git. The patch has not been applied to the main checkout.

## Resume sequence

1. **Integrate the recovery-option patch.** Review the current checkout, check that the patch still applies, then run the full workspace tests, strict Clippy, formatting checks and release build. A prepared verification script is at `runs/ach-1009/qualify.py`; verify its inputs and declared source-file counts before using it.
2. **Verify default and opt-in behavior.** The [prepared native comparison task](../agent-board/completed/ACH-1009-opt-in-recovery-native.md) contains 30 comparisons: ten cases for each policy with recovery disabled, plus ten cases for the improved policy with supported recovery enabled. Disabled behavior must exactly reproduce the previous implementation. Supported behavior must retain the original requirements and reproduce the measured prototype results. The older initializer is not qualified for supported recovery.
3. **Check the additional layouts and training reference.** Run the four [predeclared stress cases](../agent-board/completed/ACH-1006-allocation-stress.md) and two existing translated training cases. Retain their casualty budgets and timing requirements. Verify the actual twelve-case starting reference before training. The old policy loses four units in each mirrored stress case; that weakness remains recorded.
4. **Start the bounded training stage only after those checks pass.** The [prepared campaign](../agent-board/completed/ACH-1007-supported-tempo-campaign.md) uses the common improved policy and optimizer seeds 67 and 73. Run in 32-generation chunks, reviewing results at 64 and 128 generations. Reaching 128 generations per seed costs 52,248 optimization episodes: roughly 27 minutes at the short-run observation of 32 episodes per second. That is an estimate, not a day-long runtime forecast. Any extension requires reviewing the actual results first.

The prepared campaign inputs and launch scripts remain under `runs/ach-1007` and `runs/ach-1009`. They have not been bound to a newly qualified build or launched.

## Build cache and cleanup

The reusable Rust build cache is the directory `runs/ach-809/target`. Its number comes from the task that originally created it. It has been reused across isolated checkouts. The prepared verification script refreshes Rust source modification times before reuse so Cargo rebuilds the current checkout's sources; alternatively, use a fresh build directory.

Cleanup reclaimed 52.99 GiB, leaving 50.45 GiB under `runs` and 62.95 GiB free at the time of cleanup. Models, checkpoints, run evidence, current replays and frozen executables were preserved. See the [cleanup report](ACH-Run-Cleanup-2026-10-21.md).

Higher-level hierarchy training, transfer robustness and full BAR integration remain later work. The progress-monitor task and other implementation work were left on hold at the user's request.
