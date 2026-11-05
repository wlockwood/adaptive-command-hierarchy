# ACH-1088 report: opt-in idle alignment for restricted-cone turrets

Author: Claude, 2026-10-25. MiniBAR implementation plus a finite native comparison plan. Default-off and additive: with the policy off the engine is unchanged and every existing test and hash is intact. No ach-workspace build, no native episode, no capture and no training was run; nothing under `runs/` was written. Nothing here is promoted. Labels: **verified** (executed by MiniBAR's own tests), **source-verified** (read, not executed), **proposal**.

## 1. What it is, and why it is an opt-in

The mechanism being corrected is recorded in [ACH-1071 report](ACH-1071-report.md) F4/F5: an idle ordinary peer ended with its hull facing south while a known enemy sat 113.6 degrees off its axis, outside the 210-degree (half-arc 105) cone of its turret, and it never fired again for 250 ticks.

**It is not an engine bug (source-verified).** In Recoil `WeaponDef.cpp:572` sets `onlyForward = !turret && ...` and `Weapon.h:74` makes `WantOwnerRotation()` return `onlyForward`, so only fixed mounts ask the owner to rotate. A turret restricted by `maxAngleDif` refuses targets outside its cone (`CheckTargetAngleConstraint`, called from `TestRange`) and its owner does not turn for it. MiniBAR already mirrors this. The change is therefore a deliberate gameplay policy beyond the engine, and is named and switched as one.

## 2. Implementation (all in `../minibar`, additive)

| Where | Change |
| --- | --- |
| `src/world.rs` | A private per-side flag `idle_arc_alignment: [bool; 2]` (default off, excluded from `state_hash`), the public setter `set_idle_arc_alignment_enabled(side, enabled)` (an invalid side is ignored), a new `else if` after the existing fixed-mount alignment branch in `prepare_combat_commands`, and the pure helper `restricted_arc_alignment_needed`. |
| `src/engine.rs` | `weapon_mount_allows_target` is now `pub(crate)`. Visibility only. |

**Semantics.** For a side with the policy on, a unit with no movement order, a current legal target contact (ordered or automatically acquired from the side's observations; never memory or a ghost), the target within an eligible automatic mount's reach, no eligible mount able to bear on it from the present heading, and at least one eligible turret restricted by a cone narrower than 360 degrees, takes the established zero-throttle hull-alignment destination toward the target. The hull then turns through the native `update_movement` at its own `turn_rate`. The turret is never rotated instantly or backward, the cone stays authoritative (the helper uses the engine's own `weapon_mount_allows_target`, including elevation), reach uses the nominal range or the height-aware model as appropriate, and shields, interceptors, manual mounts and mounts that cannot damage the target class are ignored. Flying participants are left alone. Nothing is stored: the decision is recomputed every tick from current observations, so it clears on contact loss, target change, a movement order or destruction.

## 3. Verification (executed)

MiniBAR `cargo test`, every target: **591 library tests pass** (561 originally, 23 from ACH-1073, 7 new here) plus all integration targets. Clippy shows nothing on the new code (the only errors are two pre-existing `approx_constant` literals in `tests/sensors.rs`); `rustfmt --check` is clean for `world.rs` and the change touched no one else's lines (deletions unchanged at 69). The new tests drive the real `World` with actual hitscan shots:

| Test | What it proves |
| --- | --- |
| off, facing away | with the policy off the unit never fires and the hull never turns over 150 ticks |
| on, facing away | the hull turns no faster than `turn_rate` (90 deg/s, 3 deg per tick), never translates, the first shot comes no earlier than 45 ticks (the cone could not contain the target before) and no later than 120, and at the first shot the target is inside the 30-degree half-cone |
| hash-identical controls | an unrestricted turret, an in-arc unit and a fixed mount have bit-identical trajectories and `state_hash` with the policy on or off |
| immediate fire | an unrestricted turret and an in-arc unit fire at once in both modes |
| movement order | a Move order keeps authority over alignment (identical trajectory and hash) |
| target destroyed mid-turn | the hull stops turning once the target is gone |
| per side | enabling the opponent's side, or an invalid side, leaves this side's unit identical to the policy off; enabling this side really differs |

A renderer-only direction change would not satisfy these: each asserts shot evidence, heading, position or the state hash.

## 4. Limits of this implementation

- **The hull turns to face the target exactly, not just into the cone.** It over-rotates by up to the half-arc, and can move another mount's arc off a different target. A refinement would stop once inside the cone with a margin; that needs state and is not done.
- **Automatic target choice still ignores arcs.** `automatic_target_candidate` picks the nearest in-reach contact even when another candidate is already inside the cone. Recoil's auto-targeting excludes out-of-cone targets. Making acquisition arc-aware is a separate, default-changing correction.
- **Single focus.** The decision is made for the chosen target only; no multi-target or threat-priority logic.
- **A unit with `turn_rate` 0 never aligns.** Units with a script yaw limit and a cone are still covered by the established branch for the yaw part only.
- **It cannot be used as evidence about terrain tactics until the comparison below runs.** The ACH-1071 mixed pair is the motivating case but has not been re-run.

## 5. ACH wiring (proposal; root's integration)

The setter is per side so a paired comparison can change one bot without changing its opponent. Suggested wiring, none of it done:

1. A `BotConfig` option `idle_arc_alignment` (default false, skipped from serialization when false) so old configs and fingerprints are unchanged.
2. The runner calls `world.set_idle_arc_alignment_enabled(side, true)` while building the world for that side.
3. Record the contract in the configuration identity and manifest (`motion_overrides` or `mechanics`) under a new id such as `idle-arc-alignment-v1`, so a source hash alone is not the only evidence of the setting.
4. Optional measurement-only telemetry: a per-tick `target_in_arc` flag for each armed unit and the count of idle-in-range-outside-arc ticks (the ACH-1071 report proposed the same).

## 6. Finite native comparison plan (not run; root schedules and reviews)

**Frozen inputs:** one frozen runner built from the source state that contains this change and the ACH wiring, with its SHA recorded; the frozen ACH-1068 catalog, ridge map and scenarios for the preserved pairs; the synthetic cases below authored once, hashed before execution; fixed seeds; no retries; no training; no promotion.

**Synthetic cases** (each run twice, policy off and on for the controlled side; 6 cases, 12 calls): (1) stationary cone-limited unit facing away from a legally known in-range enemy; (2) unrestricted-turret control; (3) fixed or script-yaw control; (4) moving-unit control with a Move order; (5) contact loss, with the target leaving sight mid-turn; (6) in-arc control.

**Preserved pairs** (4 calls each, 8 in total): the mixed railgun pair (`ridge-mixed` with terrain positioning off and with `mobility_refuge`) and the singleton pair, each with the policy off and on for side 0. This is where the ACH-1071 mechanism either disappears or does not.

**Total:** 20 native calls, two full captures (the two mixed policy-on arms), the rest compact.

**Measure, per unit:** hull heading and weapon heading each tick, target-in-arc, first shot tick, shots, projectiles and damage events, path and movement, final tick, actor completion, actor/referee agreement and the final state hash.

**Declared acceptance, before any call:**
1. Every policy-off arm reproduces the final-state hash of the same runner without the option; where a preserved hash is compared, the runner identity difference must be stated.
2. The three hash-identical controls (unrestricted, in-arc, fixed) and the moving-unit control are identical with the policy on and off.
3. In the policy-on synthetic case the first shot follows the native turn time and the unit fires with the target inside the cone; after contact loss the hull stops turning.
4. The preserved pairs are reported as measurements. No outcome gates them, a worse result is retained, angles are never loosened, and arrival is never scored as combat success.

## 7. Unknowns

- Whether the policy changes the preserved mixed pair is unmeasured. The policy-on arm could also create new effects (over-rotation, the peer facing a different threat), which the comparison is designed to expose.
- Per-call wall time of the native runs is not recorded anywhere I could read.
- The ACH option, its name and its place in the fingerprint are proposals for root.
