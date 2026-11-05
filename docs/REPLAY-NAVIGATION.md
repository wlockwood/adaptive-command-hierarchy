# Replay navigation and BAR icons

The map supports mouse-wheel zoom centered on the pointer and middle-button drag panning. **Fit map** restores the full battlefield. Zoom and position persist while playing, scrubbing, changing perspective and resizing. Zoom ranges from the initial full-map view to 32×. Map layers, ranges, destinations, damage/firing pulses and selection all use the same camera.

Open the refreshed [commander opening](../runs/ach-1122/opening.html) or [terrain/choke recording](../runs/ach-1122/terrain.html). These are new presentations of existing data. Their original recordings and native evidence remain unchanged.

## Refresh an older page

Newly generated pages use the updated viewer automatically. Existing HTML files embed their viewer, so refresh them into a new file:

```powershell
cargo build --release -p ach-runner --bin ach-runner --target-dir runs/ach-809/target
.\runs\ach-809\target\release\ach-runner.exe --refresh-replay runs/ach-1104/opening-qualified-02/replay.html --out runs/opening-new-view.html
Start-Process .\runs\opening-new-view.html
```

The input may be an ACH `replay.html` or a recorded `replay.json`. This operation does not simulate a world or run a controller. It refuses existing output paths and writes a companion `.presentation.json` with the source fingerprint and zero native calls. It cannot create missing frames from metrics-only results.

The already-built renderer for this workspace is `runs/ach-1122/ach-runner.exe`. It provides the same `--refresh-replay` command.

## How BAR chooses the icon

BAR's `gamedata/alldefs_post.lua` defaults `icontype` to the unit definition name. Explicit unit overrides take precedence. `gamedata/icontypes.lua` maps that type to its PNG under `icons/`, relative size and draw order; its postprocessing adds scavenger variants using the inverted PNGs. For example:

| Unit | Icon type | Source PNG |
| --- | --- | --- |
| armflea | armflea | bot_t1_flea.png |
| armwar | armwar | armwar_1.15.png |
| armart | armart | vehicle_arty.png |
| armcomlvl2 | armcom | armcom.png |
| corak | corak | bot_t1_raid_0.7.png |
| leggob | leggob | bot_t1_skirmish.png |

The checked-in source export covers 2,029 mappings and 670 deduplicated original PNGs from the local BAR checkout at HEAD `df5240b19a739b36184cd9e402d21d0d074dabed`, with individual source-file hashes. It retains source overrides, generator inheritance and explicit missing icons. Seventy mappings have no authored PNG; the viewer keeps a simple fallback instead of inventing an icon. Intentionally zero-sized source icons remain hidden. Display sizes preserve relative source sizing within a 12–36 CSS-pixel legibility clamp; this is not a reproduction of the engine's entire distance/FOV scaling system.

Each replay embeds only the icons referenced by its recording, with source attribution and provenance. It needs no server, network, or BAR checkout to display them. Team coloring preserves the PNGs' dark details and transparency. Original asset bytes are unchanged. The icons remain credited to IceXuick/Floris/PtaQ under BAR's recorded **CC BY NC ND** notice; this export assigns no new license.

Owned/referee units and legally identified LOS or remembered contacts can use specific icons. Radar/sonar-only contacts stay generic even if another part of the recording contains their type. The full developer replay still contains referee data; perspective filters are display controls.

To regenerate from the local BAR checkout or check that the export still matches it:

```powershell
python -B tools/export-replay-icons.py
python -B tools/export-replay-icons.py --check
```

The exporter interprets source tables and audited postprocessing without executing Lua or editing source art. Effective icon changes from unrecorded mod options/tweaks are outside this fixed export. Full details are in the [source export report](../agent-board/completed/ACH-1122-icon-report.md).

## Validation

All 78 viewer Node tests, eight icon-export Python tests, 25 runner Rust tests and two opening-renderer Rust tests pass. The release binaries build. Headless Edge tests use real wheel/middle/left input and verify selection while zoomed and panned, page-scroll suppression over the map, playback/scrub/perspective/resize retention and Fit reset. A separate rendering fixture verifies original source icons for Armada, Cortex, Legion, an override and a scavenger variant.

Browser receipts and screenshots are under `runs/ach-1122/`; no native episodes or training were launched. Terrain raster resolution is capped at 2048 on the longest edge independently of zoom, so high zoom does not allocate a huge offscreen map.
