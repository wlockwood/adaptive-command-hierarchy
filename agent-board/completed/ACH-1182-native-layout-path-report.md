# ACH-1182 native opening path diagnostic: source delivery

Implemented a feature-gated raw static path diagnostic. Latest prospectively registered evidence verifies all408 static path rows across six original shortlist orientations and two original heldout serpentine mates; three negative fixtures pass. Heldout use was geometry/path validity only. No World, fitness/learning operation or layout-qualification receipt was produced. [Complete eight-layout source/hash handoff](../../runs/ach-1182/path-validity-handoff.md) and [machine-readable sources/rows/hashes](../../runs/ach-1182/path-validity-handoff.json) contain the final raw evidence.

The first authorized nine-attempt budget remains spent and unchanged: six layout processes exited zero, three negative-fixture attempts failed/remain unknown, and its324 explicit searches yielded210 verified static-positive rows plus114 clearance unknowns. Later9+2 attempts were separate prospective contracts, without refunds/replacements. [Original receipt summary](../../runs/ach-1182/static-receipt-summary.json), [forensics](../../runs/ach-1182/static-clearance-forensics.md), and [original completion](../../runs/ach-1182/native-static/continuation-completion.json) retain all prior evidence.

Owned files: new `crates/ach-minibar/src/opening/paths.rs`, new `crates/ach-runner/src/bin/ach-opening-paths.rs`, additive feature-gated export in `opening/mod.rs`, and narrowly scoped features/bin declarations in both crate Cargo manifests. No main opening runner, terrain navigation, protected-site/escort source, MiniBAR sibling, frozen configuration or historical evidence changed. The opt-in `native-opening-paths` feature isolates the diagnostic from default production opening builds.

## Invocation and contract

```text
ach-opening-paths --scenario EXISTING_CONFIG --qualification NEW_PATH_CONTRACT --out NEW_DIRECTORY
```

No arguments or `--help` prints usage without loading inputs, preparation, queries or a World. Missing/duplicate/unknown options are refused. A valid invocation requires a NEW path-specific one-call contract. The registrar checks exact source scenario, map, catalog, executable, optional wind-contract SHA256 and a pinned output directory, a future Unix-seconds deadline, and finite query/search/waypoint limits. It uses the existing append-only locked qualification registrar; exhausted or changed contracts cannot refund a call. Output must be absent with an existing parent. Relative output declarations are resolved against the contract directory; scenario catalog/map/wind paths resolve against the scenario directory.

Required contract fields (this is a schema illustration, not an executable contract or receipt):

```json
{
  "schema_version": 1,
  "purpose": "opening_layout_paths_v1",
  "max_calls": 1,
  "max_captures": 0,
  "expectations": ["raw source-profile all-node static route evidence"],
  "max_queries": 128,
  "max_search_nodes": 65536,
  "max_waypoints": 1024,
  "not_after_unix_seconds": "<future integer UTC epoch seconds>",
  "scenario_sha256": "<exact SHA256>",
  "map_sha256": "<exact SHA256>",
  "catalog_sha256": "<exact SHA256>",
  "executable_sha256": "<frozen executable SHA256>",
  "wind_contract_sha256": "<exact SHA256 when adaptive_energy is present; otherwise omit>",
  "output_path": "<pinned new directory; absolute recommended>"
}
```

The call is consumed **before `prepare_opening`**, because preparation can already inspect native egress routes. The non-clone registered token binds the prepared effective configuration; retained scenario/map/catalog/contract/wind copies are checked before preparation, and prepared receipts are checked afterward. Failures retain a consumed-call `failure.json`; successful output commits raw `result.json` via a pending file. A separate root global budget must own any collection of one-call envelopes.

## Raw evidence and boundaries

The helper reuses native `CompiledMap`, `OccupancyGrid`, `GridRouter`, `RouteRequest` and source `factory_exit_geometry`. It constructs no World. For every public discrete metal node it records, for each side:

- Commander route from its actual declared start, using its source movement class and radius.
- Each source-defined factory builder's geometry probe from the same commander start (explicitly labeled a probe, not a spawned builder).
- Each prepared factory builder's source build-pad, release-goal and exterior prefix, then its ordinary route to that node. Factory definition, facing, snapped position, footprint and prepared job index are recorded; the own factory body is excluded only for the checked prefix and remains in the ordinary route grid.

Current closed-catalog pure checks confirm armcom `commanderbot`, radius 14, and armck `bot2`, radius 13.5. Unknown/absent map movement classes, unsupported/nonmobile builder geometry, missing factory builder geometry, overlarge maps and unbounded requests fail closed. The tool never invents passability from height. Native statuses, bounded waypoints, path length and expanded-node counts are retained. Search/waypoint exhaustion remains unknown reachability. Every node retains a row, including a blocked prefix or endpoint; no outcome-based subset is substituted.

The static projection includes public static map blockers and the factory under test, represented as the SOLID rotated footprint rectangle. Native yardmap c/i/y/e passable lanes are blocked by this overapproximation. Negative rows and route lengths therefore cannot establish native yardmap or live World parity. Live mobiles and other future construction are absent. Exact swept-disk checks enumerate every intersected terrain-mask and occupancy cell using each layer's actual geometry; center/cardinal sampling was rejected and replaced after independent review. Node goals are public centers, not proof of live build-station admission. Preparation may make its own bounded egress searches; `native_router_queries` counts explicit diagnostic searches only. No AR-05 pass field or `opening-layout-qualification` receipt exists.

