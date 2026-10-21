# ACH-900 isolated v3 causal repair

Status: candidate returned for root/native-905 qualification. Source edits are confined to `runs/ach-892/wt`; no main product source, MiniBAR physics, frozen ACH-895 input/evidence, native execution, release build, staging or commit was changed by this task. Root owns the next native run and promotion decision.

## Actual v2 failure and reproduced rejection

Read the actual ACH-895 results and `favorable-would-yield-states.json`, rather than reusing the earlier ACH-889/v1 tick-915 fixture. V2 favorable formation-7 had original/later pair minima 91.10/54.77; C1-19 had 89.64/56.18. Their full runs contained no shooting-yield decisions. Native wins did not clear casualty/timing or crossing gates.

The frozen 1.25-second predictor sees formation-7's tick-900 station paths as 97.007 units apart, just outside the unchanged 96-unit guard. By tick 915 Pawn 296 is still outside its firing envelope, while canceling the in-range Pawn 297 predicts only 74.92 clearance. The analogous C1 window is 930 -> 945. The old v1 tick-915 positive fixture therefore does not establish activation on either v2 native trajectory.

The captured-state Rust regression is RED with the original lookahead. It is GREEN when yield prediction covers **the existing horizon plus the configured execution cadence**, using the documented 1/30-second own-observation interval. At the actual 15-frame cadence:

| Captured state | Old predicted minimum | Reaction-covered minimum | Selected Pawn 297 cancel minimum |
| --- | ---: | ---: | ---: |
| formation-7, 900 | 97.007 | 78.670 | 98.580 |
| C1-19, 930 | 101.801 | 85.842 | 96.042 |

These values come from the read-only diagnostic port; the delivered Rust tests independently reproduce selection against all four captured own reservations. Positioner-level tests issue the actual Pawn-297 `CancelOrders`, leave the other member moving, and preserve all recorded station points, owners and epochs. Captured native counters establish that the selected shooter was already participating; they do **not** prove continued native firing after the new CancelOrders.

## Bounded v3 changes

- `runtime.rs` passes the actual configured execution cadence from the same execution branch that schedules positioning. Yield and factory-peer prediction cover `1.25 + execution_frames/30` seconds. No release timer, duration fit or lower spacing threshold was added. Zero and nondefault intervals are tested. Intervals longer than the original 1.25-second local window reject yields/factory-peer exceptions explicitly; they are never silently clamped.
- Available legal own hull motion now forecasts the opt-in focused Raid transit's actual outgoing goals and candidate waypoints. Global Nominal, Off and no-focus construction retain their previous scope. Missing motion retains the established ordinary-detour fallback; new shooting yields and factory-peer exceptions require known valid motion.
- The unarmed-factory gate has a narrow peer exception: an outside-range member can route only when its physical station path conflicts with an engaged current useful firing ally. A factory alone or an empty useful-peer set still authorizes nothing. The actual C1 tick-945 captured state now has a physical passing-route regression that restores the original spacing without detouring the useful shooter. Held/terminal/superior/authority/lifecycle guards remain active.
- Detour candidates and extended waypoints in this opt-in transit stop at the closest projection toward the existing station. This corrects a separate source-proven retreat/churn mechanism: at C1 ringed-43 tick 1080, the Centurion at `(2006.509,983.380)` was sent to `(1966.313,1226.074)`, farther from its station `(2320.923,1126.033)`. The old extension is the RED control; the bounded bearing is strictly closer in GREEN. The projection bound is private opt-in request state and does not change the common no-focus/default steering path.

Existing physical per-step arithmetic is shared by fixed and reaction-covered forecast wrappers. The fixed wrapper retains its original horizon and sampling; zero-reaction parity and existing acceleration/braking/turn/reverse regressions pass.

Stations, flank allocation, mission objectives, proposals' ownership/epochs and the existing station-stop latch are unchanged. Shooting holds continue to be freshly revalidated with no blind timeout. Empty `travel_holds` remains omitted from decision evidence. The selected motion contract and its disclosures are now `surround-transit-v3`.

## Validation and reproducibility

Using only debug0/nonincremental offline checks in the existing `runs/ach-809/target`:

- 76 core library tests pass, including exact native-state activation, actual CancelOrders, physical factory-peer passing, unchanged 96 spacing, unsafe stop/unknown motion rejection, original hold release and lifecycle controls, and the Centurion progress regression.
- All 11 public transit tests pass, including Off/no-focus command parity, original favorable and mirrored/moving-target closed loops, station preservation, superior controls and bounded arrival.
- Public runner identity test and both focused contract/default-identity tests pass.
- Strict core library Clippy and formatting of the owned Rust files pass.

Logs are under `runs/ach-900`: `actual-red.log`, `actual-green.log`, `progress-red.log`, `positioner-actual.log`, `core-expanded.log`, `public-initial.log`, `identity.log`, `contract.log`, `clippy.log`. Isolated Rust files were touched before Cargo to avoid the observed main/isolated mtime cache collision. No other release/native builder was started by this task.

`candidate.patch` is against the untouched frozen ACH-895 v2 archive, SHA256 `277a6ea815ed052385821f411b1e8af8f2a5b1c88213840a9958026878595fe5`. Candidate patch SHA256 is `f271400cc181d1cad5516e1cf201fc0afc69b0b550e07a48529536bb21db6346`. `candidate-source.json` contains six modified Rust source paths plus the **new required archive path** `crates/ach-core/tests/fixtures/ach895-yield.json` (SHA256 `9f3fd1b12453d9b5fcfd91ad0d38a8cf35d94421502d13c7df29ebf875598e1f`). The fixture is an owned relative test asset with captured legal poses/adjacent velocities, observed station/focus facts, native prior-shot counts, catalog profiles and provenance hashes; it never includes an ignored `runs` path at compile time. Freeze scripts deriving their file list from ACH-895 must union `new_archive_paths` before creating the new archive.

## Still requiring native evidence

The predictor remains collision-free. Realized velocity is not private drivetrain speed, and a factory-blocked member can move differently after cancellation or turning. The 96.042 predicted C1 margin is narrow and must not be treated as native clearance proof. The early hold, its renew/release sequence, actual launches, both distinct favorable pair minima, per-case deaths/objective timing, and the ringed/moderate casualties must be remeasured with unchanged controls. Physical transit and projection changes can alter previously favorable bearings. No new crossing gain, useful-fire retention, casualty improvement or promotion is claimed before root's native qualification.
