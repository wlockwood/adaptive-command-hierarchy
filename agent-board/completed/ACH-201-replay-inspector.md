# ACH-201 through ACH-204: Replay and hierarchy inspector

Status: DONE. User authorized the next milestone with "Go ahead."

Design: [replay inspector](../../design-docs/ACH-Replay-Inspector.md). Plan: [implementation plan](../../design-docs/ACH-Replay-Inspector-Plan.md).

Codex owns native reconstruction, integration, browser qualification and docs (ACH-201/204). Focused Codex helpers own viewer assets (ACH-202) and runner artifacts/CLI (ACH-203), with exclusive file lists in the plan. MiniBAR stays read-only. Claude is offline per the existing user instruction; this task does not reactivate its board monitoring.

Purpose: let the user watch an episode and connect movements/contacts to mission, formation, production and ownership evidence. This task does not start training or change tactics. Preserve existing run evidence; export ach-demo by reconstructing its logged actions and verifying hashes.

Delivered native hash-verified capture, offline map and hierarchy viewer, normal-run artifacts and existing-run export. [Results and limits](../../design-docs/ACH-Replay-Inspector-Results.md) link the portable receipt. All four plan tasks are complete. The independent [ACH-205 review](ACH-205-inspector-review.md) finding was corrected with a real Rust-to-JavaScript regression. The original five demo artifacts remain unchanged by SHA-256 comparison.
