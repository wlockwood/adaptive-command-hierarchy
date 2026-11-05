# ACH-1035: Resource exchange and useful reconnaissance evidence

Status: COMPLETE, GPT-6.1 Sol Medium scorecard agent; root reviewed the implementation, reproduced the side-0 analysis and verified all 13 focused Python tests. [Results and metric limits](ACH-1035-report.md). Offline measurement only; no runtime, reward or scenario changes.

The user reviewed the retained Raid and identified that the Flea charges into combat while fragile short-range units fight before the Warrior/Rocketeer can participate. Read [ACH-1034](ACH-1034-role-aware-engagement.md), `crates/ach-train/src/reward.rs`, the existing scout implementation and the full baseline/candidate captures under `runs/ach-1030`.

Determine which measurements are currently authoritative and which require additional observation/event capture:

- Actual inflicted enemy damage valued by the damaged unit's metal and energy cost, capped at real remaining health and without counting overkill or the same kill twice. Report metal and energy separately before proposing any conversion rate.
- Own resource value lost or placed at risk, plus the scout's future information service. A cheap scout must not be rewarded for trading away persistent useful sight merely because it is inexpensive.
- Useful reconnaissance: timely discovery, live targeting support, early warning and nonredundant observation that helps assigned friendly units act. Avoid rewarding indefinite circles around harmless contacts, fabricated terrain visibility or repeatedly rediscovering the same unit.
- Role-sensitive exposure and simultaneous fire participation. Separate a named economic raid or screening/chaff assignment from ordinary reconnaissance.

Use the replay's actual frozen catalog. Do not infer individual shot victims or exact damage from turret headings or nearby HP changes if the trace lacks attribution. Evaluation-only referee metrics may diagnose a run, but actor decisions must use their own legal observations. Explain this boundary explicitly.

Implement a read-only `tools/audit-tactical-service.py` with focused `tools/test_audit_tactical_service.py` tests, plus `ACH-1035-report.md`. Use existing full captures to produce a transparent tactical scorecard: authoritative resource losses where recorded, per-unit launch timing, shared contact/LOS continuity and unsupported engagement intervals. Explicitly mark unavailable per-hit damage attribution and per-observer marginal sensing credit; do not invent them from HP changes, range circles or shot counters. Root will review metric definitions. Python tests and analysis of existing captures are permitted; no new native calls.

Preserve goal/survival/time ordering and historical comparisons; this task does not authorize changing rewards, weakening casualty constraints or automatically enabling the earlier evasive option. Own only those two Python files, `agent-board/completed/ACH-1035-report.md`, and analysis outputs under `runs/ach-1035`. Claude owns ACH-1034 engagement behavior. Do not edit the index or Claude's files; report capture-contract requirements instead.

## Tracking summary (2026-10-24)

Status: COMPLETE. Owner: GPT-6.1 Sol Medium scorecard agent.

[Role utility results](ACH-1035-report.md); resource losses, surviving health, shared LOS and launch participation; 13 Python tests pass.

## Board handoff history

Historical coordination snapshots moved from the board on 2026-10-24. Later dated task evidence supersedes earlier launch restrictions, ownership and pending statements. These notes do not authorize new work.

**Measurement correction for ACH-1034:** ACH-1035 trace analysis finds enemy Pawn LOS persists through portions of the post-Flea period (67–258, 296–305, 337–575). The loss at tick 137 is target-specific knowledge loss, not a complete team LOS blackout: lab gap 137–400, Warrior 137–461, Flash 137–440, Rocketeer 137–509. Keep per-contact gaps distinct from per-observer unique credit, which is not recorded. See [ACH-1035 results](ACH-1035-report.md) before building a global-blackout gate.
