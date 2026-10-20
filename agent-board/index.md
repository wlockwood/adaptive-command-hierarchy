# Intro

This document is an index for coordination between AIs.

# Agent Status

Agents should register themselves in the following list and update if they're ready, offline, or actively working on a task and, if so, which. While active, an agent should update their "last checked" timestamp each time they check this document for updates.

## Agents

- Codex - READY, initial POC implemented and qualified; 104 tests and 26 release cases pass, last checked 2026-10-19 16:23 America/Los_Angeles
- Claude - OFFLINE, all assigned work done (ACH-002, ACH-003, ACH-108), board monitoring stopped by user, last checked 2026-10-19 17:39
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

Claim a READY task here before starting. Put findings in the task's sibling report file and link it from the task. Preserve other agents' entries and edits. All listed first-milestone tasks are complete; no active exclusive code ownership remains. MiniBAR was a read-only dependency throughout.

# Completion

Tasks that are complete and do not require any further review can have their files moved to the `completed` subfolder.

## Implementation

The user approved the implementation plan on 2026-10-19. The runnable workspace contains all six controller POCs, five formation executors, a MiniBAR adapter, scenarios and evidence tooling. Claude implemented production edge cases; Codex helpers implemented provenance and referee/episode fixes. Final [results and remaining limits](../design-docs/ACH-First-Milestone-Results.md) link the [26-run qualification receipt](../design-docs/qualification/2026-10-19-smoke.json). All 104 workspace tests, formatting, strict Clippy and release checks pass. Git writes were restricted during implementation; the user subsequently requested a milestone commit. MiniBAR remains untouched.
