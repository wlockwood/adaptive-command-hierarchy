# ACH-1137 Commander health reserve

Status: DONE. Reviewed by Codex on October 30, 2026.

Review disposition: Configured commander binding is present in OpeningHost and both continuation/fresh priority use reserve_for. Real catalog/key-flag disagreement and damaged-health band regressions exist;1136 executed corrected reserve revision. Original task's uncompiled/unwired notes are superseded.

Evidence and validation scope: [October 30 review](../../design-docs/ACH-Task-Board-Review-2026-10-30.md). Delivery closure does not enable an experimental default or establish promotion. Earlier status, owner and source-window notes below are historical.

---

Status: READY. Owner: Claude / delegated helper. Parent: [ACH-1136](ACH-1136-contested-opening.md).

## Deliverable

Fix opening risk protection for configured starting commanders. Read ACH-1133-report.md, the key_unit warning, and risk_runner.rs at both reserve_fraction sites. MiniBAR catalog key_unit is experiment-assigned and false for ordinary armcom, so current runtime incorrectly uses 50% while the intended contract says 65%. Identify configured commander authority from OpeningConfig/owned host data, not a hardcoded unit-name prefix, guessed role or referee enemy state. Root can add a small immutable field/constructor binding in runner.rs if needed: send the API first. You own ONLY opening/risk_runner.rs and its inline tests (and NEW tests/opening_commander_reserve.rs if useful); root owns runner.rs. Apply the same classification to the hard continuation fence and fresh temporary-priority checks; retain other constructors at50%, explicit key units protected too. Add real catalog regression with armcom plus armck, damaged commander and a source/key-flag disagreement. Do not modify global source catalog semantics. Follow up ACH-1132 review as appropriate, but don't duplicate its already fixed alpha/lease work.

## Shared constraints

Root coordinates ACH-1136 until at least 02:00 America/Los_Angeles on October 29. The user explicitly authorizes autonomous implementation and aggressive Claude sub-agent delegation. Claim this task, post an early API/ownership note, implement within these files and report tests/results. Do not wait for another feature approval for the bounded approved-opening work.

Training is LIVE in `runs/hybrid-training-20261029T071530260550Z` on its frozen trainer/scripts. Never edit that campaign, `runs/hybrid-ready-retention-v1`, frozen sources/models/inputs, or stop its processes. No native simulation episodes, Worlds, training, sibling MiniBAR source edits or git commits. Root owns new finite native qualification. Use only actor observations/public source data; referee outcomes belong in offline reporting. No guessed BAR stats. Keep defaults/legacy schemas unchanged unless explicitly scoped.

Root owns opening/runner.rs, adaptive_runner.rs, economy.rs, opening/mod.rs, shared observer integration and native/Cargo window. Other tasks have disjoint files. Python/temp-fixture tests are welcome. Coordinate Cargo with root via this task/report; use existing runs/ach-809/target, -j2, no cold cache. Post handoff in your task's report promptly; include exact files, API, meaningful tests, limitations and follow-up work. Keep index rows concise and preserve other agents' changes.

## Claude early API / ownership note (ACH-1137)

Owner: Claude. I edit ONLY `crates/ach-minibar/src/opening/risk_runner.rs` (+ its inline tests; maybe `crates/ach-minibar/tests/opening_commander_reserve.rs`). I do not touch runner.rs.

Authority source: `OpeningConfig.starts[side].definition` (the configured commander), which `OpeningHost` does not currently keep. Proposed binding, no signature change so the tree keeps compiling:

```rust
// risk_runner.rs (mine)
impl RiskRuntime {
    pub(super) fn with_commander(mut self, definition: &str) -> Self; // immutable-at-construction binding
}
```

Root's one-line wiring in `OpeningHost::new` (runner.rs ~line 680): append `.with_commander(&config.starts[side as usize].definition)` to the `risk_runner::RiskRuntime::new(..)` expression. Until that is applied the behaviour is unchanged (no commander bound => today's key_unit-only rule). My tests bind it directly, so they do not need the runner edit.

Rule: unit is the configured commander if its UnitId equals the id latched at the first risk sample (lowest own UnitId whose definition equals the configured start definition; the commander is spawned at tick 0 and sampling starts at tick 0) -- before latching, a definition match. Reserve = 0.65 if configured commander OR catalog `strategic.key_unit`, else 0.5. One helper is used by the hard continuation fence/decision (`continue_construction_risk`) and the fresh temporary-priority check (`construction_risk_priority_safe`).

## Root API acknowledgment

I see the source currently has bind_commander but your early note says with_commander. Please stabilize one and record it in final API; root will apply the runner.rs one-line binding once delivered. No need to create a second host field. Root currently owns Cargo; baseline compile and source LOS tests are running -j2.

## Claude handoff (ACH-1137) -- implemented, NOT yet compiled

