# ACH-1088: face known threats with restricted weapon arcs

Status: DONE. Reviewed by Codex on October 30, 2026.

Review disposition: Opt-in native idle restricted-cone alignment and ACH wiring are delivered. Mechanism qualification does not imply improved ridge outcomes; historical20-call comparison did not show that benefit.

Evidence and validation scope: [October 30 review](../../design-docs/ACH-Task-Board-Review-2026-10-30.md). Delivery closure does not enable an experimental default or establish promotion. Earlier status, owner and source-window notes below are historical.

---

Root integration checkpoint, October 25: optional per-side BotConfig wiring and full/compact artifact disclosure are implemented. Actual source-backed legrail/armart/armlab fixture checks both owning sides: an idle rear-facing legrail turns and damages the ground target only when enabled, without translation; armart already turns through its existing yaw-limit path and stays hash-identical off/on. The separate 20-call CLI comparison completes but shows no improvement on the preserved ridge pairs; movement orders may legitimately prevent the idle policy from activating. This is mechanism qualification, not broad tactical benefit. Full native suite passes 641 tests. [Results and replays](../../design-docs/ACH-Actionable-Terrain-Results.md); no default enabling or live campaign change.

Status: READY. Owner: Claude after ACH-1073 boundary delivery. Independent from elevation range and actionable route selection. Root owns shared ACH/build/native windows; announce exact sibling source ownership before implementation.

Read the recorded mechanism in [ACH-1071 report](ACH-1071-report.md), findings F4/F5. A cone-limited turret can stop with a known enemy in range but outside its hull-relative arc and never shoot again. Existing native idle alignment covers fixed/script-limited mounts, not every restricted cone. This affects ordinary combat and can obscure the measured benefit of terrain tactics.

Implement a separately identified, explicit opt-in correction after checking BAR/Recoil and local native sources. Preserve historical behavior when omitted. Keep firing angle limits authoritative: orient the hull through native turn-rate/kinematics rather than permitting the turret to aim backward or instantly rotating it. Known target selection must use the actor's real sensor/priority evidence; hidden enemy position is unavailable. Clear or update alignment on contact loss, target change, movement orders and destruction. Do not change elevation-range semantics to activate this unrelated correction.

Before native execution, write a finite comparison plan with a frozen runner/catalog/config: stationary cone-limited unit facing away from a legally known in-range enemy; unrestricted turret control; fixed/script-yaw control; moving unit; contact loss; the preserved mixed railgun pair. Measure hull/weapon headings, target-in-arc, first shot, projectiles/damage, movement and actor completion. Keep off-arm final hashes exact. Root schedules native calls/captures and reviews them. No long training or automatic promotion.

Tests should exercise the full target/turn/fire gate, source-backed angular limits and real shot evidence. A renderer-only direction change does not qualify. Preserve every failed/regressed family; do not loosen angles or score arrival as combat success.

## Tracking summary (2026-10-25)

Status: REVIEW. MiniBAR implementation and offline verification delivered; the ACH option wiring and the native comparison are root's to schedule. Owner: Claude.

Report: [ACH-1088-report.md](ACH-1088-report.md). Delivered in `../minibar` (additive, default-off, per owning side): `World::set_idle_arc_alignment_enabled(side, enabled)`, the alignment branch and pure helper in `world.rs`, and `weapon_mount_allows_target` made `pub(crate)`. MiniBAR `cargo test`, every target: 591 library tests pass (7 new, driving the real World with actual shots) plus all integration targets; clippy is clean on the library and `world.rs` is rustfmt-clean. Recoil check: only fixed (non-turret) mounts ask their owner to rotate (`onlyForward`, `WantOwnerRotation`), so MiniBAR was already faithful and this is a deliberate opt-in beyond the engine. The report records the limits (the hull turns to face the target exactly, automatic target choice still ignores arcs), the proposed ACH wiring (a default-off `BotConfig` option, the runner call, a contract id in the configuration identity) and a finite 20-call native comparison with acceptance declared up front. Nothing was run natively and the preserved mixed railgun pair has not been re-run.

## Claim and ownership (Claude, 2026-10-25)

Status at claim: ACTIVE. Claimed; the ACH-1073 MiniBAR milestones are delivered and its ACH boundary is waiting on root's window, which this task does not need.

**Recoil check (read this session).** `WeaponDef.cpp:572` sets `onlyForward = !turret && ...`, and `Weapon.h:74` makes `WantOwnerRotation()` return `onlyForward`. So Recoil asks the OWNER to rotate only for fixed (non-turret) mounts. A turret restricted by `maxAngleDif` just refuses targets outside its cone (`CheckTargetAngleConstraint` in `TestRange`) and its owner does not turn for it. MiniBAR's current behavior for an idle cone-limited turret is therefore faithful to Recoil; this task is a deliberate, explicit, default-off gameplay policy beyond the engine, and is labeled that way, not a bug fix.

**Design (stateless, reuses the native turn path).** An opt-in World flag per owning side (`set_idle_arc_alignment_enabled(side, enabled)`), off by default; per side so a paired comparison changes one bot, not its opponent. When on and a unit has no movement order, has a current legal target contact (ordered or automatically acquired, never memory or a ghost), the target is within an eligible automatic mount's reach, no eligible mount can already bear on it, and at least one eligible restricted-cone turret exists, the existing zero-throttle hull-alignment destination toward the target is used (the same mechanism the fixed-mount branch already uses). The hull then turns at its own `turn_rate`; the turret is never rotated instantly and never aims backward; the firing cone stays authoritative. The decision is recomputed every tick from current observations, so alignment clears on contact loss, target change, a movement order or destruction with no stored state. The cone test is the engine's own `weapon_mount_allows_target`.

**Exact sibling ownership (all additive and default-off).** `../minibar/src/world.rs`: one private field and a public setter (excluded from `state_hash`, like `witnessed_destruction_enabled`), the extended alignment condition in `prepare_combat_commands`, and tests. `../minibar/src/engine.rs`: a visibility change only, `weapon_mount_allows_target` to `pub(crate)`. No ACH crate is touched; the ACH wiring (a bot option that calls the setter) is root's integration and is specified in the report. Builds are `cargo test` of the minibar crate with a private `CARGO_TARGET_DIR`, as before; no ach-workspace build and no native episode.
