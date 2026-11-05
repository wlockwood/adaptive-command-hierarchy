# ACH-1118: actor-legal defense siting prototype

Status: REVIEW / source delivered; root owns final pure-test rerun and Stage D native qualification. Only new `crates/ach-minibar/src/opening/placement.rs`, `tests/opening_placement.rs` and this report are placement-helper changes. No existing Rust/exporter/fixture/run files edited; no helper Cargo or native calls.

## API and legal knowledge boundary

`DefenseSiting::new(map:Arc<CompiledMap>,catalog:Arc<WorldCatalog>)->Self` materializes/reuses public tactical terrain per source movement class. `candidates(&ActorSnapshot,builder:UnitId,definition:&str,enemy_prior:Point2)->Result<Vec<DefenseCandidate>,AdapterError>` takes no simulation state or authoritative occupancy. Candidate fields are position, core opening BuildFacing, covered_assets, avenue_coverage, travel_seconds and reason; Clone/Debug/PartialEq support deterministic checks.

`candidates_near(&ActorSnapshot,builder,definition,enemy_prior,focus:Point2)` additionally seeds the caller's authored public approach/chokepoint and eight-point 80/160 rings around it. The original candidates API wraps the same private implementation without focus. Focus must lie on the public map, receives no hidden-state lookup, and bypasses none of the ordinary placement/body-route/range/obstacle filters. It enables distant middle-map siting instead of silently treating every chokepoint as an asset-local ring. Coverage can remain zero for a distant focus whose actual pressure is evaluated by root; a focus is not a usefulness certificate.

Builder must be owned, active, source-capable and have the requested defense in its source menu. Unknown movement class/body/speed is an error; blocked initial body clearance yields no candidates. The immutable map must match the snapshot. The caller supplies an authored/public avenue prior, never hidden live enemy state. Catalog lookups are limited to the requested build option, own units, and disclosed contact identities. Unknown/mobile radar echoes never reveal an invented static footprint. Known static ghosts remain conservative; disclosed position error expands identified static obstacles.

Known-only occupancy consists of public map features, own static footprints and identified static contacts. Undisclosed orientation uses a square encompassing either footprint orientation. Factories additionally reserve all four source-derived pad-to-exit corridors via native `factory_exit_geometry`, using the largest known product radius and actual yardmap. Corridors reject construction overlap but do not become invented fire walls or movement blockers. No heading is guessed from the enemy prior. The all-four policy is conservative and can reject a valid orientation-specific site.

## Candidate and route behavior

At most eight own active extractors/factories, sorted by identity, seed snapped 120/220 rings and public avenue flanks at 160/320/480 distances. An optional focus adds its center plus 16 nearby ring positions. Maximum 256 seeds and 192 returned candidates bound work. Native placement validation applies actual source footprint, water and slope constraints against known-only occupancy. No free authoritative placement oracle is consulted.

Routes use a separate known-static body-expanded occupancy grid and a conservative public-terrain whole-cell clearance mask. This avoids accepting cell-center shortcuts that graze actual bodies, while keeping exact known footprint reservations separate for placement. Native GridRouter is bounded to 4,096 expanded nodes per candidate; complete/already-at-goal routes or partial routes whose endpoint lies within actual source build-distance plus footprint reach can qualify. The approach is then sampled every four world units with true circular-body and known-cell clearance until actual build reach. Already-in-range construction still checks the builder's starting body. No unreachable route becomes direct movement.

The returned travel time is the length of this public clear approach divided by source speed. Search/cell conservatism may reject a valid narrow route; these candidates are a bounded safe subset, not an exhaustive pathfinder. Candidate routes are accessibility diagnostics, not an instruction stream that replaces native Build movement; root must qualify actual builder execution in the registered episodes.

## Coverage and ranking

Covered assets count assets with a covered incoming approach probe, not shots into friendly buildings. Avenue coverage is the fraction of bounded public approach probes within automatic ground-weapon reach and known-clear lines. Source firing origin offsets/heights, fixed/mount cones and script yaw restrictions are respected in the diagnostic. Facing aligns the strongest automatic damaging mount toward the public prior using cardinal build facings.

Range uses native `horizontal_reach` with the actual catalog range_model. No blanket elevation bonus exists. Uniformly raising a flat laser fixture changes no candidate score. Current armguard is nominal-range/low-mode: the prototype adds no high-ground range or high-mode approval. Terrain checks use public native Terrain::has_line_of_sight_3d plus known static fire-box checks. Cannon straight-segment clearance is explicitly labeled conservative/unqualified; it does not prove exact ballistic arc clearance, live LOS, aim timing, target-class mix or actual defensive value. Native firing probes remain mandatory before any useful-plasma claim.

Rank order is protected approach count, avenue fraction, travel time, x/z and facing. Definition/cost are fixed for a query; no metal-energy exchange or self-score fitness is invented. Root's real attacks and no-defense/local/choke controls determine defensive usefulness.

## Pure test evidence and corrected assumptions

Root observed intended missing-module/export RED before implementation. Initial root pure run passed four of five tests; elevated shelf reach failed. Body-expanded routing fixed the cell-center shortcut failure and admitted that shelf. The next run still failed a geometric band assertion. Source review found the synthetic fixture authored row-major heights into an x-major hello input, so its supposed x cliff varied in z, and max_slope=10 was incorrectly assumed to mean 10 degrees.

