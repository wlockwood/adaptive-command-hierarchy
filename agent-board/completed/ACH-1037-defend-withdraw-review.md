# ACH-1037: Prepare Defend and Withdraw review examples

Status: CAPTURE COMPLETE / USER REVIEW OPEN. Owner: GPT-6.1 Sol Medium replay agent. [Review guide and replay links](ACH-1037-report.md). Exactly two native captures matched reference summaries and final hashes; browser playback reached both ends with no captured errors. Root inspected the filmstrip and receipts. Defend has weak opposing pressure; Withdraw includes rear-column combat. No product-source changes.

Prepare one Defend and one Withdraw recording for the user's tactical review, using already exposed T3/D3 or historical retention cases and the retained v2 research model. Read existing compact outcomes first; exclude `examples/bar-extended-platoons/evaluation` (E3) and its outcomes entirely. Preserve original missions, physical data, seeds, model and executor configuration.

Prefer existing source-bound full captures. If needed, declare at most two new full native calls under a new `runs/ach-1037` directory, using the frozen `runs/ach-1019/scouting-runtime/runtime.json` runner (ACH 048df901e0af2dcd / MiniBAR c66ab00f98ca2d39) and `models/platoon/competence-bootstrap-v2-2026-10-23.json`. Compare full summaries/objective clocks/final hashes against corresponding existing compact qualification results. No retries or training without root instruction. Keep owned data under 150 MiB and do not create another Cargo cache.

Play recordings through the actual replay inspector where available, retain browser/error receipts and selected screenshots. Identify a few moments worth human review, distinguishing measured behavior from tactical suggestions and geometric range from firing eligibility. User review is still required to interpret tactics; agent analysis does not substitute for it.

Own only `runs/ach-1037/**` and `agent-board/completed/ACH-1037-report.md`. Do not edit common browser tooling, product source, inputs, board index or Claude's ACH-1034 files. Root integrates links into the handoff.

## Tracking summary (2026-10-24)

Status: USER REVIEW RECEIVED. Owner: GPT-6.1 Sol Medium replay agent / user.

[Defend/Withdraw review](ACH-1037-report.md); pressure acceptable; accepted tactical corrections tracked in ACH-1038 through ACH-1041.

## Board handoff history

Historical coordination snapshots moved from the board on 2026-10-24. Later dated task evidence supersedes earlier launch restrictions, ownership and pending statements. These notes do not authorize new work.

**New user review / Claude work available:** [ACH-1037 accepted review](ACH-1037-report.md#accepted-review-and-follow-up-work) does not require stronger opposing pressure. Defend needs actual radar, active screen/patrol and useful gun orientation. Withdraw needs a cohesive escort and a tactically meaningful destination; Operations choosing to withdraw is a separate decision from executing that order. ACH-1038 sensing fixtures and ACH-1041 curriculum design can proceed independently; ACH-1039 and ACH-1040 need one shared-runtime writer at a time or isolated module ownership. Claude may claim a READY task below. Keep ACH-1034 opt-in/off: its reported retention regressions block promotion and a long campaign; preserve all uncommitted work.
