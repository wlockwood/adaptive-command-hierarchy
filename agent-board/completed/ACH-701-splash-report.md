# ACH-701: MiniBAR splash impact surface fix

Coordinator completion: the reviewed patch was applied to the actual sibling and committed as `12c6356013df8399c8c18c62e982b2d2e6486f43`. All 503 actual native library tests pass. The unchanged-catalog controlled probes now measure Pawn 88.8 DPS and Blitz 85.8 DPS versus source 90; root evidence is `runs/gradient-damage-qualification/dps.json`, retained in the final [gradient receipt](../../design-docs/qualification/2026-10-20-gradient-training.json). Bootstrap accepts that committed revision and verifies both patches. The sections below preserve the helper's earlier isolated handoff.

Status: reviewable patch prepared in `target/minibar-splash.patch`. Work was performed in `target/minibar-splash-verification`; the MiniBAR source checkout was not modified.

## Finding and change

`src/engine.rs:4670` selected collateral units using blast radius plus unit radius, then attenuated damage using blast-to-unit-center distance. That made a blast touching the collision surface receive less than full damage and admitted targets beyond the blast's actual surface-distance envelope.

Recoil's reference implementation in `RecoilEngine/rts/Game/GameHelper.cpp:128-150` measures point-to-collision-surface distance, rejects distances beyond the explosion radius, gives full damage inside one elmo or with edge effectiveness 1, and otherwise uses `(R + 0.001 - d) / (R + 0.001 - d * edgeEffectiveness)`.

The patch adds a MiniBAR cylinder-surface distance helper, using the supported horizontal movement radius, vertical movement bounds and collision-height scale (`src/model.rs:329-384`, `src/engine.rs:3461-3472`). Positive-radius splash now uses that distance for both hit cutoff and Recoil's falloff. Zero-radius handling, direct-target resolution, shield interception, armor, flanking order, shooter exclusion and friendly-fire rules remain unchanged.

## Test evidence

The new tests were run before the implementation. Four exposed the defect: surface contact dealt 87.5 instead of 100, center-distance falloff produced 52.5 instead of the surface-distance result, a near-zero blast missed a target inside its surface envelope, and a blast inside a flight unit's collision volume dealt 75 instead of 100. The outside-radius and shooter/friendly filtering cases passed before the fix.

After the fix:

- `cargo test --lib`: **503 passed, 0 failed**.
- `cargo test --release --lib splash_ -- --nocapture`: **9 passed, 0 failed**.
- `cargo fmt --all -- --check`: passed.
- `git apply --check` against the read-only `D:/code/BAR/minibar` checkout: passed; no files were changed there.

The scratch copy initially lacked `data/brains/from_replays/tactical/baseline.json`, which caused two unrelated library tests to fail while loading that fixture. After copying that one fixture into scratch, the complete library suite passed.

## Limits and follow-up

MiniBAR only represents the target as a vertical cylinder. The helper is a bounded approximation of Recoil's actual collision-volume surface query; it cannot reproduce arbitrary collision-volume shapes, offsets or hit-piece geometry absent from the MiniBAR model. Ground/air separation remains covered by the existing aircraft-under-ground-splash test, and the new airborne test verifies a blast point inside a flight unit's modeled cylinder.

Pawn/Blitz DPS probes were not run. Run those after applying the reviewed patch to MiniBAR and compare the statistical output there; this report makes no claim about those unit-level results.

## Portable bootstrap follow-up

Added `patches/minibar-splash-surface.patch`, `-ApplySplashPatch`, and README setup guidance. Bootstrap accepts the original baseline `8994234ef8ec954c729a3d4fb72664337949964b` or existing routing revision `3d758b07029cb54fdd01a886fe3588d22291ae8a`, then reverse-checks both patches. Existing checkouts need the explicit flag for each missing patch; `-CloneIfMissing` applies both. The script preflights both patches before applying either and reverse-checks both afterward. No future splash commit hash is assumed.

The repository has no Pester setup or bootstrap-specific test suite. I exercised disposable copies of the script and local MiniBAR clones at both supported revisions:

- Baseline without flags refused before edits; `-ApplyRoutingPatch` alone also refused before edits because the splash flag was missing.
- Both flags applied and verified both patches from baseline.
- Routing revision without splash opt-in refused untouched; `-ApplySplashPatch` then applied and verified the splash patch.
- An already-patched checkout verified with no flags.
- `-CloneIfMissing` created a clone from a local test remote and applied and verified both patches.

These checks used disposable directories under `target/`; the native MiniBAR checkout remained read-only.
