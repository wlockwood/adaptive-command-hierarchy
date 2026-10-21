# ACH-825 native turret and range audit

Turret subtask complete in scratch. No sibling MiniBAR/BAR/Recoil source, frozen input, product source, or Git state was changed. Root must integrate and qualify the combined changes. Scratch root: `runs/ach-825/turret/`.

## Source-backed findings

The native rear-facing Shellshocker barrel was a real aim-state error. The firing cone already rejected rear shots, but `update_weapons` first slewed `WeaponState::aim_heading` toward an impossible rear target. Both `CombatStepper::primary_turret_heading` and trace `weapon_headings` publish that actual state, so hiding a viewer line would conceal the simulator error.

`Beyond-All-Reason/scripts/Units/armart.bos:96` rejects `heading < -16384 OR heading > 16384`, returning zero before the yaw/pitch turns. These are COB heading units: inclusive physical script aiming limits of -90 through +90 degrees about the hull. The same function sets yaw speed 110 degrees/s and pitch speed 40 degrees/s via `Weapon1TurretY/X`. This is distinct from the targeting cone: `units/ArmVehicles/armart.lua` sets `maindir="0 0 1"`, `maxangledif=180`, `turret=true`. Recoil `rts/Sim/Units/UnitDef.cpp:39-51` converts that full-width arc to a cosine of its half-width and normalizes the mount axis; `rts/Sim/Weapons/Weapon.cpp:886-907` applies the 3D cone relative to the body. A targeting cone does not establish a physical yaw limit for every turret.

Recoil `Weapon.cpp:402-437` calls `AimWeapon` with local-space heading/pitch; script piece rotations therefore ride with the hull. A turret retains its local pose as a hull turns, even when no target is available or the aiming request is rejected. `armart.bos` additionally restores to neutral after more than six rejected preaim calls, using an 80 degrees/s restoration turn. The existing bounded native script approximation does not simulate that delayed restoration, script scheduling, or arbitrary BOS execution; this patch does not claim to add them. The corrected pose remains physically inside the script arc.

For parked mobile units, source-backed hull alignment also matters. Recoil `MobileCAI.cpp:34` enables automatically generated attack orders, `SlowUpdate:348` runs automatic acquisition, `ExecuteObjectAttack:744-775` tests whether rotating the hull allows the target then calls `StopMove/KeepPointingTo`, and `GroundMoveType.cpp:3135-3210` turns the hull until its front weapon can aim. The bounded native extension uses the explicit physical yaw property to request the existing zero-throttle body orientation when a unit has no Move order and its target lies outside that yaw arc. It cannot replace an existing Move order.

## Read-only unit DB/MCP and frozen-catalog verification

Tools were not exposed as a hosted MiniBAR MCP connection, so `audit.py` imports the installed local server implementation and calls its read-only `unit_db_mcp.UnitStore` plus `tool_get_units`. It then independently rebuilds the five selected records with `unit_db.unit_record` against the actual BAR checkout. All five weapon records match the database exactly. The record paths and complete selected records are preserved in `source-audit.json`; database writes were never invoked.

| Unit | Role name | Source range | Frozen range | Targeting yaw arc | Yaw/pitch speed deg/s | Script yaw guard |
| --- | --- | ---: | ---: | --- | --- | --- |
| armpw | Pawn | 180 | 180 | unrestricted 360 | 300 / 300 | none recognized |
| armflash | Blitz | 180 | 180 | unrestricted 360 | 240 / 240 | none recognized |
| armrock | Rocketeer | 475 | 475 | unrestricted 360 | 130.0275 / 180.022 | none recognized |
| armwar | Centurion | 325 | 325 | unrestricted 360 | 200 / 200 accelerated | none recognized |
| armart | Shellshocker | 710 | 710 | forward full 180, axis [0,0,1] | 110 / 40 | inclusive +/-90 degrees |

All five weapons have `turret=true`. The frozen catalog already carries the correct five scalar ranges, armart mount direction, firing cone and script speeds. A new export needs one added field on armart's weapon: `turret_yaw_limit_degrees: 90.0`. Old catalogs intentionally default this optional property to `None`; the immutable old campaign input does not gain the new mechanic. A new source-backed catalog is required for qualification.

The exporter reads current BOS source and recognizes only an explicit symmetric heading-rejection guard returning zero before any turn. Unknown, asymmetric, nonrejecting, Lua, or otherwise unresolved guards do not acquire a physical limit. There is no runtime unit-name branch, and no database rebuild is necessary.

Range means the aim-point distance gate in this bounded kernel, independently of collision radii and projectile clearance. Recoil `Weapon.cpp:1100-1127` tests `aimFromPos` to the lead target position using height/cylinder-dependent shaped range; `WeaponDef.cpp:108` defaults `targetBorder` to zero for these non-Melee weapons. No source evidence supports adding a unit radius or the 0.5-elmo projectile-clearance radius to these ranges. The patch leaves range and firing-cone legality unchanged. Exact Recoil height-shaped range, changing script muzzle transforms, and complete 3D hull attitude remain existing approximation limits.

