# ACH-1051: Public terrain facts and tactical query service

Status: CORE SERVICE IMPLEMENTED / ROOT WIRING VERIFIED. See [integration results](ACH-1053-terrain-integration.md): shared actor terrain and own movement classes are wired, nine service tests pass, malformed native-mask preflight is fixed and tested, workspace 810 tests pass. Owned worker source: `crates/ach-core/src/terrain.rs`; focused tests: `crates/ach-core/tests/terrain.rs`. No shared runtime, observation, adapter, model, viewer or native-engine edit by this worker. No Cargo/native calls or new caches by this worker.

## Data and integration contract

`TerrainKnowledge` is an engine-independent, serde-typed immutable public map with schema version 1, `map_size`, `heights: ElevationGrid`, `passability: Vec<MovementLayer>` and `metal_nodes: Vec<PublicMetalNode>`. Height fields match native scalar-grid coordinates: `cols`, `rows`, `origin_x/z`, `step_x/z`, `values`, row-major `z * cols + x`. Height entries are samples at actual world coordinates. Movement fields match native passability source: named actual `movement_class`, `cols`, `rows`, `cell_size_x/z`, row-major `passable`. Movement cells occupy areas from origin `(0,0)` and must cover the declared map extent. Classes are never inferred from unit names, height or another class's mask.

Public metal nodes retain native `x`, `y`, `z`, `yield_value`; they do not assert live occupancy, ownership, extractor readiness or an energy valuation. Native quantized height conversion must decode `offset + sample * scale` at the original sample coordinates. Missing/out-of-height-grid elevation returns unknown, without extrapolating or inventing flat terrain.

Root owns `Option<Arc<TerrainKnowledge>>` actor wiring, actual own-unit movement-class disclosure, serde `rc` support and one-time prepared-map sharing. This service adds no actor choice, automatic tactical movement, reward or learned feature. The existing 64-input model shape remains unchanged. ACH-1049's native fixtures use 97 × 49 height samples and 96 × 48 class cells at 64-unit spacing for a 6144 × 3072 map; ACH-1050 independently preserves native quantization in replay evidence.

Full `validate()` scans data once. `service()` validates once and returns an immutable borrowed `TerrainService`; retain that service across a batch of queries. Recreating it repeats validation and is not intended inside every 30 Hz snapshot check. Caps are 262,144 entries per grid, 32 movement layers, 2,097,152 total grid entries, 4,096 public metal nodes and bounded finite extents/heights. Validation rejects malformed dimensions/lengths, duplicate classes, invalid coordinates, nonfinite samples/yields and mismatched movement extents. Validation caps apply to the decoded object; this is not a custom streaming JSON allocation guard.

## Pure query behavior

| API | Facts returned and limits |
| --- | --- |
| `elevation(point)` | Bilinear actual sample height or unknown; no combat modifier. |
| `passable(class, point, body_radius)` | Explicit mask plus conservative circular-body/map-edge clearance. Unknown class is `None`, not open ground. |
| `route(class, start, goal, radius, threats)` | Deterministic cardinal grid path; exact segment-to-blocked-cell body checks, no diagonal corner cutting. Physical length, straight-line distance, detour ratio, disclosed-threat cost and expanded nodes are reported. |
| `route_candidates(...)` | Shortest static grid route and, when distinct, a legal-risk alternative. Both expose the physical detour price and measured disclosed-field cost. |
| `high_ground_candidates(class, region, radius, limit)` | Body-clear local height maxima with actual elevation, local relief and known-neighbor count. No route-reachability, tactical-superiority or bonus-damage claim. Flat terrain yields no invented high point. |
| `choke_diagnostics(class, point, radius)` | Raw axial passable widths, body clearance and one-step cardinal exits. These are local cross-section facts, not proof of a global bottleneck or a surround plan. |

Routes use only static masks. Native dynamic occupancy, structures, features, collision, turning, speed, timing and line of fire still govern execution. A grid search can miss a continuous path that requires off-center placement; it must not be called a native reachability proof. Searches stop after 65,536 expanded cells with a distinct `SearchLimit`, rather than falsely reporting unreachable. Body clearance is conservative at blocked-cell tangencies and symmetric under mirroring.

Optional `DisclosedThreat` fields have private construction: `from_contact(snapshot, id, penalty)` requires a current actor contact and an identified legal profile. The field uses disclosed position, weapon range and position error, preserves its source/tick and rejects unknown profiles instead of treating an unidentified army as zero risk. No referee field is accepted through this API. The caller must refresh these observations before a live decision; a cached static map does not make a stale threat current. Penalty is an explicit cost per path unit inside disclosed range/error, not a casualty probability. Unknown threats remain a separate uncertainty for future parent decisions.

No unconditional choke avoidance or hill reward is implemented. Candidate facts can support a later bounded learned or parent-authorized choice between occupying high ground, controlling both choke exits or taking a longer open route. Any native elevation effect must be demonstrated separately; this module supplies no blanket combat bonus.

## Verification

