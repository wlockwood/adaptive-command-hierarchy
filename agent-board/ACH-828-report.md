# ACH-828 replay geometry and firing telemetry

Reusable analyzer: `tools/audit-combat-replay.py`. It reads current ACH `frames/referee.units`, native `frames/units`, or wrapped `world.frames`. It uses living combat-unit positions rather than intended station positions. Enemy contacts are never enriched or used as authoritative unit state. No controller, native, or catalog source was changed by the geometry audit.

Metrics include nearest-neighbor center distances, close pairs, exact maximum unit-center coverage by one AoE disk, sampled exposure time, and cumulative sampled path/hull rotation after reaching a reported or issued station. Near-goal references reset when materially changed, and retain the station after CancelOrders. New `combat_positioning` station events are consumed so a unit that immediately stops without issuing Move is still measurable. `--until-tick` supports equal-horizon comparisons. A regression covers clearing a goal to null and later restoring a point; this originally failed on the first new replay and is fixed.

AoE coverage is center geometry, not predicted damage. It excludes collision radii, vertical geometry and obstruction. The synthetic suite includes a triangle with all pair distances below 2R that still cannot fit inside one radius-R disk, preventing a pair-connectivity shortcut from overstating actual coverage. Synthetic checks also cover dead-unit exclusion, wraparound heading, yaw limits, near-goal motion, counter telemetry, station-only goals and horizon cuts.

## Matching Witnessed baseline and first probe

The matched old run is `runs/ach-819/ordinary/raid-ringed-nest-31-witnessed` (1903 ticks); the OFF run is a separate 1980-tick control. First probe: `runs/ach-828/probe-1/raid-ringed-nest-31-witnessed`, ending successfully at tick 1339. All measurements below use side 0, common horizon 0 through 1339, AoE radius 37.5 and source-backed armart physical yaw halfwidth 90 degrees.

| Metric | Old Witnessed | Probe 1 |
| --- | ---: | ---: |
| Median nearest neighbor, elmos | 40.66 | 98.98 |
| Minimum pair distance, elmos | 22.00 | 22.00 |
| Maximum centers fitting one AoE disk | 4 | 3 |
| Sampled time with a multi-unit AoE disk | 35.00 / 44.63 s | 26.47 / 44.63 s |
| Living combat-unit sampled seconds | 272.20 | 253.07 |
| armart physically illegal yaw samples | 9 | 0 |
| armart illegal-yaw sampled seconds | 0.267 | 0 |
| armart maximum absolute relative yaw | 109.56 deg | 89.25 deg |
| Post-near-goal path sum | 244.10 | 247.36 |
| Post-near-goal hull turn sum | 208.03 deg | 329.31 deg |
| Post-near-goal observed unit-seconds | 140.53 | 62.30 |
| Per-unit firing attribution available | no | yes |

**These data do not establish a blanket tactical improvement or reduced circling.** The probe completes before most of the old run's problematic late motion, loses four units against the old run's one eventual loss, and has different near-goal coverage. Attrition also affects spacing. The matched-horizon motion totals do not improve. The physically impossible turret pose is eliminated in this probe, and sampled spacing improves, but survival and broader tactical behavior require root's further review.

Full-run old Witnessed numbers: median nearest neighbor 40.66, maximum one-disk occupancy 4, multi-unit coverage 53.80/63.43 s, and armart yaw violations in 256 samples (8.533 sampled seconds), reaching 179.70 degrees relative to the hull. Those full-run totals must not be compared directly with the shorter probe as equal exposure.

Reports:

- `runs/ach-828/before-ringed-nest31-witnessed-current-audit.json`: full old Witnessed with current analyzer.
- `runs/ach-828/before-ringed-nest31-witnessed-1339-audit.json`: old Witnessed cut to probe's horizon.
- `runs/ach-828/probe-1/raid-ringed-nest-31-witnessed-audit.json`: first probe including actual launch counters.
- `runs/ach-828/before-ringed-nest31-off-final-audit.json`: separate older OFF control; generated before the null-goal regression fix and horizon option, which do not change its measured values.
- `runs/ach-828/formation-review.json`: reviewed controller/allocator source hashes and findings at that review snapshot.

