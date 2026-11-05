# ACH-1215 report: true static-footprint facts for generic route/station facts (patch)

Written for: root, who reviews, applies and compiles the patch in the shared source window. Status: delivered for review. Files (NEW): [ACH-1215-footprints.patch](ACH-1215-footprints.patch) and this report. Nothing was applied to the repository or to `runs/ach-1208/frozen-source-v5`; no Cargo, preview, native process, World, optimizer or budget was used, and the shared index and every old artifact are untouched. No physical qualification is claimed; this is a measurement fix, not a tactical change.

## The defect it addresses
`CombatProfile::radius` is a movement/collision circle. For armlab it is 42, but the 6x6 footprint has half-extents 48 and a corner distance of about 67.9, so a circle of 42 does not enclose the building. `terrain_choice_facts::measure_path` (and anything built on the same nominal circles) can therefore report `own_structure_clear = Some(true)` for a path that clips the footprint. Example from the tests: radius-12 mover passing 55 units from an armlab center is "clear" against the circle (42 + 12 = 54 < 55) but only 7 units from the footprint edge.

## What the patch changes
Base: immutable `runs/ach-1208/frozen-source-v5/ach/` (apply with `git apply -p1` from that root).

| Path | Change | Base SHA256 |
|---|---|---|
| `crates/ach-core/src/static_footprint.rs` | NEW, 652 lines incl. 13 tests, rustfmt-clean, LF; sha256 `e56a8d3324fa657dc474972e734d92c039410288e4907091a3dbe8e3fd5220d8` | n/a |
| `crates/ach-core/tests/static_footprint_facts.rs` | NEW, 6 snapshot-level tests, LF; sha256 `bfdbedb7aa544218c98b4bea4ac864d8f0b932bfe65b0834a8f574b908aa2ada` | n/a |
| `crates/ach-core/src/lib.rs` | +1 line (`pub mod static_footprint;`); file is CRLF, so that hunk carries CR bytes | `ec897183340bb722022c30cee3f097dc1fb4871a52050707fdbad07e23e5bde8` |
| `crates/ach-core/src/observation.rs` | `CombatProfile.static_footprint: Option<StaticFootprint>` (skip when none) + one `valid()` clause | `d7acfed3664dcf1827ab819bf61a9e738401e7714b66936fb8371bac37146611` |
| `crates/ach-core/src/terrain_choice_facts.rs` | import + NEW `measure_path_shapes` beside `measure_path` | `42bae9d59ff945125f931a5571b6c605946a7b377cd10d33fde170f1a18ca974` |
| `crates/ach-minibar/src/observation.rs` | adapter helper `static_footprint(d)` + one populating line | `d7a7d593aee3b38316b5ed486e2ad6db482dfc90e68b437439f7ae6d7fb5c857` |

The patch is 37,071 bytes, sha256 `b290d200c50252b0a064f3556e07019f0fdfbaf3d1b904e7332f433941727234`. It touches no controller, RNG, reward, config default or existing test.

