# ACH-1076: local slope profiles for authored ground terrain

`tools/movement_terrain.py` derives binary movement masks from the local height
gradient. Flat plateau interiors remain open at any altitude. Only the cells
spanning a steep edge become blocked, according to the requested movement class.

## Source contract

The portable fixture `tools/fixtures/bar-ground-movement-v1.json` pins BAR commit
`138018b6b2005cac07b4389d750c9d1f0273c0a4`, `gamedata/movedefs.lua` (SHA256
`71ce662653cd8ea109be3c490e9d094a023b30ffd5d58172182d067cd44cafe5`), and Recoil
commit `92efda5e60fb6df54a8f17a87e4f4cdb4aa2de31`,
`rts/Sim/MoveTypes/MoveDefHandler.cpp` (SHA256
`b5ebe19e2ed89c4a7cd24a9d0087d8ad7ee809deb4b513aff0e6dea9f28866f6`). The inspected
source files were clean relative to those commits.

BAR's final `setMaxSlope` processing divides explicit declarations by 1.5 before
the engine receives them. Recoil's `DegreesToMaxSlope` clamps that raw engine
input to [0, 60], multiplies by 1.5, and returns `1 - cos(angle)`. Applying the
engine multiplier directly to BAR's declarations would overstate capability.

| Classes | Declared degrees | Raw engine input | Effective degrees | Slope modifier |
| --- | ---: | ---: | ---: | ---: |
| TANK2, TANK3 | 27 | 18 | 27 | 18 |
| MTANK3 | 27 | 18 | 27 | 25 |
| HTANK4 | 27 | 18 | 27 | 36 |
| SBOT2, BOT2, BOT3, HBOT4 | 54 | 36 | 54 | 4 |
| TBOT3 | absent | default 60 | 90 | engine default `4 / (scalar + 0.001)` |

The Lua processing forces slope modifier 4 for BOT classes with explicit
maxslope. TBOT3 omits maxslope, so that processing does not run; the engine's
Tank/KBot default raw slope is 60 (Hover would default to 15). Slope modifiers
are recorded as provenance; this helper emits binary passability and does not
apply slope speed changes.

These nine actual classes cover the qualified 43-unit catalog at
`runs/ach-1059/export-qualified/catalog.json`. `BOT` is an explicit BOT2 alias
for the synthetic/native fallback contract, not a BAR MoveDef. Unknown classes
fail rather than using a name-prefix guess. Unit-specific `max_slope` values,
including the sometimes misleading value 17 for legsrail, do not define masks.

## API and approximation

`load_profiles(path=None)` returns uppercase-keyed records. Its default fixture
resolves relative to the helper's own `fixtures` directory. No BAR checkout is
needed at runtime; frozen tools must copy the helper and that relative fixture,
or load an explicitly supplied fixture path.

`passability_from_height(heights, classes, profiles=None)` takes a zero-origin
node grid (`cols`, `rows`, `origin_x`, `origin_z`, `step_x`, `step_z`, `values`).
Each output cell spans four nodes. The helper takes the maximum corner gradient
using physical X/Z spacing and converts it to
`1 - 1 / sqrt(1 + gx*gx + gz*gz)`, then compares it with the class scalar.
Class lookup ignores case while output `movement_class` preserves the caller's
label. Output layers use `cols`, `rows`, `cell_size_x`, `cell_size_z`, `passable`.
Invalid dimensions, nonpositive spacing, nonzero origins and nonfinite inputs
are rejected.

This is a conservative authored-grid approximation, not exact reproduction of
Recoil's terrain sampling. Water constraints, footprint clearance and static
blockers require separate handling. A passable plateau interior can still be
unreachable if every surrounding edge is blocked.

## Verification

The root agent observed the missing-module RED result before implementation.
The focused suite has 13 tests covering altitude invariance, plateau interiors,
cliff edges, 20/40/60/85 degree slopes, individual steep corners, anisotropic
spacing, case preservation, unknown classes, malformed grids, portable fixture
loading, the explicit BOT alias and independence from unit-level slope stats.

Run `python -m unittest discover -s tools -p test_movement_terrain.py`.
No Cargo, native episode or training command belongs to this helper task.

Root integration addendum: deterministic output layer sorting added after a full-suite run exposed process-dependent set ordering; a regression now covers sets and reversed sequences. The helper suite has14 tests. Both future generators use the helper; campaign preparation freezes it and the profile fixture. Full Python214/Rust863 passed (one Rust ignored), native class/plateau checks and three browser playbacks passed. [Integrated evidence](../../design-docs/ACH-Slope-Masking-Results.md).

## Tracking summary (2026-10-24)

Status: DONE / VERIFIED. Owner: GPT-6.1 Sol Medium.

[Slope profiles](ACH-1076-slope-profiles.md); portable source class limits and gradient masks, no unit max_slope inference.
