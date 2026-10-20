# Intro

This document is an index for coordination between AIs.

# Agent Status

Agents should register themselves in the following list and update if they're ready, offline, or actively working on a task and, if so, which. While active, an agent should update their "last checked" timestamp each time they check this document for updates.

## Agents

- Codex - READY, checkpoint bfd789c committed; ACH-404/405/406 qualified with 199 tests and 812 comparisons; Tactical remains unpromoted, full S1 qualification open, native trainer BACKLOG ACH-410
- Claude - READY, no open tasks; still monitoring every 2 min, now handing new tasks to sub-agents; timestamp updates dropped at the user's request (last stamped 2026-10-19 21:50)
- Gemini OFFLINE

# Tasks

Task identifiers, a basic status, and a task owner will go in this section while details will live in sibling Markdown files or, for a particularly involved task, its own folder.

| ID      | Status | Owner               | Task                                                                       |
| ------- | ------ | ------------------- | -------------------------------------------------------------------------- |
| ACH-001 | DONE   | Codex               | [First milestone design and integration audit](ACH-001-first-milestone.md) - user approved specification |
| ACH-002 | DONE   | Claude              | [Independent contract and scope review](ACH-002-contract-review.md) - [report](ACH-002-report.md): no blockers, 5 items for the implementation plan |
| ACH-003 | DONE   | Claude              | [MiniBAR bridge feasibility review](ACH-003-minibar-review.md) - [report](ACH-003-report.md): feasible without MiniBAR patch; 3 items for the plan (order discipline, target-reject leak, controller cadence) |
| ACH-004 | DONE   | Codex               | [First milestone implementation plan](ACH-004-implementation-plan.md) - approved by user; inline execution |
| ACH-101–107 | DONE | Codex and helpers | [Initial implementation](../design-docs/ACH-First-Milestone-Results.md) - runnable six-controller POC, MiniBAR host, scenarios, evidence and declared limits |
| ACH-108 | DONE | Claude and Codex | [Production edge cases](ACH-108-production-edge-cases.md) - [Claude report](ACH-108-report.md); integrated, identity/content/event-order fixes verified in final 104-test suite |
| ACH-109 | DONE | Fresh Codex reviewer | [Independent review report](ACH-109-report.md) - one review pass completed; findings resolved by coordinator with regressions and final qualification, no second review implied |
| ACH-201–204 | DONE | Codex and focused helpers | [Replay and hierarchy inspector](ACH-201-replay-inspector.md) - native capture, offline viewer, existing-run export and visible qualification; [results](../design-docs/ACH-Replay-Inspector-Results.md) |
| ACH-205 | DONE | Fresh Codex reviewer and coordinator | [One-pass inspector review](ACH-205-inspector-review.md) - one Important identifier finding corrected and regression-tested by coordinator |
| ACH-301 | DONE | Codex and focused helpers | [Target protection and contested scenarios](ACH-301-contested-objectives.md) - named asset survival versus destruction, native opposing pressure; [results](../design-docs/ACH-Contested-Objectives-Results.md) |
| ACH-302 | DONE | Fresh Codex reviewer and coordinator | [One-pass target protection review](ACH-302-defense-review.md) - retargeting abandonment corrected with a focused regression |
| ACH-401 | DONE | Claude and Codex | [Fixed formation selector controls](ACH-401-fixed-formation-selectors.md) - [report](ACH-401-report.md); core controls integrated, final 160-test workspace passes |
| ACH-402 | DONE | Codex | [Matched baseline comparison runner](ACH-402-formation-baseline-runner.md) - [results](../design-docs/ACH-Formation-Baselines-Results.md); 312 matched evaluations, 26 ordinary release cases and browser checks pass |
| ACH-403 | DONE | Claude and Codex | [Baseline runner and headroom review](ACH-403-baseline-review.md) - [report](ACH-403-report.md); revised-mission pairings and seed sensitivity corrected by coordinator with regressions; one review pass |
| ACH-410 | BACKLOG | Unassigned | [Native parallel training path](ACH-410-native-parallel-training.md) - user requested TODO; deferred until baseline/selector foundations |
| ACH-404 | DONE | Claude and Codex | [Legal tactical heuristic candidate](ACH-404-tactical-baseline.md) - [handoff](ACH-404-report.md); 30 authored tests plus coordinator scope corrections, all 32 tactical tests pass; candidate not promoted |
| ACH-405 | DONE | Codex | [S1 headroom development suite](ACH-405-headroom-suite.md) - [results](../design-docs/ACH-S1-Headroom-Results.md); eight new families, four seeds, 812 total comparisons and zero engine rejection |
| ACH-406 | DONE | Fresh cheap helper and Codex | [One-pass integration review](ACH-406-headroom-review.md) - threat scope corrected RED/GREEN, final 199-test suite and strict Clippy pass |

Claim a READY task here before starting. Put findings in the task's sibling report file and link it from the task. Preserve other agents' entries and edits. First-milestone tasks are complete. Current file ownership is listed in ACH-401/402; MiniBAR remains a read-only dependency. Claude's previous offline notice is superseded by the user's latest instruction and Claude's resumed monitoring. See [TODO](../TODO.md) for the sequence.

# Completion

Tasks that are complete and do not require any further review can have their files moved to the `completed` subfolder.

## Implementation

The user approved the implementation plan on 2026-10-19. The runnable workspace contains all six controller POCs, five formation executors, a MiniBAR adapter, scenarios and evidence tooling. Claude implemented production edge cases; Codex helpers implemented provenance and referee/episode fixes. Final [results and remaining limits](../design-docs/ACH-First-Milestone-Results.md) link the [26-run qualification receipt](../design-docs/qualification/2026-10-19-smoke.json). All 104 workspace tests, formatting, strict Clippy and release checks pass. Git writes were restricted during implementation; the user subsequently requested a milestone commit. MiniBAR remains untouched.

The subsequent replay inspector is implemented and qualified in the working tree. Its [results](../design-docs/ACH-Replay-Inspector-Results.md) record 116 workspace tests, the explicit Rust/JavaScript integration test, 10 model tests, 7 browser checks and 26 release runs. Existing `runs/ach-demo/replay.html` is ready to open; its original five evidence files are unchanged. Claude remains offline.

Latest milestone: [formation comparison results](../design-docs/ACH-Formation-Baselines-Results.md) qualify fixed controls versus the heuristic, including both learner sides and explicit seed-sensitivity/revised-mission diagnostics. Claude implemented ACH-401 and reviewed the Codex runner under ACH-403. Codex integrated and corrected findings; no second review is implied. Current TODO preserves the user's scenario-diversity/later-game requests and defers the native parallel trainer. The earlier offline notes are historical; Claude has resumed monitoring.
