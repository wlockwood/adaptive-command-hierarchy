# BAR-backed overnight training, 2026-10-20

The run completed **577,128 native episodes, 910,205,350 ticks and 1,414 optimizer generations**, with zero rejected actions and zero invalid candidates. It did **not** produce a useful learned improvement. The development-selected policy regresses against the scripted Direct control on both evaluated suites and is rejected for deployment.

## What ran

Four experiments used the frozen BAR-backed curriculum: hidden layers of 8/16, each with optimizer seeds 1/2, population 32 and eight persistent workers. Training used six families with seeds 7/19; development used three families with seeds 31/43. Assessment and transfer were excluded from optimization and selection. Their geometry derives from inspected synthetic fixtures, so these are evaluated regressions rather than sealed independent tests.

The process started at approximately 04:14 Pacific and stopped at **07:01:26 Pacific** on October 20. Its requested deadline was 07:00. The last completed generation was written at **06:03:53**, leaving approximately 57 minutes without completed-generation progress before the supervisor stopped its still-live child. Logs cannot distinguish machine sleep, a blocked trainer or another interruption. That period must not be counted as productive training. The final checkpoint, policy and report agree; no corrupted or truncated artifact was found.

| Network / seed | Completed generations | Best generation | Development score |
| --- | ---: | ---: | ---: |
| Hidden 16 / 1 | 358 | 0 | 687.3100 |
| Hidden 16 / 2 | 352 | 1 | 687.3227 |
| Hidden 8 / 1 | 352 | 5 | 687.3473 |
| Hidden 8 / 2 | 352 | 0 | 687.3100 |

The strongest scripted development control was Direct at **687.3100**. Both Direct and the selected hidden-8 seed-1 checkpoint complete **4/6 development goals**. The 0.0373 score gain adds no completed goals. Best checkpoints arrived by generation 5; the following hundreds of generations plateaued. Selection used checkpoint development score and training-score tie break before the assessment/transfer evaluations below. The selected model was reconstructed from its authoritative checkpoint, not selected from an incomplete loose report.

## Comparison after selection

The frozen runner evaluated all six scripted controls and the selected policy on the same scenarios, opponent and seeds. Each suite has 24 cases, with eight cases per mission and two encounter families per mission.

| Suite / policy | RAID | DEFEND | WITHDRAW | Qualified goals | Combat losses |
| --- | ---: | ---: | ---: | ---: | ---: |
| Assessment / Coordinated | 8/8 | 8/8 | 4/8 | 20/24 | 36 |
| Assessment / Direct | 8/8 | 8/8 | 4/8 | **20/24** | 24 |
| Assessment / Selected learned | 0/8 | 8/8 | 4/8 | **12/24** | 12 |
| Transfer / Coordinated | 8/8 | 8/8 | 1/8 | 17/24 | 29 |
| Transfer / Direct | 8/8 | 8/8 | 1/8 | **17/24** | 29 |
| Transfer / Selected learned | 4/8 | 8/8 | 1/8 | **13/24** | 20 |

All comparison episodes have zero rejected actions. None of these policies passes the 75%-within-each-mission gate because withdrawal remains weak. Fewer casualties do not compensate for abandoning the original goal. The earlier synthetic model's 24/24 result is a different catalog/execution experiment and does not qualify this one.

In the paired `raid-two-lane-breach`, seed 53, replay, the selected policy repeatedly switches Direct/Regroup and never damages the factory; all seven combatants survive. Direct progresses from Approach to Commit, destroys the factory and retains five of seven. Replays are `runs/bar-overnight-selected-raid/replay.html` and `runs/bar-overnight-direct-raid/replay.html`.

## Unit-data and simulator findings

[Claude's independent role audit](../agent-board/completed/2026-10.md#ach-604) verified that the seven imported unit definitions faithfully retain their BAR data. It found a separate material native combat issue: MiniBAR attenuates splash using distance to the target centre, while Recoil measures distance to the collision surface. Tiny-splash Pawn/Blitz projectiles therefore lose most of their nominal direct-hit damage in the tested encounter.

The coordinator reproduced the probes with the exact frozen overnight runner:

| Unit | Expected sustained DPS | Measured DPS | Diagnostic copy with splash disabled |
| --- | ---: | ---: | ---: |
| Pawn | 90 | 23.3 | 88.8 |
| Blitz | 90 | 21.3 | 85.8 |

These are controlled estimates against a Bot Lab, subtracting a separately measured Tick spotter baseline. Disabling splash is a diagnostic intervention, not a proposed change to BAR unit data. The native source and Recoil `GameHelper.cpp` confirm the centre/surface distinction; correcting it requires new native regression tests and a new campaign identity. The frozen campaign has not been altered.

The audit also finds that existing squad assignment follows spawn order and the shared executors do not preserve artillery/support roles. Range and speed inputs clip at 512/100, losing information for Shellshocker and Tick; composition, absolute durability and sustained firepower are absent. The scout is an armed combatant in both execution and survival accounting. More optimizer generations do not correct these contracts.

## Artifacts and next work

The [qualification receipt](qualification/2026-10-20-bar-overnight-results.json) records checkpoint totals, selection, all controls/per-case outcomes, damage probes, source identities and model SHA-256. The [rejected weights](../models/platoon/bar-overnight-2026-10-20-rejected.json) are retained only to reproduce the failure. No model is promoted and the default remains scripted.

The next useful intervention is to qualify/fix the native direct-hit and splash semantics, then establish role-aware squad execution and features with the source-backed units. Recheck scripted controls and mission feasibility before starting a new training campaign. Visible destruction evidence remains a separate [completed design investigation](../agent-board/completed/2026-10.md#ach-603). A progress watchdog and sleep-aware supervisor logging are also needed before another unattended run; the present logs establish a gap but not its cause.
