# ACH-1069: opt-in authored all-terrain shelves

Owner: Codex helper. Python implementation complete; root owns native/runtime verification. No training or Cargo/native execution performed by this helper.

`build(..., differential_terrain=False)` and `encounter`/`terrain_map` now accept an explicit opt-in boolean. CLI/config support `--differential-terrain` / `--no-differential-terrain` and `"differential_terrain": true`. Default is off. Invalid nonboolean configuration fails before output creation. Manifest settings/case records expose the flag and describe the authored mobility contract.

Opt-in ridge/choke maps add a high rough shelf at x `[map_midpoint-768, map_midpoint-384]`, z `[256,640]`, with height at least the sampled relief. TBOT3 class matching is case-insensitive. Its passability retains the old base mask; ordinary classes additionally exclude shelf cells. Existing absolute choke wall cells remain blocked to every class. The shelf stays outside the choke wall and normal generated spawn strip, and ordinary ground has a connected bypass around it. Flat maps remain exactly unchanged even with the opt-in enabled. No water, static blocker, resource-node or movement-slope physics changed. This is explicit authored class geometry, not a BAR slope-parity claim.

The shelf location deliberately avoids generated units and radars. It provides a bounded mobility distinction for future terrain-aware controllers; it does not guarantee useful shooting coverage of every objective at every army scale. Existing frozen campaigns are untouched. The manifest generator hash changes with source as intended, but golden hashes prove default flat/ridge/choke map physics are byte-identical.

Validation followed test-first: three new API/contract tests failed before implementation, then passed. `python -B -m unittest discover -s tools -p 'test*procedural*.py'`: **31 passed**. Checks cover default golden map hashes; opt-in flat identity; high TBOT3-exclusive shelf cells; case-insensitive class matching; preservation of all absolute walls; connected ordinary bypass; unchanged water/static blockers; deterministic bundles and recorded setting; boolean validation before mutation; generated spawn centers remain passable.

Native body-clearance/pathing and actual runtime selection of useful high terrain remain root verification responsibilities. This helper changed only `tools/prepare-procedural-battles.py`, `tools/test_prepare_procedural_battles.py` and this report.

## Gap placement follow-up

The initial upper-strip shelf above is retained only for direct `terrain_map` calls that omit the new optional `shelf_center`. Actual opt-in encounters now pass a center at the midpoint of the clear x gap between both initial formations and at map z midpoint. Their shelf is **256 wide in x and 768 deep in z**. This brings authored rough high terrain into the encounter corridor rather than placing it at the distant upper map edge. Each case records `shelf_center` (None for flat/off).

For choke maps, the generator prefers a bounded shift toward map midpoint ±384 if that keeps the entire shelf outside the absolute wall. Shift candidates are clamped to the clear formation gap with unit-radius and grid-edge margins. If no entirely wall-free candidate fits, absolute wall masking still wins for all classes; the shelf never overrides absolute obstacles. Ordinary passable cells retain a connected bypass outside the shelf ends. Flat maps and default-off golden physics remain unchanged.

Opt-in scenarios now set **only side 0** `terrain_positioning: mobility_refuge`, matching the root-owned runtime feature. Side 1 retains its Legacy behavior. No such field is emitted when the option is disabled. Runtime support must be built before running these new opt-in scenarios.

Two follow-up contract tests were observed failing before implementation. Final verification: **32 procedural Python tests passed**, including explicit centered shelf boundaries, preservation of absolute choke walls, deterministic setting/geometry metadata, generated body clearance from shelf x bounds, spawn-center passability and full ordinary-mask connectivity for generated fixtures. Diff check clean. No native execution or training performed; root owns native terrain behavior and runtime usefulness verification.

## Tracking summary (2026-10-24)

Status: COMPLETE / OPT-IN MASKS. Owner: GPT-6.1 Sol Medium.

[Authored movement masks](ACH-1069-terrain-masks.md); opt-in class-exclusive shelves and ordinary bypass.
