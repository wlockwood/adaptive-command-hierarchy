# ACH-878 report: opt-in separated surround transit

Status: DONE (implementation and public-core/runner checks). Owner: Claude sub-agent. No Git writes, no native MiniBAR, no training process, weights, reward or other agent's file touched. Native gates (below) are root's; the feature stays opt-in.

## Verdict

`BotConfig.surround_transit` (`off` default, omitted from serialization / `separated`) lets the combat positioner run the existing `steer_travel` guard during a normal Raid `surround`, but only for units still closing on their station from outside their own firing envelope. On the ACH-874 favorable-road state (tick 750, exact catalog speeds/ranges/radii) the Blitz now receives a waypoint at ticks 750-810, every station is bit-identical to the default, and a kinematic closed loop raises the minimum Pawn1-Blitz distance from 13.9 to 99.2 (default would overlap) with the Blitz reaching its station 27 ticks (0.9 s) later than the straight chord. One design adjustment (ring inflated by the unit radius, below) was needed to get that result.

## Flag

- Config JSON (per bot): `"surround_transit": "separated"`. Default `"off"` is never serialized, so existing configuration bytes, fingerprints and executor/bundle ids are unchanged (asserted byte-for-byte). Unknown values (`"nearest"`, `"Separated"`, `"on"`, `true`, `null`, `""`) are rejected by serde (`deny_unknown_fields`/enum).
- Rejected with `CombatExecution::Historical` (`HierarchyBot::new` returns `InvalidInput`, same rule as turn-aware/approach/line). Accepted by every fixed policy (Legacy, Coordinated, Direct, Screen, Pincer, Regroup) under Coordinated and Synchronized execution; the learned policy is not required.
- Manifest: `configuration.bots[i].surround_transit` is always present (resolved, like the other motion flags); a nondefault side adds a top-level `motion_overrides` entry `{side, surround_transit, contract: "surround-transit-v1", scope, fixed_reservations, standoff, stations, identity}`. The setting is bound into `configuration_fingerprint` through the serialized config bytes; `executor_version` and `bundle` are intentionally unchanged (asserted).

## Behavior (combat_positioning.rs)

`transit_mode` = flag on, focus present, not terminal, not `superior`, `order.kind == Raid`. A request is a transit unit only if it is a mover, engaged, not held, has speed and range, is farther than `0.98 x range` from the focus and farther than the spacing (96) from its allocated station. Every other request (in envelope, held, within spacing/8 of station, unengaged, fixed) is a fixed reservation in the predictor and never receives a detour. Transit units carry one exclusion ring (focus, `0.75 x own range + own radius`) in the `steer_travel` request; in transit mode the movement and forward limits are also given to the nominal-mode search, and the post-selection validity check (candidate waypoint AND the 3 s extended destination/chord, falling back to the unextended waypoint) additionally enforces the ring. Allocation, flanks, ownership, epochs and `Station` records are untouched; the destination is the waypoint only while `steer_travel` finds a strictly better 1.25 s closest approach, otherwise the station, so the unit returns to its station when the conflict clears. The no-focus code path is unchanged (`focus.is_none() || transit_mode` gate; limits/fixed/zones only differ when `transit_mode`).

## Files and lines

- `crates/ach-core/src/runtime.rs` (CRLF preserved): `SurroundTransit` enum 159-176; `BotConfig` field 239-240 and default 275; `HierarchyBot::new` historical rejection 331; positioner configuration 1172-1173.
- `crates/ach-core/src/combat_positioning.rs`: field 13, `configure_surround_transit` 52-57, transit set/rings 526-558, request changes 571-607, gate 611, post-selection ring check 643; inline tests (conflict search, held/unengaged/terminal/Defend/Hold/Delay equal to default, stations unchanged, ring) at the end of the test module.
- `crates/ach-runner/src/artifacts.rs`: `SURROUND_TRANSIT_CONTRACT` and `motion_overrides()` 93-122, resolved flag 375, manifest `motion_overrides` 395-398, unit tests `surround_transit_identity_tests`.
- New tests: `crates/ach-core/tests/surround_transit_separation.rs` (11 tests), `crates/ach-runner/tests/surround_transit_identity.rs` (1 CLI manifest test). Not touched: main.rs, existing CLI test files, travel_separation.rs, formation_slots.rs.

## Fixture

`TICK_675` seeds the persistent flank slots exactly as the recorded run (focus 301 first becomes the focus at tick 675 after the first defender died); stepping `HierarchyBot` (Direct policy, same region/rally/target/map as the replay) at 735 and 750 reproduces the replay's logged stations to 0.01 (asserted for 735). Own positions/health and contacts at 675/735/750 are the replay's recorded observations; profiles carry catalog max_speed 87/101/50.7, range 180/180/475, radius 11/15.5/12, AoE 4/4/24 (spacing stays 96), turn rate and acceleration. The closed loop is kinematic (no collision, straight drive at catalog speed toward the last commanded destination, bot stepped every 15 ticks, enemy static or drifting east 1.33 u/tick until tick 850).

## RED then GREEN

