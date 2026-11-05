# Replay Viewport and BAR Icons Implementation Plan

User request: wheel zoom, middle-click drag panning, and BAR's actual unit icons. The controls and asset source are explicit, so implement directly in the existing offline replay viewer.

**Design:** use a small camera module with fit-relative zoom, bounded world center and cursor anchoring. Default zoom 1 fits the whole map; maximum zoom 32 permits unit-level inspection. Middle drag moves the map by the drag distance; pointer capture/cancel/blur handling prevents stuck dragging and browser autoscroll. Fit resets the camera. Replaying or switching perspectives does not reset it. All overlays and picking use the same projection. Terrain is cached at bounded resolution to avoid allocating enormous canvases at high zoom.

Resolve source unit definitions to their actual icon type, then to the bitmap declared in BAR's `gamedata/icontypes.lua`. Preserve explicit overrides, relative sizes, draw order and scavenger variants. Embed deduplicated unchanged PNG bytes and attribution in the shared HTML renderer. Draw team colors while preserving the source icon's dark details and transparency. The viewer remains usable offline without the BAR checkout. Unknown contacts retain generic radar/sonar shapes; source lookup must never infer an unidentified enemy type.

## Work

- [x] Write failing camera tests for cursor anchoring, screen/world inversion, panning, limits, resize and gesture lifecycle; implement `viewer/viewport.js` and integrate shared projection and controls.
- [x] Export source-backed icon definitions/PNGs with provenance and focused parser/default/override/path/refusal tests. Render lazy-loaded cached icons with pure/stub tests for identity, fallback, sizing, alpha and team-color details.
- [x] Embed camera/icon modules and only the required recorded icon assets into standalone replays through `viewer_payload.rs`; preserve old capture/inspection contracts.
- [x] Verify Node/Python and focused Rust checks, rebuild presentations from existing data without native calls, exercise real wheel/middle gestures in a browser and inspect screenshots. Preserve original evidence and frozen binaries.
- [x] Update board and give the user new replay links plus a way to refresh older recordings.

Root owns Cargo and shared files. Helpers have disjoint files listed in ACH-1122. No Git integration or native qualification/training launch is part of this request.

## Delivered

All tasks are complete. Real Edge/CDP wheel, middle drag, zoomed/panned picking, playback/scrub/perspective/resize retention and Fit reset pass. A 15-definition gallery covers Armada, Cortex, Legion, an explicit override and a scavenger variant. Source mapping export is frozen at SHA256 `88a9fd473a0b2275510a42e70c4f9be6a7e81bf7582bf70760e6d34ad94336ae`; only referenced icons are embedded per replay.

Checks: 78 Node tests, 8 Python tests, 25 runner Rust tests, 2 opening renderer tests, source-export reproducibility and release build. Native calls: zero; existing qualification ledger stays at33 calls/six captures. Original recordings remain unchanged; refreshed pages and a built renderer are in `runs/ach-1122`. [Usage and source rules](../docs/REPLAY-NAVIGATION.md). Independent review found no important blocker.
