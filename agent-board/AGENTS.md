# Agent board maintenance

- `index.md` is a job tracker. Keep only open task rows (ID, status, owner, short task-page link) and concise coordination rules.
- Read the task page before working. Claim READY work in its row; preserve other agents' edits.
- Put scope, progress, evidence, commands, hashes, results, detailed handoffs and source/build/native reservations in task pages or linked reports, never in board banners or table cells.
- Keep pending reviews and unimplemented proposals open with an explicit status. Do not mark an experiment promoted merely because its task is complete.
- When a task is delivered and needs no further review, move its row to `completed/completed-index.md` and its task, report and support files to `completed/`. Fix incoming links and links relative to moved files; do not leave completed files beside active tasks for old-link compatibility.
- Archive sweeps must preserve evidence and live-run constraints. Change documentation links without modifying frozen experiment inputs, executable identities, receipts or running processes.
- Canonical tests must work from checked-in fixtures on a clean checkout. Keep diagnostics that require historical runs under `runs/`; do not register tests that depend on untracked run directories or analysis-only environment variables.
