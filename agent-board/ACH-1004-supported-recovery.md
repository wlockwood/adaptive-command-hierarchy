# ACH-1004: supported annulus recovery prototype

Isolated prototype ready for review and native qualification. Main Rust files remain exact995 at handoff. No native episode, release build, model/reward change, or new public flag was performed. Cache809 is released.

## Contract and implementation

The failed1000 recovery changed flash7297 at345, long before the diagnosed late pawn7300 at960. At345 no distinct teammate has the artillery focus in its own firing range; at960 three teammates have useful range on the flash focus. [ACH-1002](ACH-1002-recovery-contract.md) records that causal distinction and its limits. Neither endpoint legality nor the shared Engaged stage proves safe timing or support.

`CombatPositioner` now computes explicit per-request `allow_annulus_recovery`. The mover must belong to current engagement, be nonheld, and have a current matching-mission nonexpired mover proposal. A distinct teammate must meet those same engagement/hold/authorization conditions and the existing `shared_fire_target::eligible_shooters` checks: active, living, combat, known damaging profile, non-front-limited, current focus with bounded contact error and own-range eligibility. The additional condition is `distance + contact_error <= own.range * 0.98`. UnitExecutor validates roster ownership upstream; recovery cannot expand the authorized proposal cohort.

The allocator grants only this extra recovery permission. Original preference reservation, complete lattice search and overlap search finish for every unit first, so all formerly placed stations remain exact. Only still-unplaced nonfixed requests with permission, positive minimum firing distance and positive annulus width receive the unchanged bounded108 probes. Every probe passes the unchanged legal and strict pair-clearance predicates. Zero-minimum disks, impossible/fixed requests, and denied requests keep the original search and blockers.

The four waypoint bounds use `boundary_margin`, retaining the separately established1000 caller hard-guard correction; this tightens margin checks rather than relaxing any constraint. Caller CancelOrders, shared-focus choice, pacing, travel policy, masks, rewards and public schemas remain unchanged.

## Verification

- `runs/ach-1004/red-unsupported.log`: adding a denied recovery request to the broader prototype initially fails, because the pawn is incorrectly placed; the new permission guard fixes it.
- `red-process-disabled.log`: deliberate mutation setting the actual process caller's permission alwaysfalse fails the process regression at960 with blocked pawn7300. This proves standalone helper/allocator tests cannot mask disconnected wiring. The actual gate was restored before final checks.
- `green-core.log`: **391 ach-core tests pass**, zero failures. Includes captured345/960 support geometry plus allocator behavior, an actual `CombatPositioner::process` integration test, expired/other-mission supporter proposals, and exclusion of self-only/dead/inactive/held/nonengagement/unauthorized/out-of-range/front-limited/unknown-profile/nondamaging/stale/error-invalid support.
- Captured process integration uses the observed pawn/support positions and reserved blocker stations in a reduced deterministic scene; it is not a replay of all prior controller state. It checks345 remains blocked with CancelOrders and960 obtains a station only with current mission-authorized support.
- Existing annulus geometry/fixed/packing/path/authority/map/forward guards and order tests pass. Zero-minimum disk and exact original-lattice control explicitly grant permission, so they independently verify the minimum-radius guard and old-placeable parity.
- `clippy.log`: strict ach-core all-targets Clippy passes. `fmt.log`: rustfmt check passes, empty output.

One initial345 fixture incorrectly used the opposite flank bearing and was corrected against the captured reservation geometry before final verification; `initial-misfixture.log` is retained and is not counted as a valid regression RED. Literal precision was shortened to equivalent f32 values for strict Clippy. No failed native outcome was discarded or recategorized.

Commands used existing809 debug cache, two jobs, `CARGO_PROFILE_DEV_DEBUG=0`, `CARGO_PROFILE_TEST_DEBUG=0`, `CARGO_INCREMENTAL=0`, with isolated Rust mtimes refreshed before compilation:

```powershell
cargo test --manifest-path runs/ach-1004/work/ach/Cargo.toml -p ach-core --target-dir runs/ach-809/target -j 2
cargo clippy --manifest-path runs/ach-1004/work/ach/Cargo.toml -p ach-core --all-targets --target-dir runs/ach-809/target -j 2 -- -D warnings
rustfmt --edition 2024 --check runs/ach-1004/work/ach/crates/ach-core/src/formation_slots.rs runs/ach-1004/work/ach/crates/ach-core/src/combat_positioning.rs
```

## Portable handoff and identity

Patch: `runs/ach-1004/supported-annulus-recovery.patch`, SHA256 `216266685c66f714ce47bd688bc15a2dea45ce570409d0ee045524eb70002cde`. It applies to restored995 and changes only `formation_slots.rs` and `combat_positioning.rs`, including their focused tests. Detailed raw/LF hashes, archive/copy scope, main995 equality at handoff, log hashes and CSS provenance are in `runs/ach-1004/source-receipt.json`.

| Candidate | Raw SHA256 | LF-normalized SHA256 |
|---|---|---|
|formation_slots.rs|cb780a31f2408f8ff309835e5c92215080a53bf1ff2995aa3c4cccf2c7c6804b|489ad7459a7c8aca9a70886599f2d4fc5c3d7f9480f03a05e2918bf020422350|
|combat_positioning.rs|30f12176ca0c4f7fb6681f1f1a08d53542ed1c6036c05ed0a7a749e3cfad429f|23a35b95ce6c6fafead5085ffd057b13fb5de44cac7be38e812ba63bcd301ff7|

Base995 archive was extracted under `runs/ach-1004/work/{ach,minibar}`. Missing CSS was supplemented unchanged at `ach/crates/ach-runner/viewer/style.css` from1000's frozen build-identity CSS, SHA256 `5e550238f080bee677c04d70d0b16ee95e036c309138bc07eb03b88c902c60d1`. MiniBAR source remains archive-exact. These ach-core checks do not claim release/native identity or outcomes.

The support gate is a necessary tactical permission for new recovery, not proof of line of fire, sustained support, safe physical transit, casualty parity, or productive training. Root review, merged workspace verification, all20 original native cells with unchanged caps, participation replay review, and the separately predeclared stress outcomes remain required. Any regression blocks default integration.