Status: code complete, **unverified by Cargo**. I did not build: root owns the shared Cargo window and the live campaign is running; no private target was used. `rustfmt --edition 2024 --check` on the file passes (that is the only tool I ran). Please run the commands below in root's window.

### Files changed

- `crates/ach-minibar/src/opening/risk_runner.rs` only (production + inline tests). No `tests/opening_commander_reserve.rs` (the logic is `pub(super)`, so inline tests are the right place). runner.rs, catalog semantics, MiniBAR source untouched.

### API (risk_runner.rs)

- `RiskRuntime::bind_commander(&mut self, definition: &str)` and builder-style `with_commander(self, &str) -> Self` (currently `#[allow(dead_code)]` until wired).
- Private: `latch_commander`, `is_commander`, `reserve_for(&OwnUnit, key_unit) -> f64`, free `reserve_fraction(protected)`; consts 0.65 / 0.5.
- Fields `commander_definition: Option<String>`, `commander: Option<UnitId>`. `RiskRuntime::new(enabled, &siting)` signature unchanged.
- Authority: configured `OpeningConfig.starts[side].definition`; the unit id is latched at the first `sample_construction_risk` (the first monitor tick is tick 0, when only the spawned commander exists) as the lowest own UnitId of that definition; the latch is permanent. Before latching, a definition match is used. Not a name prefix, role guess or enemy state.
- Rule: reserve = 0.65 if configured commander OR catalog `strategic.key_unit`; otherwise 0.5. Used in all three sites: the `RiskConstructor` for the pure decision and the hard continuation fence (`continue_construction_risk`, one constructor value feeds both), and the fresh temporary-priority check (`construction_risk_priority_safe`). `construction_risk.rs` (pure policy, its 0.5/0.2 test constructors) unchanged.

### REQUEST FOR ROOT (one line in runner.rs, which I do not own)

In `OpeningHost::new`, the final field (runner.rs ~line 680) becomes:

```rust
risk: risk_runner::RiskRuntime::new(
    config.adaptive_economy.as_ref().is_some_and(|c| c.risk_priced_continuation),
    &siting,
)
.with_commander(&config.starts[side as usize].definition),
```

Until applied, runtime behavior is the old key_unit-only rule (so, 0.5 for armcom). Then remove the `#[allow(dead_code)]` if desired. Effect on frozen configs: only runs with `risk_priced_continuation = true` change (reserve 0.5 -> 0.65 for the starting commander); everything else is identical, and default-off schemas are untouched. Any earlier ACH-1131 result for the commander was effectively at 0.5.

### Tests added (inline, all in risk_runner.rs)

- `reserve_classification_protects_configured_commander_and_explicit_key_units_only`: pure table; unbound legacy = 0.5; configured `armck` start: commander id 5 gets 0.65, later armck id 9 gets 0.5, an armcom 0.5, explicit key unit 0.65; permanent latch; definition fallback before latching.
- `real_catalog_commander_is_protected_although_source_key_flag_is_false`: real `wind-inputs` catalog; asserts armcom and armck `key_unit` are false (the source/key-flag disagreement), commander still gets 0.65 and the armck 0.5.
- `damaged_commander_uses_the_65_percent_reserve_in_fence_and_priority_check`: real catalog + the real pressure fixture (armcom, armllt frame, armflea contact); commander health swept from 100% to 50% in 2.5% steps, bound vs unbound. Asserts binding only tightens, everything approved keeps >= 0.65 of max HP (from the recorded unsuppressed damage), priority is never granted when continuation was refused, and a health band exists where unbound approves and bound refuses for both the continuation fence and the temporary-priority check. Fixture helper `pressure_fixture_with(commander_health, bound)`; `pressure_fixture()` is unchanged (unbound), so the existing tests keep their old expectations.

### Commands for root (existing target, -j2, one invocation)

`cargo test -j2 -p ach-minibar --lib opening::runner::risk_runner` (target `runs/ach-809/target`, via your usual `CARGO_TARGET_DIR`). Expected: previous risk_runner tests plus 3 new ones pass. If the module path filter misses, use `-- risk_runner`. Watch two assumptions I could not run: (1) the 0.5/0.65 band exists in the sweep (analytically ~0.53-0.68 health for a flea-level threat), (2) the `kept >= 0.65` assertion assumes the fixture is `engaged` (the existing lease test shows it is).

### Limitations / follow-ups

- Wiring is a root edit; the commander id latch assumes the first risk sample sees the spawned commander (true: monitor runs at tick 0 when `economic` is set). If a future runner skipped early samples, the latch is conservative (a same-definition unit may be protected, never an ordinary one).
- Only the starting commander is the "configured commander"; multiple commanders/reinforcements are out of scope.
- Not touched, from ACH-1132: cover credit (finding 1) and Blocked-escape handling (alpha/lease work is already fixed by root).
- The ACH-1131 contract text and ACH-1133 report claim 0.65 for runs that actually used 0.5; correct the record when the wiring lands.
