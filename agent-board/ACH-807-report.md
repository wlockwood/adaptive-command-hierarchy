# ACH-807 report: observed legacy asset defense

Status: DONE (sub-agent). No commit, no push. Files changed:

- `crates/ach-core/src/brains/platoon.rs` (+124 lines, lines 112-238): new `PlatoonController::assignment_observed`, four public tuning constants (`ASSET_LEASH`, `SQUAD_SPACING`, `MAX_SPACING_STEPS`) and three private ones. `assignment` (line 240) is byte-for-byte unchanged.
- `crates/ach-core/tests/asset_defense.rs` (new, 12 tests).
- This report. `runs/ach-807/` holds the separate cargo target dir and RED/GREEN logs (`red.log`, `green1.log`, `green2.log`, `green-final.log`).

Not touched: `platoon_plan.rs`, `runtime.rs`, `navigation.rs`, MiniBAR, Lua, training inputs. The tree compiled throughout (root's concurrent ACH-806 edits did not break ach-core while I built).

## Problem recap

ACH-805: legacy Defend squads hold at `order.region.center` (+40 per squad index on z), about 1,000 units from the factory they protect, and never react to pressure on it.

## Design

`assignment_observed(order, squad, units, snapshot)` starts from `self.assignment(...)` and only ever changes `anchor` (and clears `target` for a self-contradicting order). Every other field (key, revision, kind, region, rally, deadline, expires, may_retreat, preset_revision, units) is the historical value, so mission region, deadlines, and the EmergencyRetreat/Preserve deviations stay binding exactly as before.

1. Applies only to `kind == Defend` with `success == ProtectUntil{target}` while `order.issued <= snapshot.tick < min(deadline, expires)`. Anything else (Hold, Raid, Delay, Withdraw, Defend with another success condition, Defend before issue or at/after deadline) returns the historical assignment unchanged.
2. Asset = `ProtectUntil.target`, which must equal `order.target`. If they differ, the order is self-contradictory: historical anchor and `target = None` (so the squad controller's `tactical_mode` cannot start protecting "another" asset). If the asset is not an own, active, health>0 unit in the snapshot (absent, dead, inactive, or the id is only an enemy contact), the historical assignment is returned unchanged. No other own unit is ever substituted.
3. Anchor with no threat: exactly the asset position.
4. Threat: a contact counts when it is `current()` (LOS/radar/sonar, never remembered/ghost), `age_seconds <= 2.0`, finite, its id is not an own unit id (never the own factory), it has an identified profile in `snapshot.profiles` with `role == Combat`, and it is within `profile.range + 64` of the asset (it can fire on the asset). Unidentified, unknown-catalog, builder, stale, and remote contacts are ignored (range is never guessed). The threat nearest the asset (ties by id) is used; contact order is irrelevant.
5. Firing position: the standoff reach is the shortest positive range among the squad's live assigned units (so every member can fire). Step from the asset toward the threat by `clamp(gap - 0.65 * reach, 0, ASSET_LEASH=256)`, snap to a 32-unit grid (to avoid re-issuing the anchor, and resetting the formation, on every contact tick), re-bound to the leash. An attacker already within reach of the asset gives step 0, so the squad stays on the asset and engages. A far attacker is met at most 256 units out and never beyond the attacker: no chasing.
6. Squad spacing: `((squad-1) % 5) * 40` added to z (legacy was unbounded `(squad-1)*40`). Squads 1 and 6 therefore share an anchor; the formation executor's own slot offsets (32 per slot) still separate their members.
7. Legality: anchor is map-clamped, region-constrained, map-clamped again; if the result is still not inside both region and map, the historical anchor is kept. The formation executor additionally applies its own region-32 guard and map inset downstream.

Reuse notes: nothing new is introduced beyond one method; `Region::constrain`, `Point2::toward/clamp`, and `ActorSnapshot::current_contacts/profile_for_contact/own` are reused.

## RED / GREEN log

Process: stub `assignment_observed` that delegated to `assignment` plus the constants (so the tests compile), then the 12 tests.

RED (`runs/ach-807/red.log`): `cargo test -p ach-core --test asset_defense` -> `2 passed; 10 failed`. The two passes are the legacy-contract tests (`historical_assignment_is_unchanged`, `observed_assignment_is_deterministic_and_leaves_inputs_untouched`), expected to pass against a delegating stub. The 10 failures are the new behavior tests.

GREEN 1 (`green1.log`): implementation in -> `11 passed; 1 failed`. The failure was my own test geometry: `attacker_shelling_the_asset_from_range...` placed the attacker east of the asset, but the region edge is only 176 units east of the asset, so the region binding (correctly) clamped the anchor. The test was moved to a western attacker; the east-side clamp is covered by `region_and_map_bounds_stay_binding`. No production change was made for this.

GREEN 2 / final (`green2.log`, `green-final.log`): `12 passed; 0 failed`.

Also green: `cargo test -p ach-core --test protection --test platoon_plans` (25 + 9 passed), `cargo test -p ach-core --lib` (7 passed). `rustfmt --edition 2024 --check` on both files: clean. `cargo clippy -p ach-core --all-targets`: no warnings. All with `CARGO_TARGET_DIR=...\runs\ach-807\target`; the full workspace was not run.

## Tests (`tests/asset_defense.rs`)

| Test | Covers |
| --- | --- |
| `historical_assignment_is_unchanged` | legacy formula and fields |
| `asset_far_from_region_center_stays_the_anchor` | anchor is the factory 1,024 from region center; rest of the assignment equals legacy |
| `squad_spacing_is_bounded_around_the_asset` | spacing 40, bounded, wraps, stays legal for squads 1-40 |
| `immediate_attacker_on_the_asset_can_be_engaged` | attacker 100 from asset stays within shortest member range |
| `attacker_shelling_the_asset_from_range_gets_a_bounded_forward_firing_position` | steps toward a long-range attacker, within leash, shortest member can fire |
| `threat_selection_ignores_contact_order_and_picks_the_nearest_to_the_asset` | determinism/order |
| `remote_contact_cannot_drag_the_defense_away` | contact at region center, a distant contact, and a 3,000-range contact all cannot move the anchor beyond the leash |
| `missing_dead_or_incorrect_asset_does_not_protect_another_unit` | absent (with another factory alive), dead, inactive, id is only an enemy contact, `target`/`ProtectUntil` mismatch |
| `stale_unknown_and_non_combat_contacts_do_not_move_the_defense` | remembered, ghost, aged radar, no identity, uncatalogued, builder, contact bearing the factory's id or a squad member's id; a real threat is still honored beside them |
| `region_and_map_bounds_stay_binding` | asset on region rim, asset outside region, asset and attacker at the map corner, spacing past the map edge |
| `unrelated_and_inactive_missions_keep_the_historical_assignment` | Hold/Raid/Withdraw/Delay, Defend without ProtectUntil, at/after deadline, before issue; control that the in-window case does change |
| `observed_assignment_is_deterministic_and_leaves_inputs_untouched` | purity |

## Exact runtime call for root

At the legacy platoon site (currently `runtime.rs` ~line 805, `|| self.platoon.assignment(order, id, units.clone())`), replace the fallback closure with:

```rust
|| self.platoon.assignment_observed(order, id, units.clone(), s)
```

where `s` is the per-tick `&ActorSnapshot` already in scope there (the one used for `controller.update(&a, s)`). Do this only on the non-directive (legacy/no plan directive) path; the terminal override (`a.kind = Hold/Withdraw`) after it is unaffected (a terminal mission is outside the active window anyway, and `fallback` ignores the new anchor semantics apart from holding position).

Fields read:

- Order: `kind`, `success` (`ProtectUntil.target`), `target`, `issued`, `deadline`, `expires`, `region` (plus everything `assignment` already reads: `id`, `revision`, `rally`, `deviations`).
- Snapshot: `tick`, `map_size`, `units` (the asset and the assigned members: `active`, `health`, `position`, `range`), `contacts` (`current()` visibility, `age_seconds`, `position`, `identity`, `id`), `profiles` (`range`, `role`). No referee ledger, no hidden state, no world state outside `ActorSnapshot`.

## Limitations and notes for qualification

- The anchor changes as threats move. `FormationExecutor::select` resets slots/phase/dwell when the anchor changes; the 32-unit grid snap limits this but a moving threat can still re-issue the anchor every few ticks. Watch for mode-dwell churn in real runs.
- The executor still chooses its own contact (`a.target` is an own unit, so it falls back to the contact nearest the anchor, any distance) and in Charge/Kite modes moves toward it inside the region guard. `assignment_observed` only fixes where the squad stands; the Hold mode (the legacy Defend default) goes to the anchor. A Tactical selector in Charge/Kite can still leave the leash toward a far contact (within the region); that path is in `formations.rs`/`squad.rs`, out of scope here. If qualification shows drift, the follow-up is to clamp executor goals to the asset leash.
- Unidentified (e.g., radar) contacts never move the anchor. Holding on the asset still lets in-range members auto-fire.
- The leash/margin/standoff constants (256 / 64 / 0.65, 2.0 s age, 32 grid) are reasoned defaults, not tuned; they are `ASSET_LEASH`, `THREAT_MARGIN`, `STANDOFF`, `MAX_CONTACT_AGE`, `ANCHOR_GRID`.
- An asset outside the mission region cannot be defended on its footprint; the anchor is the nearest legal point (tested). That is a mission-authoring problem.
- The anchor is the asset center, so units may stand on the factory footprint and be pushed to its edge by pathing; the engine, not the controller, resolves that.
- Spacing wraps modulo 5, so squads 1 and 6 share an anchor.
- No native/MiniBAR run was made; root qualifies real opponent pressure.
