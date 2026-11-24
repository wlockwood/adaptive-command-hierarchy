# ACH-1301: Terrain Route Contract Gaps & Minimized Counterexamples

Scope: source-only contract verification of [`crates/ach-core/src/terrain.rs`](../../crates/ach-core/src/terrain.rs), [`crates/ach-core/src/terrain_route_guards.rs`](../../crates/ach-core/src/terrain_route_guards.rs), and [`crates/ach-core/src/terrain_route_policy.rs`](../../crates/ach-core/src/terrain_route_policy.rs) via [`crates/ach-core/tests/terrain_route_contracts.rs`](../../crates/ach-core/tests/terrain_route_contracts.rs). No native `World` or training loop was used, and route-learning readiness ([`ACH-1092`](ACH-1092-route-learning-readiness.md) / [`ACH-1054`](ACH-1054-terrain-choice-learning.md)) remains `BLOCKED`.

## Covered Contract Expectations
1. **Supplied passability versus absolute height & post-legality height preference**: Movement-class passability is supplied directly; slope-to-passability conversion is not tested. Passable plateaus at elevation `500.0` route cleanly; isolated peaks (`800.0`) inside an impassable moat still appear in `TerrainService::high_ground_candidates` and must be filtered by `TerrainService::route` before use.
2. **All-terrain vs Bot vs Tank layers**: Identical `ElevationGrid` heights produce strictly separate `route` results across `TANK`, `KBOT`, and `ALLTERRAIN` `MovementLayer`s.
3. **Asymmetric cells & narrow exits**: Non-square grids (`64x32`) show asymmetric `ChokeDiagnostics::{axial_passable_width_x, axial_passable_width_z}`; exact tangency (`dist^2 <= radius^2`) blocks exit corridors cleanly.
4. **Unknown classes & missing adapter facts**: Unknown movement classes return `Ok(None)` from `TerrainService::passable` and `Err(TerrainError::UnknownMovementClass)` from `route`; unprofiled contacts return `Err(TerrainError::UnknownThreat)` from `DisclosedThreat::from_contact`; `route_features` retains explicit `0.0` knowledge indicators (`shortest_elevation_known`, `shortest_width_known`) instead of inventing values.
5. **Deterministic threat avoidance**: Repeated `route_candidates` calls against identical `DisclosedThreat` inputs produce structurally equal `shortest` and `safer` candidate sets; serialized byte equality is not asserted.

## Minimized Counterexamples & Source-Only Gap Findings

### Gap 1: Same-cell chord obstacle exposes conservative cell-center limitation in strict `route_with_obstacles`
- **Source location**: [`crates/ach-core/src/terrain.rs#L625-L645`](../../crates/ach-core/src/terrain.rs#L625-L645).
- **Minimized counterexample**: Coarse `128x128` grid (`KBOT`), unit radius `8.0`, `start = (148.0, 64.0)`, `goal = (236.0, 64.0)` (both in cell `(1, 0)`), static obstacle at `cell_center(1, 0) = (192.0, 64.0)` with `radius = 16.0`.
- **Observed behavior**: `segment_with_obstacles_clear(start, goal)` fails on the direct chord, `endpoint_cells(allow_endpoint_fallback = false)` checks only `cell_center(1, 0)` (which is inside the obstacle), and `route_with_obstacles` returns `Err(TerrainError::NoRoute)` even though adjacent open cells `(1, 1)` / `(2, 1)` form a clear path (`route_with_constraints(..., |_, _| true)` succeeds).
- **Narrow repair proposal**: Allow `route_with_obstacles` (when `from == to` and `cell_center(from)` is occluded solely by `TerrainObstacle`s rather than terrain passability) to evaluate adjacent `±1` clear neighbor cell centers, preserving exact obstacle clearance without relaxing terrain guards.

### Gap 2: Clear goal point rejected by `route_with_obstacles` when its cell center is obstructed
- **Source location**: [`crates/ach-core/src/terrain.rs#L646-L657`](../../crates/ach-core/src/terrain.rs#L646-L657) & [`#L690`](../../crates/ach-core/src/terrain.rs#L690).
- **Minimized counterexample**: Coarse `128x128` grid (`KBOT`), radius `8.0`, `start = (64.0, 64.0)`, `goal = (360.0, 64.0)` in cell `(2, 0)`, obstacle `(center = (320.0, 64.0), radius = 20.0)`.
- **Observed behavior**: `passable("KBOT", goal, 8.0) == Ok(Some(true))`, yet `route_with_obstacles` returns `Err(TerrainError::NoRoute)` while `route_with_constraints` finds the clear neighbor connector into `goal`.
- **Narrow repair proposal**: Consider enabling the bounded `TerrainObstacle`-only endpoint fallback (matching `route_with_constraints` semantics) in `route_with_obstacles` as well, while keeping terrain-blocked cells strict.

### Gap 3: Circular-only footprint abstraction
- **Observed behavior**: `TerrainService` models moving bodies strictly as a single scalar `radius: f32`. Elongated/rectangular ground units (`[width, depth]` footprints when stationary or turning in narrow asymmetric apertures) rely on inscribing/circumscribing circle bounds, so adapter safety depends on which bound is supplied: a circumradius can conservatively enclose the footprint, while an inradius alone cannot establish clearance for its outer corners. Actual adapter binding and dynamic Native occupancy are not qualified by these tests.
- **Narrow repair proposal**: Keep scalar `radius` on the fast routing grid; document circumradius vs inradius explicitly when binding catalog unit footprints into `obstacles` or `choke_diagnostics`.
