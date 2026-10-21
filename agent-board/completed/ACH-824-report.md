# ACH-824 native ground arrival and braking

Scratch implementation: `runs/ach-824/native`. Portable fifth patch: `runs/ach-824/arrival.patch`. The earlier arrival-only patch is preserved as `runs/ach-824/arrival-before-idle.patch`. Sibling source and product files were not edited; no commits made. `git -C ../minibar apply --check .../arrival.patch` passes against the current four-patch sibling source.

## Cause and correction

Shared `engine.rs::update_movement` requested full ground drive speed for arbitrarily short goals and returned early inside 0.5 units without braking the existing speed. Both `CombatStepper` and `TrialWorkspace` call this function.

The ground-only correction retains the existing 0.5-unit tolerance. Within that tolerance, ground motion follows the existing released-command path: preserve heading, brake at the actual definition's rate, integrate the coast through normal terrain acceptance. Outside it, desired forward/reverse speed is capped by a fixed-step stopping envelope and the endpoint turn-speed limit described below. Acceleration, deceleration, reverse selection, terrain acceptance and collision separation remain active. There is no snapping, teleporting, large arrival circle, unit-name special case, or aircraft branch change.

The envelope solves `v*DT + v*v/(2*b) <= distance - 0.25`. The 0.25 inner target leaves room for physical braking within the existing 0.5 completion tolerance. It never changes the actual acceleration/braking limit. While turning, speed is also capped to `distance * angular_speed / 2`; a close destination therefore cannot demand a turn circle larger than the remaining distance. The test checks actual per-tick displacement against integrated velocity.

## Source evidence

Read locally under `D:/code/BAR/RecoilEngine-vanilla/rts/Sim/`:

- `MoveTypes/MoveType.h:76-84`: stopping distance is `v*v/(2*deceleration)`.
- `MoveTypes/GroundMoveType.cpp:1148-1163`: arrival tolerance and forward/reverse overshoot checks; endpoint handling prevents chasing the tail.
- `MoveTypes/GroundMoveType.cpp:1323-1332`: `BrakingDistance(currentSpeed, decRate)` initiates braking for the final queued goal.
- `MoveTypes/GroundMoveType.cpp:1359-1368`: endpoint speed is limited to `currWayPointDist * PI / framesToTurn`, equivalent to `distance * angular_speed / 2`, explicitly to prevent an infinite circle.
- `MoveTypes/GroundMoveType.cpp:2440-2482`: `Arrived` calls `StopEngine`; ordinary stopping clears desired speed and retains physical coast.
- `Units/CommandAI/MobileCAI.cpp:999-1018`: repeated identical movement goals are not automatically replaced; the movement type owns arrival.

This is a bounded correction derived from those mechanisms, not full Recoil path-following parity. MiniBAR still lacks Recoil's full path controller, obstacle steering and command queue lookahead. Each current destination is treated as its endpoint.

## Evidence

Movement fixtures in the patch copy the five role definitions' simulation movement fields verbatim from `runs/coordinated-combat-training-2026-10-20/frozen/inputs/catalog.json`: armpw, armflash, armrock, armwar, armart. Frozen catalog SHA256: `f6625b89b2366459ca68113a3d4a8be27c9ea5716d60aa04cb21ffd013ace0b6`.

Exact recorded Rocketeer pose, one unchanged Move, 270 ticks / nine seconds:

| Metric | Four-patch baseline | Arrival correction |
| --- | ---: | ---: |
| Total body turning | 1886.404 degrees | 156.553 degrees |
| Travel | 45.912 units | 6.354 units |
| Final distance to goal | 0.695180 units | 0.494523 units |
| Final drive speed | 0 | 0 |
| Turning in final 120 ticks | 838.402 degrees | 0 |

RED: four of five initial focused tests failed, including the exact recorded symptom; max-speed-zero control passed (`runs/ach-824/red.log`). GREEN: all eight final arrival tests pass (`green-final.log`). Coverage includes both stepper and workspace, all five roles with close/front/rear/side goals and a 500-unit approach, cruise-speed attainment on long approaches, maximum-speed arrival/overshoot with physical return, reverse travel, max speed zero, occupant-blocked and terrain-blocked goals that cannot teleport through, and actual World close-then-appended waypoint completion followed by 120 stationary ticks. Per-tick checks cover acceleration, speed limits, heading rate, integrated displacement and moving lead velocity.

One existing regression intentionally asserted the old frozen-speed behavior within the goal tolerance. It now checks physical braking (40 -> 20 -> 0), coast position and published movement velocity.

Final isolated library qualification after the idle-facing followup: **537 passed, zero failures** (`idle-lib-final.log`; 528 existing library tests + nine new arrival tests). Focused final tests: **nine passed** (`idle-green.log`). Existing aircraft, directional weapon, blocked/slide velocity, and simulator movement tests pass. Commands:

```powershell
cargo test --offline --manifest-path runs/ach-824/native/Cargo.toml --target-dir runs/ach-819/native-qualification/target --lib --quiet
cargo test --offline --manifest-path runs/ach-824/native/Cargo.toml --target-dir runs/ach-819/native-qualification/target --lib arrival_ -- --nocapture
```

The scratch manifest gives its library the unique name `visigoth_simulator_arrival` to avoid another helper's same-package test artifact in the shared target directory. An initial nonunique invocation ran the wrong cached artifact (zero arrival tests) and was discarded. A broad all-target attempt additionally reached unrelated campaign CLI fixture failures because the qualification copy lacks `data/brains/from_replays/catalog.json`; that attempt is not a passing all-target qualification (`native-final.log`). The unique named library and its focused/full test logs are the authoritative evidence here. No old target trees were copied.

