# ACH-925 report: neutral native features in the referee playback

Status: DONE as a focused patch. Nothing in the main tree was edited except this report and the ACH-925 row of the board. Developed in an isolated lean copy (`runs/ach-925/work`), no Git writes, no dependency, controller, core, model, training or MiniBAR changes.

Patch: `runs/ach-925/ach-925.patch` (14 files, +1285/-8, sha256 `da9c1c1e275c2d56e16166ddd0bdab4520a2734d7d11ed1fcae2260a120a72f1`). `git apply --check` against the current main tree passes. Apply with `git apply runs/ach-925/ach-925.patch`.

## Design

What is captured. MiniBAR materializes captured map cover and runtime wrecks/heaps as `EntityRole::Feature` entities with owner `u8::MAX` (`minibar/src/world.rs` `insert_static_feature`, `destroy_entity`). The capture selects neutral features by that native role and ownership, never by a definition-name prefix (`__map_feature/`) and never from player units (owner < 2). `ach-minibar/src/observation.rs:20` already skips `StrategyEntityKind::Feature` for actors, so actor snapshots never saw them and still do not.

Where. `crates/ach-minibar/src/replay.rs` (patched file line numbers): `ReplayCapture.neutral_features: Option<Vec<ReplayFeature>>` (line 61 struct, `#[serde(default, skip_serializing_if = "Option::is_none")]`), DTOs `FeatureKind`/`ReplayFeature` etc. (77-176), `is_neutral_feature` (178), `FeatureTracker::observe` (201), `describe_feature` (286). `capture_replay` constructs the tracker at tick 0 (465) and calls `observe(&world)` after each native `step()` and hash check (505); the tracker takes `&World` only and runs after the original polling/step/hash code, so it cannot affect the simulation. `crates/ach-runner/src/inspector.rs:44` adds the top-level `neutral_features` payload key only when the capture has it.

DTO `ReplayFeature` (all exact ids are strings):
- `id`, `kind`, `definition`, optional `native_feature_id`, optional `source_entity`.
- `position`, optional `heading`, optional `footprint {min_x,min_z,max_x,max_z}`, optional `radius`, optional `fire_height`, `blocks_movement`, `blocks_fire`.
- `health_basis`, `max_health`, `first_tick`, `health` (change history of `{tick, health}`), optional `removal {tick, cause}`.

Truthfulness rules:
- Kind comes from provenance: `map_feature` = present at tick 0 and matched one-for-one by bitwise position to `world.map.static_blockers` (otherwise `unclassified`); `wreck` = created by a native `WreckCreated` event whose source is not a feature; `heap` = created by `WreckCreated` from a tracked feature; `unclassified` = origin not evidenced.
- Map features use the captured blocker's own definition name, feature id and axis-aligned footprint, fire height (0 is "unknown/none", not a height) and flags. They carry no native heading, so `heading` is omitted. MiniBAR gives them one proxy hit point, labeled `health_basis: simulator_proxy`, never presented as BAR health.
- Wrecks and heaps use the catalog corpse definition: radius (cylinder), fire height from the definition's collision bounds, health, and the dying entity's heading and id. Shapes are the simplified collision geometry, not BAR meshes, and the viewer legend and detail panel say so.
- Destruction is native state: the tracker compares the entity store every tick. Removal tick is the first native tick at which the entity is absent (exact even when frames are sampled), and cause comes from the same step's `EntityDestroyed` (`destroyed`), `Reclaimed` (`reclaimed`) or neither (`unclassified`). It is never inferred from lost contact and is never labeled "witnessed".
- `None`/absent = "not recorded" (old payloads); `Some([])` = recorded empty map.

