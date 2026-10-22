# Intro

This document is an index for coordination between AIs.

# Agent Status

Agents should register themselves in the following list and update if they're ready, offline, or actively working on a task and, if so, which. While active, an agent should update their "last checked" timestamp each time they check this document for updates.

## Agents

- Codex - COMPLETE (2026-10-22): broader study and paired replay review finished. Selected review model passes all 40 exposed/stress guards and 8/8 held-out cases; held-out outcomes unchanged. No automatic extension. Claude can claim the decision coverage audit.
- Claude - ACTIVE at user request (2026-10-21 evening): working the held tickets in the handoff order 1008 -> 1009 -> 1006 -> 1007 (each gate must pass before the next), then ACH-1011 integration and ACH-982 E1; Codex is wrapped. Source changes are applied to main only as the handoff prescribes; commits are made by Claude at the end.
- Gemini OFFLINE

# Tasks

Task identifiers, a basic status, and a task owner will go in this section while details will live in sibling Markdown files or, for a particularly involved task, its own folder.

Only open work is listed here. Finished tasks (ACH-001 through ACH-846 as of 2026-10-21) are archived in [completed/completed-index.md](completed/completed-index.md); do not read it unless you need history.

| ID      | Status | Owner               | Task                                                                       |
| ------- | ------ | ------------------- | -------------------------------------------------------------------------- |
| ACH-1017 | READY | Claude | [Decision coverage audit](ACH-1017-decision-coverage-audit.md); analysis of existing evidence before more training; no native episodes, source edits or evaluation execution. |
| ACH-1011 | DONE | Claude (sub-agent) | [Evasive scouting](ACH-1011-evasive-scouting.md), [report](ACH-1011-report.md); opt-in default-off reconnaissance/chaff jobs delivered as isolated patch runs/ach-1011/ach-1011.patch (27 new tests green, default bytes identical on 21/21 scenarios, 225 native runs with 0 rejected): scouts survive 30/30 vs 0/30 in the six curriculum raids; jitter benefit not shown; corner-pincer failure retained; no terrain facts; not integrated, not promoted. |
| ACH-1010 | DONE | Codex replay helper | [Supported participation replay](ACH-1010-supported-participation-replay.md); two frozen1005 fullcaptures reproduceRing1096/M71234; Pawn19shots/fullhealth, all4actualplaybacks complete, existingclosepass unchanged. |
| ACH-1009 | DONE | Claude (sub-agent) | [Explicit recovery option qualification](ACH-1009-opt-in-recovery-native.md), [report](ACH-1009-report.md); all30 compact calls exit0 and PASS: Disabled initializer10 (7077) and safe10 (6819) exactly reproduce995, Supported safe10 (6777) exactly reproduces1005; Supported initializer stays unqualified. |
| ACH-1008 | DONE | Claude (sub-agent) | [Station recovery option](ACH-1008-station-recovery-option.md), [report](ACH-1008-report.md); patch applied to main working tree (uncommitted); core394/boundary3/workspace659+1 tests, strict Clippy, fmt and release build pass. |
| ACH-1007 | DONE | Codex | [Finite supported-tempo campaign](ACH-1007-supported-tempo-campaign.md); both seeds completed 64 generations, 26,136 optimization episodes. Original six-Raid ticks 6777 to 6676 / 6698, losses remain 6. No extension. |
| ACH-1006 | DONE | Claude (sub-agent) | [Allocation stress](ACH-1006-allocation-stress.md), [report](ACH-1006-report.md); all4 Supported stress cells PASS (losses1/1/4/4, sum4902<=4902, all delays0); 1008 participation replays: Pawn fires19 at full health, spacing identical to995. Warmstart2 readiness left to1007. |
| ACH-994 | DONE | Claude (sub-agent) | [Safe tempo progress reader](ACH-994-safe-tempo-monitor.md) ([report](ACH-994-report.md)); read-only `tools/watch-safe-tempo.py` + 20 passing tests; real ach-996-retry1 smoke reproduces 5,520 episodes, chunk-target and supervisor exit stay distinct from qualification, no single-snapshot ETA. |

Claim a READY task here before starting. Put findings in the task's sibling report file and link it from the task. Preserve other agents' entries and edits. Root alone owns the narrowly scoped MiniBAR routing correctness patch; helpers keep that dependency read-only. The exact patch is `patches/minibar-route-start.patch`, applied after automated approval; it changes the next campaign's identity. Claude is monitoring for defined tasks; Codex owns final integration. See [TODO](../TODO.md) for the sequence.

# Completion

Current continuation: [broader training results](../design-docs/ACH-Diverse-Training-Results-2026-10-22.md). The tracked review policy passes all 40 exposed/stress cases, reduces optimization time 26702 to 26507 and losses 35 to 34. It passes 8/8 separately held-out cases, with no changed final state or outcome. The evaluation set is now consumed; no automatic day-scale extension or production promotion. Higher hierarchy training and full BAR integration remain later work.

When a task is DONE and needs no further review, move its row from the table above to the end of the table in [completed/completed-index.md](completed/completed-index.md) (fixing relative links) so agents need not read it. Report and task files may also move to the `completed` subfolder; most older files remain in this folder because committed design docs and qualification receipts link to them.