Tests were authored before implementation. Nine tests cover row-major/bilinear coordinates and serde; authoritative differing classes and unknown/outside queries; narrow route versus body-buffered open bypass; mirrored body tangency; disconnected diagonal cells/no corner cutting; same-cell segment/body checks; mirrored high points and flat maps; legal contact risk with explicit detour alternatives/unknown profiles; malformed/extreme map data. Scoped `rustfmt --edition 2024` completed. Root owns focused Cargo, adapter-sharing and strict Clippy verification; this worker does not claim those outcomes or native qualification.

## Outpost curriculum: source-supported staged proposal

Native MiniBAR already exposes `StrategyAction::Build { builder, definition, position, facing, mode }`, `World::preview_build`, `issue_build`, construction progress and builder task states for travel/site waiting/construction. Public resource-site observations use native metal-node yield and reservation state. These are native capabilities, not an ACH implementation: current `CoreCommand` and `ach-minibar` command translation expose factory queue/cancel operations, not builder construction. Static terrain/metal data alone does not close that gap.

1. **Scout a site and route.** Choose among disclosed metal nodes using the builder's actual class/body radius, public terrain alternatives and legal scouting/contact uncertainty. Validate arrival and observation disclosure; no construction or outpost-learning claim yet.
2. **One extractor with a budget.** Add explicit parent build-site/definition/facing authority, builder lease, separate metal/energy reservation, legal placement preview, and typed build/progress/completion/cancel feedback. Bind build options, build distance, footprint and placement restrictions to actual capabilities. Measure native completion, spending and realized income. Do not expose authoritative hidden occupancy through an unfiltered preview.
3. **Radar and armed defense.** Place real sensors and damaging weapons with constructible footprints, free routes and actual range coverage of the site/entry. Compare declared build orders, such as extractor-first versus defense-first, under the same budget and deadline; do not assume a universal sequence. Include construction interruption and recovery.
4. **Hold versus expand.** Only after the command/feedback path works, compare protecting the operating outpost, reinforcing it or expanding elsewhere. Report income over time, interruption, separate resource spending/losses, surviving builders and actual fire participation. Operations/site selection and learned economy tradeoffs require a new explicit curriculum and evaluation contract.

This staged proposal does not add Build commands, change rewards, claim learned outpost construction, or authorize an unbounded training/native campaign.

## Independent root-wiring review and extractor caveat

Read-only review found no hidden-enemy disclosure in the new static map conversion or actual own movement classes. The prepared map is converted once, shared through `Arc` and retained for final observation; actor validation checks terrain schema/map-size metadata rather than rescanning grids at 30 Hz. Scout filtering drops detached own movement-class entries. The new fields are absent from the existing policy encoders, and legacy optional-field deserialization remains supported. `EconomyOutcome` uses native generated/spent/overflow counters separately from stored stock; it is whole-side accounting, not extractor-only income or an actor input. Root reports focused adapter/economy tests passing; this worker ran no Cargo/native checks.

One concrete acquisition issue was reported to root: `from_compiled_map` originally materialized declared passability dimensions before checking core size/header caps. Publicly mutable compiled dimensions can disagree with private packed bits, causing an indexing panic during sampling rather than an adapter error; oversized dimensions can also allocate before core rejection. Root accepted the finding and owns a preflight/checked-native-validation fix. No full-grid scan should be added to the 30 Hz actor path as a substitute.

For ACH-1052, BAR's inspected `units/ArmBuildings/LandEconomy/armmex.lua` declares `extractsmetal = 0.001`, costs 50 metal/500 energy and energy upkeep 3, but **does not declare `extractrange`**. The current exported `extract_range = 500` is the explicit fallback in MiniBAR `scripts/prepare_from_replays.py`, not demonstrated BAR extraction-radius parity. `apply_canonical_fields` does not establish that extraction rule.

Native discrete-metal placement (`src/placement.rs`) reserves the **first** authored node within the extractor range, while `CompiledMap::metal_yield_at` (`src/map.rs`) chooses the **maximum** eligible node yield, not the sum. Runtime income (`src/world.rs`) is `extracts_metal * metal_yield_at(...)` for each active contributing extractor; separate extractor outputs are then added. Continuous-only placement, when no discrete node is in range, uses a separate overlapping-extractor-range rejection. Consequently, reserved-node identity can differ from the highest-yield node used for income, and neither one extractor per apparent node nor independent nearby-node income is guaranteed. Overlapping-site curriculum must explicitly test reservation, snapped placement and income identities; continuous/discrete behavior and BAR/Recoil parity remain separate qualification questions. Public node yield alone is not a proven realized income rate.

## Tracking summary (2026-10-24)

Status: IMPLEMENTED / WIRED AND VERIFIED. Owner: GPT-6.1 Sol Medium /root/orderly_withdrawal + root.

[Public terrain service](ACH-1051-terrain-service.md); shared actor knowledge/actual own classes, body-clear route/high-point/choke facts, metadata-only poll validation, malformed native masks rejected. Nine service/five adapter tests pass.
