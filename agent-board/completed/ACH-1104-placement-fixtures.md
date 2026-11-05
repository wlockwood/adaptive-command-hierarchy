# Stage D opening placement fixtures

Generated and froze eight scenarios before any Stage D outcome. Root owns native execution within the existing eight-call Stage D allocation. This helper made **zero native/Cargo calls**, read no existing run outcomes and changed no original opening inputs or corrected terrain-inputs catalog.

Entry point: `examples/bar-opening/placement/manifest.json`.

Manifest SHA-256: `33431039091401fbfdb43d953003325a91a81622d8fe6efa229d476b4dec8093`.

## Fixed cases

Each case runs 9,000 ticks from the original one-commander, 1,000 metal / 1,000 energy, 1,000 total storage start. Both sides retain the exact original constructor and mixed combat production chain. Uniform authorization is 10,000 metal / 100,000 energy; it is permission rather than cash. Scenario dependency indices are remapped after removing the original LLT, including expansion through removed ancestors.

| Policy | LLTs | Planned metal | Planned energy |
| --- | --- | --- | --- |
| Local baseline | 1, coverage candidates | 2,098 | 12,460 |
| No defense | 0 | 2,013 | 11,780 |
| Greed | 0; constructor adds fourth mex | 2,063 | 12,280 |
| Choke battery | 2, public approach focus | 2,183 | 13,140 |
| Fortress | 4, coverage candidates | 2,353 | 14,500 |

Each layout has four variant-versus-local-baseline matches: no defense, greed, choke and fortress. The variant is side 0 in layout 0 and side 1 in held-out layout 1. Seed remains the original 1104; no seed or winning snapshot is selected after an outcome. Exactly `layout0-choke.json` and `layout1-fortress.json` request full captures, as root preregistered; the other six are compact.

Greed appends the new extractor after the existing constructor expansion chain rather than introducing a forward dependency. Choke requests approach candidates near `(1888, gap_z)` or `(2208, gap_z)`; fortress coverage requests see evolving owned occupancy. These are actor candidate requests, not forced native positions, authoritative preview masks or guaranteed placement/firing outcomes.

## Public terrain contract

Both 4,096-square maps use 64-unit cells. A central ridge has a flat 128-unit plateau from x=1984 through x=2112, raised 256 above the original height 10. The ground-level gap is 256 units wide around z=2048 in layout 0 and z=1408 in held-out layout 1. Flat 96-unit aprons protect the original near-ridge mex footprints at `(1920,768)` and `(2176,3328)`; those public notches are recorded as part of the terrain approximation.

Passability derives from the actual maximum bilinear gradient at each cell's four corners. Plateau cells remain passable; cliff edges exceed ordinary bot/commander slopes. Mobile source `max_slope` degrees convert with tan; >=90-degree all-terrain units use a high 1e9 ratio. Shared classes use the most restrictive source member (bot2 therefore respects the 14-degree member). This is a conservative class-mask approximation, not BAR terrain-normal/pathfinding parity. Static `max_slope` values in the new `terrain-inputs/catalog.json` are already converted native footprint ratios and remain untouched.

Original node order is preserved. Fourth nodes `(1024,3264)` and `(3072,832)` are appended with yield 2000. All eight nodes remain more than 1,000 units apart; the measured minimum is **1,152**. The native 0.001 extraction contract therefore yields 2 metal/s per nominal node, subject to actual native activation/upkeep. The exported radius remains an explicit approximation.

## Optional plasma and qualification limits

`armguard` is preregistered as deferred. Its 1,250 metal / 12,500 energy plus the baseline's 2,098 metal exceeds the approximate 2,600-metal opening estimate, and one constructor needs 241.25 source build-seconds for the plasma alone. The estimate is not native generated income. No unaffordable plasma completion, elevation reward or MRPC win is fabricated.

The manifest freezes expected checks: eight complete horizons; ideally zero rejected/unresolved jobs while retaining all failures; actual chosen sites, construction evidence and ownership; legal routing; real firing pressure; separate actor/referee asset outcomes. These eight cases are bounded contrasts, not a posture tournament, calibrated scalar fitness or broad generalization result.

## Verification

Tests were written first and observed the missing-generator failure. After implementation:

```text
python -I tools/test_prepare_opening_placement.py
Ran 6 tests ... OK

python tools/prepare-opening-placement.py
Wrote eight Stage D fixtures; no native calls made.

python tools/prepare-opening-placement.py --check
Verified preregistered fixtures.
```

Tests verify actual corner slope conversion, the all-terrain exception, flat plateaus and blocked edges, open ground gaps, flat near-ridge mex footprints, node spacing/yield, source army preservation, backward-only dependency remapping, uniform resources/permissions, predetermined captures, immutable inputs and refusal to overwrite frozen outputs. Native routing, construction access and weapon effects remain for root's registered calls.