Each report records replay, decision, catalog and analyzer SHA-256 provenance. New run catalogs can supply the physical yaw property directly. Old catalogs need the explicit `--yaw-limit armart=90` override; firing-cone width is never treated as physical yaw metadata.

```powershell
python tools/audit-combat-replay.py --self-check
python tools/audit-combat-replay.py --run runs/ach-828/probe-1/raid-ringed-nest-31-witnessed --catalog examples/bar-formation-curriculum/inputs/catalog.json
python tools/audit-combat-replay.py --run runs/ach-819/ordinary/raid-ringed-nest-31-witnessed --catalog runs/coordinated-combat-training-2026-10-20/frozen/inputs/catalog.json --yaw-limit armart=90 --until-tick 1339
```

## Actual firing counters

Seventh portable native patch: `patches/minibar-shot-telemetry.patch`, SHA-256 `1ae586a24300864dd3e108ad25387141efee082911f3e04472178e06caa2f352`.

It adds the read-only `World::weapon_shot_sequences(entity)` getter and one native test. Existing `WeaponState::shot_sequence` increments once for a native emitted launch/salvo event, not once per physical projectile or damage pulse. A burst can produce several launch events; one launch event can emit multiple projectiles. No state, hash algorithm, strategy observation or command semantics are added or changed.

`ReplayUnit.shots_fired` stores the per-mount counters for referee units and verified-owned actor units. It defaults to empty for older captures and omits empty vectors when serialized. `ReplayContact` is unchanged; radar and hidden enemy contacts acquire no shot telemetry. Tests verify actual counter growth, exact reconstruction hash parity, owned/referee agreement, absent enemy-contact telemetry, and old-capture JSON compatibility.

The probe records at least 167 observed launch events across all seven initially owned combat units: Pawn 30 and 12; Blitz 78; Rocketeer 2; Centurion 39; Shellshocker 4; Tick 2. Old replay attribution is unavailable because these counters were not exported. Counter differences between retained snapshots are used; a launch after a unit's last retained sample before death/removal cannot be recovered, and counter resets are reported.

Validation: native unique telemetry test binary **547/547 passed** in 2.78 s; focused adapter replay suite **7/7 passed** in 0.48 s; analyzer synthetic checks and Python compilation pass. Logs: `runs/ach-825/telemetry/native-full-test.log` and `runs/ach-825/telemetry/adapter-replay-tests.log`. The initial native rebuild after formatting failed from disk exhaustion; no success was claimed for that rebuild. The already compiled unique binary was rerun without rebuilding, and root subsequently installed all seven patches and built the integrated release.

The remembered-contact reconstruction fixture initially failed under the new coordinated Withdraw behavior because its incompatible goal/spacing constraints stopped units leaving sight. The test now explicitly selects Historical movement to keep this sensor-specific fixture independent of coordinated formation feasibility. Gameplay defaults were not changed by this test correction.

## Tactical review

The review found a major issue in the first controller draft: the preferred superior-force screen could be projected inside enemy firing range when map/mission boundaries prevented the preferred location. Root addressed this during review with hard per-threat exclusion zones and straight-segment clearance, independently of the preference. The latest re-read includes that correction.

Remaining qualification limits: endpoint station separation does not guarantee transient separation while units cross; allocation has no terrain/static-occupancy input and relies on the existing navigation/executor to establish reachability; constrained failures can leave a unit parked while reporting it unplaced. Actual replay measurements are necessary, and no additional proven source-level blocker was identified during this bounded review.

Root packaging note: the tracked turret/telemetry patch files were normalized to LF as required by `.gitattributes` before commit. Canonical packaged hashes above reflect LF; original scratch hashes remain in their own receipts. Strict seven-layer bootstrap was rerun successfully after normalization; native source and executable behavior are unchanged.
