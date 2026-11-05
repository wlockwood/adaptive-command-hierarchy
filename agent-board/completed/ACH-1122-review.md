# ACH-1122: independent viewport and BAR icon review

2026-10-26. Read-only review of `viewer/{viewport,icons,app}.js`, their new tests, `viewer_payload.rs`, `replay_refresh.rs`, the early `--refresh-replay` CLI branch, and `tools/export-replay-icons.py` plus its tests and generated bundle. Only this report was written. No source changes, Cargo, native calls, Git operations or campaign changes were performed. The native ledger remains outside this review; root reported 33 calls and six captures consumed.

## Disposition

No important implementation blocker was established in the reviewed source. Root's browser/CDP gesture and rendering checks remain necessary: pure camera/event tests and source inspection do not prove real mouse gestures or decoded icon appearance. Root reported the new pure checks passing; this reviewer did not repeat them.

## Camera, gesture and picking checks

- Wheel zoom uses canvas-local CSS coordinates, normalizes pixel/line/page deltas, anchors the world point under the pointer subject to map-edge clamping, and bounds zoom to 1..32. The wheel handler is scoped to the canvas with a nonpassive listener and prevents page scrolling there.
- Middle-button dragging captures its pointer, translates CSS-pixel movement through the current scale, and ends on matching pointer release, released button state, cancellation, lost capture or window blur. Middle auxiliary clicks are prevented. Left selection remains a separate button-0 click path.
- Draw projection, hit targets and click coordinates share CSS pixels; device-pixel scaling is confined to the drawing context. Each redraw rebuilds hit targets with the current camera. Resize recalculates projection while retaining the camera's world center/zoom; Fit map explicitly resets it.
- The map canvas follows its fixed CSS container and caps device-pixel ratio at two. Public terrain raster dimensions are independent of zoom and capped at 2048 on the longest edge, avoiding the former risk of a zoom-scaled giant terrain canvas. Icon tint caches are reused by asset/color and do not grow per frame or per zoom step.

Browser checks for root: wheel at a visible unit and verify anchor stability; middle-drag inside and beyond the canvas then release/blur; left-click the newly positioned sprite; resize and repeat picking; Fit map after edge panning; check the normal and high-DPI display. Verify that browser autoscroll does not activate and that the page scrolls normally outside the canvas. These remain behavioral verification, not new simulator calls.

## Icons, legal disclosure and source identity

The renderer uses an owned/referee unit's explicit `definition`. Contact icons use only explicit identity for LOS/ghost/remembered records; radar/sonar do not acquire a typed icon from a role, ID or another unit's definition. Unknown definitions and failed asset decoding return the existing generic marker path. No concrete hidden-contact type leak was established.

The current bundle contains 2,029 unit mappings and 670 deduplicated PNG assets corresponding to 672 source PNG paths. A read-only hash comparison verified **all 979 recorded source-file SHA256 bindings and all 672 source asset-path bindings** against the local `Beyond-All-Reason` tree, with zero mismatches. The bundle records commit `df5240b19a739b36184cd9e402d21d0d074dabed`, source-file hashes, source paths and the icon license notice; it explicitly avoids claiming a pristine source checkout. This reviewer did not execute Lua or regenerate the bundle.

Spot checks match the authored source mappings: `armcom` uses `armcom.png`, `armck` uses `bot_worker.png`, `armflea` uses `bot_t1_flea.png`, `armpw` uses `bot_t1_raid_0.7.png`, `armwar` uses `armwar_1.15.png`, `armrock` uses `bot_rocket.png`, and `armart` uses `vehicle_arty.png`. Opening structures use their source-specific assets rather than a role-wide substitute. Units with unknown source icon types retain asset-null metadata and generic fallback rather than borrowing a guessed type.

The exporter parses data and explicitly audited postprocessing without running Lua. It refuses changed postprocessing, dynamic unresolved icon overrides, unsafe asset paths, missing files and invalid PNG structure/pixel streams. Assets are embedded unchanged and deduplicated by content. Per-replay export prunes unit mappings/assets to recorded definitions/identities while retaining provenance. Browser images accept embedded PNG data URLs only, validate decoded dimensions, and do not fetch arbitrary source paths.

Tinting multiplies the source art and restores its alpha rather than replacing its black details. Size and draw order come from source metadata, with a deliberate display-size clamp. This is a strategic-icon renderer, not a claim of exact BAR engine icon zoom/radius behavior. The real bundle's only size-zero unit, `raptor_antinuke`, has a valid mapped asset and follows the explicitly hidden marker path without drawing a generic replacement or adding a hit target.

A minor generic API edge is nonblocking for this bundle: `icons.lookup` requires an asset string before recognizing size zero, despite its comment that size zero needs no PNG. A hypothetical `{ size: 0, asset: null }` would therefore use generic fallback. The current source export has **zero** such mappings; every positive PNG mapping also has a finite source size. Add that case only if support for assetless hidden definitions is needed later.

## Refresh and preservation

The CLI handles `--refresh-replay` before scenario parsing, build-world setup or simulation. Refresh reads recorded JSON or extracts only the embedded recording from HTML; it does not execute old page scripts. It embeds the current offline viewer and current pruned icon assets, so no original page needs to be rewritten.

Both the HTML output and companion presentation receipt must be new paths, and their file creation uses `create_new`. Existing source/output/receipt artifacts are refused rather than overwritten, including source-equals-output. The receipt identifies the canonical source and captured source bytes and declares zero native calls. A late I/O failure can leave a newly created partial output, but no overwrite of an existing artifact was found. The refreshed HTML remains a presentation update to recorded data; it is not a replay reconstruction or a new native outcome.

JSON embedding escapes `<` and line separators, preventing recorded text from closing the raw-text script element. The source icon provenance is embedded in the page. Full developer recordings may contain referee data; actor/referee display filtering does not make the entire downloaded HTML a secure actor-only export.

## Handoff limits

Keep original captures and qualification receipts unchanged. Root should retain the final exporter check, focused test receipts and real browser gesture/icon screenshots with its implementation handoff. This review found no reason to consume a World/native call or alter the 33-call/six-capture qualification ledger.
