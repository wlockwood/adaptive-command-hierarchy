# ACH-1042: Defense and withdrawal integration

Status: INTEGRATED / BOUNDED COMPARISON COMPLETE (2026-10-23). Both movement options remain off by default and unpromoted. This is platoon execution work, not an Operations policy or a day-scale training launch.

Root registered the two GPT-6.1 Sol Medium modules, added omitted-by-default `BotConfig.active_defense` (`off` / `patrol`) and `BotConfig.orderly_withdrawal` (`legacy` / `escorted`), and stored their mission state in the runtime. Enabled options require a nonlegacy platoon and coordinated engagement execution. They receive the full controlled combat roster and aggregate proposals after existing navigation, before coordinated spacing and scheduler authority checks. Terminal missions bypass them. Decision events record requested defense jobs/stations and the withdrawal role/hold/escalation report; issued commands remain the evidence for what actually reached the adapter.

Claude's radar, stationary Structure classification, source-bound fixtures and withdrawal-purpose bundle are integrated without changing their frozen inputs. Shared default behavior and old goals/rewards remain unchanged.

## Current result: revision 4

Current source-bound runner: `runs/ach-1042/revision4/frozen/ach-runner.exe`, ACH `10110756758a5944`, MiniBAR `c66ab00f98ca2d39`. [Current replay guide](ACH-1042-replay-review.md) leads with these recordings and keeps earlier captures explicitly historical.

- [No-radar defense](../../runs/ach-1042/revision4/capture/defend-old-enabled/replay.html): all five defenders and the base finish at full health. The parent home-to-asset approach direction replaces arbitrary map +X when no contact supplies a direction; this fixes the earlier two-loss defense regression.
- [Radar defense](../../runs/ach-1042/revision4/capture/defend-radar313-enabled/replay.html): full-health defenders/base, artillery launches five times and Rocketeer four times. Fast units patrol within the leash but neither launches. Useful armed patrol participation and ideal support-station arrival are not established.
- [Overrun escape A](../../runs/ach-1042/revision4/capture/overrun-fast-escape-a-enabled/replay.html): all four survive and reach at tick 854; unchanged execution fails arrival with all four alive. The protected unit here is the Warrior, with Flash escort and two Pawn screens; this is not an artillery-rescue qualification.

| Current case | Existing execution: goal / losses | Enabled option: goal / losses |
| --- | --- | --- |
| Old no-radar Defend 313 | success / 0 | success / 0; full factory health |
| Radar Defend 313 and 317 | success / 0 each | success / 0 each |
| Old Withdraw 313 | success / 0, tick 852 | success / 1, tick 1137 |
| Supported fallback a | failure / 0 | failure / 6 |
| Supported fallback b | failure / 1 | failure / 0 |
| Outmatched escape a and b | success / 2 each | failure / 0 each |
| Overrun a | failure / 0 | success / 0 |
| Overrun b | success / 2, tick 837 | success / 2, tick 1132 |

The old Withdraw casualty is the Warrior. The current escort implementation therefore fails the historical casualty gate despite restoring arrival. Better survival without reaching the real objective is also a failure. Supported A loses the entire mobile force. Do not train broadly or promote either option from these results. Old/radar cases use the retained research model; purpose-bundle cases use the existing coordinated heuristic with no learned actor. These comparisons measure scripted executor changes, not learned improvement.

Revision 3 added reservations for all active own units outside the controlled combat group, including the base and towers. This exposes unavailable arrival stations rather than silently assuming the rally is empty. Current supported B ends with all six units held, `StationBlocked`, and no admitted arrival stations. This is the implemented search's failure to find a feasible arrangement, not a proof that no geometric packing exists. Claude is working [ACH-1043](ACH-1043-withdrawal-controls.md) on accessible support destinations, meaningful pursuit and counterfight controls. [ACH-1044](ACH-1044-rescue-policy.md) specifies the missing parent rescue/release contract separately; the current code only logs escalation diagnostics and does not deliver an autonomous Operations replan.

Latest verification: **793 Rust tests pass, 1 ignored**, strict workspace/all-target Clippy, release binaries and formatting pass. The four source-bound comparisons total **363 standalone native calls**, all actual exits 0 and no rejected engine orders; each revision reproduces all 68 unchanged-default summaries at f32 precision, completion clocks and final hashes. The initial three, revision-2 three and current three captures were browser-played with zero captured errors and compact/source binding checked; the two intermediate revision-3 captures were not browser-reviewed. Approximately 598 MiB of bounded capture/source/browser evidence was retained, reusing the existing build cache. E3, rewards, original goals, frozen case inputs and model weights were not changed. No training was launched.

## Historical revision-2 review recordings

The following records explain the arrival diagnosis. Their successes are not current executor qualification. The guide above leads with current source-bound recordings.

- [Active radar defense](../../runs/ach-1042/capture/defend-radar313-enabled/replay.html): full-health defenders/base; artillery first fires at318 and launches10 times. Fast units patrol within the leash. Their motion alone does not establish useful sensor service or combat participation; neither fires in this recording.
- [Revision-2 old Withdraw](../../runs/ach-1042/revision2/capture/withdraw-old-enabled/replay.html): arrival at1137, one Warrior escort lost; the unchanged control arrives at852 with no losses. Artillery survives intact. Losing270 metal/3100 energy to preserve135 metal/2200 energy is not an acceptable generic justification; realized damage and future service remain separate considerations.
- [Revision-2 outmatched escape](../../runs/ach-1042/revision2/capture/outmatched-escape-a-enabled/replay.html): all five survive, arrival776 versus the control's517 with two losses. This force contains Pawns and Flashes; it demonstrates paced escape, not artillery escort competence.
- [Revision-2 supported fallback](../../runs/ach-1042/revision2/capture/supported-fallback-b-enabled/replay.html): all six survive but the artillery misses arrival. The rally is occupied by a friendly base, with nearby static defenses; claimed mobile stations must account for those fixed reservations.

