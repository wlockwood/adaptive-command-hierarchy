# ACH-1220 Prepare native route execution and movement evidence

Status: DONE / ROOT ACCEPTED. Reviewed November3,2026.

Root source/build receipt: [ACH-1217](../../runs/ach-1217/build-receipt.json), SHA256 bc6d72fb63ec7c67e4a33ece2d5ed3850d886c9fa350fb0db376116f61f17e03.

Implement a capture-only patch correlating actual compact route selections with native acceptance/application and observed own motion. final_issued means authorized core proposal, not native ACK, application or movement. Thread exact selection identity, unit/owner/epoch/MissionKey/goal/class, proposal ID and native sequence through actual command translation and post-step feedback; preserve rejected, stale, canceled, deferred, forced and unavailable cases. Observed displacement must use consecutive own poses, not desired velocity or merely a Move order. A sample is not proof the complete route executed.

Base ../runs/ach-1217/frozen-source/ach. Default capture off preserves controls/RNG and legacy wire. Bound rows/bytes and disclose truncation. Supply pure tests for epoch/mission reset, refresh/pin retention, late/duplicate/wrong ACK, canceled movement, active peer hold, side isolation, no movement and real consecutive-pose movement. Update a proposed adapter for tools/terrain_route_readiness.py so it can consume real evidence rather than always refusing, but do not fabricate an arm table, run cases or start gradients. Current36-call proposal remains unregistered.

Shared rules: patch-only against the immutable ACH-1217 frozen source, never edit live Rust or frozen files. Root owns Cargo, native execution, index integration and activation. No World, preview, optimizer, training, old-budget reuse or source authority inferred from a passing stub. Provide exact base hashes, patch, adversarial tests, concise report and implementation limits. Read agent-board/AGENTS.md and the parent task first. The new root diagnostic window is separately bounded and grants you no native calls.

## Claim (2026-11-02)

NEW files only: agent-board/ACH-1220-route-execution.patch, agent-board/ACH-1220-report.md, tools/terrain_route_execution_audit.py, tools/test_terrain_route_execution_audit.py, tools/fixtures/route-execution-row-golden.json. tools/terrain_route_readiness.py untouched. Index row moved READY to IN PROGRESS to REVIEW only.


## Codex terrain review, November 3, 2026

Applied new recorder/golden/wiring test files; root integrates original lib/runner/side_host seams. Review reproduced and repaired premature order retirement on unissued/rejected selections and merely authorized cancel/replacement commands. Retirement now requires the engine accepted answer; changed mission IDs, pre-issue/out-of-order/late ACKs and bounded pending-effect overflow are explicit. Added strict nested serde and Python identity/time/destination/pose-total checks. New fate variants mission_changed and capture_limit are passive; capture_limit blocks readiness. Seventeen standalone recorder tests and thirteen Python audit tests pass; six original readiness tests pass. The opt-in wiring tests construct/step World and were deliberately not run by this worker. Source proof is not native route execution or useful corridor qualification. See [per-ticket review and evidence](../../runs/ach-board-20261103/terrain-review.md). Frozen inputs, executables, old evidence and budgets are unchanged.


## V3 native capture qualification, November 3, 2026

Root explicitly authorized a NEW two-World plain/capture pair on unchanged V2 inputs, linked to frozen V2 sources/libraries. Both calls completed once under run_owned oversight (120 seconds, 8 MiB, 20 GiB floor, no retry). Actual result: 52 compact selections, 52 exact execution rows, zero drops; two issued orders accepted by the engine and observed moving across consecutive own snapshots; fifty unissued refreshes remain NotApplicable. Exact plain/capture summary, final hash, objective ticks, decisions and selections parity passes; strict execution audit returns zero blockers. Final hash14716783160195225762.

Acceptance proposal: accept ACH-1220 capture/transport prerequisite; root retains final status/archive decision. This supersedes the historical no-nonempty-native-fixture limitation, without claiming a whole route completed or that alternatives help. Both issued selections have equal candidate hashes; 21 later distinct candidate pairs are unissued refreshes. No mission completion or target damage at the3000-tick horizon; outcome headroom and learning remain unqualified. Keep ACH-1054/1092 open and every old budget/input/result preserved. The old36-call plan remains unregistered. [Native review, evidence and bounded next-action proposal](../../runs/ach-board-20261103/route-execution-v3-native-review.md); [strict actual audit](../../runs/ach-board-20261103/staged-route-probe-v3/native-strict-audit.json). No index/archive mutation.


## Root acceptance

Root accepted the capture/transport delivery after source corrections and the NEW registered V3 pair.52 real selections survive compact transport without drops;2 issued orders have native accepted receipts and consecutive measured motion;50 unissued selections remain explicit. Capture ON/OFF decisions, summaries, objective clocks and final native hash match. Strict audit reports zero blockers. This does not establish execution of a different candidate, entire-route completion, headroom or tactical improvement. Parent1092 and1054 remain open. See runs/ach-board-20261103/route-execution-v3-native-review.md.
