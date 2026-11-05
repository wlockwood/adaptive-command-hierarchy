# ACH-1218 Prepare actor-owned weapon readiness intake

Status: DONE / ROOT ACCEPTED NOVEMBER 3. Historical limits and results remain below.

Root source/build receipt: [ACH-1217](../../runs/ach-1217/build-receipt.json), SHA256 bc6d72fb63ec7c67e4a33ece2d5ed3850d886c9fa350fb0db376116f61f17e03.

Implement a reviewable engine patch plus adapter patch that supplies current OWN ordinary-ground-weapon readiness to the armed-refuge selector. Read the actual MiniBAR combat state and weapon eligibility rules; reload, enabled/powered, ammo/resource and supported mount facts must be justified, unknown stays unknown. Validate the caller side owns the full generational unit ID. Never export hidden enemy state. Readiness is at the recorded tick; it guarantees neither future readiness nor target-specific bearing/LOS/fire. Match consumed catalog hashes/weapon indices to the existing armed-definition table. Legacy wire/control remains unchanged when off.

Base engine: ../runs/ach-1217/frozen-source/minibar; adapter/core: ../runs/ach-1217/frozen-source/ach. New actor supplement/module preferable. Add tests for wrong owner, dead/inactive/disabled, cooling/no ammo/no energy/unknown mount, stale tick, manual/stockpile exclusion and definition/index mismatch. Also validate malformed refuge requests BEFORE doing any route work and impose an aggregate per-assessment route-query budget; 64 sites times128 units must not silently schedule8192 searches. A deferred/unknown route must remain unknown. No automatic rally revision or combat priority change.

Shared rules: patch-only against the immutable ACH-1217 frozen source, never edit live Rust or frozen files. Root owns Cargo, native execution, index integration and activation. No World, preview, optimizer, training, old-budget reuse or source authority inferred from a passing stub. Provide exact base hashes, patch, adversarial tests, concise report and implementation limits. Read agent-board/AGENTS.md and the parent task first. The new root diagnostic window is separately bounded and grants you no native calls.

## Claim (2026-11-02)

NEW files only: agent-board/ACH-1218-engine.patch, agent-board/ACH-1218-readiness.patch and agent-board/ACH-1218-report.md. No Cargo/preview/native episode/optimizer. Index row moved READY to IN PROGRESS to REVIEW only.


## Root acceptance November3

[Individual current-source acceptance](../../runs/ach-board-20261103/integration-acceptance.md). Own delivery accepted with exact limits; unfinished parent/native/tactical gates stay open. No policy promotion or old allowance reuse.