## Design
- **Fact.** `StaticFootprint { cells_x, cells_z }` is the catalog footprint exactly as disclosed (1..=64 cells each), carried as an optional `CombatProfile` field. Absent means unknown, never "no footprint"; legacy JSON parses to `None`; the field is omitted from the wire when `None` (so `CombatProfile::default()` and every historical profile serialize byte-identically) and is strict (`deny_unknown_fields`) when present. `valid()` re-checks the range because deserialization bypasses the constructor.
- **Population.** Only the MiniBAR adapter, only for non-mobile structure/factory definitions with a stated footprint, and only inside the existing `height_aware_catalog` branch (the same opt-in precedent as `aim_height`), so historical observations, recordings and fingerprints do not change. Nothing is inferred from the radius. Whether to give this its own explicit switch instead of riding the height-aware opt-in is root's call.
- **Shapes.** A structure is a rectangle (half-extent = cells x 8 per axis), a mobile body (including an inactive product frame) stays a circle. An identified contact's `position_error` expands the rectangle, never reveals a hidden unit. A structure without a footprint is `unknown_shape_bodies` and can never produce a positive answer.
- **Orientation.** The pure module supports `Orientation::Known(Cardinal)` (axes swap for east/west, non-square footprints). The adapter glue always uses the conservative `UnionOfCardinals` square, because this patch does not prove an owned facing from `own_kinematics.heading` (that mapping was not verified). The report fields `union_orientation_bodies` and a provenance line say so.
- **Predicate.** `evaluate_path` tests a COMPLETE polyline: exact segment-to-rectangle distance (Liang-Barsky touch test plus endpoint/corner candidates, exhaustive for two disjoint convex shapes), segment-to-circle for circles, closed tangency counts as blocked. `clear` is `Some(false)` as soon as any known shape blocks, `Some(true)` only when every body is known, else `None`. It also reports `min_margin`, the old circle model's answer for the same bodies and `circle_model_understates`.
- **Compatibility.** `measure_path` and `PathFacts` are unchanged (no new field, no changed number); the new `measure_path_shapes` sits beside them.
- **Public map blockers.** Not part of the actor snapshot, so every result carries `unavailable: "immutable public map blockers are not part of the actor snapshot"`. Nothing claims they were checked.

## Verification, and exactly what it is
- `git apply --check` and an actual apply onto a copy of the frozen bytes succeed (autocrlf off); the result is byte-identical to the verified edited files. The edited ach-core/adapter files are rustfmt-clean; the base files were clean too.
- **The patched `ach-core` was compiled with plain `rustc` 1.95, edition 2024 (not Cargo)**, using the existing prebuilt `serde`/`serde_json` rlibs from `runs/ach-809/target/release/deps` read-only and writing only to the session scratchpad. `ach-core` depends on nothing else, so this is the real crate, not a stub. One pre-existing, unrelated dead-code warning (`terrain_positioning.rs`). To build the lib's unit-test binary the include_str fixture `tests/fixtures/ach895-yield.json`, absent from the frozen snapshot, was copied from the live tree into the scratch copy only.
- Executed there and passing: the 13 `static_footprint::` unit tests; the 6 new `tests/static_footprint_facts.rs` tests; the 6 existing `tests/terrain_choice_facts.rs` integration tests (unchanged behavior); the 19 existing `terrain_choice::` unit tests. A mutation check of 14 breakages on the geometry module killed 14 of 14 (one survivor, `<` for `<=` at exact rectangle tangency, led to a new test).
- **Not executed:** the rest of the `ach-core` test suite; any compile of `ach-minibar` (the adapter edit assumes `d.strategic.footprint` elements convert with `u32::from`, as the type `[u16; 2]` in the native-patch world suggests, and that `ach_core::static_footprint` is reachable by that path); every downstream crate; Cargo in any form. The exhaustive-literal risk was checked by search (no `CombatProfile { ... }` literal outside `..Default::default()` lists `aim_height`), but only the ach-core literals were actually compiled.

## Gaps against the task text (not done)
- **Admission/capture threading.** `measure_path_shapes` is a new fact function; terrain station admission, the route navigator and the capture path do not call it yet, and nothing turns it on. That is deliberate (no silent enablement of interventions or learners) and is the next, separate step.
- **Public map blockers** are reported unavailable, not included.
- **Proven owned orientation** is not threaded (see above).
- **Shared rectangle helper.** The opening release-lane code has its own rectangle helper; this patch does not extract or unify it, so two formulas exist until root decides on an extraction. The cell-to-half-extent convention (x8) is the one the task page states, not a re-derived one.
- **Tests:** no explicit kinked multi-segment case beyond the per-segment loop, and no mask-passable-cell public-blocker case (none exists to test). All other listed cases (armlab counterexample, all cardinal facings and non-square footprints, contact uncertainty, missing legacy facts, inactive frames, endpoint segments, budget exhaustion, unchanged default behavior) are covered above.