## Deliverable

`runs/ach-825/turret/minibar-turret-state.patch` is a minimal standalone patch against the four-patch native baseline at `runs/ach-819/native-qualification/native`, with exporter changes against the read-only sibling script. Six files, 17 hunks, 551 patch lines. SHA-256:

`795e260b79df56699f0e4047b6d9ed009984850e86a90a6754e6bb8317109d3d`

The patch preserves per-file original context line endings, passes a read-only `git apply --check` against the actual sibling checkout, and composes with movement changes in distinct functions. Raw scratch hashes and normalized-LF semantic source hashes are in `patch-hashes.json`. The tested scratch source may differ in newline bytes from an applied patch; use the normalized-LF hashes to compare implementation content.

Changes:

- `src/model.rs`: optional symmetric physical yaw half-width in degrees, default unrestricted; cached prior hull heading in `WeaponState`.
- `src/catalog.rs`: reject nonfinite or out-of-range yaw half-widths outside [0,180].
- `src/engine.rs`: couple actual barrel pose to hull turns before target/activation/range early exits; refuse out-of-script-arc aim/pitch updates; slew supported constrained yaw through the legal local interval; preserve existing range, cone, yaw readiness, and firing gates. Initialize/reset and deterministically hash the cached hull heading. No movement-function edit.
- `src/world.rs`: orient parked front-limited units via the existing zero-throttle mechanism, preserving Move authority and unrestricted-turret behavior.
- `scripts/make_catalog.py`: export script-derived physical yaw limits independently of targeting cone metadata.
- `scripts/test_make_catalog_yaw_limit.py`: four exporter/source regression tests.

## Validation

Focused RED before aim-state correction: three failures (rear target after hull turn, inclusive arc-boundary pose, moving hull without a target), with the unrestricted targeting-cone control passing. GREEN: all eight engine tests pass. Added coverage checks real hull movement, deterministic hashes and the newly hashed cached heading, disabled/manual/interceptor and fixed-mount observer semantics, projectile launch direction/legality, and the distinction between exact range-boundary aim-point distance and collision-radius overlap.

Idle alignment separately reproduced RED: a parked rear-facing front-limited unit failed to rotate. GREEN covers both automatic and explicit attack targets, zero translation while aligning, unchanged free-360 hull, and preservation of an existing Move.

Final native library suite: **537 passed, zero failed**, in 2.64 seconds. Python exporter suite: **4 passed**. `rustfmt --check` passes on all four edited Rust files. Logs: `red.log`, `green-expanded.log`, `idle-red.log`, `idle-green.log`, `full-lib.log`, `exporter-tests.log`.

Commands from ACH root:

```powershell
cargo test --manifest-path runs/ach-825/turret/native/Cargo.toml --target-dir runs/ach-819/native-qualification/target --lib
python runs/ach-825/turret/native/scripts/test_make_catalog_yaw_limit.py
python runs/ach-825/turret/audit.py
git -c safe.directory=D:/code/BAR/minibar -C D:/code/BAR/minibar apply --check D:/code/BAR/adaptive-command-hierarchy/runs/ach-825/turret/minibar-turret-state.patch
```

No in-game runtime, final combined ACH replay, release build, or screenshot was validated by this subtask. Root is responsible for those integrated checks. No full target copy or large catalog export was created; the existing native qualification target was reused. Cargo artifact collision with a concurrent helper was identified and resolved by exclusive invocation initially and that helper's separate scratch library name afterward; the reported 537-test run printed this task's test set and all nine added native tests.

## Provenance

- BAR HEAD `138018b6b2005cac07b4389d750c9d1f0273c0a4`.
- Recoil HEAD `57a2de17c87078027b345f5557f06dd330108110`.
- MiniBAR HEAD `12c6356013df8399c8c18c62e982b2d2e6486f43`, plus four portable source patches.
- Frozen catalog SHA-256 `f6625b89b2366459ca68113a3d4a8be27c9ea5716d60aa04cb21ffd013ace0b6`.
- Unit database SHA-256 `eba31d098af8a807edad9e4a5a33d18ca92f8d57d76ec7b51ee5078d997c5cd1`.
- `units/ArmVehicles/armart.lua` SHA-256 `e6d245ebde2980cb5abd3091a634d78869cebf09d6f2b9b0f545528b6c6d4eac`.
- `scripts/Units/armart.bos` SHA-256 `7a3a6daf19efc7fccd3a740ba73d151b86e5663eee1b77afe4861c93e06dc7ab`.
- `rts/Sim/Weapons/Weapon.cpp` SHA-256 `b334ba3a40229beeb4243969215069605bebea77930b0c184df577e6561f6e75`.
- Every selected unit Lua/script and supporting Recoil source has an exact absolute path and SHA-256 in `runs/ach-825/turret/source-audit.json`.
