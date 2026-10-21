# ACH-919: recheck unsafe nominal detours around stationary peers

Status: **isolated candidate ready for root freeze/native qualification; source ownership returned**. No main/MiniBAR edits, Git mutations, release builds or native episodes were performed. ACH-913 remains frozen and its failed native ACH-915 result remains intact.

This candidate implements only the source-backed predicate correction from [ACH-918](ACH-918-turn-check-diagnosis.md). An existing proposed no-focus nominal detour must still be physically checked around the same observed stationary own peer when its nominal chord is already unsafe. The old requirement that the instantaneous nominal chord first clear96 prevented this at recorded tick390, replacing the previous checked braking goal with an unchecked longer goal.

## Exact scope and source

Worktree: `runs/ach-919/wt`, created by root at base619163c and overlaid with the exact144-file ACH-913 archive. Baseline archive SHA256 `18e56f3c915bc18b733868db6a8558a0cb6c7e3c615ec137644a684cdcd72632`.

Only these three candidate paths differ from that baseline:

```text
crates/ach-core/src/travel_separation.rs
crates/ach-core/src/combat_positioning.rs
crates/ach-core/tests/fixtures/ach915-close-pass-390.json
```

Production change: remove the nominal-chord-clearance conjunct and its now-unused temporary nominal trajectory. The stationary peer must still have an actual outgoing stop and exactly zero observed velocity; the proposed path must still physically conflict. All-peer outgoing reservations and known legal motion, supported cadence, existing candidate angles/lengths/Score, strict station progress, peer-deficit preservation, authority/map/threat/movement/forward guards, no-focus/terminal scope and final emitted-point checking are unchanged. No new angle, clearance, horizon, timer, persistence state, mask, station, parent-plan logic, configuration or identity change is introduced. New mode `turn_checked` remains the explicit isolated913 option; Nominal/TurnAware and qualified v3 paths retain their semantics.

The positioner test helper now reads the recorded tick from its owned fixture, retaining375's original value. The new390 fixture contains the complete legal own reservations, adjacent own poses, actual commands, mission/ownership/stations and frozen catalog movement facts. It includes exact ACH-915 replay/actions/decisions/manifest hashes, actual ACH-913 source hashes/archive identity and captured runner hash. It is an owned source-tree asset; compilation never reads ignored `runs` files.

Patch: `runs/ach-919/turn-checked-renew.patch`, **SHA256 `fd13d371b4c744fd0b7c82a2758302cd252d5a477b86ec7cf94e3dfd57497283`**. This is an overlay against frozen913, **not bare main**. `candidate-source.json` and `package.py` contain exact before/after hashes and verify every unowned baseline file is unchanged.

| Candidate path | SHA256 |
|---|---|
| travel_separation.rs | `fd8fcfd4704412d5c2999b6f5ed8828116e6778bce5af0a50e91a812cbbb88b6` |
| combat_positioning.rs | `ed018286834fa3b63c8cb3f6a0fcf0ac09ed1917749c82bab23c97998afe343b` |
| ach915-close-pass-390.json | `31b396d8b82ee059f30c6bc90809eb85d1be4e27954c752d9ab656f9c40ed8e7` |

## Actual390 RED/GREEN

The test reconstructs the actual recorded390 positioner and first confirms its nominal emitted goal `(1532.2867,1189.5448)`, nominal chord clearance **83.1413 <96**, and physical baseline **74.93734** against the observed stationary Blitz. It then enables the checker and requires strict physical improvement at the actual final emitted destination, unchanged station allocation/ownership and no new peer deficit.

- **RED**, old predicate (`red.log`):74.93734→74.93734; assertion fails because the nominal chord precondition bypasses the physical search.
- **GREEN**, only that precondition removed (`green.log`):74.93734→**84.178345**; emitted goal `(1436.8569,1042.6173)`; station distance319.92035→**309.01932**. Source geometry supersedes the approximate Python83.31 estimate from918; the chosen point agrees. The test does not assert a new fitted acceptance floor or claim96-unit safety.

| Shellshocker versus peer | Baseline physical minimum | Candidate |
|---|---:|---:|
| Pawn296 |226.3030|215.9240|
| Blitz297 |74.9373|84.1783|
| Rocketeer298 |281.6838|281.6838|
| Centurion299 |116.8880|116.8880|
| Pawn300 |324.2402|323.3068|

Every previously clear peer remains above96; the primary existing deficit improves. The retained375 regression still emits its previous checked goal and improves79.2945→90.0182. The current repair remains a bounded partial forecast improvement; native multi-decision behavior and casualties are unverified.

## Validation

All Cargo runs used isolated source with touched Rust mtimes, shared809 debug target and dev/test debug symbols disabled. Tests/guards are inherited unchanged except the new390 regression.

- **81 core library tests passed**: new390, original375, all stationary/actual-command/missing-motion/cadence/legal-guard controls, prior Nominal/TurnAware and v3 unit regressions.
- **5 public motion configuration tests passed**.
- **11 public separated-transit tests passed**, including ordinary no-focus byte identity and the original passing crossing, holds, authority and lifecycle controls.
- Strict core Clippy `--lib --tests -- -D warnings`, rustfmt checks on changed Rust files, and `git diff --check` passed.
- After metadata provenance was completed, the exact owned390 fixture was rebuilt and its focused GREEN rerun passed. Runner identity/config/preparer files are byte-identical to frozen913; no native-spawning runner tests or broad build were performed.

Evidence: `runs/ach-919/red.log`, `green.log`, `core-tests.log`, `clippy.log`, `candidate-source.json`, patch and source-owned fixture. Root has source ownership for freezing/building.

Next gate remains the single frozen native C1/ringed43 comparison against qualified Nominal v3, preserving Stable/Assigned/All/model/opposition/goals/resources. Require actual all-friendly spacing improvement with no additional casualty and no slower retained objective; report rejection before any broader matrix. The extra Blitz death in915 is not claimed fixed by this source test.