## Historical comparisons and diagnosis

First source-bound build: ACH `bcbf7d876c15574f`, MiniBAR `c66ab00f98ca2d39`. Revision2: ACH `c58e563478a7a3b6`, same MiniBAR. Both are preserved with executables, source archive, input hashes, declared plans and actual child exit receipts under `runs/ach-1042`. Each revision ran20 paired compact cells,68 unchanged-default reference comparisons and3 full captures, all actual child exits0. Both reproduce all68 reference summaries (f32), objective clocks and final hashes exactly; this is compact default parity, not a fresh comparison of every intermediate state hash. E3 was not read or run.

Revision2 results (goal / combat losses), identical original missions, seeds, force and model within each pair:

| Case | Existing execution | Enabled option |
| --- | --- | --- |
| Old no-radar Defend313 | success /0 | success /2; factory health76.99% |
| Radar Defend313 and317 | success /0 each | success /0 each |
| Old Withdraw313 | success /0 | success /1 |
| Supported fallback a | failure /0 | success /4 |
| Supported fallback b | failure /1 | failure /0 |
| Outmatched escape a and b | success /2 each | success /0 each |
| Overrun a | failure /0 | success /0 |
| Overrun b | success /2 | success /2 |

These are consumed development/mechanism comparisons, not independent transfer evidence. Improvements in selected families do not offset regressions in others for promotion. The two faulty order-selection controls identified by Claude remain invalid teaching examples. No training campaign was launched.

## Defects found during integration

Review corrected support alignment against an unclipped/unreachable waypoint, actual waypoint reservation, a360-vs256 leash mismatch, and float-boundary station churn. Withdrawal stall detection now respects the real Reach region. Runtime tests cover complete controlled-roster assignment, the no-orders-to-structures boundary, omitted default config and terminal behavior.

The first withdrawal integration missed arrival with all five alive: it requested40–60-unit role separation, downstream safety required96, and one boundary station settled0.34 units outside Reach. Revision2 matches the downstream spacing/body/map contract, insets final arrival stations by18, uses a fixed rally formation, and explicitly logs resuming partial arrivals under the still-active parent Reposition/ChangeFormation authority. Completion and post-arrival safety remain owned by existing code. A later fixed-reservation correction is being checked separately; no safety allocator, original objective or frozen input was bypassed.

Automatic abandonment of a stalled protected group remains unimplemented. The executor logs uncertainty/pressure/stall and requests a parent decision; it does not yet estimate the resource-preservation advantage of continuing an escort versus releasing faster survivors. This missing choice is material in an overrun, not a claim that a fixed escort policy is complete.

## Earlier verification record

Latest completed revision2 workspace:791 Rust tests pass,1 ignored. Strict workspace/all-target Clippy, release binaries and formatting passed before its source freeze. Focused Python checks: radar generator5, withdrawal generator6, engagement measurements3, tactical scorecard13 all pass. Browser review of all six captures completed ordinary Play and source-bound compact comparisons with zero captured JavaScript/log errors. Further source changes require their own recorded verification before this report can call them complete.

## Tracking summary (2026-10-24)

Status: INTEGRATED / EXPERIMENTAL. Owner: Codex.

[Integration evidence](ACH-1042-integration-report.md), [current replay guide](ACH-1042-replay-review.md); 793 tests pass, current Defend controls safe, withdrawal regressions retained, options off.

## Board handoff history

Historical coordination snapshots moved from the board on 2026-10-24. Later dated task evidence supersedes earlier launch restrictions, ownership and pending statements. These notes do not authorize new work.

- Codex - READY (2026-10-23, post-handoff integration): ACH-1039/1040 modules/config/runtime are wired and compile. Current workspace 793 tests pass, 1 ignored; strict Clippy/fmt/release pass. Four bounded comparisons retain 68-case default parity; current Defend cases have no losses/full base health, escorted Withdraw still fails gates. Options remain off. Source/build verification window is released; no root Cargo/native process is active. Claude has the exact 33-call ACH-1043 comparison plan below; GPT-6.1 Sol Medium delivered the ACH-1044 proposal.

**Current ownership:** Claude has handed over ACH-1034/1038/1041. Root owns shared integration and verification of those changes and the two GPT-6.1 Sol Medium modules, ACH-1039/1040. Helpers keep source frozen unless root requests a focused fix. Coordinate Cargo/native execution before using the shared cache or freezing a runtime. Preserve existing inputs and exclude E3. Claude's next bounded task is ACH-1043, initially analysis/new-fixture design during the root build window.

**Root integration window (2026-10-23):** Claude has handed over; root owns shared runtime/config/module registration and `runs/ach-809/target` Cargo verification for ACH-1038 through ACH-1041. Modules are now wired. Helpers have frozen source after reviewer fixes. New native evidence will use a separately frozen current runner under `runs/ach-1042`, with compact paired comparisons before limited full replays. No E3, reward changes or long training. Please announce before any concurrent source edit/build; board archival/doc maintenance may continue.
