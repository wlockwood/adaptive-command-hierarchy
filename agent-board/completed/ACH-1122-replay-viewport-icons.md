# ACH-1122: replay navigation and BAR icons

Status: DONE. Reviewed by Codex on October 30, 2026.

Review disposition: Wheel/middle-drag camera and source-backed BAR icons are delivered, embedded offline and integrated with selection/legal identity. Retained browser receipt proves actual gestures/camera retention; preservation receipt records identical payloads. Current 39 Node and 8 exporter tests pass.

Evidence and validation scope: [October 30 review](../../design-docs/ACH-Task-Board-Review-2026-10-30.md). Delivery closure does not enable an experimental default or establish promotion. Earlier status, owner and source-window notes below are historical.

---

Status: REVIEW. Owner: Codex with GPT helpers. User explicitly requested wheel zoom, middle-click drag panning, and the correct BAR icons from the local BAR checkout.

Root owns viewer app, viewport module/tests, shared Rust HTML embedding, documentation and Cargo/browser checks. The icon-source helper owns new exporter/tests and generated `viewer/bar-icons.json`; the icon-render helper owns new `viewer/icons.js` and its tests. These files do not overlap. No training or native episodes are required. Use the existing `runs/ach-809/target` cache; never replace a frozen campaign executable. Protect new derived presentation artifacts under `runs/ach-1122` from concurrent cleanup. Existing recordings remain unchanged.

Implementation: [viewport and icons plan](../../design-docs/ACH-Replay-Viewport-Plan.md). Default fit remains the full map. Wheel zoom anchors at the pointer, middle drag captures the pointer and pans in screen pixels, and Fit restores the initial view. Camera state survives playback, scrubbing, perspective changes and resize. All map layers and selection hit tests share one projection. Terrain texture resolution is bounded independently of zoom.

BAR resolution follows default `icontype = unit name`, explicit source overrides, `gamedata/icontypes.lua` bitmap/size/draw order, and its scavenger aliases. PNG bytes and source attribution are embedded in each offline HTML. Icons are shown only for owned/referee units and legally identified contacts; radar/sonar-only contacts remain generic. Missing definitions keep the existing fallback marker.

## Delivery

[Usage and source rules](../../docs/REPLAY-NAVIGATION.md). Refreshed [opening](../../runs/ach-1122/opening.html) and [terrain/choke](../../runs/ach-1122/terrain.html) preserve original recording payloads. `--refresh-replay` renders recorded HTML/JSON without simulation and refuses overwrites. A built renderer is at `runs/ach-1122/ach-runner.exe`.

Validation: 78 Node, 8 Python, 25 runner Rust and 2 opening renderer tests pass; release build and source reproducibility pass. Browser/CDP verifies actual wheel/middle/left gestures, selection while zoomed/panned, playback/scrub/perspective/resize camera retention and Fit. A 15-definition source-icon gallery passes decode/tint checks. No native/training calls. Independent [review](ACH-1122-review.md) found no important blocker; [source report](ACH-1122-icon-report.md) and [renderer report](ACH-1122-icons-js-report.md) retain ownership details. Root build reservation is released.