The fixture now explicitly authors x-major height columns and a native dimensionless max_slope=0.1. It verifies x-direction elevation and the actual returned 5x5 footprint's sampled height-difference/diagonal ratio, rather than a guessed forbidden x band. A sixth pure test verifies that no candidate occupies any of four native factory release corridors while some candidates remain. A seventh verifies a distant public focus yields near-focus sites absent from local rings while preserving blocked-map and out-of-bounds rejection and the result cap. Other cases cover snapping, bounds, own footprints, deterministic order, new own structures, static ghosts/error expansion, altitude-only invariance, blocked/unknown movement classes and facing. No needless textual source-guard tests remain.

Helper ran rustfmt and path-limited whitespace checks only. Root subsequently reported all seven pure placement tests GREEN. Stage D native siting still requires finite registered qualification; no passing native defense-placement claim is made here.

## Source slope fidelity limit

The current opening catalog includes build constraints; it does not omit them. Examples: armllt.max_slope=14, armlab=15, armguard=10; max_water_depth=0 and level_ground=false are recorded. MiniBAR catalog.rs copies max_slope directly into BuildConstraints; placement.rs compares `(max_height-min_height)/footprint_diagonal` directly against it. BAR Lua maxslope values are degree angles, while that native comparison consumes a dimensionless gradient.

The boundary needs a declared `tan(degrees*pi/180)` conversion for consistent planar units (14 degrees about 0.2493; 10 degrees about 0.1763), with provenance and tests. Even after conversion, whole-footprint coarse height difference is not full BAR terrain-normal/flattening parity. This helper deliberately changed no exporter, existing catalog or native constraint semantics and did not silently reinterpret source values inside a candidate score. Current source-backed steep-terrain fidelity remains unqualified; flat cases are unaffected.

## Independent factory recovery follow-up

At root's request, also prepared only new `runs/ach-1104/native-patch/factory-cancel.patch` and `tests/opening_factory_cancel_native.rs` after source review found canceled/destroyed product frames leave a surviving factory referencing a removed project. No sibling writes or main combined-patch edits by this helper.

Live world.rs baseline SHA256: `a528a521720c704b89e01c9b3f437e2098503ddd584cd07a8e4ae05f42e460e5`. Incremental patch SHA256: `a62bb1985336698845320c63d69a6d9a76bea604d8dcf556cdea1027aa38275e`. It resets a factory to Idle only if its Constructing/Releasing/ExitBlocked state references the exact removed project. Both explicit cancellation and linked product-frame destruction call the helper. Queue/repeat policy, source receipts and sunk-cost accounting remain intact; unrelated factory/project identity is guarded. Rustfmt parsed the in-memory modified source, and read-only sibling git apply --check passed.

The new native regression self-registers one Stage A call, maximum 400 ticks, then tests partial cancellation/no refund/final spend/new queue completion, followed by product-frame destruction/final ProjectLost spend/new queue completion in the same world. It checks new project/frame identities and total bank-plus-spend conservation. Root owns RED execution, application, rebuild, GREEN execution and combined-patch receipt. Preparation itself spent no native calls. Failed run evidence remains untouched.

Root reported call 20 failed at the intended stranded-factory assertion, applied the patch and retained it in the combined native patch, then call 21 exhausted the unchanged 400-tick horizon. The latter was a distinct fixture interference: the first successfully released synthetic unit remained stationary at the exit goal, correctly blocking the later release. The test now removes that already verified completed fixture product between probes (the synthetic source has no corpse), asserts removal refunds neither resource, and retains the original 400-tick horizon. Failure diagnostics now include tick, factory states and live project IDs/states/progress. No native mechanism or horizon was relaxed to hide the blocked exit. Root owns the corrected rerun and its outcome; both failed calls remain on record.

Root subsequently reported corrected factory recovery call 22 GREEN; total qualification usage then 22/48, with A=15. This is root's execution evidence, not a helper native call.

## Supplied source elevation probe preparation

New `tests/opening_elevation_native.rs` reads only the new terrain-inputs catalog/map; older A–C inputs remain untouched. One pure test factors catalog loading, public geometry, native placement, mount cone and range checks without constructing World. The stepping test self-registers exactly one B episode, maximum 900 ticks, and does not search seeds or geometry across attempts. Root must execute the pure test first and owns the native call/result.

Fixed declared geometry: source armguard at (640,512) on a 400-high flat shelf ending at x=704, followed by a 32-wide downward ramp; source armlab at (2080,512) on flat zero ground. Distance is 1,440, beyond the current catalog's **1,220** nominal range. Native horizontal_reach uses actual exported firing-origin/collision-mid fallback and target aim height; preconditions require a 32-unit margin inside the enabled downhill envelope, nominal-model exclusion, source low-mode Cannon, valid mount cone, legal source footprints/slope/water, and a clear public launch chord. Source armrad at (592,640) provides its actual 2,100 radar range; both owned units' source LOS ranges are insufficient. The world uses filtered sensing with radar position error 32, not an omniscient observer.

Assertions require an actual Radar contact, automatic native shot-sequence increase and positive CombatDamage to that source factory. No Attack, ground-target or SetFireTarget order is injected. The 2,900-health nonfiring source factory is supplied; no fabricated health, weapon damage or range override is used. Reported target damage is actual native damage, not the candidate coverage score.

Explicit exception approved by root: armguard source export has activate_when_built=false/onoffable=false; native spawn_active would leave it disabled, and ordinary SetActivation is unavailable. The supplied probe initializes only that guard entity's enabled/powered state true without changing catalog definitions. Normal commander-start guard activation is therefore still an optional-branch gate, as are actual affordability/build time and high-mode behavior. A passing supplied low-mode weapon probe cannot establish those claims or full BAR/Recoil fidelity. Root made no passive/onoff native semantic patch for this probe.

Helper ran rustfmt and whitespace checks on the new test only; no Cargo, World.step, native episode, old artifact write or GUI call. Pure geometry and native launch/damage results remain pending root execution at delivery.