## Source verification

Normal shared Cargo reservation, existing release target, `CARGO_INCREMENTAL=0`, `-j2`. Initial positive parser and contract tests failed against intentional stubs (exit 101), then passed. Final review reproduced two additional assertion failures for bare scenario filenames and retained-input drift; both now pass after the fixes.

Final commands:

```text
cargo test --release -j2 -p ach-minibar --lib --features native-opening-paths opening::paths::pure_tests -- --nocapture
cargo test --release -j2 -p ach-runner --bin ach-opening-paths --features native-opening-paths pure_tests -- --nocapture
```

Reviewed pre-freeze results were 13/13 helper and 3/3 CLI pure tests; [review fixes GREEN](../../runs/ach-1182/review-fixes-green.log) and [CLI GREEN](../../runs/ach-1182/feature-parser-green.log). They cover diagonal swept-disk clearance, anisotropic cells, thin cells, preserving completed/deferred rows and deadline checks immediately before preparation/search. Deadline checks govern admission; an owned process wrapper bounds synchronous in-flight work. A subsequent pure fixture-schema regression reproduced missing content_hash ([RED](../../runs/ach-1182/fixture-schema-red.log)), then 14/14 passed after the cfg(test)-only fix ([GREEN](../../runs/ach-1182/fixture-schema-green.log)). No native operation ran in these pure filters. Earlier 7/2 counts and sampling statements describe superseded versions.

The ignored `opening::paths::native_fixtures::named_slope_obstacle_and_blocked_release_prefix` fixture was attempted under the first prospective global budget. All three cases were globally charged before its owned process. The first registered locally, then JSON deserialization failed because content_hash was absent, before map preparation/router work. The next two cases did not execute and remain charged unknown without refund. The frozen failed executable and original contract remain unchanged. Current source now fixes that test payload, but a new frozen executable and prospective budget are required before any native repetition.

Production builds/freezes completed under the shared reservation. [Identity](../../runs/ach-1182/frozen/identity.json) pins default ach-opening SHA256 d74615e087cce55865f2894b5e477fbe583266ef271f1dac290a49c711749157, feature-enabled diagnostic SHA256 91a3096f77160f5caed1e1d5ff54a17a5e0d932ed2b9d0a4d95d31206b88103f, fixture test executable, exact source snapshots and pre/post source equality. [N4 bundle](../../runs/ach-1182/frozen/production-bundle.json) additionally pins evidence/learn executables; no initializer or World ran here. Diagnostic build command: `cargo build --release -j2 -p ach-runner --bin ach-opening-paths --features native-opening-paths`. Default ach-opening is built separately without that feature.

Root has accepted a follow-up source scope: retain bounded native candidates on unknown rows, structured first clearance failure, and contract-selected inflated search radius as a heuristic. Actual collision-radius verification remains the sole static-positive guard, with one planned search per origin/node and no retry/fallback. A separate new maximum-nine-attempt family is authorized prospectively, subject to source review, new freeze and registered exact inputs; none of that new authority changes the original nine spent attempts.

## Final reviewed follow-up evidence

Root accepted source paths.rs SHA256 `9ba13b92fd5e0c29d8065a4c937811899cbea3845a75dab177d6cce65d0dd95c` after reviewing the frozen-to-current diff and18/18 focused pure tests. CLI3/3 pure checks also passed. New frozen diagnostic SHA256 `dfb1c548cc5f35ab88fc54634ecf80ec7b54bad268f149bad4e6030e1a593083`; new fixture executable `dedd03d4779c4ac720f47459221d84fbd4e40d70cb77015ae8ba21f6ebae8e15`. [New source/build identity](../../runs/ach-1182/static-v2/frozen/identity.json) records source pre/post equality. Default opening and all earlier frozen binaries remain unchanged.

The NEW9 manifest SHA256 `6e03486bcf36904647e15b15564ca30a2f43457b64d76aefbc3234663d71f841` was posted before launch: three fixed negative cases and six fixed non-heldout layout groups, one child,48MiB including its new frozen payload,10GiB free floor,20-minute deadline. All7 processes exited zero, all9 attempts registered; negatives passed and324/324 rows verified. Output13,916,814bytes, elapsed5.406seconds. [Completion](../../runs/ach-1182/static-v2/native-static/completion.json).

Root then authorized NEW2 heldout-serpentine geometry-only calls. Manifest SHA256 `b13107cc3c9532dee99100f151d7887450ab1de4d7525e6d7d96ec72dacf824a` was posted before launch, same frozen diagnostic/policy,16MiB new namespace,10GiB free floor, before02:05PST. Both processes exited zero,42/42 rows each verified, no fitness/World/tuning. Output942,378bytes, elapsed2.016seconds. [Completion](../../runs/ach-1182/heldout-validity/completion.json).

`search_policy=inflated_grid_half_diagonal` adds exactly16×sqrt(2)/2 to the source radius for the one candidate search:13.5→24.813709 and14→25.313709. The unchanged swept-disk verifier uses the ACTUAL source radius13.5/14; wider search is a heuristic only. Candidate paths remain bounded and retained even for unknowns, with first failure segment/cell/occupant provenance. Inflated-search failure is unknown, not false unreachability. Default `actual_radius` behavior remains compatible. Independent pure retained-JSON audits checked every408 endpoint/path and1,526 swept segments with no new queries. These static positives still do not claim private live-World movement/release, native yardmap parity or AR06 success.
