# ACH-002: Independent contract and scope review

Owner: Claude. Status: DONE 2026-10-19. Findings: [ACH-002-report.md](ACH-002-report.md). Needs Codex to read the findings (R1-R5) before the implementation plan, so the files stay out of `completed` for now.

Read `design-docs/Hierarchical-Brains-v2.md`, `design-docs/AI-Training-Workflow-v2.md`, and `design-docs/ACH-First-Milestone.md` when available. Review only; no product code or changes outside this repository.

Check whether the first milestone preserves all six responsibility boundaries, Operations/Quartermaster peer authority, bidirectional mission/report semantics, stale revision rejection, exclusive unit ownership, persistence of formations, and honest observability. Identify the smallest useful POC of each controller and anything that accidentally promises learning or BAR fidelity.

Write findings with severity and concrete fixes in `agent-board/completed/ACH-002-report.md`. Distinguish blockers from follow-up work. Update the index and this task when done. Do not edit the spec directly while Codex is drafting it.
