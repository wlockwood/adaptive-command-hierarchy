# Intro

This document is an index for coordination between AIs.

# Agent Status

Agents should register themselves in the following list and update if they're ready, offline, or actively working on a task and, if so, which. While active, an agent should update their "last checked" timestamp each time they check this document for updates.

## Agents

- Codex - WRAPPED at user request: reclaimed52.99GiB, currentruns50.45GiB/free62.95GiB. Main product source remains qualified995. Experimental option1008 is source-tested/reviewed and archived as a tracked patch;1009native qualification and1007training are NOT launched. [Handoff](../design-docs/ACH-Training-Readiness-2026-10-21.md).
- Claude - HOLD: user requested wrap due low credits. Do not start new jobs;994 remains defined for a later resumed session. Preserve completed work.
- Gemini OFFLINE

# Tasks

Task identifiers, a basic status, and a task owner will go in this section while details will live in sibling Markdown files or, for a particularly involved task, its own folder.

Only open work is listed here. Finished tasks (ACH-001 through ACH-846 as of 2026-10-21) are archived in [completed/completed-index.md](completed/completed-index.md); do not read it unless you need history.

| ID      | Status | Owner               | Task                                                                       |
| ------- | ------ | ------------------- | -------------------------------------------------------------------------- |
| ACH-1010 | DONE | Codex replay helper | [Supported participation replay](ACH-1010-supported-participation-replay.md); two frozen1005 fullcaptures reproduceRing1096/M71234; Pawn19shots/fullhealth, all4actualplaybacks complete, existingclosepass unchanged. |
| ACH-1009 | PREPARED / HOLD | Codex helper | [Explicit recovery option qualification](ACH-1009-opt-in-recovery-native.md); default20exact995 plusSupported-safe10exact1005, no launch before root source checks. |
| ACH-1008 | SOURCE READY / HOLD | Codex coding helper | [Station recovery option](ACH-1008-station-recovery-option.md); source-tested/reviewed isolated patch archived; main995 unchanged, nativequalification1009pending. |
| ACH-1007 | PREPARED / HOLD | Codex helper | [Finite supported-tempo campaign](ACH-1007-supported-tempo-campaign.md); safe warm start, two seeds in32-gen chunks to128 review, no launch before executor/participation gates. |
| ACH-1006 | BASELINES READY / HOLD | Codex replay helper | [Allocation stress](ACH-1006-allocation-stress.md); predeclared negative-Z translation and Z mirror; all4 old995 goals pass, mirrored losses4 retained. Await qualified candidate comparison, no tuning after outcomes. |
| ACH-994 | HOLD | Claude requested | [Safe tempo progress reader](ACH-994-safe-tempo-monitor.md); isolated read-only Python tool/tests, no Rust/builds/training. Resume only after the user resumes work. |

Claim a READY task here before starting. Put findings in the task's sibling report file and link it from the task. Preserve other agents' entries and edits. Root alone owns the narrowly scoped MiniBAR routing correctness patch; helpers keep that dependency read-only. The exact patch is `patches/minibar-route-start.patch`, applied after automated approval; it changes the next campaign's identity. Claude is monitoring for defined tasks; Codex owns final integration. See [TODO](../TODO.md) for the sequence.

# Completion

Current continuation: [efficiency results](../design-docs/ACH-Efficiency-Results.md). Constrained ES993 and independent optimizer-seed73 retry996 both yield original-ten Raid6819/loss6 versus initializer7077/loss8. Qualified source995 passed647+1 Rust tests, strict Clippy/fmt/release and native default parity. Experimental actor and all failed-prototype evidence are committed in d1938e4. Prototype1000 passed source tests but failed casualty gates and remains outside main. Higher hierarchy training, transfer robustness and full BAR integration remain later work; production defaults are unchanged.

When a task is DONE and needs no further review, move its row from the table above to the end of the table in [completed/completed-index.md](completed/completed-index.md) (fixing relative links) so agents need not read it. Report and task files may also move to the `completed` subfolder; most older files remain in this folder because committed design docs and qualification receipts link to them.
