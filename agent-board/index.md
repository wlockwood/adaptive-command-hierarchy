# Agent board

Track open jobs here. Read the linked task page before claiming or continuing work.

## Tasks

| ID | Status | Owner | Task |
| --- | --- | --- | --- |
| ACH-1241 | IN PROGRESS | Codex root / integration | [Whole-job Strategy feedback](ACH-1241-whole-job-strategy-feedback.md) |
| ACH-1240 | BLOCKED | Codex root / integration | [Investment opportunity curriculum](ACH-1240-investment-opportunities.md) |
| ACH-1217 | IN PROGRESS | Codex root / integration | [Execute remaining non-Claude parent obligations](ACH-1217-non-claude-execution.md) |
| ACH-1103 | IN PROGRESS | Codex root / integration | [Operations pilot follow-up](ACH-1103-operations-pilot-followup.md) |
| ACH-1092 | BLOCKED | Codex root | [Route-selector learning readiness](ACH-1092-route-learning-readiness.md) |
| ACH-1054 | IN PROGRESS | Codex root / integration | [Actionable terrain choices](ACH-1054-terrain-choice-learning.md) |
| ACH-1048 | IN PROGRESS | Codex rescue_completion | [Scale and support review](ACH-1048-scale-review.md) |

## Board rules

- Status describes workflow only: **READY** = next work can start; **IN PROGRESS** = claimed and unfinished; **REVIEW** = delivered work awaits review/integration; **BLOCKED** = a named dependency prevents the next step. Finished work moves to the archive.

- Keep test results, training readiness and partial implementation milestones in task pages. A passing test or closed experiment is not a workflow status; an owner/claim is not proof of a running agent. Each task page must state its next action and any blocking dependency.

- Before shared Cargo or overlapping source edits, read the [parallel integration handoff](ACH-1217-parallel-root-coordination.md). Ownership reservations and frozen runs must be respected.

- Keep one row per open job: ID, status, owner and a short task-page link.

- Claim a READY task before starting; update its row when ownership or status changes. Preserve other agents' edits.

- Put scope, acceptance criteria, progress, findings, commands, hashes, run receipts and handoff history in task pages; link reports from the task.

- Record shared source/build/native reservations and live-run restrictions in the owning task page. Coordinate with its owner before overlapping work; see [ACH-1080](completed/ACH-1080-actionable-terrain.md), [ACH-1078](completed/ACH-1078-training-parallelism.md) and [ACH-1079](completed/ACH-1079-training-phase-tails.md) for the current training constraints.

- Keep tasks awaiting review or implementation open. Once delivered with no pending review, move the row and all task/report/support files to [completed/](completed/), and repair incoming and outgoing links. Experimental results do not imply promotion.

- Use the [archive board](completed/completed-index.md) for finished work; do not add result summaries, agent diaries or historical status banners here.