- RED, before the algorithm (config/enum/setter stubbed so the file compiles; log `runs/ach-878/red-surround_transit_separation.log`): 3 failed, 6 passed. Failing: `tick_750_blitz_gets_a_transit_waypoint_while_every_station_is_unchanged` ("transit waypoint" absent), `closed_loop_crossing_is_removed_with_bounded_arrival_delay` (separated min distance 13.94, identical to the default), `every_override_in_a_position_sweep_obeys_the_transit_limits` (0 overrides). The guards (inert, superior, in-envelope, no-focus, config) passed already, as intended.
- Intermediate finding (exact `0.75 x range` ring, no radius): the first GREEN attempt dithered between the south and north side (waypoints 750-810 alternating a 75 degree detour each replan), min separation 37.0 at tick 851, arrival 901. The tick-750 southern candidate lands 136.6 from the focus, 1.6 outside the bare 135 ring, so it is legal once and illegal the next replan. Ring slack of 15, 30, 45, 60 or 90 all gave the same stable north route (min 99.2, arrival 873), so slack as small as the Blitz radius (15.5) suffices.
- GREEN, final (after the last `rustfmt` pass; `runs/ach-878/green-final.log`, `runs/ach-878/green-surround_transit_separation.log`): `cargo test -p ach-core` 35/35 result lines ok (lib 62 tests incl. the new inline test, `surround_transit_separation` 11/11); `cargo test -p ach-runner --no-fail-fast` all 11 targets ok (`surround_transit_identity` 1/1, bin unit tests 8/8 incl. 2 new, `metrics_cli`, `raid_plan_mask`, `execution_identity`, `line_identity`, `baselines`, `cli`...). `cargo clippy -p ach-core -p ach-runner --all-targets -- -D warnings` clean (after fixing 3 lints in my own new test). `rustfmt --edition 2024 --check` clean on all five owned files.

Closed-loop results (separation = centre distance, kinematic, 1200 ticks):

| Case | Default min Pawn1-Blitz | Separated min (any pair) | Default arrival | Separated arrival | Blitz waypoints at ticks |
| --- | ---: | ---: | ---: | ---: | --- |
| recorded orientation, static enemy | 13.9 (tick 796) | 99.2 (99.2) | 846 | 873 (+27) | 750 765 780 795 810 |
| recorded orientation, enemy drifting | 6.4 | 96.1 (96.1) | 884 | 909 (+25) | 750-840 |
| mirrored, static / drifting | 85.7 / 89.9 | 119.3 (103.8) / 117.2 (105.9) | 869 / 909 | 881 / 922 | 750 only |

Mirroring changes the flank tie-breaking, so the mirrored default does not reproduce the crossing (not asserted there).

## Test inventory (surround_transit_separation.rs)

tick-750 waypoint appears, within 75 degrees of the station bearing, closer to the station, nominal closest approach to the settled Pawn 0.34 -> >= 0.95 x 96, ring-clear chord, all stations identical, other units get no waypoint; tick-735 fixture fidelity vs the logged stations plus first predicted conflict; closed-loop (4 variants); clear transit (Blitz at (1900,700): destination == station and the whole `commands` JSON identical to default); superior (`screen_superior`, ratio > 2, commands identical); in-envelope Blitz fixed; 100-position sweep (overrides legal, within 75 degrees, region/map, chord outside 0.75 x range, inert cases byte-identical); ordinary no-focus 900-tick formation run with Off vs Separated step JSON byte-identical (formation phase only); config defaults/round-trip/rejections; Historical rejection and fixed-policy acceptance. Inline (`combat_positioning.rs`): searched genuine-conflict geometry, then held, unengaged, terminal and Defend/Hold/Delay all equal the default `Off` commands, stations unchanged, only the transit unit steered.

## Assumptions and design adjustment

1. Ring = `0.75 x own range + own radius` (spec: `0.75 x own range`). The center-based ring still holds (asserted `>= 0.75 x range`) and the inflation is only the body radius (11-15.5 for the fixtures); evidence above. If root wants the bare ring, replace `+ r.radius` at combat_positioning.rs:556 and expect the dithering/37-unit result on this fixture.
2. "Held phases": held means `held_units` (the approach pacer's holds), the only held concept the positioner receives; "terminal" is the existing `terminal` argument.
3. Transit eligibility is evaluated from current position each decision, so a unit that enters its 0.98 x range envelope while still on a crossing chord is no longer steered (accepted residual; in the fixtures the earlier detour has already cleared it, min 99).
4. Only the nominal predictor was exercised numerically. With `travel_prediction: turn_aware` the same code applies (forecast curve checks), but no test covers the combination.
5. The closed loop has no collisions or turning; ACH-874's realised delay estimate (about 25 ticks lost to collision) is not modeled.

## Skipped / not done

- No release or workspace-wide build; no native MiniBAR episode (root's gates). Everything above used `CARGO_TARGET_DIR=...\runs\ach-809\target`, `CARGO_INCREMENTAL=0`, test/dev debug=0; free space stayed 1.2-1.8 GB, never below the 900 MB start threshold.
- ach-train and ach-minibar test suites were not run (not touched; ach-minibar is a dependency of the runner build).

## What root must do for native qualification

1. `main.rs` already copies `bot.surround_transit` into the resolved configuration (line 356). If metrics/summary output should disclose it, call `artifacts::motion_overrides(config)` (pub(crate), returns the same entries written to `manifest.motion_overrides`).
2. Provide a way to set the flag per side for the ACH-882 pilot (scenario JSON `bots[i].surround_transit: "separated"` already works through serde; a CLI override flag, like `--combat-execution`, is root's to add and was not touched).
3. Gates (unchanged, root-owned): exact 10-case formation232 and C1 baselines with the flag off must be bit-identical to current (config bytes/fingerprints/executor ids are unchanged); with the flag on: zero rejected actions, favorable seed-7 (and C1 seed 19) Pawn/Blitz minimum separation and R37.5 exposure improved without casualty or time regression, moderate seed-7 extra-loss case checked. Remaining native risk: nominal prediction mismatch (turn-in-place, braking, collisions), and that a detour may be absorbed by pathing/collision with the engine; `travel_waypoints` in the `combat_positioning` event show every override and its tick.
4. Keep opt-in until those pass.
