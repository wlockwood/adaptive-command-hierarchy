# ACH-1219 Prepare shared public static-blocker geometry

Status: DONE / ROOT ACCEPTED NOVEMBER 3. Historical limits and results remain below.

Root source/build receipt: [ACH-1217](../../runs/ach-1217/build-receipt.json), SHA256 bc6d72fb63ec7c67e4a33ece2d5ed3850d886c9fa350fb0db376116f61f17e03.

Thread immutable public map rectangles into shared generic terrain/refuge facts. Current masks omit map.static_blockers, and new physical_static_shapes explicitly reports public blockers unavailable. Correct that gap without treating movement circles or passable cell centers as complete footprint clearance. Reuse the exact segment/rectangle geometry where possible; preserve unknown, known-empty and bounded-complete inventories distinctly. Respect movement classes and full mover radius, source cardinal orientation/uncertainty, closed tangency and complete polylines. Overflow/missing facts cannot produce positive complete clearance.

Base ../runs/ach-1217/frozen-source/ach. Own patch for terrain context, immutable adapter population, diagnostic admission and refuge-route facts; do not alter controller defaults, learned masks beyond truthful unavailable geometry, rewards, policy weights or old recordings. Include passable-center/public-blocker, diagonal/chord/corner, footprint-over-radius, known-empty/unknown and bounded-inventory tests. Record any default-wire/config compatibility design choice for root review.

Shared rules: patch-only against the immutable ACH-1217 frozen source, never edit live Rust or frozen files. Root owns Cargo, native execution, index integration and activation. No World, preview, optimizer, training, old-budget reuse or source authority inferred from a passing stub. Provide exact base hashes, patch, adversarial tests, concise report and implementation limits. Read agent-board/AGENTS.md and the parent task first. The new root diagnostic window is separately bounded and grants you no native calls.

## Claim (2026-11-02)

NEW files only: agent-board/ACH-1219-public-blockers.patch (unified diff against runs/ach-1217/frozen-source/ach) and agent-board/ACH-1219-report.md. No Cargo/preview/native/World run/optimizer; engine unchanged. Index row moved READY to IN PROGRESS only.


## Codex terrain review, November 3, 2026

Applied new independent static_blockers module and two tests plus owned static_footprint/terrain_choice_facts/terrain_station_capture hunks; root integrates snapshot/adapter/runner/refuge seams. Added direct invalid-schema/bounds/overflow evaluator regression and fail-closed validation. Initial map occupancy scope is binding: destruction/crush/reclaim and newly created wrecks remain unavailable, and terrain route search still does not avoid features. Source acceptance awaits root crate results; no World/native qualification by this worker. See [per-ticket review and evidence](../../runs/ach-board-20261103/terrain-review.md). Frozen inputs, executables, old evidence and budgets are unchanged.


## Root acceptance November3

[Individual current-source acceptance](../../runs/ach-board-20261103/integration-acceptance.md). Own delivery accepted with exact limits; unfinished parent/native/tactical gates stay open. No policy promotion or old allowance reuse.
