# ACH-909: pre-focus close pass and one existing-flag ablation

The early close pass is pre-existing in Off, and is caused by local routing/execution rather than overlapping terminal stations. The existing `turn_aware` flag improves the early geometry in the authorized single native case, but **regresses casualties and completion**. Keep qualified v3 and its Nominal default; do not promote this flag or expand the matrix on this result.

## Exact comparison and identities

Compared `runs/ach-872/01-raid-ringed-nest-nominal-C1-43` with `runs/ach-905/full/01-raid-ringed-nest-nominal-separated-C1-43`. Every captured frame, including referee state, is identical through tick 960; the first difference is 961. Both have their first positioning focus at 930. “Precontact” below means the main force's no-focus formation phase; the detached scout had already contacted enemies and died at 155.

The global minimum through 960 is **42.990228 at tick 468**, between **Blitz `armflash` 4294967297** and **Shellshocker `armart` 4294967301**. The previously cited 55.806391 at 715 belongs to Pawn 4294967296 / Rocketeer 4294967298 and is a subset minimum. Both pairs are identical in Off and v3 before divergence.

| Pair | Minimum through 960 | At most 75 before first focus |
|---|---:|---|
| Blitz 297 / Shellshocker 301 | 42.9902 at 468 | 416–514: 99 ticks / 3.30 s |
| Pawn 296 / Rocketeer 298 | 55.8064 at 715 | 694–755, 785–809, 824–839: 103 ticks / 3.43 s |
| Rocketeer 298 / Pawn 300 | 62.3412 at 733 | 713–757: 45 ticks / 1.50 s |

IDs in the table abbreviate the last three digits. There are 247 pair-exposure ticks (8.23 pair-seconds), or 204 unique simulation ticks (6.80 s), before 930. A fourth Rocketeer/Shellshocker interval starts at 951, after the phase changes to surround; it is retained separately in the JSON.

This is geometric two-center exposure to a radius-37.5 disk, **not evidence of a splash hit**. None of the six main force units takes recorded health damage before 960; the only earlier own damage is the detached scout. Enemy artillery's first native launch is 986. The close formation is an exposure risk, but this capture does not attribute a casualty to its early minimum.

## Routing and bounded hull motion

Blitz is settled at `(1503.5062,993.8699)` from ticks 305–765, within 0.65 of station `(1503.9889,994.2960)`. Its last actual action is the tick-90 Move, not a newly issued yield/CancelOrders. Shellshocker's station is `(1696.0111,874.2960)`, **226.4344** from the Blitz station. Its direct remaining chord at 375 passes 58.9517 from the settled Blitz: separate endpoints require routing around an occupied station; they do not make the corridor safe.

At tick 375 Shellshocker is `(1368.1293,973.0911)`, heading `-0.292661`, moving 54 units/s. Its catalog limits are acceleration 24.543, braking 90, turn 64.9 degrees/s, no reverse, turn-in-place angle limit 90 degrees. The 15-tick execution cadence permits only 32.45 degrees of hull rotation before the next decision.

| Decision | Issued Shellshocker waypoint | Heading error at issue | Nominal / physical current-command clearance to Blitz |
|---|---|---:|---:|
| 375 | `(1503.9624,1192.4387)` | +75.0° | 106.6474 / 79.4853 |
| 390 | `(1536.0431,1189.2256)` | +41.1° | 80.5192 / 71.3184 |
| 405 | `(1575.4120,784.1153)` | −100.3° | 72.5556 / 32.5723 |
| 435 | `(1389.3682,762.5049)` | −152.9° | 51.7441 / 44.2126 |

These numerical forecasts are a documented Python port of the collision-free source model, using adjacent legal own poses, and are inference rather than native branch instrumentation. They isolate the faulty nominal assumption: a new waypoint changes the forecast direction immediately, while the actual hull continues turning/coasting. Subsequent alternating goals cannot undo that already committed approach. The tick-375 pair-only physical candidate sweep finds clearance 108.58 at −30 degrees and 116.23 at −45 degrees; other peers/guards still decide the real policy output.

The recorded waits are not a new v3 whole-pair hold. Pre-930 near-zero displacement (<1 unit/s) totals are Blitz 461 ticks/15.37 s, Pawn296 327/10.90 s, Pawn300 373/12.43 s, Centurion136/4.53 s, Rocketeer46/1.53 s, Shellshocker16/0.53 s. Blitz's wait is predominantly settled formation staging while slower members approach; Shellshocker keeps moving during the close pass. All original stations, ownership, phases and actual latest actions are included in `evidence.json`.

## Source and legal-input mechanism

The qualified source is frozen in `runs/ach-905/ach-source.zip`; source hashes are recorded in `runs/ach-909/evidence.json`.