Baseline patch inputs: `src/engine.rs` SHA256 `c2fa8845dc2bc4eeeed2bf65e928cc844492ecaf5d3bccd79ff4541457e7ecf8`; `src/world.rs` SHA256 `c10034905206e0923599ac910c6899ca3800f09a35fa640930b282c8e6a3bbb3`. Patch touches shared ground update, its regression assertions/tests, one World queue regression, and the movement fixture only. Full ACH combat playback and combined turret/formation integration remain root qualification work.

## Idle-facing followup

MiniBAR's `Command::throttle` is documented as the fraction of movement speed (`model.rs:939`); the existing `ground_motion_obeys_elapsed_time_speed_cap_braking_and_heading_rate` test already uses a destination with zero throttle to rotate the hull while braking. World also sends a destination with zero throttle to aim non-turret weapons. A reverse-capable definition incorrectly chose the opposite hull heading for that rotate-only command.

Reverse selection now additionally requires positive command throttle. Zero-throttle rotation points the hull toward the destination and keeps the same rate limit; actual nonzero-throttle reverse movement is unchanged. The new test covers both CombatStepper and TrialWorkspace, a rearward point, 120 stationary ticks, bounded angular speed, and completed hull alignment. It failed before the correction (`idle-red.log`) and passes afterward alongside the existing positive-throttle reverse test. This is the local command contract correction; Recoil's `WantReverse` is a movement ETA optimization and does not establish an idle aim API for MiniBAR.

## Combined native composition and portable packaging

Reversed `arrival-before-idle.patch` from `runs/ach-819/native-qualification/native` using explicit `git apply --directory=... -R`, then applied the final arrival patch with the final turret patch preserved. Combined qualification: **546 library tests and two binary tests pass**, zero failures (`runs/ach-824/combined-native-final.log`). No further broad native builds were run after this qualification.

Stable artifacts:

| Artifact | SHA256 |
| --- | --- |
| `patches/minibar-ground-arrival.patch` | `0f4abaae4960c46151a3ed6ad8153b85d77382d960491c7f1852791a0122408e` |
| `patches/minibar-turret-state.patch` | `bf463bac0888b001f9636ec422aa92bf41ef364577086c51a085f3d083880fd1` |
| `patches/minibar-shot-telemetry.patch` | `1ae586a24300864dd3e108ad25387141efee082911f3e04472178e06caa2f352` |
| `tools/bootstrap-minibar.ps1` (final seven-layer version) | `30f2a67d2678156d5e202c3b4be7755ac3c914fbded58bcef72b6b515ebca50c` |

Bootstrap adds `-ApplyArrivalPatch` and `-ApplyTurretPatch`, following the existing four patch authorization flags. New layers refine earlier hunks, so a direct reverse-check of the older velocity patch is insufficient once all layers are installed. Bootstrap now copies only affected files into a temporary qualification directory, peels recognized layers newest first, compares normalized affected files with the original pinned `8994234` source, and reconstructs all six layers before applying authorized missing layers to the requested sibling. It then checks final affected-file hashes against the qualified copy. Known committed routing/splash revisions remain supported. Unknown edits to affected files are rejected before writes; unrelated dirty files remain allowed and preserved.

Portability was exercised in an isolated local shared clone under `runs/ach-824/portable/minibar`, detached at the original pinned revision. All affected files reconstructed by the six packaged patches, including Rust, scripts and the arrival fixture, compare equal after CRLF normalization with the qualified combined native copy (`portable-source-comparison.json`). The clone used the sibling only as a read-only object source.

Bootstrap behavior checks (`bootstrap-final-portability.json`, `bootstrap-strict-portability.json`):

- Original base with no flags: rejected with source byte-identical.
- Original base with the old four flags: rejected with source byte-identical.
- Original base with all six flags: successful full reconstruction.
- All six already applied, no flags: successful and source byte-identical.
- Unknown edit in affected `src/engine.rs`: rejected with the edit and every source byte preserved.
- Unrelated dirty `README.md`: successful with every source byte preserved.

PowerShell parsing and scoped `git diff --check` pass. The actual sibling checkout remains untouched by this agent. Root owns actual sibling application, release builds, ACH core integration and commits.

## Seventh telemetry layer

Bootstrap now also accepts `-ApplyTelemetryPatch` and includes the read-only `minibar-shot-telemetry.patch` as the newest layer in its strict peel, pinned-source comparison and reconstruction. The underlying native patch was supplied and qualified separately by the turret agent; this followup made no Cargo builds or changes to the actual sibling.

Final seven-layer bootstrap checks pass (`runs/ach-824/bootstrap-seven-portability.json`): six applied without a telemetry flag rejects with source byte-identical; the telemetry flag alone adds the seventh layer successfully; seven applied with no flags succeeds byte-identically. Reversing all seven in the isolated portable checkout returns to original `8994234`; all seven flags then reconstruct successfully, and a final no-flag invocation is again byte-identical. The earlier 546+2 native qualification above describes the combined arrival/turret state before this read-only telemetry addition; root owns final seven-layer native/build qualification.

Root packaging note: the tracked turret/telemetry patch files were normalized to LF as required by `.gitattributes` before commit. Canonical packaged hashes above reflect LF; original scratch hashes remain in their own receipts. Strict seven-layer bootstrap was rerun successfully after normalization; native source and executable behavior are unchanged.