Viewer (`crates/ach-runner/viewer`): `model.js` validates records (string numeric ids, known kind, finite geometry, ordered ticks; invalid ones are rejected and counted), evaluates presence/health at the displayed world frame's tick, returns `state.features = null` for actor modes (never an empty list) and for `snapshot` in referee mode `{recorded, tick, present, removed, rejected}`. `select` gains a distinct `feature` kind that only resolves in referee state. `app.js` adds a "Neutral features" toggle (disabled when unrecorded or in actor views), neutral grey shapes (solid rectangle for map footprints, dashed circle for wrecks, dotted for heaps, heading tick when native), a legend entry, a status line ("N neutral features present", "... destroyed (native event) at tick T", "not recorded in this replay", or the referee-only boundary note) and a selection detail panel with the proxy-health disclosure. Features sit behind units in z-order and clicks bias toward units. Existing unit/contact drawing, launches, selection, mode semantics and decisions are unchanged.

## Native evidence

Fixture: `examples/cover-destruction/cover-destruction.json` (new, outside the selection-development comparison scan): one synthetic `dev-long` raider per side across the offset-cover map's single blocker `synthetic-cover` (footprint 376..408 x 208..256, fire height 60). Synthetic data, not BAR statistics.

- Original run: made by the pre-change executable in `target/release/ach-runner.exe` (the frozen ACH-967 release, sha256 `47235dd24601b77128c51481fbadb4e9e59d29b9090a76957aba230d207b5e16`), 175 ticks, 20 actions, 0 rejected, `runs/ach-925/original/run`.
- Hashes of the original artifacts (sha256): actions.jsonl `5360a2c439f0901984d9ae49301a6171683f00c367f4f8d9f9d406b8864c2c60`, decisions.jsonl `93c92f74493924f2042a7f01f2f50742478df1bf06089dbf33491389872ca97a`, referee.json `1b8d116400b17c0ea96bab11ba660d3dd7f2a4252c1b1be711ce13309dbd4184`, summary.json `c4927c677b5a850da7cbe936c321adad67a9c90fb3157d5d9e6ae0a9f3d3bf11`, manifest.json `477ba3cfb8b32a64ec24c4b65c2e547275cfc1dfb7b6a3d643496274ab46e465` (listed in `runs/ach-925/original-hashes.txt`).
- Native state hashes: all 175 per-tick hashes in referee.json; first tick 1 `16203880228627272210`, last tick 175 `14284224263313573670` (`c63bc24952d24726`); sha256 of the compact `state_hashes` JSON `eb3aaa1265ea4600fd075d751275997125be72fd6df257154f153064736f655a` (`state-hashes-sha256.txt`).
- Capture does not change the simulation: the same scenario run by the new build (debug) produced byte-identical `actions.jsonl`, `decisions.jsonl`, `referee.json` (all 175 hashes) and `summary.json` (`cmp` identical); only manifest build identity/timing fields differ. `ach-runner --inspect` of the original run (new build) verified every one of the 175 original hashes while capturing and applying all 20 original actions (`runs/ach-925/original/run/replay-925.html`).
- Recorded feature: id `4294967296`, `map_feature`, `synthetic-cover`, native feature id 1, position (392, 232), footprint 376/208/408/256, fire height 60, blocks movement and fire, proxy health 1/1, first tick 0, removal tick 65 cause `destroyed`. The Rust test confirms 65 equals the first tick an independently stepped capture-free world lacks the entity.

## Tests (focused, debug, shared cache `runs/ach-809/target`, `--offline`, `CARGO_INCREMENTAL=0`, debug 0)

