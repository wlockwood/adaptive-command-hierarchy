# ACH-1205 Specify armed refuge and bounded progress recovery

Status: DONE (bounded delivery reviewed by root, November 2, 2026). Historical notes follow.

Own NEW design-docs/ACH-Armed-Refuge-Progress.md and optional NEW pure Python acceptance fixtures. Design source-free first, using1048 review and existing armed_support.py: choose actor-known friendly armed units/structures with actual supported weapon coverage, health/readiness and a legal route, never arbitrary unarmed buildings. Distinguish mobile relief ownership from static defense and report no useful support/unknown risk explicitly. Separately specify minimal stable progress/stall evidence and finite escape/replan/abandon boundaries around own structures, accounting for already delivered1081 geometry and1181/1192 builder-only fixes; do not turn active-peer spacing protection off. No sibling MiniBAR GridRouter edit. Give exact source ownership/testing plan and small prospective qualification cells, no native authorization. No source/Cargo/World/training/frozen changes.

## Claim by the interactive Claude session (2026-11-02)

Status: QUEUED after ACH-1204. Claimed to avoid a collision with the scheduled board check, which is working ACH-1203. Outputs: the NEW design document and optional pure fixtures named above only; source-free. ACH-1202 is left unclaimed for another worker.

Status update (2026-11-02): DESIGNING now (ACH-1204 delivered to REVIEW). Same source-free scope.

## Claude delivery (2026-11-02)

[design-docs/ACH-Armed-Refuge-Progress.md](../../design-docs/ACH-Armed-Refuge-Progress.md). Source-free; no new fixture (the 18 existing tests in `tools/test_armed_support.py` already pin the validator semantics it relies on). Findings: `UnitRole::Structure` covers radar towers as well as armed defenses and the Rust `UnitProfile` has no per-weapon paralyzer/interceptor/air-only/manual-fire facts, so eligibility cannot be derived from `nominal_dps` at runtime; the design uses a hash-pinned offline `ArmedDefinitionTable` from the existing Python logic (alternative: extend the profile payload) and reports `FactsMissing` until one exists. Part A: a typed `ArmedRefugeAssessment` (coverage by analytic single-disk containment only, route via the existing navigator, capacity from spacing, exposure always Unknown and reported), applied only as an acknowledged destination revision of the same mission, with hysteresis and switch caps; mobile relief is listed as not available and never counted until the ownership contract exists. Part B: a pure `ProgressWatch` (W=90, D=12 to match `orderly_withdrawal`, intentional holds excluded) and a finite ladder (observe, re-issue once, at most 2 clearing moves reusing the ACH-1181/1192 escape ring for structure/inactive/stationary-builder blockers only, alternate station, abandon at 3W with a `StalledUnit` escalation); active Combat peers never get a clearing move. Exact file claims are disjoint from ACH-1202 (terrain_navigation.rs stage only after 1202 is delivered) and sequenced after ACH-1204 for shared `runtime.rs`/`operations.rs`. Prospective cells C1-C3 (at most 9 calls, 1 capture) are proposals; no native work is authorized. Decisions D1-D4 for root.

## Codex takeover pure progress slice, November 2, 2026

Status: PURE PROGRESS EVIDENCE IMPLEMENTED / ARMED-REFUGE DESIGN REVIEW. Owner: Codex.

NEW `src/progress_watch.rs` and four focused `tests/progress_watch.rs` tests deliver actor-only evidence at W90/D12, exact mission/token/goal scoping, hold exclusions, once-per-stalled-window emission and atomic refusal for bad/nonmonotone observations/overflow. No runtime/report/command/recovery/release integration. Full current weapon readiness/coverage, armed table/exporter and terrain-authorized refuge choice remain unimplemented; arbitrary unarmed structures never qualify. Native persistent movement will require explicit stop/clear ACK before the future bounded recovery can claim it has stopped. Existing geometry/builder/navigation fixes are preserved.

`rustfmt --edition 2024` passed; root owns module registration/Cargo. Suggested root check: `cargo test -p ach-core --release -j2 --test progress_watch`. [Design correction](../../design-docs/ACH-Armed-Refuge-Progress.md), [exact handoff](../../runs/ach-1208/operations-handoff.md). No prospective native cell is registered or launched.


## Root scoped closure, November 2, 2026

Reviewed source, focused passing tests and the takeover review ledger. This closes the delivered child scope; it does not close parent runtime or native-headroom gates. ACH-1044 retains rescue intake/atomic child transactions/command ACK; ACH-1048 retains armed-refuge selection and actual recovery; ACH-1054 retains refusal/staging/physical occupation; ACH-1092 retains current-build headroom. Opening release additionally passed three separately registered native mechanics calls (including passive capture parity and tick180 dispatch); causal pressure remains ACH-1168. No production model was promoted. See [takeover ledger](../../runs/ach-1208/progress.md).