- `crates/ach-core/src/runtime.rs`: `TravelPrediction::{Nominal,TurnAware}` is existing, serialized opt-in configuration; Nominal remains the default. Runtime configures the positioner from this flag and the actual execution cadence.
- `crates/ach-core/src/combat_positioning.rs:541`: separated transit requires a current focus. Thus v3 intentionally does not change these no-focus decisions. At lines 608–639 the existing global physical flag admits ground motion and puts existing movement/forward guards inside prediction. At 728 onward no-focus steering is already permitted. At 738 onward the nominal selected bearing is extended beyond its short prediction horizon before issue.
- `crates/ach-core/src/travel_separation.rs`: nominal trajectories assume immediate catalog-speed motion on the selected chord; physical trajectories retain observed heading/velocity and use the actual extended candidate goal. The candidate search scores all reservations in stable ID order, retains authority/map/exclusion guards, and models no terrain or collision impulses.
- `crates/ach-core/src/ground_forecast.rs`: existing 1.25-second, 1/30-second-step bound. The extra cadence lookahead introduced for v3 firing yields does not extend ordinary travel forecasts.
- `crates/ach-minibar/src/lib.rs:62`: legal own motion is derived from consecutive per-native-step own poses, not privileged enemy motion or native drive velocity. Observation/profile adapters supply own heading and frozen catalog movement facts. No new observation channel is needed.

## Authorized single native probe

Root subsequently authorized one full native C1/ringed43 ablation. No source changes or builds were made. Only semantic scenario change is `bots[0].travel_prediction: nominal -> turn_aware`; model C1, Stable/Assigned/All, Separated v3, seed 43, opposition, goals, map, catalog and resources are unchanged. Relocated map/catalog path strings resolve to the exact original hashed files. `probe.py` freezes/checks inputs before execution, enforces >=1 GiB free, refuses overwrite, and verifies inputs afterward.

Runner: existing `runs/ach-905/frozen/ach-runner.exe`, SHA256 `2e29bdd3c2ff8b0c5500673017ab90d90f14693838d789c2373f3008d6152691`.

Frozen case SHA256: `1c6a8abbc591be57a927979719c338f593e896c88ff15ccf2fb1c8e33e8e8ac9`. Free space immediately before execution was 1,837,826,048 bytes. The full receipt and exact invocation are under `runs/ach-909`.

| Actual native measurement | Nominal v3 control | TurnAware v3 probe |
|---|---:|---:|
| Global own minimum before 930 | 42.9902 at 468 | 79.0812 at 660 |
| Blitz/Shellshocker before 930 | 42.9902 | 87.8267 at 425 |
| Pawn296/Rocketeer before 930 | 55.8064 | 79.0812 at 660 |
| Pair exposure ≤75 before 930 | 247 ticks | 0 |
| Global all-run minimum | 42.9902 | 47.7051, Blitz/Centurion at 1275 |
| Raid success / own losses | true / 3 | true / 4 |
| Factory destroyed, referee tick | 1508 | 1639 (+131) |
| Actor closure tick | 1512 | 1644 (+132) |
| Final summary tick | 1513 | 1645 (+132) |

At the **same actual Shellshocker pose at tick 375**, TurnAware chooses `(1587.4769,837.2581)`, a turn away from the parked Blitz; actual headings then go −0.5601 at 390, −0.5364 at 405 and −0.7522 at 435. This directly supports the proposed local mechanism. It does not establish 96-unit safety: the observed early minima remain below 96.

The global flag also changes other upstream movement. The first action difference is tick90 (Centurion endpoint differs initially by about 0.00015), first native state difference92; Direct's Approach→Commit stage occurs648 instead of756. The first contact-list difference704 is remembered Centurion expiration, not a new sighting. First focus is810 instead of930. Shellshocker's first native launch advances974→851, while Rocketeer delays960→1255, Blitz1147→1351, Centurion1169→1390. Main-force launches change: Pawn296 50→16, Blitz63→35, Rocketeer5→4, Centurion17→19, Pawn30065→23, Shellshocker5→5. The extra casualty is Blitz at1596; both controls also lose scout and both Pawns. Thus better pre-focus spacing alone did not preserve coordinated combat participation or outcome.

## Next bounded work

The existing-flag probe is complete and fails the casualty/goal-cost gate. No broader native matrix or new source variant was run. Preserve qualified v3 as-is.

A causal next test should first distinguish the global flag's changed **stage/readiness timing and actual later command progress** from its confirmed local turn benefit: replay the complete tick375 legal snapshot through the actual existing positioner as a focused test, then trace the first additional late Rocketeer/Blitz delay in this captured TurnAware run against its current legal station, path, focus and heading. The minimal legal snapshot is `runs/ach-909/close-pass-fixture.json`; all native results needed for that diagnosis are already captured. Only after a source-backed rejection/progress mechanism is identified should a bounded opt-in repair be proposed. Do not fit side-change hysteresis, hold timers, clearance reductions, or promotion rules to this one fixture.

Artifacts: `runs/ach-909/diagnose.py`, `evidence.json`, `probe.py`, `preparation-receipt.json`, `invocation-before.json`, `invocation.json`, `execution-receipt.json`, `compare.py`, `ablation-comparison.json`, frozen case and full native capture. Existing 872/882/905 evidence and product source were read only.