All run after the final formatting pass, on the lean copy:
- `cargo test -p ach-minibar --test replay_features --test replay --test selection_development`: 7 + 7 + 7 pass. New `replay_features.rs` (7): cover-destruction against every native hash and exact geometry/destruction tick (independent world); capture determinism and tampered-hash refusal; actor views, player units, referee units and decisions contain no feature ids/names/geometry; feature set equals native `Feature`+`u8::MAX` entities and excludes player units; old capture JSON without the field loads as `None`, round-trips without inventing `[]`, `Some([])` stays distinct; a featureless map records `Some([])`; wreck lineage from a catalog with corpse chains (kind `wreck`, definition, radius 7, fire height 25, health 40, native-definition basis, source entity equals a spawned unit that leaves the player list at exactly the wreck's first tick).
- `cargo test -p ach-minibar --test contested_fixtures --test shared_fire_target`: 2 + 2 pass (existing capture consumers).
- `cargo test -p ach-runner --bin ach-runner`: 11 pass, including new `payload_distinguishes_unrecorded_neutral_features_from_a_recorded_empty_set`.
- `cargo test -p ach-runner --test cli`: 9 pass, 1 ignored; `-- --ignored` (existing Node serialization test): 1 pass. New `cover_destruction_payload_drives_referee_only_features_in_the_viewer_model` runs the real CLI on the fixture, re-inspects the recording, and drives `model.js` in Node (referee present before/absent at removal tick, actor modes `null`, old payload unrecorded). The existing exact-key-set test was updated to expect `neutral_features: []` for the default featureless scenario.
- `node --test crates/ach-runner/viewer/model.test.js`: 29 pass (23 existing + 6 new: unrecorded vs empty, lifetime/backward scrub/sampled frames, geometry values and exact ids, actor non-leak and distinct selection, no witnessed claim, malformed record rejection).
- `rustfmt --edition 2024 --check` on the four owned Rust files, and `cargo clippy -p ach-minibar -p ach-runner --tests -- -D warnings`: clean. `node --check` on app.js, model.js and the new tool.

## Browser evidence (real Chrome 155, headless, DevTools protocol, no network)

`node tools/check-inspector-features.cjs` (new, no dependencies) reads real canvas pixels and asserts 6 checks (all PASS, no page errors or requests): `runs/ach-925/browser-check.log`.
- Before destruction, tick 64: `runs/ach-925/screenshots/referee-before-destruction.png` (grey cover rectangle between the two sides, status "1 neutral feature present").
- After destruction, tick 65: `.../referee-after-destruction.png` (cover gone, status "synthetic-cover #...296 destroyed (native event) at tick 65"). Scrubbing back restores it.
- Selection and detail: `.../referee-feature-selected.png`, `.../referee-feature-detail.png` (exact id, footprint, fire height, "MiniBAR proxy hit point, not native BAR feature health", heading "Not recorded").
- Actor view: `.../actor-side0-no-features.png` (nothing drawn, toggle disabled, "referee-only" note).
- Old payload in the new viewer: `.../old-payload-not-recorded.png` ("Neutral features: not recorded in this replay"; toggle disabled).
- Wreck rendering (manual, not a test fixture): `.../referee-wrecks-selected.png` from `runs/ach-925/wreck-demo` (catalog with corpse chain; two wrecks with heading ticks, one selected).

## Actor-view non-leak evidence

`runs/ach-925/actor-nonleak-evidence.txt` scans the exported payload of the original run: 352 actor views in 176 frames, referee units, all decision records and the summary contain zero occurrences of the feature id, `synthetic-cover`, `footprint`, `neutral`, `removal`, `fire_height` or `simulator_proxy`; the original (pre-change) `decisions.jsonl` also has none; frame keys remain `actors/referee/tick`, actor keys `contacts/resources/side/units`, referee keys `units`. The only occurrence is the top-level `neutral_features` array. The Rust test checks the same per frame and in the browser actor modes' DOM and model state. As with all referee data, the export file contains the feature list; the existing footer already states filters are not access control.

## Skipped or limited

- No release build, no full workspace test or workspace Clippy, no ach-core or ach-train tests; root should run them. ach-train does not reference these DTOs.
- Heap lineage (`heap` kind from a wreck destroyed later) is implemented and has a consistency assertion, but no recorded scenario destroyed a wreck, so it is untested end to end.
- `ReplayFeature` positions are taken at first sight and not rechecked; native features do not move in MiniBAR today.
- Map features have no native heading or health, which the UI discloses; only the synthetic cover fixture and the synthetic wreck catalog were captured, not a real BAR map.
- Real BAR meshes, terrain, projectiles and unit footprints are still not drawn.

## What root must do after integrating

1. `git apply runs/ach-925/ach-925.patch`, then rebuild and rerun the focused tests above plus the normal release/workspace checks; the native fixture check is `ach-runner --scenario examples/cover-destruction/cover-destruction.json --out <new dir>` and `--inspect` of an existing recording.
2. My Cargo builds replaced `runs/ach-809/target/debug/ach-runner.exe` with a build of the lean copy (it contains this patch but is not the main tree). Rebuild before using that binary as a baseline. The shared cache grew by about 200 MB (test/check artifacts for ach-core, minibar, ach-minibar and ach-runner); nothing there was deleted.
3. `TODO.md` line 21 ("Inspector map features") can be checked off. `design-docs/ACH-S1-Headroom-Results.md` line 55 still says the inspector omits neutral geometry; it is a dated results document and was left unchanged. The patch updates `examples/selection-development/README.md` and adds a section to `design-docs/ACH-Replay-Inspector-Results.md`.
4. Existing recordings will show "not recorded" until re-inspected with the new build (`--inspect` reconstructs features from original actions and verifies every hash).
5. The lean copy needs a junction `runs/ach-925/minibar` to `D:\code\BAR\minibar` to build; I removed it at the end. `runs/ach-925` is about 12 MB (the patch, work copy, original and new runs, wreck demo and screenshots).

## Source files and hashes (final, `runs/ach-925/work`, first 16 hex of sha256)

| File | sha256 prefix |
| --- | --- |
| crates/ach-minibar/src/replay.rs | 8e5f49678ef5dc42 |
| crates/ach-minibar/tests/replay_features.rs (new) | 30a54785e86853f5 |
| crates/ach-runner/src/inspector.rs | b98a057151d82364 |
| crates/ach-runner/tests/cli.rs | 0f69eff10dcf9b1f |
| crates/ach-runner/viewer/app.js | 01f24b3a44c1e28b |
| crates/ach-runner/viewer/index.html | b99d52f6395a6e80 |
| crates/ach-runner/viewer/model.js | 15fc61bd494b30f5 |
| crates/ach-runner/viewer/model.test.js | 33e1701f99c1791b |
| crates/ach-runner/viewer/style.css | 795c4474c67fc0e5 |
| tools/check-inspector-features.cjs (new) | 35534221dc6c9dd8 |
| examples/cover-destruction/cover-destruction.json (new) | 5d919f3d5e536b79 |
| examples/cover-destruction/README.md (new) | 14719b6c0879bbef |
| examples/selection-development/README.md | dfd99d965ea75133 |
| design-docs/ACH-Replay-Inspector-Results.md | 5ef301c2ca93f38d |

Screenshot sha256 prefixes: actor-side0-no-features a988cbb80e9aaa68, old-payload-not-recorded ebfee186344a9472, referee-after-destruction f646a2d544032b3a, referee-before-destruction 80c0bbb96695b140, referee-feature-detail 388abd1782d5fd84, referee-feature-selected 34b441515784ff8f.

## Root integration

Integrated after the mission-priority checkpoint073f6b6. Independent review ACH-974 found one malformed-history crash, reproduced and fixed with strict creation/ordering/lifetime checks (30 Node tests pass). Root's merged checks pass619 workspace Rust tests plus the separate ignored inspector test, strict all-target workspace Clippy, formatting, release,30 viewer tests and six real-browser checks. Clippy's first attempt reused stale shared-cache enum metadata; source timestamp refresh forced a correct rebuild and passed without a Rust source change. All175 cover native hashes and raw actions/decisions/referee/summary remain byte-identical. Cover disappearance at65 and actor non-leak were inspected in root screenshots. Browser launch now uses a system-assigned debug port and compatible hidden headless flags, and reports underlying connection errors. Root's regenerated ringed replay verifies1417 original ticks and records five neutral features. See `runs/ach-975/final-audit.json` and the tracked merged qualification receipt; no controller/default/model promotion is implied by this presentation change.
