# ACH-1123 compact power geometry

Status: original five synthetic tests passed in root's focused checks. Source-real wind follow-up delivered after root's native variable/high-wind initialization failures; awaiting root's focused rerun of eight pure tests. This is the explicit commander opener's public geometry helper, not a general late-game clustering policy or a wind-selection policy.

Owned files: new `crates/ach-minibar/src/opening/compact.rs`, `crates/ach-minibar/tests/opening_compact.rs`, and this report. Root owns module registration, shared integration, Cargo and native qualification. No World, native call, Cargo, Git operation or sibling write is performed by this worker.

Delivered API:

```rust
pub struct ProposedFootprint {
    pub definition: String,
    pub position: Point2,
    pub facing: ach_core::opening::BuildFacing,
}
pub struct CompactPowerPlan {
    pub sites: Vec<(String, Point2, BuildFacing)>,
    pub defense_site: ProposedFootprint,
    pub reason: String,
    pub estimated_travel: f32,
    pub cluster_radius: f32,
}
pub fn plan_compact_power(
    map: &CompiledMap,
    catalog: &WorldCatalog,
    snapshot: &ActorSnapshot,
    builder: UnitId,
    mex: Point2,
    definitions: &[String],
    reserved: &[ProposedFootprint],
    enemy_prior: Point2,
) -> Result<CompactPowerPlan, AdapterError>;
```

Both structs derive Clone/Debug/PartialEq/Serialize/Deserialize and deny unknown fields. `estimated_travel` measures total routed commander distance, not seconds, through initial mex, supplied power order and the covering LLT. Build distance plus rotated footprint reach determines where the commander may stop; center distances alone do not measure construction travel. `cluster_radius` is the maximum power/mex center distance plus footprint circumradius from the first mex. Future factory entries reserve the actual source-facing pad-to-exit corridor as well as the building footprint.

The planner uses bounded 96/112-unit candidate grids and a deterministic beam of 16, optimizing aggregate construction travel before cluster extent. The first mex is reserved before considering any power site. Existing legal static knowledge, requested prior power sites and caller-declared future reservations constrain placement. All energy buildings retain at least 16 world units of footprint separation. Native public placement primitives preserve snapping, orientation, water and slope constraints; legal body-clear public routes estimate access. No live World occupancy/preview oracle or fake observed structures are needed. Every proposed power/LLT footprint excludes the commander's initial clear body station.

All requested power definitions and source `armmex`/`armllt` must be in the actual owned builder's menu. Unknown class/body/speed/definition, non-power definitions, empty requests, more than nine power sites, blocked geometry or absence of a single covering tower produce an explicit error. No scattered fallback or native success is invented. The caller chooses the wind-aware count from the real public wind contract separately.

The original five tests cover four 6x6 solar footprints around an initially absent 4x4 mex, one 500-range synthetic LLT, source snapping, 16-unit gaps and a high-build-reach zero-travel control; deterministic mixed solar/wind order; an explicit future factory and its source-facing exit; blocked movement, cliff slopes and unsupported inputs; fully reserved geometry. Root reported these five GREEN. The worker formatted the tests and production, but ran no Cargo/native command.

Source-real follow-up: the original beam selected power layouts by travel before checking the eventual tower. Actual source wind generators (87 tall) and solars (76 tall) can occlude the LLT's downward firing rays; the synthetic 100-high firing origin did not expose this. Each partial layout now carries the remaining source-qualified LLT sites. Every power addition must preserve one separated tower site and all source range/arc/terrain/static firing checks for every existing and new target before travel-based pruning. Final body-clear tower access remains required. The source LLT range is 430, not the initial test assumption of 500; no range or LOS guard was relaxed.

Three additional pure fixtures load committed `examples/bar-opening/scenarios/opening-adaptive-{no-wind,variable-wind,high-wind}.json` and their committed public maps/catalog. They construct an explicitly synthetic tick-zero commander snapshot from source health, build reach 145, body radius 14 and disclosed starts, without constructing a World or stepping native state. All three check both sides, the actual requested mix (4 solar; 1 solar/5 wind; 1 solar/3 wind), finite travel, full-footprint 430-range coverage and tower separation. These are public geometry regression fixtures, not additional native qualification. Root owns the focused rerun and any remaining native episodes.

Limits to retain in integration: finite candidate/beam search cannot prove a global optimum or that all reachable layouts were searched. Coverage is a public static range/arc/line diagnostic for the complete proposed cluster, not proof of future enemy approach, LOS, native steering, timing or actual shots. Proposed footprint reservations express policy intent rather than observed entities or free world placement queries. Root's source/native qualification remains authoritative.
