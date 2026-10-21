# ACH-826: adapter combat facts

Implemented in the shared ACH checkout; no native sibling edits and no commits.

Production files:

- `crates/ach-core/src/observation.rs`: publicly exported `CombatProfile` through the existing observation re-export, nested `UnitProfile.combat`, legacy serde defaults and omission, finite/nonnegative validation.
- `crates/ach-minibar/src/observation.rs`: adapter conversion from actual native definitions.

Field semantics:

- `radius`: native `UnitDef.movement.radius`, world distance units.
- `turn_rate_degrees`: native movement turn rate, degrees per second.
- `reverse_speed`: native movement reverse speed, world distance units per second.
- `nominal_dps`: sum of native `WeaponDef::paper_dps()` across weapons: standard damage times burst count times projectiles divided by reload; reload <= 0 produces zero. Native engine starts its reload clock at burst start (`minibar/src/engine.rs:3190`). This is a catalog comparison, not actual delivered DPS; armour, aiming, ammunition, damage duration, misses, target restrictions, long bursts, and resource availability can differ.
- `splash_radius`: maximum native weapon `area_of_effect`. Source verified as radius: `minibar/src/engine.rs:3943` and `:3983` copy it directly to `Impact.radius`; the canonical exporter uses `canonical["aoe"]["radius"]` (`scripts/make_catalog.py:95`). Adapter does not divide again.
- `front_limited`: strongest damaging mount by nominal DPS is fixed (`turret == false`) or has an existing restricted targeting cone (`max_angle_difference < 360`). Auxiliary restricted mounts do not classify an unrestricted primary. New physical yaw restrictions can be incorporated by root when the native field is available. No unit-name branches.

All fields default to zero/false. Missing legacy combat information reserializes without a combat key; a present partial combat object defaults omitted fields. All numeric combat facts must be finite and nonnegative. Zero is an unknown/unavailable sentinel for old profiles; consumers need conservative fallbacks.

Tests added:

- `crates/ach-core/tests/combat_profiles.rs`: three tests covering old JSON equality, partial/new JSON round-trip, and negative/NaN/infinite values for all five numeric fields.
- `crates/ach-minibar/tests/combat_profiles.rs`: two tests covering burst/projectile nominal DPS, native splash radius and mount restrictions; actual BAR `armpw`, `armflash`, `armrock`, `armwar`, `armart` snapshot values. Artillery differs in actual range and DPS, with 182 / 4.3 DPS and radius 37.5 asserted.

Minimal fixture additions (`combat: Default::default()`, 21 literals total) in `crates/ach-core/src/runtime_pacing_tests.rs` and `crates/ach-core/tests/{assault_navigation,assault_stability,asset_defense,coordinated_engagement,formations,hierarchy,navigation_intent,navigation_runtime,platoon_plans,platoon_policy,production_planner,selectors,sync_approach,tactical,withdrawal_approach,withdrawal_navigation}.rs`. No production platoon code edits.

Verification:

- RED: core new tests failed with missing combat API; adapter test compilation failed with missing combat initializer before conversion implementation.
- GREEN: `cargo test -p ach-core` passed the full suite.
- GREEN: `cargo test -p ach-minibar --test combat_profiles --test bar_curriculum` passed 2 new and 3 existing BAR curriculum tests.
- `rustfmt --edition 2024` on the four substantive Rust files and `git diff --check` for those files passed.

No learned feature/action, network architecture, or schema version changes. Fixture compilation was also verified with `cargo test -p ach-core --no-run` before full-suite execution.
