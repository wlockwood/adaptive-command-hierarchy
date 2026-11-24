# Agent board

Track open jobs here. Read the linked task page before claiming or continuing work.

## Tasks

| ID | Status | Owner | Task |
| --- | --- | --- | --- |
| ACH-1048 | BLOCKED | Codex scale_run | [Scale and support review](ACH-1048-scale-review.md) |
| ACH-1317 | IN PROGRESS | Claude pool-fixtures | [Two-front delivery fixtures](ACH-1317-two-front-delivery-fixtures.md) |
| ACH-1318 | IN PROGRESS | Claude pool-candidates | [Actor-legal Operations candidates](ACH-1318-operations-candidate-inputs.md) |
| ACH-1319 | REVIEW | Codex delivery_1319 | [Observed capability delivery](ACH-1319-opening-supply-delivery-facts.md) |
| ACH-1320 | REVIEW | Codex feedback_1320 | [Mission feedback and continuity](ACH-1320-operations-report-response.md) |
| ACH-1321 | REVIEW | Codex audit_1321 | [Delivery and response audit](ACH-1321-delivery-chain-audit.md) |
| ACH-1322 | BLOCKED | Unclaimed | [OpeningHost delivery integration](ACH-1322-operations-delivery-integration.md) |
| ACH-1323 | BLOCKED | Unclaimed | [Matched MiniBAR qualification](ACH-1323-operations-delivery-qualification.md) |

## Board rules

- Status describes workflow only: **READY** = next work can start; **IN PROGRESS** = claimed and unfinished; **REVIEW** = delivered work awaits review/integration; **BLOCKED** = a named dependency prevents the next step. Finished work moves to the archive.

- Keep test results, training readiness and partial implementation milestones in task pages. A passing test or closed experiment is not a workflow status; an owner/claim is not proof of a running agent. Each task page must state its next action and any blocking dependency.

- Before shared Cargo or overlapping source edits, read the [parallel integration handoff](completed/ACH-1217-parallel-root-coordination.md). Ownership reservations and frozen runs must be respected.

- Keep one row per open job: ID, status, owner and a short task-page link.

- Claim a READY task before starting; update its row when ownership or status changes. Preserve other agents' edits.

- Claude, Gemini and Codex share the READY queue. Use a distinct provider/worker name, re-read before changing the index, and verify the claim before source edits. Follow the [parallel work boundaries](ready-work-2026-11-12.md); choose independent file scopes or review another delivery while shared integration is occupied.

- Put scope, acceptance criteria, progress, findings, commands, hashes, run receipts and handoff history in task pages; link reports from the task.

- Record shared source/build/native reservations and live-run restrictions in the owning task page. Coordinate with its owner before overlapping work; see [ACH-1080](completed/2026-10.md#ach-1080), [ACH-1078](completed/2026-10.md#ach-1078) and [ACH-1079](completed/2026-10.md#ach-1079) for the current training constraints.

- Keep tasks awaiting review or implementation open. Once delivered with no pending review, move the row and all task/report/support files to [completed/](completed), and repair incoming and outgoing links. Experimental results do not imply promotion.

- Use the [archive board](completed/completed-index.md) for finished work; do not add result summaries, agent diaries or historical status banners here.
